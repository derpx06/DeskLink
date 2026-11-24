//! The Phone Screen window's chrome: the named session states the waiting
//! scene shows and the route chip's dot. Pure, so each is tested without GTK.
//! `ScreenState` is a local adapter over what the window already knows
//! (`Seen`); when `DeviceView` carries the same states, only
//! [`screen_state`] changes.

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
        Some(SessionState::Stopped) => ScreenState::Stopped,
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
    fn a_quiet_link_reads_checking_whatever_the_path() {
        assert_eq!(route_chip(Some("lan"), true).unwrap().0, Route::Checking);
        assert_eq!(route_chip(Some("lan"), false).unwrap().0, Route::Lan);
        assert!(route_chip(None, false).is_none());
    }
}
