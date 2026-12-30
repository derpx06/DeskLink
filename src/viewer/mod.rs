//! Seeing and controlling a device's screen, for every window that shows one: when it is asked and asked again, what is
//! said meanwhile ([`strip`], [`state`]), and the messages the mouse and keyboard become ([`input`]). It draws nothing:
//! the Linux window is `remote_control.rs`, the native windows reach it through `engine/`.

use std::time::{Duration, Instant};

use serde_json::{Map, Value};

use crate::device_links::daemon::{DaemonCommand, DaemonHandle};
use crate::device_links::device::DeviceView;
use crate::device_links::webrtc::remote_session::SessionState;

mod input;
mod restarter;
mod session;
pub(crate) mod state;
mod strip;

pub(crate) use input::*;
pub(crate) use restarter::*;
pub(crate) use session::*;
pub(crate) use strip::*;

/// What a window shows of the session now.
pub(crate) struct Look {
    pub(crate) lease: bool,
    /// The strip above the picture, or the words of the waiting scene.
    pub(crate) notice: Option<Notice>,
    /// The waiting scene's words: the notice's, or that it is connecting.
    pub(crate) words: String,
    /// The waiting scene's heading and mark.
    pub(crate) named: state::ScreenState,
    /// "Ask again" helps: nothing was allowed, or the prompt is still waiting there.
    pub(crate) ask_again: bool,
    pub(crate) denial: Option<String>,
}

/// One open window on a device's screen. [`Viewer::look`] is called a few times a second.
pub(crate) struct Viewer {
    device: String,
    restarter: Restarter,
    control_asked: Instant,
    /// Automatic control requests since the last grant or click (backs off).
    control_asks: u32,
    control_was_on: bool,
    /// When a key was last typed here without control of the phone.
    typed: Option<Instant>,
    sent: PacedCount,
    drops: PacedCount,
}

impl Viewer {
    /// Opens the view: asks the device for its screen unless it is already on its way (one the device offered).
    pub(crate) fn open(daemon: &DaemonHandle, device: &str) -> Self {
        let mut viewer = Self {
            device: device.to_string(),
            restarter: Restarter::default(),
            control_asked: Instant::now(),
            control_asks: 0,
            control_was_on: false,
            typed: None,
            sent: PacedCount::every(Duration::from_secs(1)),
            drops: PacedCount::every(Duration::from_secs(3)),
        };
        let (state, desk_shared) = window_session(device);
        if !desk_shared
            && matches!(
                state,
                None | Some(SessionState::Idle | SessionState::Stopped)
            )
        {
            viewer.start(daemon);
        }
        viewer
    }

    fn start(&mut self, daemon: &DaemonHandle) {
        daemon.send(DaemonCommand::StartPhoneRemoteControl(self.device.clone()));
        self.restarter.sent(Instant::now());
    }

    /// The person asks again.
    pub(crate) fn ask_again(&mut self, daemon: &DaemonHandle) {
        self.restarter.ask_again();
        self.start(daemon);
    }

    pub(crate) fn close(&self, daemon: &DaemonHandle) {
        daemon.send(DaemonCommand::StopPhoneRemoteControl(self.device.clone()));
    }

    fn ask_control(&mut self, daemon: &DaemonHandle, asks: u32) {
        daemon.send(DaemonCommand::RequestPhoneControl(self.device.clone()));
        self.control_asked = Instant::now();
        self.control_asks = asks;
    }

    /// The strip's button.
    pub(crate) fn press(&mut self, daemon: &DaemonHandle, action: Action) {
        match action {
            Action::RequestControl => self.ask_control(daemon, 0),
            Action::AskPhone => {
                ask_phone_for_control(&self.device);
            }
        }
    }

    /// Sends one input message; without control it is kept, counted, and the phone asked.
    pub(crate) fn send(&mut self, daemon: &DaemonHandle, payload: Map<String, Value>) {
        if remote_control_lease_active(&self.device) {
            daemon.send(DaemonCommand::SendMousepadRequest(
                self.device.clone(),
                payload,
            ));
        } else {
            input_without_control(&self.device, &mut self.drops);
        }
    }

    /// Keys, text or a paste (empty: a key that types something was pressed): like [`Self::send`], but without control the strip also says that typing needs it, and
    /// control is asked for now (the phone may have just turned its service on), not at the next backed-off retry.
    pub(crate) fn type_in(
        &mut self,
        daemon: &DaemonHandle,
        payload: Map<String, Value>,
        has_picture: bool,
    ) {
        if remote_control_lease_active(&self.device) {
            if payload.is_empty() {
                return;
            }
            if let Some(count) = self.sent.count(Instant::now()) {
                debug_log!("[Phone screen] {count} key, text or paste event(s) sent");
            }
            return self.send(daemon, payload);
        }
        input_without_control(&self.device, &mut self.drops);
        self.typed = Some(Instant::now());
        if self.may_ask(has_picture) && self.control_asked.elapsed() >= Duration::from_secs(2) {
            self.ask_control(daemon, 0);
        }
    }

    fn may_ask(&self, has_picture: bool) -> bool {
        may_ask_control(
            window_session(&self.device).0,
            has_picture,
            session_phone_screen(&self.device).is_some(),
        )
    }

    /// Does what is due (asks again after a dropped link, gives up on a prompt nobody answers, asks for control) and
    /// says what to show. `view` is the device as last known.
    pub(crate) fn look(
        &mut self,
        daemon: &DaemonHandle,
        view: Option<&DeviceView>,
        has_picture: bool,
    ) -> Look {
        let now = Instant::now();
        let device = self.device.clone();
        let link_ready = view.is_none_or(|view| view.feature_transport_ready);
        let (state, desk_shared) = window_session(&device);
        // Asked again only when nothing was refused: not after the phone declined or stopped sharing (the person asks
        // again, with the button), only after a dropped link comes back. Not while the phone views this desk: the desk
        // refuses to start (one session per device), and the window asks once that share ends.
        if !desk_shared
            && self
                .restarter
                .step(state, session_said_why(&device), link_ready, now)
        {
            daemon.send(DaemonCommand::StartPhoneRemoteControl(device.clone()));
        }
        if let Some(at) = session_granted_at(&device) {
            self.restarter.answering(at);
        }
        // The phone's person never answered its prompt: stop waiting, and say so.
        if self.restarter.waited_out(state, has_picture, now) {
            self.close(daemon);
        }
        // Viewing the picture but not controlling: the phone refused (its accessibility service is off) or the request
        // was lost. Asked again with a growing wait, so turning the service on is all the person has to do, without a
        // refusal every 2 s.
        let may_ask = may_ask_control(state, has_picture, session_phone_screen(&device).is_some());
        if may_ask && self.control_asked.elapsed() >= control_retry_after(self.control_asks) {
            self.ask_control(daemon, self.control_asks.saturating_add(1));
        }
        let lease = remote_control_lease_active(&device);
        if lease {
            self.control_asks = 0;
        }
        // The phone reports control on (its Allow, then the setup): ask for control at once, not at the next retry.
        let control_on = crate::device_links::asks::phone_on(&device, CONTROL_KEY);
        if control_on != Some(true) {
            self.control_was_on = false;
        } else if !std::mem::replace(&mut self.control_was_on, true) && !lease && may_ask {
            self.ask_control(daemon, 0);
        }
        let name = view.map_or("the device", |view| &view.name);
        let denial = session_control_denial(&device);
        let ended = session_ended_reason(&device);
        let typing = session_typing_refusal(&device)
            .filter(|(_, at)| at.elapsed() < TYPING_HINT_FOR)
            .map(|(code, _)| code);
        let gave_up = self.restarter.gave_up();
        let session = crate::device_links::webrtc::coordinator::screen_view_status(&device);
        let seen = Seen {
            state,
            gave_up,
            // The session's own wait may end a moment before the window's: no answer either way.
            timed_out: self.restarter.timed_out()
                || session
                    .as_ref()
                    .is_some_and(|view| view.state == "TimedOut"),
            answered: self.restarter.answered,
            has_picture,
            denial: denial.as_deref(),
            ended: ended.as_deref(),
            lease_active: lease,
            control_off: control_on == Some(false),
            phone: name,
            askable: control_on.is_some(),
            control_ask: crate::device_links::asks::phone_ask(&device, CONTROL_KEY),
            typing: typing.as_deref(),
            typed_without_control: self.typed.is_some_and(|at| at.elapsed() < TYPING_HINT_FOR),
            desk_shared,
        };
        let notice = status_notice(seen);
        let words = match &notice {
            Some(notice) => notice.text.clone(),
            None if view.is_some_and(|view| view.quiet) => {
                format!("Checking the connection to {name}…")
            }
            None => format!("Connecting to {name}…"),
        };
        let named = state::screen_state_of(session.as_ref(), &seen);
        Look {
            lease,
            notice,
            words,
            named,
            ask_again: gave_up || self.restarter.waiting(state, has_picture),
            denial,
        }
    }
}
