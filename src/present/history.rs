//! What a line of the connection history says.

use crate::device_links::connection_log::{setting_words, ConnectionEntry, ConnectionEvent};

/// Entries listed at first, and added by each "Show older": the log keeps 30 days, and a flapping phone makes
/// thousands.
pub(crate) const PAGE: usize = 200;

pub(crate) const EMPTY: (&str, &str) = (
    "No activity yet",
    "Connections from your devices are listed here for 30 days.",
);

/// Colour is for failures only.
pub(crate) fn failed(event: ConnectionEvent) -> bool {
    matches!(
        event,
        ConnectionEvent::PasswordRejected
            | ConnectionEvent::UnlockRefused
            | ConnectionEvent::Unreachable
    )
}

/// Under what happened: which device, how it was connected, and the detail.
pub(crate) fn line(entry: &ConnectionEntry) -> String {
    let device = if entry.device_name.is_empty() {
        &entry.device_id
    } else {
        &entry.device_name
    };
    let path = (entry.path.as_deref())
        .and_then(crate::device_links::device::connection_path_label)
        .map(|path| path.to_string());
    let detail = entry.detail.as_ref().map(|detail| {
        if entry.event == ConnectionEvent::SettingsChanged {
            setting_words(detail)
        } else {
            detail.clone()
        }
    });
    [Some(device.clone()), path, detail]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ")
}

/// The Linux app's icon for an event; a rejected password is the one in red.
pub(crate) fn icon(event: ConnectionEvent) -> &'static str {
    use ConnectionEvent::*;
    match event {
        Connected => "desklink-link-symbolic",
        Disconnected => "desklink-link-off-symbolic",
        ScreenViewStarted | ScreenControlStarted | ScreenSessionEnded => {
            "desklink-desktop-windows-symbolic"
        }
        TerminalAttached | TerminalDetached => "desklink-terminal-symbolic",
        PasswordRejected | UnlockRefused => "desklink-warning-symbolic",
        SessionsEnded => "desklink-stop-circle-symbolic",
        Route => "desklink-public-symbolic",
        SettingsChanged => "desklink-settings-symbolic",
        UnlockedByPhone => "desklink-lock-open-symbolic",
        Paired | Unpaired => "desklink-devices-symbolic",
        Unreachable => "desklink-warning-symbolic",
    }
}
