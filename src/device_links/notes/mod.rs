//! Snippets and notes (DeskLink 1.2, F6): the user's, kept here encrypted
//! whatever happens to the pairing, one notebook per phone (`books`): each
//! phone syncs only with its own, nothing passes from one phone to another,
//! and "This computer" syncs with none.
//!
//! Both sides send an index on feature-ready and fetch what they lack or
//! what differs. Snippets: the newer `modified` wins. Notes: a version
//! edited from the other is taken; two versions edited from the same one
//! are both kept — the newer under the id, the other as a "conflicted copy"
//! under an id both sides derive alike, so neither has to send it.
//!
//! Layout: this file holds the limits, the sealed store and its packet entry
//! point, one notebook per phone (`books`) and the shared size helpers; `model` the
//! snippet and note types, `merge` taking what a peer sends, `wire` the
//! packets, `edits` the window's changes. No cycles.

#[cfg(test)]
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

#[cfg(test)]
use serde_json::json;
use serde_json::Value;

use super::packet::NetworkPacket;
#[cfg(test)]
use super::packet::PACKET_TYPE_NOTES;
#[cfg(test)]
use super::packet::PACKET_TYPE_SNIPPETS;
use crate::core::notes::*;
use crate::core::notes::{merge, meta, model, wire};

mod att;
mod att_hub;
mod att_store;
mod att_sync;
mod books;
mod edits;
#[cfg(test)]
use edits::*;
use merge::*;
#[cfg(test)]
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
    status_of as att_status_of, sweep as att_sweep,
};
pub(crate) use att_sync::{Progress as AttProgress, Verdict as AttVerdict};
pub(crate) use meta::PHOTO_PICK_MAX_BYTES;

/// Whether `peer` has notes meta: both lists of its recorded handover carry the
/// marker (none recorded, or an unknown peer: not capable).
pub(super) fn peer_is_capable(peer: &str) -> bool {
    !peer.is_empty() && crate::device_links::features::peer_has_capability(peer, meta::CAPABILITY)
}

/// [`wire::handle_with`] for a packet from phone `peer`, capable as recorded.
pub(super) fn handle_from(
    shelf: &mut Shelf,
    kind: Kind,
    packet: &NetworkPacket,
    peer: &str,
) -> (Vec<NetworkPacket>, bool) {
    wire::handle_with(shelf, kind, packet, peer, peer_is_capable(peer))
}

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

// ── The store ──────────────────────────────────────────────────────────────

struct Store {
    dir: PathBuf,
    books: books::Books,
    /// The notebook the window shows and edits (and a note made here goes to).
    selected: String,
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

/// Whether the shelf is loaded: without it every list reads as empty.
pub(crate) fn available() -> bool {
    store().lock().is_ok_and(|store| store.is_some())
}

/// Whether the lists hold every saved note. A file that could not be read
/// leaves a loaded but empty shelf: a note missing from it is not gone.
pub(crate) fn complete() -> bool {
    available() && super::vault::blocked_under("notes").is_empty()
}

const FILE: &str = "shelf.sealed";
const AAD: &[u8] = b"desklink-snippets-and-notes";

/// Every notebook tidied as at load: old tombstones pruned, duplicates gone.
fn tidy(books: &mut books::Books) {
    for shelf in books.books.values_mut() {
        prune(shelf, now_ms());
        remove_duplicates_in(shelf, false);
    }
}

/// Loads the notebooks from `dir` (`<config>/notes`), splitting a layout-1
/// shelf per phone once (see [`books`]). Called once at startup.
pub(crate) fn install(dir: PathBuf) {
    let path = dir.join(FILE);
    let (mut books, migrated) = books::load(&dir, &path, AAD);
    tidy(&mut books);
    if migrated {
        books::save_migrated(&dir, &path, AAD, &books);
    }
    if let Ok(mut store) = store().lock() {
        *store = Some(Store {
            dir,
            books,
            selected: books::THIS_COMPUTER.to_string(),
        });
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
    let (mut disk, _) = books::load(&store.dir, &store.dir.join(FILE), AAD);
    if !super::vault::blocked_under("notes").is_empty() {
        return false;
    }
    let typed = std::mem::take(&mut store.books);
    for (id, shelf) in typed.books {
        let book = disk.books.entry(id).or_default();
        for (_, snippet) in shelf.snippets {
            merge_snippet(book, snippet);
        }
        for (_, note) in shelf.notes {
            merge_note(book, note);
        }
    }
    disk.names.extend(typed.names);
    store.books = disk;
    save(store);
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

/// Sealed and written off this thread (often the GTK one, typing).
fn save(store: &Store) {
    match serde_json::to_vec(&store.books) {
        Ok(plain) => super::vault::seal_later(&store.dir, &store.dir.join(FILE), AAD, plain),
        Err(_) => eprintln!("[Notes] Could not save snippets and notes"),
    }
}

/// Runs `job` on the notebook the window shows (see [`with_book`]).
fn with_shelf<T>(job: impl FnOnce(&mut Shelf) -> (T, bool)) -> Option<T> {
    with_book(None, job)
}

/// The notebook the window shows.
fn selected_book() -> String {
    store()
        .lock()
        .ok()
        .and_then(|store| store.as_ref().map(|store| store.selected.clone()))
        .unwrap_or_default()
}

/// Runs `job` on notebook `book` (the selected one for `None`); saves it and
/// bumps the generation when it says it changed it. After any change,
/// identical conflicted copies are cleared (the same trigger on the phone)
/// and the result is saved with it and sent to that notebook's phone.
fn with_book<T>(book: Option<&str>, job: impl FnOnce(&mut Shelf) -> (T, bool)) -> Option<T> {
    let mut guard = store().lock().ok()?;
    let store = guard.as_mut()?;
    let book = book.map_or_else(|| store.selected.clone(), str::to_string);
    let shelf = store.books.books.entry(book.clone()).or_default();
    let (result, changed) = job(shelf);
    let mut tidied = Vec::new();
    if changed {
        tidied = remove_duplicates_in(shelf, false);
        save(store);
        GENERATION.fetch_add(1, Ordering::Relaxed);
    }
    drop(guard);
    if !tidied.is_empty() {
        push_to(&book, Kind::Notes, tidied);
    }
    Some(result)
}

/// A `desklink.snippets` or `desklink.notes` packet from `device_id`: the
/// packets to answer with. It reaches that phone's notebook only: nothing a
/// phone sends goes on to another phone.
pub(crate) fn on_packet(device_id: &str, packet: &NetworkPacket) -> Vec<NetworkPacket> {
    static PACKETS: super::limits::Buckets =
        super::limits::Buckets::new(PACKETS_PER_MINUTE, std::time::Duration::from_secs(60));
    let Some(kind) = Kind::from_packet(&packet.packet_type) else {
        return Vec::new();
    };
    if device_id.is_empty() {
        return Vec::new();
    }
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
    remember_name(device_id);
    let answers = with_book(Some(device_id), |shelf| {
        handle_from(shelf, kind, packet, device_id)
    })
    .unwrap_or_default();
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

/// Keeps the phone's name with its notebook (saved with its next change), so
/// the notebook of a phone later unpaired is still listed under its name.
fn remember_name(device_id: &str) {
    let name = super::connection_log::name_of(device_id);
    if name.is_empty() {
        return;
    }
    if let Ok(mut guard) = store().lock() {
        if let Some(store) = guard.as_mut() {
            if store.books.names.get(device_id) != Some(&name) {
                store.books.names.insert(device_id.to_string(), name);
            }
        }
    }
}

/// A phone was unpaired: what the notes remembered of it goes. Its notebook
/// stays, listed under its name as "not paired", until the user deletes it.
pub(crate) fn forget_peer(device_id: &str) {
    att_hub::close(device_id);
    if let Ok(mut guard) = store().lock() {
        if let Some(shelf) = guard
            .as_mut()
            .and_then(|store| store.books.books.get_mut(device_id))
        {
            shelf.forget_phone(device_id);
        }
    }
}

/// Both indexes of phone `device_id`'s notebook, for its connection that just
/// came up: one group of packets per kind (a group is sent whole or not at all).
pub(crate) fn indexes(device_id: &str) -> Vec<Vec<NetworkPacket>> {
    if device_id.is_empty() {
        return Vec::new();
    }
    let capable = peer_is_capable(device_id);
    with_book(Some(device_id), |shelf| {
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

/// Sends `ids` of the selected notebook to its phone (a local change).
fn push(kind: Kind, ids: Vec<String>) {
    // ponytail: read apart from the edit, so a notebook switch in between
    // sends to the newly selected phone; the switch saves the editor first.
    push_to(&selected_book(), kind, ids);
}

/// Sends `ids` of notebook `book` to its phone, when it is connected. This
/// computer's notebook goes nowhere; a phone away gets it from the index on
/// its next connection.
fn push_to(book: &str, kind: Kind, ids: Vec<String>) {
    if book == books::THIS_COMPUTER
        || !super::desk_features::ready_devices()
            .iter()
            .any(|device| device == book)
    {
        return;
    }
    let device = book.to_string();
    let capable = peer_is_capable(&device);
    let Some(packets) = with_book(Some(book), |shelf| {
        let values = item_values(shelf, kind, &ids, capable);
        // It will hold what is being sent (or the version it held).
        sent_to(shelf, kind, &ids, &device);
        (items_packets(kind, values), false)
    }) else {
        return;
    };
    super::desk_features::run_later(move || {
        for packet in &packets {
            super::desk_features::send(&device, packet);
        }
    });
}

// ── Notebooks ──────────────────────────────────────────────────────────────

pub(crate) use books::Notebook;
#[cfg(test)]
pub(crate) use books::THIS_COMPUTER;

/// The notebooks to pick from, given the paired phones as `(id, name)`; their
/// names are remembered for when they are unpaired.
pub(crate) fn notebooks(paired: &[(String, String)]) -> Vec<Notebook> {
    let Ok(mut guard) = store().lock() else {
        return Vec::new();
    };
    let Some(store) = guard.as_mut() else {
        return Vec::new();
    };
    let mut renamed = false;
    for (id, name) in paired {
        if !id.is_empty() && store.books.names.get(id) != Some(name) {
            store.books.names.insert(id.clone(), name.clone());
            renamed = true;
        }
    }
    if renamed {
        save(store);
    }
    books::listing(&store.books, paired)
}

/// The notebook the window shows.
pub(crate) fn selected() -> String {
    selected_book()
}

/// Shows notebook `id` (a phone's device id, or [`THIS_COMPUTER`]).
pub(crate) fn select(id: &str) {
    if let Ok(mut guard) = store().lock() {
        if let Some(store) = guard.as_mut() {
            if store.selected != id {
                store.selected = id.to_string();
                GENERATION.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

/// Every live note of every notebook (the trash included), with its notebook:
/// reminders belong to notes, whichever notebook is on show.
pub(crate) fn every_note() -> Vec<(String, Note)> {
    let Ok(guard) = store().lock() else {
        return Vec::new();
    };
    guard.as_ref().map_or_else(Vec::new, |store| {
        let live = |(book, shelf): (&String, &Shelf)| {
            let notes = shelf.notes.values().filter(|note| !note.deleted);
            notes
                .map(|note| (book.clone(), note.clone()))
                .collect::<Vec<_>>()
        };
        store.books.books.iter().flat_map(live).collect()
    })
}

/// The notebook an edit of note `id` goes to: the one shown when the note is in
/// it, else the one that has it (a save or a file that ends after the person
/// went to another notebook was lost without a word).
fn book_of(id: &str) -> String {
    let selected = selected_book();
    let holding: Vec<String> = every_note()
        .into_iter()
        .filter(|(_, note)| note.id == id)
        .map(|(book, _)| book)
        .collect();
    if holding.contains(&selected) {
        return selected;
    }
    holding.into_iter().next().unwrap_or(selected)
}

/// Shows the notebook note `id` is in.
pub(crate) fn select_book_of(id: &str) {
    if note(id).is_none() {
        if let Some((book, _)) = every_note().into_iter().find(|(_, note)| note.id == id) {
            select(&book);
        }
    }
}

/// Moves note `id` from the selected notebook to notebook `to`: it is taken
/// out of the first (its phone deletes it) and added to the other (its phone
/// receives it). Its attachments stay here and are fetched from here.
pub(crate) fn move_note(id: &str, to: &str) -> Result<(), String> {
    let from = selected_book();
    if from == to {
        return Ok(());
    }
    let mut guard = store().lock().map_err(|_| "Notes are not available")?;
    let store = guard.as_mut().ok_or("Notes are not available")?;
    let source = store
        .books
        .books
        .get_mut(&from)
        .ok_or("That note is not here any more")?;
    let mut note = source
        .notes
        .get(id)
        .filter(|note| !note.deleted)
        .cloned()
        .ok_or("That note is not here any more")?;
    let now = now_ms();
    if from == books::THIS_COMPUTER {
        source.notes.remove(id);
    } else if let Some(left) = source.notes.get_mut(id) {
        // A tombstone, so the phone it leaves deletes it too.
        left.ancestors = model::ancestors_after(left, &[]);
        left.parent = left.modified;
        left.modified = now.max(left.modified + 1);
        left.deleted = true;
    }
    let target = store.books.books.entry(to.to_string()).or_default();
    // Arrives as a note of its own there: no phone of that notebook holds it.
    target.held.remove(id);
    target.sent.remove(id);
    target.synced.remove(id);
    note.modified = now.max(note.modified + 1);
    target.notes.insert(id.to_string(), note);
    save(store);
    GENERATION.fetch_add(1, Ordering::Relaxed);
    drop(guard);
    push_to(&from, Kind::Notes, vec![id.to_string()]);
    push_to(to, Kind::Notes, vec![id.to_string()]);
    Ok(())
}

/// Deletes the notebook of a phone that is no longer paired, with its notes
/// (only on the user's word; the window asks first).
pub(crate) fn delete_notebook(id: &str) {
    if id == books::THIS_COMPUTER {
        return;
    }
    if let Ok(mut guard) = store().lock() {
        if let Some(store) = guard.as_mut() {
            store.books.books.remove(id);
            store.books.names.remove(id);
            if store.selected == id {
                store.selected = books::THIS_COMPUTER.to_string();
            }
            save(store);
            GENERATION.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// A phone paired again under a new id replaced `old` (the same phone,
/// reinstalled): its notebook becomes the new pairing's, merged into anything
/// the new one already sent. The new phone holds none of it yet, so it is
/// sent everything on its next sync.
pub(crate) fn adopt_notebook(old: &str, new: &str) {
    if old == books::THIS_COMPUTER || new == books::THIS_COMPUTER || old == new {
        return;
    }
    if let Ok(mut guard) = store().lock() {
        if let Some(store) = guard.as_mut() {
            let Some(mut gone) = store.books.books.remove(old) else {
                return;
            };
            gone.forget_phone(old);
            let book = store.books.books.entry(new.to_string()).or_default();
            for (_, snippet) in gone.snippets {
                merge_snippet(book, snippet);
            }
            for (_, note) in gone.notes {
                merge_note(book, note);
            }
            store.books.names.remove(old);
            if store.selected == old {
                store.selected = new.to_string();
            }
            save(store);
            GENERATION.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// Every notebook's shelf, read (attachments are this computer's, whichever
/// notebook names them).
fn each_book(mut read: impl FnMut(&Shelf)) {
    if let Ok(guard) = store().lock() {
        if let Some(store) = guard.as_ref() {
            store.books.books.values().for_each(&mut read);
        }
    }
}

pub(crate) use crate::core::notes::TOO_LONG;

#[cfg(test)]
mod att_tests;
#[cfg(test)]
mod books_tests;
#[cfg(test)]
mod meta_tests;
#[cfg(test)]
mod sync_scenarios;
#[cfg(test)]
pub(crate) mod tests;
