//! Attachments: the session state machine against a fake phone, the ops'
//! shapes from `notes_att.json`, limits, GC, the note-level add and remove
//! on the real shelf, and the capability gate.

use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use super::att::{self, Refusal};
use super::att_store::tests::Scratch;
use super::att_store::BlobStore;
use super::att_sync::{self, Env, Progress, Session, Verdict, Want};
use super::tests::ONE_SHELF;
use super::*;

fn hash_of(bytes: &[u8]) -> String {
    openssl::sha::sha256(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A session wired to a fake phone: what it said, what it started to send,
/// its status lines, a clock and the notes' wants.
struct Fake {
    session: Session,
    sent: Arc<Mutex<Vec<NetworkPacket>>>,
    sends: Arc<Mutex<Vec<String>>>,
    status: Arc<Mutex<std::collections::HashMap<String, Progress>>>,
    clock: Arc<Mutex<i64>>,
    wants: Arc<Mutex<Vec<Want>>>,
    store: Arc<BlobStore>,
    dir: Scratch,
}

fn fake() -> Fake {
    let dir = Scratch::new();
    let store = Arc::new(BlobStore::open(dir.path().join("att"), [3u8; 32]));
    let sent = Arc::new(Mutex::new(Vec::new()));
    let sends = Arc::new(Mutex::new(Vec::new()));
    let status = Arc::new(Mutex::new(std::collections::HashMap::new()));
    let clock = Arc::new(Mutex::new(1_000_000i64));
    let wants = Arc::new(Mutex::new(Vec::new()));
    let session = Session::new(Env {
        store: Arc::clone(&store),
        wants: {
            let wants = Arc::clone(&wants);
            Box::new(move || wants.lock().unwrap().clone())
        },
        out: {
            let sent = Arc::clone(&sent);
            Box::new(move |packet| sent.lock().unwrap().push(packet))
        },
        start_send: {
            let sends = Arc::clone(&sends);
            Box::new(move |hash, _| sends.lock().unwrap().push(hash.to_string()))
        },
        now: {
            let clock = Arc::clone(&clock);
            Box::new(move || *clock.lock().unwrap())
        },
        cap: Box::new(|| 1000),
        status: {
            let status = Arc::clone(&status);
            Box::new(move |hash, progress| {
                let mut map = status.lock().unwrap();
                match progress {
                    Some(progress) => map.insert(hash.to_string(), progress),
                    None => map.remove(hash),
                };
            })
        },
    });
    Fake {
        session,
        sent,
        sends,
        status,
        clock,
        wants,
        store,
        dir,
    }
}

impl Fake {
    fn want(&self, bytes: &[u8], mime: &str) -> String {
        let hash = hash_of(bytes);
        self.wants.lock().unwrap().push(Want {
            hash: hash.clone(),
            size: bytes.len() as u64,
            mime: mime.to_string(),
        });
        hash
    }

    fn take_sent(&self) -> Vec<NetworkPacket> {
        std::mem::take(&mut *self.sent.lock().unwrap())
    }

    /// The hashes of every `attneed` since the last call, in order.
    fn needs(&self) -> Vec<String> {
        self.take_sent()
            .iter()
            .filter(|packet| packet.get_str("op") == Some("attneed"))
            .flat_map(|packet| att_sync::hashes_of(packet).unwrap())
            .collect()
    }

    fn arrive(&mut self, hash: &str, size: u64, content: &[u8]) -> bool {
        let partial = self.dir.path().join(format!("{hash}.part"));
        std::fs::write(&partial, content).unwrap();
        let held = self.session.received(hash, size, &partial);
        assert!(!partial.exists(), "the partial file is always deleted");
        held
    }

    fn advance(&self, ms: i64) {
        *self.clock.lock().unwrap() += ms;
    }
}

#[test]
fn a_photo_attached_on_the_phone_arrives() {
    let mut f = fake();
    let bytes = b"a photo".to_vec();
    let hash = f.want(&bytes, "image/jpeg");
    f.session.scan();
    let packets = f.take_sent();
    assert_eq!(packets.len(), 1);
    assert_eq!(packets[0].get_str("op"), Some("attneed"));
    assert_eq!(att_sync::hashes_of(&packets[0]), Some(vec![hash.clone()]));
    assert_eq!(
        f.status.lock().unwrap().get(&hash),
        Some(&Progress::Waiting)
    );
    // The offer of what was asked for, at the manifest's size, is taken.
    assert_eq!(
        f.session.accepts(&hash, bytes.len() as u64),
        Verdict::Accept
    );
    assert!(f.arrive(&hash, bytes.len() as u64, &bytes));
    assert_eq!(f.store.size(&hash), Some(bytes.len() as u64));
    let after = f.take_sent();
    assert!(
        after.iter().any(|p| p.get_str("op") == Some("attack")
            && att_sync::hashes_of(p) == Some(vec![hash.clone()])),
        "attack"
    );
    assert!(f.status.lock().unwrap().is_empty(), "no status once held");
    // Held already: no second ask, and a new offer is refused.
    f.session.scan();
    assert!(f.needs().is_empty());
    assert_eq!(
        f.session.accepts(&hash, bytes.len() as u64),
        Verdict::Refused
    );
}

#[test]
fn only_what_was_asked_for_at_its_size_is_taken() {
    let mut f = fake();
    let hash = f.want(b"abc", "image/png");
    f.session.scan();
    assert_eq!(f.session.accepts(&hash, 4), Verdict::Refused, "wrong size");
    assert_eq!(
        f.session.accepts(&"9".repeat(64), 3),
        Verdict::Refused,
        "never asked"
    );
    // A file nobody wants is deleted and not stored.
    assert!(!f.arrive(&"9".repeat(64), 3, b"xyz"));
    assert!(f.store.list().is_empty());
}

#[test]
fn a_hash_mismatch_is_rejected_and_asked_again_three_times_then_parked() {
    let mut f = fake();
    let hash = f.want(b"the real bytes", "image/jpeg");
    f.session.scan();
    assert_eq!(f.needs().len(), 1);
    for attempt in 1..=3 {
        assert!(!f.arrive(&hash, 14, b"other bytes!!"), "try {attempt}");
        assert!(f.store.list().is_empty(), "nothing stored");
        let asked = f.needs();
        if attempt < 3 {
            assert_eq!(asked, vec![hash.clone()], "asked again after try {attempt}");
        } else {
            assert!(asked.is_empty(), "parked after three");
        }
    }
    assert_eq!(f.session.failed(), [hash.clone()].into_iter().collect());
    assert_eq!(f.status.lock().unwrap().get(&hash), Some(&Progress::Failed));
    // Not by a re-scan, but by Retry.
    f.session.scan();
    assert!(f.needs().is_empty());
    f.session.retry();
    assert_eq!(f.needs(), vec![hash.clone()]);
    assert!(f.arrive(&hash, 14, b"the real bytes"));
}

#[test]
fn a_size_that_differs_from_the_manifests_is_a_bad_copy_too() {
    let mut f = fake();
    let hash = f.want(b"12345", "application/pdf");
    f.session.scan();
    f.take_sent();
    // The right content hash cannot have another size, but a partial that is
    // cut short fails the hash: it is not stored.
    assert!(!f.arrive(&hash, 5, b"1234"));
    assert!(f.store.list().is_empty());
}

#[test]
fn a_cut_transfer_is_asked_for_again_later_without_a_try_counted() {
    let mut f = fake();
    let hash = f.want(b"cut me", "image/png");
    f.session.scan();
    f.take_sent();
    f.session.receive_ended(&hash);
    assert_eq!(
        f.status.lock().unwrap().get(&hash),
        Some(&Progress::Waiting)
    );
    f.session.scan();
    assert!(f.needs().is_empty(), "not at once");
    assert!(f.session.next_due().is_some());
    f.advance(att_sync::RECEIVE_RETRY_MS + 1);
    f.session.scan();
    assert_eq!(f.needs(), vec![hash.clone()]);
    // A cut link forgets everything outstanding; the next connection starts clean.
    f.session.closed();
    assert!(f.status.lock().unwrap().is_empty());
}

#[test]
fn images_are_asked_for_first_then_audio_files_video_smaller_first() {
    let mut f = fake();
    let video = f.want(&[1u8; 10], "video/mp4");
    let file_big = f.want(&[2u8; 30], "application/pdf");
    let file_small = f.want(&[3u8; 5], "text/plain");
    let audio = f.want(&[4u8; 7], "audio/mp4");
    let image_big = f.want(&[5u8; 40], "image/png");
    let image_small = f.want(&[6u8; 2], "image/jpeg");
    f.session.scan();
    assert_eq!(
        f.needs(),
        vec![image_small, image_big, audio, file_small, file_big, video]
    );
}

#[test]
fn what_is_over_a_limit_or_the_store_is_not_asked_for_and_says_failed() {
    let mut f = fake();
    // A manifest that claims a 10 MiB + 1 picture: refused before any ask.
    let big = Want {
        hash: "a".repeat(64),
        size: (10 << 20) + 1,
        mime: "image/jpeg".into(),
    };
    f.wants.lock().unwrap().push(big.clone());
    f.session.scan();
    assert!(f.needs().is_empty());
    assert_eq!(
        f.status.lock().unwrap().get(&big.hash),
        Some(&Progress::Failed)
    );
}

#[test]
fn the_phone_answering_gone_full_or_toolarge() {
    let mut f = fake();
    let gone = f.want(b"gone", "image/png");
    let full = f.want(b"full", "image/png");
    let large = f.want(b"large", "image/png");
    f.session.scan();
    assert_eq!(f.needs().len(), 3);
    f.session.on_packet(&att_sync::none_packet(&gone, "gone"));
    f.session.on_packet(&att_sync::none_packet(&full, "full"));
    f.session
        .on_packet(&att_sync::none_packet(&large, "toolarge"));
    f.session.scan();
    assert!(f.needs().is_empty(), "nothing is asked again at once");
    assert_eq!(f.session.failed(), [large.clone()].into_iter().collect());
    // `full` is asked again after 60 s; `gone` only when the note's mh moves.
    f.advance(att_sync::FULL_BACKOFF_MS + 1);
    f.session.scan();
    assert_eq!(f.needs(), vec![full.clone()]);
    f.session.peer_note_changed();
    f.session.scan();
    assert_eq!(f.needs(), vec![gone.clone()]);
    // `toolarge` is never asked again (until Retry).
    f.session.peer_note_changed();
    f.advance(10 * att_sync::FULL_BACKOFF_MS);
    f.session.scan();
    assert!(!f.needs().contains(&large));
    // An answer for something never asked is ignored.
    f.session
        .on_packet(&att_sync::none_packet(&"c".repeat(64), "toolarge"));
    assert_eq!(f.session.failed().len(), 1);
}

#[test]
fn at_most_a_hundred_are_outstanding() {
    let mut f = fake();
    for i in 0..130u32 {
        f.want(&i.to_be_bytes(), "image/png");
    }
    f.session.scan();
    assert_eq!(f.needs().len(), att_sync::MAX_ITEMS);
    f.session.scan();
    assert!(f.needs().is_empty(), "the rest wait for room");
}

#[test]
fn the_store_quota_refuses_an_offer_and_an_ask_and_warns_at_eighty_percent() {
    let mut f = fake();
    // The fake store's cap is 1000 bytes.
    let held = hold(&f, &[1u8; 790]);
    assert!(f.store.has(&held));
    let small = f.want(&[2u8; 10], "image/png");
    f.session.scan();
    assert_eq!(
        f.needs(),
        vec![small.clone()],
        "800 of 1000 is a warning, not a refusal"
    );
    assert_eq!(f.session.accepts(&small, 10), Verdict::Accept);
    // Another that would pass the cap is not asked for, and says failed.
    let over = f.want(&[3u8; 300], "image/png");
    f.session.scan();
    assert!(f.needs().is_empty());
    assert_eq!(f.status.lock().unwrap().get(&over), Some(&Progress::Failed));
    // An offer arriving when the store has filled meanwhile is answered storage-full.
    hold(&f, &[4u8; 201]);
    assert_eq!(f.session.accepts(&small, 10), Verdict::Full);
    // And a file that arrives anyway is not stored past the cap.
    assert!(!f.arrive(&small, 10, &[2u8; 10]));
    assert_eq!(f.store.used(), 991);
    assert_eq!(
        super::meta::store_verdict(super::meta::STORE_CAP_BYTES, 1),
        super::meta::StoreVerdict::Refuse
    );
}

// ── Serving ────────────────────────────────────────────────────────────────

fn hold(f: &Fake, bytes: &[u8]) -> String {
    f.store
        .put(&mut &bytes[..], u64::MAX, None, u64::MAX)
        .unwrap()
}

fn need(hashes: &[String]) -> NetworkPacket {
    att_sync::need_packet(hashes)
}

#[test]
fn a_request_for_what_we_hold_starts_two_at_a_time_in_the_listed_order() {
    let mut f = fake();
    let hashes: Vec<String> = (0..4u8).map(|i| hold(&f, &[i; 20])).collect();
    f.session.on_packet(&need(&hashes));
    assert_eq!(
        *f.sends.lock().unwrap(),
        hashes[..2].to_vec(),
        "two at once"
    );
    // A finished one lets the next start; an ack ends one too.
    f.session.send_ended(&hashes[0]);
    assert_eq!(f.sends.lock().unwrap().len(), 3);
    f.session
        .on_packet(&att_sync::ack_packet(&[hashes[1].clone()]));
    assert_eq!(*f.sends.lock().unwrap(), hashes.clone());
    assert!(f.take_sent().is_empty(), "no answer packet is needed");
}

#[test]
fn a_request_for_what_we_lack_or_cannot_send_is_answered() {
    let mut f = fake();
    let missing = "d".repeat(64);
    f.session.on_packet(&need(std::slice::from_ref(&missing)));
    let packets = f.take_sent();
    assert_eq!(
        att_sync::none_of(&packets[0]),
        Some((missing, "gone".into()))
    );
    assert!(f.sends.lock().unwrap().is_empty());
}

#[test]
fn a_request_while_it_is_being_sent_restarts_that_send() {
    let mut f = fake();
    let hash = hold(&f, b"again");
    f.session.on_packet(&need(std::slice::from_ref(&hash)));
    f.session.on_packet(&need(std::slice::from_ref(&hash)));
    assert_eq!(
        f.sends.lock().unwrap().len(),
        2,
        "sent again, not forgotten"
    );
    assert_eq!(f.session.sending(), vec![hash]);
}

#[test]
fn a_send_nothing_ended_is_let_go_after_a_while() {
    let mut f = fake();
    let a = hold(&f, b"a");
    let b = hold(&f, b"b");
    let c = hold(&f, b"c");
    f.session
        .on_packet(&need(&[a.clone(), b.clone(), c.clone()]));
    assert_eq!(f.sends.lock().unwrap().len(), 2);
    f.advance(att_sync::SEND_STALE_MS + 1);
    f.session.on_packet(&need(&[hold(&f, b"d")]));
    assert!(
        f.sends.lock().unwrap().len() >= 3,
        "the stale ones made room"
    );
}

#[test]
fn malformed_ops_do_nothing() {
    let mut f = fake();
    let hash = hold(&f, b"x");
    let mut too_many = NetworkPacket::new(PACKET_TYPE_NOTES);
    too_many.set("op", "attneed");
    too_many.set("items", vec![hash.clone(); 101]);
    f.session.on_packet(&too_many);
    let mut bad = NetworkPacket::new(PACKET_TYPE_NOTES);
    bad.set("op", "attneed");
    bad.set("items", vec![hash.clone(), "ZZ".to_string()]);
    f.session.on_packet(&bad);
    assert!(f.sends.lock().unwrap().is_empty());
    assert!(f.take_sent().is_empty());
}

#[test]
fn the_ops_are_the_fixtures() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../../testdata/notes_att.json")).unwrap();
    for op in fixture["ops"].as_array().unwrap() {
        assert_eq!(
            att_sync::op_is_valid(&op["packet"]),
            op["valid"].as_bool().unwrap(),
            "{}",
            op["name"]
        );
    }
    // The packets this side builds are valid against the same rules.
    let h = "0".repeat(63) + "7";
    let ours = [
        att_sync::need_packet(std::slice::from_ref(&h)),
        att_sync::ack_packet(std::slice::from_ref(&h)),
        att_sync::none_packet(&h, "gone"),
        att_sync::none_packet(&h, "full"),
        att_sync::none_packet(&h, "toolarge"),
    ];
    for packet in ours {
        let mut body = serde_json::Map::new();
        body.insert("type".into(), json!(packet.packet_type));
        body.extend(packet.body.clone());
        assert!(att_sync::op_is_valid(&Value::Object(body)));
        assert!(att_sync::is_att_op(&packet));
    }
    // The shape is the fixture's: type desklink.notes, op, items / h, reason.
    let need = att_sync::need_packet(std::slice::from_ref(&h));
    assert_eq!(need.packet_type, "desklink.notes");
    assert_eq!(need.body["items"], json!([h]));
}

// ── GC ─────────────────────────────────────────────────────────────────────

#[test]
fn a_blob_goes_seven_days_after_its_last_reference() {
    let day = 24 * 3600 * 1000;
    let a = "a".repeat(64);
    let b = "b".repeat(64);
    let referenced: std::collections::HashSet<String> = [a.clone()].into_iter().collect();
    let held = [a.clone(), b.clone()];
    let none = std::collections::BTreeMap::new();
    let busy = std::collections::HashSet::new();
    // First sweep stamps the orphan; nothing goes.
    let plan = att::gc_plan(&referenced, &held, &none, &busy, 1_000, false);
    assert!(plan.delete.is_empty());
    assert_eq!(plan.orphaned_at.get(&b), Some(&1_000));
    // Six days later: still there, and it keeps its first stamp.
    let plan = att::gc_plan(
        &referenced,
        &held,
        &plan.orphaned_at,
        &busy,
        1_000 + 6 * day,
        false,
    );
    assert!(plan.delete.is_empty());
    assert_eq!(plan.orphaned_at.get(&b), Some(&1_000));
    // Seven days: it goes (never the referenced one), unless a transfer uses it.
    let stamped = plan.orphaned_at.clone();
    let busy_b: std::collections::HashSet<String> = [b.clone()].into_iter().collect();
    let held_up = att::gc_plan(
        &referenced,
        &held,
        &stamped,
        &busy_b,
        1_000 + 7 * day,
        false,
    );
    assert!(held_up.delete.is_empty());
    let plan = att::gc_plan(&referenced, &held, &stamped, &busy, 1_000 + 7 * day, false);
    assert_eq!(plan.delete, vec![b.clone()]);
    // A reference that came back clears the record.
    let back: std::collections::HashSet<String> = [a.clone(), b.clone()].into_iter().collect();
    let plan = att::gc_plan(&back, &held, &stamped, &busy, 1_000 + 7 * day, false);
    assert!(plan.delete.is_empty() && plan.orphaned_at.is_empty());
    // "Free space" deletes at once.
    let plan = att::gc_plan(&referenced, &held, &none, &busy, 5, true);
    assert_eq!(plan.delete, vec![b]);
    assert_eq!(att::GC_GRACE_MS, 7 * day);
}

// ── On a note (the real shelf) ─────────────────────────────────────────────

fn install_fresh() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("desklink-attnotes-{}", uuid::Uuid::new_v4()));
    install(dir.clone());
    super::att_hub::reset_for_test();
    dir
}

/// A big file is still being read when another notebook is chosen.
#[test]
fn a_file_goes_to_its_note_whichever_notebook_is_shown() {
    let _shelf = ONE_SHELF.lock().unwrap_or_else(|p| p.into_inner());
    let dir = install_fresh();
    let id = new_note("Trip").unwrap();
    select("another-phone");
    let bytes = vec![7u8; 3000];
    let added = att::add(&id, "a.pdf", "application/pdf", Some(3000), &mut &bytes[..]).unwrap();
    select(THIS_COMPUTER);
    assert!(att::is_live(
        note(&id).unwrap().meta.as_ref().unwrap(),
        &added.hash
    ));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn attaching_lists_the_entry_stores_the_blob_and_removing_keeps_it_for_the_grace() {
    let _shelf = ONE_SHELF.lock().unwrap_or_else(|p| p.into_inner());
    let dir = install_fresh();
    let id = new_note("Trip").unwrap();
    let bytes = vec![9u8; 3000];
    let added = att::add(
        &id,
        "dir/holiday.jpg",
        "image/jpeg",
        Some(3000),
        &mut &bytes[..],
    )
    .unwrap();
    assert_eq!(added.hash, hash_of(&bytes));
    assert!(added.image && !added.warn);
    assert_eq!(added.name, "holiday.jpg", "no path in the name");
    let stored = note(&id).unwrap();
    let meta = stored.meta.as_ref().unwrap();
    assert_eq!(
        meta.att[&added.hash],
        json!({"m": "image/jpeg", "n": "holiday.jpg", "s": 3000})
    );
    assert!(att::is_live(meta, &added.hash));
    assert_eq!(att::live_entries(stored.meta.as_ref()).len(), 1);
    let blobs = super::att_hub::blobs().unwrap();
    assert_eq!(blobs.size(&added.hash), Some(3000));
    // The line the editor writes parses back to the same hash.
    let line = att::format_ref(&att::AttRef {
        image: true,
        name: added.name.clone(),
        hash: added.hash.clone(),
    });
    assert_eq!(att::refs_of(&line), vec![added.hash.clone()]);
    // Removal is the `rm_` field; the entry stays on the wire and the blob stays.
    assert!(att::remove(&id, &added.hash));
    let stored = note(&id).unwrap();
    let meta = stored.meta.as_ref().unwrap();
    assert!(meta.att.contains_key(&added.hash));
    assert_eq!(meta.f[&att::removal_field(&added.hash)].0, json!(1));
    assert!(!att::is_live(meta, &added.hash));
    assert!(blobs.has(&added.hash), "kept for the 7-day grace");
    assert!(!att::remove(&id, &added.hash), "already removed");
    // Added again: the same entry comes back with a later stamp.
    let ts = meta.f[&att::removal_field(&added.hash)].1;
    att::add(&id, "holiday.jpg", "image/jpeg", None, &mut &bytes[..]).unwrap();
    let again = note(&id).unwrap();
    let back = again.meta.as_ref().unwrap();
    assert_eq!(back.f[&att::removal_field(&added.hash)].0, json!(0));
    assert!(back.f[&att::removal_field(&added.hash)].1 > ts);
    assert!(att::is_live(back, &added.hash));
    // GC: referenced now, so a sweep a week on frees nothing; unreferenced and
    // a week old it goes, and not a day sooner.
    let week = att::GC_GRACE_MS;
    assert_eq!(super::att_hub::sweep(now_ms() + week + 1, false), 0);
    att::remove(&id, &added.hash);
    let at = now_ms();
    assert_eq!(super::att_hub::sweep(at, false), 0, "stamped, kept");
    assert_eq!(super::att_hub::sweep(at + week - 1000, false), 0);
    assert!(blobs.has(&added.hash));
    assert_eq!(super::att_hub::sweep(at + week + 1000, false), 1);
    assert!(!blobs.has(&added.hash));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_limits_refuse_out_loud() {
    let _shelf = ONE_SHELF.lock().unwrap_or_else(|p| p.into_inner());
    let dir = install_fresh();
    let id = new_note("Limits").unwrap();
    let image_over = att::add(
        &id,
        "a.png",
        "image/png",
        Some((10 << 20) + 1),
        &mut std::io::empty(),
    );
    assert_eq!(
        image_over,
        Err(Refusal::TooLarge {
            image: true,
            video: false
        })
    );
    assert!(image_over.unwrap_err().words().contains("10 MB"));
    let video_over = att::add(
        &id,
        "a.mp4",
        "video/mp4",
        Some((50 << 20) + 1),
        &mut std::io::empty(),
    );
    assert!(video_over.unwrap_err().words().contains("50 MB"));
    let file_over = att::add(
        &id,
        "a.zip",
        "application/zip",
        Some((50 << 20) + 1),
        &mut std::io::empty(),
    );
    assert!(file_over.unwrap_err().words().contains("files"));
    // A size that is not told is still caught while it streams.
    let mut endless = std::io::repeat(7u8);
    assert_eq!(
        att::add(&id, "a.png", "image/png", None, &mut endless),
        Err(Refusal::TooLarge {
            image: true,
            video: false
        })
    );
    assert!(
        super::att_hub::blobs().unwrap().list().is_empty(),
        "nothing left behind"
    );
    // Exactly at the caps is accepted by the shared verdicts.
    assert!(super::meta::within_kind_limits("image/png", 10 << 20, None));
    assert!(!super::meta::within_kind_limits(
        "image/png",
        (10 << 20) + 1,
        None
    ));
    // Twenty live attachments, not twenty-one.
    for i in 0..20u32 {
        att::add(
            &id,
            &format!("{i}.bin"),
            "application/octet-stream",
            None,
            &mut &i.to_be_bytes()[..],
        )
        .unwrap();
    }
    let twenty_first = att::add(
        &id,
        "x.bin",
        "application/octet-stream",
        None,
        &mut &b"one more"[..],
    );
    assert_eq!(twenty_first, Err(Refusal::NoteFull));
    assert_eq!(
        att::live_entries(note(&id).unwrap().meta.as_ref()).len(),
        20
    );
    assert!(
        !super::att_hub::blobs().unwrap().has(&hash_of(b"one more")),
        "the refused blob is not kept"
    );
    // 300 MiB per note, by the shared rule.
    assert!(att::with_live(
        None,
        &"1".repeat(64),
        &json!({"s": 300i64 << 20, "n": "a", "m": ""}),
        1
    )
    .is_some());
    assert!(att::with_live(
        None,
        &"1".repeat(64),
        &json!({"s": (300i64 << 20) + 1, "n": "a", "m": ""}),
        1
    )
    .is_none());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_body_edit_decides_what_is_removed_and_what_comes_back() {
    let (a, b) = ("a".repeat(64), "b".repeat(64));
    let line = |hash: &str| format!("![x](desklink-attachment:{hash})");
    let old = format!("text\n{}\n{}", line(&a), line(&b));
    let new = format!("text\n{}\nmore", line(&a));
    assert_eq!(att::body_changes(&old, &new), (vec![b.clone()], vec![]));
    assert_eq!(att::body_changes(&new, &old), (vec![], vec![b.clone()]));
    // A reference inside a longer line is not a block: it holds nothing.
    assert!(att::refs_of(&format!("see {}", line(&a))).is_empty());
    // Tombstone and revive on a bare note.
    let mut n = Note {
        id: "n".into(),
        meta: Some(
            Meta::parse(&json!({"v": 1, "att": {a.clone(): {"m": "image/png", "n": "a", "s": 1}}}))
                .unwrap(),
        ),
        ..Default::default()
    };
    assert!(att::tombstone_in(&mut n, &[a.clone(), b.clone()], 50));
    assert!(!att::is_live(n.meta.as_ref().unwrap(), &a));
    assert!(
        !att::tombstone_in(&mut n, std::slice::from_ref(&a), 60),
        "already removed"
    );
    assert!(att::revive_in(&mut n, &[a.clone(), b.clone()], 70));
    assert!(att::is_live(n.meta.as_ref().unwrap(), &a));
    assert_eq!(
        n.meta.as_ref().unwrap().f[&att::removal_field(&a)],
        (json!(0), 70)
    );
}

#[test]
fn names_and_mime_types_are_cleaned_and_guessed() {
    assert_eq!(att::clean_name("/tmp/a/b.png"), "b.png");
    assert_eq!(
        att::clean_name("photo\u{202E}gnp.exe"),
        "photognp.exe",
        "nothing turns a name's ending around"
    );
    assert_eq!(att::clean_name("C:\\x\\y.txt"), "y.txt");
    assert_eq!(att::clean_name("  \n"), "file");
    let long = format!("{}.pdf", "n".repeat(120));
    let cleaned = att::clean_name(&long);
    assert_eq!(cleaned.chars().count(), 80);
    assert!(cleaned.ends_with(".pdf"));
    assert_eq!(att::guess_mime("a.JPG"), "image/jpeg");
    assert_eq!(att::guess_mime("a.mp4"), "video/mp4");
    assert_eq!(att::guess_mime("noext"), "application/octet-stream");
    assert!(att::is_image("image/webp") && !att::is_image("video/mp4"));
}

// ── The capability gate ────────────────────────────────────────────────────

fn peer_with(id: &str, att: bool) {
    let mut list = vec![
        super::meta::CAPABILITY.to_string(),
        PACKET_TYPE_NOTES.to_string(),
    ];
    if att {
        list.push(crate::device_links::packet::PACKET_TYPE_NOTES_ATT_V1.to_string());
    }
    crate::device_links::features::record_peer_profile(id, &list, &list);
}

#[test]
fn an_old_peer_gets_no_att_packets_and_its_att_ops_are_ignored() {
    let _shelf = ONE_SHELF.lock().unwrap_or_else(|p| p.into_inner());
    let dir = install_fresh();
    let old = format!(
        "{}att-old",
        crate::device_links::desk_features::TEST_OUTBOX_PREFIX
    );
    peer_with(&old, false);
    let id = new_note("with a file").unwrap();
    att::add(&id, "a.png", "image/png", None, &mut &b"png bytes"[..]).unwrap();
    super::att_hub::open(&old);
    super::att_hub::note_merged(&old);
    assert!(
        crate::device_links::desk_features::test_sent(&old).is_empty(),
        "nothing att-specific toward a peer without the capability"
    );
    // Its attneed is not answered either, and starts nothing.
    let held = hash_of(b"png bytes");
    on_packet(&old, &att_sync::need_packet(&[held]));
    assert!(crate::device_links::desk_features::test_sent(&old).is_empty());
    assert!(!super::att_hub::connected());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_capable_peer_is_asked_for_what_a_merged_note_lists_and_answered() {
    let _shelf = ONE_SHELF.lock().unwrap_or_else(|p| p.into_inner());
    let dir = install_fresh();
    let phone = format!(
        "{}att-new",
        crate::device_links::desk_features::TEST_OUTBOX_PREFIX
    );
    peer_with(&phone, true);
    // A note from the phone whose manifest names a blob this desk lacks.
    let hash = "0".repeat(63) + "7";
    let item = json!({
        "id": "n1", "title": "", "body": format!("![holiday.jpg](desklink-attachment:{hash})"),
        "created": 5, "modified": 9, "parent": 0,
        "meta": {"v": 1, "att": {hash.clone(): {"m": "image/jpeg", "n": "holiday.jpg", "s": 2048}}}
    });
    let mut packet = NetworkPacket::new(PACKET_TYPE_NOTES);
    packet.set("op", "items");
    packet.set("items", vec![item]);
    on_packet(&phone, &packet);
    let sent = crate::device_links::desk_features::test_sent(&phone);
    let need: Vec<&NetworkPacket> = sent
        .iter()
        .filter(|p| p.get_str("op") == Some("attneed"))
        .collect();
    assert_eq!(need.len(), 1, "one attneed: {sent:?}");
    assert_eq!(att_sync::hashes_of(need[0]), Some(vec![hash.clone()]));
    // What an offer of it looks like to the transfer manager.
    assert_eq!(
        super::att_hub::offer_verdict(&phone, &hash, &hash, 2048),
        Verdict::Accept
    );
    assert_eq!(
        super::att_hub::offer_verdict(&phone, &hash, &hash, 2049),
        Verdict::Refused
    );
    assert_eq!(
        super::att_hub::offer_verdict(&phone, &hash, &"1".repeat(64), 2048),
        Verdict::Refused,
        "path and content hash must agree"
    );
    assert_eq!(
        super::att_hub::offer_verdict("someone-else", &hash, &hash, 2048),
        Verdict::Refused
    );
    // The phone asks for a blob the desk lacks: gone.
    let ask = hash_of(b"unknown");
    on_packet(&phone, &att_sync::need_packet(std::slice::from_ref(&ask)));
    let sent = crate::device_links::desk_features::test_sent(&phone);
    assert!(sent
        .iter()
        .any(|p| att_sync::none_of(p) == Some((ask.clone(), "gone".into()))));
    // The note-level status says it is on its way (in that phone's notebook).
    super::select(&phone);
    let held = note("n1").unwrap();
    let status = att::status_for(&held);
    assert_eq!((status.total, status.here, status.syncing), (1, 0, 1));
    super::att_hub::close(&phone);
    assert_eq!(att::status_for(&held).waiting, 1, "no phone: waiting");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_note_that_arrives_whole_over_the_wire_round_trips_its_reference() {
    let hash = "ab".repeat(32);
    let body = format!("Before\n![a \\[b\\]](desklink-attachment:{hash})\n[report.pdf](desklink-attachment:{hash})\nAfter");
    let refs: Vec<att::AttRef> = body.lines().filter_map(att::parse_ref).collect();
    assert_eq!(refs.len(), 2);
    assert_eq!(refs[0].name, "a [b]");
    assert!(refs[0].image && !refs[1].image);
    let rebuilt: Vec<String> = body
        .lines()
        .map(|line| att::parse_ref(line).map_or_else(|| line.to_string(), |r| att::format_ref(&r)))
        .collect();
    assert_eq!(rebuilt.join("\n"), body, "byte for byte");
}

#[test]
fn a_send_reads_a_private_plaintext_copy_with_modified_time_zero() {
    let f = fake();
    let bytes = vec![5u8; 1234];
    let hash = hold(&f, &bytes);
    let copy = f.dir.path().join("send").join("copy");
    assert!(super::att_hub::make_send_copy(&f.store, &hash, &copy));
    assert_eq!(std::fs::read(&copy).unwrap(), bytes);
    let meta = std::fs::metadata(&copy).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(meta.permissions().mode() & 0o077, 0, "private");
    }
    assert_eq!(
        meta.modified().unwrap(),
        std::time::UNIX_EPOCH,
        "the offer's mtime is 0"
    );
    // A blob that is not here makes no file.
    let none = f.dir.path().join("send").join("none");
    assert!(!super::att_hub::make_send_copy(
        &f.store,
        &"4".repeat(64),
        &none
    ));
    assert!(!none.exists());
}
