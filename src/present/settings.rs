//! The settings: which there are, in what order, what each says, how it is read and what sets it.
//! A window draws them ([`PARTS`], [`switch`]) and never words one itself. The rows that are more
//! than a switch (the password, Glide's arrangement, the look…) are drawn by each window; their
//! place is in [`PARTS`] all the same. The contract with the phone is `testdata/settings_rows.json`.

use crate::device_links::config::{AppSettings, PeerPref};
use crate::device_links::daemon::DaemonCommand;
use crate::device_links::device::DeviceView;
use crate::device_links::relay_link::RELAY_ENABLED;

/// A setting that is on or off, as a window shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Switch {
    pub(crate) key: &'static str,
    /// The Linux app's icon for it.
    pub(crate) icon: &'static str,
    pub(crate) title: String,
    /// What it does, or why it cannot be had here.
    pub(crate) line: String,
    pub(crate) on: bool,
    pub(crate) blocked: bool,
}

struct Kind {
    key: &'static str,
    icon: &'static str,
    /// `{phone}` is the device's name, here and in `line`.
    title: &'static str,
    line: &'static str,
    read: fn(&AppSettings, &str) -> bool,
    set: fn(String, bool) -> DaemonCommand,
    /// What the device must be able to do for it.
    needs: Option<&'static str>,
}

const fn kind(
    key: &'static str,
    icon: &'static str,
    title: &'static str,
    line: &'static str,
    read: fn(&AppSettings, &str) -> bool,
    set: fn(String, bool) -> DaemonCommand,
) -> Kind {
    Kind {
        key,
        icon,
        title,
        line,
        read,
        set,
        needs: None,
    }
}

const fn needing(cap: &'static str, kind: Kind) -> Kind {
    Kind {
        needs: Some(cap),
        ..kind
    }
}

const ONE_DEVICE: &str = "For this device only. It starts as the computer-wide switch.";

/// A computer-wide switch on a page about one phone says so (J18): it was read as belonging to the
/// phone whose page it sits on.
const FILE_MANAGER: &str = if cfg!(windows) {
    "Show DeskLink in File Explorer"
} else {
    "Show Send to phone in the file manager"
};

const SWITCHES: &[Kind] = &[
    kind(
        "awake",
        "weather-clear-night-symbolic",
        "Keep this computer awake while a device is connected",
        if cfg!(windows) {
            "Closing the lid still does what Windows is set to, unless a device has Full control"
        } else if cfg!(target_os = "macos") {
            "A closed MacBook still sleeps, unless it has power and a display"
        } else {
            "With the lid closed too"
        },
        |s, _| s.stay_awake,
        |_, on| DaemonCommand::SetStayAwake(on),
    ),
    kind(
        "awake_from",
        "weather-clear-night-symbolic",
        "Let the device keep this computer awake",
        "{phone} may turn \"keep awake\" on. A laptop kept awake in a bag gets hot.",
        |s, id| s.lets_keep_awake(id),
        DaemonCommand::SetKeepAwakeFrom,
    ),
    kind(
        "login",
        "system-shutdown-symbolic",
        "Start at login",
        "Opens in the background so your devices can reach this computer",
        |s, _| s.start_at_login.unwrap_or(true),
        |_, on| DaemonCommand::SetStartAtLogin(on),
    ),
    kind(
        "top_bar_pill",
        "phone-symbolic",
        "Phone in the top bar",
        "Also show the device as its own item, not only in Quick Settings",
        |s, _| s.top_bar_pill,
        |_, on| DaemonCommand::SetTopBarPill(on),
    ),
    kind(
        "show_notifications",
        "preferences-system-notifications-symbolic",
        "Show {phone}'s notifications here",
        "See them on this computer and reply from here",
        |s, id| s.shows_notifications(id),
        DaemonCommand::SetShowNotifications,
    ),
    kind(
        "command_alerts",
        "alarm-symbolic",
        "Command alerts",
        "Tell {phone} when a terminal command that ran over 10 seconds finishes",
        |s, id| s.alerts_commands_to(id),
        DaemonCommand::SetCommandAlerts,
    ),
    kind(
        "forward",
        "preferences-system-notifications-symbolic",
        "Send this computer's notifications to the device",
        "Only from the apps you choose. The device's own are never sent back.",
        |s, _| s.forward_notifications,
        |_, on| DaemonCommand::SetForwardNotifications(on),
    ),
    kind(
        "forward_to",
        "preferences-system-notifications-symbolic",
        "Send this computer's notifications to {phone}",
        ONE_DEVICE,
        |s, id| s.forwards_notifications_to(id),
        |id, on| DaemonCommand::SetPeerPref(id, PeerPref::ForwardNotifications, on),
    ),
    // The peer hosts the Do Not Disturb that is followed: a computer has none.
    needing(
        "dnd.host",
        kind(
            "dnd",
            "notifications-disabled-symbolic",
            "Share Do Not Disturb with {phone}",
            "Do Not Disturb on {phone} silences banners here, and the other way round",
            |s, id| s.shares_dnd_with(id),
            DaemonCommand::SetDndShare,
        ),
    ),
    kind(
        "clipboard",
        "edit-paste-symbolic",
        "Share this computer's clipboard with devices",
        "Applies to every paired device. Copy on one device, paste on the other. Passwords are never shared.",
        |s, _| s.clipboard_sync,
        |_, on| DaemonCommand::SetClipboardSync(on),
    ),
    kind(
        "clipboard_with",
        "edit-paste-symbolic",
        "Share the clipboard with {phone}",
        ONE_DEVICE,
        |s, id| s.shares_clipboard_with(id),
        |id, on| DaemonCommand::SetPeerPref(id, PeerPref::Clipboard, on),
    ),
    kind(
        "pause_music",
        "media-playback-pause-symbolic",
        "Pause music during calls",
        "Applies to every paired phone. This computer's players pause while a call rings or runs, and carry on after.",
        |s, _| s.pause_media_on_call,
        |_, on| DaemonCommand::SetPauseMediaOnCall(on),
    ),
    kind(
        "calls_here",
        "call-start-symbolic",
        "Show calls on this computer",
        "Applies to every paired phone. Answer or decline here, and see missed calls.",
        |s, _| s.calls_on_computer,
        |_, on| DaemonCommand::SetCallsOnComputer(on),
    ),
    kind(
        "caller_locked",
        "changes-prevent-symbolic",
        "Show caller names on the lock screen",
        "Off: while this computer is locked, a call says only \"Incoming call\"",
        |s, _| s.caller_on_lock_screen,
        |_, on| DaemonCommand::SetCallerOnLockScreen(on),
    ),
    kind(
        "ring_here",
        "audio-volume-low-symbolic",
        "Ring on this computer",
        "A soft sound here while a device rings. Quiet in Do Not Disturb.",
        |s, _| s.ring_on_computer,
        |_, on| DaemonCommand::SetRingOnComputer(on),
    ),
    kind(
        "names",
        "avatar-default-symbolic",
        "Name callers from {phone}'s contacts",
        "Uses the contacts the device shares with this computer",
        |s, id| s.names_callers_from(id),
        DaemonCommand::SetContactCallerNames,
    ),
    kind(
        "mic",
        "audio-input-microphone-symbolic",
        "Devices may hear this computer's microphone",
        "Only when a device asks. A coral bar shows while it listens.",
        |s, _| s.desk_mic_to_phone,
        |_, on| DaemonCommand::SetDeskMicToPhone(on),
    ),
    kind(
        "mic_to",
        "audio-input-microphone-symbolic",
        "{phone} may hear this computer's microphone",
        ONE_DEVICE,
        |s, id| s.lets_hear_microphone(id),
        |id, on| DaemonCommand::SetPeerPref(id, PeerPref::DeskMic, on),
    ),
    kind(
        "file_manager",
        "document-send-symbolic",
        FILE_MANAGER,
        if cfg!(target_os = "linux") {
            "Adds Send to phone to the right-click menu of Files, Dolphin, Nemo and Thunar. Files \
             shows it after a restart (nautilus -q)."
        } else if cfg!(target_os = "macos") {
            "In Finder, right-click files, then Services, Send with DeskLink"
        } else {
            "Right-click files to send them to a device, and find what you received under DeskLink \
             in the sidebar. Windows 11 has the menu under \"Show more options\", or hold Shift."
        },
        |s, _| s.file_manager_send,
        |_, on| DaemonCommand::SetFileManagerSend(on),
    ),
    kind(
        "gallery",
        "image-x-generic-symbolic",
        "Accept photos and screenshots from {phone}",
        "New screenshots and photos from {phone} appear on the Files page, kept for 30 days \
         (up to 200 MB). {phone} has its own switch too.",
        |s, id| s.accepts_gallery_from(id),
        DaemonCommand::SetGalleryAccept,
    ),
    // The peer opens the terminal: it needs the terminal client, which a computer does not have yet.
    needing(
        "terminal.client",
        kind(
            "terminal",
            "utilities-terminal-symbolic",
            "Terminal access",
            "Lets {phone} open terminals on this computer",
            |_, id| crate::device_links::config::terminal_access_allowed(id),
            DaemonCommand::SetTerminalAccess,
        ),
    ),
    // The peer approves the unlock: a computer cannot.
    needing(
        "unlock.approve",
        kind(
            "unlock",
            "changes-allow-symbolic",
            "Unlock with {phone} nearby",
            if RELAY_ENABLED {
                "When this computer is locked, {phone} can unlock it after you approve on the \
                 phone — only on the same network, never through the relay. Other phones cannot."
            } else {
                "When this computer is locked, {phone} can unlock it after you approve on the \
                 phone — only on the same network. Other phones cannot."
            },
            |s, id| s.unlocks_from(id),
            DaemonCommand::SetUnlockNearby,
        ),
    ),
    kind(
        "walk_away",
        "system-lock-screen-symbolic",
        "Lock when I walk away with {phone}",
        "Locks this computer a minute after {phone} is out of reach (three if its screen was \
         off), with ten seconds to cancel. It never unlocks.",
        |s, id| s.locks_when_away(id),
        DaemonCommand::SetWalkAwayLock,
    ),
];

fn find(key: &str) -> Option<&'static Kind> {
    SWITCHES.iter().find(|kind| kind.key == key)
}

/// The switch `key` as it is now, for `device` where it is about one.
pub(crate) fn switch(
    key: &str,
    settings: &AppSettings,
    device: Option<&DeviceView>,
) -> Option<Switch> {
    let kind = find(key)?;
    let (id, phone) = device.map_or(("", "the device"), |device| (&device.id, &device.name));
    let named = |words: &str| words.replace("{phone}", phone);
    let on = (kind.read)(settings, id);
    let blocked = cannot(kind, device, phone);
    let mut line = match (key, &blocked) {
        (_, Some(reason)) => reason.clone(),
        ("login", _) => crate::platform::note("autostart")
            .map_or_else(|| named(kind.line), |note| note.to_string()),
        _ => named(kind.line),
    };
    if key == "dnd"
        && blocked.is_none()
        && on
        && device.is_some_and(|device| device.dnd_can_set == Some(false))
    {
        line.push_str(&format!(
            ". {phone} can't be controlled from here until you allow Do Not Disturb access on it."
        ));
    }
    Some(Switch {
        key: kind.key,
        icon: kind.icon,
        title: named(kind.title),
        line,
        on,
        blocked: blocked.is_some(),
    })
}

/// Why the switch cannot be had: never hidden, always said (`docs/ANY-TO-ANY.md` section 8).
fn cannot(kind: &Kind, device: Option<&DeviceView>, phone: &str) -> Option<String> {
    if let (Some(cap), Some(device)) = (kind.needs, device) {
        if device.lacks(cap) {
            return Some(format!("Not available on {phone}"));
        }
    }
    match kind.key {
        // No sound server (or its GStreamer plugin).
        "mic" => crate::platform::reason("sound").map(|reason| reason.to_string()),
        "forward" => crate::platform::Platform::current()
            .notifier
            .unavailable()
            .map(|reason| reason.to_string()),
        "dnd" if crate::device_links::dnd::desk_state().is_none() => {
            Some("This computer has no Do Not Disturb that DeskLink can switch".to_string())
        }
        #[cfg(not(target_os = "linux"))]
        "unlock" => crate::platform::reason("unlock").map(|reason| reason.to_string()),
        _ => None,
    }
}

/// A row that is not (only) a switch: its icon, its title and what it is for.
pub(crate) struct Said {
    pub(crate) icon: &'static str,
    pub(crate) title: String,
    pub(crate) line: String,
}

/// The words of the row `key` of [`PARTS`] that is no [`switch`].
pub(crate) fn said(key: &str, phone: &str) -> Said {
    let (icon, title, line) = match key {
        "name" => (
            "desklink-device-desktop-symbolic",
            "This computer's name",
            "Devices see it as {computer}. Rename it in system settings (About), then restart DeskLink.",
        ),
        "pair" => (
            "desklink-add-symbolic",
            "Pair another device…",
            "Connect a device by scanning a QR code",
        ),
        "bucket" => (
            "folder-symbolic",
            "Bucket with {phone}",
            "One place for files, pictures, text and links on the device and the computer",
        ),
        "downloads" => (
            "folder-download-symbolic",
            "Downloads folder",
            "Files from your device are saved in Downloads/DeskLink. Click to open it.",
        ),
        "talk_here" => (
            "call-start-symbolic",
            "Talk on this computer during calls",
            "Over Bluetooth, like a car's hands-free",
        ),
        "remote_control" => (
            "input-mouse-symbolic",
            "Let the device control mouse and keyboard",
            "",
        ),
        "keep_approval" => (
            "input-mouse-symbolic",
            "Don't ask again on this computer",
            "After you approve once, {phone} can see and control this computer with nobody here, \
             also after a restart. So can anyone holding {phone} unlocked.",
        ),
        "password" => (
            "auth-fingerprint-symbolic",
            "Ask before terminal and screen access",
            "",
        ),
        "unpair" => (
            "desklink-link-off-symbolic",
            "Unpair {phone}…",
            "It can connect again only after pairing again",
        ),
        "history" => (
            "document-open-recent-symbolic",
            "Connection history",
            "Every connection and session from a device, kept for 30 days",
        ),
        "system_check" => (
            "preferences-system-symbolic",
            "System check",
            "What works on this computer, and what to install for the rest",
        ),
        "logs" => (
            "text-x-generic-symbolic",
            "Crash reports",
            "Opens the folder DeskLink writes a report to if it ever crashes",
        ),
        "about" => (
            "desklink-info-symbolic",
            "About",
            "Version, what's new, report a problem, credits",
        ),
        _ => ("desklink-settings-symbolic", "", ""),
    };
    Said {
        icon,
        title: title.replace("{phone}", phone),
        line: line
            .replace("{phone}", phone)
            .replace("{computer}", &crate::device_links::glide::desk_name()),
    }
}

/// The line under "Let the device control mouse and keyboard".
pub(crate) fn control_line(device: &str) -> &'static str {
    use crate::device_links::config;
    if config::remote_desktop_token(device).is_none() {
        "This computer asks you to approve each time"
    } else if config::keeps_screen_approval(device) {
        "Approved, also after restarts"
    } else {
        "Approved until DeskLink restarts"
    }
}

/// The title and the words over the two password fields.
pub(crate) const PASSWORD: (&str, &str) = (
    "Session password",
    "Your device asks for this once per connection before it can view or control the screen or open a terminal.",
);

/// The line under "Ask before terminal and screen access".
pub(crate) fn password_line(set: bool) -> &'static str {
    if set {
        "On: a device enters this computer's password once per connection before it opens a terminal or sees the screen"
    } else {
        "Off: pairing alone lets a device open a terminal or see the screen"
    }
}

/// What is wrong with the two entries, once the person has typed in the
/// second one (or the first is too long): the words shown with the fields.
pub(crate) fn password_problem(password: &str, again: &str) -> Option<&'static str> {
    if password.len() > crate::device_links::session_lock::MAX_PASSWORD_BYTES {
        Some("That password is too long")
    } else if !again.is_empty() && password != again {
        Some("The passwords don\u{2019}t match")
    } else {
        None
    }
}

/// The question before "Unpair <name>": its title, its words and its yes.
pub(crate) fn unpair_question(name: &str) -> (String, &'static str, &'static str) {
    (
        format!("Unpair {name}?"),
        "It can connect again only after pairing again.",
        "_Unpair",
    )
}

/// The question before "Remove <name>": a reachable device is unpaired (it
/// is sent `pair:false`); one that is away or was reset or reinstalled is
/// only forgotten here (it is told when it next speaks, as for any unpair).
/// Its notes notebook stays on this computer, listed as not paired.
pub(crate) fn remove_question(device: &DeviceView) -> (String, String, &'static str) {
    let away = device.reinstalled_as.is_some()
        || !matches!(
            device.status,
            crate::device_links::device::DeviceStatus::Paired
        );
    let notes = format!(
        "Its notes stay on this computer, under \u{201c}{} (not paired)\u{201d}.",
        device.name
    );
    let body = if device.reinstalled_as.is_some() {
        format!(
            "This is the old pairing of {}, from before it was reset or reinstalled. {notes}",
            device.name
        )
    } else if away {
        format!(
            "It is not connected, so it is only forgotten here. It can connect again only after pairing again. {notes}"
        )
    } else {
        format!("It can connect again only after pairing again. {notes}")
    };
    (format!("Remove {}?", device.name), body, "_Remove")
}

/// Whether `key` is on: also for a switch a window draws itself.
pub(crate) fn is_on(key: &str, settings: &AppSettings, device: &str) -> bool {
    match find(key) {
        Some(kind) => (kind.read)(settings, device),
        None => {
            key == "glide"
                && settings
                    .glide
                    .as_ref()
                    .is_some_and(|glide| glide.device == device)
        }
    }
}

/// What turns the switch `key` on or off.
pub(crate) fn command(key: &str, device: &str, on: bool) -> Option<DaemonCommand> {
    Some((find(key)?.set)(device.to_string(), on))
}

/// A few settings that belong together.
pub(crate) struct Part {
    /// Empty: the section's own title says it.
    pub(crate) title: &'static str,
    pub(crate) line: &'static str,
    /// Switches ([`switch`]), rows a window draws itself, and `step:…`: what the phone must allow for them.
    pub(crate) rows: &'static [&'static str],
}

const fn part(title: &'static str, line: &'static str, rows: &'static [&'static str]) -> Part {
    Part { title, line, rows }
}

/// Every setting in its place, section by section ([`GROUPS`]).
pub(crate) const PARTS: [&[Part]; 6] = [
    &[
        part(
            "Connection",
            "How this computer stays reachable, and how devices see it",
            &["awake", "awake_from", "login", "name", "pair"],
        ),
        part(
            "Your devices",
            "Everything paired with this computer, and what each lets it do",
            &["devices"],
        ),
        part(
            "Appearance",
            "How DeskLink looks on this computer",
            &["style", "accent", "serif", "compact"],
        ),
        part(
            "Desktop integration",
            "Where DeskLink shows in your panel or tray",
            // The second is GNOME's alone.
            &["tray", "top_bar_pill"],
        ),
    ],
    &[
        part(
            "Notifications",
            "Where notifications from your devices show, and which of this computer's go to the device",
            &[
                "show_notifications",
                "command_alerts",
                "forward",
                "forward_to",
                "dnd",
                "step:notifications",
                "step:dnd",
            ],
        ),
        part(
            "Clipboard",
            "Copy on one device, paste on the other",
            &["clipboard", "clipboard_with", "step:clipboard"],
        ),
        part(
            "Calls",
            "Answer, decline and end {phone}'s calls here",
            &[
                "talk_here",
                "pause_music",
                "calls_here",
                "caller_locked",
                "ring_here",
                "names",
                "step:calls",
                "step:contacts",
            ],
        ),
        part("Sound", "", &["mic", "mic_to", "step:media"]),
        part(
            "Files",
            "Where files go, and how you send them",
            &[
                "bucket",
                "downloads",
                "file_manager",
                "gallery",
                "step:photos",
            ],
        ),
    ],
    &[part("", "", &["glide", "remote_control", "keep_approval"])],
    &[part(
        "",
        "",
        &["password", "terminal", "unlock", "walk_away", "unpair"],
    )],
    &[part("", "", &["updates"])],
    &[part(
        "",
        "",
        &["relay", "history", "system_check", "logs", "about"],
    )],
];

/// The setting an everyday word means ("startup": Start at login). A row that
/// names the device is given by the part before its name, which finds it.
pub(crate) fn meant(query: &str) -> Option<&'static str> {
    let query = query.trim().to_lowercase();
    if query.len() < 3 {
        return None;
    }
    ROWS.iter()
        .find(|row| row.words.contains(&query))
        .map(|row| {
            row.title
                .split("{phone}")
                .next()
                .unwrap_or(row.title)
                .trim()
        })
        .filter(|title| !title.is_empty())
}

/// One setting as Settings search and Find anything know it.
pub(crate) struct SettingRow {
    /// An index into [`GROUPS`].
    pub(crate) group: usize,
    /// The row's title; `{phone}` is the phone's name.
    pub(crate) title: &'static str,
    /// Shown only with a paired phone.
    pub(crate) phone: bool,
    /// Words people type for it that the row does not say (never shown).
    pub(crate) words: &'static str,
}

const fn row(group: usize, title: &'static str, phone: bool, words: &'static str) -> SettingRow {
    SettingRow {
        group,
        title,
        phone,
        words,
    }
}

/// Every setting, group by group: the same titles as
/// `testdata/settings_rows.json` (a test keeps the two in step).
pub(crate) const ROWS: [SettingRow; 47] = [
    row(0, "Keep this computer awake while a device is connected", false, "sleep suspend lid closed battery power stay awake caffeine"),
    row(0, "Let the device keep this computer awake", true, "sleep suspend lid battery power stay awake allow"),
    row(0, "Start at login", false, "startup start at login autostart boot launch open automatically restart"),
    row(0, "This computer's name", false, "rename name computer name hostname what devices see"),
    row(0, "Pair another device…", false, "pair add new phone connect second device qr code tablet"),
    row(0, "Style", false, "dark mode light theme night colours colors appearance"),
    row(0, "Accent colour", false, "accent color colour theme highlight blue red green purple pink orange teal amber graphite swatch buttons links selection"),
    row(0, "Serif titles", false, "serif titles headings big names font typeface appearance"),
    row(0, "Compact density", false, "compact density tighter rows small windows spacing appearance"),
    row(0, "Tray icon", false, "status icon top bar panel system tray indicator"),
    row(0, "GNOME extension", false, "top bar menu panel quick settings lock screen"),
    row(0, "Phone in the top bar", false, "top bar panel indicator icon"),
    row(1, "Show {phone}'s notifications here", true, "alerts messages banners reply mirror popups"),
    row(1, "Command alerts", true, "terminal finished done long running command notify notifications"),
    row(1, "Send this computer's notifications to the device", true, "forward desktop notifications alerts apps"),
    row(1, "Send this computer's notifications to {phone}", true, "forward desktop notifications alerts apps this device only own choice"),
    row(1, "Share Do Not Disturb with {phone}", true, "dnd silent quiet mute focus banners notifications"),
    row(1, "Share this computer's clipboard with devices", true, "copy paste sync clipboard text"),
    row(1, "Share the clipboard with {phone}", true, "copy paste sync clipboard text this device only own choice"),
    row(1, "Talk on this computer during calls", true, "bluetooth phone call hands-free handsfree headset speaker microphone sound audio pair"),
    row(1, "Pause music during calls", true, "media player music pause stop audio sound ring phone call"),
    row(1, "Show calls on this computer", true, "phone call incoming answer decline ring bar notification missed calls"),
    row(1, "Show caller names on the lock screen", true, "privacy lock screen locked caller id name number hide show incoming call"),
    row(1, "Ring on this computer", true, "ring sound chime tone phone call volume quiet silent"),
    row(1, "Name callers from {phone}'s contacts", true, "caller id contacts names numbers people who is calling"),
    row(1, "Devices may hear this computer's microphone", true, "mic microphone audio voice record sound listen"),
    row(1, "{phone} may hear this computer's microphone", true, "mic microphone audio voice record sound listen this device only own choice"),
    row(1, "Bucket with {phone}", true, "shared folder files sync drop share"),
    row(1, "Downloads folder", true, "download location save where files go received folder open"),
    row(1, FILE_MANAGER, true, "right click context menu files explorer sidebar nautilus dolphin nemo thunar send to phone file manager open with"),
    row(1, "Accept photos and screenshots from {phone}", true, "photos pictures images gallery camera screenshots automatic files"),
    row(2, "Glide onto {phone}", true, "mouse keyboard pointer cursor trackpad touchpad edge move control screen edge"),
    row(2, "Let the device control mouse and keyboard", true, "remote control share screen screen sharing mouse keyboard trackpad touchpad approve allow permissions"),
    row(2, "Don't ask again on this computer", true, "remember approval permission prompt unattended remote control screen share restart"),
    row(3, "Ask before terminal and screen access", false, "password session password pin lock secure protect screen sharing terminal privacy"),
    row(3, "Terminal access", true, "terminal shell command line console allow permissions"),
    row(3, "Unlock with {phone} nearby", true, "unlock lock screen login password nearby proximity"),
    row(3, "Lock when I walk away with {phone}", true, "lock away leave walk screen lock security"),
    row(3, "Unpair {phone}…", true, "unpair forget remove phone disconnect delete pair"),
    row(4, "Check for updates", false, "update updates new version release check latest upgrade"),
    row(4, "Check automatically", false, "update updates automatic daily background check"),
    row(4, "Update channel", false, "update updates stable beta channel release preview"),
    row(4, "All versions", false, "update updates download changelog release notes github older"),
    row(5, "Connection history", false, "log logs sessions past connections when activity"),
    row(5, "System check", false, "requirements install missing problems troubleshoot diagnose fix permissions"),
    row(5, "Crash reports", false, "logs bug report crash folder problems"),
    row(5, "About", false, "about version credits licence license developer new release notes problem"),
];

/// Whether `title` is `template` with the phone's name in place of `{phone}`.
pub(crate) fn fits(template: &str, title: &str) -> bool {
    match template.split_once("{phone}") {
        Some((head, tail)) => {
            title.len() > head.len() + tail.len()
                && title.starts_with(head)
                && title.ends_with(tail)
        }
        None => template == title,
    }
}

/// What people type, and the setting it must find (Settings search and
/// Find anything both).
#[cfg(test)]
pub(crate) const SYNONYMS: [(&str, &str); 38] = [
    (
        "battery",
        "Keep this computer awake while a device is connected",
    ),
    ("notifications", "Show {phone}'s notifications here"),
    ("lock", "Lock when I walk away with {phone}"),
    ("unlock", "Unlock with {phone} nearby"),
    ("files", "Bucket with {phone}"),
    ("folder", "Downloads folder"),
    ("download location", "Downloads folder"),
    ("keyboard", "Let the device control mouse and keyboard"),
    ("mouse", "Glide onto {phone}"),
    ("trackpad", "Glide onto {phone}"),
    ("screen", "Ask before terminal and screen access"),
    ("share screen", "Let the device control mouse and keyboard"),
    ("dark mode", "Style"),
    ("sound", "Devices may hear this computer's microphone"),
    ("microphone", "Devices may hear this computer's microphone"),
    ("password", "Ask before terminal and screen access"),
    ("pair", "Pair another device…"),
    ("unpair", "Unpair {phone}…"),
    ("forget", "Unpair {phone}…"),
    ("rename", "This computer's name"),
    ("startup", "Start at login"),
    ("start at login", "Start at login"),
    ("privacy", "Ask before terminal and screen access"),
    ("permissions", "Terminal access"),
    ("gallery", "Accept photos and screenshots from {phone}"),
    ("pictures", "Accept photos and screenshots from {phone}"),
    ("touchpad", "Glide onto {phone}"),
    ("copy paste", "Share this computer's clipboard with devices"),
    ("alerts", "Show {phone}'s notifications here"),
    ("calls", "Show calls on this computer"),
    ("shell", "Terminal access"),
    ("remove phone", "Unpair {phone}…"),
    ("contacts", "Name callers from {phone}'s contacts"),
    ("computer", "This computer's name"),
    ("version", "Check for updates"),
    ("beta", "Update channel"),
    ("upgrade", "Check for updates"),
    ("logs", "Crash reports"),
];

/// The search words of the row titled `title` ("" for one not in [`ROWS`]).
pub(crate) fn keywords_of(title: &str) -> &'static str {
    ROWS.iter()
        .find(|row| fits(row.title, title))
        .map_or("", |row| row.words)
}

/// The six sections of Settings, in the order the phone uses too
/// (`testdata/settings_rows.json`, spec "Settings in 6 sections"): each is
/// the old groups folded in order. This device = Connection + Appearance;
/// Sharing = Notifications, Clipboard, Calls, Sound and Files; Screen and
/// control = Control; Privacy and security; Updates; Advanced.
pub(crate) const GROUPS: [&str; 6] = [
    "This device",
    "Sharing",
    "Screen and control",
    "Privacy and security",
    "Updates",
    "Advanced",
];

/// The six sections of Settings, in order: the index into [`GROUPS`], the
/// glyph and the one line the list shows under the title.
pub(crate) const PAGES: [(usize, &str, &str); 6] = [
    (
        0,
        "desklink-device-desktop-symbolic",
        "Stay awake, start at login, style, tray icon",
    ),
    (
        1,
        "desklink-share-symbolic",
        "Notifications, clipboard, calls, sound, files",
    ),
    (2, "desklink-mouse-symbolic", "Glide and remote control"),
    (
        3,
        "desklink-lock-symbolic",
        "Password, terminals, unlock, unpair",
    ),
    (4, "desklink-refresh-symbolic", "Check for updates, channel"),
    (
        5,
        "desklink-tune-symbolic",
        if RELAY_ENABLED {
            "Away from home, history, checks"
        } else {
            "History, checks, crash reports, about"
        },
    ),
];

/// What a section is set to now, in one short line for its card.
pub(crate) fn section_status(
    index: usize,
    settings: &AppSettings,
    device: &DeviceView,
    glide: &crate::device_links::glide::Status,
) -> String {
    use crate::device_links::glide::Availability;
    let on = |value: bool| if value { "on" } else { "off" };
    match index {
        0 => format!(
            "{} · {} style",
            if settings.start_at_login.unwrap_or(true) {
                "Starts at login"
            } else {
                "Does not start at login"
            },
            match crate::window::ui_kit::accent::load_appearance().as_str() {
                "light" => "Light",
                "dark" => "Dark",
                _ => "System",
            }
        ),
        1 => format!(
            "Notifications {} · Clipboard {}",
            on(settings.shows_notifications(&device.id)),
            on(settings.clipboard_sync)
        ),
        2 => match glide.availability {
            Availability::Available => "Glide is available".to_string(),
            Availability::Checking => "Checking Glide…".to_string(),
            Availability::PortalStale => "Glide is waiting for a restart".to_string(),
            Availability::Unavailable(_) => "Glide is not available here".to_string(),
        },
        3 => format!("Terminal access is {}", on(device.terminal_access)),
        4 => if settings.update_check {
            "Checks for updates by itself"
        } else {
            "Checks only when you ask"
        }
        .to_string(),
        _ => String::new(),
    }
}

/// Whether a setting whose words are `text` is what `query` asks for: it holds every word of it.
pub(crate) fn holds(text: &str, query: &str) -> bool {
    let text = text.to_lowercase();
    query
        .to_lowercase()
        .split_whitespace()
        .all(|word| text.contains(word))
}

/// The parts of a section that has several, in the order they are built.
pub(crate) fn parts_of(section: usize) -> Vec<&'static str> {
    PARTS[section]
        .iter()
        .map(|part| part.title)
        .filter(|title| !title.is_empty())
        .collect()
}

/// A link to `section` ([`GROUPS`]) or, with `part` one of its
/// [`parts_of`], to that part: the one number `Target::Settings` and
/// [`show_group`] carry. A part nobody built is the section itself.
pub(crate) fn deep(section: usize, part: &str) -> usize {
    match parts_of(section).iter().position(|p| *p == part) {
        Some(part) => section | ((part + 1) << 8),
        None => {
            debug_assert!(false, "no part {part} in section {section}");
            section
        }
    }
}

/// The first row of the part a link made by [`deep`] leads to.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn first_row(link: usize) -> Option<&'static str> {
    let title = *parts_of(section_of(link)).get((link >> 8).checked_sub(1)?)?;
    PARTS[section_of(link)]
        .iter()
        .find(|part| part.title == title)?
        .rows
        .first()
        .copied()
}

/// The section of a link made by [`deep`] (or a plain section index).
pub(crate) fn section_of(link: usize) -> usize {
    link & 0xff
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A row in [`PARTS`] is a switch, a step or one a window draws; every switch has one place.
    #[test]
    fn every_switch_has_one_place_and_a_line_people_can_search() {
        let placed: Vec<&str> = PARTS
            .iter()
            .flat_map(|section| section.iter())
            .flat_map(|part| part.rows.iter().copied())
            .collect();
        for kind in SWITCHES {
            assert_eq!(
                placed.iter().filter(|key| **key == kind.key).count(),
                1,
                "{}",
                kind.key
            );
            assert!(
                ROWS.iter().any(|row| row.title == kind.title),
                "{}: no search words",
                kind.title
            );
        }
    }

    /// One phrase has no full stop, sentences do: mixed, the page reads as unfinished.
    #[test]
    fn a_line_ends_with_a_full_stop_only_when_it_is_sentences() {
        let rows = PARTS.iter().flat_map(|parts| parts.iter());
        let rows = rows.flat_map(|part| part.rows);
        let mut lines: Vec<String> = rows.map(|key| said(key, "Pixel").line).collect();
        lines.extend(SWITCHES.iter().map(|kind| kind.line.to_string()));
        for line in lines {
            assert_eq!(line.ends_with('.'), line.contains(". "), "{line}");
        }
    }

    #[test]
    fn a_switch_is_named_for_its_device_and_says_why_it_cannot_be_had() {
        let settings = AppSettings::default();
        let info = crate::device_links::device_info::DeviceInfo::local("p".into(), "Studio".into());
        let mut device = DeviceView::from_info(&info, String::new(), true);
        device.peer_caps = vec!["screen.share".into()];
        let terminal = switch("terminal", &settings, Some(&device)).unwrap();
        assert!(terminal.blocked);
        assert_eq!(terminal.line, "Not available on Studio");
        let names = switch("names", &settings, Some(&device)).unwrap();
        assert_eq!(names.title, "Name callers from Studio's contacts");
        assert!(!names.blocked);
        assert!(switch("no such", &settings, None).is_none());
        assert!(matches!(
            command("gallery", "p", true),
            Some(DaemonCommand::SetGalleryAccept(id, true)) if id == "p"
        ));
    }
}
