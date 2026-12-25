//! Notifications switched off in Windows' own settings: a call or a file then comes without a word, and DeskLink is told
//! nothing.

use serde_json::{json, Value};

use super::registry;

const ALL: &str = r"Software\Microsoft\Windows\CurrentVersion\PushNotifications";
/// DeskLink's own switch there, by the name `Program.cs` gives the app.
const OURS: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings\DeskLink.DeskLink";
pub(crate) const NEED: &str = "notifications-off";
pub(crate) const PAGE: &str = "ms-settings:notifications";

/// As `state::need` says one. A switch never touched has no value, and is on.
pub(crate) fn need() -> Option<Value> {
    let off = |key, name| registry::user_number(key, name) == Some(0);
    (off(ALL, "ToastEnabled") || off(OURS, "Enabled")).then(|| {
        json!({
            "id": NEED,
            "on_phone": false,
            "title": "Windows keeps DeskLink's notifications off",
            "detail": "Calls, messages and files arrive without a word. Turn notifications on for DeskLink in Windows' \
                       settings.",
            "button": "Open settings",
        })
    })
}
