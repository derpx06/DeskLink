//! The attachment sessions of this desk: one [`Session`] per phone that has
//! `desklink.notes.att.v1` (and only those: toward any other phone nothing
//! att-specific is ever sent, and an att op from one is ignored), the blob
//! store they share, and what the transfer manager asks about a `notes-att`
//! offer (`docs/protocol/notes-att-v1.md` section 5).
//!
//! A send reads a short-lived plaintext copy (0600, mtime 0 so the offer says
//! `mtime: 0`, under `<notes>/att-send/`), removed when the phone acknowledges
//! it, the transfer completes, the link ends or the copy is a day old (also
//! swept at start).
//!
//! Lock order: the hub, then the shelf (`wants`). Nothing holding the shelf
//! calls in here, and nothing here sends while holding the hub: packets go
//! out on the desk-features thread.
//!
//! Sibling edges: `att_sync`, `att_store`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use super::att_store::BlobStore;
use super::att_sync::{Env, Progress, Session, Verdict, Want};
use super::*;
use crate::device_links::packet::PACKET_TYPE_NOTES_ATT_V1;

/// The `folder` of an offer that carries a notes attachment.
pub(crate) use crate::core::wire::ATT_FOLDER as FOLDER;

/// Whether `peer` has the capability, both ways, and notes meta too.
pub(crate) fn peer_has_att(peer: &str) -> bool {
    peer_is_capable(peer)
        && crate::device_links::features::peer_has_capability(peer, PACKET_TYPE_NOTES_ATT_V1)
}

#[derive(Default)]
struct Hub {
    dir: Option<PathBuf>,
    store: Option<Arc<BlobStore>>,
    sessions: HashMap<String, Session>,
}

fn hub() -> std::sync::MutexGuard<'static, Hub> {
    static HUB: LazyLock<Mutex<Hub>> = LazyLock::new(Default::default);
    HUB.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn statuses() -> std::sync::MutexGuard<'static, HashMap<String, Progress>> {
    static STATUS: LazyLock<Mutex<HashMap<String, Progress>>> = LazyLock::new(Default::default);
    STATUS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn set_status(hash: &str, progress: Option<Progress>) {
    let mut map = statuses();
    match progress {
        Some(progress) => map.insert(hash.to_string(), progress),
        None => map.remove(hash),
    };
    drop(map);
    GENERATION.fetch_add(1, Ordering::Relaxed);
}

/// What the UI shows for `hash`, if it is on its way or failed.
pub(crate) fn status_of(hash: &str) -> Option<Progress> {
    statuses().get(hash).copied()
}

fn notes_dir() -> Option<PathBuf> {
    store().lock().ok()?.as_ref().map(|store| store.dir.clone())
}

/// The blob store beside the notes (made on first use; follows `install`).
pub(crate) fn blobs() -> Option<Arc<BlobStore>> {
    let dir = notes_dir()?;
    let mut hub = hub();
    if hub.dir.as_ref() != Some(&dir) {
        let key = super::super::vault::key_of(&dir).ok()?;
        hub.sessions.clear();
        hub.store = Some(Arc::new(BlobStore::open(dir.join("att"), key)));
        hub.dir = Some(dir.clone());
        clear_send_copies(&dir);
    }
    hub.store.clone()
}

fn send_dir(notes: &std::path::Path) -> PathBuf {
    notes.join("att-send")
}

/// Plaintext copies of sends: gone at start and when a day old.
fn clear_send_copies(notes: &std::path::Path) {
    let dir = send_dir(notes);
    let now = std::time::SystemTime::now();
    // The first look in a run: no transfer survives a restart, so every copy goes.
    let at_start = !SWEPT_ONCE.swap(true, Ordering::Relaxed);
    for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let stale = entry
            .metadata()
            .and_then(|meta| meta.created().or_else(|_| meta.modified()))
            .ok()
            .and_then(|at| now.duration_since(at).ok())
            .is_none_or(|age| age.as_secs() >= 24 * 3600);
        if stale || at_start {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

static SWEPT_ONCE: AtomicBool = AtomicBool::new(false);

/// The live manifest entries of every live note (trashed included), one per
/// hash: what this desk wants to hold.
pub(crate) fn wants() -> Vec<Want> {
    let mut seen = std::collections::HashSet::new();
    let mut list = Vec::new();
    each_book(|shelf| {
        list.extend(
            shelf
                .notes
                .values()
                .filter(|note| !note.deleted)
                .flat_map(|note| super::att::live_entries(note.meta.as_ref()))
                .filter(|want| seen.insert(want.hash.clone())),
        );
    });
    list
}

/// The store's cap in bytes: 2 GiB (a test makes it small).
pub(crate) fn cap() -> i64 {
    #[cfg(test)]
    {
        let over = CAP_FOR_TEST.load(Ordering::Relaxed);
        if over > 0 {
            return over;
        }
    }
    super::meta::STORE_CAP_BYTES
}

#[cfg(test)]
pub(crate) static CAP_FOR_TEST: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

fn now() -> i64 {
    now_ms()
}

fn send_packet(device: String, packet: NetworkPacket) {
    #[cfg(test)]
    if device.starts_with(crate::device_links::desk_features::TEST_OUTBOX_PREFIX) {
        return crate::device_links::desk_features::send(&device, &packet);
    }
    crate::device_links::desk_features::run_later_reliably(move || {
        crate::device_links::desk_features::send(&device, &packet);
    });
}

fn new_session(device: &str, store: Arc<BlobStore>) -> Session {
    let (out_device, send_device) = (device.to_string(), device.to_string());
    Session::new(Env {
        store: Arc::clone(&store),
        wants: Box::new(wants),
        out: Box::new(move |packet| send_packet(out_device.clone(), packet)),
        start_send: Box::new(move |hash, _size| {
            start_send(send_device.clone(), Arc::clone(&store), hash.to_string());
        }),
        now: Box::new(now),
        cap: Box::new(cap),
        status: Box::new(set_status),
    })
}

/// A phone with the capability is ready: its session starts clean (tries are
/// per connection) and asks for what is missing.
pub(crate) fn open(device: &str) {
    if !peer_has_att(device) {
        return;
    }
    let Some(store) = blobs() else {
        return;
    };
    let mut hub = hub();
    // One session per connection: an op that came before the ready (the phone
    // is faster) already opened it, and its asks stand. The link's end closes it.
    let due = {
        let session = hub
            .sessions
            .entry(device.to_string())
            .or_insert_with(|| new_session(device, store));
        session.scan();
        session.next_due()
    };
    drop(hub);
    reschedule(due);
    sweep_if_due();
}

/// The phone may speak before this side's ready ran: its session opens now.
fn ensure_open(device: &str) {
    if !hub().sessions.contains_key(device) {
        open(device);
    }
}

/// The link of `device` ended (or the phone was unpaired).
pub(crate) fn close(device: &str) {
    let removed = hub().sessions.remove(device);
    if let Some(mut session) = removed {
        session.closed();
    }
    remove_send_copies(None);
}

/// Runs `job` on the session of `device`, then arranges the next re-scan.
fn with_session<T>(device: &str, job: impl FnOnce(&mut Session) -> T) -> Option<T> {
    let mut hub = hub();
    let session = hub.sessions.get_mut(device)?;
    let result = job(session);
    let due = session.next_due();
    drop(hub);
    reschedule(due);
    Some(result)
}

/// An `attneed`, `attack` or `attnone` of `device`; ignored when the phone
/// does not have the capability or no session is open for it.
pub(crate) fn on_op(device: &str, packet: &NetworkPacket) {
    if !peer_has_att(device) {
        return;
    }
    ensure_open(device);
    if packet.get_str("op") == Some("attack") {
        for hash in super::att_sync::hashes_of(packet).unwrap_or_default() {
            remove_send_copies(Some(&hash));
        }
    }
    with_session(device, |session| session.on_packet(packet));
}

/// A note landed from `device`: the blobs it names may be missing here.
pub(crate) fn note_merged(device: &str) {
    if !peer_has_att(device) {
        return;
    }
    ensure_open(device);
    with_session(device, |session| {
        session.peer_note_changed();
        session.scan();
    });
}

/// "Retry": every session asks again for what failed.
pub(crate) fn retry() {
    let devices: Vec<String> = hub().sessions.keys().cloned().collect();
    for device in devices {
        with_session(&device, Session::retry);
    }
}

/// Whether a phone with the capability is connected (a missing blob is on its
/// way rather than waiting for one).
pub(crate) fn connected() -> bool {
    !hub().sessions.is_empty()
}

// ── What the transfer manager asks ─────────────────────────────────────────

/// An offer for `hash` (its path, its file name and its content hash all say
/// so) of `size` bytes from `device`: taken only when asked for.
pub(crate) fn offer_verdict(
    device: &str,
    relpath: &str,
    content_sha256: &str,
    size: u64,
) -> Verdict {
    if relpath != content_sha256 || !super::meta::valid_hash(relpath) {
        return Verdict::Refused;
    }
    with_session(device, |session| session.accepts(relpath, size)).unwrap_or(Verdict::Refused)
}

/// The file for `hash` arrived whole at `stash`; checked and stored on a
/// thread of its own (a 50 MiB file takes a moment to hash and seal).
pub(crate) fn arrived(device: &str, hash: &str, size: u64, stash: PathBuf) {
    let (device, hash) = (device.to_string(), hash.to_string());
    let job = move || {
        if with_session(&device, |session| session.received(&hash, size, &stash)).is_none() {
            let _ = std::fs::remove_file(&stash);
        }
    };
    if std::thread::Builder::new()
        .name("desklink-notes-att-store".into())
        .spawn(job)
        .is_err()
    {
        eprintln!("[Notes] Could not start a thread to store an attachment");
    }
}

/// A transfer we receive ended without a file (cut, refused, cancelled).
pub(crate) fn receive_ended(device: &str, hash: &str) {
    with_session(device, |session| session.receive_ended(hash));
}

/// An outgoing transfer named `file_name` completed: the send is over.
pub(crate) fn sent(file_name: &str) {
    if !super::meta::valid_hash(file_name) {
        return;
    }
    remove_send_copies(Some(file_name));
    let devices: Vec<String> = hub().sessions.keys().cloned().collect();
    for device in devices {
        with_session(&device, |session| session.send_ended(file_name));
    }
}

// ── Sending ────────────────────────────────────────────────────────────────

fn send_copies() -> std::sync::MutexGuard<'static, HashMap<String, Vec<PathBuf>>> {
    static COPIES: LazyLock<Mutex<HashMap<String, Vec<PathBuf>>>> = LazyLock::new(Default::default);
    COPIES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Removes the temp copies of `hash` (all of them when `None`: the link ended).
fn remove_send_copies(hash: Option<&str>) {
    let mut copies = send_copies();
    let doomed: Vec<PathBuf> = match hash {
        Some(hash) => copies.remove(hash).unwrap_or_default(),
        None if hub().sessions.is_empty() => copies.drain().flat_map(|(_, paths)| paths).collect(),
        None => Vec::new(),
    };
    drop(copies);
    for path in doomed {
        let _ = std::fs::remove_file(path);
    }
}

/// Decrypts `hash` into a new private file `copy` with its modified time at
/// the epoch (so the offer says `mtime: 0`, as the spec has it).
pub(crate) fn make_send_copy(store: &BlobStore, hash: &str, copy: &std::path::Path) -> bool {
    let made = copy
        .parent()
        .is_some_and(|dir| std::fs::create_dir_all(dir).is_ok())
        && store.export(hash, copy).is_ok()
        && std::fs::File::options()
            .write(true)
            .open(copy)
            .and_then(|file| file.set_modified(std::time::UNIX_EPOCH))
            .is_ok();
    if !made {
        let _ = std::fs::remove_file(copy);
    }
    made
}

/// Offers `hash` as a `notes-att` transfer from a temp copy; on any failure
/// the session hears the send ended.
fn start_send(device: String, store: Arc<BlobStore>, hash: String) {
    let job = move || {
        let copy = notes_dir().map(|notes| {
            send_dir(&notes).join(format!("{hash}-{}", uuid::Uuid::new_v4().simple()))
        });
        let started = copy.as_ref().is_some_and(|copy| {
            if !make_send_copy(&store, &hash, copy) {
                return false;
            }
            send_copies()
                .entry(hash.clone())
                .or_default()
                .push(copy.clone());
            let reference = crate::device_links::webrtc::file_protocol::FolderRef {
                folder: FOLDER.to_string(),
                relpath: hash.clone(),
                mtime: Some(0),
            };
            crate::device_links::desk_features::send_folder_file(&device, copy, reference, &hash)
                .is_ok()
        });
        if !started {
            debug_log!("[Notes] An attachment could not be offered");
            remove_send_copies(Some(&hash));
            with_session(&device, |session| session.send_ended(&hash));
        }
    };
    if std::thread::Builder::new()
        .name("desklink-notes-att-send".into())
        .spawn(job)
        .is_err()
    {
        eprintln!("[Notes] Could not start a thread to send an attachment");
    }
}

// ── Back-offs ──────────────────────────────────────────────────────────────

/// Scans every session again at `due` (ms), once: a `full` back-off or a cut
/// receive that has waited long enough.
fn reschedule(due: Option<i64>) {
    static PENDING: AtomicBool = AtomicBool::new(false);
    let Some(due) = due else {
        return;
    };
    if PENDING.swap(true, Ordering::AcqRel) {
        return;
    }
    let wait = std::time::Duration::from_millis((due - now()).clamp(1_000, 120_000) as u64);
    let spawned = std::thread::Builder::new()
        .name("desklink-notes-att-wait".into())
        .spawn(move || {
            std::thread::sleep(wait);
            PENDING.store(false, Ordering::Release);
            let devices: Vec<String> = hub().sessions.keys().cloned().collect();
            for device in devices {
                with_session(&device, Session::scan);
            }
        });
    if spawned.is_err() {
        PENDING.store(false, Ordering::Release);
    }
}

// ── GC (section 7) ─────────────────────────────────────────────────────────

/// Starts the daily sweep (once, in the program): a first look half a minute
/// after the notes load, then every hour whether a day has passed.
#[cfg(not(test))]
pub(crate) fn start_sweeper() {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("desklink-notes-att-gc".into())
        .spawn(|| {
            std::thread::sleep(std::time::Duration::from_secs(30));
            loop {
                sweep_if_due();
                std::thread::sleep(std::time::Duration::from_secs(3600));
            }
        });
}

fn sweep_if_due() {
    static LAST: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);
    let at = now();
    if at - LAST.load(Ordering::Relaxed) < 24 * 3600 * 1000 {
        return;
    }
    LAST.store(at, Ordering::Relaxed);
    sweep(at, false);
}

fn orphans_path(store: &BlobStore) -> PathBuf {
    store.dir().join("orphans.json")
}

fn read_orphans(store: &BlobStore) -> std::collections::BTreeMap<String, i64> {
    std::fs::read(orphans_path(store))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Hashes a live note (trashed included, tombstones excluded) holds as live
/// manifest entries.
fn referenced() -> std::collections::HashSet<String> {
    wants().into_iter().map(|want| want.hash).collect()
}

/// Frees every blob no live note has referenced for 7 days (`immediate`: now,
/// the "Free space" action); how many went.
pub(crate) fn sweep(at: i64, immediate: bool) -> usize {
    let Some(store) = blobs() else {
        return 0;
    };
    // The notes could not be read (a blocked vault reads as no notes): every
    // blob would look unreferenced.
    if notes_unreadable() {
        return 0;
    }
    let mut busy: std::collections::HashSet<String> = statuses().keys().cloned().collect();
    {
        let hub = hub();
        for session in hub.sessions.values() {
            busy.extend(session.sending());
        }
    }
    let plan = super::att::gc_plan(
        &referenced(),
        &store.list(),
        &read_orphans(&store),
        &busy,
        at,
        immediate,
    );
    for hash in &plan.delete {
        store.delete(hash);
    }
    if let Ok(bytes) = serde_json::to_vec(&plan.orphaned_at) {
        let _ = crate::device_links::config::write_private(&orphans_path(&store), &bytes);
    }
    GENERATION.fetch_add(1, Ordering::Relaxed);
    plan.delete.len()
}

fn notes_unreadable() -> bool {
    !crate::device_links::vault::blocked_under("notes").is_empty()
}

/// Bytes `sweep(.., true)` would free.
pub(crate) fn freeable() -> u64 {
    let Some(store) = blobs() else {
        return 0;
    };
    if notes_unreadable() {
        return 0;
    }
    let kept = referenced();
    store
        .list()
        .iter()
        .filter(|hash| !kept.contains(*hash))
        .filter_map(|hash| store.size(hash))
        .sum()
}

/// For the tests of the other modules: forgets every session and status.
#[cfg(test)]
pub(crate) fn reset_for_test() {
    let mut hub = hub();
    hub.sessions.clear();
    hub.dir = None;
    hub.store = None;
    drop(hub);
    statuses().clear();
    send_copies().clear();
}
