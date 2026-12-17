//! The tray menu's contents and what its entries do: everything the GNOME
//! extension offers, on any desktop with a tray (KDE, Xfce, Cinnamon, Sway
//! with a bar, GNOME with an AppIndicator extension). The same actions are in
//! the application window.

use gtk::gio;
use gtk::prelude::*;

use crate::application::DesklinkApplication;
use crate::device_links::config::AppSettings;
use crate::device_links::daemon::DaemonCommand;
use crate::device_links::device::DeviceView;
use crate::device_links::transfer_log::LoggedFile;
use crate::tray::TrayEntry;

/// Recent files the menu lists.
const RECENT: usize = 5;

/// "Connected · 82% · charging", "last seen 14:02", "Connecting…".
pub(crate) fn status_words(device: &DeviceView) -> String {
    if device.feature_transport_ready && device.quiet {
        return "Checking connection…".to_string();
    }
    if device.feature_transport_ready {
        let mut parts = vec!["Connected".to_string()];
        if let Some(battery) = device.battery_status.as_ref() {
            parts.push(format!("{}%", battery.current_charge));
            if battery.is_charging {
                parts.push("charging".to_string());
            }
        }
        return parts.join(" · ");
    }
    if device.was_reinstalled() {
        return "Reset or reinstalled · Pair again or Remove".to_string();
    }
    if device.gave_up() {
        return "Can't reach · Try again".to_string();
    }
    if matches!(
        device.status,
        crate::device_links::device::DeviceStatus::Paired
    ) {
        return "Connecting…".to_string();
    }
    crate::window::last_seen_words(device).unwrap_or_else(|| "Not connected".to_string())
}

/// "Incoming call: Alice", "On a call with Alice" — no timer, so the menu
/// is not rebuilt every second.
fn call_line(status: &crate::device_links::device::CallStatus) -> String {
    use crate::device_links::device::CallState;
    let call = status.primary();
    let caller = call.caller();
    match call.state {
        CallState::Ringing if call.incoming => format!("Incoming call: {caller}"),
        CallState::Ringing | CallState::Dialing => format!("Calling {caller}…"),
        CallState::Held => format!("On hold: {caller}"),
        CallState::Talking if status.muted => format!("On a call with {caller} (muted)"),
        CallState::Talking => format!("On a call with {caller}"),
    }
}

/// The heading of a phone's section: "realme 14 5G · Connected · 82% ⚡".
fn header_words(device: &DeviceView) -> String {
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
    match crate::device_links::fix_ask::attention(devices) {
        Some(attention) => format!("{attention}\n{}", lines.join("\n")),
        None => lines.join("\n"),
    }
}

fn device_icon(device: &DeviceView) -> &'static str {
    match device.device_type.as_str() {
        "tablet" => "tablet-symbolic",
        "laptop" | "desktop" => "computer-symbolic",
        _ => "phone-symbolic",
    }
}

/// A file's symbolic icon by its type (from the name; nothing is read): the
/// generic family ("image-x-generic"), which every icon theme has.
fn file_icon(name: &str) -> String {
    let (content_type, _) = gio::content_type_guess(Some(name), &[]);
    let generic = gio::content_type_get_generic_icon_name(&content_type)
        .map(|name| name.to_string())
        .unwrap_or_else(|| "text-x-generic".to_string());
    format!("{generic}-symbolic")
}

fn call_icon(action: &str) -> &'static str {
    match action {
        "answer" => "call-start-symbolic",
        "silence" => "audio-volume-muted-symbolic",
        "mute" => "microphone-sensitivity-muted-symbolic",
        "unmute" => "audio-input-microphone-symbolic",
        _ => "call-stop-symbolic",
    }
}

/// The tray icon, one of four states: a phone using this computer or
/// waiting on an answer (attention), a phone connected, a phone being
/// reached (connecting), or none (offline).
pub(crate) fn tray_icon(devices: &[DeviceView]) -> &'static str {
    let phones = || devices.iter().filter(|device| device.trusted);
    let asking = !ask_rows(devices, &crate::device_links::asks::incoming()).is_empty();
    if asking || phones().any(|device| crate::application::session_line(device).is_some()) {
        crate::tray::ICON_LIVE
    } else if phones().any(|device| device.feature_transport_ready) {
        crate::tray::ICON_CONNECTED
    } else if phones().any(|device| {
        matches!(
            device.status,
            crate::device_links::device::DeviceStatus::Paired
        )
    }) {
        crate::tray::ICON_CONNECTING
    } else {
        crate::tray::ICON_OFFLINE
    }
}

/// Longest title the Now playing row shows.
const TITLE_MAX: usize = 32;

/// `text` cut to `max` characters, with an ellipsis when it was longer.
fn ellipsize(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut cut: String = text.chars().take(max.saturating_sub(1)).collect();
    cut.truncate(cut.trim_end().len());
    cut.push('…');
    cut
}

/// A connected phone's top-level entries: its call, primary actions, and
/// one Now playing row.
fn phone_primary(phone: &DeviceView, settings: &AppSettings) -> Vec<TrayEntry> {
    let mut menu = Vec::new();
    if let Some(status) = phone.call_status.as_ref() {
        menu.push(TrayEntry::Label(call_line(status)));
        for (action, label, ..) in crate::window::calls::buttons(status) {
            menu.push(
                TrayEntry::action(label, format!("call-{action}:{}", phone.id))
                    .icon(call_icon(action)),
            );
        }
    }
    if let Some(why) = crate::device_links::glide::why_for(phone, settings) {
        use crate::device_links::glide::WhyFix;
        menu.push(TrayEntry::Label(why.words.clone()));
        let fix = match why.fix {
            WhyFix::None => None,
            WhyFix::Reconnect => Some(("Try again", "reconnect")),
            WhyFix::AskGlide => Some(("Ask on phone", "ask-glide")),
            WhyFix::AskControl => Some(("Ask on phone", "ask-control")),
            WhyFix::TurnOnAgain => Some(("Turn on again", "glide-again")),
        };
        if let Some((label, verb)) = fix {
            menu.push(TrayEntry::action(label, format!("{verb}:{}", phone.id)));
        }
    }
    // The phone's screen here (it still has to agree), as in the top bar.
    if crate::window::can_send_feature(
        phone,
        crate::device_links::packet::PACKET_TYPE_MOUSEPAD_REQUEST,
    ) {
        menu.push(
            TrayEntry::action(
                "Phone screen".to_string(),
                format!("show-screen:{}", phone.id),
            )
            .icon("video-display-symbolic"),
        );
    }
    menu.push(
        TrayEntry::action("Send files", format!("send-files:{}", phone.id))
            .icon("document-send-symbolic"),
    );
    menu.push(
        TrayEntry::action("Clipboard", format!("send-clipboard:{}", phone.id))
            .icon("edit-paste-symbolic"),
    );
    menu.push(
        TrayEntry::action("Ring", format!("ring:{}", phone.id)).icon("audio-volume-high-symbolic"),
    );
    menu.push(
        TrayEntry::action("Lock", format!("lock:{}", phone.id)).icon("system-lock-screen-symbolic"),
    );
    if let Some(media) = phone
        .media_status
        .as_ref()
        .filter(|media| !media.title.is_empty())
    {
        let title = ellipsize(&media.title, TITLE_MAX);
        menu.push(
            TrayEntry::action(
                format!("Now playing: {title}"),
                format!("media-play-pause:{}", phone.id),
            )
            .icon(if media.is_playing {
                "media-playback-pause-symbolic"
            } else {
                "media-playback-start-symbolic"
            }),
        );
    }
    menu
}

/// The phone-specific part of More: next track, insert, files, sound,
/// notifications.
fn phone_more(phone: &DeviceView) -> Vec<TrayEntry> {
    let mut menu = Vec::new();
    if phone
        .media_status
        .as_ref()
        .is_some_and(|media| !media.title.is_empty())
    {
        menu.push(
            TrayEntry::action("Next track", format!("media-next:{}", phone.id))
                .icon("media-skip-forward-symbolic"),
        );
    }
    // Insert from the device (F3, C2): a photo, a scan, text, a QR code into
    // whatever is open here, without the window.
    // Insert and Sound share the screen capability, as in the window (AV3).
    let screen = crate::window::can_use_feature(
        phone,
        crate::device_links::packet::PACKET_TYPE_MOUSEPAD_REQUEST,
    );
    if phone.feature_transport_ready && screen {
        menu.push(TrayEntry::Submenu {
            label: format!(
                "Insert from {}",
                crate::peer_words::peer_noun(&phone.device_type)
            ),
            children: crate::window::insert::offered(&phone.id)
                .map(|(index, (_, _, label, icon))| {
                    TrayEntry::action(*label, format!("insert-{index}:{}", phone.id)).icon(icon)
                })
                .collect(),
            icon: "camera-photo-symbolic".into(),
        });
    }
    // Sound both ways (F1), then the Bucket (F8b): one submenu each, so More stays short.
    if phone.feature_transport_ready && screen {
        let sound = phone.sound.clone().unwrap_or_default();
        let children = [
            (
                "desk-sound",
                sound.sending.is_some(),
                format!("Play this computer's sound on {}", phone.name),
                "audio-speakers-symbolic",
            ),
            (
                "phone-mic",
                sound.hearing.as_deref() == Some("mic"),
                format!("Use {} as microphone", phone.name),
                "audio-input-microphone-symbolic",
            ),
        ]
        .into_iter()
        .map(|(what, on, label, icon)| TrayEntry::Toggle {
            label,
            action: format!("{what}-{}:{}", if on { "off" } else { "on" }, phone.id),
            on,
            icon: icon.into(),
        })
        .collect();
        menu.push(TrayEntry::Submenu {
            label: "Sound".into(),
            children,
            icon: "audio-speakers-symbolic".into(),
        });
    }
    let mut files = Vec::new();
    if let Some(summary) = crate::bucket_progress::summary(&phone.id) {
        files.push(TrayEntry::Label(summary.line()));
    }
    if crate::device_links::folders::bucket_on(&phone.id) {
        files.push(
            TrayEntry::action("Open files", format!("open-bucket:{}", phone.id))
                .icon("folder-symbolic"),
        );
    }
    if !files.is_empty() {
        menu.push(TrayEntry::Submenu {
            label: "Files".into(),
            children: files,
            icon: "folder-symbolic".into(),
        });
    }
    menu
}

/// "Notifications (n)" for a phone with some shown here: last of its group in More.
fn notifications_entry(phone: &DeviceView, settings: &AppSettings) -> Option<TrayEntry> {
    let unread = phone.notifications.len();
    (unread > 0 && settings.shows_notifications(&phone.id)).then(|| {
        TrayEntry::action(
            format!("Notifications ({unread})"),
            format!("notifications:{}", phone.id),
        )
        .icon("preferences-system-notifications-symbolic")
    })
}

/// The whole menu: each phone (status, call, actions, music, notifications),
/// what is live here, this computer's switches, recent files, the app.
/// The phones' asks waiting here, as one line each ("Pixel asks to open
/// terminals on this computer"), oldest first.
pub(crate) fn ask_lines(devices: &[DeviceView]) -> Vec<String> {
    ask_rows(devices, &crate::device_links::asks::incoming())
        .into_iter()
        .map(|(line, _, _)| line)
        .collect()
}

/// `(line, device, key)` for each ask from a paired phone (tested).
pub(crate) fn ask_rows(
    devices: &[DeviceView],
    asks: &[crate::device_links::asks::Incoming],
) -> Vec<(String, String, &'static str)> {
    asks.iter()
        .filter_map(|ask| {
            let phone = devices
                .iter()
                .find(|device| device.trusted && device.id == ask.device)?;
            let line = crate::device_links::asks::prompt(&phone.name, ask.key)?;
            Some((line, ask.device.clone(), ask.key))
        })
        .collect()
}

/// The asks at the top of the menu: what is asked, Allow, Not now. The
/// menu works where notifications show no buttons.
fn ask_entries(rows: &[(String, String, &'static str)]) -> Vec<TrayEntry> {
    let mut menu = Vec::new();
    for (line, device, key) in rows {
        menu.push(TrayEntry::Header {
            label: line.clone(),
            icon: "dialog-question-symbolic".into(),
        });
        menu.push(
            TrayEntry::action("Allow", format!("ask-allow:{device}|{key}"))
                .icon("emblem-ok-symbolic"),
        );
        menu.push(TrayEntry::action(
            "Not now",
            format!("ask-decline:{device}|{key}"),
        ));
    }
    if !menu.is_empty() {
        menu.push(TrayEntry::Separator);
    }
    menu
}

pub(crate) fn entries(
    devices: &[DeviceView],
    settings: &AppSettings,
    recent: &[LoggedFile],
    hand_off: bool,
) -> Vec<TrayEntry> {
    let mut menu = ask_entries(&ask_rows(devices, &crate::device_links::asks::incoming()));
    let phones: Vec<&DeviceView> = devices.iter().filter(|device| device.trusted).collect();
    if phones.is_empty() {
        menu.push(TrayEntry::Header {
            label: "No device paired".into(),
            icon: "phone-symbolic".into(),
        });
        menu.push(TrayEntry::Separator);
    }
    // One row per phone. The first connected phone is the selected one: its
    // header, then its actions here; every other connected phone collapses
    // to one submenu row with the primary actions.
    let first_ready = phones
        .iter()
        .position(|phone| phone.feature_transport_ready);
    for (index, phone) in phones.iter().enumerate() {
        let header = header_words(phone);
        let icon = device_icon(phone).to_string();
        if !phone.feature_transport_ready {
            menu.push(TrayEntry::Header {
                label: header,
                icon,
            });
            // Glide set for it waits: said where the person looks (the gave-up row below carries Try again).
            if !phone.gave_up() {
                if let Some(why) = crate::device_links::glide::why_for(phone, settings) {
                    menu.push(TrayEntry::Label(why.words));
                }
            }
            // The ladder gave up: the way to act on "Try again".
            if let Some(error) = phone
                .last_error
                .as_deref()
                .filter(|error| crate::device_links::webrtc::coordinator::is_unavailable(error))
            {
                menu.push(TrayEntry::Label(error.to_string()));
                menu.push(
                    TrayEntry::action("Try again", format!("reconnect:{}", phone.id))
                        .icon("view-refresh-symbolic"),
                );
            }
        } else if Some(index) == first_ready {
            menu.push(TrayEntry::Header {
                label: header,
                icon,
            });
            menu.extend(phone_primary(phone, settings));
        } else {
            let mut children = phone_primary(phone, settings);
            children.push(TrayEntry::Separator);
            children.push(
                TrayEntry::action("Settings…", format!("settings:{}", phone.id))
                    .icon("emblem-system-symbolic"),
            );
            menu.push(TrayEntry::Submenu {
                label: header,
                children,
                icon,
            });
        }
    }
    if !phones.is_empty() {
        menu.push(TrayEntry::Separator);
    }

    let live: Vec<(&DeviceView, String)> = phones
        .iter()
        .filter_map(|phone| crate::application::session_line(phone).map(|line| (*phone, line)))
        .collect();
    for (phone, line) in &live {
        menu.push(TrayEntry::Label(format!("● {line}")));
        menu.push(
            TrayEntry::action(
                format!("End {}", phone.name),
                format!("end-sessions:{}", phone.id),
            )
            .icon("process-stop-symbolic"),
        );
    }
    if live.len() > 1 {
        menu.push(
            TrayEntry::action("End everything", "end-sessions:").icon("process-stop-symbolic"),
        );
    }
    if !live.is_empty() {
        menu.push(TrayEntry::Separator);
    }

    let mut more = Vec::new();
    if let Some(phone) = first_ready.map(|index| phones[index]) {
        more.extend(phone_more(phone));
    }
    if !recent.is_empty() {
        more.push(TrayEntry::Submenu {
            label: "Recent files".into(),
            icon: "document-open-recent-symbolic".into(),
            children: recent
                .iter()
                .take(RECENT)
                .map(|file| {
                    TrayEntry::action(
                        if file.incoming {
                            format!("{} · from {}", file.name, file.device_name)
                        } else {
                            format!("{} · to {}", file.name, file.device_name)
                        },
                        format!("open-file:{}", file.path.to_string_lossy()),
                    )
                    .icon(&file_icon(&file.name))
                })
                .collect(),
        });
    }
    // Snippets (F6): copied on click. And a new note, from anywhere.
    let snippets = crate::device_links::notes::snippets();
    if !snippets.is_empty() {
        more.push(TrayEntry::Submenu {
            label: "Snippets".into(),
            icon: "view-pin-symbolic".into(),
            children: snippets
                .iter()
                .take(SNIPPETS)
                .map(|snippet| {
                    TrayEntry::action(snippet.label(), format!("copy-snippet:{}", snippet.id))
                        .icon("edit-copy-symbolic")
                })
                .collect(),
        });
    }
    if !phones.is_empty() {
        more.push(TrayEntry::action("New note", "new-note").icon("document-edit-symbolic"));
    }
    if let Some(phone) = first_ready.map(|index| phones[index]) {
        more.extend(notifications_entry(phone, settings));
    }
    // This computer's own switches.
    more.push(TrayEntry::Separator);
    more.push(TrayEntry::Toggle {
        label: "Keep awake".into(),
        action: if settings.stay_awake {
            "keep-awake-off"
        } else {
            "keep-awake-on"
        }
        .into(),
        on: settings.stay_awake,
        icon: "weather-clear-night-symbolic".into(),
    });
    more.push(TrayEntry::Toggle {
        label: clipboard_label(&phones, settings),
        action: if settings.clipboard_sync {
            "clipboard-off"
        } else {
            "clipboard-on"
        }
        .into(),
        on: settings.clipboard_sync,
        icon: "edit-copy-symbolic".into(),
    });
    if hand_off {
        more.push(TrayEntry::action("Lock and hand off", "lock-hand-off").icon("send-to-symbolic"));
    }
    let settings_phone = first_ready
        .map(|index| phones[index])
        .or_else(|| phones.first().copied());
    if let Some(phone) = settings_phone {
        more.push(TrayEntry::Separator);
        more.push(
            TrayEntry::action("Settings", format!("settings:{}", phone.id))
                .icon("emblem-system-symbolic"),
        );
    }
    more.extend(pause_entry(&phones, settings));
    menu.push(TrayEntry::Submenu {
        label: "More".into(),
        icon: "view-more-symbolic".into(),
        children: more,
    });
    // The footer: the app and Quit; everything else is in More.
    menu.push(TrayEntry::Separator);
    menu.push(TrayEntry::action("Open DeskLink", "open").icon("focus-windows-symbolic"));
    menu.push(TrayEntry::action("Quit", "quit").icon("application-exit-symbolic"));
    menu
}

/// "Pause notifications" (or "Resume") for the first connected phone: the
/// top bar's footer button, the same per-phone switch. It sits in More.
/// CLIPBOARD-12e: the switch is the default for phones; a phone with its own
/// choice that differs is why the row says so.
fn clipboard_label(phones: &[&DeviceView], settings: &AppSettings) -> String {
    if phones
        .iter()
        .any(|phone| settings.shares_clipboard_with(&phone.id) != settings.clipboard_sync)
    {
        "Clipboard sync (differs per device)".into()
    } else {
        "Clipboard sync".into()
    }
}

fn pause_entry(phones: &[&DeviceView], settings: &AppSettings) -> Option<TrayEntry> {
    let phone = phones.iter().find(|phone| phone.feature_transport_ready)?;
    let shown = settings.shows_notifications(&phone.id);
    Some(if shown {
        TrayEntry::action(
            "Pause notifications",
            format!("notifications-off:{}", phone.id),
        )
        .icon("notifications-disabled-symbolic")
    } else {
        TrayEntry::action(
            "Resume notifications",
            format!("notifications-on:{}", phone.id),
        )
        .icon("preferences-system-notifications-symbolic")
    })
}

/// How many snippets the menu lists.
const SNIPPETS: usize = 12;

/// Puts snippet `id` on this computer's clipboard.
pub(crate) fn copy_snippet(id: &str) {
    match crate::device_links::notes::snippets()
        .into_iter()
        .find(|snippet| snippet.id == id)
    {
        Some(snippet) => crate::platform::Platform::current()
            .clipboard
            .set_text_from_peer(&snippet.text),
        None => debug_log!("[DeskLink] No snippet {id} to copy"),
    }
}

/// Runs a menu entry's action.
pub(crate) fn run(app: &DesklinkApplication, action: &str) {
    let (verb, target) = action.split_once(':').unwrap_or((action, ""));
    let Some(daemon) = app.daemon_handle() else {
        return;
    };
    let target = target.to_string();
    match verb {
        "ring" => daemon.send(DaemonCommand::SendFindPhone(target)),
        "call-answer" | "call-decline" | "call-silence" | "call-end" | "call-mute"
        | "call-unmute" => daemon.send(DaemonCommand::Telephony(
            target,
            verb.trim_start_matches("call-").to_string(),
            None,
        )),
        "lock" => daemon.send(DaemonCommand::SendLockRequest(target, true)),
        "glide-again" => crate::device_links::glide::ask_again(),
        "ask-glide" => {
            crate::device_links::asks::ask_phone(&target, "glide", true);
        }
        "ask-control" => {
            crate::device_links::asks::ask_phone(&target, "control", true);
        }
        verb if verb.starts_with("insert-") => {
            let capture = verb
                .trim_start_matches("insert-")
                .parse::<usize>()
                .ok()
                .and_then(|index| crate::window::insert::CAPTURES.get(index));
            if let Some((kind, destination, _, _)) = capture {
                daemon.send(DaemonCommand::Capture(
                    target,
                    (*kind).into(),
                    (*destination).into(),
                ));
            }
        }
        "desk-sound-on" | "desk-sound-off" | "phone-mic-on" | "phone-mic-off" => {
            let (what, state) = verb.rsplit_once('-').unwrap_or((verb, "off"));
            daemon.send(DaemonCommand::Sound(target, what.into(), state == "on"))
        }
        "send-clipboard" => daemon.send(DaemonCommand::SendClipboard(target)),
        "send-files" => {
            let name = daemon
                .devices()
                .into_iter()
                .find(|device| device.id == target)
                .map(|device| device.name)
                .unwrap_or_default();
            crate::shell_dbus::pick_and_send_files(app, &target, &name);
        }
        "show-screen" => {
            // The phone still has to agree to share; the dialog says so.
            let window = app.main_window();
            window.present();
            crate::remote_control::show_remote_control_dialog(
                daemon,
                target,
                window.upcast_ref::<gtk::Window>(),
            );
        }
        "settings" => {
            let window = app.main_window();
            window.present();
            window.show_device(&target);
            window.show_page("settings");
        }
        "notifications" => {
            let window = app.main_window();
            window.present();
            window.show_device(&target);
            window.show_page("notifications");
        }
        "notifications-off" | "notifications-on" => daemon.send(
            DaemonCommand::SetShowNotifications(target, verb == "notifications-on"),
        ),
        "end-sessions" => app.activate_action("end-sessions", Some(&target.to_variant())),
        "open-bucket" => app.activate_action("open-bucket", Some(&target.to_variant())),
        "reconnect" => daemon.send(DaemonCommand::Reconnect(target)),
        "ask-allow" | "ask-decline" => {
            if let Some((device, key)) = target.split_once('|') {
                app.answer_ask(device, key, verb == "ask-allow");
            }
        }
        "keep-awake-on" | "keep-awake-off" => {
            daemon.send(DaemonCommand::SetStayAwake(verb == "keep-awake-on"))
        }
        "clipboard-on" | "clipboard-off" => {
            daemon.send(DaemonCommand::SetClipboardSync(verb == "clipboard-on"))
        }
        "media-play-pause" | "media-next" => {
            let player = daemon
                .devices()
                .into_iter()
                .find(|device| device.id == target)
                .and_then(|device| device.media_status)
                .map(|media| media.player);
            if let Some(player) = player {
                let action = if verb == "media-next" {
                    "Next"
                } else {
                    "PlayPause"
                };
                daemon.send(DaemonCommand::SendMprisAction(
                    target,
                    player,
                    action.into(),
                ));
            }
        }
        "lock-hand-off" => app.activate_action("lock-hand-off", None),
        "copy-snippet" => copy_snippet(&target),
        "new-note" => {
            let window = app.main_window();
            window.present();
            window.new_note();
        }
        "open-file" => {
            // Only a file the menu offered (a recent one), never any path.
            let offered = crate::device_links::transfer_log::recent()
                .iter()
                .take(RECENT)
                .any(|file| file.path.to_string_lossy() == target);
            if offered {
                let uri = gio::File::for_path(&target).uri();
                if gio::AppInfo::launch_default_for_uri(&uri, gio::AppLaunchContext::NONE).is_err()
                {
                    // No path: file names are personal data.
                    eprintln!("[DeskLink] Could not open a received file");
                    crate::device_links::webrtc::capture::notify(
                        crate::device_links::daemon::DaemonEvent::DeskNotice {
                            message: "Could not open the file".into(),
                        },
                    );
                }
            }
        }
        "quit" => app.quit(),
        _ => app.activate(),
    }
}

#[cfg(test)]
pub(crate) fn test_phone(id: &str, ready: bool) -> DeviceView {
    tests::phone(id, ready)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_links::device::{BatteryStatus, DeviceStatus};
    use crate::device_links::device_info::DeviceInfo;

    pub(crate) fn phone(id: &str, ready: bool) -> DeviceView {
        let info = DeviceInfo {
            id: id.into(),
            name: format!("Phone {id}"),
            device_type: "phone".into(),
            protocol_version: 9,
            // The screen capability: Insert and Sound need it (AV3).
            incoming_capabilities: vec![
                crate::device_links::packet::PACKET_TYPE_MOUSEPAD_REQUEST.to_string()
            ],
            outgoing_capabilities: Vec::new(),
            caps: Vec::new(),
            instance_id: None,
            app_version: None,
        };
        let mut device = DeviceView::from_info(&info, "10.0.0.2".into(), true);
        device.feature_transport_ready = ready;
        device.status = if ready {
            DeviceStatus::Paired
        } else {
            DeviceStatus::Unreachable
        };
        device
    }

    fn actions(menu: &[TrayEntry]) -> Vec<String> {
        menu.iter()
            .flat_map(|entry| match entry {
                TrayEntry::Action {
                    action,
                    enabled: true,
                    ..
                }
                | TrayEntry::Toggle { action, .. } => vec![action.clone()],
                TrayEntry::Submenu { children, .. } => actions(children),
                _ => Vec::new(),
            })
            .collect()
    }

    /// A locked phone that Glide is set to: the step, as a line, until it
    /// reports allowed again.
    #[test]
    fn the_tray_says_to_unlock_a_locked_glide_phone() {
        let id = format!("tray-glide-{}", uuid::Uuid::new_v4().simple());
        let settings = AppSettings {
            glide: Some(crate::device_links::glide::GlideSetting {
                device: id.clone(),
                edge: crate::device_links::glide::Edge::Right,
            }),
            ..AppSettings::default()
        };
        let line = TrayEntry::Label(format!("Unlock Phone {id} to use Glide"));
        let tray = || entries(&[phone(&id, true)], &settings, &[], false);
        let report = |body: serde_json::Value| {
            let mut packet = crate::device_links::packet::NetworkPacket::new("x");
            if let serde_json::Value::Object(map) = body {
                packet.body.extend(map);
            }
            crate::device_links::glide::on_phone_packet(&id, &packet);
        };
        report(serde_json::json!({"allowed": false, "reason": "locked"}));
        assert!(tray().contains(&line));
        report(serde_json::json!({"allowed": true}));
        assert!(!tray().contains(&line), "cleared once allowed");
        crate::device_links::glide::forget_phone(&id);
    }

    /// GL5: a Glide that ended with the person here says so and offers the click.
    #[test]
    fn the_tray_offers_turn_on_again_for_a_paused_glide() {
        let id = format!("tray-paused-{}", uuid::Uuid::new_v4().simple());
        let settings = AppSettings {
            glide: Some(crate::device_links::glide::GlideSetting {
                device: id.clone(),
                edge: crate::device_links::glide::Edge::Right,
            }),
            ..AppSettings::default()
        };
        crate::device_links::glide::set_status_for_test(|status| {
            status.problem = Some(
                crate::device_links::glide_consent::Why::Closed
                    .words()
                    .to_string(),
            );
            status.can_ask_again = true;
        });
        let mut report = crate::device_links::packet::NetworkPacket::new(
            crate::device_links::packet::PACKET_TYPE_SHARE_INPUT_DEVICES,
        );
        report.set("allowed", true);
        crate::device_links::glide::on_phone_packet(&id, &report);
        let tray = entries(&[phone(&id, true)], &settings, &[], false);
        crate::device_links::glide::forget_phone(&id);
        crate::device_links::glide::set_status_for_test(|status| {
            status.problem = None;
            status.can_ask_again = false;
        });
        assert!(tray.contains(&TrayEntry::Label(
            crate::device_links::glide_consent::Why::Closed
                .words()
                .to_string()
        )));
        assert!(actions(&tray)
            .iter()
            .any(|action| action == &format!("glide-again:{id}")));
    }

    /// A phone's ask waits in the tray too (where notifications show no
    /// buttons): the line, Allow and Not now, for a paired phone only; and it
    /// is a line, so the indicator asks for attention.
    #[test]
    fn the_clipboard_row_says_when_a_phone_differs() {
        let mut settings = AppSettings::default();
        let a = phone("clip-a", true);
        assert_eq!(clipboard_label(&[&a], &settings), "Clipboard sync");
        settings.set_peer_pref(
            "clip-a",
            crate::device_links::config::PeerPref::Clipboard,
            !settings.clipboard_sync,
        );
        assert_eq!(
            clipboard_label(&[&a], &settings),
            "Clipboard sync (differs per device)"
        );
    }

    #[test]
    fn a_phones_ask_is_answered_from_the_tray() {
        let asks = vec![crate::device_links::asks::Incoming {
            device: "tray-ask".into(),
            key: "terminalAccess",
            at: std::time::Instant::now(),
        }];
        let rows = ask_rows(&[phone("tray-ask", true)], &asks);
        assert_eq!(
            rows,
            vec![(
                "Phone tray-ask asks to open terminals on this computer".to_string(),
                "tray-ask".to_string(),
                "terminalAccess"
            )]
        );
        let menu = actions(&ask_entries(&rows));
        assert_eq!(
            menu,
            vec![
                "ask-allow:tray-ask|terminalAccess".to_string(),
                "ask-decline:tray-ask|terminalAccess".to_string()
            ]
        );
        let mut stranger = phone("tray-ask", true);
        stranger.trusted = false;
        assert!(
            ask_rows(&[stranger], &asks).is_empty(),
            "paired phones only"
        );
        assert!(ask_entries(&[]).is_empty());
    }

    /// C2: the tray reaches "insert from phone" without the window, for a
    /// connected phone only.
    #[test]
    fn the_tray_offers_insert_from_phone_when_connected() {
        let tray =
            |device: DeviceView| actions(&entries(&[device], &AppSettings::default(), &[], false));
        let connected = tray(phone("tray-insert", true));
        for index in 0..crate::window::insert::CAPTURES.len() {
            assert!(connected.contains(&format!("insert-{index}:tray-insert")));
        }
        assert!(!tray(phone("tray-insert", false))
            .iter()
            .any(|action| action.starts_with("insert-")));
    }

    /// AV3: a phone whose handover lacks the screen capability gets neither the
    /// Insert nor the Sound rows in the tray, as in the window.
    #[test]
    fn the_tray_hides_insert_and_sound_for_a_phone_that_lacks_the_capability() {
        let mut old = phone("tray-old", true);
        old.incoming_capabilities.clear();
        let shown = actions(&entries(&[old], &AppSettings::default(), &[], false));
        assert!(!shown
            .iter()
            .any(|a| a.starts_with("insert-") || a.starts_with("desk-sound")));
    }

    /// A phone whose build has no recogniser answered `unsupported` once: the
    /// tray stops offering Copy Text for it, and only for it.
    #[test]
    fn the_tray_drops_copy_text_for_a_phone_that_cannot_read_it() {
        let tray =
            |device: DeviceView| actions(&entries(&[device], &AppSettings::default(), &[], false));
        crate::device_links::webrtc::capture::text_unsupported("tray-notext");
        let text = crate::window::insert::CAPTURES
            .iter()
            .position(|(kind, ..)| *kind == "text")
            .unwrap();
        let without = tray(phone("tray-notext", true));
        assert!(!without.contains(&format!("insert-{text}:tray-notext")));
        assert!(without.contains(&"insert-0:tray-notext".to_string()));
        assert!(tray(phone("tray-hastext", true)).contains(&format!("insert-{text}:tray-hastext")));
    }

    /// Review finding D: once the ladder gives up, the tray has a button.
    #[test]
    fn an_unreachable_phone_has_a_try_again_entry_only_when_the_ladder_gave_up() {
        let tray =
            |device: DeviceView| actions(&entries(&[device], &AppSettings::default(), &[], false));
        let mut gave_up = phone("tray-retry", false);
        gave_up.last_error = Some(crate::device_links::webrtc::coordinator::unavailable_words(
            "Phone tray-retry",
        ));
        assert!(tray(gave_up.clone()).contains(&"reconnect:tray-retry".to_string()));
        let mut other = gave_up;
        other.last_error = Some("Update DeskLink on Phone tray-retry".into());
        assert!(!tray(other).contains(&"reconnect:tray-retry".to_string()));
        assert!(!tray(phone("tray-retry", false)).contains(&"reconnect:tray-retry".to_string()));
    }

    #[test]
    fn the_tray_says_what_to_do_when_the_phones_accessibility_is_off() {
        let device = phone("tray-service", true);
        let settings = AppSettings {
            glide: Some(crate::device_links::glide::GlideSetting {
                device: "tray-service".into(),
                edge: crate::device_links::glide::Edge::Right,
            }),
            ..AppSettings::default()
        };
        let mut report = crate::device_links::packet::NetworkPacket::new(
            crate::device_links::packet::PACKET_TYPE_SHARE_INPUT_DEVICES,
        );
        report.set("allowed", false);
        report.set("reason", "accessibility");
        crate::device_links::glide::on_phone_packet("tray-service", &report);
        let menu = phone_primary(&device, &settings);
        let words = crate::device_links::glide::service_words(&device.name);
        assert!(menu
            .iter()
            .any(|entry| matches!(entry, TrayEntry::Label(label) if *label == words)));
        crate::device_links::glide::forget_phone("tray-service");
    }

    #[test]
    fn the_bucket_sync_is_a_line_and_open_bucket_an_action() {
        use crate::device_links::folders::{self, Pair, PairView, Phase};
        let _shared = crate::bucket_progress::test_lock();
        use crate::device_links::webrtc::transfer_board::TransferRow;
        let ready = phone("tray-bucket", true);
        fn all_labels(menu: &[TrayEntry]) -> Vec<String> {
            menu.iter()
                .flat_map(|entry| match entry {
                    TrayEntry::Label(label) => vec![label.clone()],
                    TrayEntry::Submenu { children, .. } => all_labels(children),
                    _ => Vec::new(),
                })
                .collect()
        }
        let labels = |menu: &[TrayEntry]| -> Vec<String> { all_labels(menu) };
        let menu = phone_more(&ready);
        assert!(!actions(&menu).contains(&"open-bucket:tray-bucket".to_string()));
        folders::debug_show(
            vec![PairView {
                pair: Pair {
                    id: folders::BUCKET_ID.into(),
                    name: "DeskLink Bucket".into(),
                    root: std::env::temp_dir(),
                    device: "tray-bucket".into(),
                    include_hidden: false,
                    ignore: Vec::new(),
                    bucket: true,
                },
                phase: Phase::UpToDate,
                files: 0,
                last_sync: None,
                conflicts: Vec::new(),
                items: Vec::new(),
                bytes: 0,
                skipped: Vec::new(),
            }],
            Vec::new(),
        );
        crate::bucket_progress::sample_for_test(vec![TransferRow {
            id: "tray-bucket-1".into(),
            device_id: "tray-bucket".into(),
            name: "a.mov".into(),
            incoming: false,
            done: 1_100_000_000,
            total: 2_400_000_000,
            preparing: false,
            paused: false,
        }]);
        let menu = phone_more(&ready);
        assert!(labels(&menu).contains(&format!(
            "Syncing 1 file · {} of {}",
            crate::bucket_progress::size_words(1_100_000_000),
            crate::bucket_progress::size_words(2_400_000_000)
        )));
        assert!(actions(&menu).contains(&"open-bucket:tray-bucket".to_string()));
        crate::bucket_progress::sample_for_test(Vec::new());
        let menu = phone_more(&ready);
        assert!(!labels(&menu)
            .iter()
            .any(|label| label.starts_with("Syncing")));
    }

    #[test]
    fn more_is_grouped_and_every_action_stays_reachable() {
        let mut ready = phone("p1", true);
        ready.incoming_capabilities =
            vec![crate::device_links::packet::PACKET_TYPE_MOUSEPAD_REQUEST.to_string()];
        let menu = entries(&[ready], &AppSettings::default(), &[], true);
        let Some(TrayEntry::Submenu { children, .. }) = menu
            .iter()
            .find(|entry| matches!(entry, TrayEntry::Submenu { label, .. } if label == "More"))
        else {
            panic!("no More submenu");
        };
        let shown: Vec<String> = children
            .iter()
            .map(|entry| match entry {
                TrayEntry::Submenu { label, .. } => format!("{label} >"),
                TrayEntry::Toggle { label, .. } | TrayEntry::Action { label, .. } => label.clone(),
                TrayEntry::Separator => "-".into(),
                _ => "?".into(),
            })
            .collect();
        // Phone things first, this computer's switches after a separator, then Settings.
        assert_eq!(
            shown,
            [
                "Insert from phone >",
                "Sound >",
                "New note",
                "-",
                "Keep awake",
                "Clipboard sync",
                "Lock and hand off",
                "-",
                "Settings",
                "Pause notifications",
            ]
        );
        for wanted in ["desk-sound-on:p1", "phone-mic-on:p1"] {
            assert!(actions(children).contains(&wanted.to_string()), "{wanted}");
        }
    }

    #[test]
    fn the_menu_offers_what_the_extension_offers() {
        let mut ready = phone("p1", true);
        ready.battery_status = Some(BatteryStatus {
            current_charge: 82,
            is_charging: true,
            battery_quantity: None,
            threshold_event: None,
            charge_time_remaining: None,
        });
        ready.terminal_sessions_attached = 1;
        ready.incoming_capabilities =
            vec![crate::device_links::packet::PACKET_TYPE_MOUSEPAD_REQUEST.to_string()];
        ready.notifications = vec![crate::device_links::device::DeviceNotification {
            id: "n".into(),
            app_name: "Signal".into(),
            title: "Mara".into(),
            text: "hi".into(),
            ticker: String::new(),
            is_clearable: true,
            request_reply_id: Some("r".into()),
            actions: Vec::new(),
            silent: false,
            time: 0,
            app_icon: None,
        }];
        let away = phone("p2", false);
        let recent = [LoggedFile {
            ts: 1,
            device_id: "p1".into(),
            device_name: "Phone p1".into(),
            name: "a.pdf".into(),
            path: "/tmp/a.pdf".into(),
            size: 1,
            incoming: true,
        }];
        let menu = entries(&[ready, away], &AppSettings::default(), &recent, true);
        let offered = actions(&menu);
        for wanted in [
            "ring:p1",
            "lock:p1",
            "send-files:p1",
            "send-clipboard:p1",
            "notifications:p1",
            "end-sessions:p1",
            "keep-awake-on",
            "clipboard-off",
            "lock-hand-off",
            "open-file:/tmp/a.pdf",
            "show-screen:p1",
            "settings:p1",
            "open",
            "quit",
        ] {
            assert!(
                offered.iter().any(|action| action == wanted),
                "{wanted}: {offered:?}"
            );
        }
        assert!(
            !offered
                .iter()
                .any(|action| action.ends_with(":p2") && action.starts_with("ring")),
            "not for a device that is away"
        );
        assert!(menu.contains(&TrayEntry::Header {
            label: "Phone p1 · Connected · 82% ⚡".into(),
            icon: "phone-symbolic".into(),
        }));
        assert!(menu.contains(&TrayEntry::Label("● Phone p1 — using 1 terminal".into())));
        // The tooltip names each phone and its battery when nothing is live.
        assert_eq!(
            tooltip(&[phone("p9", false), phone("x", false)])
                .lines()
                .count(),
            2
        );
        assert_eq!(tooltip(&[]), "No device paired");
        assert_eq!(tray_icon(&[phone("p9", true)]), crate::tray::ICON_CONNECTED);
        assert_eq!(tray_icon(&[phone("p9", false)]), crate::tray::ICON_OFFLINE);
    }

    #[test]
    fn the_tray_has_four_icon_states_and_the_footer_order_of_the_top_bar() {
        let mut reached = phone("p3", false);
        reached.status = DeviceStatus::Paired;
        assert_eq!(tray_icon(&[reached]), crate::tray::ICON_CONNECTING);
        assert_eq!(tray_icon(&[]), crate::tray::ICON_OFFLINE);
        let mut using = phone("p4", true);
        using.terminal_sessions_attached = 1;
        assert_eq!(tray_icon(&[using]), crate::tray::ICON_LIVE);

        let ready = phone("p1", true);
        let phones = [&ready];
        let label = |entry: &TrayEntry| match entry {
            TrayEntry::Action { label, .. } => label.clone(),
            _ => String::new(),
        };
        let pause = pause_entry(&phones, &AppSettings::default()).expect("a connected phone");
        assert_eq!(label(&pause), "Pause notifications");
        assert!(
            matches!(&pause, TrayEntry::Action { action, .. } if action == "notifications-off:p1")
        );
        assert!(pause_entry(&[&phone("p2", false)], &AppSettings::default()).is_none());

        let menu = entries(&[ready], &AppSettings::default(), &[], false);
        let tail: Vec<String> = menu.iter().rev().take(2).rev().map(label).collect();
        assert_eq!(tail, ["Open DeskLink", "Quit"]);
        assert!(actions(&menu).contains(&"notifications-off:p1".to_string()));
        assert!(menu.iter().any(|entry| label(entry) == "Send files"));
    }

    #[test]
    fn a_ringing_call_is_answered_from_the_menu_and_a_stale_one_is_not_shown() {
        use crate::device_links::device::{CallState, CallStatus, PhoneCall};
        let call = |state| CallStatus {
            calls: vec![PhoneCall {
                call_id: "c".into(),
                state,
                contact_name: Some("Alice".into()),
                number: None,
                started_at: None,
                incoming: true,
            }],
            muted: false,
            silenced: false,
        };
        let mut ringing = phone("p1", true);
        ringing.call_status = Some(call(CallState::Ringing));
        let menu = entries(&[ringing.clone()], &AppSettings::default(), &[], false);
        assert!(menu.contains(&TrayEntry::Label("Incoming call: Alice".into())));
        let offered = actions(&menu);
        for wanted in ["call-answer:p1", "call-decline:p1", "call-silence:p1"] {
            assert!(offered.iter().any(|action| action == wanted), "{wanted}");
        }
        ringing.call_status = Some(call(CallState::Talking));
        let offered = actions(&entries(
            &[ringing.clone()],
            &AppSettings::default(),
            &[],
            false,
        ));
        assert!(offered.contains(&"call-mute:p1".to_string()));
        assert!(offered.contains(&"call-end:p1".to_string()));
        ringing.feature_transport_ready = false;
        let offered = actions(&entries(&[ringing], &AppSettings::default(), &[], false));
        assert!(!offered.iter().any(|action| action.starts_with("call-")));
    }

    #[test]
    fn nothing_live_means_no_end_and_every_action_has_an_icon() {
        let menu = entries(&[phone("p1", true)], &AppSettings::default(), &[], false);
        let offered = actions(&menu);
        assert!(!offered
            .iter()
            .any(|action| action.starts_with("end-sessions")));
        assert!(!offered.contains(&"lock-hand-off".to_string()));
        assert!(menu.iter().all(|entry| match entry {
            TrayEntry::Action { icon, .. } | TrayEntry::Toggle { icon, .. } => !icon.is_empty(),
            _ => true,
        }));
        // No label twice, no two separators in a row.
        let labels: Vec<String> = menu
            .iter()
            .filter_map(|entry| match entry {
                TrayEntry::Action { label, .. } | TrayEntry::Toggle { label, .. } => {
                    Some(label.clone())
                }
                _ => None,
            })
            .collect();
        let mut unique = labels.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), labels.len(), "{labels:?}");
        assert!(!menu
            .windows(2)
            .any(|pair| pair[0] == TrayEntry::Separator && pair[1] == TrayEntry::Separator));
        assert_eq!(file_icon("notes.pdf"), "x-office-document-symbolic");
    }

    #[test]
    fn a_long_title_is_cut_and_extra_phones_collapse_to_one_row() {
        assert_eq!(ellipsize("short", TITLE_MAX), "short");
        let cut = ellipsize(&"é".repeat(60), TITLE_MAX);
        assert_eq!(cut.chars().count(), TITLE_MAX);
        assert!(cut.ends_with('…'));

        let menu = entries(
            &[phone("a", true), phone("b", true), phone("c", true)],
            &AppSettings::default(),
            &[],
            false,
        );
        let headers = menu
            .iter()
            .filter(|entry| matches!(entry, TrayEntry::Header { .. }))
            .count();
        assert_eq!(headers, 1, "only the selected phone has an open section");
        let rows: Vec<&TrayEntry> = menu
            .iter()
            .filter(|entry| {
                matches!(entry, TrayEntry::Submenu { label, .. } if label.starts_with("Phone "))
            })
            .collect();
        assert_eq!(rows.len(), 2);
        // The top level holds one Ring, the selected phone's.
        let top_rings = menu
            .iter()
            .filter(|entry| matches!(entry, TrayEntry::Action { action, .. } if action.starts_with("ring:")))
            .count();
        assert_eq!(top_rings, 1);
        assert!(menu
            .iter()
            .any(|entry| matches!(entry, TrayEntry::Submenu { label, .. } if label == "More")));
    }
}
