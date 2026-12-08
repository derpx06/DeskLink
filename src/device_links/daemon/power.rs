//! "Stay awake": keeping this computer reachable from the phone.
//!
//! A sleeping computer answers nothing, and on a laptop closing the lid is the
//! most common way to put it to sleep. logind's `block` inhibitor on
//! `sleep:idle:handle-lid-switch` stops all three: suspend requests, idle
//! sleep, and logind's own lid-switch action. It lasts exactly as long as we
//! hold the file descriptor logind hands back, so releasing it is a `drop`,
//! and a crash can never leave the machine unable to sleep.

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::platform::{Power, SleepGuard};

/// How long to wait before asking logind again after a refusal.
const RETRY_AFTER: Duration = Duration::from_secs(10);

/// Holds the inhibitor while it is wanted.
pub(super) struct StayAwake {
    power: Arc<dyn Power>,
    held: Option<SleepGuard>,
    /// When to ask again after logind refused. A refusal is not final: asking
    /// while the machine is already going to sleep fails with
    /// `OperationInProgress`, and giving up then left it unprotected after
    /// it woke.
    retry_at: Option<Instant>,
    /// A refusal is reported once, not every retry.
    reported: bool,
    /// The inhibitor being asked for on a thread of its own: logind's call can
    /// take seconds, and this is polled from the one-second connection loop.
    pending: Option<std::sync::mpsc::Receiver<Result<SleepGuard, String>>>,
}

impl StayAwake {
    pub(super) fn new(power: Arc<dyn Power>) -> Self {
        Self {
            power,
            held: None,
            retry_at: None,
            reported: false,
            pending: None,
        }
    }

    /// Makes the inhibitor match `wanted`. Returns an error only for the first
    /// lasting refusal after the wish became true.
    pub(super) fn apply(&mut self, wanted: bool) -> Result<(), String> {
        let now = Instant::now();
        if !wanted {
            return self.apply_with(false, now, || Err(String::new()));
        }
        if let Some(answer) = self.pending.take() {
            match answer.try_recv() {
                Ok(result) => return self.apply_with(true, now, move || result),
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.pending = Some(answer);
                    return Ok(());
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
            }
        }
        if self.held.is_some() || self.retry_at.is_some_and(|at| now < at) {
            return Ok(());
        }
        let (sender, receiver) = std::sync::mpsc::channel();
        let power = Arc::clone(&self.power);
        std::thread::spawn(move || {
            let _ = sender.send(power.inhibit_sleep());
        });
        self.pending = Some(receiver);
        Ok(())
    }

    fn apply_with(
        &mut self,
        wanted: bool,
        now: Instant,
        acquire: impl FnOnce() -> Result<SleepGuard, String>,
    ) -> Result<(), String> {
        if !wanted {
            *self = Self::new(Arc::clone(&self.power));
            return Ok(());
        }
        if self.held.is_some() || self.retry_at.is_some_and(|at| now < at) {
            return Ok(());
        }
        match acquire() {
            Ok(fd) => {
                *self = Self {
                    held: Some(fd),
                    ..Self::new(Arc::clone(&self.power))
                };
                Ok(())
            }
            Err(error) => {
                self.retry_at = Some(now + RETRY_AFTER);
                // Suspend already under way: the next try after waking works.
                if error.contains("OperationInProgress") || self.reported {
                    return Ok(());
                }
                self.reported = true;
                Err(format!("Could not keep this computer awake: {error}"))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fd() -> Result<SleepGuard, String> {
        Ok(SleepGuard::new(std::fs::File::open("/dev/null").unwrap()))
    }

    fn awake() -> StayAwake {
        StayAwake::new(Arc::new(crate::platform::fake::FakePower::default()))
    }

    #[test]
    fn apply_asks_logind_off_the_calling_thread_and_takes_the_answer_later() {
        let mut awake = awake();
        let started = Instant::now();
        assert!(awake.apply(true).is_ok());
        // Whatever the platform says, the caller was not made to wait for it.
        assert!(started.elapsed() < Duration::from_secs(1));
        for _ in 0..200 {
            let _ = awake.apply(true);
            if awake.pending.is_none() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(awake.pending.is_none(), "the answer was taken");
    }

    #[test]
    fn a_refusal_is_retried_and_reported_once() {
        let mut awake = awake();
        let start = Instant::now();
        let refused = || Err("org.freedesktop.DBus.Error.AccessDenied".to_string());

        assert!(awake.apply_with(true, start, refused).is_err());
        assert!(awake
            .apply_with(true, start, || panic!("asked again too soon"))
            .is_ok());
        assert!(awake.apply_with(true, start + RETRY_AFTER, refused).is_ok());
        assert!(awake.apply_with(true, start + RETRY_AFTER * 2, fd).is_ok());
        assert!(awake.held.is_some());
    }

    #[test]
    fn asking_during_a_suspend_is_silent_and_retried() {
        let mut awake = awake();
        let start = Instant::now();
        let busy = || Err("GDBus.Error:org.freedesktop.login1.OperationInProgress".to_string());

        assert!(awake.apply_with(true, start, busy).is_ok());
        assert!(awake.apply_with(true, start + RETRY_AFTER, fd).is_ok());
        assert!(awake.held.is_some());
        assert!(awake.apply_with(false, start + RETRY_AFTER, fd).is_ok());
        assert!(awake.held.is_none());
    }
}
