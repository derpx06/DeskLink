//! What was copied here and on the devices, and the snippets kept to paste again.

use serde_json::{json, Value};

use crate::device_links::config;
use crate::device_links::daemon::clipboard;
use crate::device_links::device::DeviceView;
use crate::device_links::notes;
use crate::present::needs::{phone_step, PhoneFacts};
use crate::present::when;

/// Changes whenever [`copied`] would say something else.
pub(crate) fn mark() -> String {
    let history = clipboard::history();
    let newest = history.first().map_or(0, |item| item.at);
    format!(
        "{}:{newest}:{:?}:{}",
        history.len(),
        clipboard::password_detection(),
        clipboard::clipboard_unchecked()
    )
}

/// The clipboard as shared with `device`: whether it is, and the last things copied, newest first.
pub(crate) fn copied(device: Option<&DeviceView>) -> Value {
    let on = device.is_some_and(|device| config::app_settings().shares_clipboard_with(&device.id));
    let items: Vec<Value> = clipboard::history()
        .iter()
        .map(|item| {
            let from = item.from.as_deref().unwrap_or("this computer");
            json!({
                "text": item.text,
                "here": item.from.is_none(),
                "line": format!("From {from} \u{b7} {}", when::since(item.at)),
            })
        })
        .collect();
    json!({
        "on": on,
        "about": when_shared(),
        "unchecked": clipboard::clipboard_unchecked().then_some("Clipboard not shared: could not check it."),
        "items": items,
        "none": if on {
            json!({ "title": "Nothing copied yet", "words": "Text you copy here or on the device appears here, ready to copy again." })
        } else {
            json!({ "title": "Clipboard sharing is off", "words": "Turn it on to copy on one device and paste on the other. Nothing is shared until you do." })
        },
        // Sharing is on and the device has yet to allow it.
        "step": device
            .filter(|_| on)
            .and_then(|device| phone_step(&PhoneFacts::from_device(device), "clipboard"))
            .as_ref()
            .map(super::state::need),
    })
}

/// What is shared and what is not.
fn when_shared() -> &'static str {
    match clipboard::password_detection() {
        Some(true) => {
            "Copy on the device, paste on the computer, and back. Passwords are never shared."
        }
        Some(false) => {
            "Copy on the device, paste on the computer, and back. Password detection isn't available, so copied \
             passwords are shared too."
        }
        None => "Copy on the device, paste on the computer, and back.",
    }
}

pub(crate) fn snippets() -> Value {
    notes::snippets()
        .iter()
        .map(|snippet| json!({ "id": snippet.id, "label": snippet.label(), "text": snippet.text }))
        .collect()
}
