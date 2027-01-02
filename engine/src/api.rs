//! The C interface a native window (Windows' C#, a Mac's Swift) uses. Six functions; everything else is JSON.
//!
//! The window *calls* by name (`{"call": "command", "with": {"SendPing": "<device>"}}`) and the engine *says* things to
//! it: `{"state": …}` whenever what is shown has changed, `{"error": {"words", "lasting"}}` and more, once each.
//! `docs/ENGINE-API.md` lists them. A new call is one arm in [`answer`] and one row there.

use std::collections::HashMap;
use std::ffi::{c_char, CString};
use std::sync::{mpsc, Mutex, OnceLock};

use gtk::glib;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::device_links::daemon::{self, DaemonCommand, DaemonHandle};
use crate::device_links::device::DeviceView;
use crate::device_links::{
    config, connection_log, dnd, glide, pairing_qr, pty, transfer_log, vault, webrtc,
};
use crate::present;
use crate::state::{act, state};
use crate::viewer::{self, Viewer};
use crate::{
    bucket, clips, files, find, look, messages, notes, notices, people, settings, terminals,
};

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
            tell(
                say,
                &json!({ "error": { "words": reason, "lasting": true } }),
            );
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
    let reply = crate::guard(
        "call",
        json!({ "error": "DeskLink could not do that" }),
        || {
            // SAFETY: the caller's promise.
            let text = unsafe { std::slice::from_raw_parts(text, length) };
            match serde_json::from_slice::<Call>(text)
                .map_err(|error| error.to_string())
                .and_then(answer)
            {
                Ok(value) => json!({ "ok": value }),
                Err(reason) => json!({ "error": reason }),
            }
        },
    );
    // JSON never holds a NUL.
    CString::new(reply.to_string())
        .unwrap_or_default()
        .into_raw()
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
    crate::guard("stop: terminals", (), terminals::let_go);
    engine.daemon.send(DaemonCommand::Stop);
    engine.main.quit();
}

/// The console program (`desklink-terminal`): `--terminal-host` keeps the shared terminals, `--attach-terminal <id>`
/// shows one, `--check` prints what works on this computer; `--installed` and `--leave` are the installer's. -1: none of these.
#[no_mangle]
pub extern "C" fn desklink_console() -> i32 {
    let args: Vec<String> = std::env::args_os()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    crate::guard("console", 1, || {
        if args.get(1).is_some_and(|arg| arg == "--terminal-host") {
            return pty::hostd::run(args.get(2).is_some_and(|arg| arg == "--foreground"));
        }
        if let Some((id, embedded)) = pty::desk::attach_args(&args) {
            return pty::desk::run_client(id, embedded);
        }
        if args.get(1).is_some_and(|arg| arg == "--check") {
            #[cfg(not(target_os = "linux"))]
            crate::os::use_own_parts();
            return i32::from(crate::platform::run_check_cli());
        }
        // The installer's (windows/DeskLink.iss).
        #[cfg(windows)]
        match args.get(1).map(String::as_str) {
            Some("--installed") => return crate::os::setup::installed(),
            Some("--leave") => {
                crate::os::setup::leave();
                return 0;
            }
            _ => {}
        }
        -1
    })
}

/// Turns full control on or off. Windows asks an administrator first: the answer comes when the person has given it.
#[cfg(windows)]
fn full_control(engine: &Engine, device: &str, on: bool) -> Result<Value, String> {
    let name = (engine.daemon.devices().into_iter())
        .find(|known| known.id == device)
        .map(|known| known.name)
        .ok_or("This device is not paired any more")?;
    let say = engine.say;
    crate::os::control::turn(device, &name, on, move |wrong| {
        if let Some(words) = wrong {
            tell(
                say,
                &json!({ "error": { "words": words, "lasting": false } }),
            );
        }
        // Not in the state, so nothing in it changes: said again, and the switch shows how it ended.
        if let Some(engine) = ENGINE.get() {
            (engine
                .said
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()))
            .clear();
        }
        look();
    });
    Ok(Value::Null)
}

fn tell(say: Say, message: &Value) {
    let text = message.to_string();
    say(text.as_ptr(), text.len());
}

fn start(say: Say) -> Result<(), String> {
    if ENGINE.get().is_some() {
        return Err("DeskLink is already running".into());
    }
    crate::crash::install_crash_reporter();
    #[cfg(not(target_os = "linux"))]
    crate::os::use_own_parts();
    #[cfg(windows)]
    crate::os::jump_list::keep();
    gst::init()
        .map_err(|error| format!("DeskLink's sound and picture parts could not start: {error}"))?;
    let main = glib::MainLoop::new(None, false);
    let begin = main_thread(main.clone())?;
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
    #[cfg(windows)]
    {
        crate::os::control::tell_owed();
        crate::os::explorer::serve(move |device, files| {
            if let Some(engine) = ENGINE.get() {
                crate::sending::send(&engine.daemon, device, files, move |message| {
                    tell(say, &message)
                });
            }
        });
    }
    let _ = begin.send(());
    crate::update::start();
    spawn("desklink-housekeeping", || {
        connection_log::prune();
        crate::device_links::gallery::trim();
        transfer_log::prune();
    })
}

/// What GTK's main thread is to the Linux window: timers, wake-ups and the regular look, from the word given on the
/// answer on. The loop is this thread's before anything else starts. A loop without an owner is run for a moment by
/// whichever thread has something for it, and timers set just then fail: the window would never hear of anything.
fn main_thread(main: glib::MainLoop) -> Result<mpsc::Sender<()>, String> {
    let (owned, is_owned) = mpsc::channel();
    let (begin, begins) = mpsc::channel();
    spawn("desklink-main", move || {
        let context = glib::MainContext::default();
        let Ok(_owner) = context.acquire() else {
            return;
        };
        let _ = owned.send(());
        if begins.recv().is_err() {
            return;
        }
        crate::ticker::every_tick(|| {
            crate::guard("look", (), look);
            crate::guard("messages", (), || {
                if let Some(Engine { daemon, say, .. }) = ENGINE.get() {
                    messages::regular(daemon, &|message| tell(*say, &message));
                    crate::sending::follow(daemon);
                }
            });
            crate::guard("health", false, report_health);
            glib::ControlFlow::Continue
        });
        glib::timeout_add_seconds_local(60, || {
            crate::guard("trash", (), empty_trash);
            glib::ControlFlow::Continue
        });
        daemon::signs::watch(&crate::platform::Platform::current(), |command| {
            if let Some(engine) = ENGINE.get() {
                engine.daemon.send(command);
            }
        });
        dnd::init();
        main.run();
    })?;
    is_owned
        .recv()
        .map_err(|_| "DeskLink could not start: its main loop is taken".to_string())?;
    Ok(begin)
}

/// A finished system check may change what works here: the devices hear it. Whether they were told.
fn report_health() -> bool {
    use crate::device_links::permissions::health::{publish_ui, UiFacts};
    let changed = publish_ui(UiFacts {
        extension_off: false, // GNOME's alone
        probes: crate::platform::generation(),
    });
    if changed {
        crate::device_links::desk_features::push_settings();
    }
    changed
}

pub(crate) fn spawn(name: &str, body: impl FnOnce() + Send + 'static) -> Result<(), String> {
    std::thread::Builder::new()
        .name(name.into())
        .spawn(move || crate::guard("thread", (), body))
        .map(drop)
        .map_err(|error| format!("DeskLink could not start: {error}"))
}

/// Notes in the trash past their days go, with no window open too.
fn empty_trash() {
    if crate::device_links::notes::available() {
        crate::device_links::notes::purge_expired(crate::present::notes::now_secs() * 1000);
    }
}

/// Says what is new since the last look.
fn look() {
    let Some(Engine {
        daemon, say, said, ..
    }) = ENGINE.get()
    else {
        return;
    };
    // Held while it is put together: of two looks at once, the older one must not have the last word.
    let mut last = said.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let state = state(daemon).to_string();
    if *last != state {
        let message = format!("{{\"state\":{state}}}");
        say(message.as_ptr(), message.len());
        *last = state;
    }
    drop(last);
    for error in daemon.drain_errors() {
        let (words, lasting) = present::friendly_error(&error);
        debug_log!("[Error] {error}");
        tell(
            *say,
            &json!({ "error": { "words": words, "lasting": lasting } }),
        );
    }
    let say_it = |message: Value| tell(*say, &message);
    messages::fresh(&daemon.devices(), &say_it);
    // What an add to the Bucket left out (too big, too deep, full).
    while let Some(words) = crate::device_links::folders::take_report() {
        tell(*say, &json!({ "say": words }));
    }
    for event in daemon.drain_events() {
        messages::event(&event, &say_it);
    }
    for finished in daemon.take_finished_transfers() {
        messages::finished(daemon, &finished, &say_it);
    }
}

/// The open windows on devices' screens, by device.
fn viewers() -> std::sync::MutexGuard<'static, HashMap<String, Viewer>> {
    static OPEN: OnceLock<Mutex<HashMap<String, Viewer>>> = OnceLock::new();
    OPEN.get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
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
    // How DeskLink looks is asked for before the window is shown, and that is before the engine starts.
    match call.call.as_str() {
        "appearance" => return Ok(look::now()),
        "set_appearance" => return look::change(with(call.with)?),
        _ => {}
    }
    let engine = ENGINE.get().ok_or("DeskLink is not running yet")?;
    match call.call.as_str() {
        "command" => engine.daemon.send(with(call.with)?),
        // The same, pressed by a person on a device: what is said meanwhile.
        "quick" => {
            let (device, command): (String, DaemonCommand) = with(call.with)?;
            let name = (engine.daemon.devices().into_iter())
                .find(|view| view.id == device)
                .map(|view| view.name);
            let said = name.and_then(|name| present::sent_words(&command, &name));
            engine.daemon.send(command);
            return Ok(json!({ "say": said }));
        }
        "hand_off" => return find::hand_off(&engine.daemon, with(call.with)?),
        // "Find anything" (`find`): opened with the device the window is about, asked, one chosen by its number, left.
        "find_open" => find::open(
            &engine.daemon,
            with::<Option<String>>(call.with)?.as_deref(),
        ),
        "find" => return Ok(find::search(&with::<String>(call.with)?)),
        "find_choose" => {
            let (opening, at) = with(call.with)?;
            return find::choose(&engine.daemon, opening, at);
        }
        "find_close" => find::close(),
        // "Get started": its cards, and one's button, both with the device the window is about.
        "guide" => {
            let device: Option<String> = with(call.with)?;
            return Ok(crate::guide::list(&engine.daemon, device.as_deref()));
        }
        "guide_press" => {
            let (device, card, words): (Option<String>, String, String) = with(call.with)?;
            return crate::guide::press(&engine.daemon, device.as_deref(), &card, &words);
        }
        "link_words" => {
            let (device, typed): (String, String) = with(call.with)?;
            return Ok(find::link_words(&device, &typed));
        }
        "send_link" => {
            let (device, typed): (String, String) = with(call.with)?;
            return find::send_link(&engine.daemon, device, &typed);
        }
        "look" => self::look(),
        "state" => return Ok(state(&engine.daemon)),
        "visible" => {
            let visible = with(call.with)?;
            daemon::set_ui_visible(visible);
            let say = engine.say;
            crate::updates::seen(visible, move |message| tell(say, &message));
            glib::MainContext::default().invoke(crate::ticker::nudge_all);
        }
        // The open window was minimised, or is back: how often to look. It was not closed, so no popup comes with it.
        "watched" => {
            daemon::set_ui_visible(with(call.with)?);
            glib::MainContext::default().invoke(crate::ticker::nudge_all);
        }
        // The window was closed, and DeskLink goes on.
        "closed" => {
            if let Some(message) = present::messages::first_hide(&config::desklink_config_root()) {
                tell(
                    engine.say,
                    &json!({ "tell": present::messages::Tell::Say(message) }),
                );
            }
        }
        "qr" => {
            let (side, dark) = pairing_qr::modules(&with::<String>(call.with)?)?;
            let dark: String = dark
                .iter()
                .map(|&dark| if dark { '1' } else { '0' })
                .collect();
            return Ok(json!({ "side": side, "dark": dark }));
        }
        "this_computer" => {
            return Ok(json!({ "name": glide::desk_name(), "version": crate::config::VERSION }));
        }
        "downloads" => return Ok(json!(transfer_log::downloads_dir())),
        // The person pressed Allow or Not now on one of `asks`. The answer is a word to show, if any.
        "answer_ask" => {
            let (device, key, allow): (String, String, bool) = with(call.with)?;
            return messages::answer_ask(&engine.daemon, &device, &key, allow);
        }
        // A press on one of the messages in `tell`: what it does here, and what is left for the window.
        "press" => return messages::act(&engine.daemon, &with(call.with)?),
        // The fix of one of the needs in the state.
        "fix" => {
            let (device, id): (Option<String>, String) = with(call.with)?;
            #[cfg(windows)]
            if id == crate::os::firewall::NEED {
                let say = engine.say;
                crate::os::firewall::allow(move |words| {
                    tell(
                        say,
                        &json!({ "error": { "words": words, "lasting": false } }),
                    );
                });
                return Ok(Value::Null);
            }
            #[cfg(windows)]
            if id == crate::os::firewall::NEED_SWITCH {
                return Ok(json!({ "open": crate::os::firewall::PAGE }));
            }
            // Allowed anew for one device, the helper is the new one for all of them.
            #[cfg(windows)]
            if id == crate::os::control::NEED {
                let helper = crate::platform::Platform::current().full_control;
                let device = (engine.daemon.devices().into_iter())
                    .find(|device| helper.as_ref().is_some_and(|helper| helper.allowed(&device.id)))
                    .ok_or("Full control is on for no device now. Turn it on again in the device's settings.")?;
                return full_control(engine, &device.id, true);
            }
            #[cfg(windows)]
            if id == crate::os::notices_off::NEED {
                return Ok(json!({ "open": crate::os::notices_off::PAGE }));
            }
            #[cfg(target_os = "macos")]
            if let Some(left) = crate::os::permissions::fix(&id) {
                return Ok(left);
            }
            return act(&engine.daemon, device.as_deref(), &id);
        }
        // The command line of a DeskLink that was started once more.
        #[cfg(windows)]
        "started_with" => {
            let words = crate::os::send_to::words(&with::<String>(call.with)?);
            let say = engine.say;
            let taken =
                crate::sending::asked(&engine.daemon, words, move |message| tell(say, &message));
            return Ok(json!(taken));
        }
        // Files chosen in Finder, for the device the person uses most.
        #[cfg(target_os = "macos")]
        "send_files" => {
            if !config::app_settings().file_manager_send {
                return Err("Sending from Finder is turned off in DeskLink's settings".into());
            }
            let files = with::<Vec<String>>(call.with)?;
            let words = ["--send-files".into(), "--".into()];
            let say = engine.say;
            crate::sending::asked(
                &engine.daemon,
                words
                    .into_iter()
                    .chain(files.into_iter().map(Into::into))
                    .collect(),
                move |message| tell(say, &message),
            );
        }
        // What macOS lets DeskLink do, and what only the window can ask it: whether messages may be shown.
        #[cfg(target_os = "macos")]
        "permissions" => return Ok(crate::os::permissions::list()),
        #[cfg(target_os = "macos")]
        "messages_allowed" => {
            crate::os::permissions::messages_allowed(with(call.with)?);
            look();
        }
        // The update popup: asked for, or closed with ["skip" or "later", the version].
        "show_update" => crate::updates::asked(&|message| tell(engine.say, &message)),
        "update" => {
            let (what, version): (String, String) = with(call.with)?;
            crate::updates::chosen(&what, &version)?;
        }
        "check_update" => {
            let say = engine.say;
            crate::updates::check(move |message| tell(say, &message))?;
        }
        // What moves now, for a page that follows it more closely than the state does.
        "transfers" => return Ok(json!(files::transfers(&engine.daemon))),
        // The settings: [device, what is searched for]; a switch, a press on a row, the device's edge.
        "settings" => {
            let (device, query): (Option<String>, String) = with(call.with)?;
            return Ok(settings::list(&engine.daemon, device.as_deref(), &query));
        }
        "set" => {
            let (device, key, on): (Option<String>, String, bool) = with(call.with)?;
            // Windows asks an administrator first: the answer comes when the person has given it.
            #[cfg(windows)]
            if key == "full_control" {
                return full_control(engine, &device.unwrap_or_default(), on);
            }
            return settings::set(&engine.daemon, &device.unwrap_or_default(), &key, on);
        }
        "press_setting" => {
            let (device, key): (Option<String>, String) = with(call.with)?;
            return settings::press(&engine.daemon, &device.unwrap_or_default(), &key);
        }
        "place" => {
            let (device, edge) = with(call.with)?;
            settings::place(&engine.daemon, device, edge);
        }
        "password_words" => {
            let (first, again): (String, String) = with(call.with)?;
            return Ok(settings::password_words(&first, &again));
        }
        "set_password" => {
            let (first, again): (String, String) = with(call.with)?;
            settings::password(&engine.daemon, first, &again)?;
        }
        "connections" => return Ok(settings::past(&with(call.with)?)),
        "check" => return Ok(settings::check()),
        "about" => return Ok(settings::about(&engine.daemon)),
        "settle_failure" => {
            let (id, again): (String, bool) = with(call.with)?;
            files::settle(&engine.daemon, &id, again);
        }
        "app_icon" => return Ok(json!(notices::icon(&with::<String>(call.with)?))),
        "bucket" => {
            let (device, what): (String, bucket::Do) = with(call.with)?;
            bucket::act(&device, what)?;
        }
        // What came and went: [device, its name, filter]. Looks at every file, so not for the window's thread.
        "files" => {
            let (device, name, filter): (String, String, String) = with(call.with)?;
            return Ok(files::history(&device, &name, &filter));
        }
        // Notes: the list, one note, what is done with it (`notes`).
        "notes" => return Ok(notes::list(&engine.daemon, &with(call.with)?)),
        "note" => return Ok(json!(notes::note(&with::<String>(call.with)?))),
        "note_do" => return notes::act(with(call.with)?),
        "note_reminder" => return Ok(notes::reminder_form(&with::<String>(call.with)?)),
        "note_called" => return Ok(json!(notes::called(&with::<String>(call.with)?))),
        "note_words" => {
            let (title, body): (String, String) = with(call.with)?;
            return Ok(json!(notes::words(&title, &body)));
        }
        // Its text: how it is drawn, what a key does to it. Positions are UTF-16 units.
        "note_look" => return Ok(notes::look(&with::<String>(call.with)?)),
        "note_change" => {
            let (text, from, to, what): (String, usize, usize, notes::Change) = with(call.with)?;
            return Ok(notes::change(&text, from, to, what));
        }
        "note_link" => {
            let (text, from, to): (String, usize, usize) = with(call.with)?;
            return Ok(notes::link(&text, from, to));
        }
        "note_complete" => {
            let (text, caret, note): (String, usize, String) = with(call.with)?;
            return Ok(notes::complete(&text, caret, &note));
        }
        "note_picked" => {
            let (text, from, to): (String, usize, usize) = with(call.with)?;
            return Ok(json!(notes::picked(&text, from, to)));
        }
        // Reads and opens the sealed file, so not for the window's thread.
        "note_picture" => return Ok(json!(notes::picture(&with::<String>(call.with)?))),
        "note_blocks" => return Ok(notes::blocks()),
        "clips" => {
            let device: String = with(call.with)?;
            let devices = engine.daemon.devices();
            return Ok(clips::copied(devices.iter().find(|view| view.id == device)));
        }
        "snippets" => return Ok(clips::snippets()),
        "add_snippet" => crate::device_links::notes::add_snippet(&with::<String>(call.with)?)?,
        "remove_snippet" => {
            crate::device_links::notes::delete_snippet(&with::<String>(call.with)?);
        }
        // The photos a device sent by itself: listed by device, saved by [path, name], removed by path, or all of a device's.
        "photos" => return Ok(crate::gallery::list(&with::<String>(call.with)?)),
        "save_photo" => {
            let (path, name): (std::path::PathBuf, String) = with(call.with)?;
            return crate::gallery::save(&path, &name);
        }
        "remove_photo" => {
            let path: std::path::PathBuf = with(call.with)?;
            if !crate::device_links::gallery::remove(&path) {
                return Err("That picture could not be removed".into());
            }
        }
        "forget_photos" => crate::device_links::gallery::forget(&with::<String>(call.with)?),
        "unlist_file" => {
            let (device, ts, path): (String, u64, String) = with(call.with)?;
            files::unlist(&device, ts, &path);
        }
        // Contacts: [device, what is searched], [device, uid]. A list may be twenty thousand long: not for the window's thread.
        "contacts" => {
            let (device, terms): (String, String) = with(call.with)?;
            let devices = engine.daemon.devices();
            let device =
                (devices.iter().find(|view| view.id == device)).ok_or("That device is gone")?;
            return Ok(people::page(device, &terms));
        }
        "contact" => {
            let (device, uid): (String, String) = with(call.with)?;
            return Ok(json!(people::contact(&device, &uid)));
        }
        "contact_photo" => {
            let (device, uid): (String, String) = with(call.with)?;
            return Ok(json!(people::photo(&device, &uid)));
        }
        #[cfg(debug_assertions)]
        "pretend_contacts" => {
            let (device, cards): (String, Vec<String>) = with(call.with)?;
            people::pretend(&device, &cards);
        }
        // One of the state's `unsaved`: [its key, whether to start fresh, or to try again].
        "mend_unsaved" => {
            use crate::device_links::{contacts, notes};
            let (key, fresh): (String, bool) = with(call.with)?;
            let read = match (key.as_str(), fresh) {
                ("contacts", false) => contacts::retry_blocked(),
                ("contacts", true) => {
                    contacts::start_fresh_blocked();
                    true
                }
                (_, false) => notes::retry_blocked(),
                (_, true) => {
                    notes::start_fresh_blocked();
                    true
                }
            };
            if !read {
                return Err(present::unsaved::STILL.into());
            }
        }
        // Calls. Nothing is placed before the person said yes to what `people::ask` returns.
        "call_press" => {
            let (device, action): (String, String) = with(call.with)?;
            people::press(&engine.daemon, device, &action)?;
        }
        "dial" | "write_to" => {
            let (device, number): (String, String) = with(call.with)?;
            let action = if call.call == "dial" {
                "dial"
            } else {
                "message"
            };
            return Ok(people::ask(
                &engine.daemon,
                &number,
                Some(&device),
                action,
                false,
            ));
        }
        // A telephone link pressed in a browser or another program: which device calls is said in the question.
        "dial_link" => {
            let link: String = with(call.with)?;
            return Ok(people::ask(&engine.daemon, &link, None, "dial", true));
        }
        "dial_typed" => {
            let (device, number): (String, String) = with(call.with)?;
            return Ok(people::dial_typed(&engine.daemon, &device, &number));
        }
        "dial_pad" => {
            let (device, typed): (String, String) = with(call.with)?;
            return Ok(people::dial_pad(&device, &typed));
        }
        "dial_forget" => crate::device_links::dial_recents::clear(&with::<String>(call.with)?),
        // The Terminals page, and what is done there (`terminals::act`). It reads every screen: not for the window's thread.
        "terminals" => return terminals::page(&engine.daemon, &with::<String>(call.with)?),
        name if name.starts_with("terminal_") => {
            return terminals::act(&name["terminal_".len()..], call.with, |id| {
                if let Some(engine) = ENGINE.get() {
                    tell(engine.say, &json!({ "terminal": id }));
                }
            });
        }
        // A window on a device's screen (`viewer`): opened, looked at a few times a second, closed.
        "viewer_open" => {
            let device: String = with(call.with)?;
            let viewer = Viewer::open(&engine.daemon, &device);
            viewers().insert(device, viewer);
        }
        "viewer_close" => {
            if let Some(viewer) = viewers().remove(&with::<String>(call.with)?) {
                viewer.close(&engine.daemon);
            }
        }
        "viewer_look" => {
            let device: String = with(call.with)?;
            let views = engine.daemon.devices();
            let view = views.iter().find(|view| view.id == device);
            let picture =
                webrtc::screen::stream_for(&device).is_some_and(|stream| stream.sink().is_some());
            let mut open = viewers();
            let look = open.get_mut(&device).ok_or("That window is closed")?.look(
                &engine.daemon,
                view,
                picture,
            );
            return Ok(json!({
                "picture": picture,
                "control": look.lease,
                "heading": look.named.heading(),
                "over": look.named.is_final(),
                "words": look.words,
                "notice": look.notice.as_ref().map(|notice| json!({
                    "words": notice.text,
                    "button": notice.button.map(|(label, action)| json!({ "label": label, "action": action })),
                })),
                "ask_again": look.ask_again,
                "screen": viewer::session_phone_screen(&device),
                "phone_keys": !view.is_some_and(|view| view.lacks("unlock.approve")),
                "hearing": webrtc::audio_session::hearing_system(&device),
            }));
        }
        "viewer_ask_again" => {
            if let Some(viewer) = viewers().get_mut(&with::<String>(call.with)?) {
                viewer.ask_again(&engine.daemon);
            }
        }
        "viewer_press" => {
            let (device, action): (String, viewer::Action) = with(call.with)?;
            if let Some(viewer) = viewers().get_mut(&device) {
                viewer.press(&engine.daemon, action);
            }
        }
        // The mouse, in the phone's own pixels; and what is typed.
        "viewer_point" | "viewer_type" => {
            let (device, body): (String, serde_json::Map<String, Value>) = with(call.with)?;
            if let Some(viewer) = viewers().get_mut(&device) {
                if call.call == "viewer_point" {
                    viewer.send(&engine.daemon, body);
                } else {
                    viewer.type_in(
                        &engine.daemon,
                        body,
                        webrtc::screen::stream_for(&device).is_some(),
                    );
                }
            }
        }
        // What shows a device's screen, as a number the window has to release: a swap chain on Windows, a layer on a Mac.
        // None while there is no picture.
        "picture" => {
            let device: String = with(call.with)?;
            let stream = webrtc::screen::stream_for(&device);
            return Ok(json!(stream.and_then(|stream| {
                webrtc::desk_screen::picture_of(stream.sink()?)
            })));
        }
        "picture_size" => {
            let (device, width, height): (String, u32, u32) = with(call.with)?;
            if let Some(sink) = webrtc::screen::stream_for(&device)
                .as_ref()
                .and_then(|stream| stream.sink())
            {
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

    /// A permission given to DeskLink while a device is connected: the new check goes out, once.
    #[test]
    fn a_finished_system_check_is_reported_once() {
        let _held = crate::platform::TEST_REPORT
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        crate::platform::set_report_for_tests(Vec::new());
        assert!(report_health());
        assert!(!report_health(), "nothing changed since");
        crate::platform::clear_report_for_tests();
    }

    /// The words the window sends are the engine's own command names: a renamed command fails here, not in a window.
    #[test]
    fn a_command_reads_from_the_words_the_window_sends() {
        let read = |text: &str| serde_json::from_str::<DaemonCommand>(text);
        assert!(matches!(
            read(r#""StartQrPairing""#),
            Ok(DaemonCommand::StartQrPairing)
        ));
        assert!(
            matches!(read(r#"{"SendPing":"p"}"#), Ok(DaemonCommand::SendPing(id)) if id == "p")
        );
        assert!(matches!(
            read(r#"{"SendFile":["p","C:\\x\\é.txt"]}"#),
            Ok(DaemonCommand::SendFile(_, path)) if path.ends_with(r"C:\x\é.txt")
        ));
        assert!(matches!(
            read(r#"{"SetGlide":["p","right"]}"#),
            Ok(DaemonCommand::SetGlide(_, Some(_)))
        ));
        assert!(matches!(
            read(r#"{"DialAddress":["p","192.168.1.20"]}"#),
            Ok(DaemonCommand::DialAddress(..))
        ));
        // The same words a person sees for a bad address.
        assert!(read(r#"{"DialAddress":["p","a b"]}"#)
            .unwrap_err()
            .to_string()
            .contains("no spaces"));
        assert!(read(r#"{"FormatDisk":"C"}"#).is_err());
    }

    #[test]
    fn an_event_says_its_name_and_what_it_carries() {
        let event = DaemonEvent::CallRefused {
            message: "Busy".into(),
        };
        assert_eq!(
            json!({ "event": event }).to_string(),
            r#"{"event":{"CallRefused":{"message":"Busy"}}}"#
        );
    }

    /// Every call has its row in `docs/ENGINE-API.md`, and every row a call.
    #[test]
    fn every_call_is_in_the_guide() {
        use std::collections::BTreeSet;
        // The arms of a `match` on a call's name: the lines that begin with a quoted name at the arms' own depth.
        fn arms<'a>(source: &'a str, start: &str) -> impl Iterator<Item = &'a str> {
            let body = source.split_once(start).expect("moved").1;
            let body = body.split_once("\n}\n").expect("no end").0;
            (body.lines())
                .filter(|line| line.starts_with("        \""))
                .filter_map(|line| line.split_once("=>"))
                .flat_map(|(names, _)| names.split('"').skip(1).step_by(2))
        }
        let calls: BTreeSet<String> = arms(include_str!("api.rs"), "\nfn answer(")
            .map(String::from)
            .chain(
                arms(include_str!("terminals/mod.rs"), "\npub(crate) fn act(")
                    .map(|name| format!("terminal_{name}")),
            )
            .collect();
        assert!(calls.len() > 90, "{calls:?}");
        let guide = include_str!("../../docs/ENGINE-API.md");
        let rows: BTreeSet<String> = (guide.split_once("\n## The calls").unwrap().1)
            .split("\n## ")
            .next()
            .unwrap()
            .lines()
            .filter_map(|line| line.strip_prefix("| `")?.split_once(" |"))
            .flat_map(|(names, _)| names.split('`').step_by(2))
            .map(String::from)
            .collect();
        assert_eq!(calls, rows);
    }

    /// Nothing a window sends may bring the process down.
    #[test]
    fn a_bad_call_is_answered_not_fatal() {
        for text in [
            &b""[..],
            b"{",
            b"[]",
            b"\xff\xfe",
            br#"{"call":"nope"}"#,
            br#"{"call":"command","with":7}"#,
        ] {
            // SAFETY: a real slice; the answer is read, then freed once.
            unsafe {
                let answer = desklink_call(text.as_ptr(), text.len());
                let said = std::ffi::CStr::from_ptr(answer)
                    .to_str()
                    .unwrap()
                    .to_owned();
                desklink_free(answer);
                assert!(said.starts_with(r#"{"error":"#), "{said}");
            }
        }
    }
}
