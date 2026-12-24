//! When the edge is armed, again and again, and what the capture says about itself: the part of a capture session that
//! is the same on every system.
//!
//! Sibling edges: none (the parent's limits only).

use super::*;

/// A portal signal, queued by its handler for the worker.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Signal {
    Activated { id: u32, cursor: (f64, f64) },
    Deactivated,
    Disabled,
    ZonesChanged,
    Closed,
}

pub(super) const MINUTE: Duration = Duration::from_secs(60);

/// Why an arming failed, and so what follows.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum ArmError {
    /// The desktop no longer knows the session: GNOME drops its half when the
    /// screen locks and the portal's half lingers, answering every GetZones
    /// with "denied". Only a new session (a new dialog) can work.
    Gone(String),
    /// Anything else (zones changed mid-way, no edge yet, Enable refused):
    /// tried again, never given up.
    Retry(String),
}

/// When the barrier may next be armed, given the armings of the last minute.
pub(super) fn next_arm_at(armed: &VecDeque<Instant>, now: Instant) -> Instant {
    armed
        .iter()
        .rev()
        .nth(REARMS_PER_MINUTE - 1)
        .map_or(now, |at| (*at + MINUTE).max(now))
}

/// How long after the `failures`-th failed arming in a row to try again: at
/// once (the zones are read afresh), then 1, 5, 15, 30 s, then every minute.
/// Before, three failures turned glide off for the rest of the run.
pub(super) fn arm_retry_after(failures: u32) -> Duration {
    const STEPS: [u64; 6] = [0, 1, 5, 15, 30, 60];
    let step = (failures.max(1) as usize - 1).min(STEPS.len() - 1);
    Duration::from_secs(STEPS[step])
}

/// Failed armings in a row before the window says so (it keeps trying).
pub(super) const ARM_RETRIES: u32 = 3;

/// The most GetZones + SetPointerBarriers + Enable may take together.
pub(super) const ARM_DEADLINE: Duration = Duration::from_secs(5);

/// The computer slept since the last look: its suspended time grew.
pub(super) fn slept(suspended_before: Duration, suspended_now: Duration) -> bool {
    suspended_now.saturating_sub(suspended_before) > Duration::from_secs(5)
}

/// How long to wait before arming again after the desktop disabled the edge
/// `disables` times this minute: at once for the first two (a monitor change
/// sends Disabled and ZonesChanged), then backing off like a failed arming,
/// so a desktop that keeps disabling it is not re-armed six times a minute
/// for ever.
pub(super) fn rearm_delay(disables: usize) -> Duration {
    if disables < 3 {
        Duration::ZERO
    } else {
        arm_retry_after(disables as u32 - 1)
    }
}

pub(super) fn next_generation() -> u64 {
    static GENERATIONS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    GENERATIONS.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// How long to wait before the `attempt`th (from 0) re-check: 2 s, 5 s, 15 s,
/// then every minute.
pub(super) fn retry_delay(attempt: u32) -> Duration {
    Duration::from_secs(match attempt {
        0 => 2,
        1 => 5,
        2 => 15,
        _ => 60,
    })
}
