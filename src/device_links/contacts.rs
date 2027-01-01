//! The phone's contacts on this computer (DeskLink 1.2, F5): a cache the
//! phone keeps up to date, encrypted at rest, one per phone.
//!
//! The phone owns the contacts. On every feature-ready (and after a change)
//! it sends a complete snapshot of `uid → last-updated`; the desk asks for the
//! vCards of the new or changed uids and drops the uids the snapshot no
//! longer lists. `sharing: false` deletes that phone's cache, and so does
//! unpairing.
//!
//! On disk: `<config>/contacts/key` (32 random bytes, 0600) and one
//! `<sha256(device id)>.book` per phone: AES-256-GCM over the book's JSON,
//! a fresh nonce per write, the device id as associated data.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::packet::{
    NetworkPacket, PACKET_TYPE_CONTACTS_REQUEST_ALL_UIDS_TIMESTAMPS,
    PACKET_TYPE_CONTACTS_REQUEST_VCARDS_BY_UID,
};

/// More contacts than anyone keeps; the rest of a snapshot is ignored.
const MAX_CONTACTS: usize = 20_000;
/// uids asked for in one `request_vcards_by_uid` (K2).
const UIDS_PER_REQUEST: usize = 200;
const MAX_UID_BYTES: usize = 256;
const MAX_VCARD_BYTES: usize = 256 * 1024;
/// A ≤96 px JPEG is a few KiB; anything far larger is not a thumbnail.
const MAX_PHOTO_BYTES: usize = 64 * 1024;
/// Photos kept per phone in all (base64): the cache's disk and memory
/// bound; beyond it a contact is kept without its photo.
const MAX_PHOTOS_TOTAL_BYTES: usize = 16 * 1024 * 1024;
const MAX_FIELD_CHARS: usize = 200;
const MAX_NOTE_CHARS: usize = 2_000;
const MAX_VALUES: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Phone {
    /// "Mobile", "Home", "Work", …; empty when the vCard gave none.
    pub(crate) kind: String,
    pub(crate) number: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Contact {
    pub(crate) uid: String,
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) phones: Vec<Phone>,
    #[serde(default)]
    pub(crate) emails: Vec<String>,
    #[serde(default)]
    pub(crate) org: Option<String>,
    #[serde(default)]
    pub(crate) note: Option<String>,
    /// The JPEG thumbnail, base64.
    #[serde(default)]
    pub(crate) photo: Option<String>,
}

impl Contact {
    /// The photo's JPEG bytes.
    pub(crate) fn photo_bytes(&self) -> Option<Vec<u8>> {
        base64::engine::general_purpose::STANDARD
            .decode(self.photo.as_deref()?)
            .ok()
    }
}

/// One phone's cache.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Book {
    contacts: BTreeMap<String, Contact>,
    /// The phone's timestamp of each cached vCard.
    stamps: BTreeMap<String, String>,
    /// Asked for, not yet received: the timestamp the snapshot gave.
    #[serde(default)]
    wanted: BTreeMap<String, String>,
}

// ── Packets ────────────────────────────────────────────────────────────────

/// A K1 snapshot: `uid → timestamp` and whether the phone shares at all.
/// `None` when the packet is not one.
pub(crate) fn parse_snapshot(packet: &NetworkPacket) -> Option<(BTreeMap<String, String>, bool)> {
    let uids = packet.body.get("uids")?.as_array()?;
    let sharing = packet.get_bool("sharing").unwrap_or(true);
    let stamps = uids
        .iter()
        .filter_map(Value::as_str)
        .filter(|uid| valid_uid(uid))
        .take(MAX_CONTACTS)
        .map(|uid| {
            let stamp = match packet.body.get(uid) {
                Some(Value::String(stamp)) => stamp.chars().take(32).collect(),
                Some(Value::Number(stamp)) => stamp.to_string(),
                _ => String::new(),
            };
            (uid.to_string(), stamp)
        })
        .collect();
    Some((stamps, sharing))
}

/// Parts one snapshot may come in (40 KiB each: ~1,200 uids per part).
const MAX_SNAPSHOT_PARTS: u64 = 64;
/// A snapshot not complete this long after its first part is dropped (and
/// nothing is deleted for it).
const SNAPSHOT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);
const MAX_SNAPSHOT_ID_CHARS: usize = 128;

/// A multi-part K1 snapshot being put together (Wire size, Android notes).
#[derive(Debug)]
struct Pending {
    id: String,
    parts: u64,
    got: BTreeMap<u64, BTreeMap<String, String>>,
    uids: usize,
    started: std::time::Instant,
}

/// One K1 packet for `device_id`: the complete snapshot (and whether the
/// phone shares) once every part of it is here, else `None`. A packet
/// without `snapshot`/`part`/`parts` is a whole snapshot (older phones). At
/// most one snapshot per phone is pending: another id replaces it, and one
/// left incomplete past [`SNAPSHOT_TIMEOUT`] is dropped — deletion by absence
/// only ever runs on a complete snapshot.
fn assemble(
    pending: &mut HashMap<String, Pending>,
    device_id: &str,
    packet: &NetworkPacket,
    now: std::time::Instant,
) -> Option<(BTreeMap<String, String>, bool)> {
    let (stamps, sharing) = parse_snapshot(packet)?;
    let id = packet.get_str("snapshot");
    let (part, parts) = (packet.get_i64("part"), packet.get_i64("parts"));
    if !sharing || (id.is_none() && part.is_none() && parts.is_none()) {
        pending.remove(device_id);
        return Some((stamps, sharing));
    }
    let (Some(id), Some(part), Some(parts)) = (id, part, parts) else {
        return None;
    };
    let (Ok(part), Ok(parts)) = (u64::try_from(part), u64::try_from(parts)) else {
        return None;
    };
    if id.is_empty()
        || id.chars().count() > MAX_SNAPSHOT_ID_CHARS
        || !(1..=MAX_SNAPSHOT_PARTS).contains(&parts)
        || !(1..=parts).contains(&part)
    {
        return None;
    }
    let stale = pending.get(device_id).is_some_and(|known| {
        known.id != id
            || known.parts != parts
            || now.duration_since(known.started) > SNAPSHOT_TIMEOUT
    });
    if stale {
        pending.remove(device_id);
    }
    let entry = pending
        .entry(device_id.to_string())
        .or_insert_with(|| Pending {
            id: id.to_string(),
            parts,
            got: BTreeMap::new(),
            uids: 0,
            started: now,
        });
    if !entry.got.contains_key(&part) {
        entry.uids += stamps.len();
        if entry.uids > MAX_CONTACTS {
            pending.remove(device_id);
            return None;
        }
        entry.got.insert(part, stamps);
    }
    if entry.got.len() as u64 != entry.parts {
        return None;
    }
    let done = pending.remove(device_id)?;
    Some((done.got.into_values().flatten().collect(), true))
}

fn valid_uid(uid: &str) -> bool {
    !uid.is_empty() && uid.len() <= MAX_UID_BYTES && !uid.chars().any(char::is_control)
}

/// The K2 requests for `uids`: at most [`UIDS_PER_REQUEST`] each, and each
/// one data-channel message on the wire (uids may be 256 bytes).
/// Requests sent at once; the phone's limit is 60 a minute (`ContactsPlugin`).
pub(crate) const BURST_REQUESTS: usize = 5;
/// Between the requests after the burst: under 60 a minute.
pub(crate) const PACE: std::time::Duration = std::time::Duration::from_millis(1100);

fn vcard_requests(uids: &[String]) -> Vec<NetworkPacket> {
    let budget = crate::device_links::webrtc::MAX_FEATURE_PACKET_BYTES - 256;
    let mut packets = Vec::new();
    let mut chunk: Vec<String> = Vec::new();
    let mut size = 0;
    let flush = |chunk: &mut Vec<String>, packets: &mut Vec<NetworkPacket>| {
        if !chunk.is_empty() {
            let mut packet = NetworkPacket::new(PACKET_TYPE_CONTACTS_REQUEST_VCARDS_BY_UID);
            packet.set("uids", std::mem::take(chunk));
            packets.push(packet);
        }
    };
    for uid in uids {
        // Quoted and escaped, with its comma.
        let length = serde_json::to_string(uid).map_or(uid.len() + 3, |json| json.len() + 1);
        if chunk.len() >= UIDS_PER_REQUEST || size + length > budget {
            flush(&mut chunk, &mut packets);
            size = 0;
        }
        size += length;
        chunk.push(uid.clone());
    }
    flush(&mut chunk, &mut packets);
    packets
}

/// Refresh: the phone answers with a snapshot.
pub(crate) fn refresh_request() -> NetworkPacket {
    NetworkPacket::new(PACKET_TYPE_CONTACTS_REQUEST_ALL_UIDS_TIMESTAMPS)
}

/// What a snapshot changes in `book`; the uids to ask for.
fn apply_snapshot(book: &mut Book, snapshot: BTreeMap<String, String>) -> Vec<String> {
    // Deletion by absence.
    book.contacts.retain(|uid, _| snapshot.contains_key(uid));
    book.stamps.retain(|uid, _| snapshot.contains_key(uid));
    book.wanted.clear();
    let mut ask = Vec::new();
    for (uid, stamp) in snapshot {
        // A stamp without a contact: its card showed nothing, and will not until it changes.
        if book.stamps.get(&uid) != Some(&stamp) {
            book.wanted.insert(uid.clone(), stamp);
            ask.push(uid);
        }
    }
    ask
}

/// A K3 reply into `book`: only uids it asked for. Whether anything changed.
fn apply_vcards(book: &mut Book, packet: &NetworkPacket) -> bool {
    let Some(uids) = packet.body.get("uids").and_then(Value::as_array) else {
        return false;
    };
    let mut changed = false;
    let mut photos: usize = book
        .contacts
        .values()
        .filter_map(|contact| contact.photo.as_ref().map(String::len))
        .sum();
    for uid in uids.iter().filter_map(Value::as_str) {
        let Some(stamp) = book.wanted.remove(uid) else {
            continue;
        };
        // Answered, whatever the card holds: asked for again only once the phone's stamp changes.
        book.stamps.insert(uid.to_string(), stamp);
        changed = true;
        let Some(card) = packet
            .get_str(uid)
            .filter(|card| card.len() <= MAX_VCARD_BYTES)
        else {
            continue;
        };
        let Some(mut contact) = parse_vcard(uid, card) else {
            continue;
        };
        let replaced = book
            .contacts
            .get(uid)
            .and_then(|old| old.photo.as_ref().map(String::len))
            .unwrap_or(0);
        let photo = contact.photo.as_ref().map_or(0, String::len);
        if photos - replaced + photo > MAX_PHOTOS_TOTAL_BYTES {
            contact.photo = None;
        }
        photos = photos - replaced + contact.photo.as_ref().map_or(0, String::len);
        book.contacts.insert(uid.to_string(), contact);
    }
    changed
}

// ── vCard ──────────────────────────────────────────────────────────────────

/// The fields DeskLink shows from a vCard 3.0 (K3). `None` without a name
/// or anything to call or write to.
pub(crate) fn parse_vcard(uid: &str, card: &str) -> Option<Contact> {
    let mut contact = Contact {
        uid: uid.to_string(),
        name: String::new(),
        phones: Vec::new(),
        emails: Vec::new(),
        org: None,
        note: None,
        photo: None,
    };
    let mut structured_name = String::new();
    for line in unfold(card) {
        let Some((head, value)) = line.split_once(':') else {
            continue;
        };
        let mut parts = head.split(';');
        // Grouped properties ("item1.TEL") count as the property.
        let property = parts
            .next()
            .unwrap_or_default()
            .rsplit('.')
            .next()
            .unwrap_or_default()
            .to_ascii_uppercase();
        let params: Vec<String> = parts.map(str::to_ascii_uppercase).collect();
        match property.as_str() {
            "FN" => contact.name = clean(&unescape(value), MAX_FIELD_CHARS),
            "N" => {
                // Family;Given;Middle;Prefix;Suffix
                let fields: Vec<String> = split_unescaped(value, ';');
                let order = [3, 1, 2, 0, 4];
                structured_name = clean(
                    &order
                        .iter()
                        .filter_map(|&index| fields.get(index))
                        .filter(|field| !field.trim().is_empty())
                        .map(|field| field.trim())
                        .collect::<Vec<_>>()
                        .join(" "),
                    MAX_FIELD_CHARS,
                );
            }
            "TEL" if contact.phones.len() < MAX_VALUES => {
                let number = clean(&unescape(value), 40);
                if !number.is_empty() {
                    contact.phones.push(Phone {
                        kind: phone_kind(&params),
                        number,
                    });
                }
            }
            "EMAIL" if contact.emails.len() < MAX_VALUES => {
                let email = clean(&unescape(value), MAX_FIELD_CHARS);
                if !email.is_empty() {
                    contact.emails.push(email);
                }
            }
            "ORG" => {
                let org = clean(
                    &split_unescaped(value, ';')
                        .into_iter()
                        .filter(|part| !part.trim().is_empty())
                        .collect::<Vec<_>>()
                        .join(" · "),
                    MAX_FIELD_CHARS,
                );
                contact.org = Some(org).filter(|org| !org.is_empty());
            }
            "NOTE" => {
                let note: String = unescape(value)
                    .chars()
                    .filter(|c| *c == '\n' || !c.is_control())
                    .take(MAX_NOTE_CHARS)
                    .collect();
                contact.note = Some(note.trim().to_string()).filter(|note| !note.is_empty());
            }
            "PHOTO" => contact.photo = photo(&params, value),
            _ => {}
        }
    }
    if contact.name.is_empty() {
        contact.name = structured_name;
    }
    if contact.name.is_empty() {
        contact.name = contact
            .org
            .clone()
            .or_else(|| contact.phones.first().map(|phone| phone.number.clone()))
            .or_else(|| contact.emails.first().cloned())?;
    }
    Some(contact)
}

/// RFC 2425 §5.8.1: a line starting with a space or tab continues the last.
fn unfold(card: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for line in card.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        match (line.strip_prefix([' ', '\t']), lines.last_mut()) {
            (Some(rest), Some(last)) => last.push_str(rest),
            _ => lines.push(line.to_string()),
        }
    }
    lines
}

fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n' | 'N') => out.push('\n'),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

/// `value` split at unescaped `separator`s, each part unescaped.
fn split_unescaped(value: &str, separator: char) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut escaped = false;
    for c in value.chars() {
        if escaped {
            if let Some(part) = parts.last_mut() {
                part.push('\\');
                part.push(c);
            }
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == separator {
            parts.push(String::new());
        } else if let Some(part) = parts.last_mut() {
            part.push(c);
        }
    }
    parts.iter().map(|part| unescape(part)).collect()
}

fn clean(text: &str, max_chars: usize) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(max_chars)
        .collect::<String>()
        .trim()
        .to_string()
}

fn phone_kind(params: &[String]) -> String {
    let types = params
        .iter()
        .flat_map(|param| {
            let param = param.strip_prefix("TYPE=").unwrap_or(param);
            param.split(',').map(str::to_string).collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let has = |name: &str| types.iter().any(|kind| kind == name);
    if has("CELL") {
        "Mobile"
    } else if has("HOME") {
        "Home"
    } else if has("WORK") {
        "Work"
    } else if has("FAX") {
        "Fax"
    } else if has("PAGER") {
        "Pager"
    } else {
        ""
    }
    .to_string()
}

/// An inline base64 JPEG (`ENCODING=b`), checked and kept as base64.
fn photo(params: &[String], value: &str) -> Option<String> {
    let inline = params
        .iter()
        .any(|param| param == "ENCODING=B" || param == "ENCODING=BASE64");
    let data_uri = value.strip_prefix("data:image/jpeg;base64,");
    if !inline && data_uri.is_none() {
        return None;
    }
    let encoded: String = data_uri
        .unwrap_or(value)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(&encoded)
        .ok()?;
    // A JPEG, and a small one.
    (bytes.len() <= MAX_PHOTO_BYTES && bytes.starts_with(&[0xFF, 0xD8, 0xFF]))
        .then(|| base64::engine::general_purpose::STANDARD.encode(bytes))
}

/// The digits that identify a number across formats: the last nine, so
/// "+46 70 123 45 67" and "070-123 45 67" match (K4).
pub(crate) fn number_key(number: &str) -> Option<String> {
    let digits: String = number.chars().filter(char::is_ascii_digit).collect();
    (digits.len() >= 5).then(|| digits[digits.len().saturating_sub(9)..].to_string())
}

// ── The store ──────────────────────────────────────────────────────────────

struct Store {
    dir: PathBuf,
    books: HashMap<String, Book>,
}

fn store() -> &'static Mutex<Option<Store>> {
    static STORE: OnceLock<Mutex<Option<Store>>> = OnceLock::new();
    STORE.get_or_init(Default::default)
}

/// Bumped on every change, for the UI to redraw.
static GENERATION: AtomicU64 = AtomicU64::new(0);

pub(crate) fn generation() -> u64 {
    GENERATION.load(Ordering::Relaxed)
}

/// The number of the last whole list each phone sent, an unchanged one too:
/// what ends the page's asking (an unchanged list leaves [`generation`] alone).
/// Numbers are never used twice, so a phone forgotten and back still counts.
static ANSWERS: Mutex<BTreeMap<String, u64>> = Mutex::new(BTreeMap::new());

/// 0: `device_id` has sent none.
pub(crate) fn answers(device_id: &str) -> u64 {
    (ANSWERS.lock().ok()).map_or(0, |last| last.get(device_id).copied().unwrap_or(0))
}

/// Where the caches live: `<config dir>/contacts`. Called once at startup.
pub(crate) fn install(dir: PathBuf) {
    if let Ok(mut store) = store().lock() {
        *store = Some(Store {
            dir,
            books: HashMap::new(),
        });
    }
}

/// Phones whose book was deleted (unpaired, a new identity, sharing turned
/// off) and that have not sent a fresh snapshot since: a late reply or a
/// queued save for them must not bring the book back.
fn forgotten() -> &'static Mutex<std::collections::HashSet<String>> {
    static FORGOTTEN: std::sync::OnceLock<Mutex<std::collections::HashSet<String>>> =
        std::sync::OnceLock::new();
    FORGOTTEN.get_or_init(Default::default)
}

fn is_forgotten(device_id: &str) -> bool {
    forgotten()
        .lock()
        .is_ok_and(|forgotten| forgotten.contains(device_id))
}

/// [`with_book`] for the late arrivals of a conversation (queued vCards, a
/// deferred save): nothing happens for a phone whose book was deleted.
fn with_live_book<T>(device_id: &str, job: impl FnOnce(&mut Book, &Path) -> T) -> Option<T> {
    if is_forgotten(device_id) {
        return None;
    }
    with_book(device_id, job)
}

/// Runs `job` on `device_id`'s book (loaded from disk on first use).
fn with_book<T>(device_id: &str, job: impl FnOnce(&mut Book, &Path) -> T) -> Option<T> {
    // PHONE-EXTRAS-7: a book's first read (a decrypt) is not done under the
    // store lock the call naming and the page wait on.
    let (dir, loaded) = {
        let guard = store().lock().ok()?;
        let store = guard.as_ref()?;
        (store.dir.clone(), store.books.contains_key(device_id))
    };
    let first = (!loaded).then(|| load(&dir, device_id).unwrap_or_default());
    let mut guard = store().lock().ok()?;
    let store = guard.as_mut()?;
    let dir = store.dir.clone();
    let book = store
        .books
        .entry(device_id.to_string())
        .or_insert_with(|| first.unwrap_or_else(|| load(&dir, device_id).unwrap_or_default()));
    Some(job(book, &dir))
}

/// A snapshot from `device_id` (K1): the requests to send.
pub(crate) fn on_snapshot(
    device_id: &str,
    instance: Option<&str>,
    packet: &NetworkPacket,
) -> Vec<NetworkPacket> {
    static PENDING: Mutex<Option<HashMap<String, Pending>>> = Mutex::new(None);
    let complete = PENDING.lock().ok().and_then(|mut pending| {
        assemble(
            pending.get_or_insert_with(HashMap::new),
            device_id,
            packet,
            std::time::Instant::now(),
        )
    });
    if complete.is_some() {
        // A fresh conversation: the book may be made again.
        if let Ok(mut forgotten) = forgotten().lock() {
            forgotten.remove(device_id);
        }
    }
    let Some((snapshot, sharing)) = complete else {
        return Vec::new();
    };
    if !sharing {
        forget(device_id);
    }
    static NEXT: AtomicU64 = AtomicU64::new(1);
    if let Ok(mut last) = ANSWERS.lock() {
        last.insert(device_id.to_string(), NEXT.fetch_add(1, Ordering::Relaxed));
    }
    if !sharing {
        return Vec::new();
    }
    let (ask, changed) = with_book(device_id, |book, dir| {
        let before = book.contacts.len();
        let ask = apply_snapshot(book, snapshot);
        let resized = book.contacts.len() != before;
        if resized {
            save_logged(dir, device_id, book);
        }
        // Nothing to fetch and nothing added or removed: the same book again.
        let changed = resized || !ask.is_empty();
        (ask, changed)
    })
    .unwrap_or_default();
    // An identical snapshot must not make the open Contacts page redraw.
    if changed {
        GENERATION.fetch_add(1, Ordering::Relaxed);
    }
    debug_log!(
        "[Contacts] Snapshot from {device_id}: asking for {} vCards",
        ask.len()
    );
    // Nothing left to fetch: the whole snapshot (every part) is applied, so
    // its `rev` is remembered for the next resync.
    if ask.is_empty() {
        super::sync::note_received(device_id, instance, "contacts", packet);
    } else {
        // Applied only in part: the older snapshot's rev is not claimed.
        super::sync::forget_feature(device_id, "contacts");
    }
    vcard_requests(&ask)
}

/// vCard replies waiting for the contacts worker. A first sync of a large
/// address book is a burst of a few hundred replies to requests this desk
/// made: none may be dropped (the shared desk queue holds 16), and memory
/// stays bounded (~40 KiB each).
const VCARD_QUEUE: usize = 1024;
/// A book being filled is sealed to disk at most this often, and once the
/// burst is over, not after every reply.
const SAVE_EVERY: std::time::Duration = std::time::Duration::from_secs(1);

/// vCards from `device_id` (K3): queued for the contacts worker.
pub(crate) fn queue_vcards(device_id: &str, packet: NetworkPacket) {
    static WORKER: OnceLock<std::sync::mpsc::SyncSender<(String, NetworkPacket)>> = OnceLock::new();
    let sender = WORKER.get_or_init(|| {
        let (sender, replies) = std::sync::mpsc::sync_channel(VCARD_QUEUE);
        let _ = std::thread::Builder::new()
            .name("desklink-contacts".into())
            .spawn(move || vcard_worker(&replies));
        sender
    });
    if sender.try_send((device_id.to_string(), packet)).is_err() {
        // The next snapshot asks for these again.
        super::limits::log_limited(
            "vcards-full",
            "Contacts arrived faster than they could be kept",
        );
    }
}

/// Applies replies as they come. A changed book is sealed at most once per
/// [`SAVE_EVERY`] while a burst lasts, and once it has been quiet for
/// [`QUIET`] — never after every reply.
fn vcard_worker(replies: &std::sync::mpsc::Receiver<(String, NetworkPacket)>) {
    use std::sync::mpsc::RecvTimeoutError;
    let mut dirty: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut saved = std::time::Instant::now();
    let save = |dirty: &mut std::collections::HashSet<String>| {
        for device_id in dirty.drain() {
            with_live_book(&device_id, |book, dir| save_logged(dir, &device_id, book));
        }
    };
    loop {
        let next = if dirty.is_empty() {
            replies.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            replies.recv_timeout(QUIET)
        };
        match next {
            Ok((device_id, packet)) => {
                if on_vcards_unsaved(&device_id, &packet) {
                    dirty.insert(device_id);
                }
                if !dirty.is_empty() && saved.elapsed() >= SAVE_EVERY {
                    save(&mut dirty);
                    saved = std::time::Instant::now();
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                save(&mut dirty);
                saved = std::time::Instant::now();
            }
            Err(RecvTimeoutError::Disconnected) => {
                save(&mut dirty);
                break;
            }
        }
    }
}

/// The burst is over once no reply came for this long: save then.
const QUIET: std::time::Duration = std::time::Duration::from_millis(500);

/// vCards from `device_id` (K3), applied in memory; whether they changed
/// the book (the caller saves).
fn on_vcards_unsaved(device_id: &str, packet: &NetworkPacket) -> bool {
    let changed = with_live_book(device_id, |book, _| apply_vcards(book, packet)).unwrap_or(false);
    if changed {
        GENERATION.fetch_add(1, Ordering::Relaxed);
    }
    changed
}

#[cfg_attr(not(debug_assertions), allow(dead_code))]
/// vCards from `device_id` (K3), applied and saved at once (tests, and the
/// debug `fake-contacts` verb).
pub(crate) fn on_vcards(device_id: &str, packet: &NetworkPacket) {
    if on_vcards_unsaved(device_id, packet) {
        with_book(device_id, |book, dir| save_logged(dir, device_id, book));
    }
}

/// "Try Again" for contact caches that could not be read: they are read
/// again from disk the next time they are used.
pub(crate) fn retry_blocked() -> bool {
    let cleared = super::vault::clear_blocked_under("contacts");
    if cleared.is_empty() {
        return true;
    }
    if let Ok(mut guard) = store().lock() {
        if let Some(store) = guard.as_mut() {
            let dir = store.dir.clone();
            store
                .books
                .retain(|id, _| !cleared.contains(&book_path(&dir, id)));
        }
    }
    GENERATION.fetch_add(1, Ordering::Relaxed);
    true
}

/// "Start Fresh": the old caches are given up (a copy stays beside each);
/// the phone's next snapshot fills them again.
pub(crate) fn start_fresh_blocked() {
    super::vault::clear_blocked_under("contacts");
    GENERATION.fetch_add(1, Ordering::Relaxed);
}

/// Deletes `device_id`'s cache: the phone stopped sharing.
pub(crate) fn forget(device_id: &str) {
    let dir = store()
        .lock()
        .ok()
        .and_then(|store| store.as_ref().map(|store| store.dir.clone()));
    if let Some(dir) = dir {
        forget_in(&dir, device_id);
    }
}

/// Deletes `device_id`'s cache under `dir`, on disk and in memory:
/// unpaired, a new identity, or the phone stopped sharing.
pub(crate) fn forget_in(dir: &Path, device_id: &str) {
    // The book is gone, so the rev remembered for it is a lie: the phone must
    // send the snapshot again (with it kept, turning sharing off and on again
    // left the desk empty).
    super::sync::forget_feature(device_id, "contacts");
    if let Ok(mut last) = ANSWERS.lock() {
        last.remove(device_id);
    }
    if let Ok(mut forgotten) = forgotten().lock() {
        forgotten.insert(device_id.to_string());
    }
    if let Ok(mut store) = store().lock() {
        if let Some(store) = store.as_mut().filter(|store| store.dir == dir) {
            store.books.remove(device_id);
        }
    }
    let path = book_path(dir, device_id);
    super::vault::cancel_pending(&path);
    super::vault::file_deleted(&path);
    if path.exists() {
        if let Err(error) = std::fs::remove_file(&path) {
            eprintln!("[Contacts] Could not delete {}: {error}", path.display());
        }
    }
    GENERATION.fetch_add(1, Ordering::Relaxed);
}

/// By name, as a phone lists them: a contact that is only a number comes after every name.
fn by_name(contact: &Contact) -> (bool, String) {
    let named = contact.name.starts_with(char::is_alphabetic);
    (!named, contact.name.to_lowercase())
}

/// `device_id`'s contacts, by name.
pub(crate) fn list(device_id: &str) -> Vec<Contact> {
    let mut contacts: Vec<Contact> = with_book(device_id, |book, _| {
        book.contacts.values().cloned().collect()
    })
    .unwrap_or_default();
    contacts.sort_by_cached_key(by_name);
    contacts
}

/// A contact without its photo (up to 64 KiB of base64 each): what a search
/// needs, so typing in Activities never copies the pictures.
fn without_photo(mut contact: Contact) -> Contact {
    contact.photo = None;
    contact
}

/// [`list`] for search: names, numbers and e-mails, no photos or notes.
pub(crate) fn list_for_search(device_id: &str) -> Vec<Contact> {
    let mut contacts: Vec<Contact> = with_book(device_id, |book, _| {
        book.contacts
            .values()
            .map(|contact| {
                let mut contact = without_photo(contact.clone());
                contact.note = None;
                contact
            })
            .collect()
    })
    .unwrap_or_default();
    contacts.sort_by_cached_key(by_name);
    contacts
}

pub(crate) fn by_uid(device_id: &str, uid: &str) -> Option<Contact> {
    with_book(device_id, |book, _| book.contacts.get(uid).cloned()).flatten()
}

/// The contact with `number` (last nine digits).
pub(crate) fn by_number(device_id: &str, number: &str) -> Option<Contact> {
    let key = number_key(number)?;
    with_book(device_id, |book, _| {
        book.contacts
            .values()
            .find(|contact| {
                contact
                    .phones
                    .iter()
                    .any(|phone| number_key(&phone.number).as_deref() == Some(key.as_str()))
            })
            .cloned()
    })
    .flatten()
}

/// The name a call's caller has in `device_id`'s contacts: by the phone's
/// `contactUid`, else by number.
pub(crate) fn caller_name(
    device_id: &str,
    uid: Option<&str>,
    number: Option<&str>,
) -> Option<String> {
    uid.and_then(|uid| by_uid(device_id, uid))
        .or_else(|| number.and_then(|number| by_number(device_id, number)))
        .map(|contact| contact.name)
}

// ── Encryption at rest ─────────────────────────────────────────────────────

fn book_path(dir: &Path, device_id: &str) -> PathBuf {
    let digest = openssl::sha::sha256(device_id.as_bytes());
    let name: String = digest[..16]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    dir.join(format!("{name}.book"))
}

/// Serialises the book (the caller holds the store lock for that only) and
/// hands the sealing and the fsync to the vault's writer thread: a big book
/// used to be encrypted and synced under the lock the page and the call
/// naming wait on.
fn save(dir: &Path, device_id: &str, book: &Book) -> Result<(), String> {
    let plain = serde_json::to_vec(book).map_err(|error| error.to_string())?;
    super::vault::seal_later(dir, &book_path(dir, device_id), device_id.as_bytes(), plain);
    Ok(())
}

fn save_logged(dir: &Path, device_id: &str, book: &Book) {
    if let Err(error) = save(dir, device_id, book) {
        eprintln!("[Contacts] Could not save the contacts of {device_id}: {error}");
    }
}

fn load(dir: &Path, device_id: &str) -> Option<Book> {
    Some(super::vault::open_or_quarantine(
        dir,
        &book_path(dir, device_id),
        device_id.as_bytes(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The store is one global: the tests that `install` a directory take
    /// turns (a second install under a running one emptied its books).
    static ONE_STORE: Mutex<()> = Mutex::new(());
    fn one_store() -> std::sync::MutexGuard<'static, ()> {
        ONE_STORE
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    #[test]
    fn names_come_before_bare_numbers() {
        let mut names = ["+46 70", "mara", "Åsa", "0123", "Ben"]
            .map(|name| parse_vcard("u", &format!("FN:{name}\nTEL:1")).unwrap());
        names.sort_by_cached_key(by_name);
        let names = names.map(|contact| contact.name);
        assert_eq!(names, ["Ben", "mara", "Åsa", "+46 70", "0123"]);
    }

    #[test]
    fn every_vcard_request_fits_one_wire_message() {
        let uids: Vec<String> = (0..1000)
            .map(|index| format!("{index}{}", "\"".repeat(MAX_UID_BYTES - 6)))
            .collect();
        let packets = vcard_requests(&uids);
        let asked: usize = packets
            .iter()
            .map(|packet| packet.body["uids"].as_array().unwrap().len())
            .sum();
        assert_eq!(asked, 1000, "every uid asked for");
        for packet in &packets {
            assert!(packet.body["uids"].as_array().unwrap().len() <= UIDS_PER_REQUEST);
            assert!(crate::device_links::webrtc::fits_on_wire(packet));
        }
        // Short ids still go 200 at a time.
        let short: Vec<String> = (0..450).map(|index| index.to_string()).collect();
        assert_eq!(vcard_requests(&short).len(), 3);
    }

    #[test]
    fn a_burst_of_replies_is_kept_and_saved_once_it_settles() {
        let _store = one_store();
        let dir = std::env::temp_dir().join(format!("desklink-vcards-{}", uuid::Uuid::new_v4()));
        install(dir.clone());
        // Another test may have forgotten this fixed id; a snapshot clears it.
        if let Ok(mut forgotten) = forgotten().lock() {
            forgotten.remove("phone-v");
        }
        let uids: Vec<String> = (0..300).map(|index| index.to_string()).collect();
        with_book("phone-v", |book, _| {
            for uid in &uids {
                book.wanted.insert(uid.clone(), "1".into());
            }
        });
        let (sender, replies) = std::sync::mpsc::sync_channel(VCARD_QUEUE);
        for uid in &uids {
            let mut packet = NetworkPacket::new("desklink.contacts.response_vcards");
            packet.set("uids", vec![uid.clone()]);
            packet.set(
                uid,
                format!("BEGIN:VCARD\r\nFN:N {uid}\r\nTEL:555\r\nEND:VCARD\r\n"),
            );
            sender.send(("phone-v".to_string(), packet)).unwrap();
        }
        drop(sender);
        vcard_worker(&replies);
        assert_eq!(list("phone-v").len(), 300, "none dropped");
        crate::device_links::vault::flush();
        assert_eq!(
            load(&dir, "phone-v").unwrap().contacts.len(),
            300,
            "saved at the end"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn photos_stop_at_the_cache_bound_but_contacts_stay() {
        // A JPEG of about 60 KB, base64.
        let photo = format!("/9j/{}", "A".repeat(80_000));
        let mut book = Book::default();
        let count = MAX_PHOTOS_TOTAL_BYTES / photo.len() + 3;
        let mut packet = NetworkPacket::new("desklink.contacts.response_vcards");
        let uids: Vec<String> = (0..count).map(|index| format!("{index}")).collect();
        for uid in &uids {
            book.wanted.insert(uid.clone(), "1".into());
            packet.set(
                uid,
                format!("BEGIN:VCARD\r\nVERSION:3.0\r\nFN:N {uid}\r\nTEL:555\r\nPHOTO;ENCODING=b;TYPE=JPEG:{photo}\r\nEND:VCARD\r\n"),
            );
        }
        packet.set("uids", uids.clone());
        assert!(apply_vcards(&mut book, &packet));
        assert_eq!(book.contacts.len(), count, "every contact is kept");
        let total: usize = book
            .contacts
            .values()
            .filter_map(|c| c.photo.as_ref())
            .map(String::len)
            .sum();
        assert!(
            total > MAX_PHOTOS_TOTAL_BYTES / 2 && total <= MAX_PHOTOS_TOTAL_BYTES,
            "{total}"
        );
        assert!(
            book.contacts.values().any(|c| c.photo.is_none()),
            "beyond it, without a photo"
        );
    }
    use serde_json::json;

    const CARD: &str = "BEGIN:VCARD\r\nVERSION:3.0\r\nN:Lindqvist;Mara;;;\r\nFN:Mara Lindqvist\r\n\
TEL;TYPE=CELL:+46 70 123 45 67\r\nitem1.TEL;TYPE=WORK,VOICE:08-123 456\r\n\
EMAIL;TYPE=INTERNET:mara@example.org\r\nORG:Acme\\, Inc.;Ops\r\n\
NOTE:Line one\\nline two\r\nPHOTO;ENCODING=b;TYPE=JPEG:/9j/4\r\n AAQ\r\n\
X-UNKNOWN:ignored\r\nREV:2026-10-01T10:00:00Z\r\nEND:VCARD\r\n";

    #[test]
    fn a_vcard_gives_name_numbers_email_org_note_and_photo() {
        let contact = parse_vcard("u1", CARD).unwrap();
        assert_eq!(contact.name, "Mara Lindqvist");
        assert_eq!(
            contact.phones,
            vec![
                Phone {
                    kind: "Mobile".into(),
                    number: "+46 70 123 45 67".into()
                },
                Phone {
                    kind: "Work".into(),
                    number: "08-123 456".into()
                },
            ]
        );
        assert_eq!(contact.emails, vec!["mara@example.org".to_string()]);
        assert_eq!(contact.org.as_deref(), Some("Acme, Inc. · Ops"));
        assert_eq!(contact.note.as_deref(), Some("Line one\nline two"));
        // Folded across two lines, and a JPEG.
        assert_eq!(
            contact.photo_bytes().unwrap(),
            vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10]
        );
    }

    /// Every bound a phone's contact data is held to: the rest is cut, the
    /// contact stays.
    #[test]
    fn a_hostile_vcard_is_cut_to_its_bounds_and_never_dropped_whole() {
        let many: String = (0..MAX_VALUES * 3)
            .map(|index| format!("TEL:555{index:03}\r\nEMAIL:a{index}@example.org\r\n"))
            .collect();
        let long = "N".repeat(MAX_FIELD_CHARS * 3);
        let note = "w".repeat(MAX_NOTE_CHARS * 3);
        let card = format!(
            "BEGIN:VCARD\r\nVERSION:3.0\r\nFN:{long}\r\n{many}NOTE:{note}\r\nEND:VCARD\r\n"
        );
        let contact = parse_vcard("u", &card).unwrap();
        assert_eq!(contact.name.chars().count(), MAX_FIELD_CHARS);
        assert_eq!(contact.phones.len(), MAX_VALUES);
        assert_eq!(contact.emails.len(), MAX_VALUES);
        assert!(contact.note.unwrap().chars().count() <= MAX_NOTE_CHARS);
    }

    /// A card over the byte bound is skipped whole (never half-read), a photo
    /// over its bound or not a JPEG is left out of an otherwise fine contact.
    #[test]
    fn oversize_cards_and_photos_are_refused() {
        let mut book = Book::default();
        book.wanted.insert("big".into(), "1".into());
        book.wanted.insert("pic".into(), "1".into());
        book.wanted.insert("png".into(), "1".into());
        let mut packet = NetworkPacket::new("desklink.contacts.response_vcards");
        packet.set(
            "big",
            format!(
                "BEGIN:VCARD\r\nFN:Big\r\nNOTE:{}\r\nEND:VCARD\r\n",
                "x".repeat(MAX_VCARD_BYTES)
            ),
        );
        // A JPEG just over MAX_PHOTO_BYTES.
        let jpeg = base64::engine::general_purpose::STANDARD
            .encode([&[0xFFu8, 0xD8, 0xFF][..], &vec![0u8; MAX_PHOTO_BYTES][..]].concat());
        packet.set(
            "pic",
            format!("BEGIN:VCARD\r\nFN:Pic\r\nPHOTO;ENCODING=b;TYPE=JPEG:{jpeg}\r\nEND:VCARD\r\n"),
        );
        let png = base64::engine::general_purpose::STANDARD.encode(b"\x89PNG\r\n\x1a\n....");
        packet.set(
            "png",
            format!("BEGIN:VCARD\r\nFN:Png\r\nPHOTO;ENCODING=b;TYPE=PNG:{png}\r\nEND:VCARD\r\n"),
        );
        packet.set("uids", vec!["big", "pic", "png"]);
        apply_vcards(&mut book, &packet);
        assert!(!book.contacts.contains_key("big"), "over the card bound");
        assert!(book.contacts["pic"].photo.is_none(), "over the photo bound");
        assert!(book.contacts["png"].photo.is_none(), "not a JPEG");
    }

    #[test]
    fn a_vcard_without_fn_is_named_from_n_or_what_it_has() {
        let card = "BEGIN:VCARD\nN:Doe;Jane;Q;Dr.;\nEND:VCARD";
        assert_eq!(parse_vcard("u", card).unwrap().name, "Dr. Jane Q Doe");
        let card = "BEGIN:VCARD\nTEL:555 0100\nEND:VCARD";
        assert_eq!(parse_vcard("u", card).unwrap().name, "555 0100");
        assert!(parse_vcard("u", "BEGIN:VCARD\nEND:VCARD").is_none());
        // Not a JPEG: no photo.
        let card = "BEGIN:VCARD\nFN:A\nPHOTO;ENCODING=b;TYPE=PNG:iVBORw0KGgo=\nEND:VCARD";
        assert!(parse_vcard("u", card).unwrap().photo.is_none());
    }

    fn snapshot(entries: &[(&str, &str)], sharing: bool) -> NetworkPacket {
        let mut packet = NetworkPacket::new("desklink.contacts.response_uids_timestamps");
        packet.set(
            "uids",
            entries
                .iter()
                .map(|(uid, _)| uid.to_string())
                .collect::<Vec<_>>(),
        );
        for (uid, stamp) in entries {
            packet.set(uid, *stamp);
        }
        packet.set("sharing", sharing);
        packet
    }

    fn vcards(entries: &[(&str, &str)]) -> NetworkPacket {
        let mut packet = NetworkPacket::new("desklink.contacts.response_vcards");
        packet.set(
            "uids",
            entries
                .iter()
                .map(|(uid, _)| uid.to_string())
                .collect::<Vec<_>>(),
        );
        for (uid, name) in entries {
            packet.set(uid, format!("BEGIN:VCARD\nFN:{name}\nEND:VCARD"));
        }
        packet
    }

    #[test]
    fn a_snapshot_asks_for_what_changed_and_drops_what_is_gone() {
        let mut book = Book::default();
        let (first, sharing) = parse_snapshot(&snapshot(&[("a", "1"), ("b", "1")], true)).unwrap();
        assert!(sharing);
        assert_eq!(apply_snapshot(&mut book, first), vec!["a", "b"]);
        assert!(apply_vcards(
            &mut book,
            &vcards(&[("a", "Ann"), ("b", "Bo")])
        ));
        // Unasked uids are ignored.
        assert!(!apply_vcards(&mut book, &vcards(&[("z", "Zed")])));
        assert_eq!(book.contacts.len(), 2);

        // b changed, a is gone, c is new.
        let (next, _) = parse_snapshot(&snapshot(&[("b", "2"), ("c", "1")], true)).unwrap();
        assert_eq!(apply_snapshot(&mut book, next), vec!["b", "c"]);
        assert!(!book.contacts.contains_key("a"), "deleted by absence");
        assert_eq!(
            book.contacts["b"].name, "Bo",
            "kept until the new card comes"
        );
        // The reply is split: c first, b later.
        assert!(apply_vcards(&mut book, &vcards(&[("c", "Cy")])));
        assert!(apply_vcards(&mut book, &vcards(&[("b", "Bea")])));
        assert_eq!(book.contacts["b"].name, "Bea");

        // Nothing changed: nothing asked.
        let (same, _) = parse_snapshot(&snapshot(&[("b", "2"), ("c", "1")], true)).unwrap();
        assert!(apply_snapshot(&mut book, same).is_empty());
    }

    /// A contact with no name and no number, or no card at all, is not asked
    /// for on every connection: only once it changes.
    #[test]
    fn a_card_that_shows_nothing_is_asked_for_once() {
        let mut book = Book::default();
        let stamps = |stamp| {
            parse_snapshot(&snapshot(&[("a", stamp), ("b", "1")], true))
                .unwrap()
                .0
        };
        assert_eq!(apply_snapshot(&mut book, stamps("1")), vec!["a", "b"]);
        let mut reply = NetworkPacket::new("desklink.contacts.response_vcards");
        reply.set("uids", vec!["a".to_string(), "b".to_string()]);
        reply.set("a", "");
        assert!(apply_vcards(&mut book, &reply), "saved");
        assert!(book.contacts.is_empty());
        assert!(apply_snapshot(&mut book, stamps("1")).is_empty());
        assert_eq!(apply_snapshot(&mut book, stamps("2")), vec!["a"]);
    }

    #[test]
    fn the_pace_stays_under_the_phones_sixty_a_minute() {
        // The burst plus what PACE lets through in the first minute stays under 60.
        assert!(BURST_REQUESTS + (60_000 / PACE.as_millis() as usize) < 60);
    }

    #[test]
    fn requests_carry_at_most_two_hundred_uids() {
        let uids: Vec<String> = (0..450).map(|n| n.to_string()).collect();
        let requests = vcard_requests(&uids);
        assert_eq!(requests.len(), 3);
        assert_eq!(requests[0].body["uids"].as_array().unwrap().len(), 200);
        assert_eq!(requests[2].body["uids"].as_array().unwrap().len(), 50);
        assert_eq!(
            requests[0].packet_type,
            "desklink.contacts.request_vcards_by_uid"
        );
        // Not-a-snapshot and junk uids.
        let mut junk = NetworkPacket::new("desklink.contacts.response_uids_timestamps");
        junk.body
            .insert("uids".into(), json!(["", "ok", 5, "a\u{1}b"]));
        let (stamps, _) = parse_snapshot(&junk).unwrap();
        assert_eq!(stamps.keys().collect::<Vec<_>>(), vec!["ok"]);
        assert!(parse_snapshot(&NetworkPacket::new("x")).is_none());
    }

    /// A vCard reply that arrives after the phone was unpaired does not make
    /// the book again.
    #[test]
    fn late_replies_do_not_bring_a_forgotten_book_back() {
        let _store = one_store();
        let dir = std::env::temp_dir().join(format!("desklink-late-{}", uuid::Uuid::new_v4()));
        install(dir.clone());
        let id = format!("late-phone-{}", uuid::Uuid::new_v4().simple());
        with_book(&id, |book, _| {
            book.wanted.insert("1".into(), "1".into());
        });
        forget_in(&dir, &id);
        let mut packet = NetworkPacket::new("desklink.contacts.response_vcards");
        packet.set("uids", vec!["1".to_string()]);
        packet.set("1", "BEGIN:VCARD\r\nFN:Late\r\nTEL:555\r\nEND:VCARD\r\n");
        assert!(!on_vcards_unsaved(&id, &packet), "ignored");
        assert!(list(&id).is_empty() || with_live_book(&id, |_, _| ()).is_none());
        crate::device_links::vault::flush();
        assert!(!book_path(&dir, &id).exists(), "no file came back");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// One phone's list does not end the wait for another's, the same list as
    /// before does end its own, and "not shared" is an answer too.
    #[test]
    fn an_answer_counts_for_the_phone_that_sent_it() {
        let (a, b) = (
            uuid::Uuid::new_v4().to_string(),
            uuid::Uuid::new_v4().to_string(),
        );
        assert_eq!(answers(&a), 0);
        on_snapshot(&b, None, &snapshot(&[], true));
        assert_eq!(answers(&a), 0);
        let mut last = answers(&b);
        assert_ne!(last, 0);
        on_snapshot(&b, None, &snapshot(&[], true));
        assert_ne!(answers(&b), last);
        last = answers(&b);
        on_snapshot(&b, None, &snapshot(&[], false));
        assert!(answers(&b) != last && answers(&b) != 0);
        forget_in(&std::env::temp_dir().join("desklink-no-contacts"), &b);
        assert_eq!(answers(&b), 0);
    }

    #[test]
    fn numbers_match_on_their_last_nine_digits() {
        assert_eq!(number_key("+46 70 123 45 67"), number_key("070-123 45 67"));
        assert_ne!(
            number_key("+46 70 123 45 67"),
            number_key("+46 70 123 45 68")
        );
        assert_eq!(number_key("112"), None, "too short to identify anyone");
    }

    #[test]
    fn the_cache_is_encrypted_private_and_bound_to_its_phone() {
        let dir = std::env::temp_dir().join(format!("desklink-contacts-{}", uuid::Uuid::new_v4()));
        let mut book = Book::default();
        book.contacts.insert(
            "a".into(),
            parse_vcard("a", "FN:Secret Name\nTEL:555 0100").unwrap(),
        );
        save(&dir, "phone-1", &book).unwrap();
        super::super::vault::flush();
        let path = book_path(&dir, "phone-1");
        let raw = std::fs::read(&path).unwrap();
        assert!(
            !String::from_utf8_lossy(&raw).contains("Secret"),
            "not plain text"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&path), 0o600);
            assert_eq!(mode(&dir.join("key")), 0o600);
            assert_eq!(mode(&dir), 0o700);
        }
        assert_eq!(
            load(&dir, "phone-1").unwrap().contacts["a"].name,
            "Secret Name"
        );
        // Another phone's id cannot open it, even renamed into place.
        std::fs::copy(&path, book_path(&dir, "phone-2")).unwrap();
        assert!(load(&dir, "phone-2").unwrap().contacts.is_empty());
        assert!(
            !book_path(&dir, "phone-2").exists(),
            "set aside, not read as another phone's"
        );
        forget_in(&dir, "phone-1");
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn part(id: &str, part: i64, parts: i64, entries: &[(&str, &str)]) -> NetworkPacket {
        let mut packet = snapshot(entries, true);
        packet.set("snapshot", id);
        packet.set("part", part);
        packet.set("parts", parts);
        packet
    }

    fn book_with(uids: &[&str]) -> Book {
        let mut book = Book::default();
        for uid in uids {
            book.contacts.insert(
                uid.to_string(),
                parse_vcard(uid, "BEGIN:VCARD\nFN:X\nEND:VCARD").unwrap(),
            );
            book.stamps.insert(uid.to_string(), "1".into());
        }
        book
    }

    #[test]
    fn snapshot_parts_in_any_order_apply_once_as_one_book() {
        let now = std::time::Instant::now();
        let mut pending = HashMap::new();
        let packets = [
            part("s1", 3, 3, &[("e", "1")]),
            part("s1", 1, 3, &[("a", "1"), ("b", "2")]),
            part("s1", 1, 3, &[("a", "1"), ("b", "2")]),
            part("s1", 2, 3, &[("c", "1")]),
        ];
        let done: Vec<_> = packets
            .iter()
            .filter_map(|packet| assemble(&mut pending, "phone", packet, now))
            .collect();
        assert_eq!(done.len(), 1, "applied once, on the last part");
        let (stamps, sharing) = done.into_iter().next().unwrap();
        assert!(sharing);
        assert_eq!(stamps.keys().collect::<Vec<_>>(), ["a", "b", "c", "e"]);
        // Deletion by absence runs across the union: only `d` goes.
        let mut book = book_with(&["a", "c", "d", "e"]);
        let ask = apply_snapshot(&mut book, stamps);
        assert_eq!(book.contacts.keys().collect::<Vec<_>>(), ["a", "c", "e"]);
        assert_eq!(ask, ["b"]);
        assert!(pending.is_empty());
    }

    #[test]
    fn a_missing_part_never_deletes_and_times_out() {
        let start = std::time::Instant::now();
        let mut pending = HashMap::new();
        assert!(assemble(
            &mut pending,
            "phone",
            &part("s1", 1, 2, &[("a", "1")]),
            start
        )
        .is_none());
        assert!(pending.contains_key("phone"));
        // Part 2 arrives after the timeout: the old half was dropped, so
        // this is only half of a fresh snapshot, not a complete one.
        let late = start + SNAPSHOT_TIMEOUT + std::time::Duration::from_secs(1);
        assert!(assemble(
            &mut pending,
            "phone",
            &part("s1", 2, 2, &[("b", "1")]),
            late
        )
        .is_none());
        // Bad part numbers and an empty id are ignored.
        for packet in [
            part("s2", 0, 2, &[]),
            part("s2", 3, 2, &[]),
            part("", 1, 1, &[]),
            part("s2", 1, MAX_SNAPSHOT_PARTS as i64 + 1, &[]),
        ] {
            assert!(assemble(&mut pending, "phone", &packet, late).is_none());
        }
    }

    #[test]
    fn a_newer_snapshot_supersedes_an_older_one() {
        let now = std::time::Instant::now();
        let mut pending = HashMap::new();
        assert!(assemble(
            &mut pending,
            "phone",
            &part("old", 1, 2, &[("a", "1")]),
            now
        )
        .is_none());
        assert!(assemble(
            &mut pending,
            "phone",
            &part("new", 1, 2, &[("x", "1")]),
            now
        )
        .is_none());
        // The old snapshot's second part now starts it over, and is not enough.
        assert!(assemble(
            &mut pending,
            "phone",
            &part("old", 2, 2, &[("b", "1")]),
            now
        )
        .is_none());
        assert!(assemble(
            &mut pending,
            "phone",
            &part("new", 1, 2, &[("x", "1")]),
            now
        )
        .is_none());
        let (stamps, _) = assemble(
            &mut pending,
            "phone",
            &part("new", 2, 2, &[("y", "1")]),
            now,
        )
        .unwrap();
        assert_eq!(stamps.keys().collect::<Vec<_>>(), ["x", "y"]);
        // Another phone's parts are its own.
        assert!(assemble(&mut pending, "tablet", &part("new", 1, 2, &[]), now).is_none());
        assert!(!pending.contains_key("phone"));
    }

    #[test]
    fn a_single_packet_snapshot_still_applies_and_drops_a_pending_one() {
        let now = std::time::Instant::now();
        let mut pending = HashMap::new();
        assert!(assemble(&mut pending, "phone", &part("s1", 1, 2, &[("a", "1")]), now).is_none());
        let (stamps, sharing) =
            assemble(&mut pending, "phone", &snapshot(&[("z", "1")], true), now).unwrap();
        assert!(sharing);
        assert_eq!(stamps.keys().collect::<Vec<_>>(), ["z"]);
        assert!(pending.is_empty());
        let (_, sharing) = assemble(&mut pending, "phone", &snapshot(&[], false), now).unwrap();
        assert!(!sharing, "not sharing is applied at once");
    }

    #[test]
    fn snapshot_parts_are_capped_at_max_contacts_uids() {
        let now = std::time::Instant::now();
        let mut pending = HashMap::new();
        let uids: Vec<String> = (0..MAX_CONTACTS / 2 + 1).map(|n| format!("u{n}")).collect();
        let entries: Vec<(&str, &str)> = uids.iter().map(|uid| (uid.as_str(), "1")).collect();
        assert!(assemble(&mut pending, "phone", &part("big", 1, 3, &entries), now).is_none());
        assert!(assemble(&mut pending, "phone", &part("big", 2, 3, &entries), now).is_none());
        assert!(!pending.contains_key("phone"), "over the cap: dropped");
        assert!(assemble(&mut pending, "phone", &part("big", 3, 3, &[]), now).is_none());
    }

    #[test]
    fn a_search_copy_of_a_contact_carries_no_photo() {
        let contact = Contact {
            uid: "u1".into(),
            name: "Mara".into(),
            phones: Vec::new(),
            emails: Vec::new(),
            org: None,
            note: Some("private note".into()),
            photo: Some("A".repeat(60_000)),
        };
        let found = without_photo(contact);
        assert!(found.photo.is_none());
        assert_eq!(found.name, "Mara");
    }

    /// Forgetting a phone's contacts forgets the rev remembered for them, so
    /// the snapshot is sent again after sharing is turned off and on.
    #[test]
    fn forgetting_the_book_forgets_its_rev() {
        let dir =
            std::env::temp_dir().join(format!("desklink-forget-rev-{}", uuid::Uuid::new_v4()));
        let id = format!("phone-{}", uuid::Uuid::new_v4().simple());
        let mut snapshot = crate::device_links::packet::NetworkPacket::new("desklink.contacts");
        snapshot.set("rev", "R1");
        crate::device_links::sync::note_received(&id, Some("inst"), "contacts", &snapshot);
        let holds = |id: &str| {
            crate::device_links::sync::have_packet(id, Some("inst"))
                .body
                .get("have")
                .and_then(|have| have.as_object())
                .is_some_and(|have| have.contains_key("contacts"))
        };
        assert!(holds(&id));
        forget_in(&dir, &id);
        assert!(
            !holds(&id),
            "the device is no longer told the desk holds them"
        );
    }
}
