//! The helper itself: one thread per app that connects, which presses what the phone sealed, and one that watches which
//! desktop is in front and takes pictures of Windows' own.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use windows_sys::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::System::Pipes::GetNamedPipeClientSessionId;
use windows_sys::Win32::System::RemoteDesktop::{
    ProcessIdToSessionId, WTSGetActiveConsoleSessionId,
};
use windows_sys::Win32::System::Threading::{SetEvent, WaitForSingleObject};
use windows_sys::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};

use super::desktops::{look_at_lock, Camera, InFront, Seat};
use super::pipe::Pipe;
use super::screens::{screens, WindowsDesktop};
use super::setup::Access;
use super::{lid, log, setup, store};
use crate::crypto::Ephemeral;
use crate::desktop_session::{input_actions, DesktopSession, PortalInputAction};
use crate::link::{self, Link, Voice, Waiting};
use crate::wire::{self, Frame};

/// The system; and whoever is signed in at this computer, never over the network.
/// Theirs is `pipe::TALK`: with one right more they could make pipes of this name.
const USERS: &str = "D:P(A;;GA;;;SY)(A;;0x0012019b;;;IU)";
/// More than one app per session is a program that means no good: it may not use up the computer.
/// The app needs one for each share and one for the lid.
const MOST_APPS: usize = 16;
const LOOK_EVERY: Duration = Duration::from_millis(40);
/// How soon a changed power plan is noticed.
const PLAN_EVERY: Duration = Duration::from_secs(2);
/// The lock screen and permission prompts: 30 looks a second. Only a changed picture is sent.
const PICTURE_EVERY: Duration = Duration::from_millis(33);
/// How often a key that Windows would not let go of is tried again.
const RELEASE_TRIES: usize = 6;
const MOST_A_SECOND: u32 = 1_000;

static APPS: AtomicUsize = AtomicUsize::new(0);
/// Connections that keep this computer awake.
static AWAKE: Mutex<usize> = Mutex::new(0);
/// Which device each connection has open: forgetting one ends them, whoever asked.
static OPEN: Mutex<Vec<(String, Weak<Shared>)>> = Mutex::new(Vec::new());

/// The X keysym, as the phone's keys are translated to.
const ARROW_UP: i32 = 0xff52;

fn end_all(device: &str) {
    if let Ok(mut open) = OPEN.lock() {
        open.retain(|(whose, shared)| match shared.upgrade() {
            Some(shared) if whose == device => {
                shared.end();
                false
            }
            other => other.is_some(),
        });
    }
}

/// The service's event for one press of Ctrl+Alt+Del.
static KEYS: AtomicUsize = AtomicUsize::new(0);

pub(super) fn ask_for_keys() -> Result<(), String> {
    // SAFETY: the event the service handed down, open as long as this program runs.
    match unsafe { SetEvent(KEYS.load(Ordering::Acquire) as HANDLE) } {
        0 => Err(super::last_error(
            "The service was not asked for Ctrl+Alt+Del",
        )),
        _ => Ok(()),
    }
}

pub(super) fn run(stop: &str, keys: &str) -> i32 {
    KEYS.store(keys.parse().unwrap_or(0), Ordering::Release);
    let mut session = 0;
    // SAFETY: a valid out pointer; coordinates in real pixels, as the app counts them.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        ProcessIdToSessionId(std::process::id(), &mut session);
    }
    let stop = stop.parse::<usize>().unwrap_or(0);
    std::thread::spawn(move || accept(session));
    log(&format!("ready in session {session}"));
    loop {
        // SAFETY: the event the service handed down; a wrong one only makes this wait fail.
        let ended = unsafe { WaitForSingleObject(stop as HANDLE, 1_000) } == WAIT_OBJECT_0;
        // Another person is at the screen: the service starts one of us there.
        // SAFETY: a plain query.
        if ended || unsafe { WTSGetActiveConsoleSessionId() } != session {
            ENDING.store(true, Ordering::Release);
            // Every connection lets go of its keys.
            let until = Instant::now() + Duration::from_secs(2);
            while APPS.load(Ordering::Acquire) > 0 && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(20));
            }
            lid::put_back();
            return 0;
        }
    }
}

static ENDING: AtomicBool = AtomicBool::new(false);

fn accept(session: u32) {
    let name = wire::pipe_name(session);
    let Ok(users) = Access::of(USERS) else {
        return log("no access list; nobody can connect");
    };
    let mut first = true;
    // One that was turned away stays until the next is there: with none, any program could take the name.
    let mut _away = None;
    loop {
        let pipe = match Pipe::listen(&name, &users.attributes, first) {
            Ok(pipe) => pipe,
            Err(error) => {
                log(&format!("the pipe did not open: {error}"));
                std::thread::sleep(Duration::from_secs(2));
                continue;
            }
        };
        first = false;
        _away = None;
        if pipe.wait_for_client().is_err() {
            _away = Some(pipe);
            continue;
        }
        let mut theirs = u32::MAX;
        // SAFETY: a live pipe and a valid out pointer.
        unsafe { GetNamedPipeClientSessionId(pipe.handle(), &mut theirs) };
        if theirs != session || APPS.load(Ordering::Acquire) >= MOST_APPS {
            _away = Some(pipe);
            continue;
        }
        APPS.fetch_add(1, Ordering::AcqRel);
        std::thread::spawn(move || {
            App::new(pipe).serve();
            APPS.fetch_sub(1, Ordering::AcqRel);
        });
    }
}

/// What both threads of one connection share.
struct Shared {
    out: Mutex<Pipe>,
    pipe: Pipe,
    gone: AtomicBool,
    shown: AtomicUsize,
    front: InFront,
    /// This connection opened a device that may: it is told what is in front.
    opened: AtomicBool,
    /// Its phone has proved itself: only then does a picture of Windows' own screens leave this program. Any program of the
    /// person at the computer can connect, and none of them may see those.
    proven: AtomicBool,
    /// Tells that phone what is in front, past the app.
    voice: Mutex<Option<Voice>>,
}

impl Shared {
    fn voice(&self) -> std::sync::MutexGuard<'_, Option<Voice>> {
        self.voice.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn send(&self, frame: &Frame) {
        let sent = self
            .out
            .lock()
            .is_ok_and(|mut out| wire::write(&mut *out, frame).is_ok());
        if !sent {
            self.end();
        }
    }

    fn say(&self, message: Value) {
        self.send(&Frame::Message(message));
    }

    fn end(&self) {
        self.gone.store(true, Ordering::Release);
        self.pipe.stop();
    }
}

struct App {
    shared: Arc<Shared>,
    pipe: Pipe,
    device: String,
    waiting: Option<Waiting>,
    link: Option<Link>,
    desk: Option<WindowsDesktop>,
    held: HashSet<(bool, i32)>,
    second: (Instant, u32),
    awake: bool,
    began: Instant,
}

impl App {
    fn new(pipe: Pipe) -> Self {
        Self {
            shared: Arc::new(Shared {
                out: Mutex::new(pipe.clone()),
                pipe: pipe.clone(),
                gone: AtomicBool::new(false),
                shown: AtomicUsize::new(0),
                front: InFront::new(),
                opened: AtomicBool::new(false),
                proven: AtomicBool::new(false),
                voice: Mutex::new(None),
            }),
            pipe,
            device: String::new(),
            waiting: None,
            link: None,
            desk: None,
            held: HashSet::new(),
            second: (Instant::now(), 0),
            awake: false,
            began: Instant::now(),
        }
    }

    fn serve(mut self) {
        let watcher = Arc::clone(&self.shared);
        let watching = std::thread::spawn(move || watch(&watcher));
        // On its own: the other one waits while an app does not read what it is sent.
        let looker = Arc::clone(&self.shared);
        let looking = std::thread::spawn(move || look(&looker));
        let mut seat = Seat::new(&self.shared.front);
        while !self.shared.gone.load(Ordering::Acquire) {
            let Ok(message) = wire::read_message(&mut self.pipe) else {
                break;
            };
            self.heed(&message, &mut seat);
        }
        self.let_go(&mut seat);
        self.stay_awake(false);
        self.shared.end();
        let _ = (watching.join(), looking.join());
    }

    fn heed(&mut self, message: &Value, seat: &mut Seat) {
        if let Some(input) = message.get("input") {
            if let Err(error) = self.press(input, seat) {
                log(&format!("input refused: {error}"));
            }
        } else if let Some(body) = message.get("peer") {
            if let Err(error) = self.shake_hands(body) {
                log(&format!("the phone's proof was refused: {error}"));
                self.shared.say(json!({ "on": false }));
            }
        } else if let Some(device) = message.get("open").and_then(Value::as_str) {
            self.let_go(seat);
            self.waiting = None;
            self.unlink();
            self.device = device.to_string();
            let allowed = store::phone(device).is_some();
            self.shared.opened.store(allowed, Ordering::Release);
            if let Ok(mut open) = OPEN.lock() {
                open.retain(|(_, other)| {
                    other.strong_count() > 0 && !other.ptr_eq(&Arc::downgrade(&self.shared))
                });
                open.push((self.device.clone(), Arc::downgrade(&self.shared)));
            }
            self.shared.say(json!({ "allowed": allowed }));
        } else if let Some(number) = message.get("screen").and_then(Value::as_u64) {
            self.let_go(seat);
            self.shared
                .shown
                .store(number.min(64) as usize, Ordering::Release);
            // What could not be let go just now is tried again, and that needs the desk it was pressed on.
            match &self.desk {
                Some(desk) if !self.held.is_empty() => {
                    desk.show(self.shared.shown.load(Ordering::Acquire))
                }
                _ => self.desk = None,
            }
        } else if message.get("release").is_some() {
            self.let_go(seat);
        } else if let Some(on) = message.get("awake").and_then(Value::as_bool) {
            self.stay_awake(on);
        } else if let Some(device) = message.get("forget").and_then(Value::as_str) {
            store::forget(device);
            // Every connection lets go of its keys as it ends.
            end_all(device);
            if !store::anyone() {
                self.remove(seat);
            }
        } else if message.get("remove").is_some() {
            self.remove(seat);
        }
    }

    fn unlink(&mut self) {
        self.link = None;
        *self.shared.voice() = None;
        self.shared.proven.store(false, Ordering::Release);
    }

    fn remove(&mut self, seat: &mut Seat) {
        self.let_go(seat);
        self.unlink();
        log("full control was turned off");
        setup::remove();
    }

    fn shake_hands(&mut self, body: &Value) -> Result<(), String> {
        let answer = match body.get("k").and_then(Value::as_str) {
            Some("h1") => {
                let phone = store::phone(&self.device).ok_or("not a device that may")?;
                let own = store::own().ok_or("no key of our own")?;
                let (answer, waiting) = link::answer(body, &phone, &own, &Ephemeral::generate()?)?;
                self.waiting = Some(waiting);
                answer
            }
            Some("fin") => {
                let waiting = self.waiting.take().ok_or("nothing was asked")?;
                let (link, voice, on) = waiting.finish(body)?;
                self.link = Some(link);
                *self.shared.voice() = Some(voice);
                self.began = Instant::now();
                on
            }
            _ => return Err("an unknown step".into()),
        };
        let on = answer["k"] == "on";
        self.shared.say(json!({ "peer": answer }));
        if on {
            // After the phone's own `on`, or it could not read what it is told next.
            self.shared.proven.store(true, Ordering::Release);
            self.shared.say(json!({ "on": true }));
        }
        Ok(())
    }

    fn too_many(&mut self) -> bool {
        if self.second.0.elapsed() >= Duration::from_secs(1) {
            self.second = (Instant::now(), 0);
        }
        self.second.1 += 1;
        self.second.1 > MOST_A_SECOND
    }

    fn press(&mut self, input: &Value, seat: &mut Seat) -> Result<(), String> {
        let number = input.get("sealed").and_then(Value::as_u64).unwrap_or(0);
        let sealed = input.get("ct").and_then(Value::as_str).unwrap_or_default();
        let now = self.began.elapsed().as_millis() as i64;
        let link = self.link.as_mut().ok_or("no link")?;
        let input = link.open(number, sealed, now)?;
        let seen = input.front;
        let mut packet =
            crate::device_links::packet::NetworkPacket::new("desklink.mousepad.request");
        packet.body = input.body.into_iter().collect();
        let mut actions = input_actions(&packet)?;
        if input.late || self.too_many() {
            actions.retain(is_release);
        }
        if !seat.follow() || !self.shared.front.may_press(seen) {
            actions.retain(|action| is_release(action) || !is_press(action));
        }
        // On the lock screen's clock a keyboard's letter opens the page with the password; a program's does nothing there,
        // but its arrow does.
        if self.shared.front.is_clock()
            && matches!(actions[..], [PortalInputAction::TypeText { .. }])
        {
            actions = [true, false]
                .map(|pressed| PortalInputAction::Key {
                    keysym: ARROW_UP,
                    pressed,
                })
                .into();
        }
        if actions.is_empty() {
            return Ok(());
        }
        if self.desk.is_none() {
            let desk = WindowsDesktop::open()?;
            desk.show(self.shared.shown.load(Ordering::Acquire));
            self.desk = Some(desk);
        }
        let Some(desk) = &self.desk else {
            return Ok(());
        };
        let (mut done, mut stuck) = (Ok(()), false);
        for action in actions {
            let holds = match action {
                PortalInputAction::Button {
                    evdev_code,
                    pressed,
                } => Some(((false, evdev_code), pressed)),
                PortalInputAction::Key { keysym, pressed } => Some(((true, keysym), pressed)),
                _ => None,
            };
            if let Some((what, true)) = holds {
                self.held.insert(what);
            }
            let result = desk.apply(action);
            match (holds, &result) {
                (Some((what, false)), Ok(_)) => drop(self.held.remove(&what)),
                (Some((_, false)), Err(_)) => stuck = true,
                _ => {}
            }
            done = done.and(result);
        }
        if stuck {
            self.let_go(seat);
        }
        done
    }

    fn let_go(&mut self, seat: &mut Seat) {
        let Some(desk) = &self.desk else { return };
        for _ in 0..RELEASE_TRIES {
            if self.held.is_empty() {
                return;
            }
            // Not while Windows is between two desktops: it takes nothing then.
            if seat.follow() {
                self.held.retain(|&(key, code)| {
                    let action = if key {
                        PortalInputAction::Key {
                            keysym: code,
                            pressed: false,
                        }
                    } else {
                        PortalInputAction::Button {
                            evdev_code: code,
                            pressed: false,
                        }
                    };
                    desk.apply(action).is_err()
                });
            }
            if !self.held.is_empty() {
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }

    fn stay_awake(&mut self, on: bool) {
        if self.awake == on {
            return;
        }
        self.awake = on;
        let Ok(mut awake) = AWAKE.lock() else { return };
        *awake = if on {
            *awake + 1
        } else {
            awake.saturating_sub(1)
        };
        lid::does_nothing(*awake > 0);
    }
}

fn is_release(action: &PortalInputAction) -> bool {
    matches!(
        action,
        PortalInputAction::Button { pressed: false, .. }
            | PortalInputAction::Key { pressed: false, .. }
    )
}

fn is_press(action: &PortalInputAction) -> bool {
    matches!(
        action,
        PortalInputAction::Button { .. }
            | PortalInputAction::Key { .. }
            | PortalInputAction::TypeText { .. }
    )
}

/// Keeps what is known of the desktop in front true, whatever the app does; ends the connection when this program ends.
fn look(shared: &Shared) {
    let mut seat = Seat::new(&shared.front);
    let mut plan_seen = Instant::now();
    while !shared.gone.load(Ordering::Acquire) {
        if ENDING.load(Ordering::Acquire) {
            return shared.end();
        }
        look_at_lock();
        // Another power plan may have come on, with a lid setting of its own.
        if plan_seen.elapsed() >= PLAN_EVERY {
            plan_seen = Instant::now();
            if let Ok(awake) = AWAKE.lock() {
                if *awake > 0 {
                    lid::does_nothing(true);
                }
            }
        }
        if seat.follow() {
            shared.front.looked();
        }
        std::thread::sleep(LOOK_EVERY);
    }
}

/// Tells the app and the phone when one of Windows' own desktops is in front, and sends its picture then: whenever it changed.
fn watch(shared: &Shared) {
    let mut seat = Seat::new(&shared.front);
    let mut told_phone = None;
    let (mut told, mut camera): (Option<bool>, Option<Camera>) = (None, None);
    let mut last = Vec::new();
    while !shared.gone.load(Ordering::Acquire) {
        std::thread::sleep(PICTURE_EVERY);
        // One that only keeps the lid open, or turns something off, reads nothing.
        if !shared.opened.load(Ordering::Acquire) || !seat.follow() {
            continue;
        }
        let secure = seat.secure();
        if told != Some(secure) {
            told = Some(secure);
            shared.say(json!({ "secure": secure }));
            (camera, last) = (None, Vec::new());
        }
        if !shared.proven.load(Ordering::Acquire) {
            (told_phone, camera, last) = (None, None, Vec::new());
            continue;
        }
        let front = shared.front.now();
        if told_phone != Some(front) {
            let word = shared
                .voice()
                .as_mut()
                .map(|voice| voice.front(front.0, front.1));
            if let Some(Ok(word)) = word {
                told_phone = Some(front);
                shared.say(json!({ "peer": word }));
            }
        }
        if !secure {
            continue;
        }
        let all = screens();
        let Some(area) = all
            .get(shared.shown.load(Ordering::Acquire))
            .or(all.first())
            .map(|screen| screen.area)
        else {
            continue;
        };
        if camera.as_ref().is_none_or(|camera| !camera.shows(&area)) {
            (camera, last) = (Camera::of(area), Vec::new());
        }
        let Some(camera) = &mut camera else { continue };
        if camera.take(&mut last) == Some(true) {
            let (width, height) = camera.size();
            let frame = Frame::Picture {
                width,
                height,
                pixels: std::mem::take(&mut last),
            };
            shared.send(&frame);
            if let Frame::Picture { pixels, .. } = frame {
                last = pixels;
            }
        }
    }
}
