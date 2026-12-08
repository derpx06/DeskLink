//! What each peer last reported, in memory.
//!
//! Two layers per peer: its `desklink.permissions` report (authoritative once
//! it has sent one), and, for a build that never does, what its
//! `desklink.settings` report's `features` say, read through the legacy map
//! (`Key::from_legacy`). Nothing here is persisted, and both are forgotten on
//! unpair (`peers::forget_peer`). A report changes this store and nothing
//! else.

use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;

use super::model::{Grant, Key, Reason, Report};
use crate::core::permissions::health::{parse_req, Reported};

/// Peers kept at most (a paired list is far smaller).
const MAX_PEERS: usize = 64;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct PeerPermissions {
    report: Option<Report>,
    /// The `req` of its last report; `None`: it sent no `health` (an older
    /// build), so what it needs cannot be seen.
    req: Option<Vec<Reported>>,
    legacy: BTreeMap<Key, Grant>,
}

static PEERS: Mutex<Option<HashMap<String, PeerPermissions>>> = Mutex::new(None);

fn with<T>(job: impl FnOnce(&mut HashMap<String, PeerPermissions>) -> T) -> T {
    let mut guard = PEERS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    job(guard.get_or_insert_with(HashMap::new))
}

fn entry<'a>(
    peers: &'a mut HashMap<String, PeerPermissions>,
    device_id: &str,
) -> Option<&'a mut PeerPermissions> {
    if peers.len() >= MAX_PEERS && !peers.contains_key(device_id) {
        return None;
    }
    Some(peers.entry(device_id.to_string()).or_default())
}

/// Reads a `desklink.permissions` packet from `device_id` and keeps what it
/// says. Whether it was kept (a malformed one is ignored and logged).
pub fn on_packet(device_id: &str, packet: &crate::device_links::packet::NetworkPacket) -> bool {
    let report = match super::model::parse(packet) {
        Ok(report) => report,
        Err(why) => {
            debug_log!("[Permissions] ignored a malformed report from {device_id}: {why:?}");
            return false;
        }
    };
    with(|peers| match entry(peers, device_id) {
        Some(peer) => {
            peer.report = Some(report);
            peer.req = packet
                .body
                .get("health")
                .is_some_and(serde_json::Value::is_number)
                .then(|| parse_req(packet.body.get("req").unwrap_or(&serde_json::Value::Null)));
            true
        }
        None => false,
    })
}

/// Keeps what a `desklink.settings` report's `features` say about `device_id`
/// in the neutral names: a feature that is not a permission is skipped, and
/// so is anything that is not a boolean.
pub fn note_legacy(device_id: &str, features: &serde_json::Map<String, serde_json::Value>) {
    let legacy: BTreeMap<Key, Grant> = features
        .iter()
        .take(super::model::MAX_ENTRIES)
        .filter_map(|(name, value)| {
            Some((Key::from_legacy(name)?, Grant::from_bool(value.as_bool()?)))
        })
        .collect();
    with(|peers| {
        if let Some(peer) = entry(peers, device_id) {
            peer.legacy = legacy;
        }
    });
}

/// The grant `device_id` gives for `key`, and why it is blocked: its report
/// when it sent one (a missing key reads off), else what its settings report
/// said, else `None` (an older build that said nothing).
pub fn grant_of(device_id: &str, key: Key) -> (Option<Grant>, Option<Reason>) {
    with(|peers| resolve(peers.get(device_id), key))
}

fn resolve(peer: Option<&PeerPermissions>, key: Key) -> (Option<Grant>, Option<Reason>) {
    match peer {
        Some(PeerPermissions {
            report: Some(report),
            ..
        }) => (Some(report.grant(key)), report.blocked(key)),
        Some(peer) => (peer.legacy.get(&key).copied(), None),
        None => (None, None),
    }
}

/// What `device_id` reports it needs (`req`); empty from a build that sends
/// no `health`.
pub fn req_of(device_id: &str) -> Vec<Reported> {
    with(|peers| {
        peers
            .get(device_id)
            .and_then(|peer| peer.req.clone())
            .unwrap_or_default()
    })
}

/// Whether the peer ever sent a `desklink.permissions` report.
pub fn has_report(device_id: &str) -> bool {
    with(|peers| {
        peers
            .get(device_id)
            .is_some_and(|peer| peer.report.is_some())
    })
}

/// Forgets everything held for `device_id` (unpaired).
pub fn forget(device_id: &str) {
    with(|peers| {
        peers.remove(device_id);
    });
}
