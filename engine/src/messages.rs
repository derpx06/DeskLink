//! What DeskLink says outside its window (`present::messages`), for a window to show as the system's own notifications,
//! and what a press on one does. `{"tell": …}` is always shown; `{"aside": …}` only when no window of DeskLink is in
//! front, which shows it itself; `{"ring": …}` is a call, to be heard.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Instant;

use serde::Deserialize;
use serde_json::{json, Value};

use crate::device_links::asks::{self, Answered};
use crate::device_links::daemon::{self, DaemonCommand, DaemonEvent, DaemonHandle};
use crate::device_links::device::{DeviceNotification, DeviceStatus, DeviceView};
use crate::device_links::permissions::Key;
use crate::device_links::webrtc::capture::{join_wifi, Wifi};
use crate::device_links::webrtc::transfer_board;
use crate::device_links::{config, fix_ask, folders, glide, transfer_log, walk_away};
use crate::people;
use crate::present::messages::questions::{self, Question};
use crate::present::messages::{self, announce, calls, watch, Arg, Message, Tell};
use crate::present::needs::{self, Fix, Need, PhoneFacts, PRIVACY_PAGE};
use crate::present::progress;

/// What was said so far.
#[derive(Default)]
struct Told {
    watch: watch::Watch,
    announced: announce::Tracker,
    ringing: calls::Ringing,
    /// Pairing requests: the code each was said with.
    pairing: HashMap<String, Option<String>>,
}

fn told() -> MutexGuard<'static, Told> {
    static TOLD: OnceLock<Mutex<Told>> = OnceLock::new();
    TOLD.get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

fn locked() -> bool {
    crate::platform::Platform::current().lock.locked() == Some(true)
}

/// Once a second: what is going on (`Watch`), and what cannot wait for a wake-up to be noticed.
pub(crate) fn regular(daemon: &DaemonHandle, say: &dyn Fn(Value)) {
    let around = watch::Around {
        // The icon by the clock is always there.
        sessions_shown: true,
        online: daemon::signs::online(),
    };
    let tells = told().watch.look(&daemon.devices(), &around);
    for tell in tells {
        say(json!({ "tell": tell }));
    }
    let (ended, _) = progress::look();
    for sync in ended.iter().filter(|sync| progress::announced(sync)) {
        let name = daemon
            .devices()
            .into_iter()
            .find(|device| device.id == sync.device)
            .map_or_else(|| "your device".to_string(), |device| device.name);
        say(json!({ "aside": Tell::Say(messages::bucket_synced(sync, &name)) }));
    }
    for arrived in crate::device_links::gallery::take_arrived() {
        let name = messages::name_of(&daemon.devices(), &arrived.device_id, "your device");
        say(json!({ "aside": Tell::Say(messages::gallery_arrived(&arrived.device_id, &name)) }));
    }
    for due in crate::present::notes::take_due() {
        say(json!({ "tell": Tell::Say(messages::reminder(&due)) }));
    }
}

/// At every look: what the devices themselves bring.
pub(crate) fn fresh(devices: &[DeviceView], say: &dyn Fn(Value)) {
    let mut told = told();
    pairing(&mut told.pairing, devices, say);
    let settings = config::app_settings();
    let new = told.announced.pass(
        devices,
        &|id| settings.shows_notifications(id),
        false,
        Instant::now(),
    );
    let locked = !new.is_empty() && locked();
    for (device, notification) in new {
        say(json!({ "aside": Tell::Say(with_answers(device, notification, locked)) }));
    }
    for id in told.announced.take_withdrawn() {
        say(json!({ "tell": Tell::Unsay(messages::mirrored_id_of(&id)) }));
    }
    let (rings, over) = told.ringing.look(devices);
    for id in over {
        say(json!({ "tell": Tell::Unsay(id) }));
    }
    for words in people::ended(devices) {
        say(json!({ "say": words }));
    }
    for ring in rings {
        let how = if ring.first && settings.ring_on_computer {
            "ring"
        } else {
            "tell"
        };
        say(json!({ how: Tell::Say(ring.message) }));
    }
}

fn pairing(
    told: &mut HashMap<String, Option<String>>,
    devices: &[DeviceView],
    say: &dyn Fn(Value),
) {
    let asking: Vec<&DeviceView> = devices
        .iter()
        .filter(|device| matches!(device.status, DeviceStatus::PairRequestedByPeer))
        .collect();
    told.retain(|id, _| {
        let on = asking.iter().any(|device| device.id == *id);
        if !on {
            say(json!({ "tell": Tell::Unsay(messages::pair_request_id(id)) }));
        }
        on
    });
    for device in asking {
        // A new code is a new request.
        if told.get(&device.id) != Some(&device.verification_key) {
            told.insert(device.id.clone(), device.verification_key.clone());
            say(json!({ "aside": Tell::Say(messages::pair_request(device)) }));
        }
    }
}

/// A phone's notification with what its app offers: a line to answer in, and its own buttons.
fn with_answers(device: &DeviceView, notification: &DeviceNotification, locked: bool) -> Message {
    let mut message = messages::mirrored(device, notification, locked);
    let hidden = locked && !config::app_settings().caller_on_lock_screen;
    if hidden {
        return message;
    }
    if let Some(reply) = &notification.request_reply_id {
        message = message.answers("notification-reply", [(&device.id).into(), reply.into()]);
    }
    notification
        .actions
        .iter()
        .take(3)
        .fold(message, |message, action| {
            message.button(
                action,
                "notification-action",
                [
                    (&device.id).into(),
                    (&notification.id).into(),
                    action.into(),
                ],
            )
        })
}

fn ask(question: Question, say: &dyn Fn(Value)) {
    say(json!({ "question": question }));
}

/// The Wi-Fi network a device scanned last: its password is for nobody else to carry.
fn scanned() -> MutexGuard<'static, Option<Wifi>> {
    static SCANNED: Mutex<Option<Wifi>> = Mutex::new(None);
    SCANNED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// An event in words: a message, a line in the window (`{"say": …}`) or a question to ask there.
pub(crate) fn event(event: &DaemonEvent, say: &dyn Fn(Value)) {
    use DaemonEvent as E;
    let tell = match event {
        E::PingReceived {
            device_id,
            device_name,
            message,
        } => messages::nudge(device_id, device_name, message.as_deref()),
        E::FindPhoneReceived {
            device_id,
            device_name,
        } => messages::looking_for_this_computer(device_id, device_name),
        E::MissedCall {
            device_id,
            device_name,
            caller,
            number,
        } => match calls::missed(device_id, device_name, caller.as_deref(), number.as_deref()) {
            Some(message) => message,
            None => return,
        },
        E::HandOffNotice { message } => messages::hand_off(message),
        E::PairingReplaced { name } => messages::pairing_replaced(name),
        E::LinksHeld { device_id } => {
            return say(json!({ "tell": messages::held_links(device_id) }));
        }
        E::CallRefused { message }
        | E::LockRefused { message }
        | E::DeskNotice { message }
        | E::SoundNotice { message, .. }
        | E::CaptureNotice { message, .. }
        | E::GlideNotice { message, .. } => return say(json!({ "say": message })),
        E::LinkRequest { phone, url } => {
            return ask(questions::open_link(phone, url), say);
        }
        E::IntroductionOffered {
            nonce,
            introducer_name,
            name,
        } => return ask(questions::connect(nonce, introducer_name, name), say),
        E::WifiFromPhone { network, .. } => {
            *scanned() = Some(network.clone());
            return ask(questions::join(network), say);
        }
        E::PhoneScreenOffered { device_id } => return say(json!({ "screen": device_id })),
        E::PairedByQr {
            device_id,
            device_name,
        } => {
            say(json!({ "say": format!("Paired with {device_name}") }));
            return say(json!({ "paired": device_id }));
        }
        // It is in the state.
        E::CallChanged { .. } => return,
    };
    say(json!({ "tell": Tell::Say(tell) }));
}

/// How a file ended.
pub(crate) fn finished(
    daemon: &DaemonHandle,
    done: &transfer_board::Finished,
    say: &dyn Fn(Value),
) {
    let devices = daemon.devices();
    let device = devices.iter().find(|device| device.id == done.device_id);
    let name = device.map_or("your device", |device| &device.name);
    if let Some(message) = messages::transfer(done, name) {
        say(json!({ "aside": Tell::Say(message) }));
    }
}

/// What a press on a message was.
#[derive(Debug, Deserialize)]
pub(crate) struct Pressed {
    action: String,
    #[serde(default)]
    args: Vec<Arg>,
    /// What was typed into it.
    #[serde(default)]
    typed: Option<String>,
}

/// Does it. The answer is what is left for the window: a page to show (with the thing on it, and the device), a file to
/// open or to show in its folder, a number to ask about before it is called, words to say.
pub(crate) fn act(daemon: &DaemonHandle, pressed: &Pressed) -> Result<Value, String> {
    let text = |at: usize| match pressed.args.get(at) {
        Some(Arg::Text(text)) => text.as_str(),
        _ => "",
    };
    let flag = |at: usize| pressed.args.get(at) == Some(&Arg::Flag(true));
    let device = text(0).to_string();
    match pressed.action.as_str() {
        "show-window" => return Ok(json!({ "window": true })),
        "show-page" => return Ok(json!({ "page": text(0), "device": text(1) })),
        "open-bucket" | "open-files" => return Ok(json!({ "page": "files", "device": device })),
        "note-open" => return Ok(json!({ "page": "notes", "thing": text(0) })),
        "note-snooze" => {
            return crate::notes::act(crate::notes::Do::Snooze(device, 10));
        }
        "open-received" => return received(text(0), "open"),
        "show-received" => return received(text(0), "reveal"),
        "end-sessions" => daemon.send(DaemonCommand::EndPhoneSessions(Some(device))),
        "bucket-turn-on" => {
            if !messages::bucket_ask_pending(&folders::offers(), &device) {
                return Err("That request has expired".into());
            }
            if !folders::turn_on_bucket(&device) {
                return Err("Could not turn on the Bucket".into());
            }
        }
        "walk-away-cancel" => {
            if !walk_away::cancel(&device) {
                return Err("There is nothing to cancel any more".into());
            }
        }
        "cancel-transfers" => transfer_board::rows()
            .into_iter()
            .filter(|row| row.device_id == device)
            .for_each(|row| daemon.send(DaemonCommand::CancelTransfer(device.clone(), row.id))),
        "glide-again" => glide::ask_again(),
        "stop-ring" => daemon::packet_handler::stop_ring(),
        "open-held-link" => {
            if !daemon::take_held_link(&device, text(1)) {
                return Err("That link is no longer waiting".into());
            }
            daemon::open_link_now(text(1))?;
            return Ok(json!({ "tell": messages::held_links(&device) }));
        }
        // A call is never placed without asking.
        "call" if text(1) == "dial" => {
            return Ok(people::ask(daemon, text(2), Some(&device), "dial", false));
        }
        "call" => people::press(daemon, device, text(1))?,
        "unpair" => daemon.send(DaemonCommand::Unpair(device)),
        "place-call" => people::place(daemon, device, text(1), text(2)),
        "notification-reply" => {
            let words = pressed.typed.as_deref().unwrap_or_default().trim();
            if words.is_empty() {
                return Err("Write something to send".into());
            }
            daemon.send(DaemonCommand::ReplyNotification(
                device,
                text(1).into(),
                words.into(),
            ));
        }
        "notification-action" => daemon.send(DaemonCommand::TriggerNotificationAction(
            device,
            text(1).into(),
            text(2).into(),
        )),
        "open-link" => daemon::open_link_now(text(0))?,
        // The yes to "No terminal to hand off": one for the device, and then it is handed off.
        "hand-off-start" => {
            crate::device_links::pty::desk::start_session(&device, None)
                .map_err(|error| format!("Could not start a terminal. {error}"))?;
            daemon.send(DaemonCommand::LockAndHandOff);
        }
        "introduction" => daemon.send(if flag(1) {
            DaemonCommand::AcceptIntroduction(device)
        } else {
            DaemonCommand::DeclineIntroduction(device)
        }),
        "join-wifi" => return join(text(0)),
        "ask-answer" => return answer_ask(daemon, &device, text(1), flag(2)),
        "fix-answer" => return answer_fix(daemon, &device, text(1), text(2), flag(3)),
        "problem-fix" | "problem-ask" => return problem(daemon, &device, text(1)),
        _ => return Err("DeskLink could not do that".into()),
    }
    Ok(Value::Null)
}

fn join(ssid: &str) -> Result<Value, String> {
    let network = scanned()
        .take_if(|network| network.ssid == ssid)
        .ok_or("That network was scanned too long ago. Scan it again")?;
    let name = ssid.to_string();
    // Its own thread: the answer can take fifteen seconds.
    crate::api::spawn("desklink-wifi", move || {
        let message = match join_wifi(&network) {
            Ok(()) => format!("Joined “{name}”"),
            Err(error) => format!("Could not join “{name}”: {error}"),
        };
        crate::device_links::webrtc::capture::notify(DaemonEvent::DeskNotice { message });
    })?;
    Ok(json!({ "say": format!("Joining “{ssid}”") }))
}

/// Only what came from a device opens; and one that is gone since is said, not passed over.
fn received(path: &str, how: &str) -> Result<Value, String> {
    let path = Path::new(path);
    if !transfer_log::recent().iter().any(|file| file.path == path) || !path.exists() {
        return Err(
            "That file is no longer there. It was moved or deleted after it arrived.".into(),
        );
    }
    Ok(json!({ how: path }))
}

/// The answer to a device's ask is a word to show, if any.
pub(crate) fn answer_ask(
    daemon: &DaemonHandle,
    device: &str,
    key: &str,
    allow: bool,
) -> Result<Value, String> {
    match asks::answer(daemon, device, key, allow) {
        Answered::Locked => Err("Unlock this computer to allow that".into()),
        Answered::Expired => Err("That request has expired".into()),
        Answered::Done(words) => Ok(json!({ "say": words })),
        // No system dialog follows: this click is the grant, until DeskLink ends.
        Answered::Control => {
            config::set_remote_desktop_token(
                device,
                Some(crate::device_links::webrtc::desktop_session::DESK_APPROVAL),
            );
            Ok(Value::Null)
        }
    }
}

/// `left` for the window, and the device it is about: the window may be showing another.
pub(crate) fn about(device: &str, left: needs::Acted) -> Value {
    let mut left = json!(left);
    left["device"] = device.into();
    left
}

fn answer_fix(
    daemon: &DaemonHandle,
    device: &str,
    key: &str,
    id: &str,
    accept: bool,
) -> Result<Value, String> {
    use crate::core::permissions::health::Fix as Asked;
    let gone = || "That request has expired".to_string();
    let key = Key::from_wire(key).ok_or_else(gone)?;
    let fix = fix_ask::prompts()
        .into_iter()
        .find(|prompt| prompt.device == device && prompt.key == key && prompt.id == id)
        .map(|prompt| prompt.fix)
        .ok_or_else(gone)?;
    if accept && fix.sensitive() && locked() {
        return Err("Unlock this computer to allow that".into());
    }
    fix_ask::take_prompt(device, key, id, !accept).ok_or_else(gone)?;
    crate::device_links::desk_features::push_settings();
    if !accept {
        return Ok(Value::Null);
    }
    match fix {
        Asked::Switch(switch) if !fix.sensitive() => match fix_ask::asks_key(switch) {
            Some(key) => {
                asks::on_phone_request(device, &asks::request(key));
                answer_ask(daemon, device, key, true)
            }
            None => Ok(Value::Null),
        },
        Asked::InstallGstreamer | Asked::InstallSound => Ok(json!({ "page": "home" })),
        // Terminals, unlocking, control, the password, privacy: confirmed in the app.
        _ => Ok(about(
            device,
            needs::act(daemon, &Fix::OpenSettings(PRIVACY_PAGE)),
        )),
    }
}

/// The button of a feature that cannot work: the same as its row in the window has.
fn problem(daemon: &DaemonHandle, device: &str, key: &str) -> Result<Value, String> {
    let views = daemon.devices();
    let fix = views
        .iter()
        .find(|view| view.id == device)
        .and_then(|view| {
            let key = Key::from_wire(key)?;
            let (_, blocker) = view.blockers.iter().find(|(known, _)| *known == key)?;
            Some(Need::from_blocker(blocker, &PhoneFacts::from_device(view), key).fix)
        });
    // Over since: there is nothing left to do.
    let Some(fix) = fix else {
        return Ok(json!({ "say": crate::state::OVER }));
    };
    crate::state::fix(daemon, Some(device), &fix)
}
