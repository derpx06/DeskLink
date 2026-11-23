//! Notes meta v1 against the shared fixtures `notes_meta.json` and
//! `notes_att.json`, plus the desk-only guarantees (old peers see today's
//! notes; unknown keys survive; the worst note fits one packet).

use super::meta::*;
use super::*;

fn fixture() -> Value {
    serde_json::from_str(include_str!("../../../testdata/notes_meta.json")).unwrap()
}

fn note_from(value: &Value) -> Note {
    let mut value = value.clone();
    value
        .as_object_mut()
        .unwrap()
        .entry("created")
        .or_insert(json!(1));
    serde_json::from_value(value).unwrap()
}

fn mh_hex(canonical: &str) -> String {
    openssl::sha::sha256(canonical.as_bytes())[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Marks `ids` as peers that have notes meta (what a recorded handover does).
pub(super) fn make_capable(ids: &[&str]) {
    let both = vec![meta::CAPABILITY.to_string(), PACKET_TYPE_NOTES.to_string()];
    for id in ids {
        crate::device_links::features::record_peer_profile(id, &both, &both);
    }
}

#[test]
fn canonical_json_and_mh_as_written() {
    for case in fixture()["canonical"].as_array().unwrap() {
        let name = &case["name"];
        let canon = meta::canonical(&case["meta"]).unwrap();
        assert_eq!(canon, case["canonical"].as_str().unwrap(), "{name}");
        assert_eq!(mh_hex(&canon), case["mh"].as_str().unwrap(), "{name}");
        // "escapes" holds an icon longer than 8 code points: valid canonical
        // JSON, but our meta type (rightly) drops that field on parse.
        if name == "escapes" {
            continue;
        }
        // Our own meta type writes the same bytes.
        let meta = Meta::parse(&case["meta"]).unwrap();
        assert_eq!(meta.canonical(), canon, "{name}");
        // Empty meta has no mh at all.
        assert_eq!(meta.mh().is_none(), meta.is_empty(), "{name}");
    }
    // Floats and integers past 2^53 cannot be written.
    assert!(meta::canonical(&json!({"a": 1.5})).is_none());
    assert!(meta::canonical(&json!({"a": 9007199254740993_i64})).is_none());
}

#[test]
fn parse_as_written() {
    for case in fixture()["parse"].as_array().unwrap() {
        let parsed = Meta::parse(&case["in"]).map(|m| m.canonical());
        assert_eq!(
            parsed.as_deref(),
            case["canonical"].as_str(),
            "{}",
            case["name"]
        );
    }
}

#[test]
fn merge_as_written_in_both_orders_and_idempotent() {
    for case in fixture()["merge"].as_array().unwrap() {
        let (a, b) = (
            Meta::parse(&case["a"]).unwrap(),
            Meta::parse(&case["b"]).unwrap(),
        );
        let want = Meta::parse(&case["merged"]).unwrap().canonical();
        assert_eq!(a.merge(&b).canonical(), want, "{} a,b", case["name"]);
        assert_eq!(b.merge(&a).canonical(), want, "{} b,a", case["name"]);
        let merged = a.merge(&b);
        assert_eq!(merged.merge(&merged), merged, "{} idempotent", case["name"]);
        assert_eq!(merged.merge(&a), merged, "{} absorbs a", case["name"]);
    }
}

#[test]
fn notes_as_written() {
    for case in fixture()["notes"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let mut shelf = Shelf::default();
        if !case["local"].is_null() {
            let local = note_from(&case["local"]);
            shelf.notes.insert(local.id.clone(), local);
        }
        let outcome = match merge_note(&mut shelf, note_from(&case["incoming"])) {
            Merged::Taken => "taken",
            Merged::KeptOurs => "keptOurs",
            Merged::Same => "same",
            Merged::Conflict => "conflict",
        };
        assert_eq!(outcome, case["outcome"].as_str().unwrap(), "{name}");
        let held = &shelf.notes["n"];
        let canon = |n: &Note| n.meta.as_ref().map(Meta::canonical);
        assert_eq!(canon(held).as_deref(), case["meta"].as_str(), "{name} meta");
        if let Some(body) = case["body"].as_str() {
            assert_eq!(held.body, body, "{name} body");
        }
        if let Some(deleted) = case["deleted"].as_bool() {
            assert_eq!(held.deleted, deleted, "{name} deleted");
        }
        if let Some(extra) = case["extra"].as_object() {
            let held_extra: serde_json::Map<String, Value> =
                held.extra.clone().into_iter().collect();
            assert_eq!(&held_extra, extra, "{name} extra");
        }
        if let Some(copy) = case["copyMeta"].as_str() {
            let copy_note = shelf.notes.values().find(|n| is_copy(n)).expect("a copy");
            assert_eq!(canon(copy_note).as_deref(), Some(copy), "{name} copy");
        }
    }
}

#[test]
fn wanted_as_written() {
    for case in fixture()["wanted"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let entry = &case["entry"];
        let capable = case["capable"].as_bool().unwrap();
        let shelf = Shelf::default();
        let mut index = vec![entry.clone()];
        if !case["ours"].is_null() {
            // A note whose mh we only know as text: wants_note is the rule.
            let ours = &case["ours"];
            let mh = ours["mh"].as_str().map(str::to_string);
            let modified = ours["modified"].as_i64().unwrap();
            let wanted = wire::wants_note(
                modified,
                mh,
                entry["modified"].as_i64().unwrap(),
                entry["mh"]
                    .as_str()
                    .filter(|mh| meta::valid_mh(mh))
                    .map(str::to_string),
                capable,
            );
            assert_eq!(wanted, case["fetch"].as_bool().unwrap(), "{name}");
        } else {
            index[0]["modified"] = entry["modified"].clone();
            let ids = wanted(&shelf, Kind::Notes, &index, capable);
            assert_eq!(!ids.is_empty(), case["fetch"].as_bool().unwrap(), "{name}");
        }
    }
}

#[test]
fn an_index_lists_mh_only_to_a_capable_peer_and_the_rev_follows_it() {
    let mut shelf = Shelf::default();
    let mut a = note_from(&json!({"id": "a", "body": "x", "modified": 5}));
    let mut meta = Meta::default();
    meta.set("archived", json!(true), 10);
    a.meta = Some(meta.clone());
    shelf.notes.insert("a".into(), a.clone());
    let capable = index_entries(&shelf, Kind::Notes, true);
    let plain = index_entries(&shelf, Kind::Notes, false);
    assert_eq!(capable[0]["mh"].as_str(), meta.mh().as_deref());
    assert!(plain[0].get("mh").is_none(), "no mh toward an old build");
    // The snapshot rev (the hash of the index) moves with the meta, for a
    // capable peer only.
    let rev = |shelf: &Shelf, capable| {
        crate::device_links::sync::rev_of(&index_packets(shelf, Kind::Notes, capable), &[])
    };
    let (before_capable, before_plain) = (rev(&shelf, true), rev(&shelf, false));
    meta.set("icon", json!("x"), 11);
    shelf.notes.get_mut("a").unwrap().meta = Some(meta);
    assert_ne!(before_capable, rev(&shelf, true));
    assert_eq!(before_plain, rev(&shelf, false));
    // An empty meta lists no mh.
    shelf.notes.get_mut("a").unwrap().meta = None;
    assert!(index_entries(&shelf, Kind::Notes, true)[0]
        .get("mh")
        .is_none());
}

#[test]
fn the_ts_rule_as_written() {
    for case in fixture()["tsRule"]["cases"].as_array().unwrap() {
        let mut meta = Meta::default();
        if let Some(previous) = case["previous"].as_i64() {
            meta.set("archived", json!(true), previous);
        }
        meta.set("archived", json!(false), case["now"].as_i64().unwrap());
        assert_eq!(meta.f["archived"].1, case["ts"].as_i64().unwrap());
    }
}

#[test]
fn the_attachment_manifest_as_written() {
    let f: Value = serde_json::from_str(include_str!("../../../testdata/notes_att.json")).unwrap();
    for case in f["manifest"].as_array().unwrap() {
        let hash = case["hash"].as_str().unwrap();
        let meta = json!({"v": 1, "att": {hash: case["entry"].clone()}});
        let kept = Meta::parse(&meta).is_some_and(|m| m.att.contains_key(hash));
        assert_eq!(kept, case["valid"].as_bool().unwrap(), "{}", case["name"]);
    }
}

#[test]
fn the_capability_constants_are_mirrored_and_both_markers_are_advertised() {
    use crate::device_links::packet::{PACKET_TYPE_NOTES_ATT_V1, PACKET_TYPE_NOTES_META_V1};
    assert_eq!(PACKET_TYPE_NOTES_META_V1, "desklink.notes.meta.v1");
    assert_eq!(PACKET_TYPE_NOTES_ATT_V1, "desklink.notes.att.v1");
    let types: Value =
        serde_json::from_str(include_str!("../../../testdata/packet_types.json")).unwrap();
    let profile: Value =
        serde_json::from_str(include_str!("../../../testdata/profile.json")).unwrap();
    let has = |list: &Value, name: &str| {
        list.as_array()
            .unwrap()
            .iter()
            .any(|item| item.as_str() == Some(name))
    };
    assert!(has(&types["packetTypes"], PACKET_TYPE_NOTES_META_V1));
    assert!(has(&types["packetTypes"], PACKET_TYPE_NOTES_ATT_V1));
    for side in ["desk", "phone"] {
        assert!(has(&profile[side], PACKET_TYPE_NOTES_META_V1), "{side}");
        // Advertised since the handlers exist (attneed/attack/attnone and the notes-att transfer).
        assert!(has(&profile[side], PACKET_TYPE_NOTES_ATT_V1), "{side}");
    }
    let ours = crate::device_links::features::webrtc_profile();
    assert!(ours.contains(&PACKET_TYPE_NOTES_META_V1));
    assert!(ours.contains(&PACKET_TYPE_NOTES_ATT_V1));
}

#[test]
fn a_peer_without_the_capability_gets_exactly_todays_note() {
    let mut shelf = Shelf::default();
    let mut n = note_from(&json!({
        "id": "n", "body": "A", "modified": 9, "parent": 5, "ancestors": [5, 3],
        "future": {"k": 1}
    }));
    n.title = "T".into();
    let mut meta = Meta::default();
    meta.set("archived", json!(true), 4);
    n.meta = Some(meta);
    shelf.notes.insert("n".into(), n);
    let ids = vec!["n".to_string()];
    let old = &item_values(&shelf, Kind::Notes, &ids, false)[0];
    assert_eq!(
        old,
        &json!({"id": "n", "title": "T", "body": "A", "pinned": false, "created": 1,
                "modified": 9, "parent": 5, "ancestors": [5, 3]}),
        "byte for byte what a build without notes meta sends"
    );
    let new = &item_values(&shelf, Kind::Notes, &ids, true)[0];
    assert_eq!(new["meta"]["f"]["archived"], json!([true, 4]));
    assert_eq!(new["future"], json!({"k": 1}));
    // The relay path cuts a received packet the same way.
    let mut packet = NetworkPacket::new(PACKET_TYPE_NOTES);
    packet.set("op", "items");
    packet.set("items", vec![new.clone()]);
    assert_eq!(legacy_relay(&packet).body["items"][0], *old);
}

#[test]
fn an_old_peers_edit_keeps_our_meta_and_unknown_keys() {
    let mut shelf = Shelf::default();
    let mut ours = note_from(&json!({
        "id": "n", "body": "A", "modified": 100, "parent": 0, "future": 1
    }));
    let mut meta = Meta::default();
    meta.set("icon", json!("x"), 1);
    ours.meta = Some(meta.clone());
    shelf.notes.insert("n".into(), ours);
    // The old peer's edit has no meta and no unknown keys.
    let mut packet = NetworkPacket::new(PACKET_TYPE_NOTES);
    packet.set("op", "items");
    packet.set(
        "items",
        vec![json!({"id": "n", "body": "B", "created": 1, "modified": 200, "parent": 100})],
    );
    let (_, changed) = handle_from(&mut shelf, Kind::Notes, &packet, "old-peer-never-recorded");
    assert!(changed);
    let held = &shelf.notes["n"];
    assert_eq!(held.body, "B");
    assert_eq!(held.meta, Some(meta));
    assert_eq!(held.extra["future"], json!(1));
}

#[test]
fn unknown_keys_survive_receive_store_and_resend() {
    make_capable(&["unk-a", "unk-b"]);
    let mut shelf = Shelf::default();
    let item = json!({
        "id": "n", "body": "A", "created": 1, "modified": 200, "parent": 0,
        "future": {"a": [1, 2.5]},
        "meta": {"v": 1, "f": {"later": [{"k": [1, 2]}, 7], "icon": ["x", 1]}, "x": {"z": 1}}
    });
    let mut packet = NetworkPacket::new(PACKET_TYPE_NOTES);
    packet.set("op", "items");
    packet.set("items", vec![item.clone()]);
    handle_from(&mut shelf, Kind::Notes, &packet, "unk-a");
    // Through the store (the sealed file is the shelf's JSON).
    let stored = serde_json::to_vec(&shelf).unwrap();
    let mut shelf: Shelf = serde_json::from_slice(&stored).unwrap();
    // Re-sent to a capable peer: all of it; to an old one: none of it.
    let mut fetch = NetworkPacket::new(PACKET_TYPE_NOTES);
    fetch.set("op", "fetch");
    fetch.set("ids", vec!["n"]);
    let (answers, _) = handle_from(&mut shelf, Kind::Notes, &fetch, "unk-b");
    let sent = &answers[0].body["items"][0];
    assert_eq!(sent["future"], item["future"]);
    assert_eq!(sent["meta"], item["meta"]);
    let (answers, _) = handle_from(&mut shelf, Kind::Notes, &fetch, "never-recorded");
    let sent = answers[0].body["items"][0].as_object().unwrap();
    assert!(!sent.contains_key("future") && !sent.contains_key("meta"));
}

#[test]
fn an_old_shelf_file_loads_without_meta() {
    let old = br#"{"snippets":{},"notes":{"n":{"id":"n","title":"t","body":"b","pinned":false,
        "created":1,"modified":2,"parent":0}}}"#;
    let shelf: Shelf = serde_json::from_slice(old).unwrap();
    assert!(shelf.notes["n"].meta.is_none() && shelf.notes["n"].extra.is_empty());
    // And writes today's note back, byte for byte.
    let again: Value = serde_json::to_value(&shelf.notes["n"]).unwrap();
    assert!(again.get("meta").is_none() && again.as_object().unwrap().len() == 7);
}

#[test]
fn a_meta_only_edit_saves_and_never_moves_the_chain() {
    let mut shelf = Shelf::default();
    let id = create_in_shelf(&mut shelf, "body").unwrap();
    let before = shelf.notes[&id].clone();
    let changed = edit_from_in_shelf(&mut shelf, &id, None, |note| {
        let mut meta = note.meta.take().unwrap_or_default();
        meta.set("archived", json!(true), 50);
        note.meta = Some(meta);
    })
    .unwrap();
    assert!(changed.0 && changed.1.is_none());
    let after = &shelf.notes[&id];
    assert_eq!(
        (after.modified, after.parent, &after.ancestors),
        (before.modified, before.parent, &before.ancestors)
    );
    assert!(after.meta.is_some());
    // Deleting drops the meta.
    edit_from_in_shelf(&mut shelf, &id, None, |note| note.deleted = true).unwrap();
    assert!(shelf.notes[&id].meta.is_none());
}

/// A full meta of exactly [`meta::MAX_META_BYTES`] canonical bytes.
fn full_meta() -> Meta {
    let mut meta = Meta::default();
    for (i, (name, value)) in [
        ("archived", json!(true)),
        ("trashed", json!(1700000000000_i64)),
        ("icon", json!("\u{1f4cc}")),
        ("cover", json!("sunset")),
        ("remind", json!({"at": 1700000000000_i64, "rep": "daily"})),
    ]
    .into_iter()
    .enumerate()
    {
        meta.set(name, value, 1700000000000 + i as i64);
    }
    for i in 0..NOTE_MAX_ATTACHMENTS as u32 {
        meta.att.insert(
            format!("{i:064x}"),
            json!({"n": "n".repeat(10), "s": 1, "m": "m/m", "w": "A".repeat(10)}),
        );
    }
    let missing = meta::MAX_META_BYTES - meta.canonical().len() - r#","x":{"p":""}"#.len();
    meta.x.insert("p".into(), json!("p".repeat(missing)));
    assert_eq!(meta.canonical().len(), meta::MAX_META_BYTES);
    assert_eq!(Meta::parse(&meta.to_value()).as_ref(), Some(&meta));
    meta
}

#[test]
fn the_worst_note_item_still_fits_one_packet() {
    let f = &fixture()["worstCase"];
    let budget = f["itemBudget"].as_u64().unwrap() as usize;
    assert_eq!(budget, MAX_PACKET_BYTES - PACKET_OVERHEAD);
    let unit = f["bodyUnit"].as_str().unwrap();
    // The longest body whose quoted JSON stays within the syncable bound.
    let quoted_unit = serde_json::to_string(unit).unwrap().len() - 2;
    let max_quoted = f["maxSyncableNoteBytes"].as_u64().unwrap() as usize;
    let body = unit.repeat((max_quoted - 2) / quoted_unit);
    assert!(body.len() <= MAX_NOTE_BYTES);
    let mut extra = BTreeMap::new();
    extra.insert("k".to_string(), json!("e".repeat(MAX_EXTRA_FOR_TEST - 8)));
    assert_eq!(meta::extra_size(&extra), MAX_EXTRA_FOR_TEST);
    let note = Note {
        id: "i".repeat(MAX_ID_CHARS),
        title: "\u{1f600}".repeat(MAX_NOTE_TITLE_CHARS),
        body,
        created: i64::MAX,
        modified: i64::MAX,
        parent: i64::MAX,
        ancestors: vec![i64::MAX; MAX_ANCESTORS],
        meta: Some(full_meta()),
        extra,
        ..Default::default()
    };
    let json = serde_json::to_string(&note).unwrap();
    assert!(json.len() <= budget, "{} > {budget}", json.len());
    assert!(fits_one_packet(&note));
    let packets = items_packets(Kind::Notes, vec![serde_json::to_value(&note).unwrap()]);
    assert_eq!(packets.len(), 1);
    assert!(crate::device_links::webrtc::fits_on_wire(&packets[0]));
}

const MAX_EXTRA_FOR_TEST: usize = meta::MAX_EXTRA_BYTES;

#[test]
fn too_much_meta_or_extra_is_dropped_not_the_note() {
    make_capable(&["big-a"]);
    let mut shelf = Shelf::default();
    let item = json!({
        "id": "n", "body": "A", "created": 1, "modified": 200, "parent": 0,
        "future": "e".repeat(300),
        "meta": {"v": 1, "x": {"k": "m".repeat(5000)}}
    });
    let mut packet = NetworkPacket::new(PACKET_TYPE_NOTES);
    packet.set("op", "items");
    packet.set("items", vec![item]);
    handle_from(&mut shelf, Kind::Notes, &packet, "big-a");
    let held = &shelf.notes["n"];
    assert_eq!(held.body, "A");
    assert!(held.meta.is_none() && held.extra.is_empty());
}

fn att_fixture() -> Value {
    serde_json::from_str(include_str!("../../../testdata/notes_att.json")).unwrap()
}

#[test]
fn the_attachment_limits_are_the_shared_constants() {
    let l = &att_fixture()["limits"];
    let n = |k: &str| l[k].as_i64().unwrap();
    assert_eq!(n("IMAGE_MAX_BYTES"), IMAGE_MAX_BYTES);
    assert_eq!(n("VIDEO_MAX_BYTES"), VIDEO_MAX_BYTES);
    assert_eq!(n("AUDIO_MAX_BYTES"), AUDIO_MAX_BYTES);
    assert_eq!(n("AUDIO_MAX_MS"), AUDIO_MAX_MS);
    assert_eq!(n("FILE_MAX_BYTES"), FILE_MAX_BYTES);
    assert_eq!(n("NOTE_MAX_ATTACHMENTS"), NOTE_MAX_ATTACHMENTS as i64);
    assert_eq!(n("NOTE_MAX_BYTES"), NOTE_MAX_BYTES);
    assert_eq!(n("STORE_CAP_BYTES"), STORE_CAP_BYTES);
    assert_eq!(n("PHOTO_PICK_MAX_BYTES"), PHOTO_PICK_MAX_BYTES);
    assert_eq!(n("DRAWING_MAX_BYTES"), DRAWING_MAX_BYTES);
    assert_eq!(
        fixture()["worstCase"]["maxAttachments"],
        NOTE_MAX_ATTACHMENTS
    );
}

#[test]
fn the_attachment_boundaries_as_written() {
    let f = att_fixture();
    for case in f["boundary"].as_array().unwrap() {
        let ok = within_kind_limits(
            case["m"].as_str().unwrap(),
            case["s"].as_i64().unwrap(),
            case["d"].as_i64(),
        );
        assert_eq!(ok, case["valid"].as_bool().unwrap(), "{}", case["name"]);
    }
    for case in f["limits"]["kind"].as_array().unwrap() {
        let m = case["m"].as_str().unwrap();
        // The kind decides the cap: an image over IMAGE_MAX is not a file.
        assert_eq!(
            within_kind_limits(m, IMAGE_MAX_BYTES + 1, None),
            case["kind"] == "video" || case["kind"] == "audio" || case["kind"] == "file",
            "{m}"
        );
    }
    for case in f["perNote"].as_array().unwrap() {
        let sizes: Vec<i64> = case["sizes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s.as_i64().unwrap())
            .collect();
        assert_eq!(within_note_limits(&sizes), case["valid"].as_bool().unwrap());
    }
    for case in f["store"].as_array().unwrap() {
        let verdict = store_verdict(
            case["used"].as_i64().unwrap(),
            case["add"].as_i64().unwrap(),
        );
        let want = match case["verdict"].as_str().unwrap() {
            "ok" => StoreVerdict::Ok,
            "warn" => StoreVerdict::Warn,
            _ => StoreVerdict::Refuse,
        };
        assert_eq!(verdict, want, "{}", case["name"]);
    }
    for op in f["ops"].as_array().unwrap() {
        if let Some(reason) = op["packet"]["reason"].as_str() {
            assert_eq!(valid_attnone_reason(reason), op["valid"].as_bool().unwrap());
        }
    }
}
