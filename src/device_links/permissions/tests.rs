//! Tests for the permissions module. The fixture is the shared
//! `testdata/permissions.json` (the phone reads the same file).

use serde_json::{json, Value};

use super::effective::{effective, Effective, LocalState, Negotiated, Why};
use super::local::{self, Facts};
use super::model::{self, Grant, Key, Malformed, Reason, Report};
use super::store;
use crate::device_links::config::AppSettings;
use crate::device_links::packet::{NetworkPacket, PACKET_TYPE_PERMISSIONS};

fn fixture() -> Value {
    serde_json::from_str(include_str!("../../../testdata/permissions.json")).unwrap()
}

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item.as_str().unwrap().to_string())
        .collect()
}

fn packet(body: Value) -> NetworkPacket {
    let mut packet = NetworkPacket::new(PACKET_TYPE_PERMISSIONS);
    for (key, value) in body.as_object().unwrap() {
        packet.body.insert(key.clone(), value.clone());
    }
    packet
}

/// A device id no other test uses.
fn id(name: &str) -> String {
    format!("permissions-test-{name}")
}

const NO_FACTS: Facts = Facts {
    terminal_access: false,
    control_granted: false,
    dnd_available: true,
};

// ── The vocabulary is the shared one ────────────────────────────────────────

#[test]
fn the_keys_states_and_reasons_are_the_shared_ones() {
    let f = fixture();
    let ours: Vec<String> = Key::ALL.iter().map(|key| key.wire().to_string()).collect();
    assert_eq!(ours, strings(&f["keys"]));
    let states: Vec<&str> = [Grant::On, Grant::Off, Grant::Ask]
        .iter()
        .map(|grant| grant.wire())
        .collect();
    assert_eq!(states, strings(&f["states"]));
    let reasons: Vec<String> = Reason::ALL
        .iter()
        .map(|reason| reason.wire().to_string())
        .collect();
    assert_eq!(reasons, strings(&f["blockedReasons"]));
    for key in Key::ALL {
        assert_eq!(Key::from_wire(key.wire()), Some(key));
    }
    for reason in Reason::ALL {
        assert_eq!(Reason::from_wire(reason.wire()), Some(reason));
    }
    assert_eq!(Key::from_wire("nonsense"), None);
    assert_eq!(f["missingKeyReads"], "off");
    assert_eq!(f["unknownKeysAreIgnored"], true);
}

#[test]
fn the_legacy_keys_map_as_the_fixture_says() {
    let f = fixture();
    let map = f["legacyToNeutral"].as_object().unwrap();
    for (legacy, neutral) in map {
        assert_eq!(
            Key::from_legacy(legacy).map(Key::wire),
            Some(neutral.as_str().unwrap()),
            "{legacy}"
        );
    }
    // Nothing else is read as a permission: no neutral-only name, no setting.
    for name in [
        "screen",
        "terminals",
        "unlock",
        "keepAwake",
        "files",
        "x",
        "",
    ] {
        assert_eq!(Key::from_legacy(name), None, "{name}");
    }
    // `screen` has no legacy key at all.
    assert!(map.values().all(|neutral| neutral != "screen"));
}

// ── The effective view: every row of the fixture ───────────────────────────

fn shown(effective: Effective) -> String {
    match effective {
        Effective::Enabled => "enabled".into(),
        Effective::AskPeer(_) => "ask-peer".into(),
        Effective::Disabled(why) => format!("disabled:{}", why.wire()),
    }
}

#[test]
fn every_row_of_the_effective_table_matches() {
    let f = fixture();
    let rows = f["effective"].as_array().unwrap();
    assert_eq!(rows.len(), 8, "a new row needs its case here");
    for row in rows {
        let negotiated = match (
            row["negotiated"].as_bool().unwrap(),
            row["handover"].as_bool().unwrap_or(false),
        ) {
            (true, _) => Negotiated::Yes,
            (false, true) => Negotiated::Missing,
            (false, false) => Negotiated::NoHandover,
        };
        let grant = row["peerGrant"]
            .as_str()
            .map(|name| Grant::from_wire(name).unwrap());
        let blocked = row
            .get("peerBlocked")
            .and_then(Value::as_str)
            .map(|name| Reason::from_wire(name).unwrap());
        let local = match row["local"].as_str().unwrap() {
            "ok" => LocalState::Ok,
            reason => LocalState::Blocked(Reason::from_wire(reason).unwrap()),
        };
        for key in Key::ALL {
            let got = effective(key, negotiated, grant, blocked, local);
            assert_eq!(
                shown(got),
                row["result"].as_str().unwrap(),
                "{}",
                row["case"]
            );
            if let Effective::AskPeer(asked) = got {
                assert_eq!(asked, key, "ask-peer names the key");
            }
        }
    }
}

#[test]
fn the_steps_apply_in_order() {
    let ok = LocalState::Ok;
    let key = Key::Control;
    // Not negotiated beats everything, blocked or not.
    assert_eq!(
        effective(
            key,
            Negotiated::NoHandover,
            Some(Grant::On),
            Some(Reason::Locked),
            LocalState::Blocked(Reason::Locked)
        ),
        Effective::Disabled(Why::Connecting)
    );
    // A peer reason beats its grant, and this computer's own OS.
    assert_eq!(
        effective(
            key,
            Negotiated::Yes,
            Some(Grant::On),
            Some(Reason::Locked),
            LocalState::Blocked(Reason::OsPermissionMissing)
        ),
        Effective::Disabled(Why::Peer(Reason::Locked))
    );
    // The peer's off is asked first: this computer's OS is not the question yet.
    assert_eq!(
        effective(
            key,
            Negotiated::Yes,
            Some(Grant::Off),
            None,
            LocalState::Blocked(Reason::OsPermissionMissing)
        ),
        Effective::AskPeer(key)
    );
    // `ask` is enabled (the prompt is on the peer), and own OS then decides.
    assert_eq!(
        effective(key, Negotiated::Yes, Some(Grant::Ask), None, ok),
        Effective::Enabled
    );
    assert_eq!(
        effective(
            key,
            Negotiated::Yes,
            Some(Grant::Ask),
            None,
            LocalState::Blocked(Reason::OsPermissionMissing)
        ),
        Effective::Disabled(Why::Here(Reason::OsPermissionMissing))
    );
}

#[test]
fn a_disabled_state_has_words_for_a_tooltip() {
    assert_eq!(Why::Connecting.words("Pixel"), "Connecting to Pixel…");
    for reason in Reason::ALL {
        let peer = Why::Peer(reason).words("Pixel");
        assert!(peer.contains("Pixel"), "{reason:?}: {peer}");
        let here = Why::Here(reason).words("Pixel");
        assert!(
            here.contains("this computer") || here.contains("This computer"),
            "{here}"
        );
    }
}

// ── Parsing ─────────────────────────────────────────────────────────────────

#[test]
fn the_fixtures_example_report_is_read_as_written() {
    let f = fixture();
    let report = model::parse(&packet(f["examples"]["report"].clone())).unwrap();
    assert_eq!(report.rev, "r1");
    assert_eq!(report.grant(Key::Screen), Grant::Ask);
    assert_eq!(report.grant(Key::Clipboard), Grant::On);
    assert_eq!(report.grant(Key::Media), Grant::On);
    assert_eq!(report.grant(Key::Control), Grant::Off);
    assert_eq!(report.blocked(Key::Control), Some(Reason::AccessibilityOff));
    // Missing keys read off.
    for key in [
        Key::Notifications,
        Key::Files,
        Key::Terminals,
        Key::KeepAwake,
    ] {
        assert_eq!(report.grant(key), Grant::Off, "{key:?}");
        assert_eq!(report.blocked(key), None);
    }
}

#[test]
fn a_blocked_key_reads_as_off() {
    let f = fixture();
    let example = &f["examples"]["blockedReadsAsOff"];
    let report = model::parse(&packet(json!({
        "grants": example["grants"],
        "blocked": example["blocked"],
    })))
    .unwrap();
    assert_eq!(report.grants[&Key::Control], Grant::On, "kept as sent");
    assert_eq!(
        report.grant(Key::Control).wire(),
        example["effectiveGrant"].as_str().unwrap()
    );
}

#[test]
fn unknown_keys_and_odd_values_are_ignored_not_fatal() {
    let report = model::parse(&packet(json!({
        "grants": {
            "clipboard": "on", "teleport": "on", "files": "maybe",
            "media": 3, "terminals": null, "": "on"
        },
        "blocked": {"teleport": "locked", "glide": "from_the_future"},
        "rev": "abc",
        "extra": [1, 2],
    })))
    .unwrap();
    assert_eq!(report.grant(Key::Clipboard), Grant::On);
    for key in [Key::Files, Key::Media, Key::Terminals] {
        assert_eq!(report.grant(key), Grant::Off, "{key:?}");
    }
    // Blocked, whatever the cause: a reason outside the set is `not_supported`.
    assert_eq!(report.blocked(Key::Glide), Some(Reason::NotSupported));
    assert_eq!(report.grants.len(), Key::ALL.len());
    assert_eq!(report.blocked.len(), 1);
}

#[test]
fn a_malformed_report_is_refused_whole() {
    let cases = [
        (json!({}), Malformed::NoGrants),
        (json!({"grants": []}), Malformed::GrantsNotAnObject),
        (json!({"grants": "on"}), Malformed::GrantsNotAnObject),
        (
            json!({"grants": {}, "blocked": ["control"]}),
            Malformed::BlockedNotAnObject,
        ),
    ];
    for (body, why) in cases {
        assert_eq!(model::parse(&packet(body.clone())), Err(why), "{body}");
    }
    // Bounded: more entries than any build has keys is not this protocol.
    let many: serde_json::Map<String, Value> = (0..=model::MAX_ENTRIES)
        .map(|n| (format!("k{n}"), json!("on")))
        .collect();
    assert_eq!(
        model::parse(&packet(json!({ "grants": many }))),
        Err(Malformed::TooManyEntries)
    );
    let exactly: serde_json::Map<String, Value> = (0..model::MAX_ENTRIES)
        .map(|n| (format!("k{n}"), json!("on")))
        .collect();
    assert!(model::parse(&packet(json!({ "grants": exactly }))).is_ok());
    // `blocked: null` is the same as none.
    assert!(model::parse(&packet(json!({"grants": {}, "blocked": null}))).is_ok());
}

#[test]
fn an_unusable_rev_is_replaced_by_the_digest_of_the_content() {
    let body = |rev: Value| json!({"grants": {"files": "on"}, "rev": rev});
    let digest = model::parse(&packet(json!({"grants": {"files": "on"}})))
        .unwrap()
        .rev;
    assert!(!digest.is_empty());
    for rev in [
        json!(""),
        json!(7),
        json!("x".repeat(crate::device_links::sync::MAX_REV_CHARS + 1)),
    ] {
        assert_eq!(
            model::parse(&packet(body(rev.clone()))).unwrap().rev,
            digest,
            "{rev}"
        );
    }
    assert_eq!(
        model::parse(&packet(body(json!("mine")))).unwrap().rev,
        "mine"
    );
    assert_eq!(
        model::parse(&packet(body(json!(
            "x".repeat(crate::device_links::sync::MAX_REV_CHARS)
        ))))
        .unwrap()
        .rev
        .len(),
        crate::device_links::sync::MAX_REV_CHARS
    );
}

// ── Building our report, and the rev ───────────────────────────────────────

#[test]
fn a_report_survives_the_wire_unchanged() {
    let mut settings = AppSettings::default();
    settings.gallery_devices.insert("p".into());
    settings.hidden_notifications.insert("p".into());
    let report = local::report(&settings, "p", NO_FACTS);
    let wire = report.to_packet();
    assert_eq!(wire.packet_type, PACKET_TYPE_PERMISSIONS);
    // Through the bytes a link carries.
    let bytes = wire.serialize().unwrap();
    let received = NetworkPacket::deserialize(&bytes).unwrap();
    assert_eq!(model::parse(&received).unwrap(), report);
    // Every key is on the wire; only blocked ones are under `blocked`.
    let grants = wire.body["grants"].as_object().unwrap();
    assert_eq!(grants.len(), Key::ALL.len());
    for key in Key::ALL {
        assert!(Grant::from_wire(grants[key.wire()].as_str().unwrap()).is_some());
    }
    let blocked = wire.body["blocked"].as_object().unwrap();
    assert_eq!(blocked.len(), report.blocked.len());
}

#[test]
fn a_blocked_key_is_sent_as_off() {
    let mut report = Report::empty();
    report.grants.insert(Key::Control, Grant::On);
    report
        .blocked
        .insert(Key::Control, Reason::AccessibilityOff);
    let wire = report.to_packet();
    assert_eq!(wire.body["grants"]["control"], "off");
    assert_eq!(wire.body["blocked"]["control"], "accessibility_off");
}

#[test]
fn the_rev_changes_only_when_the_content_does() {
    let settings = AppSettings::default();
    let first = local::report(&settings, "p", NO_FACTS);
    let second = local::report(&settings, "p", NO_FACTS);
    assert_eq!(first.rev, second.rev);
    // The packet's own id and time are not content.
    let (a, b) = (first.to_packet(), second.to_packet());
    assert_eq!(a.get_str("rev"), b.get_str("rev"));
    assert_eq!(a.get_str("rev"), Some(first.rev.as_str()));
    assert!(first.rev.chars().count() <= crate::device_links::sync::MAX_REV_CHARS);
    // Another peer with the same settings is the same content.
    assert_eq!(local::report(&settings, "q", NO_FACTS).rev, first.rev);

    let mut changed = settings.clone();
    changed.gallery_devices.insert("p".into());
    assert_ne!(local::report(&changed, "p", NO_FACTS).rev, first.rev);
    assert_eq!(
        local::report(&changed, "q", NO_FACTS).rev,
        first.rev,
        "per peer: q is unchanged"
    );
    for facts in [
        Facts {
            terminal_access: true,
            ..NO_FACTS
        },
        Facts {
            control_granted: true,
            ..NO_FACTS
        },
        Facts {
            dnd_available: false,
            ..NO_FACTS
        },
    ] {
        assert_ne!(
            local::report(&settings, "p", facts).rev,
            first.rev,
            "{facts:?}"
        );
    }
}

#[test]
fn the_report_follows_each_per_peer_setting() {
    let mut settings = AppSettings::default();
    let key_grant = |settings: &AppSettings, facts: Facts, key: Key| {
        let report = local::report(settings, "p", facts);
        (report.grant(key), report.blocked(key))
    };
    // The defaults.
    let start = local::report(&settings, "p", NO_FACTS);
    assert_eq!(start.grant(Key::Screen), Grant::Ask, "the portal prompts");
    assert_eq!(start.grant(Key::Files), Grant::On);
    assert_eq!(start.grant(Key::Media), Grant::On);
    assert_eq!(
        start.grant(Key::Notifications),
        Grant::On,
        "shown unless hidden"
    );
    assert_eq!(
        start.grant(Key::Clipboard),
        Grant::from_bool(settings.clipboard_sync)
    );
    for key in [
        Key::Control,
        Key::Terminals,
        Key::Glide,
        Key::Unlock,
        Key::Photos,
        Key::Dnd,
        Key::KeepAwake,
    ] {
        assert_eq!(
            start.grant(key),
            Grant::Off,
            "{key:?} is the person's to turn on"
        );
    }
    // No contacts or calls to give: blocked, not merely off.
    for key in [Key::Contacts, Key::Calls] {
        assert_eq!(start.grant(key), Grant::Off);
        assert_eq!(start.blocked(key), Some(Reason::NotSupported));
    }
    assert_eq!(start.blocked(Key::Dnd), None, "the desktop has a setting");

    settings.hidden_notifications.insert("p".into());
    settings.clipboard_sync = false;
    settings.unlock_devices.insert("p".into());
    settings.gallery_devices.insert("p".into());
    settings.dnd_devices.insert("p".into());
    settings.keep_awake_phones.insert("p".into());
    settings.glide = Some(crate::device_links::glide::GlideSetting {
        device: "p".into(),
        edge: crate::device_links::glide::Edge::Right,
    });
    let on = Facts {
        terminal_access: true,
        control_granted: true,
        dnd_available: true,
    };
    let unlock = if crate::device_links::caps::lacks(crate::core::caps::NO_UNLOCK_CAP) {
        Grant::Off
    } else {
        Grant::On
    };
    for (key, expected) in [
        (Key::Notifications, Grant::Off),
        (Key::Clipboard, Grant::Off),
        (Key::Unlock, unlock),
        (Key::Photos, Grant::On),
        (Key::Dnd, Grant::On),
        (Key::KeepAwake, Grant::On),
        (Key::Glide, Grant::On),
        (Key::Terminals, Grant::On),
        (Key::Control, Grant::On),
    ] {
        assert_eq!(key_grant(&settings, on, key).0, expected, "{key:?}");
    }
    // Per peer: Glide is for one phone only, the others' switches are theirs.
    let other = local::report(&settings, "q", NO_FACTS);
    for key in [
        Key::Glide,
        Key::Unlock,
        Key::Photos,
        Key::Dnd,
        Key::KeepAwake,
    ] {
        assert_eq!(other.grant(key), Grant::Off, "{key:?}");
    }
    assert_eq!(other.grant(Key::Notifications), Grant::On);
    // A desktop with no Do Not Disturb setting says so, whatever the switch.
    let (grant, blocked) = key_grant(
        &settings,
        Facts {
            dnd_available: false,
            ..on
        },
        Key::Dnd,
    );
    assert_eq!((grant, blocked), (Grant::Off, Some(Reason::NotSupported)));
}

#[test]
fn the_local_packet_reads_the_live_settings() {
    let packet = local::packet(&id("live"));
    assert_eq!(packet.packet_type, PACKET_TYPE_PERMISSIONS);
    assert!(model::parse(&packet).is_ok());
}

// ── The store ───────────────────────────────────────────────────────────────

#[test]
fn a_peers_report_lives_in_the_store_until_it_is_forgotten() {
    let peer = id("store");
    assert_eq!(
        store::grant_of(&peer, Key::Clipboard),
        (None, None),
        "never reported"
    );
    assert!(!store::has_report(&peer));

    let report = packet(json!({
        "grants": {"clipboard": "on", "control": "on"},
        "blocked": {"control": "accessibility_off"},
        "rev": "r1",
    }));
    assert!(store::on_packet(&peer, &report));
    assert!(store::has_report(&peer));
    assert_eq!(
        store::grant_of(&peer, Key::Clipboard),
        (Some(Grant::On), None)
    );
    assert_eq!(
        store::grant_of(&peer, Key::Control),
        (Some(Grant::Off), Some(Reason::AccessibilityOff))
    );
    assert_eq!(
        store::grant_of(&peer, Key::Terminals),
        (Some(Grant::Off), None),
        "a missing key reads off once the peer has reported"
    );

    // A later report replaces the earlier one.
    assert!(store::on_packet(
        &peer,
        &packet(json!({"grants": {"clipboard": "off"}}))
    ));
    assert_eq!(
        store::grant_of(&peer, Key::Clipboard),
        (Some(Grant::Off), None)
    );
    // A malformed one is ignored: the last good one stays.
    assert!(!store::on_packet(&peer, &packet(json!({"grants": 4}))));
    assert_eq!(
        store::grant_of(&peer, Key::Clipboard),
        (Some(Grant::Off), None)
    );

    // Another peer is not touched.
    let other = id("store-other");
    assert_eq!(store::grant_of(&other, Key::Clipboard), (None, None));

    store::forget(&peer);
    assert!(!store::has_report(&peer));
    assert_eq!(store::grant_of(&peer, Key::Clipboard), (None, None));
}

/// The store is bounded and process-wide: the test that fills it must not run
/// beside one that needs a free place (they raced, and the second one failed).
static STORE_ROOM: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn unpairing_forgets_what_the_peer_reported() {
    let _room = STORE_ROOM.lock().unwrap_or_else(|e| e.into_inner());
    let peer = id("unpair");
    assert!(store::on_packet(
        &peer,
        &packet(json!({"grants": {"files": "on"}}))
    ));
    store::note_legacy(&peer, json!({"terminalAccess": true}).as_object().unwrap());
    crate::device_links::peers::forget_identity_state(&peer);
    assert!(!store::has_report(&peer));
    assert_eq!(store::grant_of(&peer, Key::Files), (None, None));
    assert_eq!(store::grant_of(&peer, Key::Terminals), (None, None));
}

#[test]
fn the_store_is_bounded() {
    let _room = STORE_ROOM.lock().unwrap_or_else(|e| e.into_inner());
    let report = packet(json!({"grants": {"files": "on"}}));
    let names: Vec<String> = (0..200).map(|n| id(&format!("bound-{n}"))).collect();
    let kept = names
        .iter()
        .filter(|name| store::on_packet(name, &report))
        .count();
    assert!(kept < 200, "it stops taking new peers");
    // A peer it already holds can still update.
    let first = names.iter().find(|name| store::has_report(name)).unwrap();
    assert!(store::on_packet(first, &report));
    for name in &names {
        store::forget(name);
    }
}

#[test]
fn a_report_remembers_its_rev_for_delta_resync_once_applied() {
    let peer = id("resync");
    crate::device_links::sync::forget_device(&peer);
    let body = json!({"grants": {"files": "on"}, "rev": "r7"});
    super::on_report(&peer, Some("phone-1"), &packet(body));
    let have = crate::device_links::sync::have_packet(&peer, Some("phone-1"));
    assert_eq!(have.body["have"]["permissions"], "r7");
    // A malformed one is not applied, so the next `have` does not claim it.
    super::on_report(
        &peer,
        Some("phone-1"),
        &packet(json!({"grants": 1, "rev": "r8"})),
    );
    let have = crate::device_links::sync::have_packet(&peer, Some("phone-1"));
    assert!(have.body["have"].get("permissions").is_none());
    crate::device_links::sync::forget_device(&peer);
    store::forget(&peer);
}

#[test]
fn a_peers_settings_features_are_read_through_the_legacy_map() {
    let peer = id("legacy");
    // A computer's report (the TO_DESK names) and a phone's (TO_PHONE).
    let desktop = packet_of_settings(json!({"features": {
        "terminalAccess": true, "unlockNearby": false, "galleryAccepted": true,
        "keepAwakeAllowed": false, "dndSync": true, "glide": true, "control": false,
        "somethingElse": true, "clipboard": "yes"
    }}));
    crate::device_links::asks::on_phone_report(&peer, &desktop);
    for (key, grant) in [
        (Key::Terminals, Grant::On),
        (Key::Unlock, Grant::Off),
        (Key::Photos, Grant::On),
        (Key::KeepAwake, Grant::Off),
        (Key::Dnd, Grant::On),
        (Key::Glide, Grant::On),
        (Key::Control, Grant::Off),
    ] {
        assert_eq!(store::grant_of(&peer, key), (Some(grant), None), "{key:?}");
    }
    // Not reported, not a boolean, not a permission: nothing.
    assert_eq!(store::grant_of(&peer, Key::Notifications), (None, None));
    assert_eq!(store::grant_of(&peer, Key::Clipboard), (None, None));
    assert!(
        !store::has_report(&peer),
        "this is not a permissions report"
    );

    let phone = packet_of_settings(
        json!({"features": {"contacts": true, "photos": false}, "prompts": "on"}),
    );
    crate::device_links::asks::on_phone_report(&peer, &phone);
    assert_eq!(
        store::grant_of(&peer, Key::Contacts),
        (Some(Grant::On), None)
    );
    assert_eq!(
        store::grant_of(&peer, Key::Photos),
        (Some(Grant::Off), None)
    );
    assert_eq!(
        store::grant_of(&peer, Key::Terminals),
        (None, None),
        "the newest settings report replaces the older one"
    );

    // Once the peer sends the neutral packet, that is the truth.
    assert!(store::on_packet(
        &peer,
        &packet(json!({"grants": {"contacts": "ask"}}))
    ));
    assert_eq!(
        store::grant_of(&peer, Key::Contacts),
        (Some(Grant::Ask), None)
    );
    crate::device_links::peers::forget_identity_state(&peer);
}

fn packet_of_settings(body: Value) -> NetworkPacket {
    let mut packet = NetworkPacket::new(crate::device_links::packet::PACKET_TYPE_SETTINGS);
    for (key, value) in body.as_object().unwrap() {
        packet.body.insert(key.clone(), value.clone());
    }
    packet
}

#[test]
fn the_neutral_names_are_asks_too() {
    use crate::device_links::asks::asked_keys;
    let request = |set: Value| {
        let mut packet =
            NetworkPacket::new(crate::device_links::packet::PACKET_TYPE_SETTINGS_REQUEST);
        packet.set("set", set);
        packet
    };
    let neutral = request(json!({
        "terminals": true, "unlock": true, "photos": true, "dnd": true,
        "keepAwake": true, "glide": true, "control": true,
        // Not asks of this computer: settable keys and keys it cannot grant.
        "clipboard": true, "notifications": true, "screen": true, "files": true,
        "media": true, "contacts": true, "calls": true, "x": true
    }));
    let mut asked = asked_keys(&neutral, false);
    asked.sort_unstable();
    assert_eq!(
        asked,
        [
            "control",
            "dndSync",
            "galleryAccepted",
            "glide",
            "keepAwakeAllowed",
            "terminalAccess",
            "unlockNearby"
        ]
    );
    // `keepAwake` is the settable stay-awake once allowed: not an ask then.
    assert!(!asked_keys(&neutral, true).contains(&"keepAwakeAllowed"));
    // The legacy names still work, and a name in both forms is one ask.
    let legacy = request(
        json!({"terminalAccess": true, "terminals": true, "unlockNearby": true, "dndSync": false}),
    );
    assert_eq!(
        asked_keys(&legacy, false),
        ["terminalAccess", "unlockNearby"]
    );
    // Only `true` asks.
    assert!(asked_keys(
        &request(json!({"terminals": false, "unlock": "yes"})),
        false
    )
    .is_empty());
    // The answerer's person alone turns anything on: an ask only queues.
    let phone = id("ask-neutral");
    crate::device_links::asks::on_phone_request(&phone, &request(json!({"terminals": true})));
    let waiting = crate::device_links::asks::incoming();
    assert!(waiting
        .iter()
        .any(|ask| ask.device == phone && ask.key == "terminalAccess"));
    assert!(!crate::device_links::config::terminal_access_allowed(
        &phone
    ));
    crate::device_links::asks::take_incoming(&phone, "terminalAccess");
    // "Not now", then the link comes back and the phone repeats its ask.
    crate::device_links::asks::note_declined_here(&phone, "terminalAccess");
    crate::device_links::asks::on_phone_request(&phone, &request(json!({"terminals": true})));
    assert!(!crate::device_links::asks::incoming()
        .iter()
        .any(|ask| ask.device == phone));
}

// ── The feed for a live peer ───────────────────────────────────────────────

fn handover(peer: &str, types: &[&str]) {
    let list: Vec<String> = types.iter().map(|name| name.to_string()).collect();
    crate::device_links::features::record_peer_profile(peer, &list, &list);
}

#[test]
fn negotiated_is_the_handover_intersection() {
    use crate::device_links::packet::*;
    let peer = id("negotiated");
    crate::device_links::features::forget_peer_profile(&peer);
    assert_eq!(
        super::view::negotiated(&peer, Key::Screen),
        Negotiated::NoHandover
    );
    assert_eq!(
        super::view::negotiated(&peer, Key::Terminals),
        Negotiated::NoHandover
    );

    handover(&peer, &[PACKET_TYPE_PING]);
    // The screen exchange is `desklink.remote-session.v1`: no packet type
    // gates it, only the peer's caps (below), so a handover alone allows it.
    assert_eq!(super::view::negotiated(&peer, Key::Screen), Negotiated::Yes);
    assert_eq!(
        super::view::negotiated(&peer, Key::Clipboard),
        Negotiated::Missing
    );
    assert_eq!(
        super::view::negotiated(&peer, Key::Terminals),
        Negotiated::Yes,
        "the terminal channel needs no feature packet"
    );

    handover(&peer, &[PACKET_TYPE_MOUSEPAD_REQUEST]);
    assert_eq!(super::view::negotiated(&peer, Key::Screen), Negotiated::Yes);
    assert_eq!(
        super::view::negotiated(&peer, Key::Control),
        Negotiated::Yes
    );
    assert_eq!(
        super::view::negotiated(&peer, Key::Clipboard),
        Negotiated::Missing
    );
    // A peer that says it cannot share a screen is judged by that.
    let mut info = crate::device_links::device_info::DeviceInfo::local(peer.clone(), "Peer".into());
    info.caps = vec!["screen.view".into()];
    crate::device_links::caps::record_peer(&info);
    assert_eq!(
        super::view::negotiated(&peer, Key::Screen),
        Negotiated::NotOnPeer
    );
    crate::device_links::caps::forget_peer(&peer);
    crate::device_links::features::forget_peer_profile(&peer);
}

#[test]
fn every_key_names_the_packets_it_needs_from_our_own_profile() {
    for key in Key::ALL {
        for packet in super::view::packets_for(key) {
            assert!(
                crate::device_links::features::is_webrtc_feature(packet),
                "{key:?}: {packet} is not in the profile, so it would never negotiate"
            );
        }
    }
}

#[test]
fn an_older_phone_that_sends_no_permissions_is_judged_by_what_it_does_say() {
    use crate::device_links::packet::PACKET_TYPE_MOUSEPAD_REQUEST;
    let peer = id("older");
    crate::device_links::peers::forget_identity_state(&peer);
    handover(&peer, &[PACKET_TYPE_MOUSEPAD_REQUEST]);
    // It prompts at every share: `ask`, enabled.
    assert_eq!(
        super::view::effective_for(&peer, Key::Screen),
        Effective::Enabled
    );
    // It never said anything about control: ask it.
    assert_eq!(
        super::view::effective_for(&peer, Key::Control),
        Effective::AskPeer(Key::Control)
    );
    // Its settings report says control is off, then on.
    crate::device_links::asks::on_phone_report(
        &peer,
        &packet_of_settings(json!({"features": {"control": false}})),
    );
    assert_eq!(
        super::view::effective_for(&peer, Key::Control),
        Effective::AskPeer(Key::Control)
    );
    crate::device_links::asks::on_phone_report(
        &peer,
        &packet_of_settings(json!({"features": {"control": true}})),
    );
    assert_eq!(
        super::view::effective_for(&peer, Key::Control),
        Effective::Enabled
    );
    crate::device_links::features::forget_peer_profile(&peer);
    crate::device_links::peers::forget_identity_state(&peer);
}

#[test]
fn a_peer_that_reports_is_judged_by_its_report() {
    use crate::device_links::packet::PACKET_TYPE_MOUSEPAD_REQUEST;
    let peer = id("reports");
    crate::device_links::peers::forget_identity_state(&peer);
    crate::device_links::features::forget_peer_profile(&peer);
    // Before the handover everything is connecting, report or not.
    assert!(store::on_packet(
        &peer,
        &packet(json!({"grants": {"screen": "on", "control": "off"}}))
    ));
    assert_eq!(
        super::view::effective_for(&peer, Key::Screen),
        Effective::Disabled(Why::Connecting)
    );
    handover(&peer, &[PACKET_TYPE_MOUSEPAD_REQUEST]);
    assert_eq!(
        super::view::effective_for(&peer, Key::Screen),
        Effective::Enabled
    );
    assert_eq!(
        super::view::effective_for(&peer, Key::Control),
        Effective::AskPeer(Key::Control)
    );
    // A peer that reports and has not said `screen` has it off: ask.
    assert!(store::on_packet(&peer, &packet(json!({"grants": {}}))));
    assert_eq!(
        super::view::effective_for(&peer, Key::Screen),
        Effective::AskPeer(Key::Screen)
    );
    // Blocked by its OS.
    assert!(store::on_packet(
        &peer,
        &packet(json!({
            "grants": {"control": "on"}, "blocked": {"control": "accessibility_off"}
        }))
    ));
    assert_eq!(
        super::view::effective_for(&peer, Key::Control),
        Effective::Disabled(Why::Peer(Reason::AccessibilityOff))
    );
    // Its build lacks the packet (the handover has no mousepad).
    handover(&peer, &[crate::device_links::packet::PACKET_TYPE_PING]);
    assert_eq!(
        super::view::effective_for(&peer, Key::Control),
        Effective::Disabled(Why::Peer(Reason::NotSupported))
    );
    let rows = super::view::rows(&peer);
    assert_eq!(rows.len(), Key::ALL.len());
    assert!(rows.iter().zip(Key::ALL).all(|(row, key)| row.key == key));
    crate::device_links::features::forget_peer_profile(&peer);
    crate::device_links::peers::forget_identity_state(&peer);
}

// ── On the wire: profile and registry symmetry ─────────────────────────────

#[test]
fn the_type_is_carried_both_ways_and_in_the_shared_profile() {
    use crate::device_links::features::{webrtc_capabilities, FeatureRegistry};
    assert_eq!(PACKET_TYPE_PERMISSIONS, "desklink.permissions");
    let registry = FeatureRegistry::desktop();
    for list in [
        registry.incoming_capabilities(),
        registry.outgoing_capabilities(),
    ] {
        assert!(
            webrtc_capabilities(list)
                .iter()
                .any(|name| name == PACKET_TYPE_PERMISSIONS),
            "in both handover lists: it is a report each side sends and reads"
        );
    }
    assert!(crate::device_links::features::is_webrtc_feature(
        PACKET_TYPE_PERMISSIONS
    ));
    let profile: Value =
        serde_json::from_str(include_str!("../../../testdata/profile.json")).unwrap();
    for side in ["desk", "phone"] {
        assert!(
            strings(&profile[side])
                .iter()
                .any(|name| name == PACKET_TYPE_PERMISSIONS),
            "{side}"
        );
    }
    let types: Value =
        serde_json::from_str(include_str!("../../../testdata/packet_types.json")).unwrap();
    assert!(strings(&types["packetTypes"])
        .iter()
        .any(|name| name == PACKET_TYPE_PERMISSIONS));
}

#[test]
fn it_is_a_digested_snapshot_and_fits_the_have() {
    assert!(crate::device_links::sync::FEATURES.contains(&"permissions"));
    assert!(
        crate::device_links::sync::FEATURES.len() <= crate::device_links::sync::MAX_HAVE_ENTRIES
    );
    // A full report is far below the envelope limit.
    let wire = local::report(&AppSettings::default(), "p", NO_FACTS).to_packet();
    assert!(crate::device_links::webrtc::fits_on_wire(&wire));
}

// ---- The compatibility matrix (`docs/ANY-TO-ANY.md` section 8) ----

mod compat_matrix {
    use super::*;
    use crate::device_links::caps;
    use crate::device_links::device_info::DeviceInfo;
    use crate::device_links::packet::*;
    use std::collections::BTreeSet;

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    /// The caps of a device of `kind` as this build derives them: a phone
    /// or tablet sending lists like Android's (Glide, a terminal, unlock
    /// and the rest listed, as it does) and no `caps`; a desktop as itself.
    fn caps_of(kind: &str) -> BTreeSet<String> {
        if kind == "desktop" {
            return caps::local().into_iter().collect();
        }
        let mut info = DeviceInfo::local(format!("matrix-{kind}"), kind.into());
        info.device_type = kind.into();
        info.caps = Vec::new();
        info.incoming_capabilities = strings(&[
            PACKET_TYPE_SCREEN_REQUEST,
            PACKET_TYPE_MOUSEPAD_REQUEST,
            PACKET_TYPE_SHARE_INPUT_DEVICES_REQUEST,
            PACKET_TYPE_NOTIFICATION,
        ]);
        info.outgoing_capabilities = strings(&[
            PACKET_TYPE_SCREEN_READY,
            PACKET_TYPE_MOUSEPAD_REQUEST,
            PACKET_TYPE_SHARE_INPUT_DEVICES_REQUEST,
            PACKET_TYPE_NOTIFICATION,
        ]);
        let mut caps = info.effective_caps();
        // What an Android build also says itself.
        caps.extend(strings(&["screen.share", "screen.view"]));
        caps
    }

    fn key_of(feature: &str) -> Option<Key> {
        Some(match feature {
            "keepAwake" => Key::KeepAwake,
            "unlock" => Key::Unlock,
            "terminals" => Key::Terminals,
            "glide" => Key::Glide,
            "dnd" => Key::Dnd,
            "screen" => Key::Screen,
            "control" => Key::Control,
            "files" => Key::Files,
            "clipboard" => Key::Clipboard,
            "media" => Key::Media,
            "notifications" => Key::Notifications,
            "calls" => Key::Calls,
            "contacts" => Key::Contacts,
            _ => return None, // notes, bucket: no permission row
        })
    }

    /// The caps of a phone or tablet that sends its own `caps` (what Android
    /// says: the shared fixture's list plus `bucket.vv2`) for the same lists.
    fn sent_caps_of(kind: &str) -> BTreeSet<String> {
        if kind == "desktop" {
            return caps::local().into_iter().collect();
        }
        let mut info = DeviceInfo::local(format!("matrix-sent-{kind}"), kind.into());
        info.device_type = kind.into();
        info.incoming_capabilities = strings(&[
            PACKET_TYPE_SCREEN_REQUEST,
            PACKET_TYPE_MOUSEPAD_REQUEST,
            PACKET_TYPE_SHARE_INPUT_DEVICES_REQUEST,
            PACKET_TYPE_NOTIFICATION,
        ]);
        info.outgoing_capabilities = strings(&[
            PACKET_TYPE_SCREEN_READY,
            PACKET_TYPE_MOUSEPAD_REQUEST,
            PACKET_TYPE_SHARE_INPUT_DEVICES_REQUEST,
            PACKET_TYPE_NOTIFICATION,
        ]);
        info.caps = Vec::new();
        let mut sent: BTreeSet<String> = info.effective_caps();
        sent.extend(strings(&["screen.share", "screen.view", caps::BUCKET_VV2]));
        info.caps = sent.into_iter().collect();
        info.effective_caps()
    }

    #[test]
    fn a_phone_that_sends_its_caps_walks_the_matrix_like_one_that_does_not() {
        for actor in ["phone", "tablet", "desktop"] {
            for target in ["phone", "tablet", "desktop"] {
                let (a, b) = (caps_of(actor), caps_of(target));
                let (sa, sb) = (sent_caps_of(actor), sent_caps_of(target));
                for key in [Key::Clipboard, Key::Notifications, Key::Screen] {
                    assert_eq!(
                        super::super::effective::compat(key, &a, &b),
                        super::super::effective::compat(key, &sa, &sb),
                        "{key:?}: {actor}->{target}"
                    );
                }
            }
        }
        // Only the bucket cap differs.
        let derived = caps_of("phone");
        let mut sent = sent_caps_of("phone");
        assert!(sent.remove(caps::BUCKET_VV2));
        assert_eq!(sent, derived);
    }

    #[test]
    fn every_row_of_the_shared_matrix_holds_for_every_pair_and_a_tablet_is_a_phone() {
        let f: Value =
            serde_json::from_str(include_str!("../../../testdata/compat_matrix.json")).unwrap();
        assert_eq!(f["tabletBehavesAsPhone"], true);
        let mut walked = 0;
        for (feature, pairs) in f["features"].as_object().unwrap() {
            let Some(key) = key_of(feature) else { continue };
            for (pair, want) in pairs.as_object().unwrap() {
                let (actor, target) = pair.split_once("->").unwrap();
                // A phone stands for a tablet too: both are walked.
                let phones: &[&str] = &["phone", "tablet"];
                let kinds = |kind: &str| -> Vec<String> {
                    if kind == "phone" {
                        phones.iter().map(|k| k.to_string()).collect()
                    } else {
                        vec![kind.to_string()]
                    }
                };
                for actor_kind in kinds(actor) {
                    for target_kind in kinds(target) {
                        let enabled = want == "enabled";
                        assert_eq!(
                            super::super::effective::compat(
                                key,
                                &caps_of(&actor_kind),
                                &caps_of(&target_kind)
                            ),
                            enabled,
                            "{feature}: {actor_kind}->{target_kind} must be {want}"
                        );
                        walked += 1;
                    }
                }
            }
        }
        assert!(walked >= 13 * 4, "{walked}");
    }

    #[test]
    fn a_disabled_row_says_not_available_on_the_peer_and_a_report_cannot_override_it() {
        let _room = super::STORE_ROOM.lock().unwrap_or_else(|e| e.into_inner());
        // The desktop's own view of a phone: keep awake, unlock and terminals are not
        // the phone's to host, so they are disabled with the reason, whatever the
        // phone reports; Glide (the phone receives the pointer), calls and DND are
        // the phone's.
        let phone = "matrix-view-phone";
        let mut info = DeviceInfo::local(phone.into(), "Pixel 9".into());
        info.device_type = "phone".into();
        info.caps = Vec::new();
        caps::record_peer(&info);
        crate::device_links::features::record_peer_profile(phone, &[], &[]);
        let mut report = NetworkPacket::new(PACKET_TYPE_PERMISSIONS);
        report.set("rev", "r1");
        report.set(
            "grants",
            json!({"keepAwake": "on", "unlock": "on", "terminals": "on", "glide": "on"}),
        );
        store::on_packet(phone, &report);
        for key in [Key::KeepAwake, Key::Unlock, Key::Terminals] {
            let shown = super::super::view::effective_for(phone, key);
            assert_eq!(shown, Effective::Disabled(Why::NotAvailable), "{key:?}");
            let Effective::Disabled(why) = shown else {
                unreachable!()
            };
            assert_eq!(why.words("Pixel 9"), "Not available on Pixel 9");
            assert_eq!(why.wire(), "not_supported");
        }
        for key in [Key::Glide, Key::Calls, Key::Contacts, Key::Dnd, Key::Screen] {
            assert!(
                !matches!(
                    super::super::view::effective_for(phone, key),
                    Effective::Disabled(Why::NotAvailable)
                ),
                "{key:?}"
            );
        }
        // Two desktops: keep awake works, Glide and calls and DND do not (no host).
        let desk = "matrix-view-desk";
        caps::record_peer(&DeviceInfo::local(desk.into(), "Desk".into()));
        crate::device_links::features::record_peer_profile(desk, &[], &[]);
        for (key, off) in [
            (Key::KeepAwake, false),
            (Key::Glide, true), // no desktop receives the pointer yet
            (Key::Calls, true),
            (Key::Contacts, true),
            (Key::Dnd, true),
            (Key::Unlock, true),
            (Key::Terminals, true),
        ] {
            assert_eq!(
                super::super::view::effective_for(desk, key)
                    == Effective::Disabled(Why::NotAvailable),
                off,
                "{key:?}"
            );
        }
        caps::forget_peer(phone);
        caps::forget_peer(desk);
        store::forget(phone);
    }
}
