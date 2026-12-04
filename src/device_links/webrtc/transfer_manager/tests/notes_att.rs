//! Notes attachments (notes-att-v1) through the file engine: an offer with
//! `folder: "notes-att"` is taken only for a hash this desk asked for with
//! `attneed`, at the manifest's size; what arrives is checked against its
//! hash and sealed into the notes' blob store, with no row on the Transfers
//! page or the Bucket's.

use serde_json::json;

use super::*;
use crate::device_links::notes;
use crate::device_links::packet::{NetworkPacket, PACKET_TYPE_NOTES};

const PEER: &str = "alpha";

fn hash_of_bytes(bytes: &[u8]) -> String {
    hex(&openssl::sha::sha256(bytes))
}

/// A fresh shelf, the phone `alpha` known to have the capability, and a note
/// from it whose manifest lists `files` (bytes, MIME): the desk then asks for
/// each. Returns the hashes.
fn phone_note_with(files: &[(&[u8], &str)]) -> (PathBuf, Vec<String>) {
    let dir = std::env::temp_dir().join(format!("desklink-attxfer-{}", uuid::Uuid::new_v4()));
    notes::install(dir.clone());
    notes::att_reset_for_test();
    let list = vec![
        "desklink.notes".to_string(),
        "desklink.notes.meta.v1".to_string(),
        "desklink.notes.att.v1".to_string(),
    ];
    crate::device_links::features::record_peer_profile(PEER, &list, &list);
    let mut att = serde_json::Map::new();
    let mut hashes = Vec::new();
    let mut body = String::new();
    for (index, (bytes, mime)) in files.iter().enumerate() {
        let hash = hash_of_bytes(bytes);
        att.insert(
            hash.clone(),
            json!({"m": mime, "n": format!("f{index}"), "s": bytes.len()}),
        );
        body.push_str(&format!("![f{index}](desklink-attachment:{hash})\n"));
        hashes.push(hash);
    }
    let item = json!({
        "id": "n1", "title": "", "body": body, "created": 5, "modified": 9, "parent": 0,
        "meta": {"v": 1, "att": att}
    });
    let mut packet = NetworkPacket::new(PACKET_TYPE_NOTES);
    packet.set("op", "items");
    packet.set("items", vec![item]);
    notes::on_packet(PEER, &packet);
    (dir, hashes)
}

fn att_offer(hand: &Hand, id: &str, relpath: &str, content: &str, total: u64) -> FileControl {
    let mut offer = hand.offer(id, relpath.rsplit('/').next().unwrap(), total);
    offer.mtime = Some(0);
    offer.folder = Some("notes-att".into());
    offer.relpath = Some(relpath.to_string());
    offer.content_sha256 = Some(content.to_string());
    offer
}

fn deliver(hand: &Hand, id: &str, data: &[u8]) {
    let hashes: Vec<[u8; 32]> = data
        .chunks(BLOCK_BYTES as usize)
        .map(openssl::sha::sha256)
        .collect();
    for index in 0..hashes.len() as u64 {
        for frame in block_frames(id, 0, data, index, false) {
            hand.manager.on_frame(frame);
        }
    }
    say_done(hand, id, data.len() as u64, &hashes);
}

#[test]
fn an_offer_for_what_was_not_asked_is_refused_as_a_folder_refusal() {
    let _shelf = notes::tests::ONE_SHELF
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    let (dir, _) = phone_note_with(&[]);
    let hand = Hand::new("att-unasked");
    let bytes = payload(3000, 5);
    let hash = hash_of_bytes(&bytes);
    hand.send(att_offer(&hand, id(1), &hash, &hash, 3000));
    let error = eventually("the refusal", || hand.reply(FileAction::Error));
    assert_eq!(error.code.as_deref(), Some("refused"));
    assert_eq!(error.message.as_deref(), Some("folder-refused"));
    assert!(hand.incoming().is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn what_was_asked_for_arrives_is_checked_and_sealed_with_no_row_on_any_page() {
    let _shelf = notes::tests::ONE_SHELF
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    let bytes = payload(3000, 9);
    let (dir, hashes) = phone_note_with(&[(&bytes, "image/jpeg")]);
    let hash = &hashes[0];
    let hand = Hand::new("att-taken");
    // The wrong size and a path that is not the content hash are refused.
    hand.send(att_offer(&hand, id(2), hash, hash, 3001));
    eventually("a size refusal", || hand.reply(FileAction::Error));
    hand.send(att_offer(&hand, id(3), &"1".repeat(64), hash, 3000));
    eventually("a path refusal", || {
        (hand.link.sent(FileAction::Error).len() == 2).then_some(())
    });
    // The right one is taken.
    hand.send(att_offer(&hand, id(1), hash, hash, 3000));
    eventually("the accept", || hand.reply(FileAction::Accept));
    assert!(
        !board::synced_rows().iter().any(|row| row.name == *hash)
            && !board::rows().iter().any(|row| row.id == id(1)),
        "no row on the Transfers page or the Bucket's"
    );
    deliver(&hand, id(1), &bytes);
    eventually("the complete", || hand.reply(FileAction::Complete));
    let store = notes::att_blobs().unwrap();
    eventually("the blob", || store.has(hash).then_some(()));
    assert_eq!(store.size(hash), Some(3000));
    let mut back = Vec::new();
    store.read_to(hash, 0, &mut back).unwrap();
    assert_eq!(back, bytes);
    assert_eq!(notes::att_status_of(hash), None, "nothing left to show");
    // Held: another offer of it is refused.
    hand.send(att_offer(&hand, id(4), hash, hash, 3000));
    eventually("a refusal of the copy", || {
        (hand.link.sent(FileAction::Error).len() == 3).then_some(())
    });
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_copy_that_does_not_hash_to_its_name_is_rejected_three_times_then_parked() {
    let _shelf = notes::tests::ONE_SHELF
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    let wanted = payload(2000, 21);
    let (dir, hashes) = phone_note_with(&[(&wanted, "image/png")]);
    let hash = &hashes[0];
    let impostor = payload(2000, 22);
    let hand = Hand::new("att-mismatch");
    let store = notes::att_blobs().unwrap();
    for round in 1..=3usize {
        let transfer = id(round);
        hand.send(att_offer(&hand, transfer, hash, hash, 2000));
        eventually("the accept", || {
            hand.link
                .sent(FileAction::Accept)
                .into_iter()
                .find(|accept| accept.transfer_id == transfer)
        });
        deliver(&hand, transfer, &impostor);
        eventually("the complete", || {
            hand.link
                .sent(FileAction::Complete)
                .into_iter()
                .find(|complete| complete.transfer_id == transfer)
        });
        if round < 3 {
            // Asked for again at once: the next offer is taken.
            eventually("asked again", || {
                (notes::att_status_of(hash) == Some(notes::AttProgress::Waiting)).then_some(())
            });
            assert!(!store.has(hash), "nothing stored from a bad copy");
        }
    }
    eventually("parked", || {
        (notes::att_status_of(hash) == Some(notes::AttProgress::Failed)).then_some(())
    });
    assert!(!store.has(hash));
    hand.send(att_offer(&hand, id(4), hash, hash, 2000));
    eventually("a refusal once parked", || {
        (!hand.link.sent(FileAction::Error).is_empty()).then_some(())
    });
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn two_attachments_move_at_once_a_third_waits() {
    let _shelf = notes::tests::ONE_SHELF
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    let files: Vec<Vec<u8>> = (0..3u64)
        .map(|n| payload(1000 + n as usize, 30 + n))
        .collect();
    let (dir, hashes) = phone_note_with(&[
        (&files[0], "image/png"),
        (&files[1], "image/png"),
        (&files[2], "image/png"),
    ]);
    let hand = Hand::new("att-slots");
    for (n, hash) in hashes.iter().enumerate().take(2) {
        hand.send(att_offer(
            &hand,
            id(n + 1),
            hash,
            hash,
            files_len(&hashes, &files, hash),
        ));
    }
    eventually("two accepts", || {
        (hand.link.sent(FileAction::Accept).len() == 2).then_some(())
    });
    hand.send(att_offer(
        &hand,
        id(3),
        &hashes[2],
        &hashes[2],
        files[2].len() as u64,
    ));
    let busy = eventually("busy", || hand.reply(FileAction::Error));
    assert_eq!(busy.code.as_deref(), Some("busy"), "a wait, not a refusal");
    let _ = std::fs::remove_dir_all(dir);
}

fn files_len(hashes: &[String], files: &[Vec<u8>], hash: &str) -> u64 {
    files[hashes.iter().position(|h| h == hash).unwrap()].len() as u64
}

#[test]
fn a_full_store_answers_storage_full() {
    let _shelf = notes::tests::ONE_SHELF
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    let bytes = payload(5000, 44);
    let (dir, hashes) = phone_note_with(&[(&bytes, "image/png")]);
    // The store fills up after the ask: the offer is answered storage-full.
    notes::att_set_cap_for_test(Some(100));
    let hand = Hand::new("att-full");
    hand.send(att_offer(&hand, id(1), &hashes[0], &hashes[0], 5000));
    let error = eventually("the answer", || hand.reply(FileAction::Error));
    notes::att_set_cap_for_test(None);
    assert_eq!(error.code.as_deref(), Some("storage-full"), "{error:?}");
    let _ = std::fs::remove_dir_all(dir);
}

/// A cut attachment is offered again under a new id (the phone does, after a
/// rebuilt link): the receiver carries on from the blocks it verified, the
/// file engine's own resume, keyed by (folder, path, content hash).
#[test]
fn a_cut_attachment_resumes_from_its_verified_blocks_and_completes() {
    let _shelf = notes::tests::ONE_SHELF
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    let blocks = 4u64;
    let total = blocks * BLOCK_BYTES + 99;
    let bytes = payload(total as usize, 55);
    let hashes: Vec<[u8; 32]> = bytes
        .chunks(BLOCK_BYTES as usize)
        .map(openssl::sha::sha256)
        .collect();
    let (dir, held) = phone_note_with(&[(&bytes, "application/octet-stream")]);
    let hash = &held[0];
    let hand = Hand::new("att-resume");
    hand.send(att_offer(&hand, id(1), hash, hash, total));
    eventually("the accept", || hand.reply(FileAction::Accept));
    let cut_at = 2u64;
    for index in 0..cut_at {
        for frame in block_frames(id(1), 0, &bytes, index, false) {
            hand.manager.on_frame(frame);
        }
    }
    eventually("the acks", || {
        (hand.link.sent(FileAction::BlockAck).len() as u64 == cut_at).then_some(())
    });
    // The link drops and comes back; the phone offers it again.
    hand.manager.detach();
    hand.settle();
    hand.manager
        .attach(wire_of("beta", PEER), hand.link.clone());
    let mut again = att_offer(&hand, id(2), hash, hash, total);
    again.transfer_token = "token1".into();
    hand.send(again);
    let accept = eventually("the new accept", || {
        hand.link
            .sent(FileAction::Accept)
            .into_iter()
            .find(|accept| accept.transfer_id == id(2))
    });
    let resume = accept.resume_block.expect("a resume block");
    assert!(
        resume >= cut_at - 1,
        "carried on from block {resume}, not from the start"
    );
    for index in resume..=blocks {
        for frame in block_frames(id(2), 0, &bytes, index, false) {
            hand.manager.on_frame(frame);
        }
    }
    let mut done = FileControl::new(&wire_of("alpha", "beta"), FileAction::Done, id(2), "token1");
    done.file_hash = Some(hex(&hash_of_hashes(&hashes)));
    done.blocks = Some(blocks + 1);
    done.total_size = Some(total);
    hand.send(done);
    eventually("the complete", || {
        hand.link
            .sent(FileAction::Complete)
            .into_iter()
            .find(|complete| complete.transfer_id == id(2))
    });
    let store = notes::att_blobs().unwrap();
    eventually("the blob", || store.has(hash).then_some(()));
    assert_eq!(store.size(hash), Some(total));
    let _ = std::fs::remove_dir_all(dir);
}
