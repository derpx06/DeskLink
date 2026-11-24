//! Snippets and notes (DeskLink 1.2, F6): the user's, kept here encrypted
//! whatever happens to the pairing, and synced with each connected phone.
//!
//! Both sides send an index on feature-ready and fetch what they lack or
//! what differs. Snippets: the newer `modified` wins. Notes: a version
//! edited from the other is taken; two versions edited from the same one
//! are both kept — the newer under the id, the other as a "conflicted copy"
//! under an id both sides derive alike, so neither has to send it.
//!
//! Layout: this file holds the limits, the sealed store and its packet entry
//! point, relaying to other phones and the shared size helpers; `model` the
//! snippet and note types, `merge` taking what a peer sends, `wire` the
//! packets, `edits` the window's changes. No cycles.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::packet::{NetworkPacket, PACKET_TYPE_NOTES, PACKET_TYPE_SNIPPETS};

mod att;
mod att_hub;
mod att_store;
mod att_sync;
mod edits;
mod merge;
mod meta;
mod model;
mod wire;
#[cfg(test)]
use edits::*;
use merge::*;
use meta::Meta;
use model::*;
use wire::*;

// The crate-facing surface (everything else stays inside).
#[cfg(test)]
pub(crate) use edits::new_note_refusal;
pub(crate) use edits::set_field;
pub(crate) use edits::{
    add_snippet, archive, delete_forever, delete_snippet, duplicate, duplicate_copies_preview,
    edit_note, edit_note_from, empty_trash, new_note, note, notes, purge_expired,
    remove_duplicate_copies, restore, snippets, trash, trash_days_left, trashed_notes,
};
pub(crate) use model::{Note, Snippet};
// Attachments (notes-att-v1): the editor's and the transfer manager's surface.
pub(crate) use att::{
    add as add_attachment, body_changes, clean_name, entries_of, format_ref, guess_mime, is_image,
    parse_ref, revive_in, status_for, tombstone_in, Added, AttRef, NoteStatus, Refusal,
};
pub(crate) use att_hub::{
    arrived as att_arrived, blobs as att_blobs, close as att_close, connected as att_connected,
    freeable as att_freeable, offer_verdict as att_offer_verdict, open as att_open,
    receive_ended as att_receive_ended, retry as att_retry, sent as att_sent,
    status_of as att_status_of, sweep as att_sweep, FOLDER as ATT_FOLDER,
};
pub(crate) use att_sync::{Progress as AttProgress, Verdict as AttVerdict};
pub(crate) use meta::PHOTO_PICK_MAX_BYTES;

/// The clock the editor's saves use (ms).
pub(crate) fn now_for_edits() -> i64 {
    now_ms()
}

/// Forgets the attachment sessions and statuses (tests that install a new shelf).
#[cfg(test)]
pub(crate) fn att_reset_for_test() {
    att_hub::reset_for_test();
}

/// Makes the attachment store's cap small (tests); `None` restores 2 GiB.
#[cfg(test)]
pub(crate) fn att_set_cap_for_test(cap: Option<i64>) {
    att_hub::CAP_FOR_TEST.store(cap.unwrap_or(0), std::sync::atomic::Ordering::Relaxed);
}

/// Writes a meta field on a bare note, for the window's tests.
#[cfg(test)]
pub(crate) fn set_field_in_test(note: &mut Note, name: &str, value: Value) {
    let mut meta = note.meta.take().unwrap_or_default();
    meta.set(name, value, 1);
    note.meta = Some(meta);
}

/// An empty meta, for the window's tests.
#[cfg(test)]
pub(crate) fn meta_for_test() -> meta::Meta {
    meta::Meta::default()
}

/// The note keys older builds know (everything else is meta or `extra`).
const NOTE_KEYS: [&str; 9] = [
    "id",
    "title",
    "body",
    "pinned",
    "created",
    "modified",
    "parent",
    "ancestors",
    "deleted",
];
const MAX_ID_CHARS: usize = 128;
const MAX_SNIPPETS: usize = 500;
const MAX_SNIPPET_BYTES: usize = 16 * 1024;
const MAX_SNIPPET_TITLE_CHARS: usize = 120;
const MAX_NOTES: usize = 2000;
const MAX_NOTE_TITLE_CHARS: usize = 200;
/// A note's body: its JSON (escaped) must fit one packet on the wire, so
/// half the packet budget.
const MAX_NOTE_BYTES: usize = 20 * 1024;
/// ids per `fetch`.
const FETCH_IDS: usize = 100;
/// One `items` packet stays one data-channel message once enveloped.
const MAX_PACKET_BYTES: usize = crate::device_links::webrtc::MAX_FEATURE_PACKET_BYTES;
const TOMBSTONE_DAYS: i64 = 90;
/// Entries kept, live and tombstones: a peer cannot grow the shelf past
/// these (new ids are refused, logged).
const MAX_SNIPPET_ENTRIES: usize = MAX_SNIPPETS * 2;
const MAX_NOTE_ENTRIES: usize = MAX_NOTES * 2;
/// Items read from one `items` or `index` packet.
const MAX_ITEMS_PER_PACKET: usize = 200;
const MAX_INDEX_ENTRIES: usize = MAX_NOTE_ENTRIES;
/// Snippet and note packets accepted per phone per minute.
const PACKETS_PER_MINUTE: u32 = 240;

// ── The store ──────────────────────────────────────────────────────────────

struct Store {
    dir: PathBuf,
    shelf: Shelf,
}

fn store() -> &'static Mutex<Option<Store>> {
    static STORE: OnceLock<Mutex<Option<Store>>> = OnceLock::new();
    STORE.get_or_init(Default::default)
}

static GENERATION: AtomicU64 = AtomicU64::new(0);

/// Bumped on every change, for the UI, tray and top bar to redraw.
pub(crate) fn generation() -> u64 {
    GENERATION.load(Ordering::Relaxed)
}

const FILE: &str = "shelf.sealed";
const AAD: &[u8] = b"desklink-snippets-and-notes";

/// Loads the shelf from `dir` (`<config>/notes`). Called once at startup.
pub(crate) fn install(dir: PathBuf) {
    let mut shelf: Shelf = super::vault::open_or_quarantine(&dir, &dir.join(FILE), AAD);
    prune(&mut shelf, now_ms());
    remove_duplicates_in(&mut shelf, false);
    if let Ok(mut store) = store().lock() {
        *store = Some(Store { dir, shelf });
    }
    GENERATION.fetch_add(1, Ordering::Relaxed);
    // Blobs nobody refers to go 7 days after the last reference (section 7).
    #[cfg(not(test))]
    att_hub::start_sweeper();
}

/// "Try Again" after the shelf could not be read: reads the file again; if
/// that works, what was typed meanwhile (kept in memory) is merged into what
/// the file holds and saved. `true` when the shelf can be saved again.
pub(crate) fn retry_blocked() -> bool {
    let cleared = super::vault::clear_blocked_under("notes");
    if cleared.is_empty() {
        return true;
    }
    let Ok(mut guard) = store().lock() else {
        return false;
    };
    let Some(store) = guard.as_mut() else {
        return false;
    };
    let mut disk: Shelf = super::vault::open_or_quarantine(&store.dir, &store.dir.join(FILE), AAD);
    if !super::vault::blocked_under("notes").is_empty() {
        return false;
    }
    let typed = std::mem::take(&mut store.shelf);
    for (_, snippet) in typed.snippets {
        merge_snippet(&mut disk, snippet);
    }
    for (_, note) in typed.notes {
        merge_note(&mut disk, note);
    }
    store.shelf = disk;
    if let Ok(plain) = serde_json::to_vec(&store.shelf) {
        super::vault::seal_later(&store.dir, &store.dir.join(FILE), AAD, plain);
    }
    GENERATION.fetch_add(1, Ordering::Relaxed);
    true
}

/// "Start Fresh": gives up on the old file (a copy of it is kept beside it)
/// and saves what is in memory, typed since, over it.
pub(crate) fn start_fresh_blocked() {
    super::vault::clear_blocked_under("notes");
    with_shelf(|_| ((), true));
}

/// Drops tombstones older than [`TOMBSTONE_DAYS`].
fn prune(shelf: &mut Shelf, now: i64) {
    let cutoff = now - TOMBSTONE_DAYS * 24 * 3600 * 1000;
    shelf
        .snippets
        .retain(|_, snippet| !snippet.deleted || snippet.modified > cutoff);
    shelf
        .notes
        .retain(|_, note| !note.deleted || note.modified > cutoff);
    let notes = &shelf.notes;
    shelf.synced.retain(|id, _| notes.contains_key(id));
    shelf.held.retain(|id, _| notes.contains_key(id));
    shelf.sent.retain(|id, _| notes.contains_key(id));
}

/// Runs `job` on the shelf; saves it and bumps the generation when it says
/// it changed it. After any change, identical conflicted copies are cleared
/// (the same trigger on the phone) and the result is saved with it and sent.
fn with_shelf<T>(job: impl FnOnce(&mut Shelf) -> (T, bool)) -> Option<T> {
    let mut guard = store().lock().ok()?;
    let store = guard.as_mut()?;
    let (result, changed) = job(&mut store.shelf);
    let mut tidied = Vec::new();
    if changed {
        tidied = remove_duplicates_in(&mut store.shelf, false);
        // Sealed and written off this thread (often the GTK one, typing).
        match serde_json::to_vec(&store.shelf) {
            Ok(plain) => super::vault::seal_later(&store.dir, &store.dir.join(FILE), AAD, plain),
            Err(_) => eprintln!("[Notes] Could not save snippets and notes"),
        }
        GENERATION.fetch_add(1, Ordering::Relaxed);
    }
    drop(guard);
    if !tidied.is_empty() {
        push(Kind::Notes, tidied);
    }
    Some(result)
}

/// A `desklink.snippets` or `desklink.notes` packet from `device_id`: the
/// packets to answer with.
pub(crate) fn on_packet(device_id: &str, packet: &NetworkPacket) -> Vec<NetworkPacket> {
    static PACKETS: super::limits::Buckets =
        super::limits::Buckets::new(PACKETS_PER_MINUTE, std::time::Duration::from_secs(60));
    let Some(kind) = Kind::from_packet(&packet.packet_type) else {
        return Vec::new();
    };
    if !PACKETS.allow(device_id) {
        super::limits::log_limited("notes-rate", "Too many note packets from a device; dropped");
        return Vec::new();
    }
    // The attachment ops (notes-att-v1) are not the shelf's: a phone without
    // the capability that sends one is ignored.
    if att_sync::is_att_op(packet) {
        att_hub::on_op(device_id, packet);
        return Vec::new();
    }
    let before = GENERATION.load(Ordering::Relaxed);
    let answers =
        with_shelf(|shelf| handle_from(shelf, kind, packet, device_id)).unwrap_or_default();
    // What one phone changed reaches the others now, not when they next
    // reconnect (I15).
    if packet.get_str("op") == Some("items") && GENERATION.load(Ordering::Relaxed) != before {
        let others = relay_targets(&super::desk_features::ready_devices(), device_id);
        if !others.is_empty() {
            let relayed = packet.clone();
            mark_relayed(&others, &relayed);
            // An old build gets exactly today's items: no meta, no unknown keys.
            let legacy = legacy_relay(&relayed);
            super::desk_features::run_later(move || {
                for device in &others {
                    let packet = if peer_is_capable(device) {
                        &relayed
                    } else {
                        &legacy
                    };
                    super::desk_features::send(device, packet);
                }
            });
        }
    }
    // A note landed: the blobs it names may be missing here.
    if packet.get_str("op") == Some("items") && kind == Kind::Notes {
        att_hub::note_merged(device_id);
    }
    debug_log!(
        "[Notes] {} {} from {device_id}: {} answers",
        packet.packet_type,
        packet.get_str("op").unwrap_or("?"),
        answers.len()
    );
    answers
}

/// `packet` with every note item cut to the keys older builds know.
fn legacy_relay(packet: &NetworkPacket) -> NetworkPacket {
    let mut legacy = packet.clone();
    if packet.packet_type == PACKET_TYPE_NOTES {
        if let Some(Value::Array(items)) = legacy.body.get_mut("items") {
            for item in items {
                if let Some(object) = item.as_object_mut() {
                    object.retain(|key, _| NOTE_KEYS.contains(&key.as_str()));
                }
            }
        }
    }
    legacy
}

/// A packet of notes relayed to `others`: they will hold those versions.
fn mark_relayed(others: &[String], packet: &NetworkPacket) {
    if packet.packet_type != PACKET_TYPE_NOTES {
        return;
    }
    let items: Vec<(String, i64)> = packet
        .body
        .get("items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|item| {
            Some((
                item.get("id")?.as_str()?.to_string(),
                item.get("modified")?.as_i64()?,
            ))
        })
        .collect();
    with_shelf(|shelf| {
        for device in others {
            for (id, modified) in &items {
                shelf.record_sent(id, device, *modified);
            }
        }
        ((), false)
    });
}

/// A phone was unpaired: what the notes remembered of it goes (the notes stay).
pub(crate) fn forget_peer(device_id: &str) {
    att_hub::close(device_id);
    with_shelf(|shelf| {
        shelf.forget_phone(device_id);
        ((), false)
    });
}

/// The ready phones other than `source`: where a change it made goes next.
fn relay_targets(ready: &[String], source: &str) -> Vec<String> {
    ready
        .iter()
        .filter(|device| device.as_str() != source)
        .cloned()
        .collect()
}

/// The shared `notes_merge.json` case: `local` (or null) meets `incoming`;
/// the outcome as the fixture names it.
#[cfg(test)]
pub(crate) fn merge_for_fixture(local: &serde_json::Value, incoming: &serde_json::Value) -> String {
    let note = |value: &serde_json::Value| -> Note {
        let mut value = value.clone();
        let object = value.as_object_mut().unwrap();
        object.entry("created").or_insert(serde_json::json!(1));
        serde_json::from_value(value).unwrap()
    };
    let mut shelf = Shelf::default();
    if !local.is_null() {
        let local = note(local);
        shelf.notes.insert(local.id.clone(), local);
    }
    match merge_note(&mut shelf, note(incoming)) {
        Merged::Taken => "taken",
        Merged::KeptOurs => "keptOurs",
        Merged::Same => "same",
        Merged::Conflict => "conflict",
    }
    .to_string()
}

/// Both indexes, for phone `device_id` whose connection just came up: one group
/// of packets per kind (a group is sent whole or not at all).
pub(crate) fn indexes(device_id: &str) -> Vec<Vec<NetworkPacket>> {
    let capable = peer_is_capable(device_id);
    with_shelf(|shelf| {
        (
            vec![
                index_packets(shelf, Kind::Snippets, false),
                index_packets(shelf, Kind::Notes, capable),
            ],
            false,
        )
    })
    .unwrap_or_default()
}

/// Sends `ids` to every connected phone (a local change).
fn push(kind: Kind, ids: Vec<String>) {
    let devices = super::desk_features::ready_devices();
    // Per phone: what it understands (a note without meta toward an old build).
    let Some(jobs) = with_shelf(|shelf| {
        let jobs: Vec<(String, Vec<NetworkPacket>)> = devices
            .iter()
            .map(|device| {
                let values = item_values(shelf, kind, &ids, peer_is_capable(device));
                (device.clone(), items_packets(kind, values))
            })
            .collect();
        // Each of them will hold what is being sent (or the version it held).
        for device in &devices {
            sent_to(shelf, kind, &ids, device);
        }
        (jobs, false)
    }) else {
        return;
    };
    super::desk_features::run_later(move || {
        for (device, packets) in &jobs {
            for packet in packets {
                super::desk_features::send(device, packet);
            }
        }
    });
}

/// What the editor says when a note passes its size bound.
pub(crate) const TOO_LONG: &str =
    "This note is too long to save (20 KiB at most). Shorten it: the last changes are not saved yet.";

/// The `items` packet's own JSON around its items.
const PACKET_OVERHEAD: usize = 256;

/// Whether `item` can go in an `items` packet at all.
fn fits_one_packet(item: &impl Serialize) -> bool {
    serde_json::to_string(item).is_ok_and(|json| json.len() < MAX_PACKET_BYTES - PACKET_OVERHEAD)
}

#[cfg(test)]
mod att_tests;
#[cfg(test)]
mod meta_tests;
#[cfg(test)]
mod relay_tests;
#[cfg(test)]
mod sync_scenarios;
#[cfg(test)]
pub(crate) mod tests;
