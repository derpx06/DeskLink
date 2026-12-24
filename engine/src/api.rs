//! The C interface a native window (Windows' C#, later a Mac's Swift) uses. Five functions; everything else is JSON.
//!
//! The window *calls* by name (`{"call": "command", "with": {"SendPing": "<device>"}}`) and the engine *says* things to
//! it: `{"state": …}` whenever what is shown has changed, `{"event": …}`, `{"error": …}`, `{"finished": …}` once each.
//! `docs/ENGINE-API.md` lists them. A new call is one line in [`answer`].

use std::ffi::{c_char, CString};
use std::sync::{Mutex, OnceLock};

use gtk::glib;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::device_links::daemon::{self, DaemonCommand, DaemonHandle};
use crate::device_links::asks::{self, Answered};
use crate::device_links::{config, connection_log, dnd, glide, pairing_qr, pty, transfer_log, vault, webrtc};

/// Raised when a call or a message changes shape, so a window never talks to an engine it does not fit.
const VERSION: u32 = 1;

/// Takes UTF-8 JSON, valid only during the call. It comes on the engine's own thread and must return at once.
type Say = extern "C" fn(text: *const u8, length: usize);

struct Engine {
    daemon: DaemonHandle,
    say: Say,
    main: glib::MainLoop,
    /// The state as last said.
    said: Mutex<String>,
}

static ENGINE: OnceLock<Engine> = OnceLock::new();

#[no_mangle]
pub extern "C" fn desklink_version() -> u32 {
    VERSION
}

/// Starts the engine once per process. False: it could not start, and `say` has had the reason.
#[no_mangle]
pub extern "C" fn desklink_start(say: Say) -> bool {
    crate::guard("start", false, || match start(say) {
        Ok(()) => true,
        Err(reason) => {
            tell(say, &json!({ "error": reason }));
            false
        }
    })
}

/// Answers one call: `{"ok": …}` or `{"error": "…"}`. Free the answer with [`desklink_free`].
///
/// # Safety
/// `text` points to `length` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn desklink_call(text: *const u8, length: usize) -> *mut c_char {
    let reply = crate::guard("call", json!({ "error": "DeskLink could not do that" }), || {
        // SAFETY: the caller's promise.
        let text = unsafe { std::slice::from_raw_parts(text, length) };
        match serde_json::from_slice::<Call>(text).map_err(|error| error.to_string()).and_then(answer) {
            Ok(value) => json!({ "ok": value }),
            Err(reason) => json!({ "error": reason }),
        }
    });
    // JSON never holds a NUL.
    CString::new(reply.to_string()).unwrap_or_default().into_raw()
}

/// # Safety
/// `text` came from [`desklink_call`] and is freed once.
#[no_mangle]
pub unsafe extern "C" fn desklink_free(text: *mut c_char) {
    if !text.is_null() {
        // SAFETY: the caller's promise.
        drop(unsafe { CString::from_raw(text) });
    }
}

/// Puts back what DeskLink changed (Do Not Disturb, the pointer, shared screens) and saves. Call it before the process
/// ends; the shared terminals live on in their own process.
#[no_mangle]
pub extern "C" fn desklink_stop() {
    let Some(engine) = ENGINE.get() else { return };
    // Each on its own: one that fails must not cost the next.
    crate::guard("stop: do not disturb", (), dnd::quit_main);
    crate::guard("stop: log", (), connection_log::note_quit);
    crate::guard("stop: glide", (), glide::shutdown);
    crate::guard("stop: screens", (), webrtc::coordinator::stop_all_for_quit);
    crate::guard("stop: notes", (), vault::flush);
    engine.daemon.send(DaemonCommand::Stop);
    engine.main.quit();
}

/// The console program (`desklink-terminal`): `--terminal-host` keeps the shared terminals, `--attach-terminal <id>`
/// shows one, `--check` prints what works on this computer. -1: none of these.
#[no_mangle]
pub extern "C" fn desklink_console() -> i32 {
    let args: Vec<String> = std::env::args_os().map(|arg| arg.to_string_lossy().into_owned()).collect();
    crate::guard("console", 1, || {
        if args.get(1).is_some_and(|arg| arg == "--terminal-host") {
            return pty::hostd::run(args.get(2).is_some_and(|arg| arg == "--foreground"));
        }
        if let Some((id, embedded)) = pty::desk::attach_args(&args) {
            return pty::desk::run_client(id, embedded);
        }
        if args.get(1).is_some_and(|arg| arg == "--check") {
            return i32::from(crate::platform::run_check_cli());
        }
        -1
    })
}

fn tell(say: Say, message: &Value) {
    let text = message.to_string();
    say(text.as_ptr(), text.len());
}

fn start(say: Say) -> Result<(), String> {
    if ENGINE.get().is_some() {
        return Err("DeskLink is already running".into());
    }
    gst::init().map_err(|error| format!("DeskLink's sound and picture parts could not start: {error}"))?;
    let main = glib::MainLoop::new(None, false);
    let engine = Engine {
        daemon: DaemonHandle::start(crate::platform::Platform::current()),
        say,
        main: main.clone(),
        said: Mutex::default(),
    };
    if ENGINE.set(engine).is_err() {
        return Err("DeskLink is already running".into());
    }
    daemon::state::set_ui_wake(look);
    webrtc::screen::on_publish(|device| {
        if let Some(engine) = ENGINE.get() {
            tell(engine.say, &json!({ "picture": device }));
        }
    });
    crate::platform::start();
    crate::platform::Platform::current().pty.start_server();
    // What GTK's main thread is to the Linux window: timers, wake-ups and the regular look.
    spawn("desklink-main", move || {
        crate::ticker::every_tick(|| {
            crate::guard("look", (), look);
            glib::ControlFlow::Continue
        });
        dnd::init();
        main.run();
    })?;
    spawn("desklink-housekeeping", || {
        connection_log::prune();
        crate::device_links::gallery::trim();
        transfer_log::prune();
    })
}

fn spawn(name: &str, body: impl FnOnce() + Send + 'static) -> Result<(), String> {
    std::thread::Builder::new()
        .name(name.into())
        .spawn(move || crate::guard("thread", (), body))
        .map(drop)
        .map_err(|error| format!("DeskLink could not start: {error}"))
}

/// Says what is new since the last look.
fn look() {
    let Some(Engine { daemon, say, said, .. }) = ENGINE.get() else { return };
    let state = state(daemon).to_string();
    let mut last = said.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if *last != state {
        let message = format!("{{\"state\":{state}}}");
        say(message.as_ptr(), message.len());
        *last = state;
    }
    drop(last);
    for error in daemon.drain_errors() {
        tell(*say, &json!({ "error": error }));
    }
    for event in daemon.drain_events() {
        tell(*say, &json!({ "event": event }));
    }
    for finished in daemon.take_finished_transfers() {
        tell(*say, &json!({ "finished": finished }));
    }
}

fn state(daemon: &DaemonHandle) -> Value {
    let mut settings = json!(config::app_settings());
    // The window needs to know there is a password, never its hash.
    if let Some(password) = settings.get_mut("session_password") {
        *password = json!(!password.is_null());
    }
    let devices = daemon.devices();
    let waiting: Vec<Value> = asks::incoming()
        .iter()
        .filter_map(|ask| {
            let from = devices.iter().find(|device| device.id == ask.device)?;
            Some(json!({ "device": ask.device, "key": ask.key, "words": asks::prompt(&from.name, ask.key)? }))
        })
        .collect();
    json!({
        "phones": match daemon.paired_phones() {
            daemon::handle::PairedPhones::Pending => "loading",
            daemon::handle::PairedPhones::Known => "known",
            daemon::handle::PairedPhones::Unknown => "unknown",
        },
        "devices": devices,
        "transfers": daemon.transfer_rows(),
        "pairing_code": pairing_qr::current_uri(),
        "asks": waiting,
        "settings": settings,
    })
}

#[derive(Deserialize)]
struct Call {
    call: String,
    #[serde(default)]
    with: Value,
}

/// Reads a call's `with`.
fn with<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, String> {
    serde_json::from_value(value).map_err(|error| error.to_string())
}

fn answer(call: Call) -> Result<Value, String> {
    let engine = ENGINE.get().ok_or("DeskLink is not running yet")?;
    match call.call.as_str() {
        "command" => engine.daemon.send(with(call.with)?),
        "look" => look(),
        "visible" => {
            daemon::set_ui_visible(with(call.with)?);
            glib::MainContext::default().invoke(crate::ticker::nudge_all);
        }
        "qr" => {
            let (side, dark) = pairing_qr::modules(&with::<String>(call.with)?)?;
            let dark: String = dark.iter().map(|&dark| if dark { '1' } else { '0' }).collect();
            return Ok(json!({ "side": side, "dark": dark }));
        }
        "this_computer" => {
            return Ok(json!({ "name": glide::desk_name(), "version": crate::config::VERSION }));
        }
        "downloads" => return Ok(json!(transfer_log::downloads_dir())),
        // The person pressed Allow or Not now on one of `asks`. The answer is a word to show, if any.
        "answer_ask" => {
            let (device, key, allow): (String, String, bool) = with(call.with)?;
            match asks::answer(&engine.daemon, &device, &key, allow) {
                Answered::Locked => return Err("Unlock this computer to allow that".into()),
                Answered::Expired => return Err("That request has expired".into()),
                Answered::Done(words) => return Ok(json!(words)),
                // No system dialog follows: this click is the grant, until DeskLink ends.
                Answered::Control => {
                    config::set_remote_desktop_token(&device, Some(webrtc::desktop_session::DESK_APPROVAL))
                }
            }
        }
        // The swap chain that shows a device's screen, as a number; none while there is no picture.
        "picture" => {
            let device: String = with(call.with)?;
            let stream = webrtc::screen::stream_for(&device);
            return Ok(json!(stream.and_then(|stream| webrtc::desk_screen::picture_of(stream.sink()?))));
        }
        "picture_size" => {
            let (device, width, height): (String, u32, u32) = with(call.with)?;
            if let Some(sink) = webrtc::screen::stream_for(&device).as_ref().and_then(|stream| stream.sink()) {
                webrtc::desk_screen::resize_picture(sink, width, height);
            }
        }
        other => return Err(format!("no such call: {other}")),
    }
    Ok(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_links::daemon::DaemonEvent;

    /// The words the window sends are the engine's own command names: a renamed command fails here, not in a window.
    #[test]
    fn a_command_reads_from_the_words_the_window_sends() {
        let read = |text: &str| serde_json::from_str::<DaemonCommand>(text);
        assert!(matches!(read(r#""StartQrPairing""#), Ok(DaemonCommand::StartQrPairing)));
        assert!(matches!(read(r#"{"SendPing":"p"}"#), Ok(DaemonCommand::SendPing(id)) if id == "p"));
        assert!(matches!(
            read(r#"{"SendFile":["p","C:\\x\\é.txt"]}"#),
            Ok(DaemonCommand::SendFile(_, path)) if path.ends_with(r"C:\x\é.txt")
        ));
        assert!(matches!(read(r#"{"SetGlide":["p","right"]}"#), Ok(DaemonCommand::SetGlide(_, Some(_)))));
        assert!(matches!(read(r#"{"DialAddress":["p","192.168.1.20"]}"#), Ok(DaemonCommand::DialAddress(..))));
        // The same words a person sees for a bad address.
        assert!(read(r#"{"DialAddress":["p","a b"]}"#).unwrap_err().to_string().contains("no spaces"));
        assert!(read(r#"{"FormatDisk":"C"}"#).is_err());
    }

    #[test]
    fn an_event_says_its_name_and_what_it_carries() {
        let event = DaemonEvent::CallRefused { message: "Busy".into() };
        assert_eq!(json!({ "event": event }).to_string(), r#"{"event":{"CallRefused":{"message":"Busy"}}}"#);
    }

    /// Nothing a window sends may bring the process down.
    #[test]
    fn a_bad_call_is_answered_not_fatal() {
        for text in [&b""[..], b"{", b"[]", b"\xff\xfe", br#"{"call":"nope"}"#, br#"{"call":"command","with":7}"#] {
            // SAFETY: a real slice; the answer is read, then freed once.
            unsafe {
                let answer = desklink_call(text.as_ptr(), text.len());
                let said = std::ffi::CStr::from_ptr(answer).to_str().unwrap().to_owned();
                desklink_free(answer);
                assert!(said.starts_with(r#"{"error":"#), "{said}");
            }
        }
    }
}
