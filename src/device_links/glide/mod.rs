//! Glide (F4): this computer's mouse and keyboard glide onto the phone
//! across an edge of the screen, KDE Connect's shareinputdevices protocol
//! (contract "DeskLink 1.2 — F4 glide").
//!
//! The InputCapture portal puts a pointer barrier on the chosen edge. When
//! the pointer crosses it the compositor stops moving the pointer and hands
//! every input event to us over EIS ([`eis::spawn_receiver`]); we tell the
//! phone where the pointer entered and stream the events as
//! `desklink.mousepad.request`. The phone hands the pointer back with
//! `desklink.shareinputdevices` and we release the capture there. Esc with
//! Super held always brings it back.
//!
//! One worker thread owns the portal session (its D-Bus calls and signals,
//! on its own main context) and the [`Glide`] state machine; everything
//! reaches it through one bounded channel. The session lives while glide is
//! on, so its consent dialog is shown once per run, not on every reconnect.
//!
//! Layout: this file holds the limits, the setting, the status the UI reads,
//! the worker's commands and the phone-facing calls (reports, asks, the
//! hand-back). `machine` is the pure state machine, `input_packets` the
//! packets and modifiers, `portal` the InputCapture session and `worker` the
//! thread. No cycles between the parts. May depend on: `packet`,
//! `desk_features`, `eis`, `webrtc::coordinator`, `logind`, `asks`, `config`,
//! `daemon`.

use std::collections::{HashMap, VecDeque};
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use gtk::{gdk, glib};
use serde::{Deserialize, Serialize};

use crate::device_links::glide_consent::{Consent, Outcome, Step, Why};
use crate::device_links::limits::{log_limited, Buckets};
use crate::device_links::packet::{
    NetworkPacket, PACKET_TYPE_CLIPBOARD, PACKET_TYPE_MOUSEPAD_REQUEST,
    PACKET_TYPE_SETTINGS_REQUEST, PACKET_TYPE_SHARE_INPUT_DEVICES_REQUEST,
};

mod arming;
mod input_packets;
mod machine;
#[cfg(target_os = "linux")]
mod portal;
#[cfg(target_os = "linux")]
mod wlr;
mod worker;
#[cfg(target_os = "linux")]
mod x11;
use arming::*;
use input_packets::*;
use machine::*;
use worker::*;

/// The capture session of this system: `EdgeSession`, and the way to it.
#[cfg(windows)]
#[path = "../../../engine/src/os/windows/glide_capture.rs"]
mod capture;
#[cfg(target_os = "macos")]
#[path = "../../../engine/src/os/macos/glide_capture.rs"]
mod capture;
use capture::EdgeSession;
#[cfg(target_os = "linux")]
use portal as capture;

// The crate-facing surface (everything else stays inside).
pub(crate) use worker::shutdown;

/// Whether the compositor can hand the pointer over without a portal
/// (wlroots: layer shell, pointer lock, relative motion).
#[cfg(target_os = "linux")]
pub(crate) fn compositor_can_glide() -> bool {
    wlr::supported()
}

// Limits. Each one bounds what a peer, the compositor or a stuck portal can
// make this module hold or do.
/// Events queued for the worker (captured input and phone releases); a full
/// queue drops, it never blocks the capture reader or grows.
const QUEUE: usize = 1024;
/// Captured events kept while waiting for the portal's Activated signal
/// (they may arrive first); beyond this they are dropped.
const PENDING_MAX: usize = 256;
/// How long input that came before the crossing's Activated is still its own.
const PENDING_FRESH: Duration = Duration::from_millis(300);
/// After the desk says the pointer is entering, the phone has this long to
/// accept (see "W6 — glide allowed state"). Nothing is streamed meanwhile, and
/// no answer is a refusal: the pointer comes back where it crossed. It was
/// 300 ms: a phone whose Wi-Fi had dozed off, or whose event thread was busy
/// with a notification burst, answered later than that, so the crossing was
/// refused and the edge then rested 5 s ("sometimes it doesn't work at all").
const ENTER_WAIT: Duration = Duration::from_millis(1_000);
/// After the phone refuses, the edge is left alone this long: a crossing then
/// is released at once, with nothing sent.
const REFUSED_BACKOFF: Duration = Duration::from_secs(5);
/// After the phone did not answer in time (it said no to nothing), the rest
/// is short: the next push on the edge tries again.
const UNANSWERED_BACKOFF: Duration = Duration::from_secs(1);
/// Input held while the phone has not accepted yet; beyond this, dropped.
const HELD_MAX: usize = 64;
/// Motion is coalesced: at most one motion packet per this long (125/s, one
/// per frame of a 120 Hz phone panel; the phone draws its pointer once per
/// frame anyway). Each packet carries the sum of the motion since the last.
const MOTION_EVERY: Duration = Duration::from_millis(8);
/// How often the worker re-reads the setting and the phone's link.
const CHECK_EVERY: Duration = Duration::from_millis(250);
/// The worker's nap with Glide switched off (nearly always): only the
/// setting can change, and a second is soon enough to notice it switched on.
const OFF_NAP: Duration = Duration::from_secs(1);
/// An X11 capture unused this long gives the pointer back: under the shortest
/// idle lock a desktop offers (a minute), which the grab would keep out.
const X11_QUIET: Duration = Duration::from_secs(50);
/// The worker's nap while a session is armed but the pointer is here.
const ARMED_NAP: Duration = Duration::from_millis(50);
/// Arming the barrier at most this often in any minute. A burst (monitors
/// plugged, the lid closed, Extend started, a phone reconnecting) waits for
/// the minute to roll over; it never turns glide off ([`next_arm_at`]).
const REARMS_PER_MINUTE: usize = 6;
/// Phone releases accepted per second (token bucket, refilled each second).
const RELEASES_PER_SECOND: u32 = 10;
/// A release delta further than this (logical px) is not a position.
const MAX_DELTA: f64 = 100_000.0;
/// The clipboard text that follows the pointer onto the phone (escaped and
/// enveloped, one data-channel message).
const MAX_CLIPBOARD_BYTES: usize = 16 * 1024;
/// D-Bus calls that answer at once (Enable, Release, …).
const CALL_TIMEOUT_MS: i32 = 2_000;
/// How long one key lookup on the main thread may take.
const KEY_LOOKUP: Duration = Duration::from_millis(500);
/// Keys remembered by the main-thread lookup cache.
const KEY_CACHE_MAX: usize = 1024;

/// One line per state transition, for diagnosing a failure from the log
/// (debug logging only; no input content, only what happened and why).
/// The time is UTC, to the millisecond.
pub(super) fn transition(what: &str) {
    if !crate::debug_logging() {
        return;
    }
    let since = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let day = since.as_secs() % 86_400;
    eprintln!(
        "[Glide] {:02}:{:02}:{:02}.{:03}Z {what}",
        day / 3_600,
        day % 3_600 / 60,
        day % 60,
        since.subsec_millis()
    );
}

/// Where the phone sits, beside this screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

impl Edge {
    pub(crate) const ALL: [Edge; 4] = [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom];

    /// The desk's edge as the wire's `exitEdge` (a Qt::Edge).
    fn qt(self) -> i64 {
        match self {
            Edge::Top => 1,
            Edge::Left => 2,
            Edge::Right => 4,
            Edge::Bottom => 8,
        }
    }

    /// "left of", for the Preferences words.
    pub(crate) fn words(self) -> &'static str {
        match self {
            Edge::Left => "left of",
            Edge::Right => "right of",
            Edge::Top => "above",
            Edge::Bottom => "below",
        }
    }

    fn vertical(self) -> bool {
        matches!(self, Edge::Left | Edge::Right)
    }
}

/// Glide works with one phone: when turning it on for `target` takes it from
/// another, the sentence that says so (`None` when it moves from nobody).
pub(crate) fn moved_words(
    current: Option<&str>,
    target: &str,
    name_of: impl Fn(&str) -> Option<String>,
) -> Option<String> {
    let from = current.filter(|from| *from != target)?;
    Some(format!(
        "Glide moved from {} to {}",
        name_of(from).unwrap_or_else(|| "another device".into()),
        name_of(target).unwrap_or_else(|| "this device".into()),
    ))
}

/// Preferences → Glide: which phone, and where it sits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlideSetting {
    pub device: String,
    pub edge: Edge,
}

/// Whether this desktop can glide at all, and if not, why (plain words).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Availability {
    /// Not checked yet (the worker checks at start).
    Checking,
    Available,
    /// The desktop's screen sharing service started incompletely: restarting
    /// it fixes this.
    PortalStale,
    Unavailable(&'static str),
}

/// What the window and the top bar show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Status {
    pub(crate) availability: Availability,
    /// The phone the pointer is on now.
    pub(crate) gliding: Option<String>,
    /// Why glide is not working, in plain words.
    pub(crate) problem: Option<String>,
    /// The desktop's "Capture Input" dialog is up and waiting for the person.
    pub(crate) asking: bool,
    /// Glide is waiting instead of asking: the window offers "Turn on again".
    pub(crate) can_ask_again: bool,
    /// The barrier is armed on this edge: moving off it reaches the phone.
    pub(crate) ready: Option<Edge>,
}

static STATUS: Mutex<Status> = Mutex::new(Status {
    availability: Availability::Checking,
    gliding: None,
    problem: None,
    asking: false,
    can_ask_again: false,
    ready: None,
});

impl Status {
    /// Glide ended with the person at the computer and waits for them: the
    /// one wait that has no timer and no reason on screen but this.
    pub(crate) fn paused(&self) -> bool {
        self.can_ask_again
            && self.problem.as_deref()
                == Some(crate::device_links::glide_consent::Why::Closed.words())
    }
}

/// Test seam: the status as the worker would have left it.
#[cfg(test)]
pub(crate) fn set_status_for_test(change: impl FnOnce(&mut Status)) {
    set_status(change);
}

pub(crate) fn status() -> Status {
    STATUS
        .lock()
        .map(|status| status.clone())
        .unwrap_or(Status {
            availability: Availability::Unavailable("Glide stopped working"),
            gliding: None,
            problem: None,
            asking: false,
            can_ask_again: false,
            ready: None,
        })
}

fn set_status(change: impl FnOnce(&mut Status)) {
    if let Ok(mut status) = STATUS.lock() {
        change(&mut status);
    }
}

/// What reaches the worker.
/// One event of the captured mouse and keyboard, from any system: Linux evdev
/// codes and logical-pixel deltas.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Captured {
    /// The capture began: the activation id this burst belongs to.
    Start(u32),
    Motion(f64, f64),
    Button(u32, bool),
    /// Smooth scroll, logical pixels.
    Scroll(f64, f64),
    /// Wheel clicks, in 120ths of a click.
    Discrete(i32, i32),
    Key(u32, bool),
    /// The locked modifier mask (XKB: Caps Lock is 2).
    Locked(u32),
    /// The capture ended by itself.
    Closed,
}

#[derive(Debug)]
enum Command {
    /// From the EIS reader of session `generation`.
    Captured(u64, Captured),
    Released {
        device: String,
        dx: f64,
        dy: f64,
    },
    /// The phone's state report (`allowed`), and whether it also accepts the
    /// pointer that just entered (`entered`).
    State {
        device: String,
        allowed: bool,
        entered: bool,
    },
    /// The phone hands the pointer back with `exitEdge: 0`: a refusal.
    HandedBack {
        device: String,
    },
    /// The computer is about to lock or sleep ([`take_back_now`]).
    TakeBack,
}

/// Gives the pointer and keyboard back to this computer. An X11 screen
/// locker needs the grab a capture holds: MATE's and Cinnamon's leave the
/// computer unlocked without it.
pub(crate) fn take_back_now() {
    send_command(Command::TakeBack);
}

/// The key in `desklink.settings.request {set: {glide: true}}`: this desk
/// asks the phone to turn Glide on. The phone shows a prompt and the person
/// decides there; nothing is switched for them (the phone's
/// `Glide.SETTING_KEY`).
pub(crate) const PHONE_SETTING_KEY: &str = "glide";

/// The ask itself (`asks::request`; `asks::ask_phone` sends it).
#[cfg(test)]
pub(crate) fn turn_on_request() -> NetworkPacket {
    crate::device_links::asks::request(PHONE_SETTING_KEY)
}

/// Whether the phone's build takes the ask (`incoming` is what it said it
/// takes). An older phone only gets the words: turn it on there.
pub(crate) fn can_ask_phone(incoming: &[String]) -> bool {
    incoming
        .iter()
        .any(|packet| packet == PACKET_TYPE_SETTINGS_REQUEST)
}

/// Where an "Ask on device" stands, until the phone allows Glide.
pub(crate) type PhoneAsk = crate::device_links::asks::AskState;

/// Where the last "Ask on device" to `device_id` stands (the window and the
/// needs list show it).
pub(crate) fn phone_ask(device_id: &str) -> Option<PhoneAsk> {
    crate::device_links::asks::phone_ask(device_id, PHONE_SETTING_KEY)
}

/// What the person is told about an ask, in one line (the shared words).
pub(crate) fn ask_words(phone: &str, ask: PhoneAsk) -> String {
    crate::device_links::asks::words(ask, phone)
}

fn queue() -> &'static OnceLock<SyncSender<Command>> {
    static QUEUE_SENDER: OnceLock<SyncSender<Command>> = OnceLock::new();
    &QUEUE_SENDER
}

/// Set by the window's "Ask again": taken by the next check.
static ASK_AGAIN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The person asks Glide to request the desktop's permission again, ending
/// any wait after a Cancel, an unanswered dialog or a closed session.
pub(crate) fn ask_again() {
    ASK_AGAIN.store(true, std::sync::atomic::Ordering::Release);
    // A dialog nobody sees keeps the worker waiting the whole time out: this ends that wait (the
    // request is closed) so the next ask can come at once.
    CANCEL_ASK.store(true, std::sync::atomic::Ordering::Release);
}

/// Set by [`ask_again`]; read by the wait for the desktop's dialog.
pub(super) static CANCEL_ASK: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Starts the worker (once, at daemon start).
pub(crate) fn start() {
    let (sender, receiver) = mpsc::sync_channel(QUEUE);
    if queue().set(sender).is_err() {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("desklink-glide".into())
        .spawn(move || {
            let context = glib::MainContext::new();
            let _ = context.with_thread_default(|| worker(&context, &receiver));
        });
    if spawned.is_err() {
        set_status(|status| {
            status.availability = Availability::Unavailable("Glide could not start");
        });
    }
}

/// What a phone last said about glide.
#[derive(Debug, Clone, Copy)]
struct Report {
    allowed: bool,
    /// Said no only because it is locked (`reason: "locked"`).
    locked: bool,
    /// Said no only because its accessibility service is off or not bound
    /// (`reason: "accessibility"`).
    service_off: bool,
}

/// What each phone last reported about glide. Unknown until it reports, and
/// forgotten whenever its link is not ready: the phone reports on every
/// feature-ready.
static ALLOWED: Mutex<Option<HashMap<String, Report>>> = Mutex::new(None);

/// Whether the phone has said it allows glide: `None` until it reports (an
/// older phone never does).
pub(crate) fn phone_allows(device_id: &str) -> Option<bool> {
    report_of(device_id).map(|report| report.allowed)
}

/// Whether the phone said glide waits only for it to be unlocked (cleared by
/// its next `allowed: true`).
pub(crate) fn phone_locked(device_id: &str) -> bool {
    report_of(device_id).is_some_and(|report| report.locked)
}

/// Whether the phone said Glide is allowed there but its accessibility
/// service (which places the pointer) is off: ColorOS switches it off after
/// an update or a force-stop. Allowing Glide again would change nothing.
pub(crate) fn phone_needs_service(device_id: &str) -> bool {
    report_of(device_id).is_some_and(|report| report.service_off)
}

/// What the person is told while the service is off: the step on the phone.
pub(crate) fn service_words(phone: &str) -> String {
    format!("Turn on DeskLink in {phone}'s Accessibility settings to use Glide")
}

/// What the person is told while the phone is locked: no fix, the step.
pub(crate) fn unlock_words(phone: &str) -> String {
    format!("Unlock {phone} to use Glide")
}

/// What the person can press to get past a reason Glide is not armed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WhyFix {
    /// Nothing to click here: the words say what to do.
    None,
    /// Connect to the phone again.
    Reconnect,
    /// Ask the phone to turn Glide on there.
    AskGlide,
    /// Ask the phone to turn its accessibility on (the control ask).
    AskControl,
    /// Ask the desktop for input capture again.
    TurnOnAgain,
}

/// Why Glide, set for a phone, is not armed: the words, a short form for the
/// chip, and the fix. One place, so Home, the tray and Settings agree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NotArmed {
    pub(crate) words: String,
    pub(crate) short: &'static str,
    pub(crate) fix: WhyFix,
}

/// What [`why_not_armed`] reads: the phone and the worker's status.
pub(crate) struct WhyFacts<'a> {
    pub(crate) phone: &'a str,
    /// The link is feature-ready.
    pub(crate) connected: bool,
    /// The reconnect ladder ran out.
    pub(crate) gave_up: bool,
    pub(crate) dozing: bool,
    /// A device controls this computer's screen now.
    pub(crate) controlled: bool,
    pub(crate) allowed: Option<bool>,
    pub(crate) locked: bool,
    pub(crate) service_off: bool,
    pub(crate) ask: Option<PhoneAsk>,
    pub(crate) status: &'a Status,
}

/// The first reason Glide, set for this phone, is not armed; `None` when it is
/// armed or arming. Every branch of the worker that leaves the edge down is
/// here, so none is silent.
pub(crate) fn why_not_armed(f: &WhyFacts) -> Option<NotArmed> {
    let phone = f.phone;
    let why = |words: String, short, fix| Some(NotArmed { words, short, fix });
    if let Availability::Unavailable(reason) = f.status.availability {
        return why(reason.to_string(), "unavailable", WhyFix::None);
    }
    if !f.connected {
        return if f.gave_up {
            why(
                format!("Can't reach {phone}. Glide waits for it."),
                "can't reach",
                WhyFix::Reconnect,
            )
        } else {
            why(
                format!("Waiting for {phone} to connect. Glide is ready as soon as it does."),
                "waiting",
                WhyFix::None,
            )
        };
    }
    if f.status.ready.is_some() {
        return None;
    }
    if f.controlled {
        return why(
            "Glide waits while a device controls this computer.".into(),
            "waiting",
            WhyFix::None,
        );
    }
    if f.dozing {
        return why(
            format!("{phone}'s screen is off. Unlock {phone} to use Glide."),
            "screen off",
            WhyFix::None,
        );
    }
    let Some(allowed) = f.allowed else {
        return why(
            format!("{phone} has not said whether Glide is allowed. Open DeskLink on {phone}."),
            "waiting for phone",
            WhyFix::None,
        );
    };
    if f.service_off {
        return why(
            service_words(phone),
            "accessibility off",
            WhyFix::AskControl,
        );
    }
    if f.locked {
        return why(unlock_words(phone), "locked", WhyFix::None);
    }
    if !allowed {
        let words = match f.ask {
            Some(ask) => ask_words(phone, ask),
            None => format!("Glide is off on {phone}. Allow it there."),
        };
        return why(words, "off on phone", WhyFix::AskGlide);
    }
    if f.status.asking {
        return why(
            "Waiting for your OK on this computer: approve Capture Input.".into(),
            "needs your OK",
            WhyFix::TurnOnAgain,
        );
    }
    f.status.problem.as_ref().map(|problem| NotArmed {
        words: problem.clone(),
        short: if f.status.can_ask_again {
            "paused"
        } else {
            "not working"
        },
        fix: if f.status.can_ask_again {
            WhyFix::TurnOnAgain
        } else {
            WhyFix::None
        },
    })
}

/// [`why_not_armed`] for `device`, from what the daemon knows now; `None`
/// unless Glide is set for it.
pub(crate) fn why_for(
    device: &crate::device_links::device::DeviceView,
    settings: &crate::device_links::config::AppSettings,
) -> Option<NotArmed> {
    settings
        .glide
        .as_ref()
        .filter(|glide| glide.device == device.id)?;
    why_not_armed(&WhyFacts {
        phone: &device.name,
        connected: device.feature_transport_ready,
        gave_up: device.gave_up(),
        dozing: crate::device_links::webrtc::coordinator::is_dozing(&device.id),
        controlled: crate::device_links::webrtc::coordinator::any_peer_controls(),
        allowed: phone_allows(&device.id),
        locked: phone_locked(&device.id),
        service_off: phone_needs_service(&device.id),
        ask: phone_ask(&device.id),
        status: &status(),
    })
}

/// What the person is told when a crossing was not accepted, from what the
/// phone last said (not a guess that its screen is off).
pub(crate) fn refusal_words(
    phone: &str,
    dozing: bool,
    report: Option<(bool, bool, bool)>,
) -> String {
    let why = match (dozing, report) {
        (true, _) => "its screen is off. Unlock it",
        (_, Some((_, _, true))) => {
            "its accessibility is off. Turn on DeskLink in its Accessibility settings"
        }
        (_, Some((_, true, _))) => "it is locked. Unlock it",
        (_, Some((false, ..))) => "Glide is off there. Allow it on the device",
        (_, Some(_)) => "it did not accept. Try crossing again",
        (_, None) => "it did not answer. Open DeskLink on it",
    };
    format!("{phone} did not accept the pointer: {why}.")
}

/// The phone's last report as (allowed, locked, service off), for [`refusal_words`].
pub(crate) fn report_tuple(device_id: &str) -> Option<(bool, bool, bool)> {
    report_of(device_id).map(|r| (r.allowed, r.locked, r.service_off))
}

fn report_of(device_id: &str) -> Option<Report> {
    ALLOWED.lock().ok().and_then(|known| {
        known
            .as_ref()
            .and_then(|known| known.get(device_id).copied())
    })
}

fn set_allowed(device_id: &str, allowed: Option<Report>) {
    if let Ok(mut known) = ALLOWED.lock() {
        let known = known.get_or_insert_with(HashMap::new);
        match allowed {
            Some(allowed) => {
                if known.len() >= 64 && !known.contains_key(device_id) {
                    return;
                }
                known.insert(device_id.to_string(), allowed);
            }
            None => {
                known.remove(device_id);
            }
        }
    }
}

/// The phone is no longer ours: what it said about glide goes.
pub(crate) fn forget_phone(device_id: &str) {
    set_allowed(device_id, None);
}

/// Everything the phone says on `desklink.shareinputdevices` (W6): a state
/// report (`allowed`, plus `entered: true` when it accepts the pointer that
/// just crossed), a hand-back with `exitEdge: 0` (a refusal), or G3's release
/// point. Each is a report, never an instruction to capture anything.
pub(crate) fn on_phone_packet(device_id: &str, packet: &NetworkPacket) {
    match classify_phone_packet(packet) {
        PhoneReport::State {
            allowed,
            entered,
            locked,
            declined,
            service_off,
        } => {
            set_allowed(
                device_id,
                Some(Report {
                    allowed,
                    locked,
                    service_off,
                }),
            );
            if allowed {
                crate::device_links::asks::note_on(device_id, PHONE_SETTING_KEY);
            } else if declined {
                crate::device_links::asks::note_declined(device_id, PHONE_SETTING_KEY);
            }
            send_command(Command::State {
                device: device_id.to_string(),
                allowed,
                entered,
            });
        }
        PhoneReport::HandedBack => {
            send_command(Command::HandedBack {
                device: device_id.to_string(),
            });
        }
        PhoneReport::Release | PhoneReport::Ignored => phone_released(device_id, packet),
    }
}

/// What a `desklink.shareinputdevices` body from the phone says (the shared
/// `glide_bodies.json` pins it for both apps).
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum PhoneReport {
    State {
        allowed: bool,
        entered: bool,
        /// Not allowed only because the phone is locked (`reason: "locked"`).
        locked: bool,
        /// Not allowed: the person tapped "Not now" on the desk's ask
        /// (`reason: "declined"`).
        declined: bool,
        /// Not allowed only because its accessibility service is off
        /// (`reason: "accessibility"`).
        service_off: bool,
    },
    HandedBack,
    /// A release point (or a body that is neither: `phone_released` drops it).
    Release,
    Ignored,
}

pub(crate) fn classify_phone_packet(packet: &NetworkPacket) -> PhoneReport {
    let reason = packet
        .body
        .get("reason")
        .and_then(serde_json::Value::as_str);
    let release =
        packet.body.contains_key("releaseDeltax") || packet.body.contains_key("releaseDeltay");
    if let (false, Some(allowed)) = (
        release,
        packet
            .body
            .get("allowed")
            .and_then(serde_json::Value::as_bool),
    ) {
        PhoneReport::State {
            allowed,
            entered: allowed
                && packet
                    .body
                    .get("entered")
                    .and_then(serde_json::Value::as_bool)
                    == Some(true),
            locked: !allowed && reason == Some("locked"),
            declined: !allowed && reason == Some("declined"),
            service_off: !allowed && reason == Some("accessibility"),
        }
    } else if packet
        .body
        .get("exitEdge")
        .and_then(serde_json::Value::as_i64)
        == Some(0)
    {
        PhoneReport::HandedBack
    } else if release_deltas(packet).is_some() {
        PhoneReport::Release
    } else {
        PhoneReport::Ignored
    }
}

/// G3 from the phone (`desklink.shareinputdevices`).
pub(crate) fn phone_released(device_id: &str, packet: &NetworkPacket) {
    let Some((dx, dy)) = release_deltas(packet) else {
        log_limited("bad-release", "A release without a position was ignored");
        return;
    };
    static RELEASES: Buckets = Buckets::new(RELEASES_PER_SECOND, Duration::from_secs(1));
    if !RELEASES.allow(device_id) {
        log_limited("release-rate", "Too many releases from a device; dropped");
        return;
    }
    send_command(Command::Released {
        device: device_id.to_string(),
        dx,
        dy,
    });
}

/// G3's deltas: both present, finite and within [`MAX_DELTA`].
fn release_deltas(packet: &NetworkPacket) -> Option<(f64, f64)> {
    let number = |key: &str| {
        packet
            .body
            .get(key)
            .and_then(serde_json::Value::as_f64)
            .filter(|value| value.is_finite() && value.abs() <= MAX_DELTA)
    };
    Some((number("releaseDeltax")?, number("releaseDeltay")?))
}

/// A reader's end is never dropped for a full queue: the worker waits for
/// room (the reader has nothing else to do), so a dead reader is always
/// noticed and the pointer released.
fn send_closed(generation: u64) -> bool {
    queue().get().is_some_and(|sender| {
        sender
            .send(Command::Captured(generation, Captured::Closed))
            .is_ok()
    })
}

/// Whether an event from reader `from` belongs to the session now open: the
/// reader of a session that was just closed reports its end a moment later,
/// and that must not stop the new one.
fn is_current(from: u64, session: Option<u64>) -> bool {
    session == Some(from)
}

fn send_command(command: Command) -> bool {
    let Some(sender) = queue().get() else {
        return false;
    };
    match sender.try_send(command) {
        Ok(()) => true,
        Err(TrySendError::Full(_)) => {
            log_limited("queue-full", "Glide queue full; an event was dropped");
            true
        }
        Err(TrySendError::Disconnected(_)) => false,
    }
}

/// This computer's name as the phone shows it (its host name).
pub(crate) fn desk_name() -> String {
    hostname::get()
        .ok()
        .and_then(|name| name.into_string().ok())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "this computer".to_string())
}

#[cfg(test)]
mod tests;
