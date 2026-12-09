//! One notebook per phone (owner's decision, 2026-12-09): each phone syncs
//! only with its own notebook here, nothing passes from one phone to another,
//! and "This computer" is a notebook that syncs with no phone.
//!
//! Stored layout 2 is [`Books`] in the same sealed file layout 1 kept one
//! [`Shelf`] in. [`load`] reads either; a layout-1 shelf is split once by
//! [`split`] (deterministic, so a start that dies before saving does the same
//! split again), and its file is copied to `shelf.v1.sealed` before layout 2
//! is written over it. Nothing in pairing, ids, certificates or preferences is
//! read or written, and no note is dropped.
//!
//! Sibling edges: `model` (the shelf a notebook is).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::core::notes::model::Shelf;

/// The notebook that syncs with no phone.
pub(crate) const THIS_COMPUTER: &str = "";

/// The stored layout this build writes.
pub(super) const LAYOUT: u32 = 2;

/// Every notebook, by the phone's device id ([`THIS_COMPUTER`] for none).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Books {
    /// The stored layout: [`LAYOUT`]. Required, so a layout-1 shelf never
    /// reads as this.
    pub notebooks: u32,
    pub books: BTreeMap<String, Shelf>,
    /// The phones' names as last seen paired, so the notebook of a phone that
    /// was unpaired keeps its name.
    #[serde(default)]
    pub names: BTreeMap<String, String>,
}

impl Default for Books {
    fn default() -> Self {
        Self {
            notebooks: LAYOUT,
            books: BTreeMap::new(),
            names: BTreeMap::new(),
        }
    }
}

/// What the file holds: layout 2, or layout 1 (one shelf for every phone).
#[derive(Deserialize)]
#[serde(untagged)]
enum Stored {
    Books(Books),
    Shelf(Shelf),
}

/// The notebooks in `path`, and whether they were just split from layout 1
/// (to be saved at once). A missing file is no notebooks.
pub(super) fn load(dir: &Path, path: &Path, aad: &[u8]) -> (Books, bool) {
    match crate::device_links::vault::open_or_quarantine::<Option<Stored>>(dir, path, aad) {
        Some(Stored::Books(books)) => (books, false),
        Some(Stored::Shelf(shelf)) => (split(shelf), true),
        None => (Books::default(), false),
    }
}

/// Writes `books` over a layout-1 `path` now, after copying that file to
/// `shelf.v1.sealed` (kept, never deleted; not overwritten by a second run).
/// A failure leaves layout 1 in place: the next start splits it again.
pub(super) fn save_migrated(dir: &Path, path: &Path, aad: &[u8], books: &Books) {
    let backup = path.with_extension("v1.sealed");
    if !backup.exists() && std::fs::copy(path, &backup).is_err() {
        eprintln!("[Notes] Could not keep a copy of the notes before splitting them per phone; not split on disk yet");
        return;
    }
    let saved = serde_json::to_vec(books)
        .map_err(|error| error.to_string())
        .and_then(|plain| crate::device_links::vault::seal(dir, path, aad, &plain));
    if let Err(error) = saved {
        eprintln!("[Notes] Could not save the notes per phone: {error}");
    }
}

/// Layout 1 -> 2. A note goes to the notebook of every phone known to hold it
/// (it sent it, listed it, acknowledged it, or was sent it) with that phone's
/// marks, so no phone is sent anything it does not already have; a note no
/// phone is known to hold goes to "This computer". The shelf records no
/// author, so the holders are the only origin there is. Snippets carry no
/// per-phone marks: they go to "This computer", and each phone sends its own
/// back to its notebook on its next sync.
pub(super) fn split(shelf: Shelf) -> Books {
    let Shelf {
        snippets,
        notes,
        synced,
        held,
        sent,
        ..
    } = shelf;
    let mut books = Books::default();
    books
        .books
        .entry(THIS_COMPUTER.to_string())
        .or_default()
        .snippets = snippets;
    for (id, note) in notes {
        let holders: BTreeSet<&String> = held
            .get(&id)
            .into_iter()
            .chain(sent.get(&id))
            .flat_map(BTreeMap::keys)
            .filter(|phone| !phone.is_empty())
            .collect();
        if holders.is_empty() {
            books
                .books
                .entry(THIS_COMPUTER.to_string())
                .or_default()
                .notes
                .insert(id, note);
            continue;
        }
        for phone in holders {
            let book = books.books.entry(phone.clone()).or_default();
            book.notes.insert(id.clone(), note.clone());
            if let Some(version) = held.get(&id).and_then(|peers| peers.get(phone)) {
                book.record_held(&id, phone, *version);
            }
            if let Some(version) = sent.get(&id).and_then(|peers| peers.get(phone)) {
                book.record_sent(&id, phone, *version);
            }
            if let Some(version) = synced.get(&id) {
                book.synced.insert(id.clone(), *version);
            }
        }
    }
    books
}

/// A notebook as the window lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Notebook {
    /// The phone's device id; [`THIS_COMPUTER`] for this computer's.
    pub id: String,
    pub name: String,
    /// The phone is paired now (always true for this computer's).
    pub paired: bool,
    /// Live notes (not deleted; the trash counts).
    pub notes: usize,
}

/// The notebooks to offer: one per paired phone (in `paired`'s order, even
/// with no notes yet), then "This computer", then each unpaired phone's that
/// still holds a note or a snippet (kept until the user deletes it).
pub(super) fn listing(books: &Books, paired: &[(String, String)]) -> Vec<Notebook> {
    let live = |id: &str| {
        books.books.get(id).map_or(0, |shelf| {
            shelf.notes.values().filter(|n| !n.deleted).count()
        })
    };
    let keeps_something = |shelf: &Shelf| {
        shelf.notes.values().any(|n| !n.deleted) || shelf.snippets.values().any(|s| !s.deleted)
    };
    let mut list: Vec<Notebook> = paired
        .iter()
        .filter(|(id, _)| id != THIS_COMPUTER)
        .map(|(id, name)| Notebook {
            id: id.clone(),
            name: name.clone(),
            paired: true,
            notes: live(id),
        })
        .collect();
    list.push(Notebook {
        id: THIS_COMPUTER.to_string(),
        name: "This computer".to_string(),
        paired: true,
        notes: live(THIS_COMPUTER),
    });
    for (id, shelf) in &books.books {
        if id == THIS_COMPUTER
            || paired.iter().any(|(known, _)| known == id)
            || !keeps_something(shelf)
        {
            continue;
        }
        list.push(Notebook {
            id: id.clone(),
            name: books
                .names
                .get(id)
                .cloned()
                .unwrap_or_else(|| "A device".to_string()),
            paired: false,
            notes: live(id),
        });
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::notes::model::Note;

    fn note(id: &str) -> Note {
        Note {
            id: id.into(),
            body: id.into(),
            created: 1,
            modified: 5,
            ..Default::default()
        }
    }

    /// Layout 1: "a" held by phone A only, "b" by A and B, "c" by none,
    /// "s" a snippet.
    fn layout_one() -> Shelf {
        let mut shelf = Shelf::default();
        for id in ["a", "b", "c"] {
            shelf.notes.insert(id.into(), note(id));
        }
        shelf.record_held("a", "A", 5);
        shelf.record_held("b", "A", 5);
        shelf.record_sent("b", "B", 5);
        shelf.synced.insert("a".into(), 5);
        shelf.snippets.insert(
            "s".into(),
            crate::core::notes::model::Snippet {
                id: "s".into(),
                text: "t".into(),
                title: String::new(),
                modified: 1,
                deleted: false,
            },
        );
        shelf
    }

    fn ids(books: &Books, book: &str) -> Vec<String> {
        books.books[book].notes.keys().cloned().collect()
    }

    #[test]
    fn a_note_goes_to_the_phones_that_hold_it_and_the_rest_to_this_computer() {
        let books = split(layout_one());
        assert_eq!(books.notebooks, LAYOUT);
        assert_eq!(ids(&books, "A"), ["a", "b"]);
        assert_eq!(
            ids(&books, "B"),
            ["b"],
            "B is given nothing it did not hold"
        );
        assert_eq!(ids(&books, THIS_COMPUTER), ["c"]);
        // Each notebook keeps only its own phone's marks.
        assert_eq!(books.books["A"].held["a"].keys().collect::<Vec<_>>(), ["A"]);
        assert_eq!(books.books["B"].sent["b"].keys().collect::<Vec<_>>(), ["B"]);
        assert!(!books.books["B"].held.contains_key("b"));
        assert_eq!(books.books["A"].synced.get("a"), Some(&5));
        assert_eq!(books.books[THIS_COMPUTER].snippets.len(), 1);
        assert!(books.books["A"].snippets.is_empty());
        // No note was dropped.
        let all: BTreeSet<String> = books
            .books
            .values()
            .flat_map(|shelf| shelf.notes.keys().cloned())
            .collect();
        assert_eq!(all.len(), 3);
    }

    #[test]
    fn the_split_is_the_same_every_time() {
        let once = serde_json::to_string(&split(layout_one())).unwrap();
        let twice = serde_json::to_string(&split(layout_one())).unwrap();
        assert_eq!(once, twice);
    }

    #[test]
    fn layout_two_never_reads_as_layout_one_and_back() {
        let books = split(layout_one());
        let text = serde_json::to_string(&books).unwrap();
        assert!(matches!(
            serde_json::from_str::<Stored>(&text).unwrap(),
            Stored::Books(_)
        ));
        let old = serde_json::to_string(&layout_one()).unwrap();
        assert!(matches!(
            serde_json::from_str::<Stored>(&old).unwrap(),
            Stored::Shelf(_)
        ));
    }

    #[test]
    fn an_unpaired_phones_notebook_is_listed_as_not_paired_until_deleted() {
        let mut books = split(layout_one());
        books.names.insert("B".into(), "Pad".into());
        let list = listing(&books, &[("A".into(), "realme".into())]);
        let names: Vec<(&str, bool)> = list.iter().map(|b| (b.name.as_str(), b.paired)).collect();
        assert_eq!(
            names,
            [("realme", true), ("This computer", true), ("Pad", false)]
        );
        books.books.remove("B");
        assert_eq!(listing(&books, &[("A".into(), "realme".into())]).len(), 2);
    }
}
