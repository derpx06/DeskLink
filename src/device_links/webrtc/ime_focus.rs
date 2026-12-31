//! Desktop text focus read from the input method (IBus, Fcitx 5): the same
//! signal GNOME's own on-screen keyboard follows.
//!
//! AT-SPI alone missed most browsers: Chromium (Chrome, Brave, Edge, Electron
//! apps) builds its web-page accessibility tree only when started with
//! `--force-renderer-accessibility`, and a Flatpak Chrome never joins the
//! accessibility bus at all, so their text fields sent nothing and the phone
//! keyboard never came up (measured, Chromium 158 native and Flatpak Chrome).
//! Every one of them calls the input method's `FocusIn` when a text field takes
//! focus and `FocusOut` when focus leaves it, whatever the packaging (distro
//! package, AUR, Flatpak through `ibus-portal`, Snap), and so do GTK, Qt,
//! Firefox and terminals.
//!
//! Only those focus calls are ever delivered here: the match rules name the
//! focus members, so key events on the same bus never reach DeskLink.

use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime};

use gtk::gio::prelude::*;
use gtk::{gio, glib};

const IBUS_IC: &str = "org.freedesktop.IBus.InputContext";
const FCITX_IC: &str = "org.fcitx.Fcitx.InputContext1";
const DBUS: &str = "org.freedesktop.DBus";
const DBUS_PATH: &str = "/org/freedesktop/DBus";
/// A focus change inside a browser is a burst (`FocusOut`, `FocusIn`,
/// `FocusOut` within 5 ms going from a field to a button): the state is read
/// once it has been still this long.
pub(crate) const SETTLE: Duration = Duration::from_millis(60);

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ImeEvent {
    FocusIn {
        sender: String,
        context: String,
    },
    FocusOut {
        sender: String,
        context: String,
    },
    /// Where the caret is now, as the client put it (numbers only, never text).
    Caret {
        sender: String,
        context: String,
        place: String,
    },
    /// A client left the bus: its contexts lost focus without saying so.
    Gone {
        sender: String,
    },
}

/// The input context that has the keyboard. One seat has one focus, so the
/// latest `FocusIn` wins; only that context's own `FocusOut` (or its app
/// leaving) clears it. Another app's late `FocusOut` is ignored, and a context
/// whose `FocusOut` never comes (a second display, a client that skipped it)
/// cannot pin the keyboard up.
#[derive(Default)]
pub(crate) struct ImeFocus {
    /// `(sender, context)` of the focused field.
    focused: Option<(String, String)>,
    /// Counts `FocusIn`s: a new field is a new generation, so the phone's
    /// keyboard comes back for it even if it was put away.
    generation: u64,
    changed: Option<Instant>,
    /// Where the focused field's caret is, and when it last moved: a click that moves it was made in the field.
    caret: Option<String>,
    caret_moved: Option<Instant>,
}

impl ImeFocus {
    pub(crate) fn apply(&mut self, event: ImeEvent, now: Instant) {
        match event {
            ImeEvent::FocusIn { sender, context } => {
                self.focused = Some((sender, context));
                self.generation += 1;
                self.caret = None;
            }
            ImeEvent::Caret {
                sender,
                context,
                place,
            } => {
                // The field was focused before this watch began, and says so only now.
                if self.generation == 0 && self.focused.is_none() {
                    self.focused = Some((sender, context));
                    self.generation = 1;
                    self.changed = Some(now);
                } else if self.focused.as_ref() != Some(&(sender, context)) {
                    return;
                }
                if self.caret.as_ref() != Some(&place) {
                    self.caret = Some(place);
                    self.caret_moved = Some(now);
                }
                return;
            }
            ImeEvent::FocusOut { sender, context } => {
                if self.focused.as_ref() == Some(&(sender, context)) {
                    self.focused = None;
                }
            }
            ImeEvent::Gone { sender } => {
                if self
                    .focused
                    .as_ref()
                    .is_some_and(|(owner, _)| *owner == sender)
                {
                    self.focused = None;
                }
            }
        }
        self.changed = Some(now);
    }

    /// Did the caret move at `since` or after it?
    pub(crate) fn caret_moved_since(&self, since: Instant) -> bool {
        self.caret_moved.is_some_and(|at| at >= since)
    }

    pub(crate) fn editable(&self) -> bool {
        self.focused.is_some()
    }

    /// Once the last change has settled, `(editable, generation)`, given once.
    pub(crate) fn settled(&mut self, now: Instant) -> Option<(bool, u64)> {
        let at = self.changed?;
        if now.saturating_duration_since(at) < SETTLE {
            return None;
        }
        self.changed = None;
        Some((self.editable(), self.generation))
    }
}

/// A connected input-method bus whose focus calls arrive on `events`.
pub(crate) struct ImeSource {
    pub(crate) name: &'static str,
    pub(crate) events: mpsc::Receiver<ImeEvent>,
    connection: gio::DBusConnection,
}

impl ImeSource {
    /// The daemon went away (restarted, logged out): reconnect.
    pub(crate) fn closed(&self) -> bool {
        self.connection.is_closed()
    }
}

/// Every input method running in this session; empty when none is.
pub(crate) fn connect() -> Vec<ImeSource> {
    let mut sources = Vec::new();
    for (name, attempt) in [
        ("IBus", ibus as fn() -> Result<ImeSource, String>),
        ("Fcitx 5", fcitx),
    ] {
        match attempt() {
            Ok(source) => {
                debug_log!("[DeskLink] Text focus: following the {name} input method");
                sources.push(source);
            }
            Err(error) => debug_log!("[DeskLink] Text focus: no {name}: {error}"),
        }
    }
    sources
}

fn ibus() -> Result<ImeSource, String> {
    let address = std::env::var("IBUS_ADDRESS")
        .ok()
        .filter(|address| !address.is_empty())
        .or_else(ibus_address_from_files)
        .ok_or("no running IBus daemon")?;
    let connection = bus_connection(&address)?;
    let events = filtered(&connection, IBUS_IC, "Destroy");
    for rule in focus_rules(IBUS_IC, "Destroy") {
        call(&connection, DBUS, "AddMatch", &(rule,).to_variant())?;
    }
    Ok(ImeSource {
        name: "IBus",
        events,
        connection,
    })
}

/// Fcitx 5's clients call it on the session bus, so it is watched as a bus
/// monitor (allowed for the session's own user).
fn fcitx() -> Result<ImeSource, String> {
    let session = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>)
        .map_err(|error| error.to_string())?;
    let owned = session
        .call_sync(
            Some(DBUS),
            DBUS_PATH,
            DBUS,
            "NameHasOwner",
            Some(&("org.fcitx.Fcitx5",).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            2_000,
            None::<&gio::Cancellable>,
        )
        .ok()
        .and_then(|reply| reply.child_value(0).get::<bool>())
        .unwrap_or(false);
    if !owned {
        return Err("not running".into());
    }
    let address =
        gio::dbus_address_get_for_bus_sync(gio::BusType::Session, None::<&gio::Cancellable>)
            .map_err(|error| error.to_string())?;
    let connection = bus_connection(&address)?;
    let events = filtered(&connection, FCITX_IC, "DestroyIC");
    let rules = focus_rules(FCITX_IC, "DestroyIC");
    connection
        .call_sync(
            Some(DBUS),
            DBUS_PATH,
            "org.freedesktop.DBus.Monitoring",
            "BecomeMonitor",
            Some(&(rules, 0u32).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            2_000,
            None::<&gio::Cancellable>,
        )
        .map_err(|error| error.to_string())?;
    Ok(ImeSource {
        name: "Fcitx 5",
        events,
        connection,
    })
}

/// How a context says where its caret is: IBus, then Fcitx 5.
const CARET_CALLS: [&str; 4] = [
    "SetCursorLocation",
    "SetCursorLocationRelative",
    "SetCursorRect",
    "SetCursorRectV2",
];

/// The match rules: the context's focus calls, its caret's place and its end,
/// plus clients leaving. Nothing else — key events never match.
pub(crate) fn focus_rules(interface: &str, destroy: &str) -> Vec<String> {
    let mut rules: Vec<String> = ["FocusIn", "FocusOut", destroy]
        .into_iter()
        .chain(CARET_CALLS)
        .map(|member| {
            format!("type='method_call',interface='{interface}',member='{member}',eavesdrop=true")
        })
        .collect();
    rules.push(format!(
        "type='signal',sender='{DBUS}',interface='{DBUS}',member='NameOwnerChanged'"
    ));
    rules
}

fn bus_connection(address: &str) -> Result<gio::DBusConnection, String> {
    gio::DBusConnection::for_address_sync(
        address,
        gio::DBusConnectionFlags::AUTHENTICATION_CLIENT
            | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
        None,
        None::<&gio::Cancellable>,
    )
    .map_err(|error| error.to_string())
}

fn call(
    connection: &gio::DBusConnection,
    name: &str,
    method: &str,
    args: &glib::Variant,
) -> Result<(), String> {
    connection
        .call_sync(
            Some(name),
            DBUS_PATH,
            DBUS,
            method,
            Some(args),
            None,
            gio::DBusCallFlags::NONE,
            2_000,
            None::<&gio::Cancellable>,
        )
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// Turns the matched messages into events. They are consumed here: a method
/// call meant for the input method must never be answered by DeskLink.
fn filtered(
    connection: &gio::DBusConnection,
    interface: &'static str,
    destroy: &'static str,
) -> mpsc::Receiver<ImeEvent> {
    let (sender, events) = mpsc::channel();
    connection.add_filter(move |_, message, incoming| {
        if !incoming {
            return Some(message.clone());
        }
        let member = message
            .member()
            .map(|member| member.to_string())
            .unwrap_or_default();
        let from = message
            .sender()
            .map(|sender| sender.to_string())
            .unwrap_or_default();
        let path = message
            .path()
            .map(|path| path.to_string())
            .unwrap_or_default();
        match message.message_type() {
            gio::DBusMessageType::MethodCall
                if message.interface().as_deref() == Some(interface) =>
            {
                if let Some(event) = {
                    let place = message.body().map(|body| body.print(false).to_string());
                    method_event(&member, destroy, from, path, place)
                } {
                    let _ = sender.send(event);
                }
                None
            }
            gio::DBusMessageType::Signal if member == "NameOwnerChanged" => {
                if let Some(event) = message.body().and_then(|body| owner_left(&body)) {
                    let _ = sender.send(event);
                }
                Some(message.clone())
            }
            _ => Some(message.clone()),
        }
    });
    events
}

pub(crate) fn method_event(
    member: &str,
    destroy: &str,
    sender: String,
    context: String,
    place: Option<String>,
) -> Option<ImeEvent> {
    match member {
        _ if CARET_CALLS.contains(&member) => Some(ImeEvent::Caret {
            sender,
            context,
            place: place?,
        }),
        "FocusIn" => Some(ImeEvent::FocusIn { sender, context }),
        "FocusOut" => Some(ImeEvent::FocusOut { sender, context }),
        _ if member == destroy => Some(ImeEvent::FocusOut { sender, context }),
        _ => None,
    }
}

/// `NameOwnerChanged(name, old, "")` for a unique name: that client is gone.
/// Any shape another client sends is "no", never a panic.
fn owner_left(body: &glib::Variant) -> Option<ImeEvent> {
    let (name, _old, new) = body.get::<(String, String, String)>()?;
    (new.is_empty() && name.starts_with(':')).then_some(ImeEvent::Gone { sender: name })
}

/// IBus writes one address file per display it was started for, and old ones
/// stay behind: the newest whose daemon is still alive is the live one.
fn ibus_address_from_files() -> Option<String> {
    // Under Flatpak the sandbox's own config dir is not where IBus writes:
    // the host's is shared at its real path (`xdg-config/ibus`), and its
    // daemon's pid is outside our pid namespace.
    let flatpak = std::path::Path::new("/.flatpak-info").exists();
    let dir = if flatpak {
        glib::home_dir().join(".config")
    } else {
        glib::user_config_dir()
    }
    .join("ibus")
    .join("bus");
    let machine = std::fs::read_to_string("/etc/machine-id")
        .or_else(|_| std::fs::read_to_string("/var/lib/dbus/machine-id"))
        .map(|id| id.trim().to_string())
        .unwrap_or_default();
    let files: Vec<(SystemTime, String)> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(&machine))
        .filter_map(|entry| {
            let modified = entry.metadata().ok()?.modified().ok()?;
            Some((modified, std::fs::read_to_string(entry.path()).ok()?))
        })
        .collect();
    pick_ibus_address(&files, |pid| {
        flatpak || std::path::Path::new(&format!("/proc/{pid}")).exists()
    })
}

pub(crate) fn pick_ibus_address(
    files: &[(SystemTime, String)],
    alive: impl Fn(u32) -> bool,
) -> Option<String> {
    let mut live: Vec<(SystemTime, String)> = files
        .iter()
        .filter_map(|(modified, text)| {
            let value = |key: &str| {
                text.lines()
                    .find_map(|line| line.strip_prefix(key))
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
            };
            let pid = value("IBUS_DAEMON_PID=")?.parse::<u32>().ok()?;
            let address = value("IBUS_ADDRESS=")?;
            alive(pid).then(|| (*modified, address.to_string()))
        })
        .collect();
    live.sort();
    live.pop().map(|(_, address)| address)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn focus_in(sender: &str, context: &str) -> ImeEvent {
        ImeEvent::FocusIn {
            sender: sender.into(),
            context: context.into(),
        }
    }

    fn focus_out(sender: &str, context: &str) -> ImeEvent {
        ImeEvent::FocusOut {
            sender: sender.into(),
            context: context.into(),
        }
    }

    /// Measured from Chromium 158: a page moving focus from a field to a
    /// button sends Out, In, Out within 5 ms; field to field sends Out, In.
    #[test]
    fn a_burst_settles_to_where_focus_ended() {
        let t0 = Instant::now();
        let ms = |n: u64| t0 + Duration::from_millis(n);
        let mut focus = ImeFocus::default();
        focus.apply(focus_in(":1.18", "/ic16"), ms(0));
        assert_eq!(focus.settled(ms(10)), None, "not settled yet");
        let (editable, first) = focus.settled(ms(70)).unwrap();
        assert!(editable);
        assert_eq!(focus.settled(ms(80)), None, "told once");
        // to a button
        focus.apply(focus_out(":1.18", "/ic16"), ms(2000));
        focus.apply(focus_in(":1.18", "/ic16"), ms(2001));
        focus.apply(focus_out(":1.18", "/ic16"), ms(2004));
        assert_eq!(focus.settled(ms(2070)).map(|(e, _)| e), Some(false));
        // to the next field: a new generation, so the keyboard comes back
        focus.apply(focus_out(":1.18", "/ic16"), ms(4000));
        focus.apply(focus_in(":1.18", "/ic16"), ms(4001));
        let (editable, next) = focus.settled(ms(4070)).unwrap();
        assert!(editable && next > first);
    }

    #[test]
    fn one_apps_late_focus_out_does_not_cancel_the_next_apps_field() {
        let t0 = Instant::now();
        let mut focus = ImeFocus::default();
        focus.apply(focus_in(":1.2", "/shell"), t0);
        focus.apply(focus_in(":1.3", "/chrome"), t0);
        focus.apply(focus_out(":1.2", "/shell"), t0);
        assert!(focus.editable());
    }

    #[test]
    fn only_the_focused_fields_caret_counts_and_only_when_it_moves() {
        let t0 = Instant::now();
        let later = t0 + Duration::from_secs(1);
        let caret = |context: &str, place: &str| ImeEvent::Caret {
            sender: ":1.3".into(),
            context: context.into(),
            place: place.into(),
        };
        let mut focus = ImeFocus::default();
        focus.apply(focus_in(":1.3", "/page"), t0);
        focus.apply(caret("/page", "(10, 20, 1, 18)"), t0);
        focus.apply(caret("/page", "(10, 20, 1, 18)"), later);
        focus.apply(caret("/other", "(90, 20, 1, 18)"), later);
        assert!(!focus.caret_moved_since(later));
        focus.apply(caret("/page", "(40, 20, 1, 18)"), later);
        assert!(focus.caret_moved_since(later) && focus.editable());
        // Gone from the field: a late place does not bring it back.
        focus.apply(focus_out(":1.3", "/page"), later);
        focus.apply(caret("/page", "(0, 0, 0, 0)"), later);
        assert!(!focus.editable());
    }

    #[test]
    fn a_client_that_quits_with_focus_lets_go_of_it() {
        let t0 = Instant::now();
        let mut focus = ImeFocus::default();
        focus.apply(focus_in(":1.3", "/a"), t0);
        focus.apply(
            ImeEvent::Gone {
                sender: ":1.3".into(),
            },
            t0,
        );
        assert!(!focus.editable());
    }

    #[test]
    fn a_field_on_another_display_that_never_focuses_out_does_not_pin_the_keyboard() {
        // Seen live: a browser on a second display kept its FocusIn while the
        // browser in use went input -> button -> input.
        let t0 = Instant::now();
        let mut focus = ImeFocus::default();
        focus.apply(focus_in(":1.3", "/other"), t0);
        focus.apply(focus_in(":1.25", "/page"), t0);
        focus.apply(focus_out(":1.25", "/page"), t0);
        assert!(!focus.editable(), "the button took focus: keyboard down");
        focus.apply(focus_in(":1.25", "/page"), t0);
        assert!(focus.editable());
    }

    #[test]
    fn only_focus_calls_become_events_and_key_events_never_match() {
        assert!(method_event("FocusIn", "Destroy", "s".into(), "/c".into(), None).is_some());
        assert_eq!(
            method_event("Destroy", "Destroy", "s".into(), "/c".into(), None),
            Some(focus_out("s", "/c"))
        );
        assert_eq!(
            method_event("ProcessKeyEvent", "Destroy", "s".into(), "/c".into(), None),
            None
        );
        for rule in focus_rules(IBUS_IC, "Destroy") {
            assert!(
                !rule.contains("ProcessKeyEvent") && !rule.contains("KeyEvent"),
                "{rule}"
            );
        }
    }

    #[test]
    fn a_malformed_owner_signal_is_ignored() {
        assert_eq!(owner_left(&("x",).to_variant()), None);
        assert_eq!(owner_left(&(":1.5", ":1.5", ":1.6").to_variant()), None);
        assert_eq!(owner_left(&("org.foo", "x", "").to_variant()), None);
        assert_eq!(
            owner_left(&(":1.5", ":1.5", "").to_variant()),
            Some(ImeEvent::Gone {
                sender: ":1.5".into()
            })
        );
    }

    #[test]
    fn the_newest_live_ibus_address_file_wins() {
        let t = |s: u64| SystemTime::UNIX_EPOCH + Duration::from_secs(s);
        let file = |pid: u32, address: &str| {
            format!("# comment\nIBUS_ADDRESS={address}\nIBUS_DAEMON_PID={pid}\n")
        };
        let files = vec![
            (t(1), file(10, "unix:path=/old-dead")),
            (t(3), file(30, "unix:path=/newest-dead")),
            (t(2), file(20, "unix:path=/live")),
            (t(4), "IBUS_ADDRESS=\nIBUS_DAEMON_PID=40\n".to_string()),
        ];
        let alive = |pid: u32| pid == 20 || pid == 40;
        assert_eq!(
            pick_ibus_address(&files, alive).as_deref(),
            Some("unix:path=/live")
        );
        assert_eq!(pick_ibus_address(&files, |_| false), None);
    }
}
