//! QR-code pairing: scan once, nothing to type or compare.
//!
//! The desktop shows `desklink://pair?v=1&id=..&fp=..&s=..&h=..`:
//!
//! * `fp` — SHA-256 of this desktop's certificate (DER). The phone refuses the
//!   TLS link unless the certificate it sees hashes to this, so the phone pins
//!   the desktop out of band (Syncthing-style device ids).
//! * `s` — a 32-byte one-time secret. The phone proves it scanned the code by
//!   sending `desklink.pair.qr` with an HMAC over both ids and both certificate
//!   fingerprints. The desktop computes the phone's fingerprint from the
//!   certificate the link actually presented, so a relaying attacker — who must
//!   present its own certificate — cannot produce a valid proof.
//! * `h` — a LAN address hint (`ip:port`) so the phone can dial without
//!   waiting for discovery; kept for older phones.
//! * `a` and `p` — every LAN IPv4 address of this computer (comma-separated,
//!   virtual interfaces left out) and its TCP port: a newer phone dials them
//!   all at once, with the pinned TLS check, and needs no discovery at all.
//!
//! Either device may show a code and either may scan it (any-to-any,
//! `docs/ANY-TO-ANY.md` section 5): the *shower* verifies, the *scanner*
//! proves, and the wire says `showerId` / `scannerId` instead of desktop and
//! phone. Two shapes exist, both parsed by [`parse_payload`] and pinned by
//! `testdata/qr_payload.json`:
//!
//! * **v1** (what every shipped build emits and reads): `v=1&id=<shower>&fp=..&s=..`.
//!   `id` is the shower and the scanner is whoever scans (a phone).
//! * **v2** (this build and newer, never read by older ones, which refuse
//!   `v=2`): `v=2&showerId=<shower>[&scannerId=<scanner>]&fp=..&s=..`. A
//!   `scannerId` binds the code to one device: any other scanner is refused.
//!
//! A code is shown as v1 unless it is addressed to a named scanner, so a
//! phone that predates this keeps scanning it.
//!
//! Only one code is live at a time; it expires after 5 minutes, is consumed by
//! the first valid proof, and is burned after 3 bad ones.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use openssl::hash::{hash, MessageDigest};
use openssl::pkey::PKey;
use openssl::sign::Signer;

const LIFETIME: Duration = Duration::from_secs(300);
/// Wrong proofs one device (by the certificate fingerprint its link
/// presented) may offer for one code. Counted per device, not for the code:
/// three bad proofs from anybody on the network used to burn the code and
/// leave the real phone "expired".
const MAX_FAILURES: u8 = 3;
/// Wrong proofs from all devices together that finally burn the code (the
/// proof is a 256-bit MAC: this only bounds the noise).
const MAX_TOTAL_FAILURES: u32 = 30;
const MAC_LABEL: &str = "desklink-qr-v1";

struct Pending {
    secret: [u8; 32],
    expires_at: Instant,
    /// Wrong proofs so far, by the presenting device's fingerprint.
    failures: std::collections::HashMap<[u8; 32], u8>,
    total_failures: u32,
    uri: String,
    /// What the address part of the code was built from, to be rebuilt when
    /// this computer's addresses change while the code is on screen.
    desktop_id: String,
    fp: [u8; 32],
    generation: u64,
    /// The one device this code is addressed to (a v2 code), if any.
    scanner_id: Option<String>,
}

static PENDING: Mutex<Option<Pending>> = Mutex::new(None);

/// Identifies one code. Bumped by [`start`] and [`cancel`] and by nothing
/// else, so a link admitted for a code can tell that *that* code is still the
/// live one even after [`refresh_addresses`] gave it a new address list (the
/// URI text changes then; the generation does not).
static GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn next_generation() -> u64 {
    GENERATION.fetch_add(1, std::sync::atomic::Ordering::AcqRel) + 1
}

/// The secret of the code that was last replaced, withdrawn or let expire, so
/// a phone that scans it afterwards is told it *expired* (and the person is
/// shown a new one) instead of "invalid". Only that one; only its secret.
static RETIRED: Mutex<Option<[u8; 32]>> = Mutex::new(None);

/// How many times a retired code was scanned and refused, for the pairing
/// page to take (see [`take_expired_notice`]).
static EXPIRED_SCANS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn retire(secret: [u8; 32]) {
    if let Ok(mut retired) = RETIRED.lock() {
        *retired = Some(secret);
    }
}

/// Whether a phone scanned a code that has expired since the last call: the
/// pairing page says so and shows the new code.
pub fn take_expired_notice() -> bool {
    EXPIRED_SCANS.swap(0, std::sync::atomic::Ordering::AcqRel) > 0
}

/// Whether `received` is the proof of the retired code.
fn matches_retired(
    received: &[u8],
    desktop_id: &str,
    phone_id: &str,
    desktop_fp: &[u8; 32],
    phone_fp: &[u8; 32],
) -> bool {
    let Some(secret) = RETIRED.lock().ok().and_then(|retired| *retired) else {
        return false;
    };
    proof(&secret, desktop_id, phone_id, desktop_fp, phone_fp).is_ok_and(|expected| {
        received.len() == expected.len() && openssl::memcmp::eq(received, &expected)
    })
}

/// Tests that use the one live code take this first: they share it.
#[cfg(any(test, feature = "test-support"))]
pub static TEST_LOCK: Mutex<()> = Mutex::new(());

/// The live code's secret, for a test to compute a phone's proof.
#[cfg(any(test, feature = "test-support"))]
pub fn live_secret() -> Option<[u8; 32]> {
    PENDING.lock().ok()?.as_ref().map(|pending| pending.secret)
}

/// SHA-256 of a DER certificate.
pub fn fingerprint(certificate_der: &[u8]) -> Result<[u8; 32], String> {
    let digest = hash(MessageDigest::sha256(), certificate_der).map_err(|e| e.to_string())?;
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    Ok(out)
}

/// Starts a new pairing code, replacing any previous one, and returns its URI.
pub fn start(
    desktop_id: &str,
    desktop_certificate_der: &[u8],
    host: Option<String>,
    addresses: &[std::net::Ipv4Addr],
    port: u16,
) -> Result<String, String> {
    start_for(
        desktop_id,
        None,
        desktop_certificate_der,
        host,
        addresses,
        port,
    )
}

/// [`start`] for a code addressed to one scanner (`scanner_id`): shown in the
/// v2 shape, and refused for any other device.
pub fn start_for(
    desktop_id: &str,
    scanner_id: Option<&str>,
    desktop_certificate_der: &[u8],
    host: Option<String>,
    addresses: &[std::net::Ipv4Addr],
    port: u16,
) -> Result<String, String> {
    let mut secret = [0u8; 32];
    openssl::rand::rand_bytes(&mut secret).map_err(|e| e.to_string())?;
    let fp = fingerprint(desktop_certificate_der)?;
    let uri = build_uri(desktop_id, scanner_id, &fp, &secret, host, addresses, port);
    let mut pending = PENDING
        .lock()
        .map_err(|_| "QR pairing state poisoned".to_string())?;
    // The code on screen is replaced: the old one is spent, and scanning it
    // is "expired".
    if let Some(old) = pending.as_ref() {
        retire(old.secret);
    }
    *pending = Some(Pending {
        secret,
        expires_at: Instant::now() + LIFETIME,
        failures: std::collections::HashMap::new(),
        total_failures: 0,
        uri: uri.clone(),
        desktop_id: desktop_id.to_string(),
        fp,
        generation: next_generation(),
        scanner_id: scanner_id.map(str::to_string),
    });
    Ok(uri)
}

fn build_uri(
    shower_id: &str,
    scanner_id: Option<&str>,
    fp: &[u8; 32],
    secret: &[u8; 32],
    host: Option<String>,
    addresses: &[std::net::Ipv4Addr],
    port: u16,
) -> String {
    let mut uri = match scanner_id {
        None => format!("desklink://pair?v=1&id={shower_id}"),
        Some(scanner) => {
            format!("desklink://pair?v=2&showerId={shower_id}&scannerId={scanner}")
        }
    };
    uri.push_str(&format!(
        "&fp={}&s={}",
        URL_SAFE_NO_PAD.encode(fp),
        URL_SAFE_NO_PAD.encode(secret),
    ));
    if let Some(host) = host {
        uri.push_str("&h=");
        uri.push_str(&host);
    }
    if !addresses.is_empty() {
        let list: Vec<String> = addresses.iter().map(ToString::to_string).collect();
        uri.push_str(&format!("&a={}&p={port}", list.join(",")));
    }
    uri
}

/// This computer's addresses changed while a code is on screen: the same code
/// (same secret, same expiry, so a phone that already scanned it still pairs)
/// with the new addresses. Without it the phone dials addresses that are gone
/// for up to the code's five minutes. Returns whether a live code was updated.
pub fn refresh_addresses(
    host: Option<String>,
    addresses: &[std::net::Ipv4Addr],
    port: u16,
) -> bool {
    let Ok(mut pending) = PENDING.lock() else {
        return false;
    };
    let Some(live) = pending
        .as_mut()
        .filter(|live| live.expires_at > Instant::now())
    else {
        return false;
    };
    let uri = build_uri(
        &live.desktop_id,
        live.scanner_id.as_deref(),
        &live.fp,
        &live.secret,
        host,
        addresses,
        port,
    );
    if uri == live.uri {
        return false;
    }
    live.uri = uri;
    true
}

/// Withdraws the live code (the dialog was closed).
pub fn cancel() {
    if let Ok(mut pending) = PENDING.lock() {
        if let Some(old) = pending.as_ref() {
            retire(old.secret);
        }
        *pending = None;
    }
    next_generation();
}

/// The generation of the live, unexpired code, or `None` when there is none.
/// A QR-only link holds the generation it was admitted under and lives while
/// this still returns it.
pub fn live_generation() -> Option<u64> {
    let pending = PENDING.lock().ok()?;
    pending
        .as_ref()
        .filter(|pending| pending.expires_at > Instant::now())
        .map(|pending| pending.generation)
}

/// The URI of the live, unexpired code, for the UI to render.
pub fn current_uri() -> Option<String> {
    let pending = PENDING.lock().ok()?;
    pending
        .as_ref()
        .filter(|pending| pending.expires_at > Instant::now())
        .map(|pending| pending.uri.clone())
}

/// What a scanned code says, in the any-to-any names. (A computer only shows
/// codes today; this is the scanner's half, pinned by `qr_payload.json`.)
#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Payload {
    /// 1 or 2 (see the module comment).
    pub version: u8,
    /// The device showing the code: it verifies the proof.
    pub shower_id: String,
    /// The one device the code is for (v2 only); `None` = whoever scans.
    pub scanner_id: Option<String>,
    /// SHA-256 of the shower's certificate.
    pub fp: [u8; 32],
    pub secret: [u8; 32],
    pub host: Option<String>,
    pub addresses: Vec<std::net::Ipv4Addr>,
    pub port: Option<u16>,
}

#[allow(dead_code)]
/// Parses a `desklink://pair?...` code of either shape. A v1 code names its
/// shower as `id` and has no scanner; a v2 code needs `showerId`. Anything
/// else (another version, a missing field, a short key) is refused.
pub fn parse_payload(uri: &str) -> Result<Payload, String> {
    let query = uri
        .strip_prefix("desklink://pair?")
        .ok_or("Not a DeskLink pairing code")?;
    let get = |name: &str| {
        query
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value.to_string())
            .filter(|value| !value.is_empty())
    };
    let version: u8 = match get("v").as_deref() {
        Some("1") => 1,
        Some("2") => 2,
        _ => return Err("Unsupported pairing code version".to_string()),
    };
    let (shower_id, scanner_id) = if version == 1 {
        (get("id").ok_or("The pairing code has no device id")?, None)
    } else {
        (
            get("showerId").ok_or("The pairing code has no shower id")?,
            get("scannerId"),
        )
    };
    let key = |name: &str| -> Result<[u8; 32], String> {
        let bytes = URL_SAFE_NO_PAD
            .decode(get(name).ok_or(format!("The pairing code has no {name}"))?)
            .map_err(|_| format!("Malformed {name} in the pairing code"))?;
        bytes
            .try_into()
            .map_err(|_| format!("Malformed {name} in the pairing code"))
    };
    let addresses = get("a")
        .map(|list| {
            list.split(',')
                .filter_map(|ip| ip.parse().ok())
                .collect::<Vec<std::net::Ipv4Addr>>()
        })
        .unwrap_or_default();
    Ok(Payload {
        version,
        shower_id,
        scanner_id,
        fp: key("fp")?,
        secret: key("s")?,
        host: get("h"),
        addresses,
        port: get("p").and_then(|port| port.parse().ok()),
    })
}

/// The proof both apps compute: HMAC-SHA256(secret, label‖ids‖fingerprints).
/// Mirrored by `QrPairing.proof` on Android — keep the message identical.
pub fn proof(
    secret: &[u8],
    desktop_id: &str,
    phone_id: &str,
    desktop_fp: &[u8; 32],
    phone_fp: &[u8; 32],
) -> Result<Vec<u8>, String> {
    let message = format!(
        "{MAC_LABEL}\n{desktop_id}\n{phone_id}\n{}\n{}",
        hex(desktop_fp),
        hex(phone_fp)
    );
    let key = PKey::hmac(secret).map_err(|e| e.to_string())?;
    let mut signer = Signer::new(MessageDigest::sha256(), &key).map_err(|e| e.to_string())?;
    signer
        .update(message.as_bytes())
        .map_err(|e| e.to_string())?;
    signer.sign_to_vec().map_err(|e| e.to_string())
}

/// Checks a phone's proof against the live code. Success consumes the code;
/// each failure counts, and the code is burned after `MAX_FAILURES`.
pub fn verify(
    desktop_id: &str,
    phone_id: &str,
    desktop_fp: &[u8; 32],
    phone_fp: &[u8; 32],
    mac_b64: &str,
) -> Result<(), String> {
    let mut pending = PENDING
        .lock()
        .map_err(|_| "QR pairing state poisoned".to_string())?;
    let expired = || {
        EXPIRED_SCANS.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        Err("The QR pairing code expired".to_string())
    };
    let received = URL_SAFE_NO_PAD
        .decode(mac_b64.trim_end_matches('='))
        .map_err(|_| "Malformed QR pairing proof".to_string())?;
    let Some(live) = pending.as_mut() else {
        // Nothing is live: was the code that was, scanned late?
        if matches_retired(&received, desktop_id, phone_id, desktop_fp, phone_fp) {
            return expired();
        }
        return Err("No QR pairing code is active".to_string());
    };
    if live.expires_at <= Instant::now() {
        retire(live.secret);
        *pending = None;
        return expired();
    }
    if live.failures.get(phone_fp).copied().unwrap_or(0) >= MAX_FAILURES {
        return Err("Too many wrong QR pairing proofs from this device".to_string());
    }
    // A code addressed to one device is not for anybody else; that is not a
    // wrong proof, so it counts nowhere.
    if live
        .scanner_id
        .as_deref()
        .is_some_and(|only| only != phone_id)
    {
        return Err("This pairing code is for another device".to_string());
    }
    let expected = proof(&live.secret, desktop_id, phone_id, desktop_fp, phone_fp)?;
    if received.len() == expected.len() && openssl::memcmp::eq(&received, &expected) {
        *pending = None;
        return Ok(());
    }
    // Not the live code: perhaps the one that was replaced a moment ago.
    if matches_retired(&received, desktop_id, phone_id, desktop_fp, phone_fp) {
        return expired();
    }
    let mine = live.failures.entry(*phone_fp).or_insert(0);
    *mine = mine.saturating_add(1);
    live.total_failures += 1;
    if live.total_failures >= MAX_TOTAL_FAILURES {
        // Retired, not just dropped: the real phone scanning it is told the
        // code expired (and the page shows a new one), not "no code".
        retire(live.secret);
        *pending = None;
    }
    Err("Invalid QR pairing proof".to_string())
}

/// Tests: the live code runs out now.
#[cfg(any(test, feature = "test-support"))]
pub fn expire_live_for_test() {
    if let Ok(mut pending) = PENDING.lock() {
        if let Some(live) = pending.as_mut() {
            live.expires_at = Instant::now() - Duration::from_secs(1);
        }
    }
}

/// QR modules as rows of booleans (true = dark), for the UI to rasterise.
pub fn modules(uri: &str) -> Result<(usize, Vec<bool>), String> {
    let code = qrcode::QrCode::new(uri.as_bytes()).map_err(|e| e.to_string())?;
    let width = code.width();
    let dark = code
        .to_colors()
        .into_iter()
        .map(|color| color == qrcode::Color::Dark)
        .collect();
    Ok((width, dark))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pinned on Android too (`QrPairingTest`): both apps must compute the
    /// same bytes, or QR pairing silently fails.
    #[test]
    fn the_proof_matches_the_shared_cross_platform_vector() {
        let proof = proof(&[7u8; 32], "desk", "phone", &[1u8; 32], &[2u8; 32]).unwrap();
        assert_eq!(
            hex(&proof),
            "bd84b158ada359358ce90dce45c314f15be4b48f00f8a96aae82b12769f9fc41"
        );
    }

    #[test]
    fn a_code_for_a_named_scanner_is_v2_parses_back_and_is_for_that_scanner_only() {
        let _one_code = TEST_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let (desktop_fp, mine, other) = ([1u8; 32], [2u8; 32], [3u8; 32]);
        let uri = start_for("shower", Some("scanner"), b"der", None, &[], 1716).unwrap();
        assert!(uri.starts_with("desklink://pair?v=2&showerId=shower&scannerId=scanner&fp="));
        let payload = parse_payload(&uri).unwrap();
        assert_eq!(payload.shower_id, "shower");
        assert_eq!(payload.scanner_id.as_deref(), Some("scanner"));
        let secret = payload.secret;
        let mac = |id: &str, fp: &[u8; 32]| {
            URL_SAFE_NO_PAD.encode(proof(&secret, "shower", id, &desktop_fp, fp).unwrap())
        };
        // Another device with a perfect proof: refused, and not counted.
        for _ in 0..MAX_FAILURES + 1 {
            assert!(verify(
                "shower",
                "intruder",
                &desktop_fp,
                &other,
                &mac("intruder", &other)
            )
            .unwrap_err()
            .contains("another device"));
        }
        assert!(verify(
            "shower",
            "scanner",
            &desktop_fp,
            &mine,
            &mac("scanner", &mine)
        )
        .is_ok());
        // Without a named scanner the old shape is kept, for phones that predate this.
        let old = start("shower", b"der", None, &[], 1716).unwrap();
        assert!(old.starts_with("desklink://pair?v=1&id=shower&fp="));
        assert_eq!(parse_payload(&old).unwrap().scanner_id, None);
        cancel();
    }

    // The tests share the one global code, so they run as one sequence.
    #[test]
    fn a_code_pairs_once_and_is_not_burned_by_one_devices_wrong_proofs() {
        let _one_code = TEST_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let desktop_fp = [1u8; 32];
        let phone_fp = [2u8; 32];

        let addresses = ["192.0.2.1".parse().unwrap(), "10.0.0.5".parse().unwrap()];
        let uri = start(
            "desk",
            b"desktop-cert-der",
            Some("192.0.2.1:1717".into()),
            &addresses,
            1717,
        )
        .unwrap();
        assert!(uri.starts_with("desklink://pair?v=1&id=desk&fp="));
        assert!(
            uri.ends_with("&h=192.0.2.1:1717&a=192.0.2.1,10.0.0.5&p=1717"),
            "{uri}"
        );
        assert_eq!(current_uri().as_deref(), Some(uri.as_str()));
        let secret = PENDING.lock().unwrap().as_ref().unwrap().secret;
        let good = URL_SAFE_NO_PAD
            .encode(proof(&secret, "desk", "phone", &desktop_fp, &phone_fp).unwrap());

        // A relay presents its own certificate, so the fingerprint differs.
        let relayed = verify("desk", "phone", &desktop_fp, &[9u8; 32], &good);
        assert!(relayed.is_err());
        assert!(verify("desk", "phone", &desktop_fp, &phone_fp, &good).is_ok());
        // Single use.
        assert!(verify("desk", "phone", &desktop_fp, &phone_fp, &good).is_err());
        assert_eq!(current_uri(), None);

        let without = start("desk", b"desktop-cert-der", None, &[], 1716).unwrap();
        assert!(
            !without.contains("&a=") && !without.contains("&p="),
            "no addresses: no list"
        );
        // A stranger's three wrong proofs shut the stranger out, not the code.
        let stranger = [7u8; 32];
        for _ in 0..MAX_FAILURES {
            assert!(verify("desk", "x", &desktop_fp, &stranger, "AAAA").is_err());
        }
        assert!(
            current_uri().is_some(),
            "the code is not burned by a stranger"
        );
        let secret = PENDING.lock().unwrap().as_ref().unwrap().secret;
        let stranger_good =
            URL_SAFE_NO_PAD.encode(proof(&secret, "desk", "x", &desktop_fp, &stranger).unwrap());
        assert!(
            verify("desk", "x", &desktop_fp, &stranger, &stranger_good).is_err(),
            "and it stays shut out for this code"
        );
        // The real phone still pairs.
        let phone_good = URL_SAFE_NO_PAD
            .encode(proof(&secret, "desk", "phone", &desktop_fp, &phone_fp).unwrap());
        assert!(verify("desk", "phone", &desktop_fp, &phone_fp, &phone_good).is_ok());
        assert_eq!(current_uri(), None, "used once");
        // Only a flood from many devices burns a code.
        start("desk", b"desktop-cert-der", None, &[], 1716).unwrap();
        for n in 0..MAX_TOTAL_FAILURES {
            let mut fp = [0u8; 32];
            fp[..4].copy_from_slice(&n.to_be_bytes());
            let _ = verify("desk", "y", &desktop_fp, &fp, "AAAA");
        }
        assert_eq!(current_uri(), None, "burned by the flood");

        let (width, dark) = modules("desklink://pair?v=1").unwrap();
        assert_eq!(dark.len(), width * width);
        cancel();
    }

    /// The computer's addresses change (Wi-Fi roam, VPN up) while a code is
    /// shown: the code's addresses follow, its secret and expiry do not.
    #[test]
    fn a_live_code_follows_the_computers_addresses_without_changing_its_secret() {
        let _one_code = TEST_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let (desktop_fp, phone_fp) = (fingerprint(b"cert").unwrap(), [2u8; 32]);
        let old = ["192.0.2.1".parse().unwrap()];
        let new = ["10.9.8.7".parse().unwrap()];
        cancel();
        assert!(
            !refresh_addresses(None, &new, 1716),
            "no code: nothing to do"
        );
        let first = start("desk", b"cert", Some("192.0.2.1:1716".into()), &old, 1716).unwrap();
        let secret = live_secret().unwrap();
        let generation = live_generation().unwrap();
        assert!(
            !refresh_addresses(Some("192.0.2.1:1716".into()), &old, 1716),
            "same: no change"
        );
        assert!(refresh_addresses(Some("10.9.8.7:1716".into()), &new, 1716));
        let second = current_uri().unwrap();
        assert_ne!(first, second);
        assert!(
            second.ends_with("&h=10.9.8.7:1716&a=10.9.8.7&p=1716"),
            "{second}"
        );
        assert_eq!(live_secret(), Some(secret), "the same code");
        assert_eq!(live_generation(), Some(generation), "the same generation");
        // A phone that scanned the first picture still pairs.
        let mac = URL_SAFE_NO_PAD
            .encode(proof(&secret, "desk", "phone", &desktop_fp, &phone_fp).unwrap());
        assert!(verify("desk", "phone", &desktop_fp, &phone_fp, &mac).is_ok());
        // A new code is a new generation, and so is none after a withdrawal.
        start("desk", b"cert", None, &old, 1716).unwrap();
        assert_ne!(live_generation(), Some(generation));
        let second = live_generation().unwrap();
        cancel();
        assert_eq!(live_generation(), None);
        start("desk", b"cert", None, &old, 1716).unwrap();
        assert_ne!(live_generation(), Some(second));
        // An expired code is not revived.
        start("desk", b"cert", None, &old, 1716).unwrap();
        expire_live_for_test();
        assert!(!refresh_addresses(None, &new, 1716));
        assert_eq!(live_generation(), None, "an expired code has no generation");
        cancel();
    }

    /// A phone that scans a code that has since expired (timed out, replaced
    /// by a newer one, withdrawn) is refused as *expired*, once, so the pairing
    /// page can say so and show the new code; a wrong proof is still just
    /// invalid and says nothing.
    #[test]
    fn scanning_an_expired_code_is_told_apart_and_noticed_once() {
        let _one_code = TEST_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let (desktop_fp, phone_fp) = ([1u8; 32], [2u8; 32]);
        let proof_for = |secret: [u8; 32]| {
            URL_SAFE_NO_PAD.encode(proof(&secret, "desk", "phone", &desktop_fp, &phone_fp).unwrap())
        };
        take_expired_notice();
        // Timed out.
        start("desk", b"cert", None, &[], 1716).unwrap();
        let old = live_secret().unwrap();
        expire_live_for_test();
        assert_eq!(
            verify("desk", "phone", &desktop_fp, &phone_fp, &proof_for(old)),
            Err("The QR pairing code expired".to_string())
        );
        assert!(take_expired_notice(), "the page is told");
        assert!(!take_expired_notice(), "once");
        // Replaced by a newer code (the page showed a fresh one).
        start("desk", b"cert", None, &[], 1716).unwrap();
        let older = live_secret().unwrap();
        start("desk", b"cert", None, &[], 1716).unwrap();
        assert_eq!(
            verify("desk", "phone", &desktop_fp, &phone_fp, &proof_for(older)),
            Err("The QR pairing code expired".to_string())
        );
        assert!(take_expired_notice());
        assert!(current_uri().is_some(), "the new code is still live");
        // A forgery is invalid, not expired, and not announced.
        assert_eq!(
            verify(
                "desk",
                "phone",
                &desktop_fp,
                &phone_fp,
                &proof_for([9u8; 32])
            ),
            Err("Invalid QR pairing proof".to_string())
        );
        assert!(!take_expired_notice());
        // Withdrawn (the dialog closed), then scanned.
        let live = live_secret().unwrap();
        cancel();
        assert_eq!(
            verify("desk", "phone", &desktop_fp, &phone_fp, &proof_for(live)),
            Err("The QR pairing code expired".to_string())
        );
        assert!(take_expired_notice());
        // Something never shown is just not active.
        assert_eq!(
            verify(
                "desk",
                "phone",
                &desktop_fp,
                &phone_fp,
                &proof_for([5u8; 32])
            ),
            Err("No QR pairing code is active".to_string())
        );
        assert!(!take_expired_notice());
        cancel();
    }
}
