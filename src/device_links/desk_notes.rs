//! Watching the notifications other Linux apps post. It works on any desktop: a monitor on the session bus (its own
//! connection, `BecomeMonitor`) sees every `org.freedesktop.Notifications` `Notify` and every
//! `org.gtk.Notifications` `AddNotification` (GNotification and the portal, so Flatpak apps too), and their closing.
//! Nothing is installed and no desktop-specific hook is needed.
//!
//! Which of them a phone gets, and
//! their ids, is `desk_notifications.rs`; another system's file (`engine/src/os/<system>/desk_notes.rs`) answers to
//! the same names.
//!
//! Sibling edges: `desk_notifications` (the notes it is told of).

use std::collections::HashMap;
use std::sync::Mutex;

use gtk::gio;
use gtk::glib::{self, prelude::*};

use super::desk_notifications::{
    added, is_ours, now_ms, plain, removed, store, tell, with_origin, DeskNote, MAX_TEXT, MAX_TITLE,
};

/// `Notify` calls waiting for their reply: (sender, serial) → desk id.
static PENDING: Mutex<Option<HashMap<(String, u32), String>>> = Mutex::new(None);

impl Origin {
    /// Whether a note from here replaces one from `other`.
    pub(crate) fn same_as(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Gtk { .. }, Self::Gtk { .. }) => self == other,
            (Self::Fdo { server_id: a, .. }, Self::Fdo { server_id: b, .. }) => *a != 0 && a == b,
            _ => false,
        }
    }
}

/// Who closes a notification here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Origin {
    /// `org.freedesktop.Notifications`: the server's id, once its reply is
    /// seen (0 before).
    Fdo { sender: String, server_id: u32 },
    /// `org.gtk.Notifications`: the app and its own id.
    Gtk { app_id: String, id: String },
}

#[cfg(test)]
impl Origin {
    pub(super) fn for_test() -> Self {
        Self::Gtk {
            app_id: "x".into(),
            id: "1".into(),
        }
    }
}

/// The note for `Notify(app_name, replaces_id, icon, summary, body, actions,
/// hints, timeout)`; `None` for DeskLink's own, transient ones and empty ones.
fn from_notify(args: &glib::Variant, sender: &str) -> Option<(DeskNote, u32)> {
    let app_name = args.try_child_value(0)?.str()?.to_string();
    let replaces = args.try_child_value(1)?.get::<u32>()?;
    let title = plain(args.try_child_value(3)?.str()?, MAX_TITLE);
    let text = plain(args.try_child_value(4)?.str()?, MAX_TEXT);
    let hints = glib::VariantDict::new(vardict(args, 6).as_ref());
    if hints.lookup::<bool>("transient").ok().flatten() == Some(true) {
        return None;
    }
    let app_key = hints
        .lookup::<String>("desktop-entry")
        .ok()
        .flatten()
        .filter(|entry| !entry.is_empty())
        .unwrap_or_else(|| app_name.clone());
    if is_ours(&app_key, &app_name) || (title.is_empty() && text.is_empty()) {
        return None;
    }
    let app_name = if app_name.is_empty() {
        app_key.clone()
    } else {
        app_name
    };
    Some((
        DeskNote {
            id: String::new(),
            app_key,
            app_name,
            title,
            text,
            time: now_ms(),
            origin: Origin::Fdo {
                sender: sender.to_string(),
                server_id: replaces,
            },
        },
        replaces,
    ))
}

/// Child `index` when it is an `a{sv}` (anything else would panic in
/// `VariantDict`; a peer can send any type).
fn vardict(args: &glib::Variant, index: usize) -> Option<glib::Variant> {
    args.try_child_value(index)
        .filter(|value| value.type_() == glib::VariantTy::VARDICT)
}

/// An installed app's name, from its desktop file.
fn app_display_name(app_id: &str) -> Option<String> {
    use gio::prelude::AppInfoExt;
    gio::DesktopAppInfo::new(&format!("{app_id}.desktop")).map(|info| info.name().to_string())
}

/// The note for `AddNotification(app_id, id, notification)`.
fn from_gtk(args: &glib::Variant, name_of: impl Fn(&str) -> Option<String>) -> Option<DeskNote> {
    let app_id = args.try_child_value(0)?.str()?.to_string();
    let id = args.try_child_value(1)?.str()?.to_string();
    let body = glib::VariantDict::new(vardict(args, 2).as_ref());
    let text = |key: &str| {
        body.lookup::<String>(key)
            .ok()
            .flatten()
            .unwrap_or_default()
    };
    let (title, text) = (
        plain(&text("title"), MAX_TITLE),
        plain(&text("body"), MAX_TEXT),
    );
    if is_ours(&app_id, "") || (title.is_empty() && text.is_empty()) {
        return None;
    }
    Some(DeskNote {
        id: String::new(),
        app_name: name_of(&app_id).unwrap_or_else(|| app_id.clone()),
        app_key: app_id.clone(),
        title,
        text,
        time: now_ms(),
        origin: Origin::Gtk { app_id, id },
    })
}

/// Asks the notification server to close what came from `origin` (the desk-features thread).
/// Blocks that thread up to 3 s if the server hangs; the thread's queue is
/// bounded, so other phones' jobs wait at most that long behind it.
pub(crate) fn close(origin: &Origin) {
    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else {
        return;
    };
    let (name, path, interface, method, args) = match origin {
        Origin::Fdo { server_id: 0, .. } => return,
        Origin::Fdo { server_id, .. } => (
            "org.freedesktop.Notifications",
            "/org/freedesktop/Notifications",
            "org.freedesktop.Notifications",
            "CloseNotification",
            (*server_id,).to_variant(),
        ),
        Origin::Gtk { app_id, id } => (
            "org.gtk.Notifications",
            "/org/gtk/Notifications",
            "org.gtk.Notifications",
            "RemoveNotification",
            (app_id.as_str(), id.as_str()).to_variant(),
        ),
    };
    if let Err(error) = bus.call_sync(
        Some(name),
        path,
        interface,
        method,
        Some(&args),
        None,
        gio::DBusCallFlags::NONE,
        3000,
        gio::Cancellable::NONE,
    ) {
        debug_log!("[Notifications] Could not close it here: {error}");
    }
}

/// One message the monitor saw.
fn observe(message: &gio::DBusMessage) {
    let sender = message
        .sender()
        .map(|sender| sender.to_string())
        .unwrap_or_default();
    let Some(args) = message.body() else {
        return;
    };
    match (
        message.message_type(),
        message.interface().as_deref(),
        message.member().as_deref(),
    ) {
        (
            gio::DBusMessageType::MethodCall,
            Some("org.freedesktop.Notifications"),
            Some("Notify"),
        ) if to_server(message.destination().as_deref()) => {
            let Some((note, _)) = from_notify(&args, &sender) else {
                return;
            };
            let serial = message.serial();
            let Some((note, fresh)) = store(note) else {
                return;
            };
            if let Ok(mut pending) = PENDING.lock() {
                let pending = pending.get_or_insert_with(HashMap::new);
                if pending.len() >= 200 {
                    pending.clear();
                }
                pending.insert((sender.clone(), serial), note.id.clone());
            }
            tell(&note, fresh);
        }
        (gio::DBusMessageType::Signal, Some("org.freedesktop.DBus"), Some("NameOwnerChanged")) => {
            let new_owner = args
                .try_child_value(2)
                .and_then(|owner| owner.str().map(str::to_string));
            let changed = new_owner.as_ref().is_some_and(|owner| {
                !owner.is_empty()
                    && SERVER
                        .lock()
                        .is_ok_and(|server| server.as_deref() != Some(owner.as_str()))
            });
            if changed {
                debug_log!("[Notifications] The notification server changed; watching it again");
                rebuild();
            }
        }
        (gio::DBusMessageType::MethodReturn, ..) => {
            // A `Notify` reply: the server's id for that notification.
            let Some(destination) = message.destination() else {
                return;
            };
            let key = (destination.to_string(), message.reply_serial());
            let Some(server_id) = args.try_child_value(0).and_then(|id| id.get::<u32>()) else {
                return;
            };
            let desk_id = PENDING
                .lock()
                .ok()
                .and_then(|mut pending| pending.as_mut()?.remove(&key));
            if let Some(desk_id) = desk_id {
                with_origin(&desk_id, |origin| {
                    if let Origin::Fdo { server_id: id, .. } = origin {
                        *id = server_id;
                    }
                });
            }
        }
        (
            gio::DBusMessageType::Signal,
            Some("org.freedesktop.Notifications"),
            Some("NotificationClosed"),
        ) => {
            // Reason 1 is a popup timing out: the notification stays in the
            // server's list, so the phone's copy stays too (NOTIF-12).
            let expired = args.try_child_value(1).and_then(|r| r.get::<u32>()) == Some(1);
            if let Some(closed) = args
                .try_child_value(0)
                .and_then(|id| id.get::<u32>())
                .filter(|_| !expired)
            {
                removed(
                    |origin| matches!(origin, Origin::Fdo { server_id, .. } if *server_id == closed),
                );
            }
        }
        (
            gio::DBusMessageType::MethodCall,
            Some("org.gtk.Notifications"),
            Some("AddNotification"),
        ) => {
            added(from_gtk(&args, app_display_name));
        }
        (
            gio::DBusMessageType::MethodCall,
            Some("org.gtk.Notifications"),
            Some("RemoveNotification"),
        ) => {
            let (Some(app), Some(id)) = (
                args.try_child_value(0)
                    .and_then(|v| v.str().map(str::to_string)),
                args.try_child_value(1)
                    .and_then(|v| v.str().map(str::to_string)),
            ) else {
                return;
            };
            removed(
                |origin| matches!(origin, Origin::Gtk { app_id, id: known } if *app_id == app && *known == id),
            );
        }
        _ => {}
    }
}

/// The notification server's unique name, once known.
static SERVER: Mutex<Option<String>> = Mutex::new(None);

/// Whether a `Notify` is an app's own call to the notification server, not
/// a proxy passing it on (GNOME's `org.gnome.Shell.Notifications` forwards
/// every one to the shell, which counted each notification twice).
fn to_server(destination: Option<&str>) -> bool {
    destination.is_some_and(|destination| {
        destination == "org.freedesktop.Notifications"
            || SERVER
                .lock()
                .is_ok_and(|server| server.as_deref() == Some(destination))
    })
}

/// The monitor rules: the two notification APIs, closings, and the
/// notification server's replies (for `Notify`'s id).
fn rules(server: Option<&str>) -> Vec<String> {
    let mut rules = vec![
        "type='method_call',interface='org.freedesktop.Notifications',member='Notify'".to_string(),
        "type='signal',interface='org.freedesktop.Notifications',member='NotificationClosed'"
            .to_string(),
        "type='method_call',interface='org.gtk.Notifications',member='AddNotification'".to_string(),
        "type='method_call',interface='org.gtk.Notifications',member='RemoveNotification'"
            .to_string(),
    ];
    // A new server (it restarted): the monitor is rebuilt for its replies.
    rules.push(
        "type='signal',sender='org.freedesktop.DBus',member='NameOwnerChanged',arg0='org.freedesktop.Notifications'"
            .to_string(),
    );
    if let Some(server) = server {
        rules.push(format!("type='method_return',sender='{server}'"));
    }
    rules
}

/// The bus refused to let this app watch notifications.
static MONITOR_REFUSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Why sending this computer's notifications to the phone cannot work here, in
/// words for the Settings row, or `None`. Watching other apps' notifications
/// is a bus monitor, which a sandboxed bus proxy never allows: the switch
/// would be on and silent.
pub(crate) fn unavailable() -> Option<&'static str> {
    unavailable_because(
        crate::device_links::pty::host::in_flatpak(),
        MONITOR_REFUSED.load(std::sync::atomic::Ordering::Relaxed),
    )
}

fn unavailable_because(in_flatpak: bool, refused: bool) -> Option<&'static str> {
    if in_flatpak {
        Some("Not available in the Flatpak version: the sandbox does not let DeskLink watch notifications")
    } else if refused {
        Some("This desktop does not let DeskLink watch notifications")
    } else {
        None
    }
}

/// Starts the monitor once (on first use: only after the user turned the
/// feature on). It runs on its own connection, which can do nothing else.
pub(crate) fn start() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    if unavailable().is_some() {
        return;
    }
    STARTED.call_once(rebuild);
}

/// (Re)builds the monitor on its own thread: at start, and when the
/// notification server changes.
fn rebuild() {
    let _ = std::thread::Builder::new()
        .name("desklink-notify-monitor".into())
        .spawn(|| {
            // A slow bus at login (the 5 s BecomeMonitor timeout) is tried
            // again; only a refusal is final (it was final for any error).
            for attempt in 1..=MONITOR_ATTEMPTS {
                let Err(error) = monitor() else {
                    return;
                };
                eprintln!("[Notifications] Cannot watch this computer's notifications: {error}");
                if refused_by(&error) || attempt == MONITOR_ATTEMPTS {
                    MONITOR_REFUSED.store(true, std::sync::atomic::Ordering::Relaxed);
                    return;
                }
                std::thread::sleep(std::time::Duration::from_secs(10 * u64::from(attempt)));
            }
        });
}

/// Tries before watching notifications is given up as refused.
const MONITOR_ATTEMPTS: u32 = 4;

/// Whether the bus refused to let DeskLink monitor (final), not merely failed.
fn refused_by(error: &str) -> bool {
    error.contains("AccessDenied") || error.contains("Access denied")
}

fn monitor() -> Result<(), String> {
    let address = gio::dbus_address_get_for_bus_sync(gio::BusType::Session, gio::Cancellable::NONE)
        .map_err(|error| error.to_string())?;
    // Who serves notifications now (started if it is not running yet), for
    // its replies.
    let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).ok();
    if let Some(bus) = &bus {
        let _ = bus.call_sync(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "StartServiceByName",
            Some(&("org.freedesktop.Notifications", 0u32).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            5000,
            gio::Cancellable::NONE,
        );
    }
    let server = bus
        .and_then(|bus| {
            bus.call_sync(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
                "GetNameOwner",
                Some(&("org.freedesktop.Notifications",).to_variant()),
                None,
                gio::DBusCallFlags::NONE,
                2000,
                gio::Cancellable::NONE,
            )
            .ok()
        })
        .and_then(|reply| reply.child_value(0).str().map(str::to_string));
    if let Ok(mut known) = SERVER.lock() {
        known.clone_from(&server);
    }
    let connection = gio::DBusConnection::for_address_sync(
        &address,
        gio::DBusConnectionFlags::AUTHENTICATION_CLIENT
            | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
        None::<&gio::DBusAuthObserver>,
        gio::Cancellable::NONE,
    )
    .map_err(|error| error.to_string())?;
    // Every message is ours to read and none may be answered: a monitor that
    // sends anything is disconnected. So the filter takes them all, except
    // the bus's own answer to `BecomeMonitor`.
    connection.add_filter(|_, message, incoming| {
        // Our own `BecomeMonitor` going out (filters see both directions).
        if !incoming {
            return Some(message.clone());
        }
        let from_bus = message.sender().as_deref() == Some("org.freedesktop.DBus")
            && matches!(
                message.message_type(),
                gio::DBusMessageType::MethodReturn | gio::DBusMessageType::Error
            );
        if from_bus {
            return Some(message.clone());
        }
        observe(message);
        None
    });
    connection
        .call_sync(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus.Monitoring",
            "BecomeMonitor",
            Some(&(rules(server.as_deref()), 0u32).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            5000,
            gio::Cancellable::NONE,
        )
        .map_err(|error| error.to_string())?;
    debug_log!("[Notifications] Watching this computer's notifications");
    // The connection works on GDBus's own thread; it only has to live, until
    // a newer monitor replaces it.
    static MONITOR: Mutex<Option<gio::DBusConnection>> = Mutex::new(None);
    if let Ok(mut monitor) = MONITOR.lock() {
        if let Some(old) = monitor.replace(connection) {
            // Blocking: an async close panics off the main context, here
            // while holding MONITOR, which poisoned it and stopped forwarding.
            let _ = old.close_sync(gio::Cancellable::NONE);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::desk_notifications::*;
    use super::*;

    fn notify(
        app: &str,
        replaces: u32,
        summary: &str,
        body: &str,
        hints: glib::VariantDict,
    ) -> glib::Variant {
        glib::Variant::tuple_from_iter([
            app.to_variant(),
            replaces.to_variant(),
            "".to_variant(),
            summary.to_variant(),
            body.to_variant(),
            Vec::<String>::new().to_variant(),
            hints.end(),
            (-1i32).to_variant(),
        ])
    }

    #[test]
    fn a_timeout_is_not_a_refusal() {
        assert!(refused_by(
            "GDBus.Error:org.freedesktop.DBus.Error.AccessDenied: Rejected"
        ));
        assert!(!refused_by("Timeout was reached"));
        assert!(!refused_by(
            "GDBus.Error:org.freedesktop.DBus.Error.NoReply: no reply"
        ));
    }

    #[test]
    fn the_biggest_notification_fits_one_wire_message() {
        let hints = glib::VariantDict::new(None);
        hints.insert("desktop-entry", "x".repeat(200).as_str());
        let (note, _) = from_notify(
            &notify(
                &"\u{10348}".repeat(MAX_TITLE),
                0,
                &"\"".repeat(MAX_TITLE * 4),
                &"\u{10348}".repeat(MAX_TEXT * 2),
                hints,
            ),
            ":1.9",
        )
        .unwrap();
        let packet = body_packet(&note, true);
        assert!(
            crate::device_links::webrtc::fits_on_wire(&packet),
            "{:?}",
            crate::device_links::webrtc::enveloped_len(&packet)
        );
    }

    #[test]
    fn a_notify_call_becomes_a_note_and_ours_are_left_out() {
        let hints = glib::VariantDict::new(None);
        hints.insert("desktop-entry", "org.gnome.Calendar");
        let (note, replaces) = from_notify(
            &notify("Calendar", 0, "Standup", "<b>Room 4</b> &amp; Meet", hints),
            ":1.9",
        )
        .unwrap();
        assert_eq!(replaces, 0);
        assert_eq!(note.app_key, "org.gnome.Calendar");
        assert_eq!(note.app_name, "Calendar");
        assert_eq!(note.title, "Standup");
        assert_eq!(note.text, "Room 4 & Meet", "markup and entities removed");

        assert!(from_notify(
            &notify("DeskLink", 0, "x", "y", glib::VariantDict::new(None)),
            ":1"
        )
        .is_none());
        let transient = glib::VariantDict::new(None);
        transient.insert("transient", true);
        assert!(from_notify(&notify("Volume", 0, "x", "", transient), ":1").is_none());
        assert!(from_notify(
            &notify("App", 0, "", "  ", glib::VariantDict::new(None)),
            ":1"
        )
        .is_none());
    }

    #[test]
    fn gtk_notifications_are_read_and_desklinks_own_never() {
        let body = glib::VariantDict::new(None);
        body.insert("title", "Mail");
        body.insert("body", "2 new");
        let args = glib::Variant::tuple_from_iter([
            "org.gnome.Geary".to_variant(),
            "n1".to_variant(),
            body.end(),
        ]);
        let note = from_gtk(&args, |_| Some("Geary".into())).unwrap();
        assert_eq!(
            (note.app_key.as_str(), note.app_name.as_str()),
            ("org.gnome.Geary", "Geary")
        );
        assert_eq!(
            note.origin,
            Origin::Gtk {
                app_id: "org.gnome.Geary".into(),
                id: "n1".into()
            }
        );
        let body = glib::VariantDict::new(None);
        body.insert("title", "Mara");
        let ours = glib::Variant::tuple_from_iter([
            APP_ID.to_variant(),
            "phone-1".to_variant(),
            body.end(),
        ]);
        assert!(
            from_gtk(&ours, |_| None).is_none(),
            "the device's own, mirrored here"
        );
    }

    #[test]
    fn updates_keep_their_id_and_new_ones_get_the_next() {
        let mut state = State::default();
        let note = |origin: Origin, title: &str| DeskNote {
            id: String::new(),
            app_key: "a".into(),
            app_name: "A".into(),
            title: title.into(),
            text: String::new(),
            time: 0,
            origin,
        };
        let gtk = || Origin::Gtk {
            app_id: "a".into(),
            id: "1".into(),
        };
        assert_eq!(upsert(&mut state, note(gtk(), "one")).id, "desk:1");
        assert_eq!(
            upsert(&mut state, note(gtk(), "one again")).id,
            "desk:1",
            "replaced"
        );
        let fresh = Origin::Fdo {
            sender: ":1".into(),
            server_id: 0,
        };
        assert_eq!(upsert(&mut state, note(fresh.clone(), "two")).id, "desk:2");
        assert_eq!(
            upsert(&mut state, note(fresh, "three")).id,
            "desk:3",
            "id 0 is never a match"
        );
        assert_eq!(state.notes.len(), 3);
        assert_eq!(state.seen.get("a").map(String::as_str), Some("A"));
        for n in 0..KEPT {
            upsert(
                &mut state,
                note(
                    Origin::Gtk {
                        app_id: "b".into(),
                        id: n.to_string(),
                    },
                    "x",
                ),
            );
        }
        assert_eq!(state.notes.len(), KEPT, "capped");
    }

    /// A notification replaced with the same words is not sent to the phones again.
    #[test]
    fn a_replace_with_the_same_words_is_not_forwarded_again() {
        let mut state = State::default();
        let note = |text: &str| DeskNote {
            id: String::new(),
            app_key: "a".into(),
            app_name: "A".into(),
            title: "Download".into(),
            text: text.into(),
            time: 0,
            origin: Origin::Gtk {
                app_id: "a".into(),
                id: "1".into(),
            },
        };
        assert!(upsert_noting(&mut state, note("50%")).1, "new");
        let (_, again) = upsert_noting(&mut state, note("50%"));
        assert!(!again, "identical: quiet");
        assert!(upsert_noting(&mut state, note("60%")).1, "changed words");
    }

    #[test]
    fn a_snapshot_holds_the_notes_only_for_a_device_that_gets_them() {
        let mut settings = super::super::config::AppSettings::default();
        settings.forward_apps.insert("snap.test.App".into());
        settings.set_peer_pref(
            "wanted",
            super::super::config::PeerPref::ForwardNotifications,
            true,
        );
        let note = DeskNote {
            id: "desk:snap-test".into(),
            app_key: "snap.test.App".into(),
            app_name: "App".into(),
            title: "t".into(),
            text: String::new(),
            time: 0,
            origin: Origin::Gtk {
                app_id: "snap".into(),
                id: "snap-test".into(),
            },
        };
        with_state(|state| state.notes.push(note)).unwrap();
        // The computer-wide switch is off: only the device with its own yes
        // is sent the note (the others get an empty snapshot).
        assert_eq!(snapshot_for(&settings, "wanted").len(), 2);
        assert_eq!(snapshot_for(&settings, "other").len(), 1);
        settings.forward_notifications = true;
        assert_eq!(
            snapshot_for(&settings, "other").len(),
            2,
            "follows the default"
        );
        settings.set_peer_pref(
            "other",
            super::super::config::PeerPref::ForwardNotifications,
            false,
        );
        assert_eq!(snapshot_for(&settings, "other").len(), 1, "its own no wins");
        with_state(|state| state.notes.retain(|n| n.id != "desk:snap-test")).unwrap();
    }

    #[test]
    fn a_proxys_forwarded_notify_is_not_counted_again() {
        assert!(to_server(Some("org.freedesktop.Notifications")));
        assert!(
            !to_server(Some("org.gnome.Shell")),
            "the proxy passing it on"
        );
        assert!(!to_server(None));
    }

    #[test]
    fn the_monitor_also_reads_the_servers_replies_when_it_is_known() {
        assert_eq!(rules(None).len(), 5);
        assert!(rules(Some(":1.20")).contains(&"type='method_return',sender=':1.20'".to_string()));
    }

    /// A sandbox or a refused monitor says why in words; the Settings row
    /// is then a reason, never a switch that is on and silent.
    #[test]
    fn forwarding_says_why_it_cannot_work_instead_of_staying_on_and_silent() {
        assert_eq!(unavailable_because(false, false), None);
        assert!(unavailable_because(true, false)
            .is_some_and(|words| words.starts_with("Not available in the Flatpak version")));
        assert!(unavailable_because(false, true).is_some());
    }
}
