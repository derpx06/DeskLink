//! One notebook per phone, through the real store: what a phone sends stays
//! in its notebook, a note made here goes to the selected phone only, the
//! layout-1 shelf is split once, and an unpaired phone's notebook is kept.

use super::*;
use crate::device_links::desk_features::{test_sent, TEST_OUTBOX_PREFIX, TEST_READY};

fn phone(tag: &str) -> String {
    format!("{TEST_OUTBOX_PREFIX}books-{tag}-{}", uuid::Uuid::new_v4())
}

fn fresh_dir() -> PathBuf {
    std::env::temp_dir().join(format!("desklink-books-{}", uuid::Uuid::new_v4()))
}

/// Phone `from` sends note `id` with `body`.
fn note_from(from: &str, id: &str, body: &str) {
    let note = Note {
        id: id.into(),
        body: body.into(),
        created: 1,
        modified: now_ms(),
        ..Default::default()
    };
    for packet in items_packets(Kind::Notes, vec![serde_json::to_value(note).unwrap()]) {
        on_packet(from, &packet);
    }
}

/// Every note id carried to `device` so far (waits a moment for the desk thread).
fn ids_sent_to(device: &str, wait_for: Option<&str>) -> Vec<String> {
    for _ in 0..100 {
        let ids: Vec<String> = test_sent(device)
            .iter()
            .filter(|packet| packet.packet_type == PACKET_TYPE_NOTES)
            .flat_map(|packet| {
                packet
                    .body
                    .get("items")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default()
            })
            .filter_map(|item| item.get("id")?.as_str().map(str::to_string))
            .collect();
        if wait_for.is_none_or(|id| ids.iter().any(|sent| sent == id)) {
            return ids;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    Vec::new()
}

fn live_ids_in(book: &str) -> Vec<String> {
    select(book);
    notes().into_iter().map(|note| note.id).collect()
}

struct Ready;
impl Ready {
    fn set(devices: &[&String]) -> Self {
        *TEST_READY.lock().unwrap() = devices.iter().map(|d| d.to_string()).collect();
        Ready
    }
}
impl Drop for Ready {
    fn drop(&mut self) {
        TEST_READY.lock().unwrap().clear();
        select(THIS_COMPUTER);
    }
}

#[test]
fn phone_a_s_note_never_reaches_phone_b() {
    let _shelf = tests::ONE_SHELF.lock().unwrap_or_else(|p| p.into_inner());
    install(fresh_dir());
    let (a, b) = (phone("a"), phone("b"));
    let _ready = Ready::set(&[&a, &b]);
    note_from(&a, "from-a", "A's shopping list");
    assert_eq!(live_ids_in(&a), ["from-a"]);
    assert!(live_ids_in(&b).is_empty(), "B's notebook does not have it");
    assert!(live_ids_in(THIS_COMPUTER).is_empty());
    // Not relayed, and not in B's index either.
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert!(ids_sent_to(&b, None).is_empty());
    let index = indexes(&b).concat();
    assert!(
        index.iter().all(
            |packet| !String::from_utf8_lossy(&packet.serialize().unwrap()).contains("from-a")
        ),
        "{index:?}"
    );
}

#[test]
fn a_note_made_here_for_a_reaches_only_a() {
    let _shelf = tests::ONE_SHELF.lock().unwrap_or_else(|p| p.into_inner());
    install(fresh_dir());
    let (a, b) = (phone("a"), phone("b"));
    let _ready = Ready::set(&[&a, &b]);
    select(&a);
    let id = new_note("For the phone A").unwrap();
    assert_eq!(ids_sent_to(&a, Some(&id)), std::slice::from_ref(&id));
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert!(ids_sent_to(&b, None).is_empty());
    assert!(!live_ids_in(&b).contains(&id));
    // A note of "This computer" goes to no phone.
    select(THIS_COMPUTER);
    let here = new_note("Only here").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert!(!ids_sent_to(&a, None).contains(&here));
    assert!(!ids_sent_to(&b, None).contains(&here));
}

#[test]
fn moving_a_note_from_this_computer_sends_it_to_that_phone_only() {
    let _shelf = tests::ONE_SHELF.lock().unwrap_or_else(|p| p.into_inner());
    install(fresh_dir());
    let (a, b) = (phone("a"), phone("b"));
    let _ready = Ready::set(&[&a, &b]);
    select(THIS_COMPUTER);
    let id = new_note("Move me").unwrap();
    move_note(&id, &a).unwrap();
    assert!(live_ids_in(THIS_COMPUTER).is_empty());
    assert_eq!(live_ids_in(&a), std::slice::from_ref(&id));
    assert_eq!(ids_sent_to(&a, Some(&id)), std::slice::from_ref(&id));
    assert!(ids_sent_to(&b, None).is_empty());
}

/// Writes a layout-1 shelf into `dir`, as an older build left it.
fn layout_one_in(dir: &std::path::Path, held_by: &str) {
    std::fs::create_dir_all(dir).unwrap();
    let mut shelf = Shelf::default();
    for id in ["mine", "nobodys"] {
        shelf.notes.insert(
            id.into(),
            Note {
                id: id.into(),
                body: id.into(),
                created: 1,
                modified: now_ms(),
                ..Default::default()
            },
        );
    }
    shelf.record_held("mine", held_by, shelf.notes["mine"].modified);
    let plain = serde_json::to_vec(&shelf).unwrap();
    crate::device_links::vault::seal(dir, &dir.join(FILE), AAD, &plain).unwrap();
}

#[test]
fn the_migration_assigns_known_origins_keeps_the_rest_here_and_runs_once() {
    let _shelf = tests::ONE_SHELF.lock().unwrap_or_else(|p| p.into_inner());
    let dir = fresh_dir();
    let a = phone("a");
    layout_one_in(&dir, &a);
    install(dir.clone());
    assert_eq!(
        live_ids_in(&a),
        ["mine"],
        "origin known: its phone's notebook"
    );
    assert_eq!(
        live_ids_in(THIS_COMPUTER),
        ["nobodys"],
        "unknown: this computer"
    );
    assert!(
        dir.join("shelf.v1.sealed").exists(),
        "layout 1 kept beside it"
    );
    let before = std::fs::read(dir.join("shelf.v1.sealed")).unwrap();
    // Run twice: layout 2 is read as it is, nothing moves, the copy is kept.
    crate::device_links::vault::flush();
    install(dir.clone());
    assert_eq!(live_ids_in(&a), ["mine"]);
    assert_eq!(live_ids_in(THIS_COMPUTER), ["nobodys"]);
    assert_eq!(std::fs::read(dir.join("shelf.v1.sealed")).unwrap(), before);
    select(THIS_COMPUTER);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn an_unpaired_phones_notebook_is_kept_under_its_name() {
    let _shelf = tests::ONE_SHELF.lock().unwrap_or_else(|p| p.into_inner());
    install(fresh_dir());
    let a = phone("a");
    note_from(&a, "kept", "still mine");
    let paired = vec![(a.clone(), "Pad".to_string())];
    assert!(notebooks(&paired).iter().any(|b| b.id == a && b.paired));
    // Unpaired: its marks go, the notebook stays, named, "not paired".
    forget_peer(&a);
    let book = notebooks(&[]).into_iter().find(|b| b.id == a).unwrap();
    assert_eq!(
        (book.name.as_str(), book.paired, book.notes),
        ("Pad", false, 1)
    );
    assert_eq!(live_ids_in(&a), ["kept"]);
    // Only the user's delete removes it.
    delete_notebook(&a);
    assert!(notebooks(&[]).iter().all(|b| b.id != a));
    select(THIS_COMPUTER);
}

#[test]
fn a_reinstalled_phone_takes_over_its_old_notebook() {
    let _shelf = tests::ONE_SHELF.lock().unwrap_or_else(|p| p.into_inner());
    install(fresh_dir());
    let (old, new) = (phone("old"), phone("new"));
    note_from(&old, "carried", "from before the reinstall");
    adopt_notebook(&old, &new);
    assert_eq!(live_ids_in(&new), ["carried"]);
    assert!(notebooks(&[]).iter().all(|b| b.id != old));
    select(THIS_COMPUTER);
}
