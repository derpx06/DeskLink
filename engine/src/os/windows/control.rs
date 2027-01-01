//! Full control (docs/FULL-CONTROL.md): the app's side of the pipe to the helper that reaches administrator windows,
//! permission prompts and the lock screen. The app only carries what phone and helper say to each other, and shows the
//! helper's pictures while one of Windows' own screens is in front.

use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use base64::Engine;
use serde_json::{json, Map, Value};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED};
use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use super::registry;
use crate::device_links::config::files::config_dir;
use crate::device_links::packet::{NetworkPacket, PACKET_TYPE_CONTROL};
use crate::device_links::webrtc::desktop_session::tell_peer;
use crate::platform::FullControl;

#[path = "../../../../control/src/pipe.rs"]
mod pipe;
#[path = "../../../../control/src/wire.rs"]
mod wire;

use pipe::Pipe;
use wire::Frame;

const ROOT: &str = r"SOFTWARE\DeskLink\Control";
const DEVICES: &str = r"SOFTWARE\DeskLink\Control\devices";
/// Devices the helper must still be told to forget, one to a line: it is not always there to be told.
const OWED: &str = "control-forget.txt";
const PROGRAM: &str = "desklink-control.exe";
/// How long a share waits for the helper to say which screen is in front.
const ANSWER_WAIT: Duration = Duration::from_millis(1_500);
const AGAIN_AFTER: Duration = Duration::from_secs(1);
/// A still picture is sent on this often, as the ordinary capture does: without it the share would look dead.
const STILL_EVERY: Duration = Duration::from_millis(200);

#[derive(Clone)]
struct Picture {
    width: u32,
    height: u32,
    pixels: Arc<Vec<u8>>,
    number: u64,
}

#[derive(Default)]
struct State {
    pipe: Option<Pipe>,
    /// Phone and helper have proved themselves to each other.
    linked: bool,
    /// One of Windows' own screens is in front; `None` while the helper is not there.
    secure: Option<bool>,
    picture: Option<Picture>,
    screen: usize,
    /// The phone was told that it may; it is told again when the helper comes back.
    greeted: bool,
}

/// One share to one device, as the helper has it.
struct Line {
    device: String,
    /// Shares that use it: a new one can begin before the last has ended.
    shares: AtomicUsize,
    state: Mutex<State>,
    news: Condvar,
    writing: Mutex<()>,
    over: AtomicBool,
}

fn lines() -> &'static Mutex<HashMap<String, Arc<Line>>> {
    static LINES: OnceLock<Mutex<HashMap<String, Arc<Line>>>> = OnceLock::new();
    LINES.get_or_init(Default::default)
}

fn line(device: &str) -> Option<Arc<Line>> {
    lines().lock().ok()?.get(device).cloned()
}

fn connect() -> std::io::Result<Pipe> {
    let mut session = 0;
    // SAFETY: a valid out pointer.
    unsafe {
        windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId(
            std::process::id(),
            &mut session,
        )
    };
    Pipe::connect(&wire::pipe_name(session))
}

fn to_phone(device: &str, body: Map<String, Value>) {
    let mut packet = NetworkPacket::new(PACKET_TYPE_CONTROL);
    for (key, value) in body {
        packet.set(&key, value);
    }
    crate::device_links::desk_features::send(device, &packet);
}

fn tell_phone(device: &str, step: &str) {
    to_phone(device, Map::from_iter([("k".to_string(), json!(step))]));
}

/// What the device is told when the helper left its input out (`refused`). A reason of a later helper says nothing here.
fn why_refused(reason: &str) -> Option<&'static str> {
    Some(match reason {
        "late" => "The connection was slow, so your click or key reached the computer too late and was left out. Try again.",
        "many" => "Too much input came at once, so some of it was left out. Try again.",
        "changed" => "The screen on your computer had just changed, so your click or key was left out. Look at it, then try again.",
        "windows" => "Windows did not take your click or key. Try again.",
        _ => return None,
    })
}

impl Line {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn say(&self, message: Value) -> Result<(), String> {
        let pipe = self.state().pipe.clone();
        let mut pipe = pipe.ok_or("DeskLink's helper on this computer is not there")?;
        let _one = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        wire::write(&mut pipe, &Frame::Message(message)).map_err(|error| error.to_string())
    }

    /// Keeps a connection to the helper for as long as the share lasts.
    fn run(self: Arc<Self>) {
        while !self.over.load(Ordering::Acquire) {
            match connect() {
                Ok(pipe) => self.listen(pipe),
                Err(_) => std::thread::sleep(AGAIN_AFTER),
            }
        }
    }

    fn listen(&self, mut pipe: Pipe) {
        let (screen, greeted) = {
            let mut state = self.state();
            state.pipe = Some(pipe.clone());
            (state.screen, state.greeted)
        };
        let _ = self.say(json!({ "open": self.device }));
        let _ = self.say(json!({ "screen": screen }));
        if greeted {
            tell_phone(&self.device, "ready");
        }
        while !self.over.load(Ordering::Acquire) {
            match wire::read(&mut pipe) {
                Ok(Frame::Message(message)) => self.heard(message),
                Ok(Frame::Picture {
                    width,
                    height,
                    pixels,
                }) => {
                    let mut state = self.state();
                    let number = state.picture.as_ref().map_or(1, |last| last.number + 1);
                    state.picture = Some(Picture {
                        width,
                        height,
                        pixels: Arc::new(pixels),
                        number,
                    });
                }
                Err(_) => break,
            }
            self.news.notify_all();
        }
        let was_linked = {
            let mut state = self.state();
            (state.pipe, state.secure, state.picture) = (None, None, None);
            std::mem::take(&mut state.linked)
        };
        self.news.notify_all();
        if self.over.load(Ordering::Acquire) {
            return;
        }
        if was_linked {
            tell_phone(&self.device, "off");
        }
        // Also when the helper hung up at once, as it does when too many are connected.
        std::thread::sleep(AGAIN_AFTER);
    }

    fn heard(&self, message: Value) {
        if let Some(Value::Object(body)) = message.get("peer") {
            to_phone(&self.device, body.clone());
        } else if let Some(on) = message.get("on").and_then(Value::as_bool) {
            self.state().linked = on;
            if !on {
                tell_phone(&self.device, "off");
            }
        } else if let Some(secure) = message.get("secure").and_then(Value::as_bool) {
            let mut state = self.state();
            state.secure = Some(secure);
            if !secure {
                state.picture = None;
            }
        } else if message.get("picture") == Some(&Value::Bool(false)) {
            // Shown on, an old picture would pass for what is there: without one the share says that it stopped.
            self.state().picture = None;
        } else if let Some(reason) = message.get("refused").and_then(Value::as_str) {
            if let Some(why) = why_refused(reason) {
                tell_peer(&self.device, why);
            }
        }
    }

    /// Waits until the helper said which screen is in front.
    fn answers(&self) -> bool {
        let until = Instant::now() + ANSWER_WAIT;
        let mut state = self.state();
        while state.secure.is_none() {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            state = self
                .news
                .wait_timeout(state, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        true
    }
}

pub(super) struct Helper;

impl FullControl for Helper {
    fn allowed(&self, device: &str) -> bool {
        let Some(kept) = registry::machine_text(DEVICES, device) else {
            return false;
        };
        if owed().contains(device) {
            return false;
        }
        // Another phone under the same id, or the same one paired anew: it was not this one that was allowed.
        certificate(device).is_some_and(|now| now == kept)
    }

    fn begin(&self, device: &str) -> bool {
        if !self.allowed(device) {
            return false;
        }
        // Counted before the wait below: the share ends it whether or not the helper answers.
        let line = {
            let Ok(mut all) = lines().lock() else {
                return false;
            };
            let line = match all.get(device) {
                Some(line) => Arc::clone(line),
                None => {
                    let line = Arc::new(Line {
                        device: device.to_string(),
                        shares: AtomicUsize::new(0),
                        state: Mutex::default(),
                        news: Condvar::new(),
                        writing: Mutex::new(()),
                        over: AtomicBool::new(false),
                    });
                    all.insert(device.to_string(), Arc::clone(&line));
                    let running = Arc::clone(&line);
                    let _ = std::thread::Builder::new()
                        .name("desklink-control".into())
                        .spawn(move || running.run());
                    line
                }
            };
            line.shares.fetch_add(1, Ordering::AcqRel);
            line
        };
        line.answers()
    }

    fn greet(&self, device: &str) {
        let Some(line) = line(device) else { return };
        let there = {
            let mut state = line.state();
            state.greeted = true;
            state.pipe.is_some()
        };
        if there {
            tell_phone(device, "ready");
        }
    }

    fn end(&self, device: &str) {
        let last = lines().lock().ok().and_then(|mut all| {
            let line = all.get(device)?;
            if line.shares.fetch_sub(1, Ordering::AcqRel) > 1 {
                return None;
            }
            all.remove(device)
        });
        if let Some(line) = last {
            line.close();
        }
    }

    fn linked(&self, device: &str) -> bool {
        line(device).is_some_and(|line| line.state().linked)
    }

    fn heed(&self, device: &str, body: &Map<String, Value>) {
        if let Some(line) = line(device) {
            let _ = line.say(json!({ "peer": body }));
        }
    }

    fn sealed(&self, device: &str, number: i64, sealed: &str) -> Result<(), String> {
        line(device)
            .ok_or("DeskLink's helper on this computer is not there")?
            .say(json!({ "input": { "sealed": number, "ct": sealed } }))
    }

    fn let_go(&self, device: &str) {
        if let Some(line) = line(device) {
            let _ = line.say(json!({ "release": true }));
        }
    }

    fn show_screen(&self, device: &str, number: usize) {
        if let Some(line) = line(device) {
            line.state().screen = number;
            let _ = line.say(json!({ "screen": number }));
        }
    }

    fn secure(&self, device: &str) -> Option<bool> {
        line(device)?.state().secure
    }

    fn forget(&self, device: &str) {
        if registry::machine_text(DEVICES, device).is_none() {
            return;
        }
        // From here on it may not (`allowed`), whenever the helper hears of it.
        owe(|owed| owed.insert(device.to_string()));
        tell_owed();
    }
}

impl Line {
    fn close(&self) {
        self.over.store(true, Ordering::Release);
        let pipe = self.state().pipe.take();
        if let Some(pipe) = pipe {
            pipe.stop();
        }
        self.news.notify_all();
    }
}

fn owed() -> std::sync::MutexGuard<'static, BTreeSet<String>> {
    static LIST: OnceLock<Mutex<BTreeSet<String>>> = OnceLock::new();
    LIST.get_or_init(|| {
        let kept = std::fs::read_to_string(config_dir().join(OWED)).unwrap_or_default();
        Mutex::new(kept.lines().map(str::to_string).collect())
    })
    .lock()
    .unwrap_or_else(PoisonError::into_inner)
}

fn owe(change: impl FnOnce(&mut BTreeSet<String>) -> bool) {
    let mut owed = owed();
    if !change(&mut owed) {
        return;
    }
    let path = config_dir().join(OWED);
    let written = if owed.is_empty() {
        std::fs::remove_file(path)
    } else {
        std::fs::write(
            path,
            owed.iter().map(|id| format!("{id}\n")).collect::<String>(),
        )
    };
    if let Err(error) = written {
        eprintln!("[DeskLink] The devices full control must forget were not written down: {error}");
    }
}

/// The device an administrator is being asked about: what it was owed waits for the answer.
static ASKING: Mutex<Option<String>> = Mutex::new(None);

struct Asking;

impl Asking {
    fn about(device: &str) -> Self {
        *ASKING.lock().unwrap_or_else(PoisonError::into_inner) = Some(device.to_string());
        Self
    }
}

/// Whether an administrator's answer about this device is being waited for.
pub(crate) fn asking(device: &str) -> bool {
    ASKING
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_deref()
        == Some(device)
}

impl Drop for Asking {
    fn drop(&mut self) {
        *ASKING.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

/// Tells the helper what it must forget, until it has: at once, and at each start for what was left.
pub(crate) fn tell_owed() {
    static TELLING: AtomicBool = AtomicBool::new(false);
    if owed().is_empty() || TELLING.swap(true, Ordering::AcqRel) {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("desklink-control-forget".into())
        .spawn(|| {
            let mut pause = Duration::from_millis(200);
            loop {
                let left: Vec<String> = owed().iter().cloned().collect();
                for device in &left {
                    if ASKING
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .as_ref()
                        == Some(device)
                    {
                        continue;
                    }
                    if registry::machine_text(DEVICES, device).is_none() {
                        owe(|owed| owed.remove(device));
                    } else if let Ok(mut pipe) = connect() {
                        let _ =
                            wire::write(&mut pipe, &Frame::Message(json!({ "forget": device })));
                        // Closed at once, the pipe would take the words with it.
                        for _ in 0..20 {
                            if registry::machine_text(DEVICES, device).is_none() {
                                break;
                            }
                            std::thread::sleep(Duration::from_millis(100));
                        }
                    }
                }
                if owed().is_empty() {
                    break;
                }
                std::thread::sleep(pause);
                pause = (pause * 2).min(Duration::from_secs(30));
            }
            TELLING.store(false, Ordering::Release);
            // Owed since the last look: whoever added it saw this still running.
            if !owed().is_empty() {
                tell_owed();
            }
        });
}

/// The certificate `device` is paired with now, as the helper keeps it: DER in base64.
fn certificate(device: &str) -> Option<String> {
    let pem = crate::device_links::config::certificate_on_disk(device)?;
    let der = openssl::x509::X509::from_pem(pem.as_bytes())
        .ok()?
        .to_der()
        .ok()?;
    Some(base64::engine::general_purpose::STANDARD.encode(der))
}

/// Turns full control on or off for `device`; `done` gets what went wrong, if anything did, or `None`.
pub(crate) fn turn(
    device: &str,
    name: &str,
    on: bool,
    changed: impl Fn(Option<String>) + Send + 'static,
) {
    let (device, name) = (device.to_string(), name.to_string());
    let _ = std::thread::Builder::new()
        .name("desklink-control-on".into())
        .spawn(move || {
            let result = if on {
                turn_on(&device, &name, || changed(None))
            } else {
                turn_off(&device)
            };
            changed(result.err());
        });
}

fn turn_off(device: &str) -> Result<(), String> {
    Helper.forget(device);
    let until = Instant::now() + Duration::from_secs(3);
    while registry::machine_text(DEVICES, device).is_some() {
        if Instant::now() > until {
            return Err(
                "Full control is off. DeskLink's helper did not answer, and is told as soon as it does. If you see this again, restart the computer.".into(),
            );
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

fn turn_on(device: &str, name: &str, waiting: impl FnOnce()) -> Result<(), String> {
    let given = certificate(device).ok_or("Pair this device again first.")?;
    // Turned off before and the helper not told yet: it stays off unless this ends with a yes, and is not told meanwhile.
    // One question at a time.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    let asking = Asking::about(device);
    waiting();
    let program = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join(PROGRAM)))
        .filter(|program| program.is_file())
        .ok_or("A part of DeskLink is missing. Install DeskLink again.")?;
    // Into one argument between quotes: nothing in it may end them.
    let plain: String = name
        .chars()
        .filter(|c| !matches!(c, '"' | '\\') && !c.is_control())
        .take(60)
        .collect();
    let words = HSTRING::from(format!("on {device} \"{plain}\" {given}"));
    let program = HSTRING::from(program.as_path());
    let mut asked = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(program.as_ptr()),
        lpParameters: PCWSTR(words.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    let mut ended = 0;
    // SAFETY: the texts outlive the call, and the process handle is closed once.
    unsafe {
        if let Err(error) = ShellExecuteExW(&mut asked) {
            return match error.code() == ERROR_CANCELLED.to_hresult() {
                true => Err("Full control stays off: Windows was not given permission.".into()),
                false => Err(error.message()),
            };
        }
        WaitForSingleObject(asked.hProcess, INFINITE);
        let _ = GetExitCodeProcess(asked.hProcess, &mut ended);
        let _ = CloseHandle(asked.hProcess);
    }
    match ended {
        0 if certificate(device).as_ref() == Some(&given) => {
            owe(|owed| owed.remove(device));
            Ok(())
        }
        // Unpaired while the question was open: the yes was for a device that is gone.
        0 => {
            drop(asking);
            Helper.forget(device);
            Ok(())
        }
        // The program itself has shown what went wrong (2), or the person said no there (1).
        1 | 2 => Ok(()),
        code => Err(format!(
            "DeskLink's helper stopped unexpectedly (code {code}). Try again."
        )),
    }
}

/// While it lives, closing the lid does nothing. Only with full control on, for only the helper may change that.
pub(super) struct LidOpen(Arc<(Mutex<bool>, Condvar)>);

pub(super) fn lid_open() -> LidOpen {
    let over = Arc::new((Mutex::new(false), Condvar::new()));
    let seen = Arc::clone(&over);
    let _ = std::thread::Builder::new()
        .name("desklink-lid".into())
        .spawn(move || {
            let mut held: Option<Pipe> = None;
            loop {
                // Asked again and again: the helper may have been started anew, or turned on only now.
                let there = held.as_mut().is_some_and(|pipe| {
                    wire::write(pipe, &Frame::Message(json!({ "awake": true }))).is_ok()
                });
                if !there {
                    held = connect().ok().filter(|pipe| {
                        let mut pipe = pipe.clone();
                        wire::write(&mut pipe, &Frame::Message(json!({ "awake": true }))).is_ok()
                    });
                }
                let over = seen.0.lock().unwrap_or_else(PoisonError::into_inner);
                let (over, _) = seen
                    .1
                    .wait_timeout_while(over, Duration::from_secs(5), |over| !*over)
                    .unwrap_or_else(PoisonError::into_inner);
                if *over {
                    break;
                }
            }
        });
    LidOpen(over)
}

impl Drop for LidOpen {
    fn drop(&mut self) {
        *self.0 .0.lock().unwrap_or_else(PoisonError::into_inner) = true;
        self.0 .1.notify_all();
    }
}

/// Its id among the needs in the state.
pub(crate) const NEED: &str = "control-helper";

/// An update of DeskLink cannot replace the helper: that takes an administrator's yes.
pub(crate) fn need() -> Option<Value> {
    let asking = ASKING
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_some();
    (outdated() && !asking).then(|| {
        json!({
            "id": NEED,
            "on_phone": false,
            "title": "Full control needs an update",
            "detail": "The part of DeskLink that does it is from an earlier version. An administrator approves the new one.",
            "button": "Update",
        })
    })
}

/// Signed in through Remote Desktop: the helper serves only who sits at this computer.
pub(crate) fn remote() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_REMOTESESSION};
    // SAFETY: a plain query.
    unsafe { GetSystemMetrics(SM_REMOTESESSION) != 0 }
}

/// Whether the helper on this computer is of an earlier DeskLink.
pub(crate) fn outdated() -> bool {
    registry::machine_text(ROOT, "version").is_some_and(|theirs| theirs != wire::HELPER)
}

struct Bytes(Arc<Vec<u8>>);

impl AsRef<[u8]> for Bytes {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

struct Feeding(Arc<AtomicBool>);

impl Drop for Feeding {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

/// The helper's pictures as a source for the encoder, and what keeps them coming.
pub(super) fn pictures(
    device: &str,
) -> Result<(gst::Element, Box<dyn std::any::Any + Send>), String> {
    let line = line(device).ok_or("DeskLink's helper on this computer is not there")?;
    let source = gst::ElementFactory::make("appsrc")
        .property("is-live", true)
        .property("do-timestamp", true)
        .property("max-buffers", 2u64)
        .property_from_str("leaky-type", "downstream")
        .property_from_str("format", "time")
        .build()
        .map_err(|error| format!("DeskLink screen capture needs GStreamer appsrc: {error}"))?;
    let over = Arc::new(AtomicBool::new(false));
    let (seen, into) = (Arc::clone(&over), source.clone());
    std::thread::Builder::new()
        .name("desklink-secure-screen".into())
        .spawn(move || feed(&line, &into, &seen))
        .map_err(|error| error.to_string())?;
    Ok((source, Box::new(Feeding(over))))
}

fn feed(line: &Line, into: &gst::Element, over: &AtomicBool) {
    use gst::prelude::*;
    let (mut size, mut sent, mut at) = ((0, 0), 0, Instant::now());
    while !over.load(Ordering::Acquire) {
        let picture = {
            let state = line.state();
            let fresh =
                |state: &State| state.picture.as_ref().is_some_and(|new| new.number != sent);
            let state = if fresh(&state) {
                state
            } else {
                line.news
                    .wait_timeout(state, STILL_EVERY)
                    .unwrap_or_else(PoisonError::into_inner)
                    .0
            };
            state.picture.clone()
        };
        let Some(picture) = picture else { continue };
        if picture.number == sent && at.elapsed() < STILL_EVERY {
            continue;
        }
        if size != (picture.width, picture.height) {
            size = (picture.width, picture.height);
            let caps = gst::Caps::builder("video/x-raw")
                .field("format", "BGRx")
                .field("width", picture.width as i32)
                .field("height", picture.height as i32)
                .field("framerate", gst::Fraction::new(0, 1))
                .build();
            into.set_property("caps", &caps);
        }
        (sent, at) = (picture.number, Instant::now());
        let buffer = gst::Buffer::from_slice(Bytes(picture.pixels));
        let _ = into.emit_by_name::<gst::FlowReturn>("push-buffer", &[&buffer]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_line() -> Line {
        Line {
            device: "somebody".into(),
            shares: AtomicUsize::new(1),
            state: Mutex::default(),
            news: Condvar::new(),
            writing: Mutex::new(()),
            over: AtomicBool::new(false),
        }
    }

    #[test]
    fn a_helper_that_cannot_see_ends_the_old_picture() {
        let line = a_line();
        line.heard(json!({ "secure": true }));
        line.state().picture = Some(Picture {
            width: 1,
            height: 1,
            pixels: Arc::new(vec![0; 4]),
            number: 1,
        });
        // What a later helper may say changes nothing.
        line.heard(json!({ "something": "new" }));
        assert!(line.state().picture.is_some());
        line.heard(json!({ "picture": false }));
        assert!(line.state().picture.is_none());
        assert_eq!(line.state().secure, Some(true));
    }

    #[test]
    fn each_reason_the_helper_gives_has_words() {
        let helper = include_str!("../../../../control/src/os/helper.rs");
        for reason in ["late", "many", "changed", "windows"] {
            assert!(helper.contains(&format!("\"{reason}\"")), "{reason}");
            assert!(why_refused(reason).is_some(), "{reason}");
        }
        assert!(why_refused("damaged").is_none());
    }

    #[test]
    fn the_lid_is_let_go_at_once() {
        let lid = lid_open();
        let kept = Arc::downgrade(&lid.0);
        std::thread::sleep(Duration::from_millis(100));
        drop(lid);
        let until = Instant::now() + Duration::from_secs(3);
        while kept.strong_count() > 0 {
            assert!(Instant::now() < until, "the thread still waits");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}
