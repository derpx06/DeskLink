//! Glide on X11 (Cinnamon, MATE, Xfce, Plasma or GNOME on Xorg), where there
//! is no InputCapture portal. It does what the portal does: XInput2 raw
//! events show the pointer pushing against the chosen edge (the screen's
//! outer edge stops it, so no barrier is needed); then the pointer and
//! keyboard are grabbed and the cursor hidden. During our own grab X sends
//! the grabbing client core events, not raw ones, so motion is measured
//! against the screen's centre (the hidden pointer is warped back there, as
//! Synergy does), and buttons and keys are forwarded as [`Captured`] events,
//! exactly as the EIS reader forwards them. Release ungrabs and puts the
//! pointer where the machine says. Only relative devices cross: an absolute
//! one (a tablet, a VM's pointer) cannot push past an edge.
//!
//! A grab another program holds (an open menu, a game, the screen locker)
//! makes the crossing fail; the pointer then simply stays on this screen.
//!
//! One connection is shared: a reader thread waits on its events, the worker
//! sends the grab requests (x11rb's connection is `Sync`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use x11rb::connection::Connection as _;
use x11rb::protocol::randr::{self, ConnectionExt as _};
use x11rb::protocol::xfixes::ConnectionExt as _;
use x11rb::protocol::xinput::{self, ConnectionExt as _};
use x11rb::protocol::xkb::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{self, ConnectionExt as _};
use x11rb::protocol::Event as XEvent;
use x11rb::rust_connection::RustConnection;

use super::*;

/// Whether this session can glide through X11: an X server with XInput 2.2
/// and XFixes 4 (cursor hiding). Asked only off Wayland.
pub(super) fn supported() -> bool {
    let Ok((conn, _)) = RustConnection::connect(None) else {
        return false;
    };
    let xi = conn
        .xinput_xi_query_version(2, 2)
        .ok()
        .and_then(|cookie| cookie.reply().ok())
        .is_some_and(|reply| (reply.major_version, reply.minor_version) >= (2, 2));
    let fixes = conn
        .xfixes_query_version(5, 0)
        .ok()
        .and_then(|cookie| cookie.reply().ok())
        .is_some_and(|reply| reply.major_version >= 4);
    xi && fixes
}

#[derive(Default)]
struct Armed {
    barrier: Option<Barrier>,
    /// The screens the barrier was set on.
    zones: Vec<Zone>,
    /// The activation the pointer is captured under.
    active: Option<u32>,
    next_id: u32,
    /// The last push towards the edge found the pointer already on it.
    at_edge: bool,
    /// Where the hidden pointer is kept while captured, its last place, and
    /// whether a warp there has not been seen yet (motion before it is
    /// measured from the old place and is skipped).
    centre: (i16, i16),
    last: (i16, i16),
    warping: bool,
    /// When the capture began or last saw input.
    input_at: Option<std::time::Instant>,
}

/// How far the hidden pointer may wander before it is put back in the middle.
const WANDER: i16 = 200;

struct Shared {
    conn: RustConnection,
    root: xproto::Window,
    /// Ours, to wake the reader when the capture ends.
    wake: xproto::Window,
    armed: Mutex<Armed>,
    signals: Arc<Mutex<VecDeque<Signal>>>,
    generation: u64,
    stop: AtomicBool,
}

/// The X11 capture; dropping it lets everything go and ends the reader.
pub(super) struct X11Capture(Arc<Shared>);

impl X11Capture {
    pub(super) fn open(
        generation: u64,
        signals: Arc<Mutex<VecDeque<Signal>>>,
    ) -> Result<Self, String> {
        let failed = |error: &dyn std::fmt::Display| format!("Glide could not use X11: {error}");
        let (conn, screen) = RustConnection::connect(None).map_err(|e| failed(&e))?;
        let root = conn.setup().roots[screen].root;
        conn.xinput_xi_query_version(2, 2)
            .map_err(|e| failed(&e))?
            .reply()
            .map_err(|e| failed(&e))?;
        conn.xfixes_query_version(5, 0)
            .map_err(|e| failed(&e))?
            .reply()
            .map_err(|e| failed(&e))?;
        let _ = conn.randr_query_version(1, 5).map(|cookie| cookie.reply());
        // A held key repeats as presses only, not release-press pairs.
        if conn
            .xkb_use_extension(1, 0)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .is_some_and(|reply| reply.supported)
        {
            let _ = conn.xkb_per_client_flags(
                xkb::DeviceSpec::from(xkb::ID::USE_CORE_KBD),
                xkb::PerClientFlag::DETECTABLE_AUTO_REPEAT,
                xkb::PerClientFlag::DETECTABLE_AUTO_REPEAT,
                xkb::BoolCtrl::from(0u32),
                xkb::BoolCtrl::from(0u32),
                xkb::BoolCtrl::from(0u32),
            );
        }
        let wake = conn.generate_id().map_err(|e| failed(&e))?;
        conn.create_window(
            0,
            wake,
            root,
            -1,
            -1,
            1,
            1,
            0,
            xproto::WindowClass::INPUT_ONLY,
            x11rb::COPY_FROM_PARENT,
            &xproto::CreateWindowAux::new(),
        )
        .map_err(|e| failed(&e))?;
        conn.xinput_xi_select_events(
            root,
            &[xinput::EventMask {
                deviceid: 1, // all master devices
                mask: vec![
                    xinput::XIEventMask::RAW_MOTION
                        | xinput::XIEventMask::RAW_BUTTON_PRESS
                        | xinput::XIEventMask::RAW_BUTTON_RELEASE
                        | xinput::XIEventMask::RAW_KEY_PRESS
                        | xinput::XIEventMask::RAW_KEY_RELEASE,
                ],
            }],
        )
        .map_err(|e| failed(&e))?
        .check()
        .map_err(|e| failed(&e))?;
        let _ = conn.randr_select_input(root, randr::NotifyMask::SCREEN_CHANGE);
        conn.flush().map_err(|e| failed(&e))?;
        let shared = Arc::new(Shared {
            conn,
            root,
            wake,
            armed: Mutex::new(Armed::default()),
            signals,
            generation,
            stop: AtomicBool::new(false),
        });
        let reader = Arc::clone(&shared);
        std::thread::Builder::new()
            .name("desklink-x11-glide".into())
            .spawn(move || read(&reader))
            .map_err(|e| failed(&e))?;
        Ok(Self(shared))
    }

    /// The screens now, and the barrier on `edge` of them.
    pub(super) fn arm(&self, edge: Edge) -> Result<Barrier, ArmError> {
        let shared = &self.0;
        let zones: Vec<Zone> = shared
            .conn
            .randr_get_monitors(shared.root, true)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .map(|reply| {
                reply
                    .monitors
                    .iter()
                    .map(|m| Zone {
                        x: m.x.into(),
                        y: m.y.into(),
                        width: m.width.into(),
                        height: m.height.into(),
                    })
                    .collect()
            })
            .filter(|zones: &Vec<Zone>| !zones.is_empty())
            .or_else(|| {
                let geometry = shared.conn.get_geometry(shared.root).ok()?.reply().ok()?;
                Some(vec![Zone {
                    x: 0,
                    y: 0,
                    width: geometry.width.into(),
                    height: geometry.height.into(),
                }])
            })
            .ok_or_else(|| ArmError::Retry("X11 did not say where the screens are".into()))?;
        let barrier = Barrier::on(edge, &zones)
            .ok_or_else(|| ArmError::Retry("This screen has no edge to glide from".to_string()))?;
        let mut armed = lock(&shared.armed);
        armed.barrier = Some(barrier);
        armed.zones = zones;
        armed.at_edge = false;
        Ok(barrier)
    }

    /// How long the capture has seen no input; zero when nothing is captured.
    pub(super) fn quiet_for(&self) -> std::time::Duration {
        let armed = lock(&self.0.armed);
        armed
            .active
            .and(armed.input_at)
            .map_or(std::time::Duration::ZERO, |at| at.elapsed())
    }

    pub(super) fn disable(&self) {
        let active = {
            let mut armed = lock(&self.0.armed);
            armed.barrier = None;
            armed.active
        };
        if active.is_some() {
            self.0.let_go(None);
        }
    }

    pub(super) fn release(&self, _activation: u32, x: f64, y: f64) -> bool {
        self.0.let_go(Some((x, y)))
    }
}

impl Drop for X11Capture {
    fn drop(&mut self) {
        self.disable();
        self.0.stop.store(true, Ordering::Release);
        // Wakes the reader so it sees `stop`.
        let event =
            xproto::ClientMessageEvent::new(32, self.0.wake, xproto::AtomEnum::NONE, [0u32; 5]);
        let _ = self
            .0
            .conn
            .send_event(false, self.0.wake, xproto::EventMask::NO_EVENT, event);
        let _ = self.0.conn.flush();
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Shared {
    fn forward(&self, captured: Captured) {
        send_command(Command::Captured(self.generation, captured));
    }

    /// Grabs the pointer and keyboard and hides the cursor; false when
    /// another program holds a grab.
    fn grab(&self) -> bool {
        use xproto::{EventMask, GrabMode, GrabStatus};
        let pointer = self
            .conn
            .grab_pointer(
                false,
                self.root,
                EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE | EventMask::POINTER_MOTION,
                GrabMode::ASYNC,
                GrabMode::ASYNC,
                x11rb::NONE,
                x11rb::NONE,
                x11rb::CURRENT_TIME,
            )
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .is_some_and(|reply| reply.status == GrabStatus::SUCCESS);
        if !pointer {
            return false;
        }
        let keyboard = self
            .conn
            .grab_keyboard(
                false,
                self.root,
                x11rb::CURRENT_TIME,
                GrabMode::ASYNC,
                GrabMode::ASYNC,
            )
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .is_some_and(|reply| reply.status == GrabStatus::SUCCESS);
        if !keyboard {
            let _ = self.conn.ungrab_pointer(x11rb::CURRENT_TIME);
            let _ = self.conn.flush();
            return false;
        }
        let _ = self.conn.xfixes_hide_cursor(self.root);
        let _ = self.conn.flush();
        true
    }

    /// Ends a capture: ungrab, show the cursor, put it at `to`.
    fn let_go(&self, to: Option<(f64, f64)>) -> bool {
        lock(&self.armed).active = None;
        let _ = self.conn.ungrab_keyboard(x11rb::CURRENT_TIME);
        let _ = self.conn.ungrab_pointer(x11rb::CURRENT_TIME);
        let _ = self.conn.xfixes_show_cursor(self.root);
        if let Some((x, y)) = to {
            let _ = self.conn.warp_pointer(
                x11rb::NONE,
                self.root,
                0,
                0,
                0,
                0,
                x.round() as i16,
                y.round() as i16,
            );
        }
        self.conn.flush().is_ok()
    }

    /// The pointer pushed against the armed edge: capture it.
    fn maybe_cross(&self, delta: (f64, f64)) {
        let Some(barrier) = lock(&self.armed).barrier else {
            return;
        };
        if !pushes(barrier.edge, delta) {
            lock(&self.armed).at_edge = false;
            return;
        }
        let Some(pointer) = self
            .conn
            .query_pointer(self.root)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
        else {
            return;
        };
        let at = (f64::from(pointer.root_x), f64::from(pointer.root_y));
        let Some(cursor) = crossing(&barrier, at, delta) else {
            lock(&self.armed).at_edge = false;
            return;
        };
        // Pressure, as the portal's barrier wants: the push that brought the
        // pointer onto the edge does not cross, the next one does.
        if !std::mem::replace(&mut lock(&self.armed).at_edge, true) {
            return;
        }
        if !self.grab() {
            log_limited(
                "glide-x11-grab",
                "Another program holds the pointer; Glide waits",
            );
            return;
        }
        let (id, centre) = {
            let mut armed = lock(&self.armed);
            // Disarmed (or moved) while the grab was being made: nobody would
            // ever let it go.
            if armed.barrier != Some(barrier) {
                drop(armed);
                self.let_go(None);
                return;
            }
            armed.input_at = Some(std::time::Instant::now());
            armed.next_id = armed.next_id.wrapping_add(1);
            armed.active = Some(armed.next_id);
            armed.at_edge = false;
            armed.centre = centre_of(&armed.zones, at);
            armed.last = armed.centre;
            armed.warping = true;
            (armed.next_id, armed.centre)
        };
        self.warp(centre);
        lock(&self.signals).push_back(Signal::Activated { id, cursor });
        // Caps and Num Lock, as XKB masks (Lock 2, Mod2 16).
        self.forward(Captured::Locked(
            u32::from(u16::from(pointer.mask)) & (2 | 16),
        ));
        // Wakes the worker now (Start is ignored until it has handled the
        // activation) rather than after its armed nap.
        self.forward(Captured::Start(id));
    }
}

impl Shared {
    fn warp(&self, (x, y): (i16, i16)) {
        let _ = self
            .conn
            .warp_pointer(x11rb::NONE, self.root, 0, 0, 0, 0, x, y);
        let _ = self.conn.flush();
    }

    /// The hidden pointer moved to `at` while captured.
    fn captured_motion(&self, at: (i16, i16)) {
        let mut armed = lock(&self.armed);
        if armed.warping {
            // Motion queued before the warp is measured from elsewhere.
            if at == armed.centre {
                armed.warping = false;
                armed.last = at;
            }
            return;
        }
        let delta = (
            f64::from(at.0) - f64::from(armed.last.0),
            f64::from(at.1) - f64::from(armed.last.1),
        );
        armed.last = at;
        let centre = armed.centre;
        let far = (at.0 - centre.0).abs() > WANDER || (at.1 - centre.1).abs() > WANDER;
        armed.warping = far;
        drop(armed);
        if far {
            self.warp(centre);
        }
        if delta != (0.0, 0.0) {
            self.forward(Captured::Motion(delta.0, delta.1));
        }
    }
}

/// The middle of the screen the pointer is on (else of the first screen).
fn centre_of(zones: &[Zone], (x, y): (f64, f64)) -> (i16, i16) {
    let inside = |zone: &&Zone| {
        f64::from(zone.x) <= x
            && x < f64::from(zone.x + zone.width)
            && f64::from(zone.y) <= y
            && y < f64::from(zone.y + zone.height)
    };
    zones
        .iter()
        .find(inside)
        .or(zones.first())
        .map_or((0, 0), |zone| {
            (
                (zone.x + zone.width / 2) as i16,
                (zone.y + zone.height / 2) as i16,
            )
        })
}

/// Whether a device's x axis is absolute (a tablet, a VM's pointer).
fn absolute(conn: &RustConnection, device: u16) -> bool {
    conn.xinput_xi_query_device(device)
        .ok()
        .and_then(|cookie| cookie.reply().ok())
        .is_some_and(|reply| {
            reply.infos.iter().any(|info| {
                info.classes.iter().any(|class| {
                    matches!(&class.data, xinput::DeviceClassData::Valuator(v)
                        if v.number == 0 && v.mode == xinput::ValuatorMode::ABSOLUTE)
                })
            })
        })
}

/// Whether `delta` moves towards `edge`.
fn pushes(edge: Edge, (dx, dy): (f64, f64)) -> bool {
    match edge {
        Edge::Left => dx < 0.0,
        Edge::Right => dx > 0.0,
        Edge::Top => dy < 0.0,
        Edge::Bottom => dy > 0.0,
    }
}

/// Where the pointer crosses `barrier`, if it sits on it and pushes outward.
fn crossing(barrier: &Barrier, (x, y): (f64, f64), delta: (f64, f64)) -> Option<(f64, f64)> {
    if !pushes(barrier.edge, delta) {
        return None;
    }
    let (x1, y1, x2, y2) = (
        f64::from(barrier.x1),
        f64::from(barrier.y1),
        f64::from(barrier.x2),
        f64::from(barrier.y2),
    );
    let on = match barrier.edge {
        // The pointer stops on the last pixel inside: the barrier line minus one.
        Edge::Right => x >= x1 - 1.0 && (y1..=y2).contains(&y),
        Edge::Left => x <= x1 && (y1..=y2).contains(&y),
        Edge::Bottom => y >= y1 - 1.0 && (x1..=x2).contains(&x),
        Edge::Top => y <= y1 && (x1..=x2).contains(&x),
    };
    on.then(|| {
        if barrier.edge.vertical() {
            (x1, y)
        } else {
            (x, y1)
        }
    })
}

/// Axes 0 and 1 (x and y) of a raw event; the values come in the order of
/// the mask's set bits.
fn axes(mask: &[u32], values: &[xinput::Fp3232]) -> (f64, f64) {
    let mut out = (0.0, 0.0);
    let mut next = 0;
    for axis in 0..2usize {
        if mask
            .get(axis / 32)
            .is_some_and(|word| word >> (axis % 32) & 1 == 1)
        {
            if let Some(value) = values.get(next) {
                let value = f64::from(value.integral) + f64::from(value.frac) / 4_294_967_296.0;
                if axis == 0 {
                    out.0 = value;
                } else {
                    out.1 = value;
                }
            }
            next += 1;
        }
    }
    out
}

/// What an X button is: an evdev button, or wheel clicks in 120ths.
fn button(x_button: u32) -> Option<Captured> {
    Some(match x_button {
        1 => Captured::Button(0x110, true),
        2 => Captured::Button(0x112, true),
        3 => Captured::Button(0x111, true),
        4 => Captured::Discrete(0, -120),
        5 => Captured::Discrete(0, 120),
        6 => Captured::Discrete(-120, 0),
        7 => Captured::Discrete(120, 0),
        8 => Captured::Button(0x113, true),
        9 => Captured::Button(0x114, true),
        _ => return None,
    })
}

fn read(shared: &Shared) {
    let mut absolutes: std::collections::HashMap<u16, bool> = Default::default();
    let mut held: std::collections::HashSet<u32> = Default::default();
    loop {
        let event = shared.conn.wait_for_event();
        if shared.stop.load(Ordering::Acquire) {
            return;
        }
        let Ok(event) = event else {
            // The X server went away: the session is gone.
            send_closed(shared.generation);
            return;
        };
        let active = lock(&shared.armed).active.is_some();
        if !active {
            held.clear();
        } else if matches!(
            event,
            XEvent::MotionNotify(_)
                | XEvent::ButtonPress(_)
                | XEvent::ButtonRelease(_)
                | XEvent::KeyPress(_)
                | XEvent::KeyRelease(_)
        ) {
            lock(&shared.armed).input_at = Some(std::time::Instant::now());
        }
        match event {
            // Not captured: raw motion shows a push against the edge.
            XEvent::XinputRawMotion(event) if !active => {
                let is_absolute = *absolutes
                    .entry(event.sourceid)
                    .or_insert_with(|| absolute(&shared.conn, event.sourceid));
                if !is_absolute {
                    shared.maybe_cross(axes(&event.valuator_mask, &event.axisvalues));
                }
            }
            // Captured: the grab's own core events.
            XEvent::MotionNotify(event) if active => {
                shared.captured_motion((event.root_x, event.root_y));
            }
            XEvent::ButtonPress(event) if active => {
                if let Some(captured) = button(event.detail.into()) {
                    shared.forward(captured);
                }
            }
            XEvent::ButtonRelease(event) if active => {
                if let Some(Captured::Button(code, _)) = button(event.detail.into()) {
                    shared.forward(Captured::Button(code, false));
                }
            }
            XEvent::KeyPress(event) if active => {
                let code = u32::from(event.detail).saturating_sub(8);
                // A held key's repeats: the phone repeats on its own.
                if held.insert(code) {
                    shared.forward(Captured::Key(code, true));
                }
            }
            XEvent::KeyRelease(event) if active => {
                let code = u32::from(event.detail).saturating_sub(8);
                held.remove(&code);
                shared.forward(Captured::Key(code, false));
            }
            XEvent::RandrScreenChangeNotify(_) => {
                lock(&shared.signals).push_back(Signal::ZonesChanged);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen() -> Vec<Zone> {
        vec![Zone {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        }]
    }

    #[test]
    fn a_push_against_the_armed_edge_crosses_there() {
        let right = Barrier::on(Edge::Right, &screen()).unwrap();
        assert_eq!(
            crossing(&right, (1919.0, 500.0), (3.0, 0.0)),
            Some((1920.0, 500.0))
        );
        assert_eq!(
            crossing(&right, (1919.0, 500.0), (-3.0, 0.0)),
            None,
            "moving away"
        );
        assert_eq!(
            crossing(&right, (1500.0, 500.0), (3.0, 0.0)),
            None,
            "not at the edge"
        );
        let left = Barrier::on(Edge::Left, &screen()).unwrap();
        assert_eq!(crossing(&left, (0.0, 10.0), (-1.0, 0.0)), Some((0.0, 10.0)));
        let top = Barrier::on(Edge::Top, &screen()).unwrap();
        assert_eq!(
            crossing(&top, (700.0, 0.0), (0.0, -2.0)),
            Some((700.0, 0.0))
        );
        let bottom = Barrier::on(Edge::Bottom, &screen()).unwrap();
        assert_eq!(
            crossing(&bottom, (700.0, 1079.0), (0.0, 2.0)),
            Some((700.0, 1080.0))
        );
    }

    #[test]
    fn two_screens_cross_only_at_the_outer_edge() {
        let zones = vec![
            Zone {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            Zone {
                x: 1920,
                y: 0,
                width: 1280,
                height: 1024,
            },
        ];
        let right = Barrier::on(Edge::Right, &zones).unwrap();
        assert_eq!(
            crossing(&right, (1919.0, 500.0), (5.0, 0.0)),
            None,
            "between screens"
        );
        assert_eq!(
            crossing(&right, (3199.0, 500.0), (5.0, 0.0)),
            Some((3200.0, 500.0))
        );
        assert_eq!(
            crossing(&right, (3199.0, 1050.0), (5.0, 0.0)),
            None,
            "below the screen"
        );
    }

    #[test]
    fn raw_axes_follow_the_mask() {
        let fp = |integral, frac| xinput::Fp3232 { integral, frac };
        assert_eq!(axes(&[0b11], &[fp(2, 1 << 31), fp(-1, 0)]), (2.5, -1.0));
        assert_eq!(axes(&[0b10], &[fp(4, 0)]), (0.0, 4.0), "y only");
        assert_eq!(
            axes(&[0b1100], &[fp(9, 0), fp(9, 0)]),
            (0.0, 0.0),
            "scroll axes only"
        );
    }

    /// Drives a real X server with XTest, as a mouse would (`DISPLAY` set to
    /// an Xvfb of 1280x720, `xdotool` installed).
    #[test]
    #[ignore = "needs an X server and xdotool"]
    fn live_crossing_capture_and_release() {
        use std::time::Duration;
        let xdotool = |args: &str| {
            assert!(std::process::Command::new("xdotool")
                .args(args.split(' '))
                .status()
                .unwrap()
                .success());
            std::thread::sleep(Duration::from_millis(150));
        };
        let (sender, commands) = mpsc::sync_channel(256);
        assert!(
            queue().set(sender).is_ok(),
            "nothing else set the glide queue"
        );
        let signals: Arc<Mutex<VecDeque<Signal>>> = Default::default();
        xdotool("mousemove 1279 300");
        let capture = X11Capture::open(77, Arc::clone(&signals)).unwrap();
        capture.arm(Edge::Right).unwrap();
        xdotool("mousemove_relative -- -3 0");
        assert!(lock(&signals).is_empty(), "moving away does not cross");
        xdotool("mousemove 1279 300");
        while commands.try_recv().is_ok() {}
        lock(&signals).clear();
        xdotool("mousemove_relative 8 0");
        xdotool("mousemove_relative 8 0");
        let activated = lock(&signals).pop_front();
        let Some(Signal::Activated { id, cursor }) = activated else {
            panic!("no crossing: {activated:?}");
        };
        assert_eq!(cursor, (1280.0, 300.0));
        xdotool("mousemove_relative -- -2 3");
        xdotool("click 1");
        xdotool("key a");
        let got: Vec<Captured> = commands
            .try_iter()
            .filter_map(|command| match command {
                Command::Captured(77, captured) => Some(captured),
                _ => None,
            })
            .collect();
        assert!(got.contains(&Captured::Start(id)), "{got:?}");
        assert!(
            got.iter()
                .any(|c| matches!(c, Captured::Motion(dx, dy) if *dx < 0.0 && *dy > 0.0)),
            "{got:?}"
        );
        assert!(got.contains(&Captured::Button(0x110, true)), "{got:?}");
        assert!(got.contains(&Captured::Button(0x110, false)), "{got:?}");
        assert!(got.contains(&Captured::Key(30, true)), "{got:?}");
        assert!(got.contains(&Captured::Key(30, false)), "{got:?}");
        assert!(capture.release(id, 1270.0, 300.0));
        let at = std::process::Command::new("xdotool")
            .arg("getmouselocation")
            .output()
            .unwrap();
        assert!(String::from_utf8_lossy(&at.stdout).starts_with("x:1270 y:300"));
        // Released: input no longer streams.
        xdotool("mousemove_relative -- -5 0");
        assert!(commands.try_iter().next().is_none());
        drop(capture);
    }

    #[test]
    fn buttons_and_wheel_map_to_evdev() {
        assert_eq!(button(1), Some(Captured::Button(0x110, true)));
        assert_eq!(button(3), Some(Captured::Button(0x111, true)));
        assert_eq!(button(5), Some(Captured::Discrete(0, 120)));
        assert_eq!(button(12), None);
    }
}
