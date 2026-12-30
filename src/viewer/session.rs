//! What the remote session says, as a window on it reads it.

use super::PacedCount;
use crate::device_links::webrtc::remote_session::SessionState;

/// The phone's `asks.json` key for control of its screen.
pub(crate) const CONTROL_KEY: &str = "control";

/// The Ask on device button: the shared ask for `control` (tested).
pub(crate) fn ask_phone_for_control(device_id: &str) -> bool {
    crate::device_links::asks::ask_phone(device_id, CONTROL_KEY, true)
}

/// Input without control: logged (paced), and when the phone says control is
/// off there, asked on the phone, whose Allow opens the accessibility setup.
/// Only input asks; viewing never does (asks' own pacing: never while one
/// waits, an automatic one at most every `REASK`).
pub(crate) fn input_without_control(device_id: &str, drops: &mut PacedCount) {
    if let Some(count) = drops.count(std::time::Instant::now()) {
        debug_log!(
            "[Phone screen] {count} input event(s) kept: this computer holds no control of the phone"
        );
    }
    if crate::device_links::asks::phone_on(device_id, CONTROL_KEY) == Some(false) {
        crate::device_links::asks::ask_phone(device_id, CONTROL_KEY, false);
    }
}

/// The session as the Phone Screen window reads it, and whether the device is
/// viewing this computer's screen instead. One session per device serves both
/// directions: a share of this desk is not the phone's screen, and read as it
/// the window said "Waiting for <phone>: tap Allow there" for a prompt nobody
/// had been shown, then "did not answer".
pub(crate) fn window_session(device_id: &str) -> (Option<SessionState>, bool) {
    crate::device_links::webrtc::remote_session::sessions()
        .lock()
        .ok()
        .map_or((None, false), |open| window_view(open.get(device_id)))
}

pub(crate) fn window_view(
    session: Option<&crate::device_links::webrtc::remote_session::RemoteSession>,
) -> (Option<SessionState>, bool) {
    use crate::device_links::webrtc::remote_session::ScreenDirection;
    let Some(session) = session else {
        return (None, false);
    };
    let desk_shared = session.direction() == Some(ScreenDirection::DesktopToPhone)
        && !matches!(session.state(), SessionState::Idle | SessionState::Stopped);
    if desk_shared {
        (None, true)
    } else {
        (Some(session.state()), false)
    }
}

/// Whether the session ended with a word on how (declined, stopped, no
/// answer), rather than with the link under it.
pub(crate) fn session_said_why(device_id: &str) -> bool {
    crate::device_links::webrtc::remote_session::sessions()
        .lock()
        .ok()
        .and_then(|open| open.get(device_id)?.viewer_state())
        .is_some()
}

pub(crate) fn session_control_denial(device_id: &str) -> Option<String> {
    crate::device_links::webrtc::remote_session::sessions()
        .lock()
        .ok()?
        .get(device_id)?
        .control_denial()
        .map(str::to_string)
}

pub(crate) fn session_ended_reason(device_id: &str) -> Option<String> {
    crate::device_links::webrtc::remote_session::sessions()
        .lock()
        .ok()?
        .get(device_id)?
        .ended_reason()
        .map(str::to_string)
}

pub(crate) fn session_granted_at(device_id: &str) -> Option<std::time::Instant> {
    crate::device_links::webrtc::remote_session::sessions()
        .lock()
        .ok()?
        .get(device_id)?
        .granted_at()
}

pub(crate) fn session_typing_refusal(device_id: &str) -> Option<(String, std::time::Instant)> {
    crate::device_links::webrtc::remote_session::sessions()
        .lock()
        .ok()?
        .get(device_id)?
        .typing_refusal()
        .map(|(code, at)| (code.to_string(), at))
}

pub(crate) fn session_phone_screen(device_id: &str) -> Option<(i32, i32)> {
    crate::device_links::webrtc::remote_session::sessions()
        .lock()
        .ok()?
        .get(device_id)?
        .phone_screen()
}

pub(crate) fn remote_control_lease_active(device_id: &str) -> bool {
    crate::device_links::webrtc::coordinator::has_remote_control_lease(device_id)
}
