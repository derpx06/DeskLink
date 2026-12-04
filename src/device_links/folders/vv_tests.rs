//! P6: version vectors per device id. The fixture `testdata/bucket_vv.json`
//! is shared with the phone; the star simulation shows three and four devices
//! converge through the desk.

use super::*;

fn map(value: &Value) -> Vv {
    let pairs: Vec<(&str, u64)> = value
        .as_object()
        .unwrap()
        .iter()
        .map(|(id, n)| (id.as_str(), n.as_u64().unwrap()))
        .collect();
    Vv::of(&pairs)
}

fn fixture() -> Value {
    serde_json::from_str(include_str!("../../../testdata/bucket_vv.json")).unwrap()
}

fn fixture_ctx(f: &Value) -> Ctx {
    Ctx::desk(f["desk"].as_str().unwrap(), f["peer"].as_str().unwrap())
}

fn pair_of(ctx: &Ctx) -> Pair {
    Pair {
        id: BUCKET_ID.into(),
        name: "Bucket".into(),
        root: PathBuf::from("/tmp/none"),
        device: ctx.phone.clone(),
        include_hidden: false,
        ignore: Vec::new(),
        bucket: true,
    }
}

fn entry(sha: &str, vv: Vv) -> Entry {
    Entry {
        size: 1,
        mtime: 1_700_000_000_000,
        sha256: sha.to_string(),
        deleted: false,
        dir: false,
        vv,
    }
}

#[test]
fn reading_legacy_and_new_vectors_is_the_fixture() {
    let f = fixture();
    let ctx = fixture_ctx(&f);
    let pair = pair_of(&ctx);
    for case in f["read"].as_array().unwrap() {
        let mut wire = case["wire"].clone();
        wire["path"] = "a.txt".into();
        wire["size"] = 1.into();
        wire["mtime"] = 1.into();
        wire["sha256"] = "a".repeat(64).into();
        let packet = folders_packet(
            "manifest",
            json!({"id": BUCKET_ID, "part": 1, "parts": 1, "entries": [wire]}),
        );
        let mut known = Manifest::new();
        known.insert("a.txt".into(), entry("x", map(&case["known"])));
        let got = manifest_entries(&packet, &pair, &ctx, &known);
        assert_eq!(got.len(), 1, "{}", case["name"]);
        assert_eq!(got[0].1.vv, map(&case["vv2"]), "{}", case["name"]);
    }
}

#[test]
fn writing_for_an_old_and_a_new_peer_is_the_fixture() {
    let f = fixture();
    let ctx = fixture_ctx(&f);
    for case in f["write"].as_array().unwrap() {
        let mut manifest = Manifest::new();
        manifest.insert("a.txt".into(), entry("x", map(&case["vv2"])));
        let packets = manifest_packets(
            BUCKET_ID,
            &manifest,
            &ctx,
            case["modern"].as_bool().unwrap(),
        );
        let written = &packets[0].body["entries"][0];
        let mut keys: Vec<&str> = ["vv", "vv2"]
            .into_iter()
            .filter(|k| written.get(k).is_some())
            .collect();
        keys.sort();
        let wanted: Vec<&str> = case["wire"]
            .as_object()
            .unwrap()
            .keys()
            .map(|k| k.as_str())
            .collect();
        assert_eq!(keys, wanted, "{}", case["name"]);
        for key in wanted {
            assert_eq!(written[key], case["wire"][key], "{}", case["name"]);
        }
    }
}

#[test]
fn migration_is_the_fixture_and_idempotent() {
    let f = fixture();
    let ctx = fixture_ctx(&f);
    for case in f["migrate"].as_array().unwrap() {
        let once = map(&case["input"]).migrated(&ctx);
        assert_eq!(once, map(&case["output"]), "{}", case["name"]);
        assert_eq!(once.migrated(&ctx), once, "{}", case["name"]);
    }
}

#[test]
fn a_stored_book_is_migrated_once_and_pairing_is_untouched() {
    let f = fixture();
    let ctx = fixture_ctx(&f);
    // The v1 file: `vv` is `{desk, phone}`.
    let old = json!({"version": 1, "manifest": {"a.txt": {"size": 1, "mtime": 1,
        "sha256": "x", "vv": {"desk": 3, "phone": 2}}}});
    let mut book: Book = serde_json::from_value(old).unwrap();
    book.migrate(&ctx);
    assert_eq!(book.version, 2);
    assert_eq!(
        book.manifest["a.txt"].vv,
        Vv::of(&[("desk-1", 3), ("phone-1", 2)])
    );
    let saved = serde_json::to_value(&book).unwrap();
    assert!(
        saved["manifest"]["a.txt"].get("vv").is_none(),
        "written as vv2"
    );
    let mut again: Book = serde_json::from_value(saved).unwrap();
    let before = again.manifest.clone();
    again.migrate(&ctx);
    assert_eq!(again.manifest, before, "a second run changes nothing");
}

#[test]
fn comparing_is_the_fixture() {
    let f = fixture();
    for case in f["compare"].as_array().unwrap() {
        let (a, b) = (map(&case["a"]), map(&case["b"]));
        let got = if a == b {
            "equal"
        } else if a.dominates(&b) {
            "dominates"
        } else if b.dominates(&a) {
            "dominated"
        } else {
            "concurrent"
        };
        assert_eq!(got, case["result"], "{}", case["name"]);
    }
}

#[test]
fn a_concurrent_edit_takes_the_desks_under_a_version_that_dominates_both() {
    let f = fixture();
    let case = &f["winner"][0];
    let phone = Ctx {
        side: Side::Phone,
        desk: "desk-1".into(),
        phone: "phone-1".into(),
    };
    let mut local = Manifest::new();
    local.insert("a.txt".into(), entry("mine", map(&case["ours"])));
    let mut remote = Manifest::new();
    remote.insert("a.txt".into(), entry("theirs", map(&case["theirs"])));
    let steps = plan(&phone, &local, &remote, "P");
    let taken = steps.iter().find_map(|s| match s {
        Step::Download { entry, .. } => Some(entry.vv.clone()),
        _ => None,
    });
    assert_eq!(taken, Some(map(&case["taken_vv"])));
    assert!(steps.iter().any(|s| matches!(s, Step::Rename { .. })));
}

// ── Three and four devices through the desk ────────────────────────────────

struct Node {
    id: String,
    manifest: Manifest,
}

impl Node {
    fn new(id: &str) -> Self {
        Self {
            id: id.into(),
            manifest: Manifest::new(),
        }
    }

    /// A local edit: the content changes, this device's counter goes up.
    fn edit(&mut self, path: &str, sha: &str) {
        let vv = self
            .manifest
            .get(path)
            .map(|e| e.vv.clone())
            .unwrap_or_default();
        self.manifest
            .insert(path.into(), entry(sha, vv.bumped(&self.id.clone())));
    }

    fn delete(&mut self, path: &str) {
        let me = self.id.clone();
        let e = self.manifest.get_mut(path).unwrap();
        e.deleted = true;
        e.sha256.clear();
        e.vv = e.vv.clone().bumped(&me);
    }

    /// Carries out `plan` the way the real sides do, content being the hash.
    fn take(&mut self, ctx: &Ctx, remote: &Manifest) -> bool {
        let me = ctx.me().to_string();
        let before = self.manifest.clone();
        for step in plan(ctx, &self.manifest, remote, "n") {
            match step {
                Step::Take { path, entry }
                | Step::Delete { path, entry }
                | Step::Download { path, entry } => {
                    self.manifest.insert(path, entry);
                }
                Step::Bump { path, vv } => self.manifest.get_mut(&path).unwrap().vv = vv,
                Step::Rename { from, to } => {
                    let e = self.manifest.remove(&from).unwrap();
                    self.manifest.insert(
                        to,
                        Entry {
                            vv: Vv::of(&[(&me, 1)]),
                            ..e
                        },
                    );
                }
                Step::Conflict { .. } => {}
                other => panic!("unexpected {other:?}"),
            }
        }
        self.manifest != before
    }
}

/// Every node syncs with the desk (both directions) until nothing moves.
fn settle(desk: &mut Node, nodes: &mut [&mut Node]) {
    for _ in 0..12 {
        let mut moved = false;
        for node in nodes.iter_mut() {
            let (dctx, nctx) = (
                Ctx::desk(&desk.id, &node.id),
                Ctx {
                    side: Side::Phone,
                    desk: desk.id.clone(),
                    phone: node.id.clone(),
                },
            );
            moved |= desk.take(&dctx, &node.manifest.clone());
            moved |= node.take(&nctx, &desk.manifest.clone());
        }
        if !moved {
            return;
        }
    }
    panic!("did not settle");
}

/// What every device holds, path by path: content and whether it is gone.
fn content(node: &Node) -> BTreeMap<String, (String, bool)> {
    node.manifest
        .iter()
        .map(|(p, e)| (p.clone(), (e.sha256.clone(), e.deleted)))
        .collect()
}

fn assert_converged(desk: &Node, nodes: &[&Node]) {
    for node in nodes {
        assert_eq!(
            content(desk),
            content(node),
            "{} differs from the desk",
            node.id
        );
    }
}

#[test]
fn three_devices_converge_after_concurrent_edits() {
    let (mut desk, mut a, mut b) = (
        Node::new("desk-1"),
        Node::new("phone-1"),
        Node::new("tablet-1"),
    );
    a.edit("x.txt", "a0");
    settle(&mut desk, &mut [&mut a, &mut b]);
    assert_eq!(
        b.manifest["x.txt"].sha256, "a0",
        "a relayed through the desk"
    );
    // Both edit while apart.
    a.edit("x.txt", "a1");
    b.edit("x.txt", "b1");
    settle(&mut desk, &mut [&mut a, &mut b]);
    assert_converged(&desk, &[&a, &b]);
    let live: Vec<_> = content(&desk)
        .into_iter()
        .filter(|(_, (_, gone))| !gone)
        .collect();
    assert_eq!(live.len(), 2, "both versions kept: {live:?}");
    assert!(live.iter().any(|(p, (s, _))| p == "x.txt" && !s.is_empty()));
}

#[test]
fn four_devices_converge_with_one_offline_and_a_tombstone() {
    let (mut desk, mut a, mut b, mut c) = (
        Node::new("desk-1"),
        Node::new("phone-1"),
        Node::new("tablet-1"),
        Node::new("laptop-1"),
    );
    a.edit("keep.txt", "k0");
    a.edit("gone.txt", "g0");
    a.edit("both.txt", "x0");
    settle(&mut desk, &mut [&mut a, &mut b, &mut c]);
    assert_converged(&desk, &[&a, &b, &c]);
    // The laptop goes away; the others carry on.
    a.delete("gone.txt");
    b.edit("both.txt", "b1");
    a.edit("both.txt", "a1");
    c.edit("keep.txt", "c-offline"); // edited while away too
    settle(&mut desk, &mut [&mut a, &mut b]);
    assert_converged(&desk, &[&a, &b]);
    // The laptop returns: the deletion reaches it, the edits are merged in.
    settle(&mut desk, &mut [&mut a, &mut b, &mut c]);
    assert_converged(&desk, &[&a, &b, &c]);
    assert!(c.manifest["gone.txt"].deleted, "the tombstone arrived");
    // A deletion against a concurrent edit: the edit survives.
    b.delete("keep.txt");
    c.edit("keep.txt", "c2");
    settle(&mut desk, &mut [&mut a, &mut b, &mut c]);
    assert_converged(&desk, &[&a, &b, &c]);
    assert_eq!(desk.manifest["keep.txt"].sha256, "c2");
    assert!(!desk.manifest["keep.txt"].deleted);
}

#[test]
fn an_old_phone_still_syncs_with_a_new_desk() {
    // Old phone: its vector is the two slots {desk, phone}, read and written
    // as such; the desk keeps the third device's counter for the others.
    let ctx = Ctx::desk("desk-1", "phone-1");
    let mut desk = Manifest::new();
    desk.insert(
        "a.txt".into(),
        entry(&"b".repeat(64), Vv::of(&[("desk-1", 1), ("tablet-1", 2)])),
    );
    let sent = manifest_packets(BUCKET_ID, &desk, &ctx, false);
    let wire = sent[0].body["entries"][0].clone();
    assert_eq!(wire["vv"], json!({"desk": 3, "phone": 0}));
    // The old phone fetched it and sends the vector back unchanged.
    let packet = folders_packet(
        "manifest",
        json!({"id": BUCKET_ID, "part": 1, "parts": 1, "entries": [wire]}),
    );
    let mut back = packet.clone();
    back.body["entries"][0]["vv2"] = Value::Null;
    back.body["entries"][0]
        .as_object_mut()
        .unwrap()
        .remove("vv2");
    let got = manifest_entries(&back, &pair_of(&ctx), &ctx, &desk);
    assert_eq!(got[0].1.vv, desk["a.txt"].vv, "no false conflict");
    assert!(plan(&ctx, &desk, &got.into_iter().collect(), "P").is_empty());
}
