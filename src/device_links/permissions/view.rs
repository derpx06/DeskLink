//! The effective view of a live peer: [`super::effective()`] fed from the
//! handover lists, the peer's reports and this computer's own state, for the
//! UI to read from `DeviceView::permissions`.

use serde::{Deserialize, Serialize};

use crate::device_links::features::{has_peer_profile, peer_accepts};
use crate::device_links::packet::*;

use super::effective::{effective, Effective, LocalState, Negotiated};
use super::model::{Grant, Key};
use super::store;

/// One feature of one peer, as a screen shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionRow {
    pub key: Key,
    pub effective: Effective,
}

/// The packet types this computer sends to use `key` on a peer: all must be
/// in the peer's handover `incoming` list (`peer_accepts`). Screen and
/// control share the pointer/keys capability the phone-screen window uses;
/// the terminal channel carries no feature packet.
pub fn packets_for(key: Key) -> &'static [&'static str] {
    match key {
        // Viewing a screen is `desklink.remote-session.v1`, which no list carries:
        // its gate is the capability (`caps`), not a packet type.
        Key::Screen => &[],
        Key::Control => &[PACKET_TYPE_MOUSEPAD_REQUEST],
        Key::Notifications => &[PACKET_TYPE_NOTIFICATION],
        Key::Clipboard => &[PACKET_TYPE_CLIPBOARD],
        Key::Files | Key::Photos => &[PACKET_TYPE_SHARE_REQUEST],
        Key::Terminals => &[],
        Key::Glide => &[PACKET_TYPE_SHARE_INPUT_DEVICES_REQUEST],
        Key::Unlock => &[PACKET_TYPE_LOCK_REQUEST],
        Key::Contacts => &[PACKET_TYPE_CONTACTS_REQUEST_ALL_UIDS_TIMESTAMPS],
        Key::Calls => &[PACKET_TYPE_TELEPHONY_REQUEST],
        Key::Media => &[PACKET_TYPE_MPRIS_REQUEST],
        Key::Dnd => &[PACKET_TYPE_SETTINGS],
        Key::KeepAwake => &[PACKET_TYPE_SETTINGS_REQUEST],
    }
}

/// Step 1 for `key` with `device_id`, from the handover intersection.
pub fn negotiated(device_id: &str, key: Key) -> Negotiated {
    if !has_peer_profile(device_id) {
        Negotiated::NoHandover
    } else if crate::device_links::caps::peer_caps(device_id).is_some_and(|peer| {
        !super::effective::compat(
            key,
            &crate::device_links::caps::local().into_iter().collect(),
            &peer,
        )
    }) {
        // The compatibility matrix: the row stays, disabled with its reason
        // ("Not available on <peer>"), never a button refused later.
        Negotiated::NotOnPeer
    } else if packets_for(key)
        .iter()
        .all(|packet| peer_accepts(device_id, packet))
    {
        Negotiated::Yes
    } else {
        Negotiated::Missing
    }
}

/// The grant to judge `key` by, and why it is blocked.
///
/// A peer that never sent `desklink.permissions` has no `screen` grant: its
/// build prompts at every share, which is exactly `ask`.
fn grant(device_id: &str, key: Key) -> (Option<Grant>, Option<super::model::Reason>) {
    match store::grant_of(device_id, key) {
        (None, blocked) if key == Key::Screen && !store::has_report(device_id) => {
            (Some(Grant::Ask), blocked)
        }
        (None, blocked) => (
            // Glide has its own report on an older phone.
            crate::device_links::asks::phone_on(device_id, key.wire()).map(Grant::from_bool),
            blocked,
        ),
        other => other,
    }
}

/// What a screen shows for `key` of `device_id`. This computer needs nothing
/// from its own OS to *use* a peer's grants, so step 3 is always satisfied.
pub fn effective_for(device_id: &str, key: Key) -> Effective {
    let (grant, blocked) = grant(device_id, key);
    effective(
        key,
        negotiated(device_id, key),
        grant,
        blocked,
        LocalState::Ok,
    )
}

/// Every key's effective state for `device_id`.
pub fn rows(device_id: &str) -> Vec<PermissionRow> {
    Key::ALL
        .into_iter()
        .map(|key| PermissionRow {
            key,
            effective: effective_for(device_id, key),
        })
        .collect()
}

/// The first blocker of `key` for `device_id` (`evaluate`), with `local` the
/// state of this computer. `None`: it can work.
pub fn blocker_with(
    device_id: &str,
    key: Key,
    local: &super::health::Local,
) -> Option<crate::core::permissions::health::Blocker> {
    let (grant, blocked) = grant(device_id, key);
    crate::core::permissions::health::evaluate(
        key,
        negotiated(device_id, key),
        &super::health::here_for(local, key),
        &crate::core::permissions::health::PeerState {
            grant,
            blocked,
            req: store::req_of(device_id),
        },
    )
}

/// Every feature that cannot work with `device_id` now, with why.
pub fn blockers(device_id: &str) -> Vec<(Key, crate::core::permissions::health::Blocker)> {
    let local = super::health::Local::now(device_id);
    Key::ALL
        .into_iter()
        .filter_map(|key| Some((key, blocker_with(device_id, key, &local)?)))
        .collect()
}
