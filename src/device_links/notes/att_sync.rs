//! The attachment side of one connection with one phone that has
//! `desklink.notes.att.v1` (`docs/protocol/notes-att-v1.md` sections 5 and 6):
//! asks for the blobs this desk lacks (`attneed`, images first), serves the
//! ones the phone asks for (two at a time), verifies what arrives (SHA-256 and
//! size) and says `attack`. Pure logic over a [`BlobStore`] and four closures
//! (packets out, a send to start, the clock, a status sink), so a fake phone
//! can drive it; a new connection is a new [`Session`] (tries are per
//! connection). The glue to the daemon is `att_hub`.
//!
//! Sibling edges: `att_store`, `meta` (limits and the quota verdict).

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;
use std::sync::Arc;

use super::att_store::{AttError, BlobStore};
use super::meta::{
    store_verdict_in, valid_attnone_reason, valid_hash, within_kind_limits, StoreVerdict,
    FILE_MAX_BYTES,
};
use crate::device_links::packet::{NetworkPacket, PACKET_TYPE_NOTES};

/// Hashes in one `attneed`/`attack`.
pub(crate) const MAX_ITEMS: usize = 100;
/// Bad copies of one hash per connection before it is parked.
pub(crate) const MAX_TRIES: u32 = 3;
/// How long a peer that said `full` is left alone.
pub(crate) const FULL_BACKOFF_MS: i64 = 60_000;
/// How long a cut or refused receive waits before it is asked for again.
pub(crate) const RECEIVE_RETRY_MS: i64 = 10_000;
/// Transfers of ours in flight at once.
pub(crate) const CONCURRENT: usize = 2;
/// A send that nothing ended is let go after this (its temp copy goes).
pub(crate) const SEND_STALE_MS: i64 = 10 * 60 * 1000;

/// One attachment this desk wants: a live manifest entry whose blob is missing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Want {
    pub(crate) hash: String,
    pub(crate) size: u64,
    pub(crate) mime: String,
}

impl Want {
    /// Transfer order: images, then audio, then files, video last.
    fn rank(&self) -> u8 {
        let mime = self.mime.as_str();
        if mime.starts_with("image/") {
            0
        } else if mime.starts_with("audio/") {
            1
        } else if mime.starts_with("video/") {
            3
        } else {
            2
        }
    }

    /// Whether the offered size is within its kind's limit.
    fn within_limit(&self, size: u64) -> bool {
        i64::try_from(size).is_ok_and(|size| within_kind_limits(&self.mime, size, None))
    }
}

/// What the UI shows about a blob on its way (device-wide; never a name).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Progress {
    Waiting,
    Failed,
}

/// Why an offer is not taken (the file error the receiver answers with).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Verdict {
    Accept,
    /// Not asked for, a wrong size, or already held: `refused`.
    Refused,
    /// The store would pass its cap: `storage-full`.
    Full,
}

/// Starts a send of a held blob (hash, size).
pub(crate) type StartSend = dyn Fn(&str, u64) + Send;
/// Where the per-blob status goes.
pub(crate) type StatusSink = dyn Fn(&str, Option<Progress>) + Send;

pub(crate) struct Env {
    pub(crate) store: Arc<BlobStore>,
    pub(crate) wants: Box<dyn Fn() -> Vec<Want> + Send>,
    pub(crate) out: Box<dyn Fn(NetworkPacket) + Send>,
    /// Starts the transfer of a held blob (hash, size); `send_ended` follows.
    pub(crate) start_send: Box<StartSend>,
    pub(crate) now: Box<dyn Fn() -> i64 + Send>,
    /// The store's cap in bytes (2 GiB; tests make it small).
    pub(crate) cap: Box<dyn Fn() -> i64 + Send>,
    pub(crate) status: Box<StatusSink>,
}

pub(crate) struct Session {
    env: Env,
    /// Hashes asked for on this connection (with the manifest size).
    asked: HashMap<String, u64>,
    tries: HashMap<String, u32>,
    not_before: HashMap<String, i64>,
    /// Said `gone` until the note's `mh` changes.
    gone: HashSet<String>,
    too_large: HashSet<String>,
    parked: HashSet<String>,
    queue: VecDeque<String>,
    /// Sends in flight (hash, when started).
    active: HashMap<String, i64>,
}

// ── The ops (shapes pinned by `notes_att.json` "ops") ──────────────────────

fn op(name: &str) -> NetworkPacket {
    let mut packet = NetworkPacket::new(PACKET_TYPE_NOTES);
    packet.set("op", name);
    packet
}

pub(crate) fn need_packet(hashes: &[String]) -> NetworkPacket {
    let mut packet = op("attneed");
    packet.set("items", hashes.to_vec());
    packet
}

pub(crate) fn ack_packet(hashes: &[String]) -> NetworkPacket {
    let mut packet = op("attack");
    packet.set("items", hashes.to_vec());
    packet
}

pub(crate) fn none_packet(hash: &str, reason: &str) -> NetworkPacket {
    let mut packet = op("attnone");
    packet.set("h", hash);
    packet.set("reason", reason);
    packet
}

/// The hashes of an `attneed`/`attack`: `None` when malformed (over 100, or
/// any entry not a lowercase SHA-256).
pub(crate) fn hashes_of(packet: &NetworkPacket) -> Option<Vec<String>> {
    let items = packet.body.get("items")?.as_array()?;
    if items.len() > MAX_ITEMS {
        return None;
    }
    items
        .iter()
        .map(|item| item.as_str().filter(|h| valid_hash(h)).map(str::to_string))
        .collect()
}

/// The (hash, reason) of an `attnone`; `None` when malformed.
pub(crate) fn none_of(packet: &NetworkPacket) -> Option<(String, String)> {
    let hash = packet.body.get("h")?.as_str().filter(|h| valid_hash(h))?;
    let reason = packet
        .body
        .get("reason")?
        .as_str()
        .filter(|r| valid_attnone_reason(r))?;
    Some((hash.to_string(), reason.to_string()))
}

/// Whether `packet` is one of the three att ops.
pub(crate) fn is_att_op(packet: &NetworkPacket) -> bool {
    packet.packet_type == PACKET_TYPE_NOTES
        && matches!(packet.get_str("op"), Some("attneed" | "attack" | "attnone"))
}

impl Session {
    pub(crate) fn new(env: Env) -> Self {
        Self {
            env,
            asked: HashMap::new(),
            tries: HashMap::new(),
            not_before: HashMap::new(),
            gone: HashSet::new(),
            too_large: HashSet::new(),
            parked: HashSet::new(),
            queue: VecDeque::new(),
            active: HashMap::new(),
        }
    }

    fn set_status(&self, hash: &str, progress: Option<Progress>) {
        (self.env.status)(hash, progress);
    }

    /// Hashes that could not be fetched (three bad copies, or the phone said
    /// it cannot send): the UI offers Retry.
    #[cfg(test)]
    pub(crate) fn failed(&self) -> HashSet<String> {
        self.parked.union(&self.too_large).cloned().collect()
    }

    // ── Asking ─────────────────────────────────────────────────────────────

    /// `attneed` for what is missing and not already asked, in transfer order.
    /// Call after a note landed, on feature-ready, when a transfer ends and
    /// when a back-off passes.
    pub(crate) fn scan(&mut self) {
        let now = (self.env.now)();
        let used = self.env.store.used();
        let mut missing: Vec<Want> = (self.env.wants)()
            .into_iter()
            .filter(|want| {
                !self.asked.contains_key(&want.hash)
                    && !self.gone.contains(&want.hash)
                    && !self.too_large.contains(&want.hash)
                    && !self.parked.contains(&want.hash)
                    && self.not_before.get(&want.hash).is_none_or(|at| *at <= now)
                    && !self.env.store.has(&want.hash)
            })
            .collect();
        missing.sort_by(|a, b| (a.rank(), a.size, &a.hash).cmp(&(b.rank(), b.size, &b.hash)));
        let room = MAX_ITEMS.saturating_sub(self.asked.len());
        let mut ask = Vec::new();
        for want in missing {
            if ask.len() >= room {
                break;
            }
            let verdict = i64::try_from(want.size).map_or(StoreVerdict::Refuse, |size| {
                store_verdict_in(
                    i64::try_from(used).unwrap_or(i64::MAX),
                    size,
                    (self.env.cap)(),
                )
            });
            if verdict == StoreVerdict::Refuse || !want.within_limit(want.size) {
                self.set_status(&want.hash, Some(Progress::Failed));
            } else {
                ask.push(want);
            }
        }
        for chunk in ask.chunks(MAX_ITEMS) {
            for want in chunk {
                self.asked.insert(want.hash.clone(), want.size);
                self.set_status(&want.hash, Some(Progress::Waiting));
            }
            let hashes: Vec<String> = chunk.iter().map(|w| w.hash.clone()).collect();
            (self.env.out)(need_packet(&hashes));
        }
    }

    /// The phone's note changed (its `mh` moved): a blob it said it did not
    /// have may be there now.
    pub(crate) fn peer_note_changed(&mut self) {
        self.gone.clear();
    }

    /// "Retry": forgets the parked and too-large marks and asks again.
    pub(crate) fn retry(&mut self) {
        for hash in self.parked.drain().chain(self.too_large.drain()) {
            (self.env.status)(&hash, None);
        }
        self.tries.clear();
        self.not_before.clear();
        self.gone.clear();
        self.scan();
    }

    // ── Packets ────────────────────────────────────────────────────────────

    /// An `attneed`, `attack` or `attnone` of the phone; anything else, and
    /// anything malformed, is ignored.
    pub(crate) fn on_packet(&mut self, packet: &NetworkPacket) {
        match packet.get_str("op") {
            Some("attneed") => {
                for hash in hashes_of(packet).unwrap_or_default() {
                    self.serve(&hash);
                }
            }
            Some("attack") => {
                // The phone has it: the send is over (and its temp copy can go).
                for hash in hashes_of(packet).unwrap_or_default() {
                    self.send_ended(&hash);
                }
            }
            Some("attnone") => {
                if let Some((hash, reason)) = none_of(packet) {
                    self.none_from(&hash, &reason);
                }
            }
            _ => {}
        }
    }

    fn serve(&mut self, hash: &str) {
        self.release_stale();
        let Some(size) = self.env.store.size(hash) else {
            return (self.env.out)(none_packet(hash, "gone"));
        };
        if size > FILE_MAX_BYTES as u64 {
            (self.env.out)(none_packet(hash, "toolarge"));
        } else if self.queue.iter().any(|queued| queued == hash) {
            // Already waiting its turn.
        } else if self.active.remove(hash).is_some() {
            // Asked again while it is "being sent": a phone only asks again
            // once its first receive ended (refused or cut), so that send is
            // over; it goes again now, and the file engine resumes it by block.
            self.queue.push_back(hash.to_string());
            self.pump();
        } else if self.queue.len() + self.active.len() >= MAX_ITEMS {
            (self.env.out)(none_packet(hash, "full"));
        } else {
            self.queue.push_back(hash.to_string());
            self.pump();
        }
    }

    fn pump(&mut self) {
        while self.active.len() < CONCURRENT {
            let Some(hash) = self.queue.pop_front() else {
                return;
            };
            let Some(size) = self.env.store.size(&hash) else {
                (self.env.out)(none_packet(&hash, "gone"));
                continue;
            };
            self.active.insert(hash.clone(), (self.env.now)());
            (self.env.start_send)(&hash, size);
        }
    }

    /// Lets go of sends nothing ended for [`SEND_STALE_MS`].
    fn release_stale(&mut self) {
        let now = (self.env.now)();
        let stale: Vec<String> = self
            .active
            .iter()
            .filter(|(_, started)| now - **started >= SEND_STALE_MS)
            .map(|(hash, _)| hash.clone())
            .collect();
        for hash in stale {
            self.send_ended(&hash);
        }
    }

    /// A send of ours ended (delivered, refused or cut): the next one starts.
    pub(crate) fn send_ended(&mut self, hash: &str) {
        self.active.remove(hash);
        self.pump();
    }

    /// Hashes being sent now.
    pub(crate) fn sending(&self) -> Vec<String> {
        self.active.keys().cloned().collect()
    }

    fn none_from(&mut self, hash: &str, reason: &str) {
        if self.asked.remove(hash).is_none() {
            return;
        }
        self.set_status(hash, None);
        match reason {
            "gone" => {
                self.gone.insert(hash.to_string());
            }
            "toolarge" => {
                self.too_large.insert(hash.to_string());
                self.set_status(hash, Some(Progress::Failed));
            }
            "full" => {
                let at = (self.env.now)() + FULL_BACKOFF_MS;
                self.not_before.insert(hash.to_string(), at);
            }
            _ => {}
        }
    }

    // ── Receiving ──────────────────────────────────────────────────────────

    /// Whether an offer of `hash` with `size` is one we asked for and may take
    /// (nothing is stored for an unrequested file).
    pub(crate) fn accepts(&self, hash: &str, size: u64) -> Verdict {
        if self.asked.get(hash) != Some(&size) || self.env.store.has(hash) {
            return Verdict::Refused;
        }
        let over = i64::try_from(size).map_or(StoreVerdict::Refuse, |size| {
            store_verdict_in(
                i64::try_from(self.env.store.used()).unwrap_or(i64::MAX),
                size,
                (self.env.cap)(),
            )
        });
        if over == StoreVerdict::Refuse {
            Verdict::Full
        } else {
            Verdict::Accept
        }
    }

    /// The file for `hash` arrived at `partial` (always deleted here): checked
    /// (SHA-256 and size against the manifest's) and stored, then `attack`. A
    /// bad copy is discarded and counted (three per connection, then parked).
    /// Whether the blob is now held.
    pub(crate) fn received(&mut self, hash: &str, size: u64, partial: &Path) -> bool {
        let known = self.asked.get(hash).copied();
        // Taken even when the ask was forgotten meanwhile (a transfer replaced
        // by a re-offer), but only for what a live note wants at this size.
        let wanted = known == Some(size)
            || (self.env.wants)()
                .iter()
                .any(|want| want.hash == hash && want.size == size);
        if !wanted {
            let _ = std::fs::remove_file(partial);
            return false;
        }
        let result = std::fs::File::open(partial)
            .map_err(AttError::from)
            .and_then(|mut file| {
                self.env.store.put(
                    &mut file,
                    FILE_MAX_BYTES as u64,
                    Some((hash, size)),
                    (self.env.cap)() as u64,
                )
            });
        let _ = std::fs::remove_file(partial);
        match result {
            Ok(_) => {
                self.asked.remove(hash);
                self.tries.remove(hash);
                self.set_status(hash, None);
                (self.env.out)(ack_packet(&[hash.to_string()]));
                self.scan();
                true
            }
            Err(AttError::Full) => {
                self.asked.remove(hash);
                let at = (self.env.now)() + FULL_BACKOFF_MS;
                self.not_before.insert(hash.to_string(), at);
                self.set_status(hash, Some(Progress::Failed));
                false
            }
            Err(_) => {
                self.bad(hash);
                false
            }
        }
    }

    fn bad(&mut self, hash: &str) {
        self.asked.remove(hash);
        let tries = self.tries.get(hash).copied().unwrap_or(0) + 1;
        self.tries.insert(hash.to_string(), tries);
        if tries >= MAX_TRIES {
            self.parked.insert(hash.to_string());
            self.set_status(hash, Some(Progress::Failed));
        } else {
            self.set_status(hash, Some(Progress::Waiting));
            self.scan();
        }
    }

    /// A transfer we receive ended without a file (cut or refused): asked
    /// again by the next [`scan`](Self::scan), not counted as a bad copy.
    pub(crate) fn receive_ended(&mut self, hash: &str) {
        if self.asked.remove(hash).is_some() {
            self.set_status(hash, Some(Progress::Waiting));
            // Not at once: a phone that keeps refusing is not asked in a loop.
            let at = (self.env.now)() + RECEIVE_RETRY_MS;
            self.not_before.insert(hash.to_string(), at);
        }
    }

    /// When the next back-off ends (ms), for a re-scan then.
    pub(crate) fn next_due(&self) -> Option<i64> {
        let now = (self.env.now)();
        self.not_before
            .values()
            .filter(|at| **at > now)
            .min()
            .copied()
    }

    /// The link went: everything outstanding is forgotten here (the next
    /// connection starts clean and asks again).
    pub(crate) fn closed(&mut self) {
        for hash in std::mem::take(&mut self.asked).into_keys() {
            self.set_status(&hash, None);
        }
        for hash in self.parked.iter().chain(self.too_large.iter()) {
            self.set_status(hash, None);
        }
        self.queue.clear();
        self.active.clear();
    }
}

/// Whether a JSON value is a body with a valid att op shape (tests).
#[cfg(test)]
pub(crate) fn op_is_valid(packet: &serde_json::Value) -> bool {
    let mut p = NetworkPacket::new(PACKET_TYPE_NOTES);
    if let Some(object) = packet.as_object() {
        for (key, value) in object {
            if key != "type" {
                p.set(key, value.clone());
            }
        }
    }
    match p.get_str("op") {
        Some("attneed" | "attack") => hashes_of(&p).is_some(),
        Some("attnone") => none_of(&p).is_some(),
        _ => false,
    }
}
