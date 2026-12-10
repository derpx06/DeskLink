//! GNOME RemoteDesktop + ScreenCast portal adapter.
//!
//! A phone request is not itself permission to observe or inject. This module
//! obtains the shared XDG portal session first; the compositor presents its
//! local consent UI, and only a successful `Start` yields a PipeWire source and
//! permission to send input. Keep each instance on a dedicated worker thread:
//! portal requests may wait for a human and must not block WebRTC signaling.

use std::cell::Cell;
use std::cell::RefCell;
use std::os::fd::{FromRawFd, OwnedFd};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use gtk::gio::prelude::*;
use gtk::glib::variant::{ObjectPath, ToVariant};
use gtk::{gio, glib};

pub(crate) const PORTAL_BUS: &str = "org.freedesktop.portal.Desktop";
pub(crate) const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const REQUEST_INTERFACE: &str = "org.freedesktop.portal.Request";
pub(crate) const SESSION_INTERFACE: &str = "org.freedesktop.portal.Session";
const REMOTE_INTERFACE: &str = "org.freedesktop.portal.RemoteDesktop";
const SCREEN_INTERFACE: &str = "org.freedesktop.portal.ScreenCast";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);
/// RemoteDesktop `persist_mode`: remember while this process runs.
///
/// Measured on GNOME 50: asking for a *permanent* grant (2) removes the "Allow
/// Remote Interaction" switch from the consent dialog, so every remembered
/// grant came back view-only and phone control was refused. The session mode
/// keeps the switch; after one approval at the desk, later phone sessions
/// resume silently (0.1 s, keyboard + pointer) until DeskLink restarts.
const PERSIST_FOR_SESSION: u32 = 1;
/// Largest screen dimension accepted anywhere in the remote-desktop path.
const MAX_SCREEN_DIMENSION: f64 = 8192.0;
/// Longest run of typed text one input packet may carry.
const MAX_TYPED_TEXT_BYTES: usize = 1024;

/// How to put the pointer at `(x, y)` in the screen's logical space (what the
/// portal reports and the phone maps into): an absolute move in stream units,
/// then, when needed, a relative nudge in logical pixels.
///
/// Measured on GNOME 50 with a 133 % panel (1920x1200 logical, 2560x1600
/// pixels): `NotifyPointerMotionAbsolute` *places* the pointer at
/// `position / scale` — so it wants real pixels — but *refuses* ("Invalid
/// position") anything past the logical size in those same units. Absolute
/// moves alone can therefore never reach the right and bottom quarter of the
/// screen, the dock included. Relative motion is unbounded and unaccelerated,
/// so the remainder is covered with it.
pub(crate) fn pointer_move(
    x: f64,
    y: f64,
    logical: (i32, i32),
    pixels: Option<(i32, i32)>,
) -> ((f64, f64), Option<(f64, f64)>) {
    let x = x.clamp(0.0, (logical.0 - 1).max(0) as f64);
    let y = y.clamp(0.0, (logical.1 - 1).max(0) as f64);
    let (sx, sy) = match pixels {
        Some((pw, ph)) if logical.0 > 0 && logical.1 > 0 => {
            (pw as f64 / logical.0 as f64, ph as f64 / logical.1 as f64)
        }
        _ => (1.0, 1.0),
    };
    let (ax, ay) = (
        (x * sx).min((logical.0 - 1).max(0) as f64),
        (y * sy).min((logical.1 - 1).max(0) as f64),
    );
    let (rx, ry) = (x - ax / sx, y - ay / sy);
    let nudge = (rx.abs() >= 0.5 || ry.abs() >= 0.5).then_some((rx, ry));
    ((ax, ay), nudge)
}

/// The real pixel size `pointer_move` may scale by: GNOME only. Mutter's absolute motion was measured
/// to take real pixels (above). The portal's own rule, and what xdg-desktop-portal-kde does (its
/// `NotifyPointerMotionAbsolute` hands `x, y` unscaled to KWin's EIS device, which adds the
/// stream's region origin; nothing multiplies by a scale), is plain stream coordinates, so every
/// other backend gets those. Verified by source, not on hardware.
pub(crate) fn pixels_for_backend(desktop: &str, pixels: Option<(i32, i32)>) -> Option<(i32, i32)> {
    pixels.filter(|_| crate::platform::is_gnome_shell(desktop))
}

/// One shared screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PortalStream {
    pub node_id: u32,
    pub width: i32,
    pub height: i32,
    pub pipewire_serial: Option<u64>,
}

/// One stream from Start. A virtual monitor's (F2) has no `size`: the
/// caller chose it, and passes it as `virtual_size`.
fn parse_stream(
    stream: &glib::Variant,
    virtual_size: Option<(i32, i32)>,
) -> Result<PortalStream, String> {
    let node_id = stream
        .child_value(0)
        .get::<u32>()
        .ok_or_else(|| "Desktop portal returned an invalid PipeWire node".to_string())?;
    let properties = stream.child_value(1);
    let (width, height) = dict_value(&properties, "size")
        .and_then(|value| value.get::<(i32, i32)>())
        .or(virtual_size)
        .ok_or_else(|| "Desktop portal omitted screen stream dimensions".to_string())?;
    if node_id == 0 || !(1..=8192).contains(&width) || !(1..=8192).contains(&height) {
        return Err("Desktop portal returned invalid screen stream metadata".to_string());
    }
    Ok(PortalStream {
        node_id,
        width,
        height,
        pipewire_serial: dict_value(&properties, "pipewire-serial")
            .and_then(|value| value.get::<u64>()),
    })
}

pub(crate) struct PortalScreenSource {
    pub fd: OwnedFd,
    pub node_id: u32,
    pub pipewire_serial: Option<u64>,
    pub width: i32,
    pub height: i32,
    pub granted_device_types: u32,
    /// Resumes this grant next time without the consent dialog; present only
    /// if the user chose to remember it. Single-use: replaces the old one.
    pub restore_token: Option<String>,
    /// The first stream's input mapping (portal v2): the EIS region that
    /// belongs to it.
    pub mapping_id: Option<String>,
}

impl PortalScreenSource {
    /// The restore token worth keeping: only one for a grant that includes
    /// keyboard **and** pointer. A remembered view-only grant would resume
    /// silently forever and refuse the phone control, with nobody at the desk
    /// ever asked again; not remembering it brings the dialog back next time.
    pub(crate) fn token_to_remember(&self) -> Option<&str> {
        self.restore_token
            .as_deref()
            .filter(|_| self.granted_device_types & 3 == 3)
    }
}

/// Lives on one dedicated worker thread. The portal D-Bus object is deliberately
/// not exposed: all OS input calls must pass through a validated input lease in
/// the WebRTC coordinator before reaching these methods.
pub(crate) struct RemoteDesktopPortal {
    connection: gio::DBusConnection,
    session_handle: String,
    streams: Vec<PortalStream>,
    /// The screen being shown and controlled; pointer positions are in its
    /// coordinates.
    active_stream: Cell<usize>,
    /// The active screen's real pixel size, once the capture knows it.
    active_pixels: Cell<Option<(i32, i32)>>,
    session_guard: PortalSessionGuard,
    context: glib::MainContext,
    session_closed: Rc<Cell<bool>>,
    closed_subscription: Option<gio::SignalSubscriptionId>,
}

struct PortalSessionGuard {
    connection: gio::DBusConnection,
    handle: String,
    closed: bool,
}

impl PortalSessionGuard {
    fn close(&mut self) {
        if self.closed {
            return;
        }
        self.closed = true;
        let _ = self.connection.call_sync(
            Some(PORTAL_BUS),
            &self.handle,
            SESSION_INTERFACE,
            "Close",
            None,
            None,
            gio::DBusCallFlags::NONE,
            2_000,
            None::<&gio::Cancellable>,
        );
    }
}

/// Unsubscribes from a D-Bus signal when dropped, unless disarmed.
struct SubscriptionGuard {
    connection: gio::DBusConnection,
    id: Option<gio::SignalSubscriptionId>,
}

impl SubscriptionGuard {
    /// Hands the subscription to a longer-lived owner.
    fn disarm(mut self) -> gio::SignalSubscriptionId {
        self.id.take().expect("an armed subscription has an id")
    }
}

impl Drop for SubscriptionGuard {
    fn drop(&mut self) {
        if let Some(id) = self.id.take() {
            self.connection.signal_unsubscribe(id);
        }
    }
}

impl Drop for PortalSessionGuard {
    fn drop(&mut self) {
        self.close();
    }
}

/// What `start` says when the portal granted no screen: with a restore
/// token, usually a token for a screen layout that no longer exists.
pub(crate) const NO_SCREEN_STREAM: &str = "Desktop portal returned no screen stream";
/// What the phone is told when the portal offers no screens at all.
pub(crate) const PORTAL_NOT_RESPONDING: &str =
    "This computer's screen-sharing service isn't responding";
/// The same, once DeskLink has restarted that service.
pub(crate) const PORTAL_RESTARTING: &str =
    "This computer's screen-sharing service isn't responding — restarting it";
/// At most one restart of the portal frontend per this long.
const PORTAL_RESTART_EVERY: Duration = Duration::from_secs(600);
static LAST_PORTAL_RESTART: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);

/// ScreenCast `cursor_mode` from the portal's `AvailableCursorModes`:
/// embedded (2) when offered, else hidden (1), else metadata (4); `None`
/// (leave it out) when the portal offers none — asking for a mode it lacks
/// fails the whole share ("Unavailable cursor mode").
pub(crate) fn pick_cursor_mode(available: u32) -> Option<u32> {
    [2, 1, 4].into_iter().find(|mode| available & mode != 0)
}

/// A portal or D-Bus error as words for the phone. Raw GDBus text never
/// leaves this computer; it stays in the desk's log.
/// The phone's reason when the person at this computer said no.
pub(crate) const DECLINED_HERE: &str = "Screen sharing was declined on this computer";
/// The phone's reason when the portal refused because this computer is locked
/// (GNOME denies `CreateSession` under the lock screen; nobody said no).
pub(crate) const LOCKED_HERE: &str = "This computer is locked. Unlock it and try again";

/// [`plain_portal_error`], said as a locked computer when it is one.
pub(crate) fn plain_portal_error_when(error: &str, locked: bool) -> String {
    let plain = plain_portal_error(error);
    if locked && plain == DECLINED_HERE {
        LOCKED_HERE.to_string()
    } else {
        plain
    }
}

pub(crate) fn plain_portal_error(error: &str) -> String {
    let lower = error.to_ascii_lowercase();
    if error.starts_with(PORTAL_NOT_RESPONDING) {
        return error.to_string();
    }
    if lower.starts_with("desktop permission request") {
        return DECLINED_HERE.to_string();
    }
    if lower.contains("timed out") {
        return "Nobody answered the screen-sharing prompt on this computer".to_string();
    }
    if error == NO_SCREEN_STREAM {
        return "No screen was chosen on this computer".to_string();
    }
    if lower.contains("cursor mode")
        || lower.contains("serviceunknown")
        || lower.contains("unknownmethod")
        || lower.contains("connect to the desktop portal")
        || lower.contains("noreply")
    {
        return PORTAL_NOT_RESPONDING.to_string();
    }
    if lower.contains("gdbus")
        || lower.contains("org.freedesktop")
        || lower.contains("desktop portal")
        || lower.contains("pipewire")
        || lower.contains("invalidargument")
    {
        return "This computer could not start screen sharing".to_string();
    }
    // GStreamer's own words ("Failed to sync state with parent", a pad, an
    // element) mean nothing to the person holding the phone.
    if [
        "gstreamer",
        "screen capture",
        "screen track",
        "screen encoder",
        "sync state",
        "pad",
        "element",
        "webrtc",
        "negotiat",
    ]
    .iter()
    .any(|word| lower.contains(word))
    {
        return CAPTURE_FAILED.to_string();
    }
    error.to_string()
}

/// A capture that would not start, in words for the person holding the phone.
pub(crate) const CAPTURE_FAILED: &str = "The computer could not start sharing its screen. Try again; if it keeps happening, restart DeskLink on the computer.";

/// The ScreenCast portal's `(AvailableSourceTypes, AvailableCursorModes)`;
/// `None` when the portal does not answer.
fn screencast_offers(connection: &gio::DBusConnection, timeout_ms: i32) -> Option<(u32, u32)> {
    let get = |name: &str| {
        connection
            .call_sync(
                Some(PORTAL_BUS),
                PORTAL_PATH,
                "org.freedesktop.DBus.Properties",
                "Get",
                Some(&(SCREEN_INTERFACE, name).to_variant()),
                None,
                gio::DBusCallFlags::NONE,
                timeout_ms,
                None::<&gio::Cancellable>,
            )
            .ok()
            .and_then(|reply| reply.child_value(0).as_variant())
            .and_then(|value| value.get::<u32>())
    };
    Some((
        get("AvailableSourceTypes")?,
        get("AvailableCursorModes").unwrap_or(0),
    ))
}

/// Restarts the user's `xdg-desktop-portal.service` through systemd: after
/// its GNOME backend crashes, the frontend keeps answering with no source
/// types and no cursor modes until it restarts. Once per
/// [`PORTAL_RESTART_EVERY`]; whether it was asked to.
fn restart_portal_frontend(connection: &gio::DBusConnection) -> bool {
    {
        let Ok(mut last) = LAST_PORTAL_RESTART.lock() else {
            return false;
        };
        if last.is_some_and(|at| at.elapsed() < PORTAL_RESTART_EVERY) {
            eprintln!("[DeskLink] Screen-sharing portal offers no screens; restarted it recently, not again");
            return false;
        }
        *last = Some(Instant::now());
    }
    eprintln!(
        "[DeskLink] Screen-sharing portal offers no screens; restarting xdg-desktop-portal.service"
    );
    match connection.call_sync(
        Some("org.freedesktop.systemd1"),
        "/org/freedesktop/systemd1",
        "org.freedesktop.systemd1.Manager",
        "RestartUnit",
        Some(&("xdg-desktop-portal.service", "replace").to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        10_000,
        None::<&gio::Cancellable>,
    ) {
        Ok(_) => true,
        Err(error) => {
            eprintln!("[DeskLink] Could not restart xdg-desktop-portal.service: {error}");
            false
        }
    }
}

/// What one answer of the portal means for a share of `source_type`.
#[derive(Debug, PartialEq)]
enum PortalVerdict {
    Ready(Option<u32>),
    /// It answers, just without this kind of source (no VIRTUAL, say): a
    /// restart would not add it.
    Missing(u32),
    /// It answers with no source types at all: its backend died.
    Restart,
    /// No answer (timeout, D-Bus error): busy or slow, not proof of a dead
    /// backend. Restarting would drop every app's portal sessions.
    Silent,
}

fn portal_verdict(answer: Option<(u32, u32)>, source_type: u32) -> PortalVerdict {
    match answer {
        Some((types, modes)) if types & source_type != 0 => {
            PortalVerdict::Ready(pick_cursor_mode(modes))
        }
        Some((0, _)) => PortalVerdict::Restart,
        Some((types, _)) => PortalVerdict::Missing(types),
        None => PortalVerdict::Silent,
    }
}

/// The cursor mode to ask for, once the portal offers `source_type`
/// screens; restarts a portal that offers none (see
/// [`restart_portal_frontend`]) and waits for it to come back. A portal
/// that does not answer is asked three times with growing patience and is
/// never restarted.
fn ready_portal(connection: &gio::DBusConnection, source_type: u32) -> Result<Option<u32>, String> {
    let mut verdict = PortalVerdict::Silent;
    for timeout_ms in [3_000, 5_000, 10_000] {
        verdict = portal_verdict(screencast_offers(connection, timeout_ms), source_type);
        if verdict != PortalVerdict::Silent {
            break;
        }
    }
    match verdict {
        PortalVerdict::Ready(mode) => return Ok(mode),
        PortalVerdict::Missing(types) => {
            return Err(format!(
                "Desktop portal offers source types {types}, not {source_type}"
            ))
        }
        PortalVerdict::Silent => return Err(PORTAL_NOT_RESPONDING.to_string()),
        PortalVerdict::Restart => {}
    }
    if !restart_portal_frontend(connection) {
        return Err(PORTAL_NOT_RESPONDING.to_string());
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        thread::sleep(Duration::from_millis(500));
        if let PortalVerdict::Ready(mode) =
            portal_verdict(screencast_offers(connection, 3_000), source_type)
        {
            eprintln!("[DeskLink] Screen-sharing portal is back after its restart");
            return Ok(mode);
        }
    }
    Err(PORTAL_RESTARTING.to_string())
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum PortalInputAction {
    RelativeMotion(f64, f64),
    AbsoluteMotion(f64, f64),
    /// A place as fractions (0..=1) of the active screen: the drawing pad,
    /// which knows its own size but not the screen's.
    NormalizedMotion(f64, f64),
    Button {
        evdev_code: i32,
        pressed: bool,
    },
    Scroll(f64, f64),
    Key {
        keysym: i32,
        pressed: bool,
    },
    TypeText {
        text: String,
        modifiers: u32,
    },
}

/// What a desktop share needs from the system whose screen it shares: the
/// XDG portal session ([`RemoteDesktopPortal`]) or, on X11 desktops without
/// one, [`super::x11_desktop::X11Desktop`]. Every call comes from the share's
/// worker thread, after the coordinator has checked the phone's input lease.
pub(crate) trait DesktopSession {
    /// The screen being shown and controlled.
    fn active(&self) -> PortalStream;
    /// How many screens are shared.
    fn stream_count(&self) -> usize;
    /// Makes the next shared screen the active one and returns it.
    fn next_stream(&self) -> PortalStream;
    fn knows_active_pixels(&self) -> bool;
    /// Waits for the share's input to be usable (an extended display's EIS
    /// region); run after `screen-ready` is sent, since only the first tap
    /// needs it. Nothing to wait for by default.
    fn settle_input(&self, _cancel: &AtomicBool) {}
    /// Records the active screen's real pixel size (from the capture).
    fn set_active_pixels(&self, size: (i32, i32));
    /// Whether the session ended underneath the share (revoked, X server gone).
    fn is_session_closed(&self) -> bool;
    fn pointer_motion(&self, dx: f64, dy: f64) -> Result<(), String>;
    /// `(x, y)` in the active screen's logical coordinates.
    fn pointer_motion_absolute(&self, x: f64, y: f64) -> Result<(), String>;
    fn pointer_button(&self, evdev_button: i32, pressed: bool) -> Result<(), String>;
    fn pointer_axis(&self, dx: f64, dy: f64, finish: bool) -> Result<(), String>;
    fn keyboard_keysym(&self, keysym: i32, pressed: bool) -> Result<(), String>;
    /// Several key events, in order (I1). The portal sends them without waiting
    /// for each reply; an error is the first one any call gave, the later calls
    /// having been made all the same.
    fn keyboard_keysyms(&self, keys: &[(i32, bool)]) -> Result<(), String> {
        let mut first = Ok(());
        for (keysym, pressed) in keys {
            let result = self.keyboard_keysym(*keysym, *pressed);
            first = first.and(result);
        }
        first
    }

    fn apply(&self, action: PortalInputAction) -> Result<(), String> {
        match action {
            PortalInputAction::RelativeMotion(dx, dy) => self.pointer_motion(dx, dy),
            PortalInputAction::AbsoluteMotion(x, y) => self.pointer_motion_absolute(x, y),
            PortalInputAction::NormalizedMotion(x, y) => {
                let stream = self.active();
                self.pointer_motion_absolute(
                    x.clamp(0.0, 1.0) * f64::from(stream.width),
                    y.clamp(0.0, 1.0) * f64::from(stream.height),
                )
            }
            PortalInputAction::Button {
                evdev_code,
                pressed,
            } => self.pointer_button(evdev_code, pressed),
            // One open gesture while the fingers move; the service loop
            // finishes it once they stop (see `SCROLL_FINISH_AFTER`). Finishing
            // every step made each one a separate fling.
            PortalInputAction::Scroll(dx, dy) => self.pointer_axis(dx, dy, false),
            PortalInputAction::Key { keysym, pressed } => self.keyboard_keysym(keysym, pressed),
            PortalInputAction::TypeText { text, modifiers } => type_text(self, &text, modifiers),
        }
    }

    fn release_all(&self) {
        // The service loop tracks keys/buttons it pressed and passes explicit
        // releases. This neutral motion/axis finish ensures a final scroll
        // gesture is closed when a lease or transport disappears.
        let _ = self.pointer_axis(0.0, 0.0, true);
    }
}

impl RemoteDesktopPortal {
    /// Creates one portal session, selects a single monitor, and asks the host
    /// to approve screen capture plus keyboard/pointer control.
    /// `cancel` is polled while a request waits for the human, so a phone that
    /// released (or replaced) the share does not leave a consent dialog open —
    /// and an approval nobody is waiting for cannot start a capture.
    pub(crate) fn start(
        parent_window: &str,
        cancel: &AtomicBool,
        restore_token: Option<&str>,
    ) -> Result<(Self, PortalScreenSource), String> {
        Self::start_sources(parent_window, cancel, restore_token, None)
    }

    /// A new virtual monitor of `size` pixels instead of a monitor (F2's
    /// extended display). The portal stream has no size of its own: the
    /// capture's caps create the monitor at this size.
    pub(crate) fn start_virtual(
        cancel: &AtomicBool,
        restore_token: Option<&str>,
        size: (i32, i32),
    ) -> Result<(Self, PortalScreenSource), String> {
        Self::start_sources("", cancel, restore_token, Some(size))
    }

    fn start_sources(
        parent_window: &str,
        cancel: &AtomicBool,
        restore_token: Option<&str>,
        virtual_size: Option<(i32, i32)>,
    ) -> Result<(Self, PortalScreenSource), String> {
        let connection = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>)
            .map_err(|error| format!("Could not connect to the desktop portal: {error}"))?;
        let cursor_mode = ready_portal(&connection, if virtual_size.is_some() { 4 } else { 1 })?;
        // wlroots compositors (sway, Hyprland, labwc, river, niri) have
        // ScreenCast but no RemoteDesktop: the phone then watches, view
        // only, as after a GNOME grant without Allow Remote Interaction.
        // A new monitor needs RemoteDesktop's input socket, so not there.
        let remote = offers(&connection, REMOTE_INTERFACE);
        if !remote && virtual_size.is_some() {
            return Err("This desktop cannot add a screen for the device".to_string());
        }
        let session_interface = if remote {
            REMOTE_INTERFACE
        } else {
            SCREEN_INTERFACE
        };
        let context = glib::MainContext::new();
        context
            .with_thread_default(|| {
                let create_options = options(|dict| {
                    dict.insert("handle_token", token());
                    dict.insert("session_handle_token", token());
                });
                let created = request(
                    &context,
                    &connection,
                    cancel,
                    PORTAL_PATH,
                    session_interface,
                    "CreateSession",
                    tuple([create_options]),
                )?;
                let session_handle = lookup::<String>(&created, "session_handle")?
                    .ok_or_else(|| "Desktop portal returned no session handle".to_string())?;
                ObjectPath::try_from(session_handle.clone())
                    .map_err(|_| "Desktop portal returned an invalid session handle".to_string())?;
                let session_guard = PortalSessionGuard {
                    connection: connection.clone(),
                    handle: session_handle.clone(),
                    closed: false,
                };
                let session_closed = Rc::new(Cell::new(false));
                let closed_flag = Rc::clone(&session_closed);
                // Held in a guard so that every early `?` below unsubscribes;
                // each denied session used to leak a D-Bus match rule.
                let closed_subscription = SubscriptionGuard {
                    connection: connection.clone(),
                    id: Some(connection.signal_subscribe(
                        Some(PORTAL_BUS),
                        Some(SESSION_INTERFACE),
                        Some("Closed"),
                        Some(&session_handle),
                        None,
                        gio::DBusSignalFlags::NONE,
                        move |_, _, _, _, _, _| closed_flag.set(true),
                    )),
                };

                let session_arg = object_path(&session_handle)?;
                if remote {
                    let device_options = options(|dict| {
                        // Keyboard and pointer. The grant is remembered so the
                        // phone alone can resume it later; a stored token resumes
                        // it now. A stale or revoked token brings the dialog back.
                        dict.insert("types", 3u32);
                        // Debug builds: DESKLINK_PORTAL_PERSIST overrides, to test
                        // how GNOME's dialog behaves in each mode.
                        let persist_mode = if cfg!(debug_assertions) {
                            std::env::var("DESKLINK_PORTAL_PERSIST")
                                .ok()
                                .and_then(|mode| mode.parse().ok())
                                .unwrap_or(PERSIST_FOR_SESSION)
                        } else {
                            PERSIST_FOR_SESSION
                        };
                        dict.insert("persist_mode", persist_mode);
                        if let Some(restore) = restore_token {
                            dict.insert("restore_token", restore);
                        }
                        dict.insert("handle_token", token());
                    });
                    request(
                        &context,
                        &connection,
                        cancel,
                        PORTAL_PATH,
                        REMOTE_INTERFACE,
                        "SelectDevices",
                        tuple([session_arg.clone(), device_options]),
                    )?;
                }

                let source_options = options(|dict| {
                    if virtual_size.is_some() {
                        dict.insert("types", 4u32); // VIRTUAL
                        dict.insert("multiple", false);
                    } else {
                        dict.insert("types", 1u32); // MONITOR
                                                    // All screens may be shared at once; the phone switches.
                        dict.insert("multiple", true);
                    }
                    if let Some(mode) = cursor_mode {
                        dict.insert("cursor_mode", mode);
                    }
                    dict.insert("handle_token", token());
                });
                request(
                    &context,
                    &connection,
                    cancel,
                    PORTAL_PATH,
                    SCREEN_INTERFACE,
                    "SelectSources",
                    tuple([session_arg.clone(), source_options]),
                )?;

                let start_options = options(|dict| {
                    dict.insert("handle_token", token());
                });
                let started = request(
                    &context,
                    &connection,
                    cancel,
                    PORTAL_PATH,
                    session_interface,
                    "Start",
                    tuple([
                        session_arg.clone(),
                        parent_window.to_variant(),
                        start_options,
                    ]),
                )?;
                // A portal that reports no `devices` granted none. That must
                // leave the screen view working; only control is withheld.
                let granted_device_types = lookup::<u32>(&started, "devices")?.unwrap_or(0);
                let restore_token = lookup::<String>(&started, "restore_token")?;
                let streams =
                    dict_value(&started, "streams").ok_or_else(|| NO_SCREEN_STREAM.to_string())?;
                // Every screen the user shared — a laptop and a monitor, say —
                // so the phone can switch between them without another dialog.
                let mapping_id = (streams.n_children() > 0)
                    .then(|| dict_value(&streams.child_value(0).child_value(1), "mapping_id"))
                    .flatten()
                    .and_then(|value| value.str().map(str::to_string));
                let streams = (0..streams.n_children())
                    .map(|index| parse_stream(&streams.child_value(index), virtual_size))
                    .collect::<Result<Vec<_>, _>>()?;
                let first = *streams
                    .first()
                    .ok_or_else(|| NO_SCREEN_STREAM.to_string())?;
                let (node_id, size, pipewire_serial) = (
                    first.node_id,
                    (first.width, first.height),
                    first.pipewire_serial,
                );

                let pipewire_reply = connection
                    .call_with_unix_fd_list_sync(
                        Some(PORTAL_BUS),
                        PORTAL_PATH,
                        SCREEN_INTERFACE,
                        "OpenPipeWireRemote",
                        Some(&tuple([session_arg, options(|_| {})])),
                        None,
                        gio::DBusCallFlags::NONE,
                        10_000,
                        None::<&gio::UnixFDList>,
                        None::<&gio::Cancellable>,
                    )
                    .map_err(|error| {
                        format!("Could not open the approved PipeWire stream: {error}")
                    })?;
                let fd_index = pipewire_fd_index(&pipewire_reply.0)?;
                let fd_list = pipewire_reply
                    .1
                    .ok_or_else(|| "Desktop portal omitted the PipeWire FD list".to_string())?;
                let raw_fd = fd_list.get(fd_index).map_err(|error| {
                    format!("Could not receive the approved PipeWire FD: {error}")
                })?;
                let fd = unsafe { OwnedFd::from_raw_fd(raw_fd) };

                Ok((
                    Self {
                        connection: connection.clone(),
                        session_handle,
                        streams: streams.clone(),
                        active_stream: Cell::new(0),
                        active_pixels: Cell::new(None),
                        session_guard,
                        context: context.clone(),
                        session_closed,
                        closed_subscription: Some(closed_subscription.disarm()),
                    },
                    PortalScreenSource {
                        fd,
                        node_id,
                        pipewire_serial,
                        width: size.0,
                        height: size.1,
                        granted_device_types,
                        restore_token,
                        mapping_id,
                    },
                ))
            })
            .map_err(|error| error.to_string())?
    }

    pub(crate) fn keyboard_keycode(&self, keycode: i32, pressed: bool) -> Result<(), String> {
        self.notify(
            "NotifyKeyboardKeycode",
            tuple([
                object_path(&self.session_handle)?,
                options(|_| {}),
                keycode.to_variant(),
                u32::from(pressed).to_variant(),
            ]),
        )
    }

    /// The session's EIS socket (RemoteDesktop v2). Once it is asked for,
    /// the session's input goes through it: the D-Bus `Notify*` calls are
    /// refused from then on.
    pub(crate) fn connect_to_eis(&self) -> Result<OwnedFd, String> {
        let reply = self
            .connection
            .call_with_unix_fd_list_sync(
                Some(PORTAL_BUS),
                PORTAL_PATH,
                REMOTE_INTERFACE,
                "ConnectToEIS",
                Some(&tuple([
                    object_path(&self.session_handle)?,
                    options(|_| {}),
                ])),
                None,
                gio::DBusCallFlags::NONE,
                10_000,
                None::<&gio::UnixFDList>,
                None::<&gio::Cancellable>,
            )
            .map_err(|error| {
                format!("This desktop cannot route input to a new display: {error}")
            })?;
        let index = pipewire_fd_index(&reply.0)?;
        let list = reply
            .1
            .ok_or_else(|| "Desktop portal omitted the input socket".to_string())?;
        let raw = list
            .get(index)
            .map_err(|error| format!("Could not receive the input socket: {error}"))?;
        // SAFETY: `get` returned a fresh descriptor this side now owns.
        Ok(unsafe { OwnedFd::from_raw_fd(raw) })
    }

    fn notify_batch(&self, calls: Vec<(&'static str, glib::Variant)>) -> Result<(), String> {
        call_batch(&self.context, &self.connection, calls)
    }

    fn notify(&self, method: &str, parameters: glib::Variant) -> Result<(), String> {
        self.connection
            .call_sync(
                Some(PORTAL_BUS),
                PORTAL_PATH,
                REMOTE_INTERFACE,
                method,
                Some(&parameters),
                None,
                gio::DBusCallFlags::NONE,
                2_000,
                None::<&gio::Cancellable>,
            )
            .map(|_| ())
            .map_err(|error| format!("Desktop portal rejected {method}: {error}"))
    }
}

impl DesktopSession for RemoteDesktopPortal {
    fn active(&self) -> PortalStream {
        self.streams[self.active_stream.get().min(self.streams.len() - 1)]
    }

    /// How many screens the user shared.
    fn stream_count(&self) -> usize {
        self.streams.len()
    }

    /// Makes the next shared screen the active one and returns it.
    fn next_stream(&self) -> PortalStream {
        self.active_stream
            .set((self.active_stream.get() + 1) % self.streams.len());
        self.active_pixels.set(None);
        self.active()
    }

    fn knows_active_pixels(&self) -> bool {
        self.active_pixels.get().is_some()
    }

    /// Records the active screen's real pixel size (from the capture).
    fn set_active_pixels(&self, size: (i32, i32)) {
        if size.0 > 0 && size.1 > 0 {
            self.active_pixels.set(Some(size));
        }
    }

    fn pointer_motion(&self, dx: f64, dy: f64) -> Result<(), String> {
        self.notify(
            "NotifyPointerMotion",
            tuple([
                object_path(&self.session_handle)?,
                options(|_| {}),
                dx.to_variant(),
                dy.to_variant(),
            ]),
        )
    }

    fn is_session_closed(&self) -> bool {
        while self.context.pending() {
            self.context.iteration(false);
        }
        self.session_closed.get()
    }

    fn pointer_motion_absolute(&self, x: f64, y: f64) -> Result<(), String> {
        let stream = self.active();
        let ((x, y), nudge) = pointer_move(
            x,
            y,
            (stream.width, stream.height),
            pixels_for_backend(
                &std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default(),
                self.active_pixels.get(),
            ),
        );
        self.notify(
            "NotifyPointerMotionAbsolute",
            tuple([
                object_path(&self.session_handle)?,
                options(|_| {}),
                stream.node_id.to_variant(),
                x.to_variant(),
                y.to_variant(),
            ]),
        )?;
        if let Some((dx, dy)) = nudge {
            self.pointer_motion(dx, dy)?;
        }
        Ok(())
    }

    fn pointer_button(&self, evdev_button: i32, pressed: bool) -> Result<(), String> {
        self.notify(
            "NotifyPointerButton",
            tuple([
                object_path(&self.session_handle)?,
                options(|_| {}),
                evdev_button.to_variant(),
                u32::from(pressed).to_variant(),
            ]),
        )
    }

    fn pointer_axis(&self, dx: f64, dy: f64, finish: bool) -> Result<(), String> {
        self.notify(
            "NotifyPointerAxis",
            tuple([
                object_path(&self.session_handle)?,
                options(|dict| dict.insert("finish", finish)),
                dx.to_variant(),
                dy.to_variant(),
            ]),
        )
    }

    fn keyboard_keysym(&self, keysym: i32, pressed: bool) -> Result<(), String> {
        self.notify(
            "NotifyKeyboardKeysym",
            tuple([
                object_path(&self.session_handle)?,
                options(|_| {}),
                keysym.to_variant(),
                u32::from(pressed).to_variant(),
            ]),
        )
    }

    fn keyboard_keysyms(&self, keys: &[(i32, bool)]) -> Result<(), String> {
        let handle = object_path(&self.session_handle)?;
        self.notify_batch(
            keys.iter()
                .map(|(keysym, pressed)| {
                    (
                        "NotifyKeyboardKeysym",
                        tuple([
                            handle.clone(),
                            options(|_| {}),
                            keysym.to_variant(),
                            u32::from(*pressed).to_variant(),
                        ]),
                    )
                })
                .collect(),
        )
    }
}

impl Drop for RemoteDesktopPortal {
    fn drop(&mut self) {
        if let Some(subscription) = self.closed_subscription.take() {
            self.connection.signal_unsubscribe(subscription);
        }
        // `session_guard` closes the session after the signal is detached.
    }
}

/// Set by the window's Cancel while [`preauthorize_remote_control`] waits for the dialog.
static CANCEL_APPROVAL: AtomicBool = AtomicBool::new(false);

/// Ends a pending [`preauthorize_remote_control`] wait.
pub(crate) fn cancel_preauthorize() {
    CANCEL_APPROVAL.store(true, Ordering::Release);
}

/// Asks at the desk, now, for the grant a phone will later resume silently —
/// so the person holding only the phone never meets a dialog. Returns whether
/// control (not just the picture) was granted; only then is it remembered.
/// Blocks until the dialog is answered; run it off the UI thread.
pub(crate) fn preauthorize_remote_control(device_id: &str) -> Result<bool, String> {
    if super::x11_desktop::wanted() {
        // No portal, so no dialog: this click at the desk is the approval.
        let desk = super::x11_desktop::X11Desktop::connect()?;
        crate::device_links::config::set_remote_desktop_token(
            device_id,
            Some(super::x11_desktop::DESK_APPROVAL),
        );
        return Ok(desk.can_control());
    }
    CANCEL_APPROVAL.store(false, Ordering::Release);
    let (portal, source) = RemoteDesktopPortal::start("", &CANCEL_APPROVAL, None)?;
    let token = source.token_to_remember();
    crate::device_links::config::set_remote_desktop_token(device_id, token);
    drop(portal);
    Ok(token.is_some())
}

/// Whether the desktop portal offers RemoteDesktop and ScreenCast at all. The
/// portals of Cinnamon, MATE and XFCE do not export them.
pub(crate) fn portal_available() -> bool {
    let Ok(connection) = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>) else {
        return false;
    };
    [REMOTE_INTERFACE, SCREEN_INTERFACE]
        .into_iter()
        .all(|interface| offers(&connection, interface))
}

/// Whether the portal has `interface` (it answers for its version).
fn offers(connection: &gio::DBusConnection, interface: &str) -> bool {
    connection
        .call_sync(
            Some(PORTAL_BUS),
            PORTAL_PATH,
            "org.freedesktop.DBus.Properties",
            "Get",
            Some(&(interface, "version").to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            2_000,
            None::<&gio::Cancellable>,
        )
        .is_ok()
}

pub(crate) fn input_actions(
    packet: &crate::device_links::packet::NetworkPacket,
) -> Result<Vec<PortalInputAction>, String> {
    use PortalInputAction as Action;

    let bounded = |name: &str, low: f64, high: f64| -> Result<f64, String> {
        let value = packet
            .body
            .get(name)
            .and_then(serde_json::Value::as_f64)
            .unwrap_or(0.0);
        if value.is_finite() {
            Ok(value.clamp(low, high))
        } else {
            Err(format!("DeskLink remote input {name} is not finite"))
        }
    };
    // A relative delta is a per-event nudge; a position is a place on screen.
    // Clamping positions like deltas pinned taps on any desktop wider than 2000
    // logical pixels.
    let number = |name: &str| bounded(name, -2000.0, 2000.0);
    let position = |name: &str| bounded(name, 0.0, MAX_SCREEN_DIMENSION);
    let dx = number("dx")?;
    let dy = number("dy")?;
    let has_x = packet.body.contains_key("x");
    let has_y = packet.body.contains_key("y");
    if has_x != has_y {
        return Err("DeskLink absolute pointer input needs both x and y".to_string());
    }
    let mut actions = Vec::new();
    if has_x {
        actions.push(Action::AbsoluteMotion(position("x")?, position("y")?));
    }

    if packet.get_bool("scroll").unwrap_or(false) {
        actions.push(Action::Scroll(dx, dy));
    } else if packet.get_bool("singleclick").unwrap_or(false) {
        actions.extend(click_actions(0x110, 1)); // BTN_LEFT
    } else if packet.get_bool("doubleclick").unwrap_or(false) {
        actions.extend(click_actions(0x110, 2));
    } else if packet.get_bool("middleclick").unwrap_or(false) {
        actions.extend(click_actions(0x112, 1)); // BTN_MIDDLE
    } else if packet.get_bool("rightclick").unwrap_or(false) {
        actions.extend(click_actions(0x111, 1)); // BTN_RIGHT
    } else if packet.get_bool("singlehold").unwrap_or(false) {
        actions.push(Action::Button {
            evdev_code: 0x110,
            pressed: true,
        });
    } else if packet.get_bool("singlerelease").unwrap_or(false) {
        actions.push(Action::Button {
            evdev_code: 0x110,
            pressed: false,
        });
    } else if let Some(key) = packet.get_str("key") {
        if key.len() > MAX_TYPED_TEXT_BYTES {
            return Err("DeskLink remote keyboard input is too long".to_string());
        }
        actions.push(Action::TypeText {
            text: key.to_string(),
            modifiers: modifier_mask(packet),
        });
    } else if let Some(key) = packet.get_i64("specialKey") {
        // A key this build does not know is said, never dropped in silence.
        let Some(keysym) = special_key_to_keysym(key) else {
            return Err(format!(
                "This computer does not know a key your device sent (code {key}). Update DeskLink on this computer."
            ));
        };
        {
            let modifiers = modifier_keysyms(modifier_mask(packet));
            for modifier in &modifiers {
                actions.push(Action::Key {
                    keysym: *modifier,
                    pressed: true,
                });
            }
            actions.push(Action::Key {
                keysym,
                pressed: true,
            });
            actions.push(Action::Key {
                keysym,
                pressed: false,
            });
            for modifier in modifiers.into_iter().rev() {
                actions.push(Action::Key {
                    keysym: modifier,
                    pressed: false,
                });
            }
        }
    }

    if actions.is_empty() && (dx != 0.0 || dy != 0.0) {
        actions.push(Action::RelativeMotion(dx, dy));
    }
    Ok(actions)
}

fn click_actions(evdev_code: i32, click_count: u8) -> Vec<PortalInputAction> {
    let mut actions = Vec::with_capacity(click_count as usize * 2);
    for _ in 0..click_count {
        actions.push(PortalInputAction::Button {
            evdev_code,
            pressed: true,
        });
        actions.push(PortalInputAction::Button {
            evdev_code,
            pressed: false,
        });
    }
    actions
}

fn modifier_mask(packet: &crate::device_links::packet::NetworkPacket) -> u32 {
    u32::from(packet.get_bool("ctrl").unwrap_or(false))
        | (u32::from(packet.get_bool("alt").unwrap_or(false)) << 1)
        | (u32::from(packet.get_bool("shift").unwrap_or(false)) << 2)
        | (u32::from(packet.get_bool("super").unwrap_or(false)) << 3)
}

fn modifier_keysyms(mask: u32) -> Vec<i32> {
    [(1, 0xffe3), (2, 0xffe9), (4, 0xffe1), (8, 0xffeb)]
        .into_iter()
        .filter_map(|(bit, keysym)| (mask & bit != 0).then_some(keysym))
        .collect()
}

fn special_key_to_keysym(key: i64) -> Option<i32> {
    Some(match key {
        1 => 0xff08,                           // Backspace
        2 => 0xff09,                           // Tab
        3 | 12 => 0xff0d,                      // Return
        4 => 0xff51,                           // Left
        5 => 0xff52,                           // Up
        6 => 0xff53,                           // Right
        7 => 0xff54,                           // Down
        8 => 0xff55,                           // PageUp
        9 => 0xff56,                           // PageDown
        10 => 0xff50,                          // Home
        11 => 0xff57,                          // End
        13 => 0xffff,                          // Delete
        14 => 0xff1b,                          // Escape
        15 => 0xff61,                          // Print Screen (SysRq)
        16 => 0xff14,                          // Scroll Lock
        17 => 0xff63,                          // Insert
        18 => 0xffe5,                          // Caps Lock
        19 => 0xff7f,                          // Num Lock
        21..=32 => 0xffbe + (key as i32 - 21), // F1..F12
        40 => 0xffeb,                          // Super (GNOME Activities)
        _ => return None,
    })
}

/// The bit of Shift in [`modifier_mask`].
const SHIFT_BIT: u32 = 4;

/// The keysym and modifiers to send for one typed character. Shift alone is
/// never held around a letter or a shifted symbol: the compositor presses
/// Shift itself for such a keysym, and a second press of ours on top of it
/// ("multiple virtual key presses", gnome-shell 2026-12-10) left the desk's
/// Shift held after remote typing. A letter is sent in its capital instead.
/// With Ctrl, Alt or Super, Shift is part of the shortcut and stays.
fn shifted(keysym: i32, mask: u32) -> (i32, u32) {
    if mask != SHIFT_BIT {
        return (keysym, mask);
    }
    let Some(character) = u8::try_from(keysym).ok().map(char::from) else {
        return (keysym, mask);
    };
    if character.is_ascii_alphabetic() {
        return (i32::from(character.to_ascii_uppercase() as u8), 0);
    }
    if "!@#$%^&*()_+{}|:\"<>?~".contains(character) {
        return (keysym, 0);
    }
    (keysym, mask)
}

/// The error a display's keyboard gives for a keysym no key types.
pub(crate) const NO_KEY_TYPES: &str = "No key types keysym";

fn type_text(
    portal: &(impl DesktopSession + ?Sized),
    text: &str,
    modifier_mask: u32,
) -> Result<(), String> {
    let modifiers = modifier_keysyms(modifier_mask);
    let keysyms = text_keysyms(text);
    let mut skipped = 0usize;
    // I1: a few characters go out together (modifiers down, key down and up,
    // modifiers up for each), not one blocking call per key event.
    for chunk in keysyms.chunks(16) {
        let mut events = Vec::with_capacity(chunk.len() * (2 + 2 * modifiers.len()));
        for keysym in chunk {
            let (keysym, mask) = shifted(*keysym, modifier_mask);
            let keysym = &keysym;
            let modifiers = modifier_keysyms(mask);
            events.extend(modifiers.iter().map(|modifier| (*modifier, true)));
            events.push((*keysym, true));
            events.push((*keysym, false));
            events.extend(modifiers.iter().rev().map(|modifier| (*modifier, false)));
        }
        if let Err(error) = portal.keyboard_keysyms(&events) {
            // Whatever failed, never leave a modifier (or a key) held down.
            for (keysym, _) in events.iter().filter(|(_, pressed)| *pressed) {
                let _ = portal.keyboard_keysym(*keysym, false);
            }
            // No key of this layout types it (an accent on a US layout, an
            // Indic letter in an Extend display): every call of the batch was
            // made, so the rest of the text is typed; skip that character.
            if error.starts_with(NO_KEY_TYPES) {
                skipped += 1;
                continue;
            }
            return Err(error);
        }
    }
    if skipped > 0 {
        eprintln!("[DeskLink] {skipped} character(s) have no key on this keyboard layout and were skipped");
    }
    Ok(())
}

/// Position of the PipeWire fd in the reply's fd list.
///
/// `OpenPipeWireRemote` returns `(h)`: a D-Bus *handle*, which is an index into
/// the fd list that travels with the reply. It is a different variant type from
/// `i32`, so reading it as one never succeeds.
pub(crate) fn pipewire_fd_index(reply: &glib::Variant) -> Result<i32, String> {
    reply
        .child_value(0)
        .get::<glib::variant::Handle>()
        .map(|handle| handle.0)
        .ok_or_else(|| "Desktop portal returned an invalid PipeWire FD handle".to_string())
}

/// The keysyms that type `text`.
///
/// Newline and tab are keys, not characters: sent as raw keysyms 0x0a / 0x09
/// they press nothing, so typed text silently stopped at the first line break.
/// Other control characters are dropped rather than sent as meaningless keys.
fn text_keysyms(text: &str) -> Vec<i32> {
    let mut previous = '\0';
    text.chars()
        .filter_map(|character| {
            // A pasted `\r\n` is one line break, one Return.
            let after_cr = std::mem::replace(&mut previous, character) == '\r';
            match character {
                '\n' if after_cr => None,
                '\n' | '\r' => Some(0xff0d), // Return
                '\t' => Some(0xff09),        // Tab
                control if control.is_control() => None,
                latin1 if (latin1 as u32) <= 0xff => Some(latin1 as i32),
                other => Some(0x0100_0000 | other as i32),
            }
        })
        .collect()
}

/// I1: `calls` (portal methods on the RemoteDesktop interface) go out one after
/// another without waiting for each reply (the bus keeps their order), then
/// every reply is waited for. The first error is returned.
fn call_batch(
    context: &glib::MainContext,
    connection: &gio::DBusConnection,
    calls: Vec<(&'static str, glib::Variant)>,
) -> Result<(), String> {
    let pending = std::rc::Rc::new(std::cell::Cell::new(calls.len()));
    let failed: std::rc::Rc<std::cell::RefCell<Option<String>>> = std::rc::Rc::default();
    context
        .with_thread_default(|| {
            for (method, parameters) in calls {
                let (pending, failed) = (pending.clone(), failed.clone());
                connection.call(
                    Some(PORTAL_BUS),
                    PORTAL_PATH,
                    REMOTE_INTERFACE,
                    method,
                    Some(&parameters),
                    None,
                    gio::DBusCallFlags::NONE,
                    2_000,
                    None::<&gio::Cancellable>,
                    move |reply| {
                        if let Err(error) = reply {
                            failed.borrow_mut().get_or_insert_with(|| {
                                format!("Desktop portal rejected {method}: {error}")
                            });
                        }
                        pending.set(pending.get() - 1);
                    },
                );
            }
            // Each call has its own 2 s timeout, so a reply (or an error) always comes.
            while pending.get() > 0 {
                context.iteration(true);
            }
        })
        .map_err(|error| error.to_string())?;
    let failed = failed.borrow_mut().take();
    failed.map_or(Ok(()), Err)
}

pub(crate) fn request(
    context: &glib::MainContext,
    connection: &gio::DBusConnection,
    cancel: &AtomicBool,
    object_path: &str,
    interface: &str,
    method: &str,
    parameters: glib::Variant,
) -> Result<glib::Variant, String> {
    let method_name = method.to_string();
    let callback_method = method_name.clone();
    let response_path = Rc::new(RefCell::new(None::<String>));
    let response = Rc::new(RefCell::new(None::<Result<glib::Variant, String>>));
    context
        .with_thread_default(|| {
            let callback_path = Rc::clone(&response_path);
            let callback_response = Rc::clone(&response);
            // Subscribe on the dedicated portal context before invoking the
            // method. Portal responses may arrive before the method reply.
            let subscription = connection.signal_subscribe(
                Some(PORTAL_BUS),
                Some(REQUEST_INTERFACE),
                Some("Response"),
                None,
                None,
                gio::DBusSignalFlags::NONE,
                move |_, _, path, _, _, params| {
                    if callback_path.borrow().as_deref() != Some(path) {
                        return;
                    }
                    let code = params.child_value(0).get::<u32>();
                    let values = params.child_value(1);
                    let result = match code {
                        Some(0) => Ok(values),
                        Some(1) => Err(format!(
                            "Desktop permission request {callback_method} was cancelled"
                        )),
                        Some(_) => Err(format!(
                            "Desktop permission request {callback_method} was denied"
                        )),
                        None => Err("Desktop portal returned a malformed response".to_string()),
                    };
                    *callback_response.borrow_mut() = Some(result);
                },
            );
            let result = (|| {
                let reply = connection
                    .call_sync(
                        Some(PORTAL_BUS),
                        object_path,
                        interface,
                        &method_name,
                        Some(&parameters),
                        None,
                        gio::DBusCallFlags::NONE,
                        10_000,
                        None::<&gio::Cancellable>,
                    )
                    .map_err(|error| format!("Desktop portal {method} failed: {error}"))?;
                let path = reply
                    .child_value(0)
                    .get::<String>()
                    .ok_or_else(|| format!("Desktop portal {method} returned no request handle"))?;
                if !glib::Variant::is_object_path(&path) {
                    return Err(format!(
                        "Desktop portal {method} returned an invalid request handle"
                    ));
                }
                *response_path.borrow_mut() = Some(path.clone());

                let deadline = Instant::now() + REQUEST_TIMEOUT;
                loop {
                    if let Some(result) = response.borrow_mut().take() {
                        return result;
                    }
                    // Nobody is waiting any more: close the request too, or its dialog
                    // stays on screen and a late Allow starts a share no phone asked for
                    // (and a retry stacks a second dialog on the first).
                    let close_request = || {
                        let _ = connection.call_sync(
                            Some(PORTAL_BUS),
                            &path,
                            "org.freedesktop.portal.Request",
                            "Close",
                            None,
                            None,
                            gio::DBusCallFlags::NONE,
                            2_000,
                            None::<&gio::Cancellable>,
                        );
                    };
                    if cancel.load(Ordering::Acquire) {
                        close_request();
                        return Err(format!("Desktop permission request {method} was cancelled"));
                    }
                    if Instant::now() >= deadline {
                        close_request();
                        return Err(format!("Timed out waiting for desktop portal {method}"));
                    }
                    while context.pending() {
                        context.iteration(false);
                    }
                    thread::sleep(Duration::from_millis(5));
                }
            })();
            connection.signal_unsubscribe(subscription);
            result
        })
        .map_err(|error| error.to_string())?
}

pub(crate) fn options(build: impl FnOnce(&glib::VariantDict)) -> glib::Variant {
    let dict = glib::VariantDict::new(None);
    build(&dict);
    dict.end()
}

pub(crate) fn tuple(values: impl IntoIterator<Item = glib::Variant>) -> glib::Variant {
    glib::Variant::tuple_from_iter(values)
}

pub(crate) fn object_path(path: &str) -> Result<glib::Variant, String> {
    ObjectPath::try_from(path.to_string())
        .map(|path| path.to_variant())
        .map_err(|_| "Desktop portal returned an invalid object path".to_string())
}

pub(crate) fn lookup<T: glib::variant::FromVariant>(
    values: &glib::Variant,
    key: &str,
) -> Result<Option<T>, String> {
    let value = dict_value(values, key);
    value
        .map(|value| {
            value
                .get::<T>()
                .ok_or_else(|| format!("Desktop portal result {key} has the wrong type"))
        })
        .transpose()
}

fn dict_value(values: &glib::Variant, key: &str) -> Option<glib::Variant> {
    let dict =
        glib::VariantDict::new(Some(values).filter(|v| v.type_() == glib::VariantTy::VARDICT));
    dict.lookup_value(key, None)
}

pub(crate) fn token() -> String {
    format!("desklink_{}", uuid::Uuid::new_v4().simple())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// I1, measured against a stand-in portal on a private bus that takes 200 us
    /// per key event (a compositor's work): the same 400 events one blocking call
    /// at a time (before) and as a batch (after).
    #[test]
    fn a_batch_of_key_events_is_faster_than_one_blocking_call_each() {
        use std::io::BufRead;
        let Ok(mut daemon) = std::process::Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address"])
            .stdout(std::process::Stdio::piped())
            .spawn()
        else {
            eprintln!("dbus-daemon not installed; skipping");
            return;
        };
        struct Kill(std::process::Child);
        impl Drop for Kill {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        let mut address = String::new();
        std::io::BufReader::new(daemon.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        let _daemon = Kill(daemon);
        let address = address.trim().to_string();
        let connect = |address: &str| {
            gio::DBusConnection::for_address_sync(
                address,
                gio::DBusConnectionFlags::AUTHENTICATION_CLIENT
                    | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
                None,
                gio::Cancellable::NONE,
            )
            .unwrap()
        };
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let server_address = address.clone();
        std::thread::spawn(move || {
            let context = glib::MainContext::new();
            context
                .with_thread_default(|| {
                    let server = connect(&server_address);
                    let node = gio::DBusNodeInfo::for_xml(
                        r#"<node><interface name="org.freedesktop.portal.RemoteDesktop">
                        <method name="NotifyKeyboardKeysym">
                        <arg type="o" direction="in"/><arg type="a{sv}" direction="in"/>
                        <arg type="i" direction="in"/><arg type="u" direction="in"/>
                        </method></interface></node>"#,
                    )
                    .unwrap();
                    server
                        .register_object(PORTAL_PATH, &node.interfaces()[0])
                        .method_call(|_, _, _, _, _, _, invocation| {
                            std::thread::sleep(std::time::Duration::from_micros(200));
                            invocation.return_value(None);
                        })
                        .build()
                        .unwrap();
                    server
                        .call_sync(
                            Some("org.freedesktop.DBus"),
                            "/org/freedesktop/DBus",
                            "org.freedesktop.DBus",
                            "RequestName",
                            Some(&(PORTAL_BUS, 0u32).to_variant()),
                            None,
                            gio::DBusCallFlags::NONE,
                            2000,
                            gio::Cancellable::NONE,
                        )
                        .unwrap();
                    ready_tx.send(()).unwrap();
                    glib::MainLoop::new(Some(&context), false).run();
                })
                .unwrap();
        });
        ready_rx.recv().unwrap();
        let client = connect(&address);
        let context = glib::MainContext::new();
        let event = |n: i32| {
            tuple([
                object_path("/org/freedesktop/portal/desktop/session/x/y").unwrap(),
                options(|_| {}),
                n.to_variant(),
                1u32.to_variant(),
            ])
        };
        // The best of three, so a loaded test machine does not decide it.
        let mut one_by_one = std::time::Duration::MAX;
        let mut batched = std::time::Duration::MAX;
        for _ in 0..3 {
            let started = std::time::Instant::now();
            for n in 0..400 {
                client
                    .call_sync(
                        Some(PORTAL_BUS),
                        PORTAL_PATH,
                        REMOTE_INTERFACE,
                        "NotifyKeyboardKeysym",
                        Some(&event(n)),
                        None,
                        gio::DBusCallFlags::NONE,
                        2_000,
                        gio::Cancellable::NONE,
                    )
                    .unwrap();
            }
            one_by_one = one_by_one.min(started.elapsed());
            let started = std::time::Instant::now();
            call_batch(
                &context,
                &client,
                (0..400)
                    .map(|n| ("NotifyKeyboardKeysym", event(n)))
                    .collect(),
            )
            .unwrap();
            batched = batched.min(started.elapsed());
        }
        eprintln!("400 key events: one by one {one_by_one:?}, batched {batched:?}");
        assert!(batched < one_by_one, "{batched:?} vs {one_by_one:?}");
    }

    /// A keyboard that cannot type `?` and records every press and release.
    struct Keys(std::cell::RefCell<Vec<(i32, bool)>>);
    impl DesktopSession for Keys {
        fn active(&self) -> PortalStream {
            PortalStream {
                node_id: 1,
                width: 1,
                height: 1,
                pipewire_serial: None,
            }
        }
        fn stream_count(&self) -> usize {
            1
        }
        fn next_stream(&self) -> PortalStream {
            self.active()
        }
        fn knows_active_pixels(&self) -> bool {
            true
        }
        fn set_active_pixels(&self, _: (i32, i32)) {}
        fn is_session_closed(&self) -> bool {
            false
        }
        fn pointer_motion(&self, _: f64, _: f64) -> Result<(), String> {
            Ok(())
        }
        fn pointer_motion_absolute(&self, _: f64, _: f64) -> Result<(), String> {
            Ok(())
        }
        fn pointer_button(&self, _: i32, _: bool) -> Result<(), String> {
            Ok(())
        }
        fn pointer_axis(&self, _: f64, _: f64, _: bool) -> Result<(), String> {
            Ok(())
        }
        fn keyboard_keysym(&self, keysym: i32, pressed: bool) -> Result<(), String> {
            if keysym == '?' as i32 && pressed {
                return Err("no key".into());
            }
            if keysym == '!' as i32 && pressed {
                return Err(format!("{NO_KEY_TYPES} {keysym:#x} here"));
            }
            self.0.borrow_mut().push((keysym, pressed));
            Ok(())
        }
    }

    #[test]
    fn a_character_no_key_types_is_skipped_and_the_rest_typed() {
        let keys = Keys(Default::default());
        assert!(type_text(&keys, "a!b", 1).is_ok());
        let typed: Vec<i32> = keys
            .0
            .borrow()
            .iter()
            .filter(|(keysym, pressed)| *pressed && *keysym < 0xff00)
            .map(|(keysym, _)| *keysym)
            .collect();
        assert_eq!(typed, vec![0x61, 0x62]);
    }

    #[test]
    fn an_untypeable_character_leaves_no_modifier_held() {
        let keys = Keys(Default::default());
        assert!(type_text(&keys, "?", 1 | 2).is_err());
        let mut down = std::collections::HashSet::new();
        for (keysym, pressed) in keys.0.borrow().iter() {
            if *pressed {
                down.insert(*keysym);
            } else {
                down.remove(keysym);
            }
        }
        assert!(down.is_empty(), "still held: {down:?}");
    }

    /// Against the session's real portal: a share starts there, and comes
    /// back view only exactly when the portal has no RemoteDesktop (sway's
    /// xdg-desktop-portal-wlr with `chooser_type=none`, so nobody has to
    /// pick). Run inside such a session:
    /// `cargo test -- --ignored a_real_portal_share`.
    #[test]
    #[ignore = "needs a desktop session with a ScreenCast portal"]
    fn a_real_portal_share_is_view_only_without_remote_desktop() {
        let connection =
            gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>).unwrap();
        let remote = offers(&connection, REMOTE_INTERFACE);
        let cancel = AtomicBool::new(false);
        let (portal, source) = RemoteDesktopPortal::start("", &cancel, None).unwrap();
        eprintln!(
            "remote desktop: {remote}; stream {}x{} node {}; devices {}",
            source.width, source.height, source.node_id, source.granted_device_types
        );
        assert!(source.node_id != 0 && source.width > 0 && source.height > 0);
        if !remote {
            assert_eq!(source.granted_device_types, 0, "view only");
            assert_eq!(source.token_to_remember(), None);
        }
        drop(portal);
    }
    use crate::device_links::packet::NetworkPacket;

    #[test]
    fn the_cursor_mode_is_one_the_portal_offers() {
        assert_eq!(pick_cursor_mode(1 | 2 | 4), Some(2), "embedded first");
        assert_eq!(pick_cursor_mode(1 | 4), Some(1));
        assert_eq!(pick_cursor_mode(4), Some(4));
        assert_eq!(pick_cursor_mode(0), None, "left out, never asked for");
    }

    #[test]
    fn only_a_zero_source_answer_restarts_the_portal() {
        assert_eq!(
            portal_verdict(None, 1),
            PortalVerdict::Silent,
            "timeout/D-Bus error: no restart"
        );
        assert_eq!(portal_verdict(Some((0, 0)), 1), PortalVerdict::Restart);
        assert_eq!(
            portal_verdict(Some((1, 2)), 1),
            PortalVerdict::Ready(Some(2))
        );
        assert_eq!(portal_verdict(Some((1, 2)), 4), PortalVerdict::Missing(1));
    }

    /// F31: a refusal under the lock screen is not the person declining.
    #[test]
    fn a_refusal_on_a_locked_computer_says_it_is_locked() {
        let denied = "Desktop permission request CreateSession was denied";
        assert_eq!(plain_portal_error_when(denied, true), LOCKED_HERE);
        assert_eq!(plain_portal_error_when(denied, false), DECLINED_HERE);
        assert_eq!(
            plain_portal_error_when("Timed out waiting for desktop portal Start", true),
            "Nobody answered the screen-sharing prompt on this computer"
        );
    }

    #[test]
    fn portal_errors_reach_the_phone_as_plain_words() {
        let raw = "Desktop portal SelectSources failed: GDBus.Error:org.freedesktop.DBus.Error.InvalidArgument: Unavailable cursor mode 2";
        assert_eq!(plain_portal_error(raw), PORTAL_NOT_RESPONDING);
        assert_eq!(plain_portal_error(PORTAL_RESTARTING), PORTAL_RESTARTING);
        assert_eq!(
            plain_portal_error("Desktop permission request Start was cancelled"),
            "Screen sharing was declined on this computer"
        );
        assert_eq!(
            plain_portal_error("Desktop permission request Start was denied"),
            "Screen sharing was declined on this computer"
        );
        assert_eq!(
            plain_portal_error("Timed out waiting for desktop portal Start"),
            "Nobody answered the screen-sharing prompt on this computer"
        );
        assert_eq!(
            plain_portal_error("Desktop portal Start failed: GDBus.Error:org.freedesktop.portal.Error.Failed: boom"),
            "This computer could not start screen sharing"
        );
        assert_eq!(
            plain_portal_error("The desktop share was cancelled"),
            "The desktop share was cancelled",
            "already plain"
        );
        assert_eq!(
            plain_portal_error(
                "Could not start DeskLink screen capture: Failed to sync state with parent"
            ),
            CAPTURE_FAILED
        );
        assert_eq!(
            plain_portal_error("Could not attach video to the negotiated WebRTC screen track"),
            CAPTURE_FAILED
        );
        for message in [raw, "Could not keep the PipeWire connection: EBADF"] {
            let plain = plain_portal_error(message);
            assert!(
                !plain.contains("GDBus") && !plain.contains("org."),
                "{plain}"
            );
        }
    }

    /// Special keys from the phone reach the desktop as the keys apps
    /// expect: Page Down/Up, F5, Escape; a letter is typed.
    #[test]
    fn an_unknown_special_key_is_refused_with_its_reason() {
        let mut packet =
            crate::device_links::packet::NetworkPacket::new("desklink.mousepad.request");
        packet.set("specialKey", 99);
        let error = super::input_actions(&packet).unwrap_err();
        assert!(
            error.contains("code 99") && error.contains("Update"),
            "{error}"
        );
    }

    #[test]
    fn shift_is_never_held_around_a_letter_or_a_shifted_symbol() {
        use super::{shifted, SHIFT_BIT};
        assert_eq!(shifted('s' as i32, SHIFT_BIT), ('S' as i32, 0));
        assert_eq!(shifted('S' as i32, SHIFT_BIT), ('S' as i32, 0));
        assert_eq!(shifted('!' as i32, SHIFT_BIT), ('!' as i32, 0));
        // An unshifted key keeps Shift (Shift+Space, Shift+1), and so does a shortcut.
        assert_eq!(shifted(' ' as i32, SHIFT_BIT), (' ' as i32, SHIFT_BIT));
        assert_eq!(shifted('1' as i32, SHIFT_BIT), ('1' as i32, SHIFT_BIT));
        assert_eq!(
            shifted('c' as i32, SHIFT_BIT | 1),
            ('c' as i32, SHIFT_BIT | 1)
        );
        assert_eq!(shifted('s' as i32, 0), ('s' as i32, 0));
    }

    #[test]
    fn special_keys_reach_the_desktop_as_the_keys_apps_expect() {
        let pressed = |special: i64| {
            let mut packet = NetworkPacket::new("desklink.mousepad.request");
            packet.set("specialKey", special);
            input_actions(&packet)
                .unwrap()
                .into_iter()
                .find_map(|action| match action {
                    PortalInputAction::Key {
                        keysym,
                        pressed: true,
                    } => Some(keysym),
                    _ => None,
                })
        };
        assert_eq!(pressed(9), Some(0xff56), "next slide is Page Down");
        assert_eq!(pressed(8), Some(0xff55), "previous slide is Page Up");
        assert_eq!(pressed(25), Some(0xffc2), "start the show is F5");
        assert_eq!(pressed(14), Some(0xff1b), "leave it is Escape");
        assert_eq!(pressed(15), Some(0xff61), "a screenshot is Print");
        assert_eq!(pressed(17), Some(0xff63), "Insert");
        assert_eq!(pressed(18), Some(0xffe5), "Caps Lock");
        let mut blank = NetworkPacket::new("desklink.mousepad.request");
        blank.set("key", "b");
        assert!(input_actions(&blank).unwrap().iter().any(
            |action| matches!(action, PortalInputAction::TypeText { text, .. } if text == "b")
        ));
    }

    #[test]
    fn input_translation_preserves_absolute_position_and_click_order() {
        let mut packet = NetworkPacket::new("desklink.mousepad.request");
        packet.set("x", 400);
        packet.set("y", 250);
        packet.set("singleclick", true);

        assert_eq!(
            input_actions(&packet).unwrap(),
            vec![
                PortalInputAction::AbsoluteMotion(400.0, 250.0),
                PortalInputAction::Button {
                    evdev_code: 0x110,
                    pressed: true,
                },
                PortalInputAction::Button {
                    evdev_code: 0x110,
                    pressed: false,
                },
            ]
        );
    }

    /// A laptop and a monitor come back as two streams; each keeps its own
    /// node and size so the phone can switch between them.
    #[test]
    fn every_shared_screen_is_parsed_with_its_own_node_and_size() {
        let dict = |w: i32, h: i32| {
            let d = glib::VariantDict::new(None);
            d.insert("size", (w, h));
            d.end()
        };
        let stream =
            |node: u32, w, h| glib::Variant::tuple_from_iter([node.to_variant(), dict(w, h)]);
        assert_eq!(
            parse_stream(&stream(41, 1920, 1080), None).unwrap(),
            PortalStream {
                node_id: 41,
                width: 1920,
                height: 1080,
                pipewire_serial: None
            }
        );
        assert_eq!(
            parse_stream(&stream(42, 2560, 1600), None).unwrap().width,
            2560
        );
        assert!(
            parse_stream(&stream(0, 1920, 1080), None).is_err(),
            "node 0 is not a stream"
        );
        assert!(parse_stream(&stream(5, 0, 1080), None).is_err());
        // A virtual monitor's stream (F2) has no size: the requested one.
        let sizeless = glib::Variant::tuple_from_iter([
            43u32.to_variant(),
            glib::VariantDict::new(None).end(),
        ]);
        assert!(parse_stream(&sizeless, None).is_err());
        assert_eq!(
            parse_stream(&sizeless, Some((2400, 1080))).unwrap().width,
            2400
        );
    }

    #[test]
    fn every_point_of_a_scaled_screen_is_reachable() {
        // The 133 % laptop panel: 1920x1200 logical, 2560x1600 pixels.
        let (logical, pixels) = ((1920, 1200), Some((2560, 1600)));
        // Inside the area GNOME accepts: one absolute move, in pixels.
        assert_eq!(
            pointer_move(960.0, 600.0, logical, pixels),
            ((1280.0, 800.0), None)
        );
        // Past it (the dock): the furthest accepted point, then a nudge.
        let ((ax, ay), nudge) = pointer_move(1800.0, 1150.0, logical, pixels);
        assert_eq!((ax, ay), (1919.0, 1199.0));
        let (dx, dy) = nudge.unwrap();
        assert!((ax * 0.75 + dx - 1800.0).abs() < 1e-9 && (ay * 0.75 + dy - 1150.0).abs() < 1e-9);
        // An unscaled screen: logical numbers as they are, never a nudge.
        assert_eq!(
            pointer_move(1800.0, 1000.0, (1920, 1080), Some((1920, 1080))),
            ((1800.0, 1000.0), None)
        );
        assert_eq!(
            pointer_move(1800.0, 1000.0, (1920, 1080), None),
            ((1800.0, 1000.0), None)
        );
        // Off-screen requests stay on the screen.
        assert_eq!(
            pointer_move(5000.0, -3.0, (1920, 1080), None),
            ((1919.0, 0.0), None)
        );
    }

    #[test]
    fn only_gnome_gets_pixel_scaled_pointer_positions() {
        let pixels = Some((2560, 1600));
        assert_eq!(pixels_for_backend("GNOME", pixels), pixels);
        assert_eq!(pixels_for_backend("ubuntu:GNOME", pixels), pixels);
        for desktop in ["KDE", "COSMIC", "sway", "Hyprland", "", "X-Cinnamon"] {
            assert_eq!(pixels_for_backend(desktop, pixels), None, "{desktop}");
        }
        // Plasma at 133 %: the point asked for goes to the portal as it is, no nudge.
        assert_eq!(
            pointer_move(
                1800.0,
                1150.0,
                (1920, 1200),
                pixels_for_backend("KDE", pixels)
            ),
            ((1800.0, 1150.0), None)
        );
    }

    #[test]
    fn only_a_grant_with_control_is_remembered() {
        let source = |devices: u32, token: Option<&str>| PortalScreenSource {
            fd: std::fs::File::open("/dev/null").unwrap().into(),
            node_id: 1,
            pipewire_serial: None,
            width: 10,
            height: 10,
            granted_device_types: devices,
            restore_token: token.map(str::to_string),
            mapping_id: None,
        };
        assert_eq!(source(3, Some("t")).token_to_remember(), Some("t"));
        assert_eq!(source(0, Some("t")).token_to_remember(), None, "view-only");
        assert_eq!(
            source(1, Some("t")).token_to_remember(),
            None,
            "keyboard only"
        );
        assert_eq!(
            source(3, None).token_to_remember(),
            None,
            "user chose not to remember"
        );
    }

    #[test]
    fn input_translation_bounds_motion_and_maps_special_keys() {
        let mut packet = NetworkPacket::new("desklink.mousepad.request");
        packet.set("dx", 50_000.0);
        packet.set("dy", -50_000.0);
        assert_eq!(
            input_actions(&packet).unwrap(),
            vec![PortalInputAction::RelativeMotion(2000.0, -2000.0)]
        );

        packet.body.clear();
        packet.set("specialKey", 21);
        assert_eq!(
            input_actions(&packet).unwrap(),
            vec![
                PortalInputAction::Key {
                    keysym: 0xffbe,
                    pressed: true,
                },
                PortalInputAction::Key {
                    keysym: 0xffbe,
                    pressed: false,
                },
            ]
        );

        // The phone's Super button: a tap of Super alone opens Activities.
        packet.body.clear();
        packet.set("specialKey", 40);
        assert_eq!(
            input_actions(&packet).unwrap(),
            vec![
                PortalInputAction::Key {
                    keysym: 0xffeb,
                    pressed: true
                },
                PortalInputAction::Key {
                    keysym: 0xffeb,
                    pressed: false
                },
            ]
        );
    }

    /// `OpenPipeWireRemote` replies `(h)`: the fd is a D-Bus *handle* (an index
    /// into the reply's fd list). It was read as `i32`, which never matches the
    /// `h` type, so every session failed with "invalid PipeWire FD handle" right
    /// after the user approved the GNOME dialog.
    #[test]
    fn the_pipewire_fd_is_read_as_a_dbus_handle() {
        let reply = glib::Variant::tuple_from_iter([glib::variant::Handle(3).to_variant()]);
        assert_eq!(pipewire_fd_index(&reply), Ok(3));

        let integer = glib::Variant::tuple_from_iter([3i32.to_variant()]);
        assert!(
            pipewire_fd_index(&integer).is_err(),
            "an int32 is not a handle and must not be accepted"
        );
    }

    /// Desktops wider than 2000 logical pixels are normal. A ±2000 clamp on
    /// *positions* pinned every tap on the right of a 2560-wide screen.
    #[test]
    fn absolute_positions_are_only_bounded_by_the_largest_supported_screen() {
        let mut packet = NetworkPacket::new("desklink.mousepad.request");
        packet.set("x", 2500);
        packet.set("y", 1400);
        assert_eq!(
            input_actions(&packet).unwrap(),
            vec![PortalInputAction::AbsoluteMotion(2500.0, 1400.0)]
        );

        packet.set("x", 1_000_000);
        packet.set("y", -50);
        assert_eq!(
            input_actions(&packet).unwrap(),
            vec![PortalInputAction::AbsoluteMotion(8192.0, 0.0)]
        );
    }

    /// A newline typed on the phone must press Return; sent as keysym 0x0a it
    /// is not a key at all and the text silently stops there.
    #[test]
    fn typed_text_maps_newline_and_tab_and_drops_other_control_characters() {
        assert_eq!(text_keysyms("a\nb\t"), vec![0x61, 0xff0d, 0x62, 0xff09]);
        assert_eq!(text_keysyms("x\u{7}y\r"), vec![0x78, 0x79, 0xff0d]);
        assert_eq!(
            text_keysyms("a\r\nb"),
            vec![0x61, 0xff0d, 0x62],
            "CRLF is one Return"
        );
        assert_eq!(text_keysyms("\n\n"), vec![0xff0d, 0xff0d]);
        assert_eq!(text_keysyms("é"), vec![0xe9]);
        assert_eq!(text_keysyms("€"), vec![0x0100_20ac]);
    }

    #[test]
    fn typed_text_is_bounded_but_long_enough_for_a_sentence() {
        let mut packet = NetworkPacket::new("desklink.mousepad.request");
        packet.set("key", "x".repeat(200));
        assert!(input_actions(&packet).is_ok());

        packet.set("key", "x".repeat(2000));
        assert!(input_actions(&packet).is_err());
    }
}
