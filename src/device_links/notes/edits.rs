//! Local edits from the window: adding and deleting snippets, creating,
//! editing, pinning and deleting notes, and the limits' words.
//!
//! Sibling edges: `model`, `merge` (copies and duplicates), `wire` (pushing
//! a change).

use super::*;

// ── Local edits ────────────────────────────────────────────────────────────

/// Live snippets, newest first.
pub(crate) fn snippets() -> Vec<Snippet> {
    let mut list: Vec<Snippet> = with_shelf(|shelf| {
        (
            shelf
                .snippets
                .values()
                .filter(|snippet| !snippet.deleted)
                .cloned()
                .collect(),
            false,
        )
    })
    .unwrap_or_default();
    list.sort_by_key(|snippet| std::cmp::Reverse(snippet.modified));
    list.truncate(MAX_SNIPPETS);
    list
}

/// Pins `text` as a snippet (an identical one is moved to the top).
pub(crate) fn add_snippet(text: &str) -> Result<(), String> {
    let text = text.trim_end_matches('\n');
    if text.trim().is_empty() {
        return Err("Nothing to pin".into());
    }
    if text.len() > MAX_SNIPPET_BYTES {
        return Err(concat!(
            "Too long for a snippet (16 ",
            crate::present::files::kib!(),
            " at most)"
        )
        .into());
    }
    let id = with_shelf(|shelf| {
        let added = add_in_shelf(shelf, text);
        let saved = added.is_ok();
        (added, saved)
    })
    .ok_or("Snippets are not available")??;
    push(Kind::Snippets, vec![id]);
    Ok(())
}

/// The refusal when a shelf holds as many live snippets as it may.
pub(super) const TOO_MANY_SNIPPETS: &str = "You have 500 snippets. Unpin one first.";

/// Pins `text` in `shelf`: its id. An identical snippet is moved to the top;
/// a new one is refused at [`MAX_SNIPPETS`] live (it used to be dropped from
/// view past that, and kept, hidden, in the file).
pub(super) fn add_in_shelf(shelf: &mut Shelf, text: &str) -> Result<String, String> {
    let existing = shelf
        .snippets
        .values()
        .find(|snippet| !snippet.deleted && snippet.text == text)
        .map(|snippet| snippet.id.clone());
    if existing.is_none()
        && shelf
            .snippets
            .values()
            .filter(|snippet| !snippet.deleted)
            .count()
            >= MAX_SNIPPETS
    {
        return Err(TOO_MANY_SNIPPETS.to_string());
    }
    let id = existing.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let modified = later(shelf.snippets.get(&id).map_or(0, |old| old.modified));
    shelf.snippets.insert(
        id.clone(),
        Snippet {
            id: id.clone(),
            text: text.to_string(),
            title: String::new(),
            modified,
            deleted: false,
        },
    );
    Ok(id)
}

/// Now, or just after `modified` when that is ahead of this clock: a change
/// stamped older than what it changes is refused by the other side.
fn later(modified: i64) -> i64 {
    now_ms().max(modified.saturating_add(1))
}

pub(super) fn delete_in_shelf(shelf: &mut Shelf, id: &str) -> bool {
    let Some(snippet) = shelf.snippets.get_mut(id).filter(|known| !known.deleted) else {
        return false;
    };
    snippet.deleted = true;
    snippet.text.clear();
    snippet.title.clear();
    snippet.modified = later(snippet.modified);
    true
}

pub(crate) fn delete_snippet(id: &str) -> bool {
    let done = with_shelf(|shelf| {
        let deleted = delete_in_shelf(shelf, id);
        (deleted, deleted)
    });
    if done == Some(true) {
        push(Kind::Snippets, vec![id.to_string()]);
    }
    done == Some(true)
}

/// Live notes that are not in the trash: pinned first, then newest first
/// (N3). Archived notes are included; callers that hide them say so.
pub(crate) fn notes() -> Vec<Note> {
    notes_where(|note| !note.is_trashed())
}

/// The notes in the trash (live, `meta.f.trashed` > 0), newest first.
pub(crate) fn trashed_notes() -> Vec<Note> {
    let mut list = notes_where(Note::is_trashed);
    list.sort_by_key(|note| std::cmp::Reverse(note.trashed_at()));
    list
}

fn notes_where(keep: impl Fn(&Note) -> bool) -> Vec<Note> {
    let mut list: Vec<Note> = with_shelf(|shelf| {
        (
            shelf
                .notes
                .values()
                .filter(|note| !note.deleted && keep(note))
                .cloned()
                .collect(),
            false,
        )
    })
    .unwrap_or_default();
    list.sort_by_key(|note| {
        (
            std::cmp::Reverse(note.pinned),
            std::cmp::Reverse(note.modified),
        )
    });
    list
}

pub(crate) fn note(id: &str) -> Option<Note> {
    with_shelf(|shelf| {
        (
            shelf.notes.get(id).filter(|note| !note.deleted).cloned(),
            false,
        )
    })
    .flatten()
}

/// A new empty note (N1: `parent` 0); its id.
pub(crate) fn new_note(body: &str) -> Option<String> {
    let id = with_shelf(|shelf| {
        let id = create_in_shelf(shelf, body);
        let saved = id.is_some();
        (id, saved)
    })
    .flatten()?;
    // An empty note stays here until it has something in it (its first edit
    // pushes it): the "+" button used to fill the phone's list with blanks.
    if !body.trim().is_empty() {
        push(Kind::Notes, vec![id.clone()]);
    }
    Some(id)
}

/// Why a new note with `body` would be refused for its size, in the words
/// the editor uses: the same bound as an edit (20 KiB, one packet), so a
/// note that could never sync or be edited is not created.
pub(crate) fn new_note_refusal(body: &str) -> Option<&'static str> {
    if body.len() > MAX_NOTE_BYTES {
        return Some(TOO_LONG);
    }
    let probe = Note {
        id: uuid::Uuid::nil().to_string(),
        title: String::new(),
        body: body.to_string(),
        pinned: false,
        created: 0,
        modified: 0,
        parent: 0,
        ancestors: Vec::new(),
        ..Default::default()
    };
    (!fits_one_packet(&probe)).then_some(TOO_LONG)
}

pub(super) fn create_in_shelf(shelf: &mut Shelf, body: &str) -> Option<String> {
    if shelf.notes.values().filter(|note| !note.deleted).count() >= MAX_NOTES
        || new_note_refusal(body).is_some()
    {
        return None;
    }
    let now = now_ms();
    let id = uuid::Uuid::new_v4().to_string();
    shelf.notes.insert(
        id.clone(),
        Note {
            id: id.clone(),
            title: String::new(),
            body: body.to_string(),
            pinned: false,
            created: now,
            modified: now,
            parent: 0,
            ancestors: Vec::new(),
            ..Default::default()
        },
    );
    Some(id)
}

/// One local edit of note `id` in `shelf`: whether something changed.
#[cfg(test)]
pub(super) fn edit_in_shelf(
    shelf: &mut Shelf,
    id: &str,
    change: impl FnOnce(&mut Note),
) -> Result<bool, String> {
    edit_from_in_shelf(shelf, id, None, change).map(|(changed, _)| changed)
}

/// Saves an edit to note `id`: title, body, pinned, or deleted.
/// Saves an edit to note `id`. Refused, in words the editor shows, when
/// the note would pass 64 KB — never dropped silently.
pub(crate) fn edit_note(id: &str, change: impl FnOnce(&mut Note)) -> Result<(), String> {
    edit_note_from(id, None, change).map(|_| ())
}

/// [`edit_note`] for an editor that loaded the version with this `modified`
/// (see [`edit_from_in_shelf`]).
///
/// Returns the `modified` the note has after the call, read in the same step as
/// the edit: reading it afterwards could pick up a version that landed from the
/// phone in between, which the editor would then type over without a word.
pub(crate) fn edit_note_from(
    id: &str,
    loaded: Option<i64>,
    change: impl FnOnce(&mut Note),
) -> Result<Option<i64>, String> {
    let book = book_of(id);
    let changed = with_book(Some(&book), |shelf| {
        let result = edit_from_in_shelf(shelf, id, loaded, change);
        let saved = matches!(result, Ok((true, _)));
        let modified = shelf.notes.get(id).map(|note| note.modified);
        ((result, modified), saved)
    });
    match changed {
        Some((Ok((true, copy)), modified)) => {
            let mut ids = vec![id.to_string()];
            ids.extend(copy);
            push_to(&book, Kind::Notes, ids);
            Ok(modified)
        }
        // Nothing changed: the editor keeps the version it loaded (a newer one that
        // landed is shown when it reloads), it is not told the stored one is its own.
        Some((Ok((false, _)), _)) => Ok(None),
        None => Ok(None),
        Some((Err(error), _)) => Err(error),
    }
}

/// "Remove duplicate copies": (copies that would go, copies that stay because
/// their text exists nowhere else).
pub(crate) fn duplicate_copies_preview() -> (usize, usize) {
    with_shelf(|shelf| {
        let doomed = duplicate_copies(shelf, true).len();
        let copies = shelf
            .notes
            .values()
            .filter(|note| !note.deleted && is_copy(note))
            .count();
        ((doomed, copies - doomed), false)
    })
    .unwrap_or_default()
}

/// Deletes the duplicate copies; how many went.
pub(crate) fn remove_duplicate_copies() -> usize {
    let removed = with_shelf(|shelf| {
        let removed = remove_duplicates_in(shelf, true);
        let saved = !removed.is_empty();
        (removed, saved)
    })
    .unwrap_or_default();
    let count = removed.len();
    if count > 0 {
        push(Kind::Notes, removed);
    }
    count
}

// ── Meta edits (archive, trash, icon, ...) ─────────────────────────────────

/// How long a note stays in the trash before any device deletes it: 30 days
/// and an hour of grace (`docs/protocol/notes-meta-v1.md` section 8).
pub(crate) const TRASH_KEEP_MS: i64 = (30 * 24 + 1) * 3600 * 1000;

/// Writes meta field `name` of note `id` (`ts = max(now, previous + 1)`);
/// it syncs like any meta edit and never moves `modified`. A value equal to
/// the stored one is not written (so nothing is sent for it).
pub(crate) fn set_field(id: &str, name: &str, value: Value) -> Result<(), String> {
    edit_note(id, |note| {
        if note.field(name) == Some(&value) {
            return;
        }
        // The neutral value of a field nobody wrote needs no entry either.
        let neutral = matches!(value, Value::Bool(false))
            || value.as_i64() == Some(0)
            || value.as_str() == Some("");
        if neutral && note.field(name).is_none() {
            return;
        }
        let mut meta = note.meta.clone().unwrap_or_default();
        meta.set(name, value, now_ms());
        note.meta = Some(meta);
    })
}

pub(crate) fn archive(id: &str, on: bool) -> Result<(), String> {
    set_field(id, "archived", Value::Bool(on))
}

/// Moves a note to the trash (it stays live with its text and syncs).
pub(crate) fn trash(id: &str) -> Result<(), String> {
    set_field(id, "trashed", Value::from(now_ms()))
}

pub(crate) fn restore(id: &str) -> Result<(), String> {
    set_field(id, "trashed", Value::from(0))
}

/// Deletes a trashed note for good (the normal delete path: a tombstone).
pub(crate) fn delete_forever(id: &str) -> Result<(), String> {
    edit_note(id, |note| note.deleted = true)
}

/// Deletes each of `ids` of notebook `book` for good in one pass (one seal, one
/// push, which the packets split), instead of a save and a push per note: a
/// phone's rate limit then cannot drop the tail. How many went.
fn delete_many(book: &str, ids: &[String]) -> usize {
    let gone = with_book(Some(book), |shelf| {
        let gone: Vec<String> = ids
            .iter()
            .filter(|id| {
                matches!(
                    edit_from_in_shelf(shelf, id, None, |note| note.deleted = true),
                    Ok((true, _))
                )
            })
            .cloned()
            .collect();
        let saved = !gone.is_empty();
        (gone, saved)
    })
    .unwrap_or_default();
    let count = gone.len();
    if count > 0 {
        push_to(book, Kind::Notes, gone);
    }
    count
}

/// Empties the trash; how many notes went.
pub(crate) fn empty_trash() -> usize {
    let ids: Vec<String> = trashed_notes().into_iter().map(|note| note.id).collect();
    delete_many(&selected_book(), &ids)
}

/// Deletes the notes that have been in the trash for [`TRASH_KEEP_MS`], of
/// every notebook and not only the one shown; how many went. Every device
/// does this on its own; the tombstones are equal.
pub(crate) fn purge_expired(now: i64) -> usize {
    let mut due: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    for (book, note) in every_note() {
        if note.is_trashed() && now - note.trash_clock() >= TRASH_KEEP_MS {
            due.entry(book).or_default().push(note.id);
        }
    }
    due.iter().map(|(book, ids)| delete_many(book, ids)).sum()
}

/// Whole days before a trashed note is deleted for good (at least 1 while it
/// is still here).
pub(crate) fn trash_days_left(note: &Note, now: i64) -> i64 {
    let left = (note.trash_clock() + TRASH_KEEP_MS - now).max(0);
    (left + 24 * 3600 * 1000 - 1) / (24 * 3600 * 1000)
}

/// A copy of note `id` ("Title (copy)", same text, same page options, not
/// pinned, not archived or trashed); its id.
pub(crate) fn duplicate(id: &str) -> Option<String> {
    let note = self::note(id)?;
    let copy = new_note(&note.body)?;
    let title = if note.title.is_empty() {
        String::new()
    } else {
        format!("{} (copy)", note.title)
    };
    let meta = note.meta.clone().map(|mut meta| {
        // The copy is its own note: its attachments are re-added by hash with
        // the text, its status fields start fresh.
        for field in ["trashed", "archived", "remind", "remindDone"] {
            meta.f.remove(field);
        }
        // Only the live attachments come along: removed ones would still count
        // towards the note's attachment limit.
        let gone: Vec<String> = meta
            .att
            .keys()
            .filter(|hash| !att::is_live(&meta, hash))
            .cloned()
            .collect();
        for hash in gone {
            meta.att.remove(&hash);
            meta.f.remove(&att::removal_field(&hash));
        }
        meta
    });
    edit_note(&copy, |n| {
        n.title = title;
        n.meta = meta.filter(|meta| !meta.is_empty());
    })
    .ok()?;
    Some(copy)
}
