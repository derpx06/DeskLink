//! Any-to-any permissions (`docs/ANY-TO-ANY.md` sections 2 and 3, fixture
//! `testdata/permissions.json`, shared with the phone).
//!
//! `desklink.permissions` says what a device allows *this peer* to do to it
//! (`grants`: on, off, ask) and what stops it right now (`blocked`: a reason
//! from a closed set). It is a **report, never a command**: what a peer says
//! here changes nothing on this computer except [`store`], and asking a peer
//! to allow something is still `desklink.settings.request` (`asks`), where
//! only the answerer's person turns anything on.
//!
//! - [`model`]: the neutral keys, states and reasons, the legacy key map, and
//!   parsing/building the packet.
//! - [`local`]: this computer's own report for one peer, from its per-peer
//!   settings.
//! - [`store`]: what each peer last reported, in memory, forgotten on unpair
//!   (`peers::forget_peer`).
//! - [`effective`]: the one pure function every screen reads (negotiated,
//!   peer grant, local OS), and [`view`], which feeds it for a live peer.

pub use crate::core::permissions::{effective, model};
pub mod health;
pub mod local;
pub mod store;
pub mod view;

pub use effective::{Effective, Why};
pub use model::{Key, Reason};
pub use view::PermissionRow;

use super::packet::NetworkPacket;

/// A peer's `desklink.permissions`, received on a connection with the
/// peer process `instance`: kept in the [`store`] (a report, nothing else
/// changes), and its `rev` remembered for delta resync once it is. A
/// malformed one is ignored, and what was remembered of the feature goes, so
/// the next `have` does not claim a snapshot that was not applied.
pub(crate) fn on_report(device_id: &str, instance: Option<&str>, packet: &NetworkPacket) {
    // How the peer answered an ask (`ans`): a report like the rest.
    super::fix_ask::on_report(device_id, packet);
    if store::on_packet(device_id, packet) {
        super::sync::note_received(device_id, instance, "permissions", packet);
    } else {
        super::sync::forget_feature(device_id, "permissions");
    }
}

#[cfg(test)]
mod tests;
