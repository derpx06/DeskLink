//! The effective view (`docs/ANY-TO-ANY.md` section 3): the one function
//! every screen reads. Pure, so the shared fixture's table is tested row by
//! row.

use serde::{Deserialize, Serialize};

use super::model::{Grant, Key, Reason};

/// Step 1: whether both sides' handover lists carry the packet types the
/// feature needs (the intersection, never the identity list).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Negotiated {
    /// No handover recorded yet.
    NoHandover,
    /// A handover, and a type the feature needs is not in both lists.
    Missing,
    Yes,
}

/// Step 3: what this device needs to use the feature (its own OS).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalState {
    Ok,
    // Nothing this computer needs from its own OS to *use* a peer's grants is
    // modelled yet (the fixture's `os_permission_missing` row is the
    // contract); the phone fills it from Android permissions.
    #[allow(dead_code)]
    Blocked(Reason),
}

/// Why a feature is off, for a tooltip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Why {
    /// The handover has not finished.
    Connecting,
    /// The peer cannot (its build, its OS, its state).
    Peer(Reason),
    /// This device cannot (its OS permission).
    Here(Reason),
}

impl Why {
    /// The fixture's name for it (`disabled:<name>`).
    pub fn wire(self) -> &'static str {
        match self {
            Why::Connecting => "connecting",
            Why::Peer(reason) | Why::Here(reason) => reason.wire(),
        }
    }

    /// A line for a tooltip, about `peer` (its name).
    pub fn words(self, peer: &str) -> String {
        match self {
            Why::Connecting => format!("Connecting to {peer}…"),
            Why::Peer(reason) => reason.words_for_peer(peer),
            Why::Here(reason) => reason.words_here().to_string(),
        }
    }
}

/// What a screen shows for a feature of one peer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Effective {
    /// Usable now (the peer allows it, or prompts at each use there).
    Enabled,
    /// The peer has it off: the button is "Ask <name> to allow".
    AskPeer(Key),
    Disabled(Why),
}

/// The effective state of one feature: negotiated, then the peer's grant,
/// then this device's own OS.
///
/// - not negotiated: `Disabled(Connecting)` before the handover,
///   `Disabled(Peer(NotSupported))` after it;
/// - the peer reports the key blocked (its grant reads off): `Disabled` with
///   its reason;
/// - grant `on` or `ask`: `Enabled`, unless this device lacks what it needs
///   (`Disabled(Here(..))`); `ask` is enabled because the prompt is on the
///   peer;
/// - grant `off`, or the peer never reported (`None`, an older build):
///   `AskPeer(key)`.
pub fn effective(
    key: Key,
    negotiated: Negotiated,
    peer_grant: Option<Grant>,
    peer_blocked: Option<Reason>,
    local: LocalState,
) -> Effective {
    match negotiated {
        Negotiated::NoHandover => return Effective::Disabled(Why::Connecting),
        Negotiated::Missing => return Effective::Disabled(Why::Peer(Reason::NotSupported)),
        Negotiated::Yes => {}
    }
    if let Some(reason) = peer_blocked {
        return Effective::Disabled(Why::Peer(reason));
    }
    match peer_grant {
        Some(Grant::On | Grant::Ask) => match local {
            LocalState::Ok => Effective::Enabled,
            LocalState::Blocked(reason) => Effective::Disabled(Why::Here(reason)),
        },
        Some(Grant::Off) | None => Effective::AskPeer(key),
    }
}
