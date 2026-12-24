//! "Ask the device": `desklink.fix.request` and the notifications around it
//! (`docs/HEALTH.md` sections 4 to 6, `docs/WEBRTC.md`).
//!
//! A request is a report of what a person would like done, never a command:
//! it names a row of closed tables (a feature key, a requirement id, a fix
//! name) and the receiver builds every word it shows itself. Nothing here
//! changes a setting; only a tap on the receiving side does, and sensitive
//! fixes (`Fix::sensitive`) only after an in-app confirm, never while the
//! session is locked.
//!
//! - The asker: [`ask`] (one pending per `(device, feature, id)`, [`WAIT`],
//!   [`REASK`] for a manual re-ask only, never an automatic one after a
//!   decline, at most [`HOUR_CAP`] an hour per peer), [`ask_notices`].
//! - The receiver: [`on_request`] (dedupe, cap, closed lookup), the prompts
//!   in [`prompts`], and the answers the next report carries ([`answers_for`]).
//! - Problems: [`Problems`], "<Feature> can't work: <reason>" once per
//!   `(feature, requirement)`.

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::core::permissions::health::{Blocker, Fix, ReqKind};
use crate::device_links::asks::{may_ask, Outgoing, DEDUPE, KEEP, REASK, WAIT};

use super::packet::{NetworkPacket, PACKET_TYPE_FIX_REQUEST};
use super::permissions::Key;

/// Prompts one peer may raise here, and asks this computer sends it, an hour.
pub(crate) const HOUR_CAP: usize = 6;
const HOUR: Duration = Duration::from_secs(3600);
/// How long the next report keeps saying how an ask was answered.
const ANSWER_KEEP: Duration = Duration::from_secs(600);
/// A feature counts as "tried" this long after the person went to it.
const TRIED: Duration = Duration::from_secs(120);
const MAX_ENTRIES: usize = 64;

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn within(times: &mut VecDeque<Instant>, now: Instant) -> usize {
    times.retain(|at| now.saturating_duration_since(*at) < HOUR);
    times.len()
}

// ---- Asking a device ------------------------------------------------------------

/// How an ask stands, on the asking side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// The prompt is up there.
    Waiting,
    /// The requirement is gone from its report.
    Allowed,
    /// Not now.
    Declined,
    /// Its build cannot show that fix.
    Unsupported,
    /// It had too many asks this hour and said so.
    Limited,
    /// Nobody answered within [`WAIT`].
    TimedOut,
    /// The request could not be sent.
    Undelivered,
}

#[derive(Debug, Clone)]
struct Asked {
    out: Outgoing,
    fix: Fix,
    nonce: u64,
    unsupported: bool,
    limited: bool,
    /// The outcome last told to the person (a notification).
    told: Option<Outcome>,
}

type Id = (String, Key, String);

static ASKED: Mutex<Option<HashMap<Id, Asked>>> = Mutex::new(None);
static SENT: Mutex<Option<HashMap<String, VecDeque<Instant>>>> = Mutex::new(None);

fn with_asked<T>(f: impl FnOnce(&mut HashMap<Id, Asked>) -> T) -> T {
    f(lock(&ASKED).get_or_insert_with(HashMap::new))
}

/// What [`ask`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ask {
    /// On its way.
    Sent,
    /// No link: it goes when the device is connected ([`on_ready`]).
    Queued,
    /// Its prompt is already up: no second one.
    Pending,
    /// Too soon (re-ask) or over the hourly cap.
    Limited,
    /// The peer's build has no `desklink.fix.request`.
    Unsupported,
}

fn outcome_of(asked: &Asked, still_unmet: bool, now: Instant) -> Outcome {
    if !still_unmet {
        Outcome::Allowed
    } else if asked.unsupported {
        Outcome::Unsupported
    } else if asked.limited {
        Outcome::Limited
    } else if asked.out.declined {
        Outcome::Declined
    } else if !asked.out.delivered {
        Outcome::Undelivered
    } else if now.saturating_duration_since(asked.out.at) >= WAIT {
        Outcome::TimedOut
    } else {
        Outcome::Waiting
    }
}

/// Asks `device_id` to `fix` what blocks `key` there (`id`). `manual`: the
/// person pressed the button (an automatic ask never follows a "Not now").
pub(crate) fn ask(device_id: &str, key: Key, id: &str, fix: Fix, manual: bool) -> Ask {
    ask_at(device_id, key, id, fix, manual, Instant::now(), |packet| {
        super::desk_features::try_send(device_id, packet)
    })
}

fn ask_at(
    device_id: &str,
    key: Key,
    id: &str,
    fix: Fix,
    manual: bool,
    now: Instant,
    send: impl FnOnce(&NetworkPacket) -> bool,
) -> Ask {
    if !super::features::peer_accepts(device_id, PACKET_TYPE_FIX_REQUEST) && !cfg!(test) {
        return Ask::Unsupported;
    }
    let slot: Id = (device_id.to_string(), key, id.to_string());
    let previous = with_asked(|asked| asked.get(&slot).map(|asked| asked.out));
    if !may_ask(previous, None, true, manual, now) {
        return if previous.is_some_and(|out| {
            !out.declined && out.delivered && now.saturating_duration_since(out.at) < WAIT
        }) {
            Ask::Pending
        } else {
            Ask::Limited
        };
    }
    let capped = {
        let mut sent = lock(&SENT);
        let times = sent
            .get_or_insert_with(HashMap::new)
            .entry(device_id.to_string())
            .or_default();
        let capped = within(times, now) >= HOUR_CAP;
        if !capped {
            times.push_back(now);
        }
        capped
    };
    if capped {
        debug_log!("[Fix] not asking {device_id} again: {HOUR_CAP} an hour");
        return Ask::Limited;
    }
    let nonce = u64::from(rand_nonce());
    let packet = request(key, id, fix, nonce);
    let delivered = send(&packet);
    debug_log!(
        "[Fix] asked {device_id} to {} for {id} (delivered: {delivered})",
        fix.wire()
    );
    with_asked(|asked| {
        if asked.len() < MAX_ENTRIES || asked.contains_key(&slot) {
            asked.insert(
                slot,
                Asked {
                    out: Outgoing::new(now, delivered),
                    fix,
                    nonce,
                    unsupported: false,
                    limited: false,
                    told: None,
                },
            );
        }
    });
    if delivered {
        Ask::Sent
    } else {
        Ask::Queued
    }
}

/// The link is ready: each unanswered ask that could not be sent, or still
/// waits (its link may already have been dead), goes once more.
pub(crate) fn on_ready(device_id: &str) {
    on_ready_with(device_id, |packet| {
        super::desk_features::try_send(device_id, packet)
    });
}

fn on_ready_with(device_id: &str, send: impl Fn(&NetworkPacket) -> bool) {
    with_asked(|asked| {
        for ((device, key, id), ask) in asked.iter_mut() {
            let out = &mut ask.out;
            if device != device_id
                || out.declined
                || out.retried
                || ask.unsupported
                || ask.limited
                || (out.delivered && out.at.elapsed() >= WAIT)
            {
                continue;
            }
            out.retried = true;
            out.delivered = send(&request(*key, id, ask.fix, ask.nonce));
            out.at = Instant::now();
        }
    });
}

fn rand_nonce() -> u32 {
    use std::sync::atomic::{AtomicU32, Ordering};
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let clock = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.subsec_nanos());
    clock ^ COUNTER.fetch_add(0x9e37_79b9, Ordering::Relaxed)
}

/// The packet: `{f, id, fix, n}`.
pub(crate) fn request(key: Key, id: &str, fix: Fix, nonce: u64) -> NetworkPacket {
    let mut packet = NetworkPacket::new(PACKET_TYPE_FIX_REQUEST);
    packet.set("f", key.wire());
    packet.set("id", id);
    packet.set("fix", fix.wire());
    packet.set("n", nonce);
    packet
}

/// Where the ask for `(key, id)` to `device_id` stands, given whether its
/// report still lists the requirement. `None`: nothing was asked.
pub(crate) fn outcome(device_id: &str, key: Key, id: &str, still_unmet: bool) -> Option<Outcome> {
    let now = Instant::now();
    with_asked(|asked| {
        asked
            .get(&(device_id.to_string(), key, id.to_string()))
            .map(|asked| outcome_of(asked, still_unmet, now))
    })
}

/// The peer's report carried `ans`: how it answered what it was asked. Only
/// an answer to the latest ask (its nonce) counts. A report, nothing more.
pub(crate) fn on_report(device_id: &str, packet: &NetworkPacket) {
    let Some(list) = packet.body.get("ans").and_then(serde_json::Value::as_array) else {
        return;
    };
    for entry in list.iter().take(MAX_ANSWERS) {
        let (Some(f), Some(id), Some(answer), Some(nonce)) = (
            entry.get("f").and_then(serde_json::Value::as_str),
            entry.get("id").and_then(serde_json::Value::as_str),
            entry.get("a").and_then(serde_json::Value::as_str),
            entry.get("n").and_then(serde_json::Value::as_u64),
        ) else {
            continue;
        };
        // "*": the answer is about the whole device, whatever feature asked.
        let key = Key::from_wire(f);
        if f != "*" && key.is_none() {
            continue;
        }
        with_asked(|asked| {
            for ((device, slot_key, slot_id), ask) in asked.iter_mut() {
                if device != device_id
                    || slot_id != id
                    || ask.nonce != nonce
                    || key.is_some_and(|key| key != *slot_key)
                {
                    continue;
                }
                match answer {
                    "declined" => ask.out.declined = true,
                    "unsupported" => ask.unsupported = true,
                    "limited" => ask.limited = true,
                    _ => {}
                }
            }
        });
    }
}

/// What the asker tells the person about one of its asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Notice {
    /// Posted under this id, so the answer replaces the wait.
    pub id: String,
    pub device: String,
    pub key: Key,
    pub fix: Fix,
    pub outcome: Outcome,
}

/// Notification id of an ask: the same for its wait and its answer.
pub(crate) fn ask_notice_id(device: &str, key: Key, id: &str) -> String {
    format!("fixask-{device}-{}-{id}", key.wire())
}

/// The asks whose state changed since the person was last told
/// (`still_unmet(device, key, id)`: the peer's report lists it), once each.
pub(crate) fn ask_notices(still_unmet: impl Fn(&str, Key, &str) -> bool) -> Vec<Notice> {
    let now = Instant::now();
    with_asked(|asked| {
        let mut out = Vec::new();
        for ((device, key, id), ask) in asked.iter_mut() {
            let outcome = outcome_of(ask, still_unmet(device, *key, id), now);
            if ask.told != Some(outcome) {
                ask.told = Some(outcome);
                out.push(Notice {
                    id: ask_notice_id(device, *key, id),
                    device: device.clone(),
                    key: *key,
                    fix: ask.fix,
                    outcome,
                });
            }
        }
        // An answer is over once told, a late one still shows (the next
        // report clears the requirement).
        asked.retain(|_, ask| {
            !(ask.told == Some(Outcome::Allowed)
                || (ask.told == Some(Outcome::Declined)
                    && now.saturating_duration_since(ask.out.at) > KEEP))
        });
        out
    })
}

/// The words of an ask's notification: `(title, body)`.
pub(crate) fn ask_words(notice: &Notice, name: &str) -> (String, Option<String>) {
    let words = notice.fix.words();
    match notice.outcome {
        Outcome::Waiting => (
            format!("Waiting for {name}"),
            Some(format!("It was asked to {words}. Tap Fix on it.")),
        ),
        Outcome::Allowed => (format!("{name} {}", done_words(words)), None),
        Outcome::Declined => (format!("{name} said not now"), None),
        Outcome::Unsupported => (format!("{name}'s DeskLink can't do that yet"), None),
        Outcome::Limited => (
            format!("{name} has had too many asks; try again in a few minutes"),
            None,
        ),
        Outcome::TimedOut => (format!("{name} didn't answer"), None),
        Outcome::Undelivered => (format!("Couldn't reach {name}"), None),
    }
}

/// "allow notification access" as "allowed notification access".
pub(crate) fn done_words(words: &str) -> String {
    let (verb, rest) = words.split_once(' ').unwrap_or((words, ""));
    let past = match verb {
        "allow" => "allowed",
        "turn" => "turned",
        "let" => "let",
        "set" => "set",
        "install" => "installed",
        "use" => "used",
        "open" => "opened",
        "share" => "shared",
        "receive" => "received",
        "send" => "sent",
        "keep" => "kept",
        "unlock" => "unlocked",
        "show" => "showed",
        "be" => "allowed to be",
        _ => return "fixed it".to_string(),
    };
    format!("{past} {rest}").trim_end().to_string()
}

// ---- Being asked ------------------------------------------------------------------

/// A request waiting for the person here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Prompt {
    pub device: String,
    pub key: Key,
    pub id: String,
    pub fix: Fix,
    nonce: u64,
    at: Instant,
}

/// How this computer answered, for the next report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Answer {
    pub f: String,
    pub id: String,
    pub a: &'static str,
    pub n: u64,
}

const MAX_ANSWERS: usize = 8;

static PROMPTS: Mutex<Vec<Prompt>> = Mutex::new(Vec::new());
static ANSWERS: Mutex<Vec<(String, Answer, Instant)>> = Mutex::new(Vec::new());
static RECEIVED: Mutex<Option<HashMap<String, VecDeque<Instant>>>> = Mutex::new(None);
static TOLD: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// What this computer can show for `fix`: a row it has a place for. The
/// rest is answered `unsupported`.
pub(crate) fn supported(fix: Fix) -> bool {
    match fix {
        Fix::Switch(key) => asks_key(key).is_some(),
        Fix::PortalRestart
        | Fix::ExtensionEnable
        | Fix::PasswordSet
        | Fix::TerminalAccess
        | Fix::OpenPrivacy
        | Fix::InstallGstreamer
        | Fix::InstallSound
        | Fix::InstallPortal => true,
        _ => false,
    }
}

/// The `asks::TO_DESK` key a switch fix is the same as (the person's Allow
/// there, in the existing prompt rows).
pub(crate) fn asks_key(key: Key) -> Option<&'static str> {
    Some(match key {
        Key::Terminals => "terminalAccess",
        Key::Unlock => "unlockNearby",
        Key::Photos => "galleryAccepted",
        Key::KeepAwake => "keepAwakeAllowed",
        Key::Dnd => "dndSync",
        Key::Glide => "glide",
        Key::Control => "control",
        _ => return None,
    })
}

/// Why a request was not shown (logged; sensitive and locked also answers).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Received {
    Shown,
    /// A repeat within [`DEDUPE`]: the prompt stays one.
    Deduped,
    Unsupported,
    /// More than [`HOUR_CAP`] prompts an hour from this peer.
    Capped,
    /// A sensitive fix while the session is locked.
    Locked,
}

fn token(value: Option<&serde_json::Value>) -> Option<String> {
    let text = value?.as_str()?;
    (!text.is_empty()
        && text.chars().count() <= crate::core::permissions::health::MAX_TOKEN
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._:-".contains(c)))
    .then(|| text.to_string())
}

/// A `desklink.fix.request` from `device_id`: one row of the closed tables
/// becomes a prompt; anything else is logged and answered `unsupported` in
/// the next report. `locked`: the session is locked.
pub(crate) fn on_request(device_id: &str, packet: &NetworkPacket, locked: bool) -> Received {
    on_request_at(device_id, packet, locked, Instant::now())
}

fn on_request_at(device_id: &str, packet: &NetworkPacket, locked: bool, now: Instant) -> Received {
    let f = token(packet.body.get("f"));
    let id = token(packet.body.get("id"));
    // The nonce is how the asker matches an answer: without it nothing can
    // be answered, so the request is only logged.
    let Some(nonce) = packet.body.get("n").and_then(serde_json::Value::as_u64) else {
        debug_log!("[Fix] {device_id} sent a request without a nonce");
        return Received::Unsupported;
    };
    let key = f.as_deref().and_then(Key::from_wire);
    let fix = token(packet.body.get("fix")).and_then(|name| Fix::from_wire(&name));
    let (Some(key), Some(id_ok), Some(fix)) = (key, id.clone(), fix) else {
        debug_log!("[Fix] {device_id} asked for something this build does not know");
        if let (Some(f), Some(id)) = (f, id) {
            answer(device_id, &f, &id, "unsupported", nonce, now);
        }
        return Received::Unsupported;
    };
    let id = id_ok;
    if !supported(fix) {
        debug_log!("[Fix] {device_id} asked for {}: not shown here", fix.wire());
        answer(device_id, key.wire(), &id, "unsupported", nonce, now);
        return Received::Unsupported;
    }
    let mut prompts = lock(&PROMPTS);
    prompts.retain(|p| now.saturating_duration_since(p.at) < KEEP);
    if let Some(known) = prompts
        .iter_mut()
        .find(|p| p.device == device_id && p.key == key && p.id == id)
    {
        if now.saturating_duration_since(known.at) < DEDUPE {
            return Received::Deduped;
        }
        // Replaces, never stacks.
        known.at = now;
        known.fix = fix;
        known.nonce = nonce;
        lock(&TOLD).retain(|told| *told != prompt_id(device_id, key, &id));
        return Received::Shown;
    }
    let capped = {
        let mut received = lock(&RECEIVED);
        let times = received
            .get_or_insert_with(HashMap::new)
            .entry(device_id.to_string())
            .or_default();
        let capped = within(times, now) >= HOUR_CAP;
        if !capped {
            times.push_back(now);
        }
        capped
    };
    if capped || prompts.len() >= MAX_ENTRIES {
        debug_log!("[Fix] {device_id}: over {HOUR_CAP} prompts an hour, limited");
        drop(prompts);
        answer(device_id, key.wire(), &id, "limited", nonce, now);
        return Received::Capped;
    }
    if fix.sensitive() && locked {
        debug_log!(
            "[Fix] {device_id}: {} refused, the session is locked",
            fix.wire()
        );
        drop(prompts);
        answer(device_id, key.wire(), &id, "declined", nonce, now);
        return Received::Locked;
    }
    prompts.push(Prompt {
        device: device_id.to_string(),
        key,
        id,
        fix,
        nonce,
        at: now,
    });
    Received::Shown
}

fn answer(device_id: &str, f: &str, id: &str, a: &'static str, n: u64, now: Instant) {
    let mut answers = lock(&ANSWERS);
    answers.retain(|(device, known, at)| {
        now.saturating_duration_since(*at) < ANSWER_KEEP
            && !(device == device_id && known.f == f && known.id == id)
    });
    answers.push((
        device_id.to_string(),
        Answer {
            f: f.to_string(),
            id: id.to_string(),
            a,
            n,
        },
        now,
    ));
}

/// The prompts waiting for the person, oldest first.
pub(crate) fn prompts() -> Vec<Prompt> {
    let now = Instant::now();
    let mut prompts = lock(&PROMPTS);
    prompts.retain(|p| now.saturating_duration_since(p.at) < KEEP);
    prompts.clone()
}

/// Notification id of a prompt.
pub(crate) fn prompt_id(device: &str, key: Key, id: &str) -> String {
    format!("fix-{device}-{}-{id}", key.wire())
}

/// The prompts to post now and the ids to withdraw (answered or expired).
pub(crate) fn prompt_notices() -> (Vec<Prompt>, Vec<String>) {
    let pending = prompts();
    let mut told = lock(&TOLD);
    let gone: Vec<String> = told
        .iter()
        .filter(|id| {
            !pending
                .iter()
                .any(|p| prompt_id(&p.device, p.key, &p.id) == **id)
        })
        .cloned()
        .collect();
    told.retain(|id| !gone.contains(id));
    let new: Vec<Prompt> = pending
        .into_iter()
        .filter(|p| !told.contains(&prompt_id(&p.device, p.key, &p.id)))
        .collect();
    told.extend(new.iter().map(|p| prompt_id(&p.device, p.key, &p.id)));
    (new, gone)
}

/// The person answered: the prompt is gone. `declined`: report Not now.
/// Whether it was still waiting (only a waiting prompt may act).
pub(crate) fn take_prompt(device_id: &str, key: Key, id: &str, declined: bool) -> Option<Prompt> {
    let now = Instant::now();
    let taken = {
        let mut prompts = lock(&PROMPTS);
        let index = prompts.iter().position(|p| {
            p.device == device_id
                && p.key == key
                && p.id == id
                && now.saturating_duration_since(p.at) < KEEP
        })?;
        prompts.remove(index)
    };
    if declined {
        answer(device_id, key.wire(), id, "declined", taken.nonce, now);
    }
    Some(taken)
}

/// The answers the next report to `device_id` carries.
pub(crate) fn answers_for(device_id: &str) -> Vec<Answer> {
    let now = Instant::now();
    let mut answers = lock(&ANSWERS);
    answers.retain(|(_, _, at)| now.saturating_duration_since(*at) < ANSWER_KEEP);
    answers
        .iter()
        .filter(|(device, _, _)| device == device_id)
        .map(|(_, answer, _)| answer.clone())
        .take(MAX_ANSWERS)
        .collect()
}

/// The report's `ans` value.
pub(crate) fn answers_to_value(answers: &[Answer]) -> serde_json::Value {
    serde_json::Value::Array(
        answers
            .iter()
            .map(|answer| {
                serde_json::json!({"f": answer.f, "id": answer.id, "a": answer.a, "n": answer.n})
            })
            .collect(),
    )
}

/// An unpaired device's asks, prompts and answers go with it.
pub(crate) fn forget(device_id: &str) {
    with_asked(|asked| asked.retain(|(device, ..), _| device != device_id));
    lock(&PROMPTS).retain(|p| p.device != device_id);
    lock(&ANSWERS).retain(|(device, ..)| device != device_id);
    if let Some(sent) = lock(&SENT).as_mut() {
        sent.remove(device_id);
    }
    if let Some(received) = lock(&RECEIVED).as_mut() {
        received.remove(device_id);
    }
    if let Some(problems) = lock(&PROBLEMS).as_mut() {
        problems.shown.retain(|(device, ..), _| device != device_id);
        problems.tried.retain(|(device, _), _| device != device_id);
    }
}

// ---- Problems ---------------------------------------------------------------------

/// A problem to tell the person about: `<Feature> can't work: <reason>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProblemNotice {
    pub id: String,
    pub device: String,
    pub key: Key,
    pub blocker: Blocker,
}

/// Notification id of a problem.
pub(crate) fn problem_id(device: &str, key: Key, requirement: &str) -> String {
    format!("problem-{device}-{}-{requirement}", key.wire())
}

/// What the notification says of a feature.
pub(crate) fn feature_title(key: Key) -> &'static str {
    match key {
        Key::Screen => "Screen sharing",
        Key::Control => "Remote control",
        Key::Notifications => "Notifications",
        Key::Clipboard => "Clipboard",
        Key::Files => "Files",
        Key::Terminals => "Terminals",
        Key::Glide => "Glide",
        Key::Unlock => "Unlock",
        Key::Photos => "Photos",
        Key::Contacts => "Contacts",
        Key::Calls => "Calls",
        Key::Media => "Music controls",
        Key::Dnd => "Do Not Disturb",
        Key::KeepAwake => "Keep awake",
    }
}

#[derive(Debug, Default)]
pub(crate) struct Problems {
    shown: HashMap<(String, Key, String), (Instant, Blocker)>,
    tried: HashMap<(String, Key), Instant>,
}

impl Problems {
    /// The person went to `key` of `device`: a problem there is worth saying.
    pub(crate) fn note_tried(&mut self, device: &str, key: Key, now: Instant) {
        if self.tried.len() < MAX_ENTRIES {
            self.tried.insert((device.to_string(), key), now);
        }
    }

    /// The problems to post and the notification ids to withdraw, given what
    /// blocks now (`device`, `key`, blocker). One per `(feature,
    /// requirement)`; again only when its state changed or after [`REASK`];
    /// withdrawn when it clears. Waiting words (connecting, locked, an old
    /// build, the unknown) are not problems to raise.
    pub(crate) fn step(
        &mut self,
        now: Instant,
        current: &[(String, Key, Blocker)],
    ) -> (Vec<ProblemNotice>, Vec<String>) {
        self.tried
            .retain(|_, at| now.saturating_duration_since(*at) < TRIED);
        let live: Vec<&(String, Key, Blocker)> =
            current.iter().filter(|(_, _, b)| actionable(b)).collect();
        let gone: Vec<(String, Key, String)> = self
            .shown
            .keys()
            .filter(|(device, key, id)| {
                !live
                    .iter()
                    .any(|(d, k, b)| d == device && k == key && &b.id == id)
            })
            .cloned()
            .collect();
        let mut withdraw = Vec::new();
        for slot in gone {
            self.shown.remove(&slot);
            withdraw.push(problem_id(&slot.0, slot.1, &slot.2));
        }
        let mut post = Vec::new();
        for (device, key, blocker) in live {
            if !self.tried.contains_key(&(device.clone(), *key)) {
                continue;
            }
            let slot = (device.clone(), *key, blocker.id.clone());
            let due = match self.shown.get(&slot) {
                None => true,
                Some((at, seen)) => seen != blocker || now.saturating_duration_since(*at) >= REASK,
            };
            if due && self.shown.len() < MAX_ENTRIES {
                self.shown.insert(slot, (now, blocker.clone()));
                post.push(ProblemNotice {
                    id: problem_id(device, *key, &blocker.id),
                    device: device.clone(),
                    key: *key,
                    blocker: blocker.clone(),
                });
            }
        }
        (post, withdraw)
    }
}

static PROBLEMS: Mutex<Option<Problems>> = Mutex::new(None);

/// The person went to `key` of `device_id` (a page, a button): see [`Problems`].
pub(crate) fn note_tried(device_id: &str, key: Key) {
    lock(&PROBLEMS)
        .get_or_insert_with(Problems::default)
        .note_tried(device_id, key, Instant::now());
}

/// [`Problems::step`] on the process-wide tracker.
pub(crate) fn problems_step(
    current: &[(String, Key, Blocker)],
) -> (Vec<ProblemNotice>, Vec<String>) {
    lock(&PROBLEMS)
        .get_or_insert_with(Problems::default)
        .step(Instant::now(), current)
}

/// Whether `blocker` is a thing to act on (not a wait: connecting, locked,
/// an old build, the unknown).
fn actionable(blocker: &Blocker) -> bool {
    !matches!(
        blocker.kind,
        ReqKind::Link
            | ReqKind::Capability
            | ReqKind::Unknown
            | ReqKind::Locked
            | ReqKind::Unsupported
    )
}

/// "N things need attention" for the tray tooltip: how many distinct
/// blockers the paired devices have, and the first one in words.
pub(crate) fn attention(devices: &[super::device::DeviceView]) -> Option<String> {
    let mut seen: Vec<(&str, &str)> = Vec::new();
    let mut first: Option<String> = None;
    for device in devices.iter().filter(|d| d.trusted) {
        for (key, blocker) in device.blockers.iter().filter(|(_, b)| actionable(b)) {
            if seen.contains(&(device.id.as_str(), blocker.id.as_str())) {
                continue;
            }
            seen.push((&device.id, &blocker.id));
            if first.is_none() {
                let subject = match blocker.side {
                    crate::core::permissions::health::Side::Here => "this computer",
                    crate::core::permissions::health::Side::Peer => device.name.as_str(),
                };
                // The reason's words lean on the feature ("has this turned
                // off"): the tooltip names it, as the notification does.
                first = Some(format!(
                    "{}: {}",
                    feature_title(*key),
                    blocker.reason.words(subject)
                ));
            }
        }
    }
    let first = first?;
    Some(match seen.len() {
        1 => format!("1 thing needs attention · {first}"),
        n => format!("{n} things need attention · {first}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::permissions::health::{FixKind, Reason2, Side};

    fn dev(name: &str) -> String {
        format!("fixask-test-{name}")
    }

    fn req(key: &str, id: &str, fix: &str, n: u64) -> NetworkPacket {
        let mut p = NetworkPacket::new(PACKET_TYPE_FIX_REQUEST);
        p.set("f", key);
        p.set("id", id);
        p.set("fix", fix);
        p.set("n", n);
        p
    }

    fn answers(device: &str) -> Vec<(String, String, &'static str)> {
        answers_for(device)
            .into_iter()
            .map(|a| (a.f, a.id, a.a))
            .collect()
    }

    #[test]
    fn a_request_becomes_one_prompt_and_a_repeat_replaces_it() {
        let d = dev("dedupe");
        let t = Instant::now();
        let p = req("terminals", "terminal.access", "terminal:access", 1);
        assert_eq!(on_request_at(&d, &p, false, t), Received::Shown);
        assert_eq!(
            on_request_at(&d, &p, false, t + Duration::from_secs(2)),
            Received::Deduped
        );
        assert_eq!(
            on_request_at(&d, &p, false, t + Duration::from_secs(9)),
            Received::Shown
        );
        assert_eq!(prompts().iter().filter(|p| p.device == d).count(), 1);
        forget(&d);
    }

    #[test]
    fn unknown_or_unshowable_requests_are_answered_unsupported() {
        let d = dev("unsupported");
        let t = Instant::now();
        for (f, id, fix) in [
            ("bogus", "x", "terminal:access"),
            ("files", "x", "bogus:fix"),
            ("files", "os.listener", "open:listener"),
        ] {
            assert_eq!(
                on_request_at(&d, &req(f, id, fix, 5), false, t),
                Received::Unsupported
            );
        }
        let got = answers(&d);
        assert!(got.contains(&("bogus".into(), "x".into(), "unsupported")));
        assert!(got.contains(&("files".into(), "os.listener".into(), "unsupported")));
        assert!(prompts().iter().all(|p| p.device != d));
        // No nonce: nothing to answer with, only logged.
        let mut bare = req("files", "y", "open:privacy", 1);
        bare.body.remove("n");
        assert_eq!(on_request_at(&d, &bare, false, t), Received::Unsupported);
        forget(&d);
    }

    #[test]
    fn more_than_six_prompts_an_hour_are_answered_limited_not_dropped() {
        let d = dev("cap");
        let t = Instant::now();
        for n in 0..HOUR_CAP {
            let id = format!("r{n}");
            assert_eq!(
                on_request_at(&d, &req("glide", &id, "portal:restart", 1), false, t),
                Received::Shown
            );
        }
        assert_eq!(
            on_request_at(&d, &req("glide", "r9", "portal:restart", 77), false, t),
            Received::Capped
        );
        assert!(answers(&d).contains(&("glide".into(), "r9".into(), "limited")));
        forget(&d);
    }

    #[test]
    fn a_sensitive_fix_is_refused_while_locked_and_not_now_is_reported() {
        let d = dev("locked");
        let t = Instant::now();
        assert_eq!(
            on_request_at(
                &d,
                &req("terminals", "terminal.access", "terminal:access", 3),
                true,
                t
            ),
            Received::Locked
        );
        assert!(answers(&d).contains(&("terminals".into(), "terminal.access".into(), "declined")));
        assert!(prompts().iter().all(|p| p.device != d));
        // Not sensitive while locked is fine; Not now is an answer.
        assert_eq!(
            on_request_at(
                &d,
                &req("glide", "portal.input_capture", "portal:restart", 4),
                true,
                t
            ),
            Received::Shown
        );
        assert!(take_prompt(&d, Key::Glide, "portal.input_capture", true).is_some());
        assert!(answers(&d).contains(&("glide".into(), "portal.input_capture".into(), "declined")));
        assert!(take_prompt(&d, Key::Glide, "portal.input_capture", true).is_none());
        forget(&d);
    }

    #[test]
    fn asking_is_one_pending_then_manual_reasks_and_never_automatic_after_not_now() {
        let d = dev("asker");
        let t = Instant::now();
        let go = |manual, at| {
            ask_at(
                &d,
                Key::Notifications,
                "os.listener",
                Fix::OpenListener,
                manual,
                at,
                |_| true,
            )
        };
        assert_eq!(go(false, t), Ask::Sent);
        assert_eq!(go(true, t + Duration::from_secs(5)), Ask::Pending);
        // The phone says not now (the nonce is the one sent).
        let nonce = with_asked(|a| a.values().find(|_| true).unwrap().nonce);
        let mut report = NetworkPacket::new("desklink.permissions");
        report.set(
            "ans",
            serde_json::json!([{"f": "notifications", "id": "os.listener", "a": "declined", "n": nonce}]),
        );
        on_report(&d, &report);
        assert_eq!(
            outcome(&d, Key::Notifications, "os.listener", true),
            Some(Outcome::Declined)
        );
        assert_eq!(go(false, t + Duration::from_secs(900)), Ask::Limited);
        assert_eq!(go(true, t + Duration::from_secs(900)), Ask::Sent);
        // An answer to the older ask is ignored.
        on_report(&d, &report);
        assert_eq!(
            outcome(&d, Key::Notifications, "os.listener", true),
            Some(Outcome::Waiting)
        );
        // The requirement gone from its report is done.
        assert_eq!(
            outcome(&d, Key::Notifications, "os.listener", false),
            Some(Outcome::Allowed)
        );
        forget(&d);
    }

    #[test]
    fn a_fix_ask_with_no_link_goes_when_the_link_is_ready() {
        let d = dev("asker-queued");
        let asked = ask_at(
            &d,
            Key::Notifications,
            "os.listener",
            Fix::OpenListener,
            true,
            Instant::now(),
            |_| false,
        );
        assert_eq!(asked, Ask::Queued);
        let sent = std::cell::Cell::new(0);
        let send = |_: &NetworkPacket| {
            sent.set(sent.get() + 1);
            true
        };
        on_ready_with(&d, send);
        on_ready_with(&d, send);
        assert_eq!(sent.get(), 1, "once");
        assert_eq!(
            outcome(&d, Key::Notifications, "os.listener", true),
            Some(Outcome::Waiting)
        );
        forget(&d);
    }

    #[test]
    fn six_asks_an_hour_to_one_peer_is_the_most() {
        let d = dev("asker-cap");
        let t = Instant::now();
        for n in 0..HOUR_CAP {
            let id = format!("r{n}");
            assert_eq!(
                ask_at(&d, Key::Glide, &id, Fix::PortalRestart, true, t, |_| true),
                Ask::Sent
            );
        }
        assert_eq!(
            ask_at(&d, Key::Glide, "r9", Fix::PortalRestart, true, t, |_| true),
            Ask::Limited
        );
        forget(&d);
    }

    #[test]
    fn a_limited_answer_settles_the_ask_with_its_words() {
        let d = dev("limited-answer");
        ask_at(
            &d,
            Key::Glide,
            "x",
            Fix::PortalRestart,
            true,
            Instant::now(),
            |_| true,
        );
        let nonce = with_asked(|a| a.values().next().unwrap().nonce);
        let mut report = NetworkPacket::new("desklink.permissions");
        report.set(
            "ans",
            serde_json::json!([{"f": "*", "id": "x", "a": "limited", "n": nonce}]),
        );
        on_report(&d, &report);
        let notice = ask_notices(|_, _, _| true)
            .into_iter()
            .find(|n| n.device == d)
            .unwrap();
        assert_eq!(notice.outcome, Outcome::Limited);
        assert_eq!(
            ask_words(&notice, "Pixel").0,
            "Pixel has had too many asks; try again in a few minutes"
        );
        forget(&d);
    }

    #[test]
    fn the_answer_words_read_in_the_past() {
        assert_eq!(
            done_words("allow notification access"),
            "allowed notification access"
        );
        assert_eq!(
            done_words("turn on the DeskLink top bar extension"),
            "turned on the DeskLink top bar extension"
        );
        assert_eq!(done_words("something odd"), "fixed it");
    }

    fn blocker(id: &str, side: Side) -> Blocker {
        Blocker {
            id: id.into(),
            side,
            kind: ReqKind::Service,
            reason: Reason2::ServiceOff,
            fix: Some(Fix::OpenListener),
            action: FixKind::Ask,
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_tooltip_names_the_feature_a_problem_is_about() {
        let mut phone = crate::desk_menu::test_phone("a1", true);
        phone.name = "Pad".into();
        let mut off = blocker("glide-switch", Side::Peer);
        off.reason = Reason2::SwitchOff;
        phone.blockers = vec![
            (Key::Glide, off),
            (Key::Clipboard, blocker("svc", Side::Here)),
        ];
        assert_eq!(
            attention(&[phone]).as_deref(),
            Some("2 things need attention · Glide: Pad has this turned off")
        );
    }

    #[test]
    fn a_problem_is_told_once_after_a_try_again_on_change_or_after_five_minutes_and_withdrawn() {
        let mut p = Problems::default();
        let t = Instant::now();
        let cur = vec![(
            "d".to_string(),
            Key::Notifications,
            blocker("os.listener", Side::Peer),
        )];
        // Never tried: nothing.
        assert!(p.step(t, &cur).0.is_empty());
        p.note_tried("d", Key::Notifications, t);
        assert_eq!(p.step(t, &cur).0.len(), 1);
        assert!(p.step(t + Duration::from_secs(10), &cur).0.is_empty());
        let mut changed = cur.clone();
        changed[0].2.reason = Reason2::NotificationsOff;
        assert_eq!(p.step(t + Duration::from_secs(20), &changed).0.len(), 1);
        p.note_tried("d", Key::Notifications, t + Duration::from_secs(310));
        assert_eq!(p.step(t + Duration::from_secs(330), &changed).0.len(), 1);
        let (post, withdraw) = p.step(t + Duration::from_secs(340), &[]);
        assert!(post.is_empty());
        assert_eq!(
            withdraw,
            [problem_id("d", Key::Notifications, "os.listener")]
        );
        // A wait is not a problem.
        let mut wait = cur;
        wait[0].2.kind = ReqKind::Locked;
        p.note_tried("d", Key::Notifications, t + Duration::from_secs(350));
        assert!(p.step(t + Duration::from_secs(350), &wait).0.is_empty());
    }

    #[test]
    fn the_prompt_notices_post_once_and_withdraw_when_answered() {
        let d = dev("notices");
        on_request_at(
            &d,
            &req("glide", "portal.input_capture", "portal:restart", 1),
            false,
            Instant::now(),
        );
        let (new, _) = prompt_notices();
        assert!(new.iter().any(|p| p.device == d));
        assert!(prompt_notices().0.iter().all(|p| p.device != d));
        take_prompt(&d, Key::Glide, "portal.input_capture", false);
        let (_, gone) = prompt_notices();
        assert!(gone.contains(&prompt_id(&d, Key::Glide, "portal.input_capture")));
        forget(&d);
    }
}
