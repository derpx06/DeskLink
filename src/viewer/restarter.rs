//! When a device is asked for its screen, and asked again.

use crate::device_links::webrtc::remote_session::SessionState;

/// Whether the window may ask the phone for control: only while viewing a
/// picture of the share the phone said is on screen (`screen-ready`, which
/// the daemon answers with a control request itself). Before it the phone
/// can only refuse ("not being shared"), and a picture still held from the
/// previous share is not this one.
pub(crate) fn may_ask_control(
    state: Option<SessionState>,
    has_picture: bool,
    screen_ready: bool,
) -> bool {
    state == Some(SessionState::Viewing) && has_picture && screen_ready
}

/// How long the window waits for the phone's person to allow the view: the
/// phone's prompt goes after as long.
pub(crate) const ASK_WAIT: std::time::Duration = std::time::Duration::from_secs(60);

/// The wait before the `asked`-th automatic control request (0-based): the
/// first 2 s after the picture, then doubling to 30 s. A refusal used to be
/// asked again every 2 s for as long as the window was open.
pub(crate) fn control_retry_after(asked: u32) -> std::time::Duration {
    std::time::Duration::from_secs((2u64 << asked.min(4)).min(30))
}

/// When the Phone Screen window asks the phone to share its screen. It asks
/// at the start and, when the link dropped and came back, again; it never asks
/// again after the phone declined or stopped sharing (the consent dialog
/// would come back every few seconds): that is the person's choice, through
/// "Ask Again".
#[derive(Default)]
pub(crate) struct Restarter {
    last_ask: Option<std::time::Instant>,
    gave_up: bool,
    /// Gave up because the phone never answered within [`ASK_WAIT`].
    timed_out: bool,
    /// The phone's person tapped Allow for this ask (F33).
    pub(crate) answered: bool,
    /// The phone said `view-granted` for this ask at least once.
    acknowledged: bool,
}

/// A fresh ask is left alone this long before the answer is judged.
pub(crate) const ASK_SETTLE: std::time::Duration = std::time::Duration::from_secs(3);

impl Restarter {
    pub(crate) fn gave_up(&self) -> bool {
        self.gave_up
    }

    pub(crate) fn sent(&mut self, now: std::time::Instant) {
        self.last_ask = Some(now);
    }

    pub(crate) fn timed_out(&self) -> bool {
        self.timed_out
    }

    /// Whether the phone's person has its prompt to answer: asked, no
    /// picture yet, not given up.
    pub(crate) fn waiting(&self, state: Option<SessionState>, has_picture: bool) -> bool {
        !self.gave_up
            && !has_picture
            && matches!(
                state,
                Some(
                    SessionState::RequestingView
                        | SessionState::Viewing
                        | SessionState::RequestingControl
                        | SessionState::Controlling
                )
            )
    }

    /// True once, when the phone has left its prompt unanswered for
    /// [`ASK_WAIT`]: the caller stops the view, and the window says so
    /// (never an endless spinner).
    pub(crate) fn waited_out(
        &mut self,
        state: Option<SessionState>,
        has_picture: bool,
        now: std::time::Instant,
    ) -> bool {
        let out = self.waiting(state, has_picture)
            && self
                .last_ask
                .is_some_and(|at| now.saturating_duration_since(at) >= ASK_WAIT);
        if out {
            self.gave_up = true;
            self.timed_out = true;
        }
        out
    }

    /// The phone said again that its person is answering (Allow tapped,
    /// Android's sheet up): the wait for the picture starts from then.
    pub(crate) fn answering(&mut self, at: std::time::Instant) {
        if self.last_ask.is_some_and(|ask| at > ask) {
            // The phone's first `view-granted` comes at once with the ask; only
            // a later one is its person tapping Allow.
            self.answered = self.acknowledged;
            self.acknowledged = true;
            self.last_ask = Some(at);
        }
    }

    pub(crate) fn ask_again(&mut self) {
        *self = Self::default();
    }

    /// Whether to send a start request now. `said_why`: the session ended
    /// with a word on how (the phone declined or stopped, or no answer came:
    /// its `ViewerState`), not because the link under it went.
    ///
    /// A session the link took is asked for again once the link is ready; it
    /// is never read as a refusal. Telling the two apart by the link's state
    /// alone did not work: a rebuilt peer resets the session and is ready
    /// again within a second, before the window ever saw the link down, and
    /// the window said "stopped sharing its screen" for good.
    pub(crate) fn step(
        &mut self,
        state: Option<SessionState>,
        said_why: bool,
        link_ready: bool,
        now: std::time::Instant,
    ) -> bool {
        if self
            .last_ask
            .is_some_and(|at| now.saturating_duration_since(at) < ASK_SETTLE)
        {
            return false;
        }
        let start = match state {
            None | Some(SessionState::Idle) => link_ready && !self.gave_up,
            Some(SessionState::Stopped) if self.gave_up => false,
            // The phone said no, or stopped: the person asks again.
            Some(SessionState::Stopped) if said_why => {
                self.gave_up = true;
                false
            }
            // The link took it: asked again once the link is back.
            Some(SessionState::Stopped) => link_ready,
            _ => false,
        };
        if start {
            self.last_ask = Some(now);
        }
        start
    }
}
