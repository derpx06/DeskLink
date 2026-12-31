//! The Phone Screen window's chrome: the named session states the waiting
//! scene shows and the route chip's dot. Pure, so each is tested without GTK.
//! `ScreenState` is read from the session's real viewer states
//! (`DeviceView::screen_view`, the remote session's `ViewerState`); only when
//! the session has none yet does the adapter over what the window already
//! knows (`Seen`) answer.

use super::strip::Seen;
use crate::device_links::webrtc::remote_session::SessionState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScreenState {
    Requesting,
    WaitingForApproval,
    Live,
    Declined,
    TimedOut,
    Stopped,
}

impl ScreenState {
    /// The short heading over the waiting scene's sentence.
    pub(crate) fn heading(self) -> &'static str {
        match self {
            Self::Requesting => "Connecting",
            Self::WaitingForApproval => "Waiting for approval",
            Self::Live => "Live",
            Self::Declined => "Not allowed",
            Self::TimedOut => "No answer",
            Self::Stopped => "Sharing stopped",
        }
    }

    /// Declined, timed out and stopped are final until the person asks again.
    pub(crate) fn is_final(self) -> bool {
        matches!(self, Self::Declined | Self::TimedOut | Self::Stopped)
    }

    /// The icon of a final state (none while something is still happening).
    pub(crate) fn icon(self) -> Option<&'static str> {
        match self {
            Self::Declined => Some("action-unavailable-symbolic"),
            Self::TimedOut => Some("preferences-system-time-symbolic"),
            Self::Stopped => Some("media-playback-stop-symbolic"),
            _ => None,
        }
    }
}

/// The named state: the session's viewer state when it has one (a picture on
/// screen is `Live` whatever it says), else [`screen_state`]'s reading of what
/// the window saw.
pub(crate) fn screen_state_of(
    view: Option<&crate::device_links::device::ScreenViewStatus>,
    seen: &Seen,
) -> ScreenState {
    if seen.has_picture {
        return ScreenState::Live;
    }
    // The window stopped a view the phone never answered: the session then
    // reads `Stopped` (this side's own release), but what happened is no answer.
    if seen.gave_up && (seen.timed_out || seen.nobody_there()) {
        return ScreenState::TimedOut;
    }
    match view.map(|view| view.state.as_str()) {
        Some("Requesting") => ScreenState::Requesting,
        Some("WaitingForApproval") => ScreenState::WaitingForApproval,
        Some("Live") => ScreenState::Live,
        Some("Declined") => ScreenState::Declined,
        Some("TimedOut") => ScreenState::TimedOut,
        Some("Stopped") => ScreenState::Stopped,
        _ => screen_state(seen),
    }
}

pub(crate) fn screen_state(seen: &Seen) -> ScreenState {
    if seen.has_picture {
        return ScreenState::Live;
    }
    if seen.gave_up {
        return if seen.timed_out {
            ScreenState::TimedOut
        } else if seen
            .ended
            .is_some_and(|why| why == "declined" || why.contains("not granted"))
        {
            ScreenState::Declined
        } else {
            ScreenState::Stopped
        };
    }
    match seen.state {
        Some(SessionState::RequestingView) => ScreenState::WaitingForApproval,
        Some(
            SessionState::Viewing | SessionState::RequestingControl | SessionState::Controlling,
        ) => ScreenState::WaitingForApproval,
        // Stopped with no word from the phone and not given up: the link took
        // it and the window is asking again ("reconnecting"), nothing final.
        _ => ScreenState::Requesting,
    }
}

/// How the phone is connected, for the header chip: a dot (its colour is
/// never the only signal: the words say it too) and the words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Route {
    Lan,
    Relay,
    Checking,
}

impl Route {
    pub(crate) fn css(self) -> &'static str {
        match self {
            Self::Lan => "lan",
            Self::Relay => "relay",
            Self::Checking => "checking",
        }
    }
}

/// The chip's short word (the header has little room beside the title and
/// subtitle) and its full sentence for the tooltip. `quiet`: the link is up
/// but silent (the desk says "Checking…").
pub(crate) fn route_chip(path: Option<&str>, quiet: bool) -> Option<(Route, &'static str, String)> {
    if quiet {
        return Some((
            Route::Checking,
            "Checking\u{2026}",
            "Checking connection\u{2026}".into(),
        ));
    }
    let full = crate::device_links::device::connection_path_label(path?)?;
    Some(if crate::device_links::device::shown_path(path?) == "lan" {
        (Route::Lan, "LAN", full.into())
    } else {
        (Route::Relay, "Relay", full.into())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen() -> Seen<'static> {
        Seen::default()
    }

    #[test]
    fn every_named_state_is_reachable() {
        let s = |f: fn(&mut Seen<'static>)| {
            let mut v = seen();
            f(&mut v);
            screen_state(&v)
        };
        assert_eq!(s(|_| {}), ScreenState::Requesting);
        assert_eq!(
            s(|v| v.state = Some(SessionState::RequestingView)),
            ScreenState::WaitingForApproval
        );
        assert_eq!(s(|v| v.has_picture = true), ScreenState::Live);
        assert_eq!(
            s(|v| {
                v.gave_up = true;
                v.ended = Some("declined")
            }),
            ScreenState::Declined
        );
        assert_eq!(
            s(|v| {
                v.gave_up = true;
                v.timed_out = true
            }),
            ScreenState::TimedOut
        );
        assert_eq!(
            s(|v| {
                v.gave_up = true;
                v.ended = Some("stopped")
            }),
            ScreenState::Stopped
        );
        assert!(ScreenState::Stopped.is_final() && !ScreenState::Live.is_final());
    }

    #[test]
    fn the_sessions_viewer_states_are_the_windows_named_states() {
        use crate::device_links::device::ScreenViewStatus;
        let view = |state: &str| ScreenViewStatus {
            state: state.into(),
            reason: None,
        };
        for (word, named) in [
            ("Requesting", ScreenState::Requesting),
            ("WaitingForApproval", ScreenState::WaitingForApproval),
            ("Live", ScreenState::Live),
            ("Declined", ScreenState::Declined),
            ("TimedOut", ScreenState::TimedOut),
            ("Stopped", ScreenState::Stopped),
        ] {
            assert_eq!(screen_state_of(Some(&view(word)), &seen()), named, "{word}");
        }
        // A picture on screen is live; no session state falls back to the adapter.
        let mut shown = seen();
        shown.has_picture = true;
        assert_eq!(
            screen_state_of(Some(&view("Stopped")), &shown),
            ScreenState::Live
        );
        assert_eq!(screen_state_of(None, &seen()), ScreenState::Requesting);
        let mut waiting = seen();
        waiting.state = Some(SessionState::RequestingView);
        assert_eq!(
            screen_state_of(None, &waiting),
            ScreenState::WaitingForApproval
        );
    }

    /// The strip says "reconnecting" and "did not answer": the heading over
    /// it says the same, never a final "Sharing stopped" with a stop icon.
    #[test]
    fn the_heading_agrees_with_a_reconnect_and_with_no_answer() {
        use crate::device_links::device::ScreenViewStatus;
        let mut reconnecting = seen();
        reconnecting.state = Some(SessionState::Stopped);
        let named = screen_state_of(None, &reconnecting);
        assert!(!named.is_final(), "{named:?}");
        // The window's own stop after no answer leaves the session `Stopped`.
        let mut no_answer = seen();
        no_answer.state = Some(SessionState::Stopped);
        no_answer.gave_up = true;
        no_answer.timed_out = true;
        let released = ScreenViewStatus {
            state: "Stopped".into(),
            reason: None,
        };
        assert_eq!(
            screen_state_of(Some(&released), &no_answer),
            ScreenState::TimedOut
        );
    }

    #[test]
    fn a_quiet_link_reads_checking_whatever_the_path() {
        assert_eq!(route_chip(Some("lan"), true).unwrap().0, Route::Checking);
        assert_eq!(route_chip(Some("lan"), false).unwrap().0, Route::Lan);
        assert!(route_chip(None, false).is_none());
    }
}
