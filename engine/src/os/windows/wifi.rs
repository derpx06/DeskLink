//! Joining a Wi-Fi network through Windows' own WLAN service: a profile, then a connection with it.

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::{ERROR_SUCCESS, HANDLE};
use windows_sys::Win32::NetworkManagement::WiFi::{
    dot11_BSS_type_infrastructure, wlan_connection_mode_profile, wlan_interface_state_connected,
    wlan_interface_state_not_ready, wlan_intf_opcode_current_connection,
    wlan_notification_acm_connection_attempt_fail, wlan_notification_acm_connection_complete,
    WlanCloseHandle, WlanConnect, WlanDeleteProfile, WlanEnumInterfaces, WlanFreeMemory,
    WlanGetProfile, WlanOpenHandle, WlanQueryInterface, WlanReasonCodeToString,
    WlanRegisterNotification, WlanSetProfile, L2_NOTIFICATION_DATA, WLAN_CONNECTION_ATTRIBUTES,
    WLAN_CONNECTION_NOTIFICATION_DATA, WLAN_CONNECTION_PARAMETERS, WLAN_INTERFACE_INFO,
    WLAN_INTERFACE_INFO_LIST, WLAN_NOTIFICATION_SOURCE_ACM, WLAN_PROFILE_USER,
    WLAN_REASON_CODE_KEY_MISMATCH, WLAN_REASON_CODE_MSMSEC_KEY_START_TIMEOUT,
    WLAN_REASON_CODE_MSMSEC_KEY_SUCCESS_TIMEOUT, WLAN_REASON_CODE_MSMSEC_PSK_MISMATCH_SUSPECTED,
    WLAN_REASON_CODE_NETWORK_NOT_AVAILABLE, WLAN_REASON_CODE_SUCCESS,
};

use super::wide;
use crate::device_links::webrtc::capture::Wifi;

const NONE: &str = "This computer has no Wi-Fi";
const OFF: &str = "Wi-Fi is turned off on this computer. Turn it on and try again";
const WRONG_PASSWORD: &str = "The network did not accept the password";
const NOT_NEAR: &str = "The network was not found nearby";
const NO_ANSWER: &str = "The network did not answer";

/// How long a network may take to let this computer in.
const JOIN_WITHIN: Duration = Duration::from_secs(15);

/// How a try to join went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Heard {
    /// Windows goes on trying by itself.
    TryFailed(u32),
    /// It is over; the reason is `WLAN_REASON_CODE_SUCCESS` when joined.
    Over(u32),
}

/// Listens to Windows for the network whose profile has this name.
struct Listener {
    profile: String,
    heard: Sender<Heard>,
}

/// Windows calls this on a thread of its own.
unsafe extern "system" fn notified(told: *mut L2_NOTIFICATION_DATA, listener: *mut c_void) {
    let (told, listener) = (&*told, &*listener.cast::<Listener>());
    let kind: fn(u32) -> Heard = match told.NotificationCode as i32 {
        code if code == wlan_notification_acm_connection_attempt_fail => Heard::TryFailed,
        code if code == wlan_notification_acm_connection_complete => Heard::Over,
        _ => return,
    };
    // The profile's text, which is left out here, may be shorter than the structure says.
    let needed = std::mem::offset_of!(WLAN_CONNECTION_NOTIFICATION_DATA, strProfileXml);
    if told.pData.is_null() || (told.dwDataSize as usize) < needed {
        return;
    }
    let about = told.pData.cast::<WLAN_CONNECTION_NOTIFICATION_DATA>();
    let (name, reason) = ((*about).strProfileName, (*about).wlanReasonCode);
    let len = name
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(name.len());
    if String::from_utf16_lossy(&name[..len]) == listener.profile {
        let _ = listener.heard.send(kind(reason));
    }
}

struct Service(HANDLE);

impl Drop for Service {
    fn drop(&mut self) {
        // SAFETY: opened by `join`, closed once.
        unsafe { WlanCloseHandle(self.0, null()) };
    }
}

fn check(status: u32) -> Result<(), String> {
    match status {
        ERROR_SUCCESS => Ok(()),
        code => Err(std::io::Error::from_raw_os_error(code as i32).to_string()),
    }
}

/// The adapter to join with: the first that is ready (one that is turned off is not).
fn ready(adapters: &[WLAN_INTERFACE_INFO]) -> Result<GUID, String> {
    if adapters.is_empty() {
        return Err(NONE.into());
    }
    adapters
        .iter()
        .find(|adapter| adapter.isState != wlan_interface_state_not_ready)
        .map(|adapter| adapter.InterfaceGuid)
        .ok_or_else(|| OFF.into())
}

/// Why a network was not joined.
fn reason_words(reason: u32) -> String {
    match reason {
        WLAN_REASON_CODE_MSMSEC_PSK_MISMATCH_SUSPECTED
        | WLAN_REASON_CODE_KEY_MISMATCH
        | WLAN_REASON_CODE_MSMSEC_KEY_START_TIMEOUT
        | WLAN_REASON_CODE_MSMSEC_KEY_SUCCESS_TIMEOUT => WRONG_PASSWORD.into(),
        WLAN_REASON_CODE_NETWORK_NOT_AVAILABLE => NOT_NEAR.into(),
        other => {
            let mut text = [0u16; 512];
            // SAFETY: a buffer of the length given, in characters.
            unsafe { WlanReasonCodeToString(other, text.len() as u32, text.as_mut_ptr(), null()) };
            let len = text.iter().position(|unit| *unit == 0).unwrap_or(0);
            match String::from_utf16_lossy(&text[..len]).trim() {
                "" => NO_ANSWER.into(),
                words => words.trim_end_matches('.').to_string(),
            }
        }
    }
}

/// Waits until the network was joined or not; `None` when Windows said neither `within` that time.
fn outcome(heard: &Receiver<Heard>, within: Duration) -> Result<Option<()>, String> {
    let until = Instant::now() + within;
    // Of a try that failed, which says more than the end does.
    let mut failed = None;
    loop {
        match heard.recv_timeout(until.saturating_duration_since(Instant::now())) {
            Ok(Heard::Over(WLAN_REASON_CODE_SUCCESS)) => return Ok(Some(())),
            Ok(Heard::Over(reason)) => return Err(reason_words(failed.unwrap_or(reason))),
            Ok(Heard::TryFailed(reason)) => failed = Some(reason),
            Err(_) => return failed.map_or(Ok(None), |reason| Err(reason_words(reason))),
        }
    }
}

/// Whether `adapter` is on the network `ssid` now.
fn is_on(service: &Service, adapter: &GUID, ssid: &str) -> bool {
    let mut bytes = 0u32;
    let mut data: *mut c_void = null_mut();
    // SAFETY: the answer is Windows', read only when it is as long as asked for and before it is given back.
    let now = unsafe {
        if WlanQueryInterface(
            service.0,
            adapter,
            wlan_intf_opcode_current_connection,
            null(),
            &mut bytes,
            &mut data,
            null_mut(),
        ) != ERROR_SUCCESS
        {
            return false;
        }
        let now = (bytes as usize >= std::mem::size_of::<WLAN_CONNECTION_ATTRIBUTES>())
            .then(|| data.cast::<WLAN_CONNECTION_ATTRIBUTES>().read());
        WlanFreeMemory(data);
        now
    };
    now.is_some_and(|now| {
        let on = now.wlanAssociationAttributes.dot11Ssid;
        now.isState == wlan_interface_state_connected
            && on.ucSSID.get(..on.uSSIDLength as usize) == Some(ssid.as_bytes())
    })
}

/// Joins `network` and waits for how it went, up to [`JOIN_WITHIN`]: never on the window's thread.
pub(crate) fn join(network: &Wifi) -> Result<(), String> {
    let (sender, heard) = channel();
    // Declared before the service: closing that waits for a call that is running, and none comes afterwards.
    let listener = Listener {
        profile: network.ssid.clone(),
        heard: sender,
    };
    let mut handle: HANDLE = null_mut();
    let mut version = 0;
    // SAFETY: both places are ours. It fails where the service is off, as on a computer without Wi-Fi.
    check(unsafe { WlanOpenHandle(2, null(), &mut version, &mut handle) }).map_err(|_| NONE)?;
    let service = Service(handle);
    let mut list: *mut WLAN_INTERFACE_INFO_LIST = null_mut();
    // SAFETY: the list is Windows', read before it is given back.
    let adapter = unsafe {
        check(WlanEnumInterfaces(service.0, null(), &mut list))?;
        let adapter = ready(std::slice::from_raw_parts(
            (&raw const (*list).InterfaceInfo).cast::<WLAN_INTERFACE_INFO>(),
            (*list).dwNumberOfItems as usize,
        ));
        WlanFreeMemory(list.cast());
        adapter?
    };
    let before = known(&service, &adapter, &network.ssid);
    // For whom it was: Windows does not let one for this person take the place of one for everybody.
    let whose = before
        .as_ref()
        .map_or(WLAN_PROFILE_USER, |(_, whose)| *whose);
    if let Err(why) = keep(&service, &adapter, &wide(&profile(network)), whose) {
        // One for everybody may be an administrator's alone to change: then it is tried as it is.
        if before.is_none() {
            return Err(why);
        }
    }
    let joined = connect(&service, &adapter, network, &listener, &heard);
    if joined.is_err() {
        // Nothing stays of what did not work: Windows would try it again by itself, or have lost the password that did.
        match before {
            Some((before, whose)) => {
                let _ = keep(&service, &adapter, &before, whose);
            }
            // SAFETY: NUL-terminated words that outlive the call.
            None => unsafe {
                WlanDeleteProfile(service.0, &adapter, wide(&network.ssid).as_ptr(), null());
            },
        }
    }
    joined
}

/// What Windows remembers of a network by that name, as it gives and takes it, and for whom: everybody or this person.
fn known(service: &Service, adapter: &GUID, ssid: &str) -> Option<(Vec<u16>, u32)> {
    let (mut text, mut whose) = (null_mut(), 0);
    // SAFETY: NUL-terminated words, a place for Windows' text, which is copied up to its NUL and then given back.
    unsafe {
        let told = WlanGetProfile(
            service.0,
            adapter,
            wide(ssid).as_ptr(),
            null(),
            &mut text,
            &mut whose,
            null_mut(),
        );
        if told != 0 || text.is_null() {
            return None;
        }
        let length = (0..).take_while(|at| *text.add(*at) != 0).count();
        let copy = std::slice::from_raw_parts(text, length + 1).to_vec();
        WlanFreeMemory(text.cast());
        Some((copy, whose & WLAN_PROFILE_USER))
    }
}

fn keep(service: &Service, adapter: &GUID, profile: &[u16], whose: u32) -> Result<(), String> {
    let mut reason = 0;
    // SAFETY: NUL-terminated words that outlive the call.
    check(unsafe {
        WlanSetProfile(
            service.0,
            adapter,
            whose,
            profile.as_ptr(),
            null(),
            1,
            null(),
            &mut reason,
        )
    })
}

fn connect(
    service: &Service,
    adapter: &GUID,
    network: &Wifi,
    listener: &Listener,
    heard: &Receiver<Heard>,
) -> Result<(), String> {
    // SAFETY: NUL-terminated words that outlive the calls, and a listener that outlives the service.
    unsafe {
        check(WlanRegisterNotification(
            service.0,
            WLAN_NOTIFICATION_SOURCE_ACM,
            0,
            Some(notified),
            std::ptr::from_ref(listener).cast(),
            null(),
            null_mut(),
        ))?;
        let name = wide(&network.ssid);
        check(WlanConnect(
            service.0,
            adapter,
            &WLAN_CONNECTION_PARAMETERS {
                wlanConnectionMode: wlan_connection_mode_profile,
                strProfile: name.as_ptr(),
                pDot11Ssid: null_mut(),
                pDesiredBssidList: null_mut(),
                dot11BssType: dot11_BSS_type_infrastructure,
                dwFlags: 0,
            },
            null(),
        ))?;
    }
    match outcome(heard, JOIN_WITHIN)? {
        Some(()) => Ok(()),
        // It was on that network already, or is without Windows having said so.
        None if is_on(service, adapter, &network.ssid) => Ok(()),
        None => Err(NO_ANSWER.into()),
    }
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Windows' own description of a network.
fn profile(network: &Wifi) -> String {
    let (login, cipher) = match network.security.as_str() {
        "WPA" => ("WPA2PSK", "AES"),
        "WEP" => ("open", "WEP"),
        _ => ("open", "none"),
    };
    let key = if cipher == "none" {
        String::new()
    } else {
        // 64 digits are the key itself, not a passphrase; a WEP key always is.
        let kind = if cipher == "WEP" || network.password.len() == 64 {
            "networkKey"
        } else {
            "passPhrase"
        };
        format!(
            "<sharedKey><keyType>{kind}</keyType><protected>false</protected><keyMaterial>{}</keyMaterial></sharedKey>",
            escaped(&network.password)
        )
    };
    let hex: String = network
        .ssid
        .bytes()
        .map(|byte| format!("{byte:02X}"))
        .collect();
    let name = escaped(&network.ssid);
    format!(
        "<?xml version=\"1.0\"?><WLANProfile xmlns=\"http://www.microsoft.com/networking/WLAN/profile/v1\">\
         <name>{name}</name><SSIDConfig><SSID><hex>{hex}</hex><name>{name}</name></SSID>\
         <nonBroadcast>{}</nonBroadcast></SSIDConfig><connectionType>ESS</connectionType>\
         <connectionMode>auto</connectionMode><MSM><security><authEncryption>\
         <authentication>{login}</authentication><encryption>{cipher}</encryption><useOneX>false</useOneX>\
         </authEncryption>{key}</security></MSM></WLANProfile>",
        network.hidden
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wrong_password_is_said_and_a_ready_adapter_is_used() {
        let after = |told: &[Heard]| {
            let (sender, heard) = channel();
            told.iter().for_each(|one| sender.send(*one).unwrap());
            outcome(&heard, Duration::from_millis(10))
        };
        let wrong = Heard::TryFailed(WLAN_REASON_CODE_MSMSEC_PSK_MISMATCH_SUSPECTED);
        let gone = Heard::Over(WLAN_REASON_CODE_NETWORK_NOT_AVAILABLE);
        assert_eq!(after(&[wrong, gone]), Err(WRONG_PASSWORD.into()));
        assert_eq!(after(&[wrong]), Err(WRONG_PASSWORD.into()));
        assert_eq!(after(&[gone]), Err(NOT_NEAR.into()));
        assert_eq!(after(&[wrong, Heard::Over(0)]), Ok(Some(())));
        assert_eq!(after(&[]), Ok(None));

        let adapter = |number, state| WLAN_INTERFACE_INFO {
            InterfaceGuid: GUID::from_u128(number),
            isState: state,
            ..Default::default()
        };
        let (off, on) = (
            adapter(1, wlan_interface_state_not_ready),
            adapter(2, wlan_interface_state_connected),
        );
        assert_eq!(ready(&[off, on]).unwrap().data1, on.InterfaceGuid.data1);
        assert_eq!(ready(&[off]).err().as_deref(), Some(OFF));
        assert_eq!(ready(&[]).err().as_deref(), Some(NONE));
    }

    #[test]
    fn a_network_becomes_a_profile() {
        let mut network = Wifi {
            ssid: "Tom & Ann".into(),
            security: "WPA".into(),
            password: "a<b & c12".into(),
            hidden: true,
        };
        let words = profile(&network);
        assert!(words.contains("<name>Tom &amp; Ann</name>"));
        assert!(words.contains("<hex>546F6D202620416E6E</hex>"));
        assert!(words.contains("<keyType>passPhrase</keyType>"));
        assert!(words.contains("<keyMaterial>a&lt;b &amp; c12</keyMaterial>"));
        assert!(words.contains("<nonBroadcast>true</nonBroadcast>"));
        network.security.clear();
        assert!(!profile(&network).contains("sharedKey"));
    }
}
