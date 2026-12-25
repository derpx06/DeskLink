//! Glide's capture on Windows: this computer's mouse and keyboard, taken over at the chosen edge of the screen.
//! A part of `device_links::glide` (it is compiled there), which holds every rule; this only listens and lets go.
//!
//! Two low-level hooks on a thread of their own see each event before any window does. While the pointer is on the
//! phone they keep the events for DeskLink; otherwise they only watch the edge. A hook must answer within
//! milliseconds, so it does nothing but note the event and pass it on.

use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

use windows_sys::Win32::Foundation::{LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::System::WindowsProgramming::{
    QueryInterruptTime, QueryUnbiasedInterruptTime,
};
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::*;

/// Windows needs no handle to be asked.
pub(super) type Desk = ();

pub(super) fn connect() -> Result<Desk, &'static str> {
    Ok(())
}

pub(super) fn check_availability(_desk: &Desk) -> (Availability, bool) {
    (Availability::Available, false)
}

pub(super) fn watch_availability(_desk: &Desk) -> (Arc<AtomicBool>, impl Sized) {
    (Arc::new(AtomicBool::new(false)), ())
}

/// Plain words for a failure.
pub(super) fn plain(error: &str) -> String {
    error.to_string()
}

/// Time spent asleep since start: one of the two clocks stops during it.
pub(super) fn suspended_so_far() -> Duration {
    let (mut with_sleep, mut awake) = (0u64, 0u64);
    // SAFETY: valid out pointers.
    unsafe {
        QueryInterruptTime(&mut with_sleep);
        QueryUnbiasedInterruptTime(&mut awake);
    }
    Duration::from_nanos(with_sleep.saturating_sub(awake).saturating_mul(100))
}

/// The worker looks for signals every few milliseconds while it glides. Silent for this long, it hangs or is gone, and
/// the person gets the mouse back.
const WORKER_LOST: Duration = Duration::from_secs(3);

/// How often [`EdgeSession::look_around`] asks Windows what it does not tell by itself.
const LOOK_AROUND: Duration = Duration::from_secs(1);

/// To the hooks' own thread: take both out and put them in again.
const AGAIN: u32 = WM_APP;

/// What the hooks see, which Windows calls with no word of whose they are.
struct Hooked {
    armed: Mutex<Option<Barrier>>,
    /// The person's input goes to the phone.
    captured: AtomicBool,
    generation: AtomicU64,
    activation: AtomicU32,
    signals: Mutex<VecDeque<Signal>>,
    /// When the worker last looked ([`clock_ms`]).
    looked: AtomicI64,
    /// When Windows last called a hook ([`clock_ms`]).
    called: AtomicI64,
    /// A full-screen game has the screen: its edge is its own.
    game: AtomicBool,
    /// A crossing was refused for an administrator's window in front.
    refused: AtomicBool,
}

static HOOKED: Hooked = Hooked {
    armed: Mutex::new(None),
    captured: AtomicBool::new(false),
    generation: AtomicU64::new(0),
    activation: AtomicU32::new(0),
    signals: Mutex::new(VecDeque::new()),
    looked: AtomicI64::new(0),
    called: AtomicI64::new(0),
    game: AtomicBool::new(false),
    refused: AtomicBool::new(false),
};

fn clock_ms() -> i64 {
    // SAFETY: no arguments.
    unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() as i64 }
}

fn signal(signal: Signal) {
    if let Ok(mut signals) = HOOKED.signals.lock() {
        if signals.len() < PENDING_MAX {
            signals.push_back(signal);
        }
    }
}

fn captured(event: Captured) {
    send_command(Command::Captured(
        HOOKED.generation.load(Ordering::Acquire),
        event,
    ));
}

/// Whether the hooks keep events now; a lost worker ends that.
fn holding() -> bool {
    if !HOOKED.captured.load(Ordering::Acquire) {
        return false;
    }
    if clock_ms() - HOOKED.looked.load(Ordering::Acquire) > WORKER_LOST.as_millis() as i64 {
        HOOKED.captured.store(false, Ordering::Release);
        signal(Signal::Disabled);
        eprintln!("[Glide] The worker did not answer; the pointer was given back");
        return false;
    }
    true
}

/// Whether a pointer that moves to `(x, y)` pushes past the barrier.
fn crosses(barrier: &Barrier, x: i32, y: i32) -> bool {
    let along = |at: i32, from: i32, to: i32| (from..=to).contains(&at);
    match barrier.edge {
        Edge::Left => x < barrier.x1 && along(y, barrier.y1, barrier.y2),
        Edge::Right => x >= barrier.x1 && along(y, barrier.y1, barrier.y2),
        Edge::Top => y < barrier.y1 && along(x, barrier.x1, barrier.x2),
        Edge::Bottom => y >= barrier.y1 && along(x, barrier.x1, barrier.x2),
    }
}

unsafe extern "system" fn on_mouse(code: i32, what: WPARAM, data: LPARAM) -> LRESULT {
    let next = || CallNextHookEx(std::ptr::null_mut(), code, what, data);
    if code != HC_ACTION as i32 {
        return next();
    }
    HOOKED.called.store(clock_ms(), Ordering::Release);
    let event = &*(data as *const MSLLHOOKSTRUCT);
    // What a program moves (a phone controlling this computer) is not the person's hand.
    if event.flags & LLMHF_INJECTED != 0 {
        return next();
    }
    let holding = holding();
    if !holding {
        if what as u32 != WM_MOUSEMOVE {
            return next();
        }
        // Never waits: a barrier being changed is looked at with the next movement. Held until the capture has begun, or
        // a barrier taken away meanwhile would leave the pointer captured with nobody to give it back.
        let Ok(armed) = HOOKED.armed.try_lock() else {
            return next();
        };
        let crossed = armed
            .as_ref()
            .is_some_and(|edge| crosses(edge, event.pt.x, event.pt.y));
        // A drag or a drawn selection that touches the edge stays here.
        let pressed = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON]
            .iter()
            .any(|key| GetAsyncKeyState(i32::from(*key)) < 0);
        if !crossed || pressed || HOOKED.game.load(Ordering::Acquire) || !pointer_shown() {
            return next();
        }
        if crate::os::elevated::in_front() {
            HOOKED.refused.store(true, Ordering::Release);
            return next();
        }
        HOOKED.looked.store(clock_ms(), Ordering::Release);
        HOOKED.captured.store(true, Ordering::Release);
        let id = HOOKED.activation.fetch_add(1, Ordering::AcqRel) + 1;
        drop(armed);
        captured(Captured::Start(id));
        caps_lock(GetKeyState(i32::from(VK_CAPITAL)) & 1 != 0);
        signal(Signal::Activated {
            id,
            cursor: (f64::from(event.pt.x), f64::from(event.pt.y)),
        });
        return 1;
    }
    let button = |code: u32, pressed: bool| captured(Captured::Button(code, pressed));
    let high = (event.mouseData >> 16) as i16;
    let side = if high == XBUTTON1 as i16 {
        BTN_SIDE
    } else {
        BTN_EXTRA
    };
    match what as u32 {
        WM_MOUSEMOVE => {
            // The pointer stays where it crossed, so each event says how far the hand moved from there.
            let mut at = POINT { x: 0, y: 0 };
            if GetCursorPos(&mut at) != 0 {
                captured(Captured::Motion(
                    f64::from(event.pt.x - at.x),
                    f64::from(event.pt.y - at.y),
                ));
            }
        }
        WM_LBUTTONDOWN => button(BTN_LEFT, true),
        WM_LBUTTONUP => button(BTN_LEFT, false),
        WM_RBUTTONDOWN => button(BTN_RIGHT, true),
        WM_RBUTTONUP => button(BTN_RIGHT, false),
        WM_MBUTTONDOWN => button(BTN_MIDDLE, true),
        WM_MBUTTONUP => button(BTN_MIDDLE, false),
        WM_XBUTTONDOWN => button(side, true),
        WM_XBUTTONUP => button(side, false),
        // Windows counts away from the person, Linux towards.
        WM_MOUSEWHEEL => captured(Captured::Discrete(0, -i32::from(high))),
        WM_MOUSEHWHEEL => captured(Captured::Discrete(i32::from(high), 0)),
        _ => {}
    }
    1
}

fn caps_lock(on: bool) {
    captured(Captured::Locked(if on { 2 } else { 0 }));
}

/// A game that hides the pointer uses the mouse for something else.
fn pointer_shown() -> bool {
    let mut pointer = CURSORINFO {
        cbSize: std::mem::size_of::<CURSORINFO>() as u32,
        flags: 0,
        hCursor: std::ptr::null_mut(),
        ptScreenPos: POINT { x: 0, y: 0 },
    };
    // SAFETY: a valid out pointer that says its size.
    unsafe { GetCursorInfo(&mut pointer) == 0 || pointer.flags & CURSOR_SHOWING != 0 }
}

/// The lock screen or a permission prompt comes up, or goes: Windows shows it on a desktop of its own, where no hook
/// sees the keys let go.
unsafe extern "system" fn on_desktop(
    _: HWINEVENTHOOK,
    _: u32,
    _: windows_sys::Win32::Foundation::HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if HOOKED.captured.load(Ordering::Acquire) {
        take_back_now();
    }
}

unsafe extern "system" fn on_key(code: i32, what: WPARAM, data: LPARAM) -> LRESULT {
    let next = || CallNextHookEx(std::ptr::null_mut(), code, what, data);
    if code != HC_ACTION as i32 {
        return next();
    }
    HOOKED.called.store(clock_ms(), Ordering::Release);
    let event = &*(data as *const KBDLLHOOKSTRUCT);
    if event.flags & LLKHF_INJECTED != 0 || !holding() {
        return next();
    }
    let pressed = matches!(what as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
    let key_code = event.vkCode as VIRTUAL_KEY;
    // Volume, playing and the like stay this computer's.
    if (VK_BROWSER_BACK..=VK_LAUNCH_APP2).contains(&key_code) {
        return next();
    }
    // Windows switches it too, so its light tells the truth. Down, it has not switched yet; repeats switch nothing.
    if key_code == VK_CAPITAL {
        let on = GetKeyState(i32::from(VK_CAPITAL)) & 1 != 0;
        if !pressed {
            caps_lock(on);
        } else if GetAsyncKeyState(i32::from(VK_CAPITAL)) >= 0 {
            caps_lock(!on);
        }
        return next();
    }
    if let Some(key) = evdev(event.scanCode, event.flags & LLKHF_EXTENDED != 0) {
        captured(Captured::Key(key, pressed));
    }
    // A key that went down here comes up here too, or Windows would think it is still held.
    if !pressed && GetAsyncKeyState(event.vkCode as i32) < 0 {
        return next();
    }
    1
}

/// Keys only Brazilian and Japanese keyboards have: their place, and their number on Linux.
const FAR_KEYS: [(u32, u32); 6] = [
    (0x70, 93),
    (0x73, 89),
    (0x79, 92),
    (0x7b, 94),
    (0x7d, 124),
    (0x7e, 121),
];

/// The Linux code of a key by its place on the keyboard. The plain keys have the same numbers.
fn evdev(scan: u32, extended: bool) -> Option<u32> {
    if !extended {
        return match scan {
            0x45 => Some(119), // Pause
            1..=0x58 => Some(scan),
            _ => FAR_KEYS
                .iter()
                .find(|(place, _)| *place == scan)
                .map(|(_, code)| *code),
        };
    }
    Some(match scan {
        0x1c => 96,
        0x1d => 97,
        0x35 => 98,
        // Windows marks the right Shift as extended, though the keyboard does not.
        0x36 => 54,
        0x37 => 99,
        0x38 => 100,
        0x45 => 69,
        0x47..=0x49 => 102 + (scan - 0x47),
        0x4b => 105,
        0x4d => 106,
        0x4f..=0x53 => 107 + (scan - 0x4f),
        0x5b..=0x5d => 125 + (scan - 0x5b),
        _ => return None,
    })
}

/// The keyval of a key that types nothing.
fn named(code: u32) -> Option<u32> {
    Some(match code {
        1 => 0xff1b,
        14 => 0xff08,
        15 => 0xff09,
        28 | 96 => 0xff0d,
        59..=68 => 0xffbe + (code - 59),
        70 => 0xff14,
        87 => 0xffc8,
        88 => 0xffc9,
        99 => 0xff15,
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

/// A number-pad key: its digit with Num Lock on, else the arrow or page key printed under it.
fn number_pad(code: u32, num_lock: bool) -> Option<u32> {
    let digits = b"789-456+1230.";
    let at = code
        .checked_sub(71)
        .filter(|at| (*at as usize) < digits.len())? as usize;
    if num_lock || matches!(digits[at], b'-' | b'+') {
        return Some(u32::from(digits[at]));
    }
    named([102, 103, 104, 0, 105, 0, 106, 0, 107, 108, 109, 110, 111][at])
}

/// The keyval of a key that only puts an accent on the next letter, by the accent as Windows writes it alone.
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

/// The keyval `code` types with `mods` in the layout of the window in front (`Some(None)`: none).
pub(super) fn key_typed(code: u32, mods: Mods) -> Option<Option<u32>> {
    if let Some(named) = named(code) {
        return Some(Some(named));
    }
    // SAFETY: plain queries, and buffers of the sizes given.
    unsafe {
        if (71..=83).contains(&code) {
            return Some(number_pad(
                code,
                GetKeyState(i32::from(VK_NUMLOCK)) & 1 != 0,
            ));
        }
        let layout = GetKeyboardLayout(GetWindowThreadProcessId(
            GetForegroundWindow(),
            std::ptr::null_mut(),
        ));
        let far = FAR_KEYS.iter().find(|(_, far)| *far == code);
        let scan = match (code, far) {
            (98, _) => 0xe035,
            (_, Some((place, _))) => *place,
            _ => code,
        };
        let key = MapVirtualKeyExW(scan, MAPVK_VSC_TO_VK_EX, layout);
        if key == 0 {
            return Some(None);
        }
        let mut held = [0u8; 256];
        let mut hold =
            |key: VIRTUAL_KEY, how: u8, on: bool| held[usize::from(key)] = if on { how } else { 0 };
        hold(VK_SHIFT, 0x80, mods.shift);
        hold(VK_CONTROL, 0x80, mods.altgr);
        hold(VK_MENU, 0x80, mods.altgr);
        hold(VK_CAPITAL, 1, mods.caps);
        let mut text = [0u16; 8];
        /// Leaves the person's half-typed accents alone.
        const KEEP_STATE: u32 = 4;
        let typed = ToUnicodeEx(
            key,
            scan,
            held.as_ptr(),
            text.as_mut_ptr(),
            text.len() as i32,
            KEEP_STATE,
            layout,
        );
        if typed < 0 {
            return Some(char::from_u32(u32::from(text[0])).and_then(dead));
        }
        let units = &text[..typed.clamp(0, 8) as usize];
        Some(
            char::decode_utf16(units.iter().copied())
                .next()
                .and_then(Result::ok)
                .filter(|c| !c.is_control())
                .map(|character| {
                    glib::translate::IntoGlib::into_glib(gdk::Key::from_char(character))
                }),
        )
    }
}

/// The live capture: the thread that holds both hooks. Dropping it takes them out.
pub(super) struct EdgeSession {
    pub(super) generation: u64,
    pub(super) enabled: bool,
    pub(super) armed_at: VecDeque<Instant>,
    hooks: u32,
    /// The screens the barrier was set on.
    zones: Vec<Zone>,
    looked_around: std::cell::Cell<Instant>,
    /// The window in front, when it was last asked about.
    front: std::cell::Cell<usize>,
}

impl EdgeSession {
    pub(super) fn open(_context: &glib::MainContext, _desk: &Desk) -> Result<Self, String> {
        let generation = next_generation();
        HOOKED.captured.store(false, Ordering::Release);
        HOOKED.generation.store(generation, Ordering::Release);
        if let Ok(mut signals) = HOOKED.signals.lock() {
            signals.clear();
        }
        let (ready, started) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("desklink-glide-hook".into())
            .spawn(move || hook_thread(&ready))
            .map_err(|error| error.to_string())?;
        let hooks = started
            .recv()
            .map_err(|_| "Glide's input watch ended early".to_string())??;
        Ok(Self {
            generation,
            enabled: false,
            armed_at: VecDeque::new(),
            hooks,
            zones: Vec::new(),
            looked_around: std::cell::Cell::new(Instant::now()),
            front: std::cell::Cell::new(0),
        })
    }

    /// What Windows does not tell by itself. Once a second, but a window in front is asked about as it comes.
    fn look_around(&self) {
        // SAFETY: no arguments.
        let front = unsafe { GetForegroundWindow() } as usize;
        if HOOKED.captured.load(Ordering::Acquire)
            && self.front.replace(front) != front
            && crate::os::elevated::in_front()
        {
            // Its keys no longer come to us: they would be typed into it.
            HOOKED.refused.store(true, Ordering::Release);
            take_back_now();
        }
        if HOOKED.refused.swap(false, Ordering::AcqRel) {
            tell_of_administrator();
        }
        if self.looked_around.get().elapsed() < LOOK_AROUND {
            return;
        }
        self.looked_around.set(Instant::now());
        if self.enabled && zones_now() != self.zones {
            signal(Signal::ZonesChanged);
        }
        let mut doing = 0;
        // SAFETY: a valid out pointer.
        let game = unsafe { SHQueryUserNotificationState(&mut doing) } == 0
            && doing == QUNS_RUNNING_D3D_FULL_SCREEN;
        HOOKED.game.store(game, Ordering::Release);
        // Windows drops a hook that once answered too late (a computer out of breath, a wake), without a word.
        let mut last = LASTINPUTINFO {
            cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        // SAFETY: a valid out pointer that says its size; a message to our own thread.
        unsafe {
            if GetLastInputInfo(&mut last) != 0
                && hooks_missed(last.dwTime, HOOKED.called.load(Ordering::Acquire) as u32)
            {
                HOOKED.called.store(clock_ms(), Ordering::Release);
                PostThreadMessageW(self.hooks, AGAIN, 0, 0);
            }
        }
    }

    pub(super) fn take_signals(&self) -> Vec<Signal> {
        self.look_around();
        HOOKED.looked.store(clock_ms(), Ordering::Release);
        HOOKED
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
        if let Ok(mut armed) = HOOKED.armed.lock() {
            *armed = Some(barrier);
        }
        self.enabled = true;
        Ok(barrier)
    }

    pub(super) fn disable(&mut self) {
        if let Ok(mut armed) = HOOKED.armed.lock() {
            *armed = None;
        }
        HOOKED.captured.store(false, Ordering::Release);
        self.enabled = false;
    }

    /// Ends the capture with the pointer at `(x, y)`.
    pub(super) fn release(&self, _activation: u32, x: f64, y: f64) -> bool {
        HOOKED.captured.store(false, Ordering::Release);
        // SAFETY: plain numbers.
        unsafe { SetCursorPos(x.round() as i32, y.round() as i32) != 0 }
    }
}

impl Drop for EdgeSession {
    fn drop(&mut self) {
        self.disable();
        // SAFETY: asks our own thread's message loop to end; a thread already gone is a harmless error.
        unsafe { PostThreadMessageW(self.hooks, WM_QUIT, 0, 0) };
    }
}

fn zones_now() -> Vec<Zone> {
    crate::os::desk_screen::areas().iter().map(zone).collect()
}

/// Whether the person did something at `input` that the hooks, last called at `called`, did not see (both in ms, on a
/// clock that starts again after 49 days). A touch screen or a pen does this too; putting the hooks in again is cheap.
fn hooks_missed(input: u32, called: u32) -> bool {
    (2_000..u32::MAX / 2).contains(&input.wrapping_sub(called))
}

/// Said once a minute at most.
fn tell_of_administrator() {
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
            message: "Glide waits: the window in front runs as administrator, and Windows keeps its keys to itself. \
                      Click another window first."
                .into(),
        },
    );
}

fn zone(area: &RECT) -> Zone {
    Zone {
        x: area.left,
        y: area.top,
        width: area.right - area.left,
        height: area.bottom - area.top,
    }
}

/// Holds the hooks for as long as its message loop runs (Windows calls them from inside it).
fn hook_thread(ready: &SyncSender<Result<u32, String>>) {
    // SAFETY: the hook functions live as long as the program; both hooks are taken out before the thread ends.
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        let hook = || {
            [
                SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), module, 0),
                SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), module, 0),
            ]
        };
        let unhook = |hooks: [HHOOK; 2]| {
            for hook in hooks.into_iter().filter(|hook| !hook.is_null()) {
                UnhookWindowsHookEx(hook);
            }
        };
        HOOKED.called.store(clock_ms(), Ordering::Release);
        let mut hooks = hook();
        let desktop = SetWinEventHook(
            EVENT_SYSTEM_DESKTOPSWITCH,
            EVENT_SYSTEM_DESKTOPSWITCH,
            std::ptr::null_mut(),
            Some(on_desktop),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        if hooks.iter().any(|hook| hook.is_null()) {
            let _ = ready.send(Err(
                "Windows did not let DeskLink watch the mouse and keyboard".into(),
            ));
        } else {
            let _ = ready.send(Ok(GetCurrentThreadId()));
            let mut message: MSG = std::mem::zeroed();
            while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
                if message.message == AGAIN {
                    unhook(hooks);
                    hooks = hook();
                }
                DispatchMessageW(&message);
            }
        }
        unhook(hooks);
        if !desktop.is_null() {
            UnhookWinEvent(desktop);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_have_the_numbers_the_phone_side_knows() {
        assert_eq!(evdev(0x1e, false), Some(30)); // A
        assert_eq!(evdev(0x5b, true), Some(125)); // the Windows key
        assert_eq!(evdev(0x48, true), Some(103)); // Up
        assert_eq!(evdev(0x53, true), Some(111)); // Delete
        assert_eq!(evdev(0x36, true), Some(54)); // the right Shift, as Windows reports it
        assert_eq!(evdev(0x73, false), Some(89)); // "/ ?" in Brazil
        assert_eq!(named(103), Some(0xff52));
        assert_eq!(number_pad(71, true), Some(u32::from(b'7')));
        assert_eq!(number_pad(71, false), named(102));
        assert_eq!(number_pad(83, false), named(111));
        assert_eq!(number_pad(84, true), None);
    }

    #[test]
    fn hooks_that_missed_the_person_are_noticed() {
        assert!(!hooks_missed(10_000, 10_000));
        assert!(!hooks_missed(10_000, 10_016), "the hook is called first");
        assert!(!hooks_missed(11_000, 10_000));
        assert!(hooks_missed(13_000, 10_000));
        assert!(hooks_missed(500, u32::MAX - 5_000), "the clock went round");
    }

    #[test]
    fn only_a_push_past_the_chosen_edge_crosses() {
        let zones = [Zone {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        }];
        let right = Barrier::on(Edge::Right, &zones).unwrap();
        assert!(crosses(&right, 1920, 500));
        assert!(!crosses(&right, 1919, 500));
        assert!(!crosses(&right, 1925, 1200));
        let left = Barrier::on(Edge::Left, &zones).unwrap();
        assert!(crosses(&left, -1, 0) && !crosses(&left, 0, 0));
    }

    #[test]
    fn letters_come_from_the_keyboard_layout() {
        let plain = key_typed(30, Mods::default()).flatten();
        let shifted = key_typed(
            30,
            Mods {
                shift: true,
                ..Mods::default()
            },
        )
        .flatten();
        assert_eq!(
            (plain, shifted),
            (Some(u32::from(b'a')), Some(u32::from(b'A')))
        );
    }
}
