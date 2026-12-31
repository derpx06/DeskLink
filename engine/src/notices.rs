//! A device's notifications with their words, and what a window says about the list.

use base64::Engine as _;
use serde_json::{json, Value};

use crate::device_links::device::DeviceView;
use crate::device_links::{app_icons, config};
use crate::present::needs::{phone_step, PhoneFacts};
use crate::present::notifications::*;
use crate::present::when;

/// The notifications themselves, newest first, each with its words under `shown`.
pub(crate) fn list(device: &DeviceView) -> Vec<Value> {
    device
        .notifications
        .iter()
        .map(|notification| {
            let app = app_label(&notification.app_name);
            let title = one_paragraph(&notification.title);
            let mut value = json!(notification);
            value["shown"] = json!({
                "app": app,
                "title": if title.is_empty() { app.to_string() } else { title },
                "words": one_paragraph(body(notification)),
                "when": if notification.time > 0 { when::since(notification.time as u64 / 1000) } else { String::new() },
            });
            value
        })
        .collect()
}

/// The page around the list.
pub(crate) fn page(device: &DeviceView) -> Value {
    let here = config::app_settings().shows_notifications(&device.id);
    let count = device.notifications.len();
    let line = if !here {
        hidden_words(count)
    } else {
        let mut line = match count {
            0 => "None".to_string(),
            count => format!("{count} new"),
        };
        if let Some(seen) = when::last_seen_words(device) {
            line.push_str(&format!(" · {seen}"));
        }
        line
    };
    let empty = |filter| {
        let (title, words) = empty_words(device, filter);
        json!({ "title": title, "words": words })
    };
    json!({
        "here": here,
        "line": format!("From {} · {line}", device.name),
        "empty": [empty(Filter::All), empty(Filter::CanReply), empty(Filter::Other)],
        // Notification access is off on the device: the step that asks for it there.
        "step": if count == 0 { phone_step(&PhoneFacts::from_device(device), "notifications").as_ref().map(super::state::need) } else { None },
    })
}

/// An app's icon as the device sent it: a PNG, in base64.
pub(crate) fn icon(hash: &str) -> Option<String> {
    app_icons::png(hash).map(|png| base64::engine::general_purpose::STANDARD.encode(png))
}
