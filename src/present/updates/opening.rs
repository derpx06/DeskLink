//! What each open of the window does about the update popup: pure state, tested without a display. Each open gets a fresh
//! id, claimed before anything is planned; a poller or a late answer belongs to one open id and does nothing once a
//! newer open began (or the window was hidden again).

use crate::update::{
    plan_open, settle, Decision, OpenGuard, OpenInput, OpenPlan, Snapshot, Status,
};

/// What an open does next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Step {
    Nothing,
    Show {
        required: bool,
    },
    /// A check was sent; look for its answer for at most the open budget.
    Refresh,
}

/// The open ids and pollers: pure state, no widgets.
#[derive(Debug, Default)]
pub(crate) struct State {
    guard: OpenGuard,
    current: u64,
}

impl State {
    /// A new open (the window shown after being hidden): its id is claimed
    /// BEFORE anything is planned, which retires the older open's pollers.
    /// Disabled checks plan from the cache alone (no refresh, no network) and
    /// only a Required update shows then.
    pub(crate) fn open(&mut self, snapshot: &Snapshot, blocked: bool) -> (u64, Step) {
        let previous = self.guard.decided();
        let id = self.guard.begin();
        self.current = id;
        self.guard.claim(id);
        if matches!(snapshot.status, Status::NotConfigured) {
            return (id, Step::Nothing);
        }
        let disabled = matches!(snapshot.status, Status::Disabled);
        if disabled && !matches!(snapshot.decision, Decision::Required(_)) {
            return (id, Step::Nothing);
        }
        let input = OpenInput {
            open_id: id,
            decided_open: previous,
            active: true,
            cached: snapshot.decision.clone(),
            // Disabled: never stale, so never a refresh.
            cache_age: if disabled {
                Some(0)
            } else {
                snapshot.cache_age
            },
            blocked,
            forced: false,
        };
        let step = match plan_open(&input) {
            OpenPlan::Nothing | OpenPlan::Wait => Step::Nothing,
            OpenPlan::Show { required } => Step::Show { required },
            OpenPlan::Refresh => Step::Refresh,
        };
        (id, step)
    }

    /// Whether `id` is still the latest open (a poller of an older one stops).
    pub(crate) fn is_current(&self, id: u64) -> bool {
        self.current == id
    }

    /// The refresh of open `id` ended: `answered_ms` is when its answer came
    /// (`None` when it failed). A stale open, a hidden window or a busy
    /// screen show nothing.
    pub(crate) fn settled(
        &self,
        id: u64,
        visible: bool,
        blocked: bool,
        answered_ms: Option<u64>,
        decision: &Decision,
    ) -> Step {
        if !self.is_current(id) || !visible {
            return Step::Nothing;
        }
        match settle(answered_ms, decision, blocked) {
            OpenPlan::Show { required } => Step::Show { required },
            _ => Step::Nothing,
        }
    }
}
