//! Home's words: the name, the line under it, the battery.

use super::device_type_label;
use crate::device_links::device::{DeviceStatus, DeviceView};

/// Whether the phone cannot be reached now: it is away, or the reconnect
/// ladder gave up ("Can't reach … · Try again") while it still reads as
/// paired. Home then says so once, in the hero, and leaves out what cannot
/// work (the tiles, Send, Reply, the setup steps, the feature list); a phone
/// still connecting is not away.
pub(crate) fn phone_away(device: &DeviceView) -> bool {
    device.status == DeviceStatus::Unreachable
        || device
            .last_error
            .as_deref()
            .is_some_and(crate::device_links::webrtc::coordinator::is_unavailable)
}

/// The name with its accent words marked for `serif_title`: from the first
/// word that holds a digit ("realme |14 5G", "Xiaomi Pad |7"), else the last
/// word (the italic is the model, not the make).
pub(crate) fn title_words(name: &str) -> String {
    let name = name.replace('|', " ");
    let name = name.trim();
    let mut at = 0;
    for (index, word) in name.split(' ').enumerate() {
        if index > 0 && word.chars().any(|c| c.is_ascii_digit()) {
            return format!("{}|{}", &name[..at], &name[at..]);
        }
        at += word.len() + 1;
    }
    name.to_string()
}

/// "Clipboard in sync · 2 files waiting", from what is true now.
pub(crate) fn subtitle(device: &DeviceView, waiting: usize) -> String {
    let settings = crate::device_links::config::app_settings();
    let mut parts = Vec::new();
    let phone_side_off = device
        .blockers
        .iter()
        .any(|(key, _)| *key == crate::device_links::permissions::Key::Clipboard);
    if settings.shares_clipboard_with(&device.id) && !phone_side_off {
        parts.push("Clipboard in sync".to_string());
    }
    match waiting {
        0 => {}
        1 => parts.push("1 file waiting".to_string()),
        n => parts.push(format!("{n} files waiting")),
    }
    if parts.is_empty() {
        return device_type_label(&device.device_type);
    }
    parts.join(" · ")
}

/// "48% · charging, full in 40 min", "48% · on battery",
/// "97% · fully charged" (a charger at 95 % and over, or a full report).
pub(crate) fn battery_line(percent: i64, charging: bool, full_in_min: Option<i64>) -> String {
    if charging && percent >= 100 {
        return format!("{percent}% · fully charged");
    }
    if charging {
        return match full_in_min {
            // A peer's number: beyond a day it is not an estimate worth showing.
            Some(m) if (60..=24 * 60).contains(&m) => {
                format!("{percent}% · charging, full in {} h {} min", m / 60, m % 60)
            }
            Some(m) if m > 0 && m < 60 => format!("{percent}% · charging, full in {m} min"),
            _ => format!("{percent}% · charging"),
        };
    }
    format!("{percent}% · on battery")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_battery_line_says_what_the_charge_is_doing() {
        assert_eq!(
            battery_line(48, true, Some(40)),
            "48% · charging, full in 40 min"
        );
        assert_eq!(
            battery_line(48, true, Some(95)),
            "48% · charging, full in 1 h 35 min"
        );
        assert_eq!(battery_line(48, true, None), "48% · charging");
        assert_eq!(
            battery_line(48, true, Some(i64::MAX / 60_000)),
            "48% · charging",
            "an absurd estimate is not shown"
        );
        assert_eq!(battery_line(48, false, Some(40)), "48% · on battery");
        assert_eq!(battery_line(100, true, None), "100% · fully charged");
    }
}
