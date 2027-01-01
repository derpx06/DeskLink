//! Gives a direct path its chance before a relayed one.
//!
//! libnice nominates as soon as two pairs work and never goes back
//! (`priv_conn_check_tick_stream_nominate`). Relayed pairs often work first,
//! because a direct one may lose its first packets to a NAT or need another
//! round trip; the connection then stayed on paid, slower relay traffic for as
//! long as it lived. So relay candidates, ours and the phone's, are let in only
//! [`HOLD`] after the peer was made. The phone's libwebrtc moves to a better
//! pair by itself and needs none of this.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Room for STUN, one message each way and one repeated check at 300 ms of
/// round trip; what a connection that needs the relay waits longer.
const HOLD: Duration = Duration::from_millis(1500);

#[derive(Clone)]
pub(super) struct RelayHold {
    until: Instant,
    /// A relay candidate is waiting: "no more candidates" must not overtake it.
    holding: Arc<AtomicBool>,
}

impl RelayHold {
    /// `relay_only`: there is no direct path to wait for.
    pub(super) fn new(relay_only: bool) -> Self {
        let hold = if relay_only { Duration::ZERO } else { HOLD };
        Self {
            until: Instant::now() + hold,
            holding: Arc::default(),
        }
    }

    /// Runs `deliver` for `candidate` (`None`: there are no more), now or once
    /// the hold is over.
    pub(super) fn pass(&self, candidate: Option<&str>, deliver: impl FnOnce() + Send + 'static) {
        let relayed = candidate.is_some_and(|candidate| candidate.contains(" typ relay"));
        if relayed {
            self.holding.store(true, Ordering::Release);
        }
        let mut wait = self.until.saturating_duration_since(Instant::now());
        let held = relayed || (candidate.is_none() && self.holding.load(Ordering::Acquire));
        if !held || wait.is_zero() {
            return deliver();
        }
        if candidate.is_none() {
            wait += Duration::from_millis(50);
        }
        std::thread::spawn(move || {
            std::thread::sleep(wait);
            deliver();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn a_relay_candidate_waits_and_nothing_overtakes_or_delays_the_others() {
        let (sender, arrived) = channel();
        let started = Instant::now();
        let ours = RelayHold::new(false);
        let theirs = RelayHold::new(false);
        let give = |hold: &RelayHold, candidate: Option<&str>, name: &'static str| {
            let sender = sender.clone();
            hold.pass(candidate, move || sender.send(name).unwrap());
        };
        give(
            &ours,
            Some("candidate:1 1 UDP 5 5.5.5.10 9 typ relay raddr 0.0.0.0 rport 9"),
            "relay",
        );
        give(&ours, None, "end");
        give(
            &ours,
            Some("candidate:2 1 UDP 9 10.0.0.2 9 typ host"),
            "host",
        );
        give(&theirs, None, "end without a relay");
        assert_eq!(arrived.try_recv(), Ok("host"));
        assert_eq!(arrived.try_recv(), Ok("end without a relay"));
        assert!(arrived.try_recv().is_err());
        assert_eq!(arrived.recv(), Ok("relay"));
        assert!(started.elapsed() >= HOLD);
        assert_eq!(arrived.recv(), Ok("end"));
        // Over: nothing waits any more, and never with the relay forced.
        give(&ours, Some("typ relay"), "none");
        give(&ours, Some("x typ relay"), "late");
        give(&RelayHold::new(true), Some("x typ relay"), "only");
        assert_eq!(
            arrived.try_iter().collect::<Vec<_>>(),
            ["none", "late", "only"]
        );
    }
}
