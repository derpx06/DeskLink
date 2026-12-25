//! A phone's calls and the dial pad: what is said, what each key does, and what may be dialled from here.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use super::messages::calls::shown_here;
use super::needs::can_send_feature;
use crate::device_links::contacts::Contact;
use crate::device_links::device::{CallState, CallStatus, DeviceView, PhoneCall};
use crate::device_links::packet::PACKET_TYPE_TELEPHONY_REQUEST;

/// "0:42", "12:05", "1:02:03".
pub(crate) fn timer_words(started_at_ms: i64, now_ms: i64) -> String {
    let seconds = (now_ms - started_at_ms).max(0) / 1000;
    let (hours, minutes, seconds) = (seconds / 3600, (seconds / 60) % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// What a key does on a call (`ringing`: one is ringing, `talking`: one is
/// up). Enter/A answer, Esc/D decline, S silence, M mute or unmute.
pub(crate) fn shortcut_action(
    key: &str,
    ringing: bool,
    talking: bool,
    muted: bool,
) -> Option<&'static str> {
    match (key.to_lowercase().as_str(), ringing, talking) {
        ("return" | "kp_enter" | "a", true, _) => Some("answer"),
        ("escape" | "d", true, _) => Some("decline"),
        ("s", true, _) => Some("silence"),
        ("m", false, true) => Some(if muted { "unmute" } else { "mute" }),
        _ => None,
    }
}

/// The key hint shown on a button's tooltip.
pub(crate) fn key_hint(action: &str) -> Option<&'static str> {
    match action {
        "answer" => Some("A or Enter"),
        "decline" => Some("D or Esc"),
        "silence" => Some("S"),
        "mute" | "unmute" => Some("M"),
        _ => None,
    }
}

/// Where the sound is, said once after Answer from here: the phone, unless
/// its calls are on this computer over Bluetooth (`here`). `movable`: there is
/// a Talk here to choose.
pub(crate) fn audio_hint(
    answered_here: bool,
    state: CallState,
    here: bool,
    movable: bool,
) -> Option<&'static str> {
    if state != CallState::Talking {
        None
    } else if here {
        Some("The sound is on this computer.")
    } else {
        answered_here.then_some(if movable {
            "Talk on your phone, or choose Talk here."
        } else {
            "Talk on your phone."
        })
    }
}

/// "Call ended, 2:31" for a call that was up; `None` when it never was.
pub(crate) fn ended_summary(
    call: &PhoneCall,
    ready: bool,
    phone: &str,
    now_ms: i64,
) -> Option<String> {
    let started = call
        .started_at
        .filter(|_| call.state == CallState::Talking)?;
    Some(if ready {
        format!("Call ended, {}", timer_words(started, now_ms))
    } else {
        format!("Lost contact with {phone} during the call")
    })
}

/// Whether a ringing call plays the soft sound here.
pub(crate) fn should_ring(ring_setting: bool, shown: bool, banners_shown: Option<bool>) -> bool {
    ring_setting && shown && banners_shown != Some(false)
}

/// The line under the caller, cut around its timer: the words, since when it runs, and the words after it.
pub(crate) fn detail(phone: &str, status: &CallStatus) -> (String, Option<i64>, String) {
    let call = status.primary();
    let (lead, since) = match call.state {
        CallState::Ringing if call.incoming => (format!("Incoming call on {phone}"), None),
        CallState::Ringing | CallState::Dialing => (format!("Calling from {phone}…"), None),
        CallState::Held => (format!("On hold on {phone}"), None),
        CallState::Talking => ("On a call".to_string(), call.started_at),
    };
    let mut rest = String::new();
    // The name is the headline; the number goes here when both came.
    if let (Some(_), Some(number)) = (&call.contact_name, &call.number) {
        // Never broken in the middle: it goes whole to the next line.
        let number = number.replace(' ', "\u{a0}").replace('-', "\u{2011}");
        rest.push_str(&format!(" · {number}"));
    }
    if status.muted && call.state != CallState::Ringing {
        rest.push_str(" · muted");
    }
    if status.silenced && call.state == CallState::Ringing {
        rest.push_str(" · silenced");
    }
    (lead, since, rest)
}

/// The line under the caller: what the call is doing.
pub(crate) fn detail_words(phone: &str, status: &CallStatus, now_ms: i64) -> String {
    let (lead, since, rest) = detail(phone, status);
    let timer = since.map(|since| format!(" · {}", timer_words(since, now_ms)));
    lead + &timer.unwrap_or_default() + &rest
}

/// What a call button is for the eye: Answer has its own green, Decline and End are the red ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Look {
    Answer,
    End,
    Plain,
}

/// The buttons a call offers now: (action, label, look). The words are
/// exactly Silence, Decline, Answer, Mute, Unmute and End (`UI-REDESIGN.md`
/// 3.18).
pub(crate) fn buttons(status: &CallStatus) -> Vec<(&'static str, &'static str, Look)> {
    if ringing_here(status.primary()) {
        let mut buttons = vec![
            ("answer", "Answer", Look::Answer),
            ("decline", "Decline", Look::End),
        ];
        if !status.silenced {
            buttons.push(("silence", "Silence", Look::Plain));
        }
        return buttons;
    }
    let mute = if status.muted {
        ("unmute", "Unmute", Look::Plain)
    } else {
        ("mute", "Mute", Look::Plain)
    };
    vec![mute, ("end", "End", Look::End)]
}

/// Notices when a call that was up is over, to say how it ended.
#[derive(Debug, Default)]
pub(crate) struct Ends {
    /// Each phone's last live call.
    live: BTreeMap<String, PhoneCall>,
}

impl Ends {
    /// The calls over since the last look, each with its words: its length, or that contact was lost.
    pub(crate) fn look(&mut self, devices: &[DeviceView], now_ms: i64) -> Vec<(PhoneCall, String)> {
        let mut over = Vec::new();
        for device in devices.iter().filter(|device| device.trusted) {
            let ready = device.feature_transport_ready;
            let live = (device.call_status.as_ref())
                .map(CallStatus::primary)
                .filter(|call| call.state == CallState::Talking && call.started_at.is_some())
                .filter(|_| ready);
            if let Some(call) = live {
                self.live.insert(device.id.clone(), call.clone());
            } else if device.call_status.is_none() || !ready {
                if let Some(call) = self.live.remove(&device.id) {
                    if let Some(words) = ended_summary(&call, ready, &device.name, now_ms) {
                        over.push((call, words));
                    }
                }
            }
        }
        over
    }
}

/// What is asked before a number is called, or a message to it is opened: the title, the words and the yes.
pub(crate) fn question(number: &str, phone: &str, action: &str) -> (String, String, &'static str) {
    if action == "message" {
        return (
            format!("Message {number}?"),
            format!("{phone} opens a message to this number."),
            "Message",
        );
    }
    let warning = if crate::device_links::calls::looks_premium(number) {
        " This looks like a premium-rate number and may cost extra."
    } else {
        ""
    };
    (
        format!("Call {number}?"),
        format!("{phone} places the call.{warning}"),
        "Call",
    )
}

/// Why nobody can call when [`pick_phone`] found none.
pub(crate) fn nobody(devices: &[DeviceView], wanted: Option<&str>) -> String {
    match wanted.and_then(|id| devices.iter().find(|device| device.id == id)) {
        Some(device) if device.feature_transport_ready => {
            format!("{} does not take calls from here.", device.name)
        }
        Some(device) => format!(
            "{} cannot place calls right now. Check that it is connected.",
            device.name
        ),
        None => "Connect a phone with DeskLink to make calls from this computer.".to_string(),
    }
}

/// "Talk here" on a call that is up or being made, while its sound is on the
/// phone. Not while it rings: answering comes first.
pub(crate) fn offers_talk_here(state: CallState, here: bool, no_calls: bool) -> bool {
    matches!(state, CallState::Talking | CallState::Dialing) && !here && !no_calls
}

pub(crate) fn ringing_here(call: &PhoneCall) -> bool {
    call.incoming && call.state == CallState::Ringing
}

/// The phone with a call to show: one ringing first.
/// "Show calls on this computer" (Settings, Calls): off hides the card, the
/// bar and the ring notification, and the phone just rings.
pub(crate) fn calling(devices: &[DeviceView]) -> Option<&DeviceView> {
    if !shown_here() {
        return None;
    }
    let live = || {
        devices
            .iter()
            .filter(|device| device.trusted && device.feature_transport_ready)
            .filter(|device| device.call_status.is_some())
    };
    live()
        .find(|device| {
            device
                .call_status
                .as_ref()
                .is_some_and(|status| status.ringing().is_some())
        })
        .or_else(|| live().next())
}

/// Whether a call confirmation may open now: not while one is open, and not
/// within [`DIAL_ASK_EVERY`] of the last (a web page looping `tel:` links
/// must not stack dialogs or keep the window raised).
pub(crate) fn may_ask_to_dial(open: bool, last: Option<Instant>, now: Instant) -> bool {
    !open && last.is_none_or(|last| now.duration_since(last) >= DIAL_ASK_EVERY)
}

pub(crate) const DIAL_ASK_EVERY: Duration = Duration::from_secs(3);

/// What becomes of a request to ask about `number`.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Admit {
    Ask(String),
    NotANumber,
    /// An emergency number: never from here.
    Refused(&'static str),
    Throttled,
    /// A question is on screen already.
    Open,
}

/// The number is checked FIRST, so a request that is not a number costs
/// nothing and cannot lock out a real one; only an accepted request counts.
pub(crate) fn admit(number: &str, open: bool, last: Option<Instant>, now: Instant) -> Admit {
    let Some(number) = crate::device_links::calls::dial_number(number) else {
        return Admit::NotANumber;
    };
    if let Some(why) = crate::device_links::calls::dial_refusal(&number) {
        return Admit::Refused(why);
    }
    if open {
        Admit::Open
    } else if !may_ask_to_dial(open, last, now) {
        Admit::Throttled
    } else {
        Admit::Ask(number)
    }
}

/// The phone a call or message goes out from: with `wanted`, that phone (or
/// none: a contact belongs to its phone); without, the first that can, by
/// name then id, so the choice is the same every time.
pub(crate) fn pick_phone(mut devices: Vec<DeviceView>, wanted: Option<&str>) -> Option<DeviceView> {
    devices.retain(|device| {
        device.trusted
            && device.feature_transport_ready
            && wanted.is_none_or(|id| id == device.id)
            && can_send_feature(device, PACKET_TYPE_TELEPHONY_REQUEST)
    });
    devices.sort_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
    devices.into_iter().next()
}

/// What a throttled request is told.
pub(crate) const TOO_MANY_CALLS: &str = "Too many calls: wait a few seconds";

/// The longest number the field takes (`calls::dial_number` allows 24 digits).
pub(crate) const MAX_CHARS: usize = 32;

pub(crate) const KEYS: [&str; 12] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "*", "0", "#"];

/// `text` after pressing `key`: `*` and `#` are never added (the phone
/// would run them as codes), a `+` only first.
pub(crate) fn press(text: &str, key: &str) -> String {
    let allowed = match key {
        "+" => text.is_empty(),
        _ => key.len() == 1 && key.chars().all(|c| c.is_ascii_digit()),
    };
    if !allowed || text.chars().count() >= MAX_CHARS {
        return text.to_string();
    }
    format!("{text}{key}")
}

/// Contacts whose name or number holds `query`: up to `limit` (name, number).
pub(crate) fn suggestions(
    contacts: &[Contact],
    query: &str,
    limit: usize,
) -> Vec<(String, String)> {
    let query = query.trim().to_lowercase();
    let digits: String = query.chars().filter(char::is_ascii_digit).collect();
    if query.is_empty() {
        return Vec::new();
    }
    contacts
        .iter()
        .filter_map(|contact| {
            let by_name = contact.name.to_lowercase().contains(&query);
            contact
                .phones
                .iter()
                .find(|phone| {
                    by_name
                        || (!digits.is_empty()
                            && phone
                                .number
                                .chars()
                                .filter(char::is_ascii_digit)
                                .collect::<String>()
                                .contains(&digits))
                })
                .map(|phone| (contact.name.clone(), phone.number.clone()))
        })
        .take(limit)
        .collect()
}

/// The phone a number dialled from `selected`'s pad goes to. One out of that
/// phone's contacts or recents goes to it alone (`confirm_dial` says so if it
/// cannot call); one typed by hand may go to `able`, a phone that can.
pub(crate) fn dial_with(
    number: &str,
    selected: Option<&str>,
    contacts: &[Contact],
    recents: &[String],
    able: Option<String>,
) -> Option<String> {
    let digits = |text: &str| {
        text.chars()
            .filter(char::is_ascii_digit)
            .collect::<String>()
    };
    let typed = digits(number);
    let theirs = contacts
        .iter()
        .flat_map(|contact| &contact.phones)
        .map(|phone| &phone.number)
        .chain(recents)
        .any(|known| digits(known) == typed);
    selected.filter(|_| theirs).map(str::to_string).or(able)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_links::contacts::Phone;

    fn status(state: CallState, incoming: bool, muted: bool) -> CallStatus {
        CallStatus {
            calls: vec![PhoneCall {
                call_id: "1".into(),
                state,
                contact_name: Some("Alice".into()),
                number: Some("+1 555 0100".into()),
                started_at: Some(1_000),
                incoming,
            }],
            muted,
            silenced: false,
        }
    }

    fn contact(name: &str, number: &str) -> Contact {
        Contact {
            uid: name.into(),
            name: name.into(),
            phones: vec![Phone {
                kind: String::new(),
                number: number.into(),
            }],
            emails: vec![],
            org: None,
            note: None,
            photo: None,
        }
    }

    #[test]
    fn a_junk_request_never_uses_up_the_allowance_and_a_throttled_one_says_so() {
        let now = Instant::now();
        assert_eq!(admit("evil;rm", false, None, now), Admit::NotANumber);
        // Junk right after a real ask is still "not a number", not "throttled".
        assert_eq!(
            admit("+1 555 0100", false, Some(now), now),
            Admit::Throttled
        );
        assert_eq!(admit("junk", false, Some(now), now), Admit::NotANumber);
        assert_eq!(
            admit("+1 555 0100", false, None, now),
            Admit::Ask("+15550100".into())
        );
        assert_eq!(
            admit("+1 555 0100", false, Some(now), now + DIAL_ASK_EVERY),
            Admit::Ask("+15550100".into())
        );
        assert_eq!(admit("+1 555 0100", true, None, now), Admit::Open);
        assert!(TOO_MANY_CALLS.starts_with("Too many calls"));
    }

    #[test]
    fn the_timer_reads_minutes_then_hours() {
        assert_eq!(timer_words(1_000, 1_000), "0:00");
        assert_eq!(timer_words(0, 65_000), "1:05");
        assert_eq!(timer_words(0, 3_723_000), "1:02:03");
        assert_eq!(
            timer_words(5_000, 1_000),
            "0:00",
            "a clock skew never goes negative"
        );
    }

    #[test]
    fn the_detail_line_says_what_the_call_is_doing() {
        assert_eq!(
            detail_words("Pixel", &status(CallState::Ringing, true, false), 0),
            "Incoming call on Pixel · +1\u{a0}555\u{a0}0100"
        );
        assert_eq!(
            detail_words("Pixel", &status(CallState::Talking, true, true), 66_000),
            "On a call · 1:05 · +1\u{a0}555\u{a0}0100 · muted"
        );
        assert_eq!(
            detail_words("Pixel", &status(CallState::Dialing, false, false), 0),
            "Calling from Pixel… · +1\u{a0}555\u{a0}0100"
        );
    }

    /// A call confirmation does not open over another, nor again within three
    /// seconds of the last: a page looping `tel:` links cannot stack dialogs.
    #[test]
    fn a_call_confirmation_never_stacks_and_is_rate_limited() {
        let now = Instant::now();
        assert!(may_ask_to_dial(false, None, now));
        assert!(!may_ask_to_dial(true, None, now), "one at a time");
        assert!(!may_ask_to_dial(
            false,
            Some(now),
            now + Duration::from_secs(1)
        ));
        assert!(may_ask_to_dial(false, Some(now), now + DIAL_ASK_EVERY));
    }

    #[test]
    fn keys_map_to_the_call_actions() {
        assert_eq!(
            shortcut_action("Return", true, false, false),
            Some("answer")
        );
        assert_eq!(shortcut_action("a", true, false, false), Some("answer"));
        assert_eq!(
            shortcut_action("Escape", true, false, false),
            Some("decline")
        );
        assert_eq!(shortcut_action("D", true, false, false), Some("decline"));
        assert_eq!(shortcut_action("s", true, false, false), Some("silence"));
        assert_eq!(shortcut_action("m", false, true, false), Some("mute"));
        assert_eq!(shortcut_action("m", false, true, true), Some("unmute"));
        // Nothing ringing: Enter and Esc leave the call alone.
        assert_eq!(shortcut_action("Return", false, true, false), None);
        assert_eq!(shortcut_action("Escape", false, true, false), None);
        assert_eq!(shortcut_action("a", false, false, false), None);
    }

    #[test]
    fn the_audio_hint_says_where_the_sound_of_a_call_is() {
        assert!(audio_hint(true, CallState::Talking, false, true)
            .is_some_and(|h| h.starts_with("Talk on your phone")));
        assert_eq!(audio_hint(false, CallState::Talking, false, true), None);
        assert_eq!(audio_hint(true, CallState::Ringing, true, true), None);
        assert!(audio_hint(false, CallState::Talking, true, true)
            .is_some_and(|h| h.contains("on this computer")));
    }

    #[test]
    fn a_call_can_be_brought_here_until_it_is_here() {
        assert!(offers_talk_here(CallState::Talking, false, false));
        assert!(offers_talk_here(CallState::Dialing, false, false));
        assert!(!offers_talk_here(CallState::Ringing, false, false));
        assert!(!offers_talk_here(CallState::Talking, true, false));
        assert!(!offers_talk_here(CallState::Talking, false, true));
    }

    #[test]
    fn a_call_that_was_up_ends_with_its_length_or_lost_contact() {
        let mut call = PhoneCall {
            call_id: "1".into(),
            state: CallState::Talking,
            contact_name: None,
            number: None,
            started_at: Some(1_000),
            incoming: true,
        };
        assert_eq!(
            ended_summary(&call, true, "Pixel", 1_000 + 151_000).as_deref(),
            Some("Call ended, 2:31")
        );
        assert_eq!(
            ended_summary(&call, false, "Pixel", 5_000).as_deref(),
            Some("Lost contact with Pixel during the call")
        );
        call.state = CallState::Ringing;
        assert_eq!(ended_summary(&call, true, "Pixel", 5_000), None);
    }

    #[test]
    fn the_ring_is_quiet_in_do_not_disturb_and_when_off() {
        assert!(should_ring(true, true, Some(true)));
        assert!(should_ring(true, true, None), "no such setting: not DND");
        assert!(!should_ring(true, true, Some(false)));
        assert!(!should_ring(false, true, Some(true)));
        assert!(!should_ring(true, false, Some(true)));
    }

    #[test]
    fn keys_add_digits_and_never_codes() {
        assert_eq!(press("12", "3"), "123");
        assert_eq!(press("12", "*"), "12");
        assert_eq!(press("12", "#"), "12");
        assert_eq!(press("", "+"), "+");
        assert_eq!(press("1", "+"), "1");
        assert_eq!(press(&"1".repeat(MAX_CHARS), "2").len(), MAX_CHARS);
    }

    /// One phone's contacts and recents never go out through another.
    #[test]
    fn a_number_from_one_phone_is_not_dialled_through_another() {
        let book = [contact("Alice", "+1 555 0100")];
        let recents = ["555-0199".to_string()];
        let b = || Some("b".to_string());
        // `a` is selected and cannot call; `b` can.
        for number in ["+15550100", "5550199"] {
            assert_eq!(
                dial_with(number, Some("a"), &book, &recents, b()).as_deref(),
                Some("a"),
                "{number}"
            );
        }
        assert_eq!(dial_with("12345", Some("a"), &book, &recents, b()), b());
    }

    #[test]
    fn suggestions_match_names_and_digits() {
        let book = [
            contact("Alice Ng", "+1 555 0100"),
            contact("Bob", "555-0199"),
        ];
        assert_eq!(
            suggestions(&book, "ali", 4),
            [("Alice Ng".into(), "+1 555 0100".into())]
        );
        assert_eq!(suggestions(&book, "0199", 4).len(), 1);
        assert_eq!(suggestions(&book, "555", 1).len(), 1);
        assert!(suggestions(&book, "", 4).is_empty());
        assert!(suggestions(&book, "zed", 4).is_empty());
    }

    #[test]
    fn a_ringing_call_offers_answer_and_a_live_one_mute_and_end() {
        let actions = |status: &CallStatus| -> Vec<&str> {
            buttons(status)
                .into_iter()
                .map(|(action, ..)| action)
                .collect()
        };
        assert_eq!(
            actions(&status(CallState::Ringing, true, false)),
            ["answer", "decline", "silence"]
        );
        assert_eq!(
            actions(&status(CallState::Talking, true, false)),
            ["mute", "end"]
        );
        assert_eq!(
            actions(&status(CallState::Talking, true, true)),
            ["unmute", "end"]
        );
        assert_eq!(
            actions(&status(CallState::Ringing, false, false)),
            ["mute", "end"],
            "an outgoing call ringing the other end is not answered here"
        );
        let mut silenced = status(CallState::Ringing, true, false);
        silenced.silenced = true;
        assert_eq!(actions(&silenced), ["answer", "decline"]);
    }

    #[test]
    fn a_call_is_said_to_be_over_once() {
        let info = crate::device_links::device_info::DeviceInfo::local("p".into(), "Pixel".into());
        let mut device = DeviceView::from_info(&info, "192.168.1.9".into(), true);
        device.trusted = true;
        device.feature_transport_ready = true;
        let mut ends = Ends::default();
        device.call_status = Some(status(CallState::Ringing, true, false));
        assert!(ends.look(&[device.clone()], 5_000).is_empty());
        device.call_status = None;
        assert!(
            ends.look(&[device.clone()], 5_000).is_empty(),
            "never answered"
        );
        device.call_status = Some(status(CallState::Talking, true, false));
        assert!(ends.look(&[device.clone()], 5_000).is_empty());
        device.call_status = None;
        let over = ends.look(&[device.clone()], 43_000);
        assert_eq!(over[0].1, "Call ended, 0:42");
        assert!(ends.look(&[device], 44_000).is_empty());
    }

    #[test]
    fn the_question_names_the_phone_and_warns_of_a_dear_number() {
        let (title, words, yes) = question("+15550100", "Pixel", "dial");
        assert_eq!(
            (title.as_str(), words.as_str(), yes),
            ("Call +15550100?", "Pixel places the call.", "Call")
        );
        assert!(question("19005550100", "Pixel", "dial")
            .1
            .contains("premium-rate"));
        assert!(question("+15550100", "Pixel", "message")
            .1
            .starts_with("Pixel opens a message"));
    }
}
