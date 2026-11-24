//! Snippets and notes without the store: the model ([`model`]), taking what a
//! peer sends ([`merge`]), the per-field notes meta ([`meta`]) and the
//! packets ([`wire`]), with the limits they share. No I/O, no globals: the
//! sealed store, relaying and the window's edits live in
//! `device_links::notes`, which re-exports these modules.
//!
//! May depend on: `core::{packet, limits, wire}`, serde, std.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::packet::{NetworkPacket, PACKET_TYPE_NOTES, PACKET_TYPE_SNIPPETS};

pub mod merge;
pub mod meta;
pub mod model;
pub mod wire;

use merge::*;
use meta::Meta;
use model::*;

/// The note keys older builds know (everything else is meta or `extra`).
pub const NOTE_KEYS: [&str; 9] = [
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
pub const MAX_ID_CHARS: usize = 128;
pub const MAX_SNIPPETS: usize = 500;
pub const MAX_SNIPPET_BYTES: usize = 16 * 1024;
pub const MAX_SNIPPET_TITLE_CHARS: usize = 120;
pub const MAX_NOTES: usize = 2000;
pub const MAX_NOTE_TITLE_CHARS: usize = 200;
/// A note's body: its JSON (escaped) must fit one packet on the wire, so
/// half the packet budget.
pub const MAX_NOTE_BYTES: usize = 20 * 1024;
/// ids per `fetch`.
pub const FETCH_IDS: usize = 100;
/// One `items` packet stays one data-channel message once enveloped.
pub const MAX_PACKET_BYTES: usize = crate::wire::MAX_FEATURE_PACKET_BYTES;
pub const TOMBSTONE_DAYS: i64 = 90;
/// Entries kept, live and tombstones: a peer cannot grow the shelf past
/// these (new ids are refused, logged).
pub const MAX_SNIPPET_ENTRIES: usize = MAX_SNIPPETS * 2;
pub const MAX_NOTE_ENTRIES: usize = MAX_NOTES * 2;
/// Items read from one `items` or `index` packet.
pub const MAX_ITEMS_PER_PACKET: usize = 200;
pub const MAX_INDEX_ENTRIES: usize = MAX_NOTE_ENTRIES;
/// Snippet and note packets accepted per phone per minute.
pub const PACKETS_PER_MINUTE: u32 = 240;

/// The `items` packet's own JSON around its items.
pub const PACKET_OVERHEAD: usize = 256;

/// Whether `item` can go in an `items` packet at all.
pub fn fits_one_packet(item: &impl Serialize) -> bool {
    serde_json::to_string(item).is_ok_and(|json| json.len() < MAX_PACKET_BYTES - PACKET_OVERHEAD)
}

/// What the editor says when a note passes its size bound.
pub const TOO_LONG: &str =
    "This note is too long to save (20 KiB at most). Shorten it: the last changes are not saved yet.";

/// The shared (run by `core/tests/shared_fixtures.rs`) `notes_merge.json` case: `local` (or null) meets `incoming`;
/// the outcome as the fixture names it.
pub fn merge_for_fixture(local: &serde_json::Value, incoming: &serde_json::Value) -> String {
    let note = |value: &serde_json::Value| -> model::Note {
        let mut value = value.clone();
        let object = value.as_object_mut().unwrap();
        object.entry("created").or_insert(serde_json::json!(1));
        serde_json::from_value(value).unwrap()
    };
    let mut shelf = model::Shelf::default();
    if !local.is_null() {
        let local = note(local);
        shelf.notes.insert(local.id.clone(), local);
    }
    match merge::merge_note(&mut shelf, note(incoming)) {
        merge::Merged::Taken => "taken",
        merge::Merged::KeptOurs => "keptOurs",
        merge::Merged::Same => "same",
        merge::Merged::Conflict => "conflict",
    }
    .to_string()
}
