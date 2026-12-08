//! The shared protocol fixtures that need nothing of the app: they run
//! against the core crate alone (`cargo test --manifest-path core/Cargo.toml`).
//! The fixtures are the files shared with the phone (`protocol/testdata/
//! desklink_v9/`, copied byte for byte to `testdata/`).

use serde_json::Value;

fn load(text: &str) -> Value {
    serde_json::from_str(text).expect("a fixture is valid JSON")
}

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .expect("a list")
        .iter()
        .map(|item| item.as_str().expect("a string").to_string())
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn byte_filled(value: &Value, key: &str) -> u8 {
    value[key].as_u64().unwrap_or_else(|| panic!("{key}")) as u8
}

#[test]
fn the_qr_proof_is_the_phones() {
    let f = load(include_str!("../../testdata/qr_proof.json"));
    let proof = desklink_core::pairing_qr::proof(
        &[byte_filled(&f, "secretByte"); 32],
        f["desk"].as_str().unwrap(),
        f["phone"].as_str().unwrap(),
        &[byte_filled(&f, "nonceDeskByte"); 32],
        &[byte_filled(&f, "noncePhoneByte"); 32],
    )
    .unwrap();
    assert_eq!(hex(&proof), f["proofHex"].as_str().unwrap());
}

#[test]
fn the_qr_payload_shapes_are_the_phones() {
    use desklink_core::pairing_qr::parse_payload;
    let f = load(include_str!("../../testdata/qr_payload.json"));
    for case in f["valid"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let got =
            parse_payload(case["uri"].as_str().unwrap()).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(
            got.version as u64,
            case["version"].as_u64().unwrap(),
            "{name}"
        );
        assert_eq!(got.shower_id, case["showerId"].as_str().unwrap(), "{name}");
        assert_eq!(
            got.scanner_id.as_deref(),
            case["scannerId"].as_str(),
            "{name}"
        );
        assert_eq!(got.fp, [byte_filled(&f, "fpByte"); 32], "{name}");
        assert_eq!(got.secret, [byte_filled(&f, "secretByte"); 32], "{name}");
        assert_eq!(got.host.as_deref(), case["host"].as_str(), "{name}");
        let addresses: Vec<String> = got.addresses.iter().map(|a| a.to_string()).collect();
        assert_eq!(addresses, strings(&case["addresses"]), "{name}");
        assert_eq!(got.port.map(u64::from), case["port"].as_u64(), "{name}");
    }
    for case in f["refused"].as_array().unwrap() {
        assert!(
            parse_payload(case["uri"].as_str().unwrap()).is_err(),
            "{}",
            case["name"]
        );
    }
}

#[test]
fn notes_merge_as_written() {
    let f = load(include_str!("../../testdata/notes_merge.json"));
    for case in f["cases"].as_array().unwrap() {
        let outcome = desklink_core::notes::merge_for_fixture(&case["local"], &case["incoming"]);
        assert_eq!(
            outcome,
            case["outcome"].as_str().unwrap(),
            "{}",
            case["name"]
        );
    }
}

#[test]
fn caps_are_derived_and_sent_as_the_shared_fixture_says() {
    let f = load(include_str!("../../testdata/caps_derive.json"));
    for case in f["cases"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let mobile = matches!(case["kind"].as_str().unwrap(), "phone" | "tablet");
        let (incoming, outgoing) = (strings(&case["incoming"]), strings(&case["outgoing"]));
        let expected: std::collections::BTreeSet<String> =
            strings(&case["expectedCaps"]).into_iter().collect();
        assert_eq!(
            desklink_core::caps::effective(&[], &incoming, &outgoing, mobile),
            expected,
            "{name}"
        );
        let mut said = expected.clone();
        if case["sendsBucketVv2"] == true {
            said.insert(desklink_core::caps::BUCKET_VV2.to_string());
        }
        let said_list: Vec<String> = said.iter().cloned().collect();
        assert_eq!(
            desklink_core::caps::effective(&said_list, &incoming, &outgoing, mobile),
            said,
            "{name}"
        );
    }
}

#[test]
fn notes_items_per_packet_is_the_phones() {
    let f = load(include_str!("../../testdata/wire_values.json"));
    assert_eq!(
        f["notesItemsPerPacket"].as_u64(),
        Some(desklink_core::notes::MAX_ITEMS_PER_PACKET as u64)
    );
}
