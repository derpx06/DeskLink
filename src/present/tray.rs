//! The icon by the clock: which one, and the words when the pointer rests on it.

use crate::device_links::device::{DeviceStatus, DeviceView};
use crate::device_links::{asks, fix_ask};
use crate::present::{needs::ask_rows, session_line, status_words};

/// The four icons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Mark {
    /// A device uses this computer, or waits for an answer.
    Live,
    Connected,
    /// A device is being reached.
    Connecting,
    Offline,
}

impl Mark {
    pub(crate) fn of(devices: &[DeviceView]) -> Self {
        let paired = || devices.iter().filter(|device| device.trusted);
        if !ask_rows(devices, &asks::incoming()).is_empty()
            || paired().any(|device| session_line(device).is_some())
        {
            Self::Live
        } else if paired().any(|device| device.feature_transport_ready) {
            Self::Connected
        } else if paired().any(|device| matches!(device.status, DeviceStatus::Paired)) {
            Self::Connecting
        } else {
            Self::Offline
        }
    }
}

/// The heading of a phone's section: "realme 14 5G · Connected · 82% ⚡".
pub(crate) fn header_words(device: &DeviceView) -> String {
    let mut words = format!("{} · ", device.name);
    if device.feature_transport_ready && device.quiet {
        words.push_str("Checking connection…");
    } else if device.feature_transport_ready {
        words.push_str("Connected");
        if let Some(battery) = device
            .battery_status
            .as_ref()
            .filter(|battery| battery.current_charge >= 0)
        {
            words.push_str(&format!(" · {}%", battery.current_charge));
            if battery.is_charging {
                words.push_str(" ⚡");
            }
        }
    } else {
        words.push_str(&status_words(device));
    }
    words
}

/// The tray's tooltip when nothing is live: one line per paired phone,
/// "realme 14 5G · Connected · 82% ⚡".
pub(crate) fn tooltip(devices: &[DeviceView]) -> String {
    let lines: Vec<String> = devices
        .iter()
        .filter(|device| device.trusted)
        .map(header_words)
        .collect();
    if lines.is_empty() {
        return "No device paired".to_string();
    }
    // What needs a person comes first: "2 things need attention: ...".
    match fix_ask::attention(devices) {
        Some(attention) => format!("{attention}\n{}", lines.join("\n")),
        None => lines.join("\n"),
    }
}
