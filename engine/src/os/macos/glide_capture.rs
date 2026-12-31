//! Glide's capture on a Mac: this computer's mouse and keyboard, taken over at the chosen edge of the screen.
//! A part of `device_links::glide` (it is compiled there), which holds every rule; this only listens and lets go.
//!
//! An event tap on a thread of its own sees each event before any app does. While the pointer is on the phone it keeps
//! the events for DeskLink; otherwise it only watches the edge. A tap must answer within milliseconds or macOS switches
//! it off, so it does nothing but note the event and pass it on.

use std::ffi::c_void;
use std::ptr::{null_mut, NonNull};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicPtr, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

use objc2_core_foundation::{
    kCFRunLoopCommonModes, CFMachPort, CFRetained, CFRunLoop, CGPoint, CGRect,
};
use objc2_core_graphics::*;

use super::*;
use crate::os::{layout, permissions};

/// macOS needs no handle to be asked.
pub(super) type Desk = ();

pub(super) fn connect() -> Result<Desk, &'static str> {
    Ok(())
}

const NOT_ALLOWED: &str =
    "macOS does not let DeskLink take the mouse and keyboard yet. Allow it in System Settings, Privacy & Security, \
     Accessibility.";

/// The second is whether to ask again soon: the person may allow it any moment.
pub(super) fn check_availability(_desk: &Desk) -> (Availability, bool) {
    if permissions::may_control() {
        (Availability::Available, false)
    } else {
        (Availability::Unavailable(NOT_ALLOWED), true)
    }
}

/// Turns true as soon as the person allowed it: macOS tells nobody, so it is looked at while somebody waits.
pub(super) fn watch_availability(_desk: &Desk) -> (Arc<AtomicBool>, impl Sized) {
    let changed = Arc::new(AtomicBool::new(false));
    let waited_for = Arc::downgrade(&changed);
    let _ = std::thread::Builder::new()
        .name("desklink-glide-wait".into())
        .spawn(move || {
            while let Some(changed) = waited_for.upgrade() {
                if permissions::may_control() {
                    changed.store(true, Ordering::Release);
                    return;
                }
                drop(changed);
                std::thread::sleep(Duration::from_secs(1));
            }
        });
    (changed, ())
}

/// Plain words for a failure.
pub(super) fn plain(error: &str) -> String {
    error.to_string()
}

/// Time spent asleep since start: one of the two clocks stops during it.
pub(super) fn suspended_so_far() -> Duration {
    let read = |clock| {
        // SAFETY: a valid place for the answer.
        unsafe {
            let mut time: libc::timespec = std::mem::zeroed();
            libc::clock_gettime(clock, &mut time);
            Duration::new(
                time.tv_sec.max(0) as u64,
                time.tv_nsec.clamp(0, 999_999_999) as u32,
            )
        }
    };
    read(libc::CLOCK_MONOTONIC_RAW).saturating_sub(read(libc::CLOCK_UPTIME_RAW))
}

/// The worker looks for signals every few milliseconds while it glides. Silent for this long, it hangs or is gone, and
/// the person gets the mouse back.
const WORKER_LOST: Duration = Duration::from_secs(3);

/// How often [`EdgeSession::look_around`] asks macOS what it does not tell by itself.
const LOOK_AROUND: Duration = Duration::from_secs(1);

/// What the tap sees; macOS calls it with no word of whose it is.
struct Tapped {
    armed: Mutex<Option<Barrier>>,
    /// The person's input goes to the phone.
    captured: AtomicBool,
    generation: AtomicU64,
    activation: AtomicU32,
    signals: Mutex<VecDeque<Signal>>,
    /// When the worker last looked ([`clock_ms`]).
    looked: AtomicI64,
    /// A game has the pointer, or a password is being typed: the edge is left alone.
    busy: AtomicBool,
    /// Keys that went down while captured, by macOS' number: only their release is kept from the apps too.
    kept: [AtomicBool; 256],
    port: AtomicPtr<CFMachPort>,
}

static TAPPED: Tapped = Tapped {
    armed: Mutex::new(None),
    captured: AtomicBool::new(false),
    generation: AtomicU64::new(0),
    activation: AtomicU32::new(0),
    signals: Mutex::new(VecDeque::new()),
    looked: AtomicI64::new(0),
    busy: AtomicBool::new(false),
    kept: [const { AtomicBool::new(false) }; 256],
    port: AtomicPtr::new(null_mut()),
};

fn clock_ms() -> i64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as i64
}

fn signal(signal: Signal) {
    if let Ok(mut signals) = TAPPED.signals.lock() {
        if signals.len() < PENDING_MAX {
            signals.push_back(signal);
        }
    }
}

fn captured(event: Captured) {
    send_command(Command::Captured(
        TAPPED.generation.load(Ordering::Acquire),
        event,
    ));
}

/// The pointer follows the mouse again.
fn let_go() {
    if TAPPED.captured.swap(false, Ordering::AcqRel) {
        CGAssociateMouseAndMouseCursorPosition(true);
    }
}

/// Whether the tap keeps events now; a lost worker ends that.
fn holding() -> bool {
    if !TAPPED.captured.load(Ordering::Acquire) {
        return false;
    }
    if clock_ms() - TAPPED.looked.load(Ordering::Acquire) > WORKER_LOST.as_millis() as i64 {
        let_go();
        signal(Signal::Disabled);
        eprintln!("[Glide] The worker did not answer; the pointer was given back");
        return false;
    }
    true
}

/// Whether a pointer at `at`, pushed by `by`, pushes past the barrier. macOS keeps the pointer on the screen, so the
/// push is all there is to see of it.
fn crosses(barrier: &Barrier, at: (f64, f64), by: (f64, f64)) -> bool {
    let along = |at: f64, from: i32, to: i32| at >= f64::from(from) && at <= f64::from(to) + 1.0;
    let (x, y) = at;
    match barrier.edge {
        Edge::Left => {
            by.0 < 0.0 && x < f64::from(barrier.x1) + 1.0 && along(y, barrier.y1, barrier.y2)
        }
        Edge::Right => {
            by.0 > 0.0 && x >= f64::from(barrier.x1) - 1.0 && along(y, barrier.y1, barrier.y2)
        }
        Edge::Top => {
            by.1 < 0.0 && y < f64::from(barrier.y1) + 1.0 && along(x, barrier.x1, barrier.x2)
        }
        Edge::Bottom => {
            by.1 > 0.0 && y >= f64::from(barrier.y1) - 1.0 && along(x, barrier.x1, barrier.x2)
        }
    }
}

unsafe extern "C-unwind" fn on_event(
    _: CGEventTapProxy,
    kind: CGEventType,
    event: NonNull<CGEvent>,
    _: *mut c_void,
) -> *mut CGEvent {
    let keep = crate::guard("Glide", false, || {
        // SAFETY: macOS gives a live event for the length of this call.
        handle(kind, unsafe { event.as_ref() })
    });
    if keep {
        null_mut()
    } else {
        event.as_ptr()
    }
}

/// True keeps the event from every app.
fn handle(kind: CGEventType, event: &CGEvent) -> bool {
    if matches!(
        kind,
        CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput
    ) {
        switch_on();
        return false;
    }
    let whole = |field| CGEvent::integer_value_field(Some(event), field);
    let exact = |field| CGEvent::double_value_field(Some(event), field);
    // What a program moves (a phone controlling this computer) is not the person's hand.
    if crate::os::input::is_ours(event) || whole(CGEventField::EventSourceUnixProcessID) != 0 {
        return false;
    }
    if !holding() {
        if kind == CGEventType::MouseMoved {
            return start(event);
        }
        // The release of a key that went to the phone is none of an app's business either.
        if matches!(kind, CGEventType::KeyUp | CGEventType::FlagsChanged) {
            let code = whole(CGEventField::KeyboardEventKeycode) as usize;
            let released = kind == CGEventType::KeyUp
                || modifier_down(code as u16, CGEvent::flags(Some(event)).bits()) == Some(false);
            return released && was_kept(code);
        }
        return false;
    }
    let number = whole(CGEventField::MouseEventButtonNumber);
    match kind {
        CGEventType::MouseMoved
        | CGEventType::LeftMouseDragged
        | CGEventType::RightMouseDragged
        | CGEventType::OtherMouseDragged => captured(Captured::Motion(
            exact(CGEventField::MouseEventDeltaX),
            exact(CGEventField::MouseEventDeltaY),
        )),
        CGEventType::LeftMouseDown => captured(Captured::Button(BTN_LEFT, true)),
        CGEventType::LeftMouseUp => captured(Captured::Button(BTN_LEFT, false)),
        CGEventType::RightMouseDown => captured(Captured::Button(BTN_RIGHT, true)),
        CGEventType::RightMouseUp => captured(Captured::Button(BTN_RIGHT, false)),
        CGEventType::OtherMouseDown | CGEventType::OtherMouseUp => {
            let button = match number {
                2 => BTN_MIDDLE,
                3 => BTN_SIDE,
                4 => BTN_EXTRA,
                _ => return true,
            };
            captured(Captured::Button(
                button,
                kind == CGEventType::OtherMouseDown,
            ));
        }
        CGEventType::ScrollWheel => scrolled(
            whole(CGEventField::ScrollWheelEventIsContinuous) != 0,
            |field| exact(CGEventField(field)),
        ),
        CGEventType::KeyDown | CGEventType::KeyUp => {
            let code = whole(CGEventField::KeyboardEventKeycode);
            let pressed = kind == CGEventType::KeyDown;
            // One that went down here comes up here too, or its app would think it is still held.
            if pressed {
                keep(code as usize);
            } else if !was_kept(code as usize) {
                return false;
            }
            if let Some(key) = evdev(code as u16) {
                captured(Captured::Key(key, pressed));
            }
        }
        CGEventType::FlagsChanged => {
            let code = whole(CGEventField::KeyboardEventKeycode) as u16;
            let flags = CGEvent::flags(Some(event));
            if code == CAPS_LOCK {
                // macOS switches it too, so its light tells the truth.
                caps_lock(flags);
                return false;
            }
            let (Some(key), Some(pressed)) = (evdev(code), modifier_down(code, flags.bits()))
            else {
                return true;
            };
            if pressed {
                keep(usize::from(code));
            } else if !was_kept(usize::from(code)) {
                return false;
            }
            captured(Captured::Key(key, pressed));
        }
        _ => return false,
    }
    true
}

fn keep(code: usize) {
    if let Some(key) = TAPPED.kept.get(code) {
        key.store(true, Ordering::Release);
    }
}

fn was_kept(code: usize) -> bool {
    (TAPPED.kept.get(code)).is_some_and(|key| key.swap(false, Ordering::AcqRel))
}

/// The pointer moved on this computer: whether it goes to the phone now.
fn start(event: &CGEvent) -> bool {
    // Never waits: a barrier being changed is looked at with the next movement. Held until the capture has begun, or a
    // barrier taken away meanwhile would leave the pointer captured with nobody to give it back.
    let Ok(armed) = TAPPED.armed.try_lock() else {
        return false;
    };
    let at = CGEvent::location(Some(event));
    let by = |field| CGEvent::double_value_field(Some(event), field);
    let push = (
        by(CGEventField::MouseEventDeltaX),
        by(CGEventField::MouseEventDeltaY),
    );
    if !(armed.as_ref()).is_some_and(|edge| crosses(edge, (at.x, at.y), push)) {
        return false;
    }
    // A drag that touches the edge stays here.
    let pressed = (0..3).any(|button| {
        CGEventSource::button_state(CGEventSourceStateID::HIDSystemState, CGMouseButton(button))
    });
    if pressed || TAPPED.busy.load(Ordering::Acquire) {
        return false;
    }
    TAPPED.looked.store(clock_ms(), Ordering::Release);
    TAPPED.captured.store(true, Ordering::Release);
    // The pointer stays where it crossed, and the mouse only says how far it was moved.
    CGAssociateMouseAndMouseCursorPosition(false);
    let id = TAPPED.activation.fetch_add(1, Ordering::AcqRel) + 1;
    drop(armed);
    captured(Captured::Start(id));
    caps_lock(CGEvent::flags(Some(event)));
    signal(Signal::Activated {
        id,
        cursor: (at.x, at.y),
    });
    true
}

fn caps_lock(flags: CGEventFlags) {
    let on = flags.contains(CGEventFlags::MaskAlphaShift);
    captured(Captured::Locked(if on { 2 } else { 0 }));
}

/// macOS counts towards the start of a page, Linux towards its end.
fn scrolled(continuous: bool, read: impl Fn(u32) -> f64) {
    // kCGScrollWheelEventPointDeltaAxis1/2 and kCGScrollWheelEventDeltaAxis1/2.
    const POINTS: (u32, u32) = (96, 97);
    const LINES: (u32, u32) = (11, 12);
    let read = |fields: (u32, u32)| (-read(fields.1), -read(fields.0));
    if continuous {
        let (x, y) = read(POINTS);
        captured(Captured::Scroll(x, y));
    } else {
        let click = |lines: f64| (lines * 120.0).clamp(-1200.0, 1200.0) as i32;
        let (x, y) = read(LINES);
        captured(Captured::Discrete(click(x), click(y)));
    }
}

const CAPS_LOCK: u16 = 57;

/// Whether the modifier at `code` is down, by the mark each side of the keyboard has of its own (`NX_DEVICE…KEYMASK`).
fn modifier_down(code: u16, flags: u64) -> Option<bool> {
    let mark = match code {
        59 => 0x1,
        56 => 0x2,
        60 => 0x4,
        55 => 0x8,
        54 => 0x10,
        58 => 0x20,
        61 => 0x40,
        62 => 0x2000,
        63 => 0x80_0000, // fn
        _ => return None,
    };
    Some(flags & mark != 0)
}

/// macOS' number for a key and Linux', by its place on the keyboard.
#[rustfmt::skip]
const KEYS: [(u16, u32); 114] = [
    (0, 30), (1, 31), (2, 32), (3, 33), (4, 35), (5, 34), (6, 44), (7, 45), (8, 46), (9, 47), (10, 86), (11, 48),
    (12, 16), (13, 17), (14, 18), (15, 19), (16, 21), (17, 20), (18, 2), (19, 3), (20, 4), (21, 5), (22, 7), (23, 6),
    (24, 13), (25, 10), (26, 8), (27, 12), (28, 9), (29, 11), (30, 27), (31, 24), (32, 22), (33, 26), (34, 23),
    (35, 25), (36, 28), (37, 38), (38, 36), (39, 40), (40, 37), (41, 39), (42, 43), (43, 51), (44, 53), (45, 49),
    (46, 50), (47, 52), (48, 15), (49, 57), (50, 41), (51, 14), (53, 1), (54, 126), (55, 125), (56, 42), (57, 58),
    (58, 56), (59, 29), (60, 54), (61, 100), (62, 97), (63, 464), (64, 187), (65, 83), (67, 55), (69, 78), (71, 69),
    (75, 98), (76, 96), (78, 74), (79, 188), (80, 189), (81, 117), (82, 82), (83, 79), (84, 80), (85, 81), (86, 75),
    (87, 76), (88, 77), (89, 71), (91, 72), (92, 73), (93, 124), (94, 89), (95, 121), (96, 63), (97, 64), (98, 65),
    (99, 61), (100, 66), (101, 67), (102, 123), (103, 87), (104, 122), (105, 183), (106, 186), (107, 184), (109, 68),
    (111, 88), (113, 185), (114, 110), (115, 102), (116, 104), (117, 111), (118, 62), (119, 107), (120, 60),
    (121, 109), (122, 59), (123, 105), (124, 106), (125, 108),
];
const UP: (u16, u32) = (126, 103);

/// The Linux code of a key by its place on the keyboard.
fn evdev(code: u16) -> Option<u32> {
    (KEYS.iter().chain([&UP]))
        .find(|(mac, _)| *mac == code)
        .map(|(_, linux)| *linux)
}

fn mac_key(code: u32) -> Option<u16> {
    (KEYS.iter().chain([&UP]))
        .find(|(_, linux)| *linux == code)
        .map(|(mac, _)| *mac)
}

/// The keyval of a key that types nothing.
fn named(code: u32) -> Option<u32> {
    Some(match code {
        1 => 0xff1b,
        14 => 0xff08,
        15 => 0xff09,
        28 | 96 => 0xff0d,
        59..=68 => 0xffbe + (code - 59),
        87 => 0xffc8,
        88 => 0xffc9,
        102 => 0xff50,
        103 => 0xff52,
        104 => 0xff55,
        105 => 0xff51,
        106 => 0xff53,
        107 => 0xff57,
        108 => 0xff54,
        109 => 0xff56,
        111 => 0xffff,
        _ => return None,
    })
}

/// The keyval of a key that only puts an accent on the next letter, by the accent as macOS writes it alone.
fn dead(accent: char) -> Option<u32> {
    Some(match accent {
        '`' => 0xfe50,
        '\'' | '\u{b4}' | '\u{384}' => 0xfe51,
        '^' | '\u{2c6}' => 0xfe52,
        '~' | '\u{2dc}' => 0xfe53,
        '\u{af}' => 0xfe54,
        '\u{2d8}' => 0xfe55,
        '\u{2d9}' => 0xfe56,
        '"' | '\u{a8}' => 0xfe57,
        '\u{b0}' | '\u{2da}' => 0xfe58,
        '\u{2dd}' => 0xfe59,
        '\u{2c7}' => 0xfe5a,
        '\u{b8}' => 0xfe5b,
        '\u{2db}' => 0xfe5c,
        _ => return None,
    })
}

/// The keyval `code` types with `mods` in this Mac's keyboard layout (`Some(None)`: none).
pub(super) fn key_typed(code: u32, mods: Mods) -> Option<Option<u32>> {
    if let Some(named) = named(code) {
        return Some(Some(named));
    }
    let Some(key) = mac_key(code) else {
        return Some(None);
    };
    // `None`: the layout is not known yet, so nothing is remembered of this key.
    let typed = layout::typed(key, mods.shift, mods.altgr, mods.caps)?;
    Some(match typed {
        layout::Typed::Text(character) => Some(glib::translate::IntoGlib::into_glib(
            gdk::Key::from_char(character),
        )),
        layout::Typed::Dead(accent) => dead(accent),
        layout::Typed::Nothing => None,
    })
}

/// The live capture: the thread that holds the tap. Dropping it takes the tap out.
pub(super) struct EdgeSession {
    pub(super) generation: u64,
    pub(super) enabled: bool,
    pub(super) armed_at: VecDeque<Instant>,
    tap: CFRetained<CFRunLoop>,
    /// The screens the barrier was set on.
    zones: Vec<Zone>,
    looked_around: std::cell::Cell<Instant>,
}

impl EdgeSession {
    pub(super) fn open(_context: &glib::MainContext, _desk: &Desk) -> Result<Self, String> {
        let generation = next_generation();
        layout::start();
        let_go();
        TAPPED.generation.store(generation, Ordering::Release);
        if let Ok(mut signals) = TAPPED.signals.lock() {
            signals.clear();
        }
        let (ready, started) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("desklink-glide-tap".into())
            .spawn(move || tap_thread(&ready))
            .map_err(|error| error.to_string())?;
        let tap = started
            .recv()
            .map_err(|_| "Glide's input watch ended early".to_string())??;
        Ok(Self {
            generation,
            enabled: false,
            armed_at: VecDeque::new(),
            tap: tap.0,
            zones: Vec::new(),
            looked_around: std::cell::Cell::new(Instant::now()),
        })
    }

    /// What macOS does not tell by itself, once a second.
    fn look_around(&self) {
        if self.looked_around.get().elapsed() < LOOK_AROUND {
            return;
        }
        self.looked_around.set(Instant::now());
        if self.enabled && zones_now() != self.zones {
            signal(Signal::ZonesChanged);
        }
        if !permissions::may_control() {
            // Taken away in System Settings: the tap is dead, and a pointer held by it would be lost.
            let_go();
            signal(Signal::Closed);
            return;
        }
        // SAFETY: no arguments.
        let secret = unsafe { IsSecureEventInputEnabled() != 0 };
        let capturing = TAPPED.captured.load(Ordering::Acquire);
        // The pointer hidden here is a game's, which uses the mouse for something else.
        #[allow(deprecated)]
        let game = !capturing && !CGCursorIsVisible();
        TAPPED.busy.store(secret || game, Ordering::Release);
        if capturing && (secret || crate::os::desktop_env::locked()) {
            // Its keys no longer come to us: they would be typed into the password field here.
            take_back_now();
            if secret {
                tell_of_password();
            }
        }
        switch_on();
    }

    pub(super) fn take_signals(&self) -> Vec<Signal> {
        self.look_around();
        TAPPED.looked.store(clock_ms(), Ordering::Release);
        TAPPED
            .signals
            .lock()
            .map(|mut signals| signals.drain(..).collect())
            .unwrap_or_default()
    }

    /// Only an X11 grab keeps the lock screen out.
    pub(super) fn x11_quiet_for(&self) -> Duration {
        Duration::ZERO
    }

    pub(super) fn arm(
        &mut self,
        _context: &glib::MainContext,
        edge: Edge,
    ) -> Result<Barrier, ArmError> {
        let now = Instant::now();
        self.armed_at
            .retain(|at| now.saturating_duration_since(*at) < MINUTE);
        self.armed_at.push_back(now);
        self.zones = zones_now();
        let barrier = Barrier::on(edge, &self.zones)
            .ok_or_else(|| ArmError::Retry("This screen has no edge to glide from".to_string()))?;
        if let Ok(mut armed) = TAPPED.armed.lock() {
            *armed = Some(barrier);
        }
        self.enabled = true;
        Ok(barrier)
    }

    pub(super) fn disable(&mut self) {
        if let Ok(mut armed) = TAPPED.armed.lock() {
            *armed = None;
        }
        let_go();
        self.enabled = false;
    }

    /// Ends the capture with the pointer at `(x, y)`.
    pub(super) fn release(&self, _activation: u32, x: f64, y: f64) -> bool {
        // Moved first: joined to the mouse again, it would start from where it crossed.
        let moved = CGWarpMouseCursorPosition(CGPoint { x, y }) == CGError::Success;
        TAPPED.captured.store(false, Ordering::Release);
        // This also ends the quarter of a second for which macOS ignores the mouse after such a move.
        CGAssociateMouseAndMouseCursorPosition(true);
        moved
    }
}

impl Drop for EdgeSession {
    fn drop(&mut self) {
        self.disable();
        self.tap.stop();
    }
}

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    /// Whether an app takes a password now: macOS then shows the keys to nobody else.
    fn IsSecureEventInputEnabled() -> u8;
}

/// Said once a minute at most.
fn tell_of_password() {
    static TOLD: Mutex<Option<Instant>> = Mutex::new(None);
    let Ok(mut told) = TOLD.lock() else {
        return;
    };
    if told.is_some_and(|at| at.elapsed() < MINUTE) {
        return;
    }
    let Some(glide) = crate::device_links::config::app_settings().glide else {
        return;
    };
    *told = Some(Instant::now());
    crate::device_links::webrtc::capture::notify(
        crate::device_links::daemon::handle::DaemonEvent::GlideNotice {
            device_id: glide.device,
            message: "Glide waits: an app on this Mac is asking for a password, and macOS keeps the keyboard to it. \
                      Finish or leave that password field first."
                .into(),
        },
    );
}

fn zones_now() -> Vec<Zone> {
    crate::os::screens::areas().iter().map(zone).collect()
}

/// In points, as macOS places the pointer.
fn zone(area: &CGRect) -> Zone {
    Zone {
        x: area.origin.x as i32,
        y: area.origin.y as i32,
        width: area.size.width as i32,
        height: area.size.height as i32,
    }
}

/// Switches the tap on again when macOS switched it off for answering late.
fn switch_on() {
    // SAFETY: the port lives until the thread that made it has put null here, and both that thread's callback and the
    // worker, which waits for nothing of it, only ask macOS about it.
    if let Some(port) = unsafe { TAPPED.port.load(Ordering::Acquire).as_ref() } {
        if !CGEvent::tap_is_enabled(port) {
            CGEvent::tap_enable(port, true);
        }
    }
}

/// A run loop may be stopped from any thread.
struct Loop(CFRetained<CFRunLoop>);
// SAFETY: Apple documents CFRunLoop's functions as safe on any thread.
unsafe impl Send for Loop {}

/// Holds the tap for as long as its run loop runs (macOS calls it from inside it).
fn tap_thread(ready: &SyncSender<Result<Loop, String>>) {
    let wanted = [
        CGEventType::MouseMoved,
        CGEventType::LeftMouseDown,
        CGEventType::LeftMouseUp,
        CGEventType::LeftMouseDragged,
        CGEventType::RightMouseDown,
        CGEventType::RightMouseUp,
        CGEventType::RightMouseDragged,
        CGEventType::OtherMouseDown,
        CGEventType::OtherMouseUp,
        CGEventType::OtherMouseDragged,
        CGEventType::ScrollWheel,
        CGEventType::KeyDown,
        CGEventType::KeyUp,
        CGEventType::FlagsChanged,
    ];
    let mask = wanted.iter().fold(0u64, |mask, kind| mask | 1 << kind.0);
    // SAFETY: the callback lives as long as the program and is given nothing of ours.
    let port = unsafe {
        CGEvent::tap_create(
            CGEventTapLocation::SessionEventTap,
            CGEventTapPlacement::HeadInsertEventTap,
            CGEventTapOptions::Default,
            mask,
            Some(on_event),
            null_mut(),
        )
    };
    let source = port
        .as_deref()
        .and_then(|port| CFMachPort::new_run_loop_source(None, Some(port), 0));
    let (Some(port), Some(source), Some(here)) = (port, source, CFRunLoop::current()) else {
        let _ = ready.send(Err(NOT_ALLOWED.into()));
        return;
    };
    // SAFETY: a constant of the framework.
    here.add_source(Some(&source), unsafe { kCFRunLoopCommonModes });
    TAPPED
        .port
        .store(CFRetained::as_ptr(&port).as_ptr(), Ordering::Release);
    CGEvent::tap_enable(&port, true);
    let _ = ready.send(Ok(Loop(here)));
    CFRunLoop::run();
    CGEvent::tap_enable(&port, false);
    let ours = CFRetained::as_ptr(&port).as_ptr();
    // A newer session's tap stays.
    let _ = TAPPED
        .port
        .compare_exchange(ours, null_mut(), Ordering::AcqRel, Ordering::Acquire);
    port.invalidate();
    // The worker may be asking about it this moment: it goes a little later.
    std::thread::sleep(Duration::from_millis(100));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_have_the_numbers_the_phone_side_knows() {
        assert_eq!(evdev(0), Some(30)); // A
        assert_eq!(evdev(55), Some(125)); // Command
        assert_eq!(evdev(126), Some(103)); // Up
        assert_eq!(evdev(200), None);
        assert_eq!(mac_key(30), Some(0));
        assert_eq!(named(103), Some(0xff52));
        let mut places: Vec<u32> = KEYS.iter().map(|(_, linux)| *linux).collect();
        places.sort_unstable();
        places.dedup();
        assert_eq!(places.len(), KEYS.len(), "no key twice");
    }

    #[test]
    fn each_side_of_the_keyboard_is_told_apart() {
        let both_shifts = 0x2_0006;
        assert_eq!(modifier_down(56, both_shifts), Some(true));
        assert_eq!(modifier_down(60, 0x2_0002), Some(false));
        assert_eq!(modifier_down(0, both_shifts), None);
    }

    #[test]
    fn only_a_push_past_the_chosen_edge_crosses() {
        let zones = [Zone {
            x: 0,
            y: 0,
            width: 1440,
            height: 900,
        }];
        let right = Barrier::on(Edge::Right, &zones).unwrap();
        // macOS stops the pointer just short of the edge.
        assert!(crosses(&right, (1439.9, 500.0), (4.0, 0.0)));
        assert!(!crosses(&right, (1439.9, 500.0), (0.0, 3.0)), "along it");
        assert!(!crosses(&right, (1300.0, 500.0), (4.0, 0.0)));
        let left = Barrier::on(Edge::Left, &zones).unwrap();
        assert!(crosses(&left, (0.0, 0.0), (-1.0, 0.0)));
        assert!(!crosses(&left, (0.0, 0.0), (1.0, 0.0)));
    }
}
