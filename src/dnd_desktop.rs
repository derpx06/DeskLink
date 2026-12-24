//! Each desktop's own Do Not Disturb switch, for [`crate::device_links::dnd`].
//!
//! | Desktop | Switch |
//! |---|---|
//! | GNOME | `org.gnome.desktop.notifications show-banners` |
//! | Cinnamon | `org.cinnamon.desktop.notifications display-notifications` |
//! | MATE | `org.mate.NotificationDaemon do-not-disturb` |
//! | Plasma | read from the notification server's `Inhibited`, written as its own toggle does (`plasmanotifyrc`) |
//! | Xfce | xfconf `xfce4-notifyd /do-not-disturb` |
//! | COSMIC | cosmic-config `do_not_disturb` |
//! | sway, Hyprland, labwc, i3... | dunst's `paused` or swaync's `SetDnd`, whichever runs |
//!
//! Nothing polls: the desktop's change signals keep a cached answer, so a look
//! never waits on another program. Main thread only.

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gtk::gio::prelude::*;
use gtk::glib::variant::ToVariant;
use gtk::{gio, glib};

use crate::desktop_env::Desktop;
use crate::device_links::dnd::Banners;

const NOT_CHANGED: &str =
    "Could not change Do Not Disturb. Change it in this computer's own settings.";

pub(crate) enum Switch {
    /// A GSettings key; the flag says whether true means "banners shown".
    Settings(gio::Settings, &'static str, bool),
    /// Notification daemons on the session bus: the first that answers.
    Bus(Vec<BusSwitch>),
    /// COSMIC's config file, and what watches it.
    File {
        path: PathBuf,
        _watch: Option<gio::FileMonitor>,
    },
}

/// The GSettings switch of `desktop`: schema, key, whether true means shown.
fn settings_key(desktop: Desktop) -> Option<(&'static str, &'static str, bool)> {
    match desktop {
        Desktop::Gnome => Some(("org.gnome.desktop.notifications", "show-banners", true)),
        Desktop::Cinnamon => Some((
            "org.cinnamon.desktop.notifications",
            "display-notifications",
            true,
        )),
        Desktop::Mate => Some(("org.mate.NotificationDaemon", "do-not-disturb", false)),
        _ => None,
    }
}

fn bus_kinds(desktop: Desktop) -> &'static [Kind] {
    match desktop {
        Desktop::Kde => &[Kind::Plasma],
        Desktop::Xfce => &[Kind::Xfce],
        desktop if desktop.bare() => &[Kind::Swaync, Kind::Dunst],
        _ => &[],
    }
}

impl Switch {
    /// `None` on a desktop with no switch DeskLink knows. `changed` runs on the
    /// main loop whenever it changes (also when it is first known).
    ///
    /// Only the running desktop's own: Plasma, Xfce and the rest often have
    /// GNOME's schema installed but never read it, so writing it would claim a
    /// Do Not Disturb that nothing shows.
    ///
    /// Nor from inside a Flatpak: the setting it can write is the sandbox's own
    /// copy, which the desktop never reads.
    pub(crate) fn open(changed: fn()) -> Option<Self> {
        if crate::device_links::pty::host::in_flatpak() {
            return None;
        }
        let desktop = crate::desktop_env::current();
        if let Some((schema, key, means_shown)) = settings_key(desktop) {
            let known = gio::SettingsSchemaSource::default()?.lookup(schema, true)?;
            if !known.has_key(key) {
                return None;
            }
            let settings = gio::Settings::new(schema);
            settings.connect_changed(Some(key), move |_, _| changed());
            return Some(Self::Settings(settings, key, means_shown));
        }
        if desktop == Desktop::Cosmic {
            let path = dirs::config_dir()?
                .join("cosmic/com.system76.CosmicNotifications/v1/do_not_disturb");
            let monitor = gio::File::for_path(&path)
                .monitor_file(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE)
                .ok();
            if let Some(monitor) = &monitor {
                monitor.connect_changed(move |_, _, _, _| changed());
            }
            return Some(Self::File {
                path,
                _watch: monitor,
            });
        }
        let kinds = bus_kinds(desktop);
        if kinds.is_empty() {
            return None;
        }
        let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).ok()?;
        Some(Self::Bus(
            kinds
                .iter()
                .map(|kind| BusSwitch::watch(&bus, *kind, changed))
                .collect(),
        ))
    }
}

impl Banners for Switch {
    fn shown(&self) -> Option<bool> {
        match self {
            Self::Settings(settings, key, means_shown) => {
                Some(settings.boolean(key) == *means_shown)
            }
            Self::Bus(switches) => switches.iter().find_map(|switch| switch.shown.get()),
            Self::File { path, .. } => {
                Some(std::fs::read_to_string(path).map_or(true, |text| text.trim() != "true"))
            }
        }
    }

    fn set_shown(&mut self, shown: bool) {
        let written = match self {
            Self::Settings(settings, key, means_shown) => {
                let set = settings.set_boolean(key, shown == *means_shown);
                // dconf writes are asynchronous: this one must have reached the
                // store before the process can end.
                gio::Settings::sync();
                set.map_err(|error| error.to_string())
            }
            Self::Bus(switches) => switches
                .iter()
                .find(|switch| switch.shown.get().is_some())
                .map_or(Ok(()), |switch| switch.write(shown)),
            Self::File { path, .. } => {
                let next = path.with_extension("new");
                path.parent()
                    .map_or(Ok(()), std::fs::create_dir_all)
                    .and_then(|()| std::fs::write(&next, if shown { "false" } else { "true" }))
                    .and_then(|()| std::fs::rename(&next, &*path))
                    .map_err(|error| error.to_string())
            }
        };
        if let Err(error) = written {
            eprintln!("[DeskLink] Do Not Disturb could not be changed: {error}");
            crate::device_links::webrtc::capture::notify(
                crate::device_links::daemon::DaemonEvent::DeskNotice {
                    message: NOT_CHANGED.into(),
                },
            );
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Plasma,
    Xfce,
    Dunst,
    Swaync,
}

const XFCE: (&str, &str) = ("xfce4-notifyd", "/do-not-disturb");
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

/// One call on a daemon: interface, method, arguments.
type Call = (&'static str, &'static str, glib::Variant);

impl Kind {
    /// Bus name and object path.
    fn place(self) -> (&'static str, &'static str) {
        match self {
            Self::Plasma | Self::Dunst => (
                "org.freedesktop.Notifications",
                "/org/freedesktop/Notifications",
            ),
            Self::Xfce => ("org.xfce.Xfconf", "/org/xfce/Xfconf"),
            Self::Swaync => ("org.erikreider.swaync.cc", "/org/erikreider/swaync/cc"),
        }
    }

    fn read(self) -> Call {
        match self {
            Self::Plasma => (
                PROPERTIES,
                "Get",
                ("org.freedesktop.Notifications", "Inhibited").to_variant(),
            ),
            Self::Dunst => (
                PROPERTIES,
                "Get",
                ("org.dunstproject.cmd0", "paused").to_variant(),
            ),
            Self::Xfce => ("org.xfce.Xfconf", "GetProperty", XFCE.to_variant()),
            Self::Swaync => ("org.erikreider.swaync.cc", "GetDnd", ().to_variant()),
        }
    }

    /// `None`: Plasma's is a setting, not a call.
    fn write(self, quiet: bool) -> Option<Call> {
        match self {
            Self::Plasma => None,
            Self::Dunst => Some((
                PROPERTIES,
                "Set",
                ("org.dunstproject.cmd0", "paused", quiet.to_variant()).to_variant(),
            )),
            Self::Xfce => Some((
                "org.xfce.Xfconf",
                "SetProperty",
                (XFCE.0, XFCE.1, quiet.to_variant()).to_variant(),
            )),
            Self::Swaync => Some(("org.erikreider.swaync.cc", "SetDnd", (quiet,).to_variant())),
        }
    }

    /// Whether an answer says Do Not Disturb is on; `None`: no such switch.
    fn quiet(self, answer: Result<glib::Variant, glib::Error>) -> Option<bool> {
        match answer {
            Ok(value) => {
                let inner = value.try_child_value(0)?;
                inner.as_variant().unwrap_or(inner).get::<bool>()
            }
            // Never switched on yet: xfconf has no value for it.
            Err(error) if self == Self::Xfce => {
                let missing = gio::DBusError::remote_error(&error)
                    .is_some_and(|name| name.starts_with("org.xfce.Xfconf.Error"));
                missing.then_some(false)
            }
            Err(_) => None,
        }
    }
}

/// How long a daemon has to act on a write before its answer counts again.
const SETTLE: Duration = Duration::from_secs(2);

#[derive(Clone)]
pub(crate) struct BusSwitch {
    bus: gio::DBusConnection,
    kind: Kind,
    shown: Rc<Cell<Option<bool>>>,
    /// Just written: a late answer must not read as the person's change.
    settling: Rc<Cell<bool>>,
    changed: fn(),
}

impl BusSwitch {
    fn watch(bus: &gio::DBusConnection, kind: Kind, changed: fn()) -> Self {
        let switch = Self {
            bus: bus.clone(),
            kind,
            shown: Rc::default(),
            settling: Rc::default(),
            changed,
        };
        let (name, path) = kind.place();
        let on_signal = switch.clone();
        #[allow(deprecated)]
        bus.signal_subscribe(
            Some(name),
            None,
            None,
            Some(path),
            None,
            gio::DBusSignalFlags::NONE,
            move |_, _, _, _, _, _| on_signal.look(),
        );
        let (there, gone) = (switch.clone(), switch.clone());
        // Kept for the life of the process, like the switch.
        gio::bus_watch_name_on_connection(
            bus,
            name,
            gio::BusNameWatcherFlags::NONE,
            move |_, _, _| there.look(),
            move |_, _| gone.learnt(None),
        );
        switch
    }

    fn learnt(&self, shown: Option<bool>) {
        if self.shown.replace(shown) != shown {
            (self.changed)();
        }
    }

    /// Asks the daemon, without waiting for it.
    fn look(&self) {
        if self.settling.get() {
            return;
        }
        let (name, path) = self.kind.place();
        let (interface, method, arguments) = self.kind.read();
        let switch = self.clone();
        self.bus.call(
            Some(name),
            path,
            interface,
            method,
            Some(&arguments),
            None,
            gio::DBusCallFlags::NO_AUTO_START,
            5_000,
            gio::Cancellable::NONE,
            move |answer| {
                if !switch.settling.get() {
                    switch.learnt(switch.kind.quiet(answer).map(|quiet| !quiet));
                }
            },
        );
    }

    /// Waits for the write (at most half a second): DeskLink may be quitting.
    fn write(&self, shown: bool) -> Result<(), String> {
        let (name, path) = self.kind.place();
        match self.kind.write(!shown) {
            Some((interface, method, arguments)) => self
                .bus
                .call_sync(
                    Some(name),
                    path,
                    interface,
                    method,
                    Some(&arguments),
                    None,
                    gio::DBusCallFlags::NO_AUTO_START,
                    500,
                    gio::Cancellable::NONE,
                )
                .map(|_| ())
                .map_err(|error| error.to_string())?,
            None => write_plasma(!shown)?,
        }
        self.shown.set(Some(shown));
        if !self.settling.replace(true) {
            let switch = self.clone();
            glib::timeout_add_local_once(SETTLE, move || {
                switch.settling.set(false);
                switch.look();
            });
        }
        Ok(())
    }
}

/// `kwriteconfig6`'s arguments for Plasma's own "until turned off": it stores
/// a time one year ahead, and nothing when it is off.
fn plasma_arguments(quiet: bool, until: &str) -> Vec<String> {
    let mut arguments: Vec<String> = [
        "--file",
        "plasmanotifyrc",
        "--group",
        "DoNotDisturb",
        "--key",
        "Until",
        "--notify",
    ]
    .map(String::from)
    .into();
    if quiet {
        arguments.push(until.into());
    } else {
        arguments.push("--delete".into());
        arguments.push(String::new());
    }
    arguments
}

fn write_plasma(quiet: bool) -> Result<(), String> {
    let until = glib::DateTime::now_local()
        .and_then(|now| now.add_years(1))
        .and_then(|then| then.format("%Y,%-m,%-d,%-H,%-M,%-S"))
        .map_err(|error| error.to_string())?;
    let arguments = plasma_arguments(quiet, &until);
    let mut last = String::new();
    for program in ["kwriteconfig6", "kwriteconfig5"] {
        match std::process::Command::new(program)
            .args(&arguments)
            .status()
        {
            Ok(status) if status.success() => return Ok(()),
            Ok(status) => last = format!("{program}: {status}"),
            Err(error) => last = format!("{program}: {error}"),
        }
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_desktop_uses_its_own_switch_and_one_without_claims_none() {
        assert_eq!(settings_key(Desktop::Gnome).unwrap().1, "show-banners");
        assert!(
            !settings_key(Desktop::Mate).unwrap().2,
            "true is quiet there"
        );
        assert_eq!(bus_kinds(Desktop::Kde), [Kind::Plasma]);
        assert_eq!(bus_kinds(Desktop::Xfce), [Kind::Xfce]);
        assert_eq!(bus_kinds(Desktop::Sway), [Kind::Swaync, Kind::Dunst]);
        assert!(settings_key(Desktop::Budgie).is_none() && bus_kinds(Desktop::Budgie).is_empty());
    }

    #[test]
    fn answers_are_read_as_each_daemon_words_them() {
        let boxed = (true.to_variant(),).to_variant();
        assert_eq!(Kind::Plasma.quiet(Ok(boxed.clone())), Some(true));
        assert_eq!(Kind::Swaync.quiet(Ok((false,).to_variant())), Some(false));
        assert_eq!(Kind::Dunst.quiet(Ok(("x",).to_variant())), None);
        let gone = || glib::Error::new(gio::DBusError::UnknownMethod, "no");
        assert_eq!(Kind::Dunst.quiet(Err(gone())), None, "mako is no dunst");
        assert_eq!(Kind::Xfce.quiet(Err(gone())), None);
    }

    #[test]
    fn plasma_off_deletes_the_time_instead_of_writing_one() {
        assert_eq!(
            plasma_arguments(true, "2027,1,2,3,4,5").last().unwrap(),
            "2027,1,2,3,4,5"
        );
        assert!(plasma_arguments(false, "x").contains(&"--delete".to_string()));
    }

    /// Run inside a desktop's own session bus (`XDG_CURRENT_DESKTOP` set).
    #[test]
    #[ignore = "needs a running desktop's notification service"]
    fn live_switch_turns_on_and_off() {
        fn turn(ms: u64) {
            let end = std::time::Instant::now() + Duration::from_millis(ms);
            while std::time::Instant::now() < end {
                glib::MainContext::default().iteration(false);
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        // Test binaries have a settings folder of their own; this is the desktop's.
        if let Some(config) = std::env::var_os("DESKLINK_LIVE_CONFIG") {
            std::env::set_var("XDG_CONFIG_HOME", config);
        }
        let mut switch = Switch::open(|| {}).expect("a switch");
        turn(1_000);
        assert_eq!(switch.shown(), Some(true));
        for shown in [false, true] {
            switch.set_shown(shown);
            // Past the settling time: this is the desktop's own answer.
            turn(3_500);
            assert_eq!(switch.shown(), Some(shown));
        }
    }
}
