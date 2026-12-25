//! Joining a Wi-Fi network through Windows' own WLAN service: a profile, then a connection with it.

use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{ERROR_SUCCESS, HANDLE};
use windows_sys::Win32::NetworkManagement::WiFi::{
    dot11_BSS_type_infrastructure, wlan_connection_mode_profile, WlanCloseHandle, WlanConnect,
    WlanEnumInterfaces, WlanFreeMemory, WlanOpenHandle, WlanSetProfile, WLAN_CONNECTION_PARAMETERS,
    WLAN_INTERFACE_INFO_LIST, WLAN_PROFILE_USER,
};

use super::wide;
use crate::device_links::webrtc::capture::Wifi;

const NONE: &str = "This computer has no Wi-Fi";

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

pub(crate) fn join(network: &Wifi) -> Result<(), String> {
    let mut handle: HANDLE = null_mut();
    let mut version = 0;
    // SAFETY: both places are ours. It fails where the service is off, as on a computer without Wi-Fi.
    check(unsafe { WlanOpenHandle(2, null(), &mut version, &mut handle) }).map_err(|_| NONE)?;
    let service = Service(handle);
    let mut list: *mut WLAN_INTERFACE_INFO_LIST = null_mut();
    // SAFETY: the list is Windows', read before it is given back.
    let adapter = unsafe {
        check(WlanEnumInterfaces(service.0, null(), &mut list))?;
        let first = ((*list).dwNumberOfItems > 0).then(|| (*list).InterfaceInfo[0].InterfaceGuid);
        WlanFreeMemory(list.cast());
        first.ok_or(NONE)?
    };
    let mut reason = 0;
    // SAFETY: NUL-terminated words that outlive the calls.
    unsafe {
        check(WlanSetProfile(
            service.0,
            &adapter,
            WLAN_PROFILE_USER,
            wide(&profile(network)).as_ptr(),
            null(),
            1,
            null(),
            &mut reason,
        ))?;
        let name = wide(&network.ssid);
        check(WlanConnect(
            service.0,
            &adapter,
            &WLAN_CONNECTION_PARAMETERS {
                wlanConnectionMode: wlan_connection_mode_profile,
                strProfile: name.as_ptr(),
                pDot11Ssid: null_mut(),
                pDesiredBssidList: null_mut(),
                dot11BssType: dot11_BSS_type_infrastructure,
                dwFlags: 0,
            },
            null(),
        ))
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
