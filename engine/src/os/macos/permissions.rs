//! What macOS lets DeskLink do, asked anew each time: the person may switch it any moment in System Settings.

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use objc2_core_foundation::{CFBoolean, CFDictionary, CFString};
use objc2_core_graphics::{CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess};

pub(crate) const NO_SCREEN_RECORDING: &str =
    "The Mac does not let DeskLink show its screen yet. At the Mac, open System Settings, Privacy & Security, Screen \
     Recording, turn on DeskLink, and quit and reopen it if macOS asks for that.";

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    static kAXTrustedCheckOptionPrompt: &'static CFString;
    fn AXIsProcessTrusted() -> u8;
    fn AXIsProcessTrustedWithOptions(options: Option<&CFDictionary>) -> u8;
}

/// Whether DeskLink may press keys and move the pointer (Accessibility).
pub(crate) fn may_control() -> bool {
    // SAFETY: no arguments.
    unsafe { AXIsProcessTrusted() != 0 }
}

/// Shows macOS' own question for [`may_control`], at most once a minute: it comes with every call.
pub(crate) fn ask_to_control() {
    static ASKED: Mutex<Option<Instant>> = Mutex::new(None);
    let mut asked = ASKED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if asked.is_some_and(|at| at.elapsed() < Duration::from_secs(60)) {
        return;
    }
    *asked = Some(Instant::now());
    // SAFETY: a constant of the framework, and a dictionary of the types it documents.
    unsafe {
        let options =
            CFDictionary::from_slices(&[kAXTrustedCheckOptionPrompt], &[CFBoolean::new(true)]);
        AXIsProcessTrustedWithOptions(Some(options.as_opaque()));
    }
}

/// Whether DeskLink may see the screen (Screen Recording). False can be out of date until DeskLink is started again, so
/// a capture is tried all the same.
pub(crate) fn may_see_screen() -> bool {
    CGPreflightScreenCaptureAccess()
}

/// Shows macOS' own question for [`may_see_screen`]; macOS asks it once only.
pub(crate) fn ask_to_see_screen() {
    CGRequestScreenCaptureAccess();
}

/// Whether macOS lets DeskLink show messages, as the window last said: only an app with a window can ask.
static MESSAGES: AtomicU8 = AtomicU8::new(UNKNOWN);
const UNKNOWN: u8 = 0;
const YES: u8 = 1;
const NO: u8 = 2;

pub(crate) fn messages_allowed(allowed: bool) {
    MESSAGES.store(if allowed { YES } else { NO }, Ordering::Release);
}

/// Whether macOS keeps DeskLink off the local network (from macOS 15 on it asks for that). There is no way to ask it;
/// what tells is that a packet for the network next door has "no route" though the way out is there.
fn kept_off_the_network() -> bool {
    static LAST: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    /// The state is put together every second.
    const FRESH: Duration = Duration::from_secs(5);
    let mut last = LAST.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some((_, off)) = last.filter(|(at, _)| at.elapsed() < FRESH) {
        return off;
    }
    let asks = super::checks::version()
        .split('.')
        .next()
        .and_then(|major| major.parse::<u32>().ok())
        .is_some_and(|major| major >= 15);
    let off = asks
        && !crate::sys::default_route_interfaces().is_empty()
        && std::net::UdpSocket::bind("0.0.0.0:0")
            // mDNS' own address, which every network has. An empty packet means nothing to anybody.
            .and_then(|socket| socket.send_to(&[], "224.0.0.251:5353"))
            .is_err_and(|error| error.raw_os_error() == Some(libc::EHOSTUNREACH));
    *last = Some((Instant::now(), off));
    off
}

/// A thing macOS asks the person about.
struct Permission {
    id: &'static str,
    title: &'static str,
    /// What it is for.
    line: &'static str,
    /// What is missing, for the list of needs.
    missing: &'static str,
    /// Its page in System Settings.
    page: &'static str,
}

const NETWORK: Permission = Permission {
    id: "mac-network",
    title: "Local network",
    line: "To find your devices and talk to them. Nothing works without it.",
    missing: "macOS keeps DeskLink off your network",
    page: "x-apple.systempreferences:com.apple.preference.security?Privacy_LocalNetwork",
};
const NOTIFICATIONS: Permission = Permission {
    id: "mac-messages",
    title: "Notifications",
    line: "To show your device's notifications and calls, and to ask you when it wants something.",
    missing: "macOS does not show DeskLink's notifications",
    page: "x-apple.systempreferences:com.apple.Notifications-Settings.extension",
};
const SCREEN: Permission = Permission {
    id: "mac-screen",
    title: "Screen Recording",
    line: "To show this Mac's screen, or play its sound, on your device. macOS may want DeskLink opened again after it.",
    missing: "macOS does not let DeskLink show this screen",
    page: "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture",
};
const CONTROL: Permission = Permission {
    id: "mac-control",
    title: "Accessibility",
    line:
        "To let your device move the pointer and type here, to glide onto it, and to lock this Mac.",
    missing: "macOS does not let DeskLink use the mouse and keyboard",
    page: "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility",
};

impl Permission {
    /// `None`: macOS has not said.
    fn allowed(&self) -> Option<bool> {
        match self.id {
            id if id == NETWORK.id => Some(!kept_off_the_network()),
            id if id == NOTIFICATIONS.id => match MESSAGES.load(Ordering::Acquire) {
                UNKNOWN => None,
                said => Some(said == YES),
            },
            id if id == SCREEN.id => Some(may_see_screen()),
            _ => Some(may_control()),
        }
    }

    fn need(&self) -> Option<Value> {
        (self.allowed() == Some(false)).then(|| {
            json!({
                "id": self.id,
                "on_phone": false,
                "title": self.missing,
                "detail": self.line,
                "button": "Allow",
            })
        })
    }
}

const ALL: [&Permission; 4] = [&NETWORK, &NOTIFICATIONS, &SCREEN, &CONTROL];

/// Every permission, for the page about them.
pub(crate) fn list() -> Value {
    json!(ALL
        .iter()
        .map(|one| json!({ "id": one.id, "title": one.title, "line": one.line, "allowed": one.allowed() }))
        .collect::<Vec<_>>())
}

/// What is missing for something the person uses already. The rest is asked for when it is first wanted: a list of
/// demands on the first day would be answered with no.
pub(crate) fn needs() -> [Option<Value>; 4] {
    // What works here has changed with them: the rest of DeskLink looks again.
    static BEFORE: Mutex<Option<(bool, bool)>> = Mutex::new(None);
    let now = (may_see_screen(), may_control());
    let mut before = BEFORE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if before.replace(now).is_some_and(|before| before != now) {
        crate::platform::refresh();
    }
    drop(before);
    let settings = crate::device_links::config::app_settings();
    let used = settings.glide.is_some();
    [
        NETWORK.need(),
        NOTIFICATIONS.need(),
        None,
        used.then(|| CONTROL.need()).flatten(),
    ]
}

/// The press on Allow: macOS' own question when it still has one, and its page, where the switch is.
pub(crate) fn fix(id: &str) -> Option<Value> {
    let one = ALL.iter().find(|one| one.id == id)?;
    if one.id == SCREEN.id {
        ask_to_see_screen();
    } else if one.id == CONTROL.id {
        ask_to_control();
    }
    Some(json!({ "open": one.page }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_need_leads_to_its_page_and_a_grant_ends_it() {
        messages_allowed(false);
        let need = NOTIFICATIONS.need().expect("missing");
        assert_eq!(need["button"], "Allow");
        let page = fix(need["id"].as_str().unwrap()).unwrap();
        assert!(page["open"].as_str().unwrap().starts_with("x-apple."));
        messages_allowed(true);
        assert!(NOTIFICATIONS.need().is_none());
        assert!(fix("something else").is_none());
        assert_eq!(list().as_array().map(Vec::len), Some(4));
    }
}
