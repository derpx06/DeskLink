//! The helper itself: one thread per app that connects, which presses what the phone sealed, and one that watches which
//! desktop is in front and takes pictures of Windows' own.

use std::collections::{HashMap, HashSet};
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
use crate::desktop_session::{input_actions, DesktopSession, PortalInputAction, NO_KEY_TYPES};
use crate::link::{self, Link, Voice, Waiting};
use crate::wire::{self, Frame};

/// The system; and whoever is signed in at this computer, never over the network.
/// Theirs is `pipe::TALK`: with one right more they could make pipes of this name.
const USERS: &str = "D:P(A;;GA;;;SY)(A;;0x0012019b;;;IU)";
/// More than one app per session is a program that means no good: it may not use up the computer.
/// The app needs one for each share and one for the lid.
const MOST_APPS: usize = 16;
const LOOK_EVERY: Duration = Duration::from_millis(40);
/// The lock screen and permission prompts: 30 looks a second. Only a changed picture is sent.
const PICTURE_EVERY: Duration = Duration::from_millis(33);
/// A screen on which nothing has changed for `STILL_AFTER`, and nobody pressed anything, is looked at only this often.
const STILL_EVERY: Duration = Duration::from_millis(200);
const STILL_AFTER: Duration = Duration::from_secs(1);
/// No picture could be taken for this long: the app is told, and shows the last one no longer.
const BLIND_AFTER: Duration = Duration::from_secs(1);
/// How often a key that Windows would not let go of is tried again, 50 ms apart.
const RELEASE_TRIES: usize = 6;
/// And when nobody is left to ask for it again: two seconds, as long as `run` waits.
const LAST_TRIES: usize = 40;
/// The app is told, and the log, only this often of input that did nothing, for each reason.
const REFUSED_EVERY: Duration = Duration::from_secs(60);
const MOST_A_SECOND: u32 = 1_000;

static APPS: AtomicUsize = AtomicUsize::new(0);
/// Connections that keep this computer awake.
static AWAKE: Mutex<usize> = Mutex::new(0);
/// Which device each connection has open (none: an empty one). Forgetting a device ends its connections, whoever asked.
static OPEN: Mutex<Vec<(String, Weak<Shared>)>> = Mutex::new(Vec::new());

/// The X keysyms, as the phone's keys are translated to.
const ARROW_UP: i32 = 0xff52;
/// Shift, Ctrl, Alt and the Windows key.
const MODIFIERS: [i32; 4] = [0xffe1, 0xffe3, 0xffe9, 0xffeb];

/// Ends every connection: this program is about to.
fn end_everyone() {
    if let Ok(open) = OPEN.lock() {
        for shared in open.iter().filter_map(|(_, shared)| shared.upgrade()) {
            shared.end();
        }
    }
}

fn end_all(device: &str) {
    if device.is_empty() {
        return;
    }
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
            end_everyone();
            // Every connection lets go of its keys.
            let until = Instant::now() + Duration::from_millis(2_200);
            while APPS.load(Ordering::Acquire) > 0 && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(20));
            }
            lid::put_back();
            return 0;
        }
        // Another power plan may have come on, with a lid setting of its own.
        if let Ok(awake) = AWAKE.lock() {
            if *awake > 0 {
                lid::does_nothing(true);
            }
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
    /// The app said something: what is in front may be about to change.
    stirred: AtomicBool,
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
    /// Why input did nothing, and when that was last said.
    refused: HashMap<&'static str, Instant>,
    /// The threads that look at the desktop in front, once a device that may has opened this connection.
    looking: Vec<std::thread::JoinHandle<()>>,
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
                stirred: AtomicBool::new(false),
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
            refused: HashMap::new(),
            looking: Vec::new(),
            awake: false,
            began: Instant::now(),
        }
    }

    fn serve(mut self) {
        self.known_as(String::new());
        // Asked after that: `run` ends whoever is known, and may have done so already.
        if ENDING.load(Ordering::Acquire) {
            return;
        }
        let mut seat = Seat::new(&self.shared.front);
        while !self.shared.gone.load(Ordering::Acquire) {
            let Ok(message) = wire::read_message(&mut self.pipe) else {
                break;
            };
            self.heed(&message, &mut seat);
        }
        self.let_go(&mut seat, LAST_TRIES);
        // While this thread is still where the keys were pressed.
        self.desk = None;
        self.stay_awake(false);
        self.shared.end();
        for thread in self.looking {
            let _ = thread.join();
        }
    }

    /// Writes down which device this connection is for.
    fn known_as(&mut self, device: String) {
        self.device = device;
        if let Ok(mut open) = OPEN.lock() {
            let us = Arc::downgrade(&self.shared);
            open.retain(|(_, other)| other.strong_count() > 0 && !other.ptr_eq(&us));
            open.push((self.device.clone(), us));
        }
    }

    fn look_around(&mut self) {
        if !self.looking.is_empty() {
            return;
        }
        // Each on its own: `watch` waits while an app does not read what it is sent.
        for work in [watch, look] {
            let shared = Arc::clone(&self.shared);
            self.looking.push(std::thread::spawn(move || work(&shared)));
        }
    }

    /// Input that did nothing: the log says so, and the app, which tells the phone. Never what it was.
    fn refuse(&mut self, reason: &'static str, detail: &str) {
        if !is_due(&mut self.refused, reason, Instant::now()) {
            return;
        }
        log(&format!("input refused ({reason}): {detail}"));
        // Only the phone's own input gets an answer: `DAMAGED` was sealed by nobody we know.
        if reason != DAMAGED {
            self.shared.say(json!({ "refused": reason }));
        }
    }

    fn heed(&mut self, message: &Value, seat: &mut Seat) {
        self.shared.stirred.store(true, Ordering::Release);
        if let Some(input) = message.get("input") {
            if let Err(error) = self.press(input, seat) {
                self.refuse(DAMAGED, &error);
            }
        } else if let Some(body) = message.get("peer") {
            if let Err(error) = self.shake_hands(body) {
                log(&format!("the phone's proof was refused: {error}"));
                self.shared.say(json!({ "on": false }));
            }
        } else if let Some(device) = message.get("open").and_then(Value::as_str) {
            self.let_go(seat, RELEASE_TRIES);
            self.waiting = None;
            self.unlink();
            let allowed = store::phone(device).is_some();
            self.shared.opened.store(allowed, Ordering::Release);
            self.known_as(device.to_string());
            if allowed {
                self.look_around();
            }
            self.shared.say(json!({ "allowed": allowed }));
        } else if let Some(number) = message.get("screen").and_then(Value::as_u64) {
            self.let_go(seat, RELEASE_TRIES);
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
            self.let_go(seat, RELEASE_TRIES);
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
        self.let_go(seat, RELEASE_TRIES);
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

    /// An error: it was not the phone's. What did nothing for another reason is `refuse`d here.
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
        // Only a press that is left out is worth a word.
        let presses = |actions: &[PortalInputAction]| {
            actions
                .iter()
                .any(|action| is_press(action) && !is_release(action))
        };
        let many = self.too_many();
        if input.late || many {
            if presses(&actions) {
                self.refuse(if many { "many" } else { "late" }, "left out");
            }
            actions.retain(is_release);
        }
        if !seat.follow() || !self.shared.front.may_press(seen) {
            if presses(&actions) {
                self.refuse("changed", "another screen has just come to the front");
            }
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
            let desk = match WindowsDesktop::open() {
                Ok(desk) => desk,
                Err(error) => {
                    self.refuse("windows", &error);
                    return Ok(());
                }
            };
            desk.show(self.shared.shown.load(Ordering::Acquire));
            self.desk = Some(desk);
        }
        let Some(desk) = &self.desk else {
            return Ok(());
        };
        let (mut failed, mut stuck) = (None, false);
        for action in actions {
            let holds = match action {
                PortalInputAction::Button {
                    evdev_code,
                    pressed,
                } => Some(((false, evdev_code), pressed)),
                PortalInputAction::Key { keysym, pressed } => Some(((true, keysym), pressed)),
                _ => None,
            };
            let typed = matches!(action, PortalInputAction::TypeText { .. });
            if let Some((what, true)) = holds {
                self.held.insert(what);
            }
            let result = desk.apply(action);
            match (holds, &result) {
                (Some((what, false)), Ok(_)) => drop(self.held.remove(&what)),
                (Some((_, false)), Err(_)) => stuck = true,
                // A shortcut cut short: what it held may still be down. One that is not, or that the person at the
                // computer holds, is left alone (`input.rs` knows what we pressed).
                (None, Err(_)) if typed => {
                    self.held.extend(MODIFIERS.map(|keysym| (true, keysym)));
                    stuck = true;
                }
                _ => {}
            }
            failed = failed.or(result.err());
        }
        if let Some(error) = failed {
            // That one names the key.
            let nameless = error.starts_with(NO_KEY_TYPES);
            self.refuse("windows", if nameless { NO_KEY_TYPES } else { &error });
        }
        if stuck {
            self.let_go(seat, RELEASE_TRIES);
        }
        Ok(())
    }

    fn let_go(&mut self, seat: &mut Seat, tries: usize) {
        let Some(desk) = &self.desk else { return };
        for _ in 0..tries {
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

/// Input that no phone we know has sealed, or that came twice.
const DAMAGED: &str = "damaged";

/// Whether `reason` was not said within the last `REFUSED_EVERY`; it is from now on.
fn is_due(said: &mut HashMap<&'static str, Instant>, reason: &'static str, now: Instant) -> bool {
    if said
        .get(reason)
        .is_some_and(|at| now.saturating_duration_since(*at) < REFUSED_EVERY)
    {
        return false;
    }
    said.insert(reason, now);
    true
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

/// Keeps what is known of the desktop in front true, whatever the app does.
fn look(shared: &Shared) {
    let mut seat = Seat::new(&shared.front);
    while !shared.gone.load(Ordering::Acquire) {
        look_at_lock();
        if seat.follow() {
            shared.front.looked();
        }
        std::thread::sleep(LOOK_EVERY);
    }
}

/// How often the camera looks: often while things happen, seldom at a screen that stands still.
struct Pace {
    lively: Instant,
    looked: Option<Instant>,
}

impl Pace {
    fn new(now: Instant) -> Self {
        Self {
            lively: now,
            looked: None,
        }
    }

    fn is_due(&mut self, now: Instant) -> bool {
        let still = now.saturating_duration_since(self.lively) >= STILL_AFTER;
        if still
            && (self.looked)
                .is_some_and(|looked| now.saturating_duration_since(looked) < STILL_EVERY)
        {
            return false;
        }
        self.looked = Some(now);
        true
    }
}

/// Tells the app and the phone when one of Windows' own desktops is in front, and sends its picture then: whenever it changed.
fn watch(shared: &Shared) {
    let mut seat = Seat::new(&shared.front);
    let mut told_phone = None;
    let (mut told, mut camera): (Option<bool>, Option<Camera>) = (None, None);
    let mut last = Vec::new();
    let mut pace = Pace::new(Instant::now());
    // Since when no picture could be taken, and whether the app knows.
    let mut blind: Option<(Instant, bool)> = None;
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
            (camera, last, blind) = (None, Vec::new(), None);
            pace = Pace::new(Instant::now());
        }
        if !shared.proven.load(Ordering::Acquire) {
            (told_phone, camera, last, blind) = (None, None, Vec::new(), None);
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
        let now = Instant::now();
        if shared.stirred.swap(false, Ordering::AcqRel) {
            pace.lively = now;
        }
        if !pace.is_due(now) {
            continue;
        }
        let all = screens();
        let area = all
            .get(shared.shown.load(Ordering::Acquire))
            .or(all.first())
            .map(|screen| screen.area);
        if let Some(area) = area {
            if camera.as_ref().is_none_or(|camera| !camera.shows(&area)) {
                (camera, last) = (Camera::of(area), Vec::new());
            }
        }
        let taken = area
            .and(camera.as_mut())
            .and_then(|camera| camera.take(&mut last));
        let Some(changed) = taken else {
            let (since, told) = blind.get_or_insert((now, false));
            if now.saturating_duration_since(*since) >= BLIND_AFTER {
                if !*told {
                    log("no picture can be taken of the screen in front");
                    shared.say(json!({ "picture": false }));
                }
                // Anew: the graphics driver may have been started again.
                (camera, last, blind) = (None, Vec::new(), Some((now, true)));
            }
            continue;
        };
        blind = None;
        if let (true, Some(camera)) = (changed, &camera) {
            pace.lively = now;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_reason_is_said_once_a_minute() {
        let (mut said, now) = (HashMap::new(), Instant::now());
        assert!(is_due(&mut said, "late", now));
        assert!(!is_due(&mut said, "late", now + Duration::from_secs(59)));
        assert!(is_due(&mut said, "many", now));
        assert!(is_due(&mut said, "late", now + REFUSED_EVERY));
    }

    #[test]
    fn a_still_screen_is_looked_at_less_often_until_something_happens() {
        let began = Instant::now();
        let mut pace = Pace::new(began);
        let looks = |pace: &mut Pace, from: u64, to: u64| {
            (from..to)
                .step_by(33)
                .filter(|at| pace.is_due(began + Duration::from_millis(*at)))
                .count()
        };
        assert_eq!(looks(&mut pace, 0, 990), 30);
        assert!(looks(&mut pace, 1_000, 3_000) <= 11);
        pace.lively = began + Duration::from_secs(3);
        assert_eq!(looks(&mut pace, 3_000, 3_990), 30);
    }
}
