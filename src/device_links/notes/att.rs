//! Attachments on a note (`docs/protocol/notes-att-v1.md`): how a body
//! references one (`![name](desklink-attachment:<sha256>)`), the removal field
//! (`rm_` + 29 hex), whether an entry is live (sections 2 and 3, pinned by
//! `notes_att.json` "refs" and "tombstone"), adding and removing one on a
//! note, the 7-day GC plan (section 7) and the per-note status the editor
//! shows. The blob store is `att_store`, the transfer state machine
//! `att_sync`, and the daemon glue `att_hub`.
//!
//! Sibling edges: `meta` (the manifest and its limits).

use std::collections::{BTreeMap, HashSet};
use std::io::Read;

use serde_json::{json, Value};

use super::att_store::AttError;
use super::att_sync::{Progress, Want};
use super::meta::{
    self, store_verdict_in, valid_hash, within_note_limits, Meta, StoreVerdict, FILE_MAX_BYTES,
    IMAGE_MAX_BYTES, NOTE_MAX_ATTACHMENTS, VIDEO_MAX_BYTES,
};
use super::{edit_note, now_ms, Note};

/// A body line that is exactly one attachment reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AttRef {
    /// An image block (`![..](..)`) as opposed to a file chip (`[..](..)`).
    pub(crate) image: bool,
    /// The display text, unescaped.
    pub(crate) name: String,
    pub(crate) hash: String,
}

const SCHEME: &str = "desklink-attachment:";

/// The reference `line` is, or `None` (a near miss stays an ordinary line).
pub(crate) fn parse_ref(line: &str) -> Option<AttRef> {
    let (image, rest) = match line.strip_prefix('!') {
        Some(rest) => (true, rest),
        None => (false, line),
    };
    let rest = rest.strip_prefix('[')?;
    // The name ends at the first `]` that is not escaped.
    let mut name = String::new();
    let mut chars = rest.char_indices();
    let close = loop {
        let (at, c) = chars.next()?;
        match c {
            '\\' => name.push(chars.next()?.1),
            ']' => break at,
            c => name.push(c),
        }
    };
    let target = rest[close + 1..].strip_prefix('(')?.strip_suffix(')')?;
    let hash = target.strip_prefix(SCHEME)?;
    valid_hash(hash).then(|| AttRef {
        image,
        name,
        hash: hash.to_string(),
    })
}

/// The line for an attachment: `\`, `[` and `]` escaped, newlines spaces.
pub(crate) fn format_ref(reference: &AttRef) -> String {
    let mut name = String::new();
    for c in reference.name.chars() {
        match c {
            '\\' | '[' | ']' => {
                name.push('\\');
                name.push(c);
            }
            '\n' | '\r' => name.push(' '),
            c => name.push(c),
        }
    }
    format!(
        "{}[{name}]({SCHEME}{})",
        if reference.image { "!" } else { "" },
        reference.hash
    )
}

/// `rm_` + the first 29 hex of the hash (a field name is at most 32).
pub(crate) fn removal_field(hash: &str) -> String {
    format!("rm_{}", &hash[..29.min(hash.len())])
}

/// Whether the manifest entry `hash` of `meta` is live: it exists and its
/// removal field is absent or 0.
pub(crate) fn is_live(meta: &Meta, hash: &str) -> bool {
    meta.att.contains_key(hash)
        && meta
            .f
            .get(&removal_field(hash))
            .and_then(|(v, _)| v.as_i64())
            .is_none_or(|v| v == 0)
}

/// The grace before a blob nobody references is deleted: 7 days.
pub(crate) const GC_GRACE_MS: i64 = 7 * 24 * 3600 * 1000;

/// Whether `mime` is an image (a block drawn in the note).
pub(crate) fn is_image(mime: &str) -> bool {
    mime.starts_with("image/")
}

/// The live manifest entries of a note's meta, in hash order.
pub(crate) fn live_entries(meta: Option<&Meta>) -> Vec<Want> {
    let Some(meta) = meta else {
        return Vec::new();
    };
    meta.att
        .iter()
        .filter(|(hash, _)| is_live(meta, hash))
        .map(|(hash, entry)| Want {
            hash: hash.clone(),
            size: entry["s"].as_u64().unwrap_or(0),
            mime: entry["m"].as_str().unwrap_or_default().to_string(),
        })
        .collect()
}

/// One manifest entry as the editor shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AttEntry {
    pub(crate) hash: String,
    /// The original name (`n`).
    pub(crate) name: String,
    pub(crate) mime: String,
    pub(crate) size: u64,
    /// Not removed (see [`is_live`]).
    pub(crate) live: bool,
}

/// Every manifest entry of `note`, live or removed, in hash order.
pub(crate) fn entries_of(note: &Note) -> Vec<AttEntry> {
    let Some(meta) = note.meta.as_ref() else {
        return Vec::new();
    };
    meta.att
        .iter()
        .map(|(hash, entry)| AttEntry {
            hash: hash.clone(),
            name: entry["n"].as_str().unwrap_or_default().to_string(),
            mime: entry["m"].as_str().unwrap_or_default().to_string(),
            size: entry["s"].as_u64().unwrap_or(0),
            live: is_live(meta, hash),
        })
        .collect()
}

/// A guess of the MIME type from a file name (the manifest `m`): what decides
/// the kind and so the limit. Unknown is a plain file.
pub(crate) fn guess_mime(name: &str) -> &'static str {
    let extension = name.rsplit('.').next().unwrap_or_default().to_lowercase();
    match extension.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" | "jpe" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "avif" => "image/avif",
        "heic" => "image/heic",
        "mp4" | "m4v" => "video/mp4",
        "mkv" => "video/x-matroska",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "pdf" => "application/pdf",
        "txt" | "md" | "log" => "text/plain",
        "zip" => "application/zip",
        _ => "application/octet-stream",
    }
}

/// A manifest name: no path, no control characters, at most 80 characters
/// (the extension kept when the rest is cut), never empty.
pub(crate) fn clean_name(raw: &str) -> String {
    let base: String = raw
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control() && !crate::device_links::webrtc::file_protocol::is_bidi(*c))
        .collect();
    let base = base.trim();
    let base = if base.is_empty() { "file" } else { base };
    if base.chars().count() <= 80 {
        return base.to_string();
    }
    let extension = base
        .rfind('.')
        .filter(|dot| *dot > 0 && base.len() - dot <= 10)
        .map_or("", |dot| &base[dot..]);
    let stem: String = base
        .chars()
        .take(80 - extension.chars().count())
        .collect::<String>();
    let stem = stem.strip_suffix(extension).unwrap_or(&stem);
    format!("{stem}{extension}")
}

/// Why an attachment was not added, in the words the editor shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// Over the limit of its kind.
    TooLarge { image: bool, video: bool },
    /// The note holds 20 live attachments, 300 MiB of them, or no more room in its meta.
    NoteFull,
    /// The 2 GiB store is full.
    StoreFull,
    /// The file could not be read.
    Unreadable,
}

impl Refusal {
    pub(crate) fn words(&self) -> &'static str {
        match self {
            Refusal::TooLarge { image: true, .. } => "Too large: pictures can be up to 10 MB.",
            Refusal::TooLarge { video: true, .. } => "Too large: videos can be up to 50 MB.",
            Refusal::TooLarge { .. } => "Too large: files can be up to 50 MB.",
            Refusal::NoteFull => {
                "This note's attachment list is full (20 files or 300 MB). Duplicate the note to add more."
            }
            Refusal::StoreFull => "Note attachments use all of their 2 GB. Remove some first.",
            Refusal::Unreadable => "That file could not be read.",
        }
    }
}

/// What a successful add gives back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Added {
    pub(crate) hash: String,
    pub(crate) name: String,
    pub(crate) image: bool,
    /// The store is at 80 % or more: the person is told.
    pub(crate) warn: bool,
}

/// `meta` with `hash` live as `entry` (a removed one comes back: `[0, ts+1]`);
/// `None` when the note's limits (20 entries, 300 MiB live, the meta's 4096
/// bytes) do not allow it.
pub(crate) fn with_live(meta: Option<&Meta>, hash: &str, entry: &Value, now: i64) -> Option<Meta> {
    let mut meta = meta.cloned().unwrap_or_default();
    if is_live(&meta, hash) {
        return Some(meta);
    }
    let size = entry["s"].as_i64()?;
    let mut sizes: Vec<i64> = live_entries(Some(&meta))
        .iter()
        .map(|want| want.size as i64)
        .collect();
    sizes.push(size);
    if !within_note_limits(&sizes) {
        return None;
    }
    if !meta.att.contains_key(hash) {
        if meta.att.len() >= NOTE_MAX_ATTACHMENTS {
            return None;
        }
        meta.att.insert(hash.to_string(), entry.clone());
    }
    if meta.f.contains_key(&removal_field(hash)) {
        meta.set(&removal_field(hash), json!(0), now);
    }
    (meta.canonical().len() <= meta::MAX_META_BYTES).then_some(meta)
}

/// Adds the attachment read from `input` to note `id`: stored (SHA-256 named,
/// sealed), listed in the manifest and saved like any meta edit. The body
/// line is the editor's. Every limit of section 6 is an explicit [`Refusal`].
pub(crate) fn add(
    id: &str,
    name: &str,
    mime: &str,
    size_hint: Option<u64>,
    input: &mut dyn Read,
) -> Result<Added, Refusal> {
    let mime = if mime.is_empty() {
        "application/octet-stream"
    } else {
        mime
    };
    let image = is_image(mime);
    let video = mime.starts_with("video/");
    let limit = if image {
        IMAGE_MAX_BYTES
    } else if video {
        VIDEO_MAX_BYTES
    } else {
        FILE_MAX_BYTES
    } as u64;
    let too_large = Refusal::TooLarge { image, video };
    if size_hint.is_some_and(|size| size > limit) {
        return Err(too_large);
    }
    // In its own notebook: another may have been chosen while the file was read.
    let current = super::with_book(Some(&super::book_of(id)), |shelf| {
        (shelf.notes.get(id).filter(|n| !n.deleted).cloned(), false)
    })
    .flatten()
    .ok_or(Refusal::Unreadable)?
    .meta;
    if let Some(size) = size_hint {
        let probe = json!({"s": size});
        if with_live(current.as_ref(), &"0".repeat(64), &probe, 0).is_none() {
            return Err(Refusal::NoteFull);
        }
    }
    let store = super::att_hub::blobs().ok_or(Refusal::Unreadable)?;
    let used = store.used();
    let cap = super::att_hub::cap();
    if let Some(size) = size_hint {
        if store_verdict_in(used as i64, size as i64, cap) == StoreVerdict::Refuse {
            return Err(Refusal::StoreFull);
        }
    }
    let hash = store
        .put(input, limit, None, cap as u64)
        .map_err(|error| match error {
            AttError::TooLarge => too_large.clone(),
            AttError::Full => Refusal::StoreFull,
            _ => Refusal::Unreadable,
        })?;
    let size = store.size(&hash).ok_or(Refusal::Unreadable)?;
    // A blob that was not held before (an empty one is never counted as new).
    let fresh = store.used() > used;
    let entry = json!({"m": mime, "n": clean_name(name), "s": size});
    let mut done = false;
    let saved = edit_note(id, |note| {
        if let Some(meta) = with_live(note.meta.as_ref(), &hash, &entry, now_ms()) {
            if note.meta.as_ref() != Some(&meta) {
                note.meta = Some(meta);
            }
            done = true;
        }
    });
    if saved.is_err() || !done {
        // A blob nobody references waits out its 7 days; one made just now goes.
        if fresh {
            store.delete(&hash);
        }
        return Err(Refusal::NoteFull);
    }
    Ok(Added {
        image: is_image(mime),
        name: clean_name(name),
        warn: store_verdict_in(used as i64, size as i64, cap) == StoreVerdict::Warn,
        hash,
    })
}

/// Writes the removal fields for `hashes` into `note`'s meta (those live
/// there); `true` when it changed. The blobs stay for the 7-day grace.
pub(crate) fn tombstone_in(note: &mut Note, hashes: &[String], now: i64) -> bool {
    let Some(mut meta) = note.meta.clone() else {
        return false;
    };
    let mut changed = false;
    let live: Vec<&String> = hashes.iter().filter(|hash| is_live(&meta, hash)).collect();
    for hash in live {
        meta.set(&removal_field(hash), json!(1), now);
        changed = true;
    }
    if changed && meta.canonical().len() <= meta::MAX_META_BYTES {
        note.meta = Some(meta);
        return true;
    }
    false
}

/// Brings back the entries of `hashes` that are removed and still listed (an
/// undo, a pasted line): `true` when it changed.
pub(crate) fn revive_in(note: &mut Note, hashes: &[String], now: i64) -> bool {
    let mut changed = false;
    for hash in hashes {
        let Some(meta) = note.meta.as_ref() else {
            return changed;
        };
        let Some(entry) = meta.att.get(hash).cloned() else {
            continue;
        };
        if !is_live(meta, hash) {
            if let Some(next) = with_live(note.meta.as_ref(), hash, &entry, now) {
                note.meta = Some(next);
                changed = true;
            }
        }
    }
    changed
}

/// Removes attachment `hash` from note `id`. The editor removes by deleting the
/// reference line (the body save tombstones it); this is the same rule for a
/// caller with no body.
#[cfg(test)]
pub(crate) fn remove(id: &str, hash: &str) -> bool {
    let mut changed = false;
    let hashes = [hash.to_string()];
    let saved = edit_note(id, |note| changed = tombstone_in(note, &hashes, now_ms()));
    saved.is_ok() && changed
}

/// The hashes referenced by whole-line references of `body`, in order, once.
pub(crate) fn refs_of(body: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    body.lines()
        .filter_map(parse_ref)
        .map(|reference| reference.hash)
        .filter(|hash| seen.insert(hash.clone()))
        .collect()
}

/// What an edit of a note's body from `old` to `new` does to the manifest:
/// hashes whose last reference went (to tombstone) and hashes that came back
/// (to revive).
pub(crate) fn body_changes(old: &str, new: &str) -> (Vec<String>, Vec<String>) {
    let (before, after) = (refs_of(old), refs_of(new));
    let gone = before
        .iter()
        .filter(|h| !after.contains(h))
        .cloned()
        .collect();
    let back = after
        .iter()
        .filter(|h| !before.contains(h))
        .cloned()
        .collect();
    (gone, back)
}

// ── GC ─────────────────────────────────────────────────────────────────────

pub(crate) struct GcPlan {
    pub(crate) delete: Vec<String>,
    pub(crate) orphaned_at: BTreeMap<String, i64>,
}

/// `delete`: held, unreferenced for [`GC_GRACE_MS`] and not busy (`immediate`:
/// whatever is unreferenced). `orphaned_at`: the new record (a still
/// unreferenced blob keeps its time, a new orphan is stamped `now`, a
/// referenced or gone one is dropped).
pub(crate) fn gc_plan(
    referenced: &HashSet<String>,
    held: &[String],
    orphaned_at: &BTreeMap<String, i64>,
    busy: &HashSet<String>,
    now: i64,
    immediate: bool,
) -> GcPlan {
    let mut plan = GcPlan {
        delete: Vec::new(),
        orphaned_at: BTreeMap::new(),
    };
    for hash in held.iter().filter(|hash| !referenced.contains(*hash)) {
        let since = orphaned_at.get(hash).copied().unwrap_or(now);
        if !busy.contains(hash) && (immediate || now - since >= GC_GRACE_MS) {
            plan.delete.push(hash.clone());
        } else {
            plan.orphaned_at.insert(hash.clone(), since);
        }
    }
    plan
}

// ── What the editor shows ──────────────────────────────────────────────────

/// Where a note's attachments stand.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct NoteStatus {
    pub(crate) total: usize,
    pub(crate) here: usize,
    /// Missing and on their way (asked of a phone that is connected).
    pub(crate) syncing: usize,
    /// Missing and no phone with the capability is connected.
    pub(crate) waiting: usize,
    /// Could not be fetched: Retry.
    pub(crate) failed: usize,
}

pub(crate) fn status_for(note: &Note) -> NoteStatus {
    let Some(store) = super::att_hub::blobs() else {
        return NoteStatus::default();
    };
    let connected = super::att_hub::connected();
    let mut status = NoteStatus::default();
    for want in live_entries(note.meta.as_ref()) {
        status.total += 1;
        if store.has(&want.hash) {
            status.here += 1;
        } else if super::att_hub::status_of(&want.hash) == Some(Progress::Failed) {
            status.failed += 1;
        } else if connected {
            status.syncing += 1;
        } else {
            status.waiting += 1;
        }
    }
    status
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn fixture() -> Value {
        serde_json::from_str(include_str!("../../../testdata/notes_att.json")).unwrap()
    }

    #[test]
    fn references_parse_and_format_as_the_fixture_says() {
        for case in fixture()["refs"].as_array().unwrap() {
            let line = case["line"].as_str().unwrap();
            let parsed = parse_ref(line);
            match case["parse"].as_object() {
                None => assert_eq!(parsed, None, "{}", case["name"]),
                Some(want) => {
                    let got = parsed.unwrap_or_else(|| panic!("{}", case["name"]));
                    assert_eq!(got.image, want["image"].as_bool().unwrap());
                    assert_eq!(got.name, want["name"].as_str().unwrap());
                    assert_eq!(got.hash, want["hash"].as_str().unwrap());
                    assert_eq!(format_ref(&got), line, "{}: lossless", case["name"]);
                }
            }
        }
    }

    #[test]
    fn removal_follows_the_tombstone_cases() {
        let f = fixture();
        assert_eq!(f["tombstone"]["fieldPrefix"], "rm_");
        for case in f["tombstone"]["cases"].as_array().unwrap() {
            let hash = case["hash"].as_str().unwrap();
            let meta = serde_json::json!({
                "v": 1,
                "f": case["f"],
                "att": {hash: {"m": "image/png", "n": "a.png", "s": 1}}
            });
            let meta = Meta::parse(&meta).unwrap();
            for name in case["f"].as_object().unwrap().keys() {
                assert_eq!(*name, removal_field(hash));
            }
            assert_eq!(
                is_live(&meta, hash),
                case["live"].as_bool().unwrap(),
                "{}",
                case["name"]
            );
        }
        assert!(
            !is_live(&Meta::default(), &"a".repeat(64)),
            "no entry is not live"
        );
    }
}
