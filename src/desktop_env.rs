//! Which Linux desktop this is, and what that means for DeskLink: where it
//! shows in the panel, and how its lock screen is locked, recognised and
//! unlocked from the phone. The research behind the table is
//! `docs/DESKTOP-INTEGRATION.md` (workspace).
//!
//! The panel: GNOME has DeskLink's own extension; every other desktop shows
//! the StatusNotifierItem in `tray.rs` once it has a tray host, and
//! [`Desktop::tray_setup`] says how to get one.
//!
//! The lock screen: the desktops' own lock screens (gnome-shell,
//! kscreenlocker, cosmic-greeter, cinnamon-, mate-, xfce4-screensaver,
//! light-locker) unlock on logind's `Session.Unlock`. Standalone Wayland and
//! X11 lockers do not; swaylock and hyprlock instead unlock on `SIGUSR1`
//! (documented in swaylock(1), `handleUnlockSignal` in hyprlock), and the
//! rest cannot be unlocked from outside at all, which the phone is told.

use std::os::unix::fs::MetadataExt;
use std::time::Duration;

use gtk::gio;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Desktop {
    Gnome,
    Kde,
    Cosmic,
    Xfce,
    Cinnamon,
    Mate,
    Budgie,
    Lxqt,
    Pantheon,
    Deepin,
    Sway,
    Hyprland,
    I3,
    /// Anything else: another compositor or window manager, or none named.
    Other,
}

/// The desktop from `XDG_CURRENT_DESKTOP` (colon-separated, any case:
/// `ubuntu:GNOME`, `X-Cinnamon`, `Budgie:GNOME`, empty under a bare WM).
/// The first name that is known wins, so `Budgie:GNOME` is Budgie.
pub(crate) fn detect(current_desktop: &str) -> Desktop {
    current_desktop
        .split(':')
        .map(|name| name.trim().to_ascii_lowercase())
        .find_map(|name| {
            Some(match name.as_str() {
                "gnome" | "gnome-classic" => Desktop::Gnome,
                // Lists `GNOME` too, but has no GNOME Shell (so no top bar menu): the generic tray hint.
                "gnome-flashback" => Desktop::Other,
                "kde" => Desktop::Kde,
                "cosmic" => Desktop::Cosmic,
                "xfce" => Desktop::Xfce,
                "x-cinnamon" | "cinnamon" => Desktop::Cinnamon,
                "mate" => Desktop::Mate,
                "budgie" => Desktop::Budgie,
                "lxqt" => Desktop::Lxqt,
                "pantheon" => Desktop::Pantheon,
                "deepin" | "dde" => Desktop::Deepin,
                "sway" => Desktop::Sway,
                "hyprland" => Desktop::Hyprland,
                "i3" => Desktop::I3,
                _ => return None,
            })
        })
        .unwrap_or(Desktop::Other)
}

/// This session's desktop.
pub(crate) fn current() -> Desktop {
    detect(&std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default())
}

impl Desktop {
    /// How to get a StatusNotifier tray showing DeskLink here, for when none
    /// is (one or two sentences, plain words).
    pub(crate) fn tray_setup(self) -> &'static str {
        match self {
            Self::Gnome => {
                "GNOME shows DeskLink through its own top bar menu. Without it, the \
                 AppIndicator extension shows a tray icon."
            }
            Self::Kde => {
                "Plasma's System Tray shows DeskLink. If your panel has none, right-click the \
                 panel, choose Add Widgets and add System Tray."
            }
            Self::Cosmic => {
                "Add the Notifications Tray applet to the panel: Settings, Desktop, Panel, \
                 Configure panel applets."
            }
            Self::Xfce => {
                "Add the Status Tray Plugin to a panel (Xfce 4.16 or newer): right-click the \
                 panel, Panel, Add New Items."
            }
            Self::Cinnamon => {
                "Cinnamon shows DeskLink with the XApp Status applet, through the \
                 xapp-sn-watcher package (install it if it is missing). If the applet is \
                 missing, right-click the panel, choose Applets and add it."
            }
            Self::Mate => {
                "MATE's Notification Area does not show DeskLink by itself. Add the Indicator \
                 Applet Complete to the panel (right-click the panel, Add to Panel)."
            }
            Self::Budgie => {
                "Add the System Tray applet (Budgie 10.8 or newer) in Budgie Desktop \
                 Settings, Panel."
            }
            Self::Lxqt => "Add the Status Notifier widget: right-click the panel, Manage Widgets.",
            Self::Pantheon => {
                "elementary OS has no tray by default. An indicator such as \
                 wingpanel-indicator-namarupa adds one; until then DeskLink uses notifications."
            }
            Self::Deepin => {
                "The dock's tray area shows DeskLink. Turn it on in the dock's settings."
            }
            Self::Sway => {
                "swaybar shows DeskLink when built with tray support. With Waybar, add the \
                 \"tray\" module."
            }
            Self::Hyprland => "Add the \"tray\" module to Waybar (or use another bar with a tray).",
            Self::I3 => {
                "i3bar shows only older tray icons. Run snixembed, or use a bar with a \
                 modern tray, such as Waybar or polybar with its tray module."
            }
            Self::Other => {
                "Your panel needs a modern system tray (Plasma, Xfce, MATE, Cinnamon, LXQt, \
                 COSMIC, Waybar and swaybar have one)."
            }
        }
    }

    /// A compositor or window manager with no lock screen of its own: logind's
    /// `Lock` locks it only if swayidle/hypridle/xss-lock was set up to.
    pub(crate) fn bare(self) -> bool {
        matches!(self, Self::Sway | Self::Hyprland | Self::I3 | Self::Other)
    }
}

// ---- lock screens ----------------------------------------------------------

/// How a standalone locker can be unlocked from outside (the desktops' own
/// lock screens use logind's `Session.Unlock`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UnlockBy {
    /// It unlocks on `SIGUSR1` (and ignores logind).
    Signal,
    /// Nothing outside it can unlock it.
    Cannot,
}

/// Standalone lockers, by process name (`/proc/<pid>/comm`). Each runs only
/// while the screen is locked, so a running one also means "locked".
const LOCKERS: [(&str, UnlockBy); 8] = [
    ("swaylock", UnlockBy::Signal),
    ("hyprlock", UnlockBy::Signal),
    ("gtklock", UnlockBy::Cannot),
    ("waylock", UnlockBy::Cannot),
    ("i3lock", UnlockBy::Cannot),
    ("xsecurelock", UnlockBy::Cannot),
    ("slock", UnlockBy::Cannot),
    ("xtrlock", UnlockBy::Cannot),
];

/// What an unlock does here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Route {
    /// logind's `Session.Unlock` (the desktops' own lock screens).
    Logind,
    /// `SIGUSR1` to this locker process (and logind's Unlock, for anything
    /// else that listens, such as hypridle).
    Signal { pid: i32, name: String },
    /// This locker cannot be unlocked from the phone.
    Cannot(String),
}

/// The unlock decision from the lockers running for this user (`(pid, name)`):
/// a standalone locker decides; without one, the desktop's own lock screen
/// is asked through logind.
pub(crate) fn route(running: &[(i32, String)]) -> Route {
    for (pid, name) in running {
        match LOCKERS.iter().find(|(locker, _)| locker == name) {
            Some((_, UnlockBy::Signal)) => {
                return Route::Signal {
                    pid: *pid,
                    name: name.clone(),
                }
            }
            Some((_, UnlockBy::Cannot)) => return Route::Cannot(name.clone()),
            None => {}
        }
    }
    Route::Logind
}

/// The known lockers running as this user, from `/proc`. Inside a sandbox
/// only the sandbox's processes are visible: nothing is found and logind is
/// used, as before.
pub(crate) fn running_lockers() -> Vec<(i32, String)> {
    let uid = unsafe { libc::getuid() };
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    let mut lockers: Vec<(i32, String)> = entries
        .flatten()
        .filter_map(|entry| {
            let pid: i32 = entry.file_name().to_str()?.parse().ok()?;
            if entry.metadata().ok()?.uid() != uid {
                return None;
            }
            let comm = std::fs::read_to_string(entry.path().join("comm")).ok()?;
            let comm = comm.trim();
            LOCKERS
                .iter()
                .any(|(name, _)| *name == comm)
                .then(|| (pid, comm.to_string()))
        })
        .collect();
    // `swaylock -f` is two processes of one name: the one that checks the
    // password (the lower pid) and the lock screen. Only the lock screen
    // handles the signal, so it comes first.
    lockers.sort_by_key(|(pid, _)| {
        !std::fs::read_to_string(format!("/proc/{pid}/status"))
            .is_ok_and(|status| catches(&status, libc::SIGUSR1))
    });
    lockers
}

/// Whether the process with this `/proc/<pid>/status` has a handler for `signal`.
fn catches(status: &str, signal: i32) -> bool {
    status
        .lines()
        .find_map(|line| line.strip_prefix("SigCgt:"))
        .and_then(|mask| u64::from_str_radix(mask.trim(), 16).ok())
        .is_some_and(|mask| mask & (1 << (signal - 1)) != 0)
}

/// Why an unlock did not happen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum UnlockError {
    /// This lock screen cannot be unlocked from outside (its name).
    Unsupported(String),
    Failed(String),
}

/// Unlocks this user's session the way its lock screen listens. Returns the
/// route taken, so the caller can check it worked.
pub(crate) fn unlock() -> Result<Route, UnlockError> {
    let route = route(&running_lockers());
    match &route {
        Route::Cannot(name) => return Err(UnlockError::Unsupported(name.clone())),
        Route::Signal { pid, name } => {
            // hypridle/swayidle `unlock` hooks hear it too.
            let _ = crate::platform::Platform::current().lock.unlock();
            signal_locker(*pid, name).map_err(UnlockError::Failed)?;
        }
        Route::Logind => crate::platform::Platform::current()
            .lock
            .unlock()
            .map_err(UnlockError::Failed)?,
    }
    Ok(route)
}

/// `SIGUSR1` to `pid` only while it is still this user's locker `name`. A
/// pidfd pins the process across the check: a plain `kill` after the scan
/// (and the logind call before it) could reach whatever program was given
/// the pid of a locker that had just exited, and `SIGUSR1` ends most programs.
fn signal_locker(pid: i32, name: &str) -> Result<(), String> {
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    let raw = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) };
    if raw < 0 {
        return Err(format!("{name}: {}", std::io::Error::last_os_error()));
    }
    let pidfd = unsafe { OwnedFd::from_raw_fd(raw as i32) };
    let proc_dir = std::path::PathBuf::from(format!("/proc/{pid}"));
    let still_it = std::fs::metadata(&proc_dir)
        .is_ok_and(|meta| meta.uid() == unsafe { libc::getuid() })
        && std::fs::read_to_string(proc_dir.join("comm")).is_ok_and(|comm| comm.trim() == name);
    if !still_it {
        return Err(format!("{name} is no longer running"));
    }
    let sent = unsafe {
        libc::syscall(
            libc::SYS_pidfd_send_signal,
            pidfd.as_raw_fd(),
            libc::SIGUSR1,
            std::ptr::null::<libc::siginfo_t>(),
            0,
        )
    };
    if sent != 0 {
        return Err(format!("{name}: {}", std::io::Error::last_os_error()));
    }
    Ok(())
}

/// The session-bus screensavers: each answers `GetActive` and `Lock`.
const SCREENSAVERS: [(&str, &str); 6] = [
    (
        "org.freedesktop.ScreenSaver",
        "/org/freedesktop/ScreenSaver",
    ),
    ("org.freedesktop.ScreenSaver", "/ScreenSaver"),
    ("org.gnome.ScreenSaver", "/org/gnome/ScreenSaver"),
    ("org.cinnamon.ScreenSaver", "/org/cinnamon/ScreenSaver"),
    ("org.mate.ScreenSaver", "/org/mate/ScreenSaver"),
    ("org.xfce.ScreenSaver", "/org/xfce/ScreenSaver"),
];

/// Calls `method` on one screensaver; never starts one.
fn screensaver_call(
    bus: &gio::DBusConnection,
    (name, path): (&str, &str),
    method: &str,
) -> Option<gtk::glib::Variant> {
    bus.call_sync(
        Some(name),
        path,
        name,
        method,
        None,
        None,
        gio::DBusCallFlags::NO_AUTO_START,
        1_000,
        gio::Cancellable::NONE,
    )
    .ok()
}

/// Whether a session-bus screensaver says it is active. For lock screens
/// that do not keep logind's `LockedHint` (cinnamon-, mate-,
/// xfce4-screensaver, light-locker, cosmic-greeter).
fn screensaver_active() -> bool {
    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else {
        return false;
    };
    SCREENSAVERS.iter().any(|screensaver| {
        screensaver_call(&bus, *screensaver, "GetActive")
            .and_then(|reply| reply.get::<(bool,)>())
            .is_some_and(|(active,)| active)
    })
}

/// Whether any screensaver is there at all to hear a `Lock`.
fn screensaver_answers() -> bool {
    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else {
        return false;
    };
    SCREENSAVERS
        .iter()
        .any(|screensaver| screensaver_call(&bus, *screensaver, "GetActive").is_some())
}

/// Whether this session is locked: logind's `LockedHint`, a standalone
/// locker running, or the desktop's screensaver saying so.
pub(crate) fn locked() -> bool {
    crate::platform::Platform::current().lock.locked() == Some(true)
        || !running_lockers().is_empty()
        || screensaver_active()
}

/// UNLOCK-2d: whether the running lock screen can be unlocked from outside, read
/// from /proc at most every 3 s (the pill asks on every tick).
pub(crate) fn unlockable_cached() -> bool {
    static LAST: std::sync::Mutex<Option<(std::time::Instant, bool)>> = std::sync::Mutex::new(None);
    let now = std::time::Instant::now();
    if let Some((at, value)) = LAST.lock().ok().and_then(|last| *last) {
        if now.duration_since(at) < Duration::from_secs(3) {
            return value;
        }
    }
    let value = !matches!(route(&running_lockers()), Route::Cannot(_));
    if let Ok(mut last) = LAST.lock() {
        *last = Some((now, value));
    }
    value
}

/// The last [`locked`] sample, for [`locked_for_ui`].
static UI_LOCK: std::sync::Mutex<Option<(std::time::Instant, bool)>> = std::sync::Mutex::new(None);
static UI_LOCK_REFRESHING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// A sample older than this is refreshed.
const UI_LOCK_FRESH: Duration = Duration::from_secs(1);
/// A sample older than this is not trusted: read as locked.
const UI_LOCK_TRUSTED: Duration = Duration::from_secs(10);

/// Samples [`locked`] on a background thread (one at a time). Called when a
/// phone notification arrives, so the sample is fresh by the time the window
/// shows it.
pub(crate) fn refresh_locked_soon() {
    use std::sync::atomic::Ordering;
    // Tests never ask the real session bus.
    if cfg!(test) || UI_LOCK_REFRESHING.swap(true, Ordering::AcqRel) {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("desklink-lock-state".into())
        .spawn(|| {
            let locked = locked();
            if let Ok(mut sample) = UI_LOCK.lock() {
                *sample = Some((std::time::Instant::now(), locked));
            }
            UI_LOCK_REFRESHING.store(false, Ordering::Release);
        });
    if spawned.is_err() {
        UI_LOCK_REFRESHING.store(false, Ordering::Release);
    }
}

/// Whether this session is locked, for the GTK main thread: never blocks
/// ([`locked`] makes blocking D-Bus calls and scans `/proc`, C2). The last
/// background sample; one that is missing or too old reads as locked, so
/// private text stays off a lock screen until the state is known.
pub(crate) fn locked_for_ui() -> bool {
    let sample = UI_LOCK.lock().ok().and_then(|sample| *sample);
    let (locked, refresh) = ui_lock_answer(sample, std::time::Instant::now());
    if refresh {
        refresh_locked_soon();
    }
    locked
}

/// The last background sample of [`locked`], refreshed when stale; `None`
/// until one is fresh. Never blocks: for a loop that must not wait on D-Bus.
pub(crate) fn locked_sampled() -> Option<bool> {
    let sample = UI_LOCK.lock().ok().and_then(|sample| *sample);
    let now = std::time::Instant::now();
    if sample.is_none_or(|(at, _)| now.saturating_duration_since(at) >= UI_LOCK_FRESH) {
        refresh_locked_soon();
    }
    sample
        .filter(|(at, _)| now.saturating_duration_since(*at) < UI_LOCK_TRUSTED)
        .map(|(_, locked)| locked)
}

/// What [`locked_for_ui`] answers from `sample`, and whether to refresh it.
fn ui_lock_answer(
    sample: Option<(std::time::Instant, bool)>,
    now: std::time::Instant,
) -> (bool, bool) {
    match sample {
        Some((at, locked)) => {
            let age = now.saturating_duration_since(at);
            (locked || age >= UI_LOCK_TRUSTED, age >= UI_LOCK_FRESH)
        }
        None => (true, true),
    }
}

const WAYLAND_LOCKERS: &[&[&str]] = &[
    &["swaylock", "-f"],
    &["hyprlock"],
    &["gtklock", "-d"],
    &["waylock"],
];

/// The lockers DeskLink may start itself on a bare compositor or window
/// manager where nothing answered logind's `Lock`, in order of preference.
fn locker_commands(desktop: Desktop, wayland: bool) -> &'static [&'static [&'static str]] {
    match desktop {
        Desktop::Hyprland => &[
            &["hyprlock"],
            &["swaylock", "-f"],
            &["gtklock", "-d"],
            &["waylock"],
        ],
        Desktop::Sway => WAYLAND_LOCKERS,
        Desktop::Other if wayland => WAYLAND_LOCKERS,
        Desktop::I3 | Desktop::Other => &[&["i3lock"], &["xdg-screensaver", "lock"], &["slock"]],
        _ => &[],
    }
}

/// How long a lock screen gets to come up before DeskLink starts a locker.
const LOCK_CHECK_AFTER: Duration = Duration::from_millis(1_500);

/// Whether a locker of ours may follow a `Lock` somebody accepted. Only on a
/// bare compositor or window manager: a named desktop DeskLink does not know
/// (UKUI, Unity, Flashback) has a lock screen of its own, and a second locker on
/// top of it could not be unlocked from the phone.
fn may_stack_locker(desktop: Desktop, named: bool) -> bool {
    desktop.bare() && !(desktop == Desktop::Other && named)
}

/// Whether `XDG_CURRENT_DESKTOP` names a desktop that may bring its own lock
/// screen: labwc, niri, river and Wayfire are named too, and bring none.
fn names_a_full_desktop(name: &str) -> bool {
    !name.trim().is_empty() && !crate::platform::is_wlroots(name)
}

/// Whether the locale shows a 12-hour clock (it has AM/PM).
pub(crate) fn clock_12h() -> bool {
    gtk::glib::DateTime::now_local()
        .ok()
        .and_then(|now| now.format("%p").ok())
        .is_some_and(|half| !half.trim().is_empty())
}

/// How the time of day is written here, for `DateTime::format`.
pub(crate) fn clock_format() -> &'static str {
    "%H:%M"
}

/// Locks this session every way a desktop might listen: logind's `Lock`,
/// else the session-bus screensavers; and on a bare compositor that ignored
/// both (no swayidle/hypridle/xss-lock `lock` hook), a locker started here.
pub(crate) fn lock() {
    crate::device_links::glide::take_back_now();
    let mut asked = match crate::platform::Platform::current().lock.lock() {
        Ok(()) => true,
        Err(error) => {
            debug_log!("[Desktop] logind could not lock the session: {error}");
            false
        }
    };
    if !asked {
        if let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) {
            asked = SCREENSAVERS
                .iter()
                .any(|screensaver| screensaver_call(&bus, *screensaver, "Lock").is_some());
        }
    }
    let desktop = current();
    let named = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|name| names_a_full_desktop(&name));
    if asked && !may_stack_locker(desktop, named) {
        // The desktop's own lock screen is left to do it, but logind accepts a
        // Lock with nobody listening (no locker running): that is said.
        std::thread::spawn(|| {
            std::thread::sleep(LOCK_CHECK_AFTER);
            if !locked() && !screensaver_answers() {
                not_locked("This computer may not have locked: no screen locker is running");
            }
        });
        return;
    }
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
    std::thread::spawn(move || {
        if asked {
            std::thread::sleep(LOCK_CHECK_AFTER);
            if locked() {
                return;
            }
        }
        if start_locker(locker_commands(desktop, wayland)) {
            return;
        }
        not_locked(
            "This computer could not be locked: no lock screen answered and no locker is installed",
        );
    });
}

/// Runs the first of `commands` that is installed and works, until the screen
/// is unlocked again or it goes on in the background. One that fails at once
/// (it does not know this compositor) leaves the turn to the next.
fn start_locker(commands: &[&[&str]]) -> bool {
    commands.iter().any(|command| {
        let started = std::time::Instant::now();
        // `status` reaps it, so it never lingers as a zombie.
        std::process::Command::new(command[0])
            .args(&command[1..])
            .status()
            .is_ok_and(|status| status.success() || started.elapsed() > LOCK_CHECK_AFTER)
    })
}

/// A `Lock` from a device that locked nothing is told at this computer.
fn not_locked(message: &str) {
    eprintln!("[DeskLink] {message}");
    crate::device_links::webrtc::capture::notify(
        crate::device_links::daemon::DaemonEvent::DeskNotice {
            message: message.into(),
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// C2: the window reads the lock state without blocking, once per batch
    /// of mirrored notifications; an unknown or old state hides private text.
    #[test]
    fn the_window_never_samples_the_lock_state_itself() {
        let notices = crate::source_scan::production(include_str!("window/notices.rs"));
        assert!(!notices.contains("desktop_env::locked()"));
        assert!(notices.contains("desktop_env::locked_for_ui()"));
        let now = std::time::Instant::now();
        assert_eq!(ui_lock_answer(None, now), (true, true), "unknown: locked");
        assert_eq!(ui_lock_answer(Some((now, false)), now), (false, false));
        let old = now - Duration::from_secs(5);
        assert_eq!(ui_lock_answer(Some((old, false)), now), (false, true));
        let stale = now - Duration::from_secs(11);
        assert_eq!(ui_lock_answer(Some((stale, false)), now), (true, true));
    }

    #[test]
    fn a_locker_that_is_missing_or_fails_leaves_the_turn_to_the_next() {
        assert!(!start_locker(&[&["desklink-no-such-locker"], &["false"]]));
        assert!(start_locker(&[&["false"], &["true"]]));
    }

    /// Inside a throwaway compositor only: it locks that one's screen.
    #[test]
    #[ignore = "needs a throwaway compositor and one of the lockers"]
    fn live_a_locker_locks_a_small_compositor() {
        assert!(running_lockers().is_empty());
        assert!(start_locker(locker_commands(Desktop::Other, true)));
        std::thread::sleep(Duration::from_millis(500));
        assert!(!running_lockers().is_empty());
    }

    #[test]
    fn a_named_unknown_desktop_keeps_its_own_lock_screen() {
        assert!(
            !may_stack_locker(Desktop::Other, true),
            "UKUI, Unity, Flashback"
        );
        assert!(
            may_stack_locker(Desktop::Other, false),
            "a bare window manager"
        );
        assert!(names_a_full_desktop("UKUI") && !names_a_full_desktop(""));
        for bare in ["labwc:wlroots", "niri", "river", "Wayfire"] {
            assert!(!names_a_full_desktop(bare), "{bare} has no lock screen");
        }
        assert!(may_stack_locker(Desktop::Sway, true));
        assert!(!may_stack_locker(Desktop::Kde, true));
    }

    #[test]
    fn every_desktop_is_recognised_from_its_session_name() {
        for (name, desktop) in [
            ("GNOME", Desktop::Gnome),
            ("ubuntu:GNOME", Desktop::Gnome),
            ("GNOME-Flashback:GNOME", Desktop::Other),
            ("KDE", Desktop::Kde),
            ("COSMIC", Desktop::Cosmic),
            ("XFCE", Desktop::Xfce),
            ("X-Cinnamon", Desktop::Cinnamon),
            ("MATE", Desktop::Mate),
            ("Budgie:GNOME", Desktop::Budgie),
            ("LXQt", Desktop::Lxqt),
            ("Pantheon", Desktop::Pantheon),
            ("Deepin", Desktop::Deepin),
            ("sway", Desktop::Sway),
            ("Hyprland", Desktop::Hyprland),
            ("i3", Desktop::I3),
            ("niri", Desktop::Other),
            ("", Desktop::Other),
        ] {
            assert_eq!(detect(name), desktop, "{name}");
        }
    }

    #[test]
    fn every_desktop_has_its_own_tray_steps() {
        let all = [
            Desktop::Gnome,
            Desktop::Kde,
            Desktop::Cosmic,
            Desktop::Xfce,
            Desktop::Cinnamon,
            Desktop::Mate,
            Desktop::Budgie,
            Desktop::Lxqt,
            Desktop::Pantheon,
            Desktop::Deepin,
            Desktop::Sway,
            Desktop::Hyprland,
            Desktop::I3,
            Desktop::Other,
        ];
        let mut steps = std::collections::HashSet::new();
        for desktop in all {
            assert!(
                steps.insert(desktop.tray_setup()),
                "{desktop:?} has its own steps"
            );
        }
        assert!(Desktop::Kde.tray_setup().contains("System Tray"));
        assert!(Desktop::Cosmic.tray_setup().contains("Notifications Tray"));
        assert!(Desktop::Hyprland.tray_setup().contains("tray"));
    }

    #[test]
    fn the_lock_screen_decides_how_the_phone_unlocks() {
        let running = |names: &[&str]| -> Vec<(i32, String)> {
            names
                .iter()
                .enumerate()
                .map(|(pid, name)| (pid as i32 + 100, name.to_string()))
                .collect()
        };
        // The desktops' own lock screens: logind.
        assert_eq!(route(&running(&[])), Route::Logind);
        assert_eq!(route(&running(&["gnome-shell", "firefox"])), Route::Logind);
        // swaylock and hyprlock unlock on SIGUSR1, to that very process.
        assert_eq!(
            route(&running(&["swaylock"])),
            Route::Signal {
                pid: 100,
                name: "swaylock".into()
            }
        );
        assert_eq!(
            route(&running(&["waybar", "hyprlock"])),
            Route::Signal {
                pid: 101,
                name: "hyprlock".into()
            }
        );
        // The rest cannot be unlocked from outside: said, not tried.
        for locker in ["i3lock", "gtklock", "waylock", "xsecurelock", "slock"] {
            assert_eq!(
                route(&running(&[locker])),
                Route::Cannot(locker.into()),
                "{locker}"
            );
        }
        // A near name is not a locker.
        assert_eq!(route(&running(&["swaylock-helper"])), Route::Logind);
    }

    /// `swaylock -f`: the password half ignores the signal, the lock screen
    /// handles it (their real masks' shape).
    #[test]
    fn the_locker_that_listens_for_the_unlock_signal_is_told_apart() {
        let usr1 = libc::SIGUSR1;
        assert!(catches(
            "Name:\tswaylock\nSigIgn:\t0\nSigCgt:\t0000000000000200\n",
            usr1
        ));
        assert!(!catches(
            "SigIgn:\t0000000000000200\nSigCgt:\t0000000000000000\n",
            usr1
        ));
        assert!(!catches("", usr1));
    }

    /// The unlock signal reaches the locker it was meant for, and never a
    /// different program that holds the pid (a locker that exited and whose
    /// pid was reused).
    #[test]
    fn the_unlock_signal_only_reaches_the_locker_it_names() {
        let mut other = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let pid = other.id() as i32;
        // `spawn` returns once the kernel lets go of the parent, which is
        // before the exec has renamed the child: until then its comm is
        // still this test binary's (a window a loaded machine widens).
        let started = std::time::Instant::now();
        while std::fs::read_to_string(format!("/proc/{pid}/comm"))
            .map_or(true, |comm| comm.trim() != "sleep")
        {
            assert!(
                started.elapsed() < std::time::Duration::from_secs(60),
                "sleep never started"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(signal_locker(pid, "swaylock").is_err());
        assert!(
            other.try_wait().unwrap().is_none(),
            "a program that is not the locker was signalled"
        );
        // The same pid under its own name is signalled (SIGUSR1 ends sleep).
        assert_eq!(signal_locker(pid, "sleep"), Ok(()));
        let status = other.wait().unwrap();
        use std::os::unix::process::ExitStatusExt;
        assert_eq!(status.signal(), Some(libc::SIGUSR1));
    }

    #[test]
    fn a_bare_compositor_gets_a_locker_and_a_desktop_keeps_its_own() {
        assert_eq!(locker_commands(Desktop::Hyprland, true)[0], ["hyprlock"]);
        assert_eq!(locker_commands(Desktop::Sway, true)[0], ["swaylock", "-f"]);
        assert_eq!(locker_commands(Desktop::I3, false)[0], ["i3lock"]);
        assert_eq!(locker_commands(Desktop::Other, true)[0], ["swaylock", "-f"]);
        assert_eq!(locker_commands(Desktop::Other, false)[0], ["i3lock"]);
        for desktop in [Desktop::Gnome, Desktop::Kde, Desktop::Cosmic, Desktop::Xfce] {
            assert!(locker_commands(desktop, true).is_empty(), "{desktop:?}");
            assert!(!desktop.bare());
        }
    }
}
