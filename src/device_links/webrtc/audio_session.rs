//! Sound both ways (F1 A2), desk side: who sends sound to whom.
//!
//! One session per direction per phone. The requester is the one who hears:
//! the phone asks for the desk's sound with `audio-request {desk-to-phone}`,
//! the desk asks for the phone's with `audio-request {phone-to-desk}`. The
//! sender answers `audio-ready` once sound flows, or `audio-denied`. Either
//! side ends one with `audio-stop`; a new request replaces a live one
//! (`audio-stop {replaced}`). Messages carry their own sequence, outside the screen session.

use std::collections::HashMap;
use std::sync::Mutex;

use super::audio::Source;
use super::remote_session::{ControlKind, ControlMessage};

pub(crate) const DESK_TO_PHONE: &str = "desk-to-phone";
pub(crate) const PHONE_TO_DESK: &str = "phone-to-desk";
/// Between two desktops the legacy labels name nobody: `you` on a request
/// ("send me your sound") and `me` on `audio-ready` ("this is my sound")
/// say it from the sender's side, as `screenOf` does. A phone or an unknown
/// peer gets the legacy labels.
/// The `audio-stop` reason when the share the sound went with ends.
pub(crate) const SCREEN_SHARE_ENDED: &str = "screen-share-ended";
pub(crate) const YOU: &str = "you";
pub(crate) const ME: &str = "me";

fn legacy(device_id: &str) -> bool {
    crate::device_links::caps::legacy_peer(device_id)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Session {
    pub(crate) id: String,
    pub(crate) source: Source,
    /// Sound flows (else asked, waiting).
    pub(crate) live: bool,
    /// Started while a screen share was live: it ends with the share, and is
    /// the one audio path of that share.
    pub(crate) with_screen: bool,
}

#[derive(Debug, Default)]
struct Phone {
    /// This computer's sound going to the phone.
    sending: Option<Session>,
    /// The phone's sound coming here.
    hearing: Option<Session>,
    sequence: i64,
    /// A screen share with this peer is live (either direction).
    screen_live: bool,
    /// The viewer's mute button for the received sound.
    muted: bool,
}

static SESSIONS: Mutex<Option<HashMap<String, Phone>>> = Mutex::new(None);

fn with<R>(device_id: &str, run: impl FnOnce(&mut Phone) -> R) -> Option<R> {
    SESSIONS.lock().ok().map(|mut sessions| {
        run(sessions
            .get_or_insert_with(HashMap::new)
            .entry(device_id.to_string())
            .or_default())
    })
}

pub(crate) fn source_name(source: Source) -> &'static str {
    match source {
        Source::System => "system",
        Source::Mic => "mic",
    }
}

/// `None` for a source this build does not know (a newer phone's): the
/// request is answered "unsupported".
fn parse_source(source: Option<&str>) -> Option<Source> {
    match source {
        None | Some("system") => Some(Source::System),
        Some("mic") => Some(Source::Mic),
        Some(_) => None,
    }
}

/// Both directions, for the window and the tray.
pub(crate) fn status(device_id: &str) -> (Option<Session>, Option<Session>) {
    with(device_id, |phone| {
        (phone.sending.clone(), phone.hearing.clone())
    })
    .unwrap_or_default()
}

/// Whether this computer's microphone is going to `device_id`, or about to.
pub(crate) fn sends_microphone(device_id: &str) -> bool {
    (status(device_id).0).is_some_and(|session| session.source == Source::Mic)
}

/// The sound switches that are on for `device_id`, as `DaemonCommand::Sound`
/// names them: what "End" turns off.
pub(crate) fn switches_on(device_id: &str) -> Vec<&'static str> {
    let (sending, hearing) = status(device_id);
    let hearing = hearing.map(|session| match session.source {
        Source::Mic => "phone-mic",
        Source::System => "phone-sound",
    });
    (sending.map(|_| "desk-sound").into_iter())
        .chain(hearing)
        .collect()
}

/// Builds a message: kind, session id, sequence.
pub(crate) type Build<'a> = &'a dyn Fn(ControlKind, &str, i64) -> ControlMessage;

fn message(phone: &mut Phone, build: Build, kind: ControlKind, id: &str) -> ControlMessage {
    phone.sequence += 1;
    build(kind, id, phone.sequence)
}

fn stop_message(phone: &mut Phone, build: Build, id: &str, reason: &str) -> ControlMessage {
    let mut stop = message(phone, build, ControlKind::AudioStop, id);
    stop.reason = Some(reason.to_string());
    stop
}

/// The desk asks to hear the phone (`system` or `mic`): the messages to
/// send, a live session's replacement first.
///
/// `with_screen`: this is the share's own sound (it ends with the share); a
/// person's toggle passes false, so the share ending does not end it.
pub(crate) fn ask_phone(
    device_id: &str,
    source: Source,
    with_screen: bool,
    build: Build,
) -> Vec<ControlMessage> {
    with(device_id, |phone| {
        let mut out = Vec::new();
        if let Some(old) = phone.hearing.take() {
            out.push(stop_message(phone, build, &old.id, "replaced"));
        }
        let id = uuid::Uuid::new_v4().to_string();
        let mut request = message(phone, build, ControlKind::AudioRequest, &id);
        request.audio_direction = Some(
            if legacy(device_id) {
                PHONE_TO_DESK
            } else {
                YOU
            }
            .to_string(),
        );
        request.source = Some(source_name(source).to_string());
        phone.hearing = Some(Session {
            id,
            source,
            live: false,
            with_screen: with_screen && phone.screen_live,
        });
        out.push(request);
        out
    })
    .unwrap_or_default()
}

/// The desk offers its own sound to the phone unasked (contract A2: "the
/// desk starts sending its own audio"): a new sending session. Returns its
/// id and a replaced session's stop.
pub(crate) fn offer_desk_sound(
    device_id: &str,
    with_screen: bool,
    build: Build,
) -> (String, Option<ControlMessage>) {
    with(device_id, |phone| {
        let replaced = phone
            .sending
            .take()
            .map(|old| stop_message(phone, build, &old.id, "replaced"));
        let id = uuid::Uuid::new_v4().to_string();
        phone.sending = Some(Session {
            id: id.clone(),
            source: Source::System,
            live: false,
            with_screen: with_screen && phone.screen_live,
        });
        (id, replaced)
    })
    .unwrap_or_default()
}

/// The `audio-ready` for a sending session that just started; `None` when
/// it was ended or replaced meanwhile.
pub(crate) fn sending_started(device_id: &str, id: &str, build: Build) -> Option<ControlMessage> {
    with(device_id, |phone| {
        let session = phone.sending.as_mut().filter(|session| session.id == id)?;
        session.live = true;
        let source = session.source;
        let mut ready = message(phone, build, ControlKind::AudioReady, id);
        ready.audio_direction =
            Some(if legacy(device_id) { DESK_TO_PHONE } else { ME }.to_string());
        ready.source = Some(source_name(source).to_string());
        ready.sample_rate = Some(48_000);
        ready.channels = Some(2);
        Some(ready)
    })
    .flatten()
}

/// A sending session that could not start: the denial to send.
pub(crate) fn sending_failed(device_id: &str, id: &str, build: Build) -> ControlMessage {
    deny(device_id, id, "unsupported", build)
}

fn deny(device_id: &str, id: &str, reason: &str, build: Build) -> ControlMessage {
    with(device_id, |phone| {
        if phone
            .sending
            .as_ref()
            .is_some_and(|session| session.id == id)
        {
            phone.sending = None;
        }
        let mut denied = message(phone, build, ControlKind::AudioDenied, id);
        denied.reason = Some(reason.to_string());
        denied
    })
    .unwrap_or_else(|| build(ControlKind::AudioDenied, id, 1))
}

/// Ends one direction here: the `audio-stop` to send, if one was running.
pub(crate) fn stop(device_id: &str, sending: bool, build: Build) -> Option<ControlMessage> {
    stop_because(device_id, sending, "stopped", build)
}

/// [`stop`], telling the peer why (`unavailable`: this side could not play it).
pub(crate) fn stop_because(
    device_id: &str,
    sending: bool,
    reason: &str,
    build: Build,
) -> Option<ControlMessage> {
    with(device_id, |phone| {
        let ended = if sending {
            phone.sending.take()
        } else {
            phone.hearing.take()
        }?;
        Some(stop_message(phone, build, &ended.id, reason))
    })
    .flatten()
}

/// A screen share with `device_id` is live: sound started now ends with it.
pub(crate) fn begin_screen(device_id: &str) {
    with(device_id, |phone| phone.screen_live = true);
}

/// What ending the share's sound did.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct ScreenSoundEnded {
    /// This computer's sound to the peer ended: stop the capture.
    pub(crate) sending: bool,
    /// The peer's sound here ended: stop the playback.
    pub(crate) hearing: bool,
    /// The `audio-stop`s to send.
    pub(crate) messages: Vec<ControlMessage>,
}

/// The share ended: its sound (and only that) ends with it. A sound the
/// person started apart from any screen goes on.
pub(crate) fn end_screen(device_id: &str, build: Build) -> ScreenSoundEnded {
    with(device_id, |phone| {
        phone.screen_live = false;
        let mut ended = ScreenSoundEnded::default();
        if phone.sending.as_ref().is_some_and(|s| s.with_screen) {
            let old = phone.sending.take().expect("checked");
            ended.sending = true;
            ended
                .messages
                .push(stop_message(phone, build, &old.id, SCREEN_SHARE_ENDED));
        }
        if phone.hearing.as_ref().is_some_and(|s| s.with_screen) {
            let old = phone.hearing.take().expect("checked");
            ended.hearing = true;
            ended
                .messages
                .push(stop_message(phone, build, &old.id, SCREEN_SHARE_ENDED));
        }
        ended
    })
    .unwrap_or_default()
}

/// The viewer's mute button: the received sound is silenced, not ended.
pub(crate) fn set_muted(device_id: &str, muted: bool) {
    with(device_id, |phone| phone.muted = muted);
}

pub(crate) fn muted(device_id: &str) -> bool {
    with(device_id, |phone| phone.muted).unwrap_or(false)
}

/// Whether the phone's sound (not its microphone) is asked for or plays here.
pub(crate) fn hearing_system(device_id: &str) -> bool {
    status(device_id)
        .1
        .is_some_and(|session| session.source == Source::System)
}

/// Whether this computer's sound (not its microphone) goes to the phone.
pub(crate) fn sending_system(device_id: &str) -> bool {
    status(device_id)
        .0
        .is_some_and(|session| session.source == Source::System)
}

/// The peer went: everything ends, silently.
pub(crate) fn end_all(device_id: &str) {
    if let Ok(mut sessions) = SESSIONS.lock() {
        if let Some(sessions) = sessions.as_mut() {
            sessions.remove(device_id);
        }
    }
}

/// Forgets one direction only: the other may still be flowing, and what is
/// forgotten can no longer be turned off.
pub(crate) fn end_one(device_id: &str, sending: bool) {
    with(device_id, |phone| {
        if sending {
            phone.sending = None;
        } else {
            phone.hearing = None;
        }
    });
}

/// Phones whose live sound ended because their connection was rebuilt, not
/// yet told to the person.
static DROPPED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The connection was rebuilt: [`end_all`], remembering (for the person) a
/// phone whose sound was flowing. Nothing resumes by itself.
pub(crate) fn end_all_dropped(device_id: &str) {
    let live = status(device_id)
        .0
        .into_iter()
        .chain(status(device_id).1)
        // A screen's own sound comes back with the screen.
        .any(|session| session.live && !session.with_screen);
    end_all(device_id);
    if live {
        if let Ok(mut dropped) = DROPPED.lock() {
            if !dropped.iter().any(|id| id == device_id) {
                dropped.push(device_id.to_string());
            }
        }
    }
}

/// Devices whose screen's sound could not be played, already told.
static NO_SOUND_TOLD: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Whether the person should be told that what is being heard could not be
/// played (ask before the session is stopped). Always for sound they asked
/// for; a screen's own sound is asked for again on every reconnect, so that is
/// told once while DeskLink runs (System check keeps saying it).
pub(crate) fn failure_is_news(device_id: &str) -> bool {
    if !status(device_id)
        .1
        .is_some_and(|session| session.with_screen)
    {
        return true;
    }
    let Ok(mut told) = NO_SOUND_TOLD.lock() else {
        return true;
    };
    let news = !told.iter().any(|id| id == device_id);
    if news {
        told.push(device_id.to_string());
    }
    news
}

/// The phones [`end_all_dropped`] noted since the last call.
pub(crate) fn take_dropped() -> Vec<String> {
    DROPPED
        .lock()
        .map(|mut dropped| std::mem::take(&mut *dropped))
        .unwrap_or_default()
}

/// What a phone's `audio-*` message asks of this desk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Step {
    /// Start sending `source`, then answer with `sending_started(id)`;
    /// `replaced` is the session it replaces (stop that first).
    Send {
        id: String,
        source: Source,
        replaced: Option<String>,
    },
    /// Refuse it with this message.
    Deny(Box<ControlMessage>),
    /// Play what arrives (to the speakers, or as the microphone for `mic`).
    Hear(Source),
    /// The person started it on the phone: this computer asks for it, as if
    /// the switch had been turned on here.
    Ask(Source),
    /// Stop sending this computer's sound; `Some(reason)` when the phone
    /// refused it (`audio-denied`).
    StopSending(Option<String>),
    /// Stop playing the phone's; `Some(reason)` when the phone refused or
    /// ended it.
    StopHearing(Option<String>),
    Ignored,
}

/// A phone's `audio-*` message. `mic_allowed`: the desk's setting that lets
/// a phone hear this computer's microphone.
pub(crate) fn handle(
    device_id: &str,
    message: &ControlMessage,
    mic_allowed: bool,
    build: Build,
) -> Step {
    let id = message.remote_session_id.as_str();
    match message.kind {
        ControlKind::AudioRequest => {
            let Some(source) = parse_source(message.source.as_deref()) else {
                return Step::Deny(Box::new(deny(device_id, id, "unsupported", build)));
            };
            // "Hear me": a phone whose person tapped "Play this phone's sound
            // on <computer>". A build from before it refuses, in words.
            if message.audio_direction.as_deref() == Some(PHONE_TO_DESK) && legacy(device_id) {
                return Step::Ask(source);
            }
            if !matches!(
                message.audio_direction.as_deref(),
                Some(DESK_TO_PHONE | YOU)
            ) {
                return Step::Deny(Box::new(deny(device_id, id, "unsupported", build)));
            }
            // Between computers a request is about a share's sound: refused
            // when this computer's screen is not the video.
            if source == Source::System
                && !legacy(device_id)
                && !with(device_id, |phone| phone.screen_live).unwrap_or(false)
            {
                return Step::Deny(Box::new(deny(device_id, id, "no_share", build)));
            }
            if source == Source::Mic && !mic_allowed {
                return Step::Deny(Box::new(deny(device_id, id, "declined", build)));
            }
            // The phone's own sound plays here: sending this computer's back
            // would loop it (the monitor hears what plays).
            if source == Source::System && hearing_system(device_id) {
                return Step::Deny(Box::new(deny(device_id, id, "busy", build)));
            }
            let replaced = with(device_id, |phone| {
                phone
                    .sending
                    .replace(Session {
                        id: id.to_string(),
                        source,
                        live: false,
                        // Only the system sound goes with a share; a microphone never.
                        with_screen: phone.screen_live && source == Source::System,
                    })
                    .map(|old| old.id)
            })
            .flatten();
            Step::Send {
                id: id.to_string(),
                source,
                replaced,
            }
        }
        ControlKind::AudioReady => with(device_id, |phone| {
            if message.audio_direction.as_deref() == Some(DESK_TO_PHONE) {
                return Step::Ignored;
            }
            match phone.hearing.as_mut().filter(|session| session.id == id) {
                Some(session) if session.live => Step::Ignored,
                Some(session) => {
                    session.live = true;
                    Step::Hear(session.source)
                }
                None => Step::Ignored,
            }
        })
        .unwrap_or(Step::Ignored),
        ControlKind::AudioStop | ControlKind::AudioDenied => with(device_id, |phone| {
            if phone
                .sending
                .as_ref()
                .is_some_and(|session| session.id == id)
            {
                phone.sending = None;
                let reason = (message.kind == ControlKind::AudioDenied)
                    .then(|| message.reason.clone().unwrap_or_else(|| "declined".into()));
                return Step::StopSending(reason);
            }
            if phone
                .hearing
                .as_ref()
                .is_some_and(|session| session.id == id)
            {
                phone.hearing = None;
                let reason = (message.kind == ControlKind::AudioDenied)
                    .then(|| message.reason.clone().unwrap_or_else(|| "declined".into()));
                return Step::StopHearing(reason);
            }
            Step::Ignored
        })
        .unwrap_or(Step::Ignored),
        // The phone's volume is its own; mute is not asked of this desk.
        _ => Step::Ignored,
    }
}

/// The phone would not play this computer's sound, in the user's words.
pub(crate) fn not_played_words(phone: &str, reason: &str) -> String {
    match reason {
        "declined" => format!("{phone} has playing sound from this computer turned off"),
        "busy" => format!("{phone} is already playing sound from another computer"),
        _ => format!("{phone} did not play this computer's sound"),
    }
}

/// A refusal in the user's words.
///
/// `mic`: it was the phone's microphone that was asked for.
pub(crate) fn reason_words(phone: &str, reason: &str, mic: bool) -> String {
    match reason {
        "busy" => format!("{phone}'s sound is already in use"),
        "timeout" => format!("{phone} didn't answer. Try again with {phone} at hand"),
        "notifications" => {
            crate::device_links::asks::words(crate::device_links::asks::AskState::Blocked, phone)
        }
        "permission" => format!("DeskLink may not record sound on {phone}"),
        "unsupported" => {
            format!("{phone} cannot share its sound now. On Android that needs version 10")
        }
        "no_share" => format!("{phone} is not sharing its screen, so there is no sound to hear"),
        // This computer could not play it (a missing PipeWire or plugin).
        "unavailable" => {
            format!("This computer could not play {phone}'s sound: open System check in Settings")
        }
        // The phone's own "unavailable": Android did not let it start.
        "not_started" => {
            format!("Android did not let {phone} share its sound. Try again in a moment")
        }
        "declined" if mic => format!("{phone} did not allow its microphone to be used"),
        _ if mic => format!("{phone} did not share its microphone"),
        _ => format!("{phone} did not share its sound"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_the_phone_gives_is_said_in_plain_words_and_an_unknown_one_is_generic() {
        assert_eq!(
            reason_words("Pixel", "notifications", false),
            "Notifications are off on Pixel: open DeskLink there to allow"
        );
        assert_eq!(
            reason_words("Pixel", "timeout", false),
            "Pixel didn't answer. Try again with Pixel at hand"
        );
        // Refusing to play this computer's sound is not refusing to share its own.
        for reason in ["declined", "busy", "<i>raw</i>"] {
            let words = not_played_words("Pixel", reason);
            assert!(
                !words.contains("its sound") && !words.contains("raw"),
                "{words}"
            );
        }
        assert_eq!(
            reason_words("Pixel", "busy", false),
            "Pixel's sound is already in use"
        );
        assert_eq!(
            reason_words("Pixel", "<i>raw</i>", false),
            "Pixel did not share its sound",
            "never the raw string"
        );
    }
    use crate::device_links::webrtc::WebRtcWireBinding;

    fn build(kind: ControlKind, id: &str, sequence: i64) -> ControlMessage {
        let wire = WebRtcWireBinding::from_attempt(
            "desktop",
            "phone",
            "01234567-89ab-cdef-0123-456789abcdef",
        )
        .unwrap();
        ControlMessage::new(kind, "attempt", &wire, id, sequence, 1)
    }

    fn from_phone(kind: ControlKind, id: &str, direction: &str, source: &str) -> ControlMessage {
        let mut message = build(kind, id, 1);
        message.audio_direction = Some(direction.to_string());
        message.source = Some(source.to_string());
        message
    }

    #[test]
    fn the_phone_asks_for_the_desks_sound_and_a_new_request_replaces_it() {
        let device = "sound-phone-a";
        let first = uuid::Uuid::new_v4().to_string();
        let request = from_phone(ControlKind::AudioRequest, &first, DESK_TO_PHONE, "system");
        assert_eq!(
            handle(device, &request, false, &build),
            Step::Send {
                id: first.clone(),
                source: Source::System,
                replaced: None
            }
        );
        let ready = sending_started(device, &first, &build).unwrap();
        assert_eq!(ready.kind, ControlKind::AudioReady);
        assert_eq!(ready.audio_direction.as_deref(), Some(DESK_TO_PHONE));
        assert_eq!((ready.sample_rate, ready.channels), (Some(48_000), Some(2)));
        assert!(status(device).0.unwrap().live);

        let second = uuid::Uuid::new_v4().to_string();
        let again = from_phone(ControlKind::AudioRequest, &second, DESK_TO_PHONE, "system");
        assert_eq!(
            handle(device, &again, false, &build),
            Step::Send {
                id: second.clone(),
                source: Source::System,
                replaced: Some(first.clone())
            }
        );
        // A stop for the replaced one changes nothing; the current one ends.
        let late = build(ControlKind::AudioStop, &first, 2);
        assert_eq!(handle(device, &late, false, &build), Step::Ignored);
        let stop = build(ControlKind::AudioStop, &second, 3);
        assert_eq!(
            handle(device, &stop, false, &build),
            Step::StopSending(None)
        );
        assert_eq!(status(device), (None, None));
    }

    #[test]
    fn the_desk_microphone_needs_the_setting_and_a_phone_may_ask_to_be_heard() {
        let device = "sound-phone-b";
        let id = uuid::Uuid::new_v4().to_string();
        let mic = from_phone(ControlKind::AudioRequest, &id, DESK_TO_PHONE, "mic");
        match handle(device, &mic, false, &build) {
            Step::Deny(denied) => assert_eq!(denied.reason.as_deref(), Some("declined")),
            other => panic!("{other:?}"),
        }
        assert!(matches!(
            handle(device, &mic, true, &build),
            Step::Send {
                source: Source::Mic,
                ..
            }
        ));
        // "Hear me", from the phone's own switch: this desk asks for it.
        for (word, source) in [("mic", Source::Mic), ("system", Source::System)] {
            let hear_me = from_phone(ControlKind::AudioRequest, &id, PHONE_TO_DESK, word);
            assert_eq!(handle(device, &hear_me, false, &build), Step::Ask(source));
        }
    }

    #[test]
    fn a_source_a_newer_phone_asks_for_is_answered_unsupported() {
        let id = uuid::Uuid::new_v4().to_string();
        let request = from_phone(ControlKind::AudioRequest, &id, DESK_TO_PHONE, "radio");
        match handle("sound-phone-new", &request, true, &build) {
            Step::Deny(denied) => assert_eq!(denied.reason.as_deref(), Some("unsupported")),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_desk_hears_the_phone_once_it_is_ready_and_a_denial_says_why() {
        let device = "sound-phone-c";
        let out = ask_phone(device, Source::Mic, false, &build);
        assert_eq!(out.len(), 1);
        let id = out[0].remote_session_id.clone();
        assert_eq!(out[0].audio_direction.as_deref(), Some(PHONE_TO_DESK));
        assert_eq!(out[0].source.as_deref(), Some("mic"));
        let stranger = from_phone(
            ControlKind::AudioReady,
            &uuid::Uuid::new_v4().to_string(),
            PHONE_TO_DESK,
            "mic",
        );
        assert_eq!(handle(device, &stranger, false, &build), Step::Ignored);
        let ready = from_phone(ControlKind::AudioReady, &id, PHONE_TO_DESK, "mic");
        assert_eq!(
            handle(device, &ready, false, &build),
            Step::Hear(Source::Mic)
        );
        assert_eq!(handle(device, &ready, false, &build), Step::Ignored);

        // Asking again replaces it, and says so.
        let again = ask_phone(device, Source::System, true, &build);
        assert_eq!(again[0].kind, ControlKind::AudioStop);
        assert_eq!(again[0].reason.as_deref(), Some("replaced"));
        let mut denied = build(ControlKind::AudioDenied, &again[1].remote_session_id, 2);
        denied.reason = Some("busy".into());
        assert_eq!(
            handle(device, &denied, false, &build),
            Step::StopHearing(Some("busy".into()))
        );
        assert!(sequence_rises(&again));

        // While the phone's sound plays here, this computer's is not sent
        // back (it would loop through the monitor).
        let heard = ask_phone(device, Source::System, true, &build);
        assert_eq!(heard.len(), 1);
        let request = from_phone(
            ControlKind::AudioRequest,
            &uuid::Uuid::new_v4().to_string(),
            DESK_TO_PHONE,
            "system",
        );
        match handle(device, &request, false, &build) {
            Step::Deny(denied) => assert_eq!(denied.reason.as_deref(), Some("busy")),
            other => panic!("{other:?}"),
        }
    }

    /// A known desktop peer (neutral labels), recorded under `id`.
    fn desktop_peer(id: &str) {
        let mut info =
            crate::device_links::device_info::DeviceInfo::local(id.into(), "Desk".into());
        info.device_type = "desktop".into();
        crate::device_links::caps::record_peer(&info);
    }

    #[test]
    fn between_two_computers_sound_is_asked_with_you_answered_with_me_and_refused_without_a_share()
    {
        let device = "sound-desk-a";
        desktop_peer(device);
        // The hearing side asks with `you`.
        let asked = ask_phone(device, Source::System, true, &build);
        assert_eq!(asked[0].audio_direction.as_deref(), Some(YOU));
        // The holder: no share, no sound.
        let id = uuid::Uuid::new_v4().to_string();
        let request = from_phone(ControlKind::AudioRequest, &id, YOU, "system");
        match handle(device, &request, false, &build) {
            Step::Deny(denied) => assert_eq!(denied.reason.as_deref(), Some("no_share")),
            other => panic!("{other:?}"),
        }
        // With its screen live it sends, and answers with `me` and the format.
        // (A device that is not also being heard: that would be a loop.)
        let holder = "sound-desk-holder";
        desktop_peer(holder);
        match handle(holder, &request, false, &build) {
            Step::Deny(denied) => assert_eq!(denied.reason.as_deref(), Some("no_share")),
            other => panic!("{other:?}"),
        }
        begin_screen(holder);
        let Step::Send { .. } = handle(holder, &request, false, &build) else {
            panic!("a share's sound is sent")
        };
        let ready = sending_started(holder, &id, &build).unwrap();
        assert_eq!(ready.audio_direction.as_deref(), Some(ME));
        assert_eq!((ready.sample_rate, ready.channels), (Some(48_000), Some(2)));
        // The hearing side takes `me` as the sender's own sound.
        let heard = ask_phone("sound-desk-b", Source::System, true, &build);
        desktop_peer("sound-desk-b");
        let hid = heard[0].remote_session_id.clone();
        let theirs = from_phone(ControlKind::AudioReady, &hid, ME, "system");
        assert_eq!(
            handle("sound-desk-b", &theirs, false, &build),
            Step::Hear(Source::System)
        );
        // The legacy names mean nothing between computers' requests.
        let old = from_phone(ControlKind::AudioRequest, &id, PHONE_TO_DESK, "system");
        assert!(matches!(handle(device, &old, false, &build), Step::Deny(_)));
    }

    #[test]
    fn a_phone_keeps_the_legacy_names_and_needs_no_share_for_the_desks_sound() {
        let device = "sound-phone-legacy";
        let asked = ask_phone(device, Source::System, true, &build);
        assert_eq!(asked[0].audio_direction.as_deref(), Some(PHONE_TO_DESK));
        let id = uuid::Uuid::new_v4().to_string();
        let request = from_phone(ControlKind::AudioRequest, &id, DESK_TO_PHONE, "system");
        // (Hearing the phone's system sound is asked above: busy, as before.)
        match handle(device, &request, false, &build) {
            Step::Deny(denied) => assert_eq!(denied.reason.as_deref(), Some("busy")),
            other => panic!("{other:?}"),
        }
        let other_phone = "sound-phone-legacy-2";
        let request = from_phone(ControlKind::AudioRequest, &id, DESK_TO_PHONE, "system");
        assert!(matches!(
            handle(other_phone, &request, false, &build),
            Step::Send { .. }
        ));
        let ready = sending_started(other_phone, &id, &build).unwrap();
        assert_eq!(ready.audio_direction.as_deref(), Some(DESK_TO_PHONE));
    }

    #[test]
    fn a_microphone_asked_during_a_share_does_not_end_with_it() {
        let device = "sound-mic-in-share";
        begin_screen(device);
        let mic = ask_phone(device, Source::Mic, false, &build);
        let mic_id = mic.last().unwrap().remote_session_id.clone();
        assert!(status(device)
            .1
            .is_some_and(|s| s.id == mic_id && !s.with_screen));
        assert_eq!(end_screen(device, &build), ScreenSoundEnded::default());
        assert!(status(device).1.is_some(), "the person's toggle goes on");
    }

    /// "End" reads what runs from here: it once asked a copy that never said.
    #[test]
    fn end_finds_every_sound_that_runs() {
        let device = "sound-end-finds";
        assert!(switches_on(device).is_empty());
        let mut asked = from_phone(ControlKind::AudioRequest, "m1", DESK_TO_PHONE, "mic");
        asked.audio_direction = Some(DESK_TO_PHONE.to_string());
        assert!(matches!(
            handle(device, &asked, true, &build),
            Step::Send { .. }
        ));
        assert!(sends_microphone(device));
        ask_phone(device, Source::Mic, false, &build);
        assert_eq!(switches_on(device), ["desk-sound", "phone-mic"]);
        stop(device, true, &build);
        stop(device, false, &build);
        assert!(switches_on(device).is_empty() && !sends_microphone(device));
    }

    #[test]
    fn a_rebuild_notes_a_phone_whose_sound_was_flowing_and_nothing_else() {
        let device = "sound-dropped-live";
        ask_phone(device, Source::System, false, &build);
        end_all_dropped(device);
        assert!(
            !take_dropped().contains(&device.to_string()),
            "only asked, not flowing"
        );
        ask_phone(device, Source::System, false, &build);
        let ready = from_phone(
            ControlKind::AudioReady,
            &status(device).1.unwrap().id,
            DESK_TO_PHONE,
            "system",
        );
        let mut ready = ready;
        ready.audio_direction = Some(PHONE_TO_DESK.to_string());
        assert!(matches!(
            handle(device, &ready, false, &build),
            Step::Hear(_)
        ));
        end_all_dropped(device);
        assert!(take_dropped().contains(&device.to_string()));
    }

    /// Every reconnect asks for the screen's sound again: without a sound
    /// server that must not repeat one message for ever.
    #[test]
    fn a_screens_sound_that_cannot_play_is_told_once_and_a_persons_own_every_time() {
        let id = "sound-news";
        begin_screen(id);
        for news in [true, false, false] {
            ask_phone(id, Source::System, true, &build);
            assert_eq!(failure_is_news(id), news);
            end_all(id);
            begin_screen(id);
        }
        ask_phone(id, Source::System, false, &build);
        assert!(failure_is_news(id) && failure_is_news(id));
        end_all(id);
    }

    #[test]
    fn a_phone_that_refuses_to_hear_this_computer_is_told_to_the_person() {
        let device = "sound-denied-sending";
        let id = "a-request-id";
        let request = from_phone(ControlKind::AudioRequest, id, DESK_TO_PHONE, "system");
        let _ = handle(device, &request, false, &build);
        let mut denied = from_phone(ControlKind::AudioDenied, id, DESK_TO_PHONE, "system");
        denied.reason = Some("declined".to_string());
        assert_eq!(
            handle(device, &denied, false, &build),
            Step::StopSending(Some("declined".to_string()))
        );
        assert_eq!(
            reason_words("Pixel", "declined", true),
            "Pixel did not allow its microphone to be used"
        );
        assert!(reason_words("Pixel", "unavailable", false).contains("System check"));
    }

    #[test]
    fn only_the_sound_that_went_with_the_share_ends_with_it_and_mute_is_not_an_end() {
        let device = "sound-share-end";
        // A sound the person started apart from any share goes on.
        let apart = ask_phone(device, Source::Mic, false, &build);
        let apart_id = apart[0].remote_session_id.clone();
        assert_eq!(end_screen(device, &build), ScreenSoundEnded::default());
        assert!(status(device)
            .1
            .is_some_and(|s| s.id == apart_id && !s.with_screen));
        // One that started with the share (one audio path: a second ask replaces it).
        begin_screen(device);
        let with = ask_phone(device, Source::System, true, &build);
        let with_id = with.last().unwrap().remote_session_id.clone();
        assert!(status(device)
            .1
            .is_some_and(|s| s.id == with_id && s.with_screen));
        set_muted(device, true);
        assert!(muted(device));
        assert!(status(device).1.is_some(), "mute ends nothing");
        let ended = end_screen(device, &build);
        assert!(ended.hearing && !ended.sending);
        assert_eq!(ended.messages.len(), 1);
        assert_eq!(ended.messages[0].kind, ControlKind::AudioStop);
        assert_eq!(
            ended.messages[0].reason.as_deref(),
            Some(SCREEN_SHARE_ENDED)
        );
        assert_eq!(ended.messages[0].remote_session_id, with_id);
        assert!(status(device).1.is_none());
        // Ending twice is nothing.
        assert_eq!(end_screen(device, &build), ScreenSoundEnded::default());
    }

    #[test]
    fn a_share_never_hears_the_peer_it_sends_system_sound_to() {
        // Loop guard in both orders: the sound heard from a peer is not
        // sent back to it through the monitor, and the reverse.
        let device = "sound-loop";
        begin_screen(device);
        let request = from_phone(
            ControlKind::AudioRequest,
            &uuid::Uuid::new_v4().to_string(),
            DESK_TO_PHONE,
            "system",
        );
        assert!(matches!(
            handle(device, &request, false, &build),
            Step::Send { .. }
        ));
        assert!(sending_system(device));
        assert!(!hearing_system(device));
        let heard = ask_phone("sound-loop-2", Source::System, true, &build);
        assert_eq!(heard.len(), 1);
        assert!(hearing_system("sound-loop-2"));
        let again = from_phone(
            ControlKind::AudioRequest,
            &uuid::Uuid::new_v4().to_string(),
            DESK_TO_PHONE,
            "system",
        );
        match handle("sound-loop-2", &again, false, &build) {
            Step::Deny(denied) => assert_eq!(denied.reason.as_deref(), Some("busy")),
            other => panic!("{other:?}"),
        }
    }

    fn sequence_rises(messages: &[ControlMessage]) -> bool {
        messages
            .windows(2)
            .all(|pair| pair[0].sequence < pair[1].sequence)
    }
}
