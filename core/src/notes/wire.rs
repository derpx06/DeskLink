//! The snippets/notes packets: indexes within their byte budget, items within
//! one packet, what to fetch, and handling a peer's packet.
//!
//! Sibling edges: `model`, `merge` (applying what arrives).

use super::*;

/// The ids in a peer's index we should fetch. `capable`: the peer has notes
/// meta, so a different `mh` (absent = none) also means fetch.
pub fn wanted(shelf: &Shelf, kind: Kind, index: &[Value], capable: bool) -> Vec<String> {
    index
        .iter()
        .filter_map(|entry| {
            let id = entry.get("id")?.as_str()?;
            let modified = entry.get("modified")?.as_i64()?;
            if !valid_id(id) {
                return None;
            }
            let ours = match kind {
                Kind::Snippets => shelf.snippets.get(id).map(|snippet| snippet.modified),
                Kind::Notes => shelf.notes.get(id).map(|note| note.modified),
            };
            let fetch = match (kind, ours) {
                (_, None) => true,
                (Kind::Snippets, Some(ours)) => modified > ours,
                (Kind::Notes, Some(ours)) => wants_note(
                    ours,
                    shelf.notes.get(id).and_then(|n| meta::mh_of(&n.meta)),
                    modified,
                    index_mh(entry),
                    capable,
                ),
            };
            fetch.then(|| id.to_string())
        })
        .collect()
}

/// Whether to fetch a note we hold (`ours`, with our `mh`) that a peer lists
/// as `modified` with `theirs` (section 5): a different version, or, from a
/// peer with the capability only, a different meta (absent = none).
pub fn wants_note(
    ours: i64,
    our_mh: Option<String>,
    modified: i64,
    their_mh: Option<String>,
    capable: bool,
) -> bool {
    modified != ours || (capable && their_mh != our_mh)
}

/// An index entry's `mh`; a malformed one counts as absent.
fn index_mh(entry: &Value) -> Option<String> {
    entry
        .get("mh")
        .and_then(Value::as_str)
        .filter(|mh| meta::valid_mh(mh))
        .map(str::to_string)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Snippets,
    Notes,
}

impl Kind {
    fn packet_type(self) -> &'static str {
        match self {
            Kind::Snippets => PACKET_TYPE_SNIPPETS,
            Kind::Notes => PACKET_TYPE_NOTES,
        }
    }

    pub fn from_packet(packet_type: &str) -> Option<Self> {
        match packet_type {
            PACKET_TYPE_SNIPPETS => Some(Kind::Snippets),
            PACKET_TYPE_NOTES => Some(Kind::Notes),
            _ => None,
        }
    }
}

/// The most JSON bytes of index entries in one packet (the phone splits the
/// same way): over about 570 entries one packet no longer fitted the 64 KiB
/// wire message and the phone never got the desk's index.
pub const INDEX_BUDGET: usize = 40 * 1024;

/// The index of `kind` as one or more packets, each within [`INDEX_BUDGET`]
/// (at least one, even for an empty shelf).
pub fn index_packets(shelf: &Shelf, kind: Kind, capable: bool) -> Vec<NetworkPacket> {
    let entries = index_entries(shelf, kind, capable);
    let mut parts: Vec<Vec<Value>> = vec![Vec::new()];
    let mut size = 0;
    for entry in entries {
        let length = entry.to_string().len() + 1;
        if size + length > INDEX_BUDGET && parts.last().is_some_and(|part| !part.is_empty()) {
            parts.push(Vec::new());
            size = 0;
        }
        size += length;
        if let Some(part) = parts.last_mut() {
            part.push(entry);
        }
    }
    parts
        .into_iter()
        .map(|items| {
            let mut packet = NetworkPacket::new(kind.packet_type());
            packet.set("op", "index");
            packet.set("items", items);
            packet
        })
        .collect()
}

#[cfg(any(test, feature = "test-support"))]
pub fn index_packet(shelf: &Shelf, kind: Kind) -> NetworkPacket {
    let mut parts = index_packets(shelf, kind, false);
    assert_eq!(parts.len(), 1, "a test index fits one packet");
    parts.remove(0)
}

/// A note nobody has written in or edited yet.
fn is_blank_new(note: &Note) -> bool {
    !note.deleted
        && note.ancestors.is_empty()
        && note.parent == 0
        && trim_note(&note.title).is_empty()
        && trim_note(&note.body).is_empty()
}

pub fn index_entries(shelf: &Shelf, kind: Kind, capable: bool) -> Vec<Value> {
    match kind {
        Kind::Snippets => shelf
            .snippets
            .values()
            .map(|s| json!({"id": s.id, "modified": s.modified, "deleted": s.deleted}))
            .collect(),
        Kind::Notes => shelf
            .notes
            .values()
            // A note made with "+" and never written in stays here until its first
            // edit (which sends it): it used to fill the phone's list with blanks.
            .filter(|n| !is_blank_new(n))
            .map(|n| {
                let mut entry = json!({"id": n.id, "modified": n.modified, "deleted": n.deleted});
                // Only to a peer that has the capability: none for an empty meta.
                if let (true, Some(mh)) = (capable, meta::mh_of(&n.meta)) {
                    entry["mh"] = json!(mh);
                }
                entry
            })
            .collect(),
    }
}

/// `items` packets for `values`, split to stay under the size bound and
/// [`MAX_ITEMS_PER_PACKET`] items.
pub fn items_packets(kind: Kind, values: Vec<Value>) -> Vec<NetworkPacket> {
    let mut packets = Vec::new();
    let mut batch: Vec<Value> = Vec::new();
    let mut size = 0;
    let flush = |batch: &mut Vec<Value>, packets: &mut Vec<NetworkPacket>| {
        if !batch.is_empty() {
            let mut packet = NetworkPacket::new(kind.packet_type());
            packet.set("op", "items");
            packet.set("items", std::mem::take(batch));
            packets.push(packet);
        }
    };
    for value in values {
        let length = value.to_string().len() + 1;
        // One that cannot fit any packet is never sent (edits are refused
        // before they get this big; see `fits_one_packet`).
        if length > MAX_PACKET_BYTES - PACKET_OVERHEAD {
            crate::limits::log_limited("notes-item-size", "An item too large to sync was skipped");
            continue;
        }
        // A reader takes at most MAX_ITEMS_PER_PACKET from one packet.
        if size + length > MAX_PACKET_BYTES - PACKET_OVERHEAD || batch.len() >= MAX_ITEMS_PER_PACKET
        {
            flush(&mut batch, &mut packets);
            size = 0;
        }
        size += length;
        batch.push(value);
    }
    flush(&mut batch, &mut packets);
    packets
}

/// The items for `ids`; toward a peer without the capability a note is exactly
/// what older builds send (no meta, no unknown keys).
pub fn item_values(shelf: &Shelf, kind: Kind, ids: &[String], capable: bool) -> Vec<Value> {
    ids.iter()
        .filter_map(|id| match kind {
            Kind::Snippets => shelf
                .snippets
                .get(id)
                .and_then(|s| serde_json::to_value(s).ok()),
            Kind::Notes => shelf.notes.get(id).and_then(|n| {
                if capable {
                    serde_json::to_value(n).ok()
                } else {
                    serde_json::to_value(n.legacy()).ok()
                }
            }),
        })
        .collect()
}

/// [`handle_from`] for a packet from no particular phone.
#[cfg(any(test, feature = "test-support"))]
pub fn handle(shelf: &mut Shelf, kind: Kind, packet: &NetworkPacket) -> (Vec<NetworkPacket>, bool) {
    handle_with(shelf, kind, packet, "", false)
}

/// A packet from phone `peer`: what to send back. `changed` says whether the
/// shelf changed (to save).
pub fn handle_with(
    shelf: &mut Shelf,
    kind: Kind,
    packet: &NetworkPacket,
    peer: &str,
    capable: bool,
) -> (Vec<NetworkPacket>, bool) {
    match packet.get_str("op") {
        Some("index") => {
            let index: Vec<Value> = packet
                .body
                .get("items")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .take(MAX_INDEX_ENTRIES)
                .cloned()
                .collect();
            // What the peer lists exactly as we hold it, it holds: the base of our next edit.
            let mut changed = false;
            if kind == Kind::Notes {
                for entry in &index {
                    if let (Some(id), Some(modified)) = (
                        entry.get("id").and_then(Value::as_str),
                        entry.get("modified").and_then(Value::as_i64),
                    ) {
                        changed |= acknowledge(shelf, id, modified, peer);
                    }
                }
            }
            let ids = wanted(shelf, kind, &index, capable);
            let fetches = ids
                .chunks(FETCH_IDS)
                .map(|chunk| {
                    let mut fetch = NetworkPacket::new(kind.packet_type());
                    fetch.set("op", "fetch");
                    fetch.set("ids", chunk.to_vec());
                    fetch
                })
                .collect();
            (fetches, changed)
        }
        Some("ack") if kind == Kind::Notes => {
            // The peer took these versions of ours (older builds never send this).
            let mut changed = false;
            for entry in packet
                .body
                .get("items")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .take(MAX_ITEMS_PER_PACKET)
            {
                if let (Some(id), Some(modified)) = (
                    entry.get("id").and_then(Value::as_str),
                    entry.get("modified").and_then(Value::as_i64),
                ) {
                    changed |= acknowledge(shelf, id, modified, peer);
                }
            }
            (Vec::new(), changed)
        }
        Some("fetch") => {
            let ids: Vec<String> = packet
                .body
                .get("ids")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .take(FETCH_IDS)
                .map(str::to_string)
                .collect();
            sent_to(shelf, kind, &ids, peer);
            (
                items_packets(kind, item_values(shelf, kind, &ids, capable)),
                false,
            )
        }
        Some("items") => {
            let items: Vec<Value> = packet
                .body
                .get("items")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .take(MAX_ITEMS_PER_PACKET)
                .cloned()
                .collect();
            let mut changed = false;
            let mut send_back = Vec::new();
            let mut held = Vec::new();
            for item in items {
                match kind {
                    Kind::Snippets => {
                        let Ok(snippet) = serde_json::from_value::<Snippet>(item) else {
                            continue;
                        };
                        if !valid_snippet(&snippet) {
                            continue;
                        }
                        let id = snippet.id.clone();
                        if !shelf.snippets.contains_key(&id)
                            && shelf.snippets.len() >= MAX_SNIPPET_ENTRIES
                            && !drop_oldest_tombstone(&mut shelf.snippets, |s| {
                                (s.deleted, s.modified)
                            })
                        {
                            crate::limits::log_limited(
                                "snippets-full",
                                "Snippets are full; one was refused",
                            );
                            continue;
                        }
                        let older = shelf
                            .snippets
                            .get(&id)
                            .is_some_and(|local| local.modified > snippet.modified);
                        if merge_snippet(shelf, snippet) {
                            changed = true;
                        } else if older {
                            send_back.push(id);
                        }
                    }
                    Kind::Notes => {
                        let Ok(mut note) = serde_json::from_value::<Note>(item) else {
                            continue;
                        };
                        if !valid_note(&note) {
                            continue;
                        }
                        // Meta and unknown keys come only from a peer that has
                        // the capability; too much extra is dropped, not the note.
                        if !capable || meta::extra_size(&note.extra) > meta::MAX_EXTRA_BYTES {
                            note.extra.clear();
                        }
                        if !capable {
                            note.meta = None;
                        }
                        let sent_meta = note.meta.clone();
                        let before = shelf
                            .notes
                            .get(&note.id)
                            .map(|n| (n.meta.clone(), n.extra.clone()));
                        let id = note.id.clone();
                        let modified = note.modified;
                        // A full shelf takes only what adds no entry: a straight
                        // edit of a note it holds (or the same version, or one
                        // it already descends from). A new id needs room, and so
                        // does a sibling edit, which makes a conflict copy: let
                        // through, those grew the shelf past its cap.
                        let adds_no_entry = shelf
                            .notes
                            .get(&id)
                            .is_some_and(|local| super::merge::not_siblings(local, &note));
                        if !adds_no_entry
                            && shelf.notes.len() >= MAX_NOTE_ENTRIES
                            && !drop_oldest_tombstone(&mut shelf.notes, |n| (n.deleted, n.modified))
                        {
                            crate::limits::log_limited(
                                "notes-full",
                                "Notes are full; one was refused",
                            );
                            continue;
                        }
                        let merged = merge_note_from(shelf, note, peer);
                        // A meta-only change moves nothing else, but must be saved.
                        let after = shelf
                            .notes
                            .get(&id)
                            .map(|n| (n.meta.clone(), n.extra.clone()));
                        changed |= before.is_some() && before != after;
                        // What the merge added to the peer's meta goes back, once
                        // per distinct result (a peer that reads meta differently
                        // would otherwise answer forever).
                        let ours = after.and_then(|(meta, _)| meta);
                        let push_meta = capable && ours != sent_meta && {
                            let canon = ours.as_ref().map(Meta::canonical).unwrap_or_default();
                            let key = format!("{peer}\0{id}");
                            shelf.meta_pushed.insert(key, canon.clone()) != Some(canon)
                        };
                        match merged {
                            Merged::KeptOurs => send_back.push(id),
                            Merged::Same => {
                                held.push((id.clone(), modified));
                                if push_meta {
                                    send_back.push(id);
                                }
                            }
                            Merged::Taken => {
                                changed = true;
                                held.push((id.clone(), modified));
                                if push_meta {
                                    send_back.push(id);
                                }
                            }
                            // The peer resolves it alike once it has ours.
                            Merged::Conflict => {
                                changed = true;
                                send_back.push(id);
                            }
                        }
                    }
                }
            }
            sent_to(shelf, kind, &send_back, peer);
            let mut answers = items_packets(kind, item_values(shelf, kind, &send_back, capable));
            // Tell the sender it now has these versions here (its next edit then
            // names one as its base instead of an older one).
            for chunk in held.chunks(FETCH_IDS) {
                let mut ack = NetworkPacket::new(kind.packet_type());
                ack.set("op", "ack");
                ack.set(
                    "items",
                    chunk
                        .iter()
                        .map(|(id, modified)| json!({"id": id, "modified": modified}))
                        .collect::<Vec<_>>(),
                );
                answers.push(ack);
            }
            (answers, changed)
        }
        _ => (Vec::new(), false),
    }
}

/// Notes `ids` are going to phone `peer`: it will hold that version, or the one
/// it held, so later edits keep both among their ancestors.
pub fn sent_to(shelf: &mut Shelf, kind: Kind, ids: &[String], peer: &str) {
    if kind != Kind::Notes || peer.is_empty() {
        return;
    }
    for id in ids {
        if let Some(modified) = shelf.notes.get(id).map(|note| note.modified) {
            shelf.record_sent(id, peer, modified);
        }
    }
}

/// A full shelf makes room for a live entry by forgetting its oldest
/// tombstone (a deletion already seen by both sides long ago matters least);
/// false when there is none, and the entry is refused as before.
fn drop_oldest_tombstone<T>(
    map: &mut std::collections::BTreeMap<String, T>,
    view: impl Fn(&T) -> (bool, i64),
) -> bool {
    let oldest = map
        .iter()
        .filter(|(_, entry)| view(entry).0)
        .min_by_key(|(_, entry)| view(entry).1)
        .map(|(id, _)| id.clone());
    oldest.is_some_and(|id| map.remove(&id).is_some())
}

#[cfg(test)]
mod tombstone_room_tests {
    use super::drop_oldest_tombstone;
    use std::collections::BTreeMap;

    #[test]
    fn the_oldest_tombstone_goes_and_live_entries_never_do() {
        let mut map: BTreeMap<String, (bool, i64)> = BTreeMap::new();
        map.insert("live".into(), (false, 1));
        map.insert("old".into(), (true, 5));
        map.insert("new".into(), (true, 9));
        assert!(drop_oldest_tombstone(&mut map, |e| *e));
        assert!(!map.contains_key("old") && map.contains_key("new"));
        assert!(drop_oldest_tombstone(&mut map, |e| *e));
        assert!(
            !drop_oldest_tombstone(&mut map, |e| *e),
            "only live ones left"
        );
        assert!(map.contains_key("live"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bulk delete is hundreds of small tombstones: by size alone ~240 fit one
    /// packet, but a reader takes only `MAX_ITEMS_PER_PACKET` of them.
    #[test]
    fn items_packets_never_carry_more_items_than_a_reader_takes() {
        let values: Vec<Value> = (0..450)
            .map(|i| serde_json::json!({"id": format!("n{i}"), "deleted": true}))
            .collect();
        let packets = items_packets(Kind::Notes, values);
        let counts: Vec<usize> = packets
            .iter()
            .map(|p| p.body.get("items").and_then(Value::as_array).unwrap().len())
            .collect();
        assert_eq!(counts, vec![200, 200, 50]);
    }
}
