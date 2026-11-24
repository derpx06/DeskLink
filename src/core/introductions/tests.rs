use super::*;
use openssl::asn1::Asn1Time;
use openssl::ec::{EcGroup, EcKey};
use openssl::nid::Nid;
use openssl::x509::{X509Builder, X509NameBuilder};

/// One device in-process: an id, a pairing key and certificate, and its book.
struct Peer {
    id: String,
    key: PKey<Private>,
    pem: String,
    book: Book,
}

fn peer(id: &str) -> Peer {
    let group = EcGroup::from_curve_name(Nid::X9_62_PRIME256V1).unwrap();
    let key = PKey::from_ec_key(EcKey::generate(&group).unwrap()).unwrap();
    let mut name = X509NameBuilder::new().unwrap();
    name.append_entry_by_nid(Nid::COMMONNAME, id).unwrap();
    let name = name.build();
    let mut cert = X509Builder::new().unwrap();
    cert.set_version(2).unwrap();
    cert.set_subject_name(&name).unwrap();
    cert.set_issuer_name(&name).unwrap();
    cert.set_pubkey(&key).unwrap();
    cert.set_not_before(&Asn1Time::days_from_now(0).unwrap())
        .unwrap();
    cert.set_not_after(&Asn1Time::days_from_now(1).unwrap())
        .unwrap();
    cert.sign(&key, MessageDigest::sha256()).unwrap();
    let pem = String::from_utf8(cert.build().to_pem().unwrap()).unwrap();
    Peer {
        id: id.to_string(),
        key,
        pem,
        book: Book::default(),
    }
}

const NOW: i64 = 1_790_000_000;

/// What `b` sends `to` about `about`.
fn introduce(b: &Peer, to: &str, about: &Peer, now: i64) -> NetworkPacket {
    let intro = Intro {
        to: about.id.clone(),
        name: format!("{} name", about.id),
        fingerprint: fingerprint_of_pem(&about.pem).unwrap(),
        nonce: new_nonce(now).unwrap(),
    };
    packet(&b.key, &b.id, to, &intro).unwrap()
}

/// `receiver` takes `packet` from `from`, paired with nobody else.
fn take(
    receiver: &mut Peer,
    from: &Peer,
    packet: &NetworkPacket,
    now: i64,
) -> Result<Offer, String> {
    receiver.book.receive(
        &receiver.id,
        &from.id,
        Some(&from.pem),
        &|_| false,
        packet,
        now,
    )
}

#[test]
fn three_peers_introduced_by_one_each_say_yes_and_expect_the_other_by_fingerprint() {
    let (mut a, b, mut c) = (peer("a"), peer("b"), peer("c"));
    let to_a = introduce(&b, "a", &c, NOW);
    let to_c = introduce(&b, "c", &a, NOW);
    let offer_a = take(&mut a, &b, &to_a, NOW).unwrap();
    let offer_c = take(&mut c, &b, &to_c, NOW).unwrap();
    assert_eq!(offer_a.intro.to, "c");
    assert_eq!(offer_c.intro.to, "a");
    // Nothing is trusted yet: an offer is not an expectation.
    assert!(!a
        .book
        .expects("c", &fingerprint_of_pem(&c.pem).unwrap(), NOW));
    assert!(a.book.expectations(NOW).is_empty());

    a.book.accept(&offer_a.intro.nonce, NOW + 5).unwrap();
    let fp_c = fingerprint_of_pem(&c.pem).unwrap();
    let fp_a = fingerprint_of_pem(&a.pem).unwrap();
    assert!(a.book.expects("c", &fp_c, NOW + 6));
    assert!(
        !c.book.expects("a", &fp_a, NOW + 6),
        "c's person has not said yes"
    );
    c.book.accept(&offer_c.intro.nonce, NOW + 8).unwrap();
    assert!(c.book.expects("a", &fp_a, NOW + 9));
    // The yes is for that certificate only: another one under the same id is not it.
    let impostor = peer("c");
    assert!(!a
        .book
        .expects("c", &fingerprint_of_pem(&impostor.pem).unwrap(), NOW + 6));
    assert!(!a.book.expects("someone-else", &fp_c, NOW + 6));
    // Spent once paired.
    a.book.forget_expectation("c");
    assert!(!a.book.expects("c", &fp_c, NOW + 7));
}

#[test]
fn a_bad_signature_is_refused() {
    let (mut a, b, c) = (peer("a"), peer("b"), peer("c"));
    let mut tampered = introduce(&b, "a", &c, NOW);
    tampered.set("fingerprint", "0".repeat(64));
    assert!(take(&mut a, &b, &tampered, NOW)
        .unwrap_err()
        .contains("signature"));
    // Signed by somebody else (c pretending to be b).
    let forged = introduce(&c, "a", &c, NOW);
    assert!(take(&mut a, &b, &forged, NOW).is_err());
    // A name changed after signing.
    let mut renamed = introduce(&b, "a", &c, NOW);
    renamed.set("name", "Mallory");
    assert!(take(&mut a, &b, &renamed, NOW).is_err());
    let mut garbage = introduce(&b, "a", &c, NOW);
    garbage.set("sig", "not base64 !!");
    assert!(take(&mut a, &b, &garbage, NOW).is_err());
    assert!(a.book.offers().is_empty());
}

#[test]
fn an_introduction_is_for_its_recipient_only() {
    let (mut a, b, mut c) = (peer("a"), peer("b"), peer("c"));
    let to_c = introduce(&b, "c", &a, NOW);
    // Forwarded to a: the signature names c as the recipient.
    assert!(take(&mut a, &b, &to_c, NOW).is_err());
    assert!(take(&mut c, &b, &to_c, NOW).is_ok());
}

#[test]
fn only_a_paired_introducer_is_heard() {
    let (mut a, b, c) = (peer("a"), peer("b"), peer("c"));
    let packet = introduce(&b, "a", &c, NOW);
    let heard = a
        .book
        .receive("a", "b", None, &|_| false, &packet, NOW)
        .unwrap_err();
    assert!(heard.contains("paired"), "{heard}");
    // The stored certificate decides, not what the packet might carry:
    // another paired device's certificate does not verify b's packet.
    assert!(a
        .book
        .receive("a", "b", Some(&c.pem), &|_| false, &packet, NOW)
        .is_err());
}

#[test]
fn a_replayed_stale_or_future_nonce_is_refused() {
    let (mut a, b, c) = (peer("a"), peer("b"), peer("c"));
    let first = introduce(&b, "a", &c, NOW);
    let offer = take(&mut a, &b, &first, NOW).unwrap();
    assert!(take(&mut a, &b, &first, NOW + 1)
        .unwrap_err()
        .contains("already"));
    // Still refused after the person said no, and after it was accepted.
    a.book.decline(&offer.intro.nonce);
    assert!(take(&mut a, &b, &first, NOW + 2).is_err());
    let accepted = introduce(&b, "a", &c, NOW + 3);
    let offer = take(&mut a, &b, &accepted, NOW + 3).unwrap();
    a.book.accept(&offer.intro.nonce, NOW + 4).unwrap();
    assert!(take(&mut a, &b, &accepted, NOW + 5).is_err());
    // Stale and future.
    let old = introduce(&b, "a", &c, NOW - MAX_AGE_SECS - 1);
    assert!(take(&mut a, &b, &old, NOW).unwrap_err().contains("stale"));
    let future = introduce(&b, "a", &c, NOW + MAX_FUTURE_SECS + 1);
    assert!(take(&mut a, &b, &future, NOW)
        .unwrap_err()
        .contains("future"));
    let mut malformed = introduce(&b, "a", &c, NOW);
    malformed.set("nonce", "12345");
    assert!(take(&mut a, &b, &malformed, NOW).is_err());
}

#[test]
fn a_decline_and_a_timeout_leave_nothing_behind() {
    let (mut a, b, c) = (peer("a"), peer("b"), peer("c"));
    let declined = take(&mut a, &b, &introduce(&b, "a", &c, NOW), NOW).unwrap();
    assert!(a.book.decline(&declined.intro.nonce));
    assert!(a.book.offers().is_empty());
    assert!(a.book.expectations(NOW).is_empty());
    assert!(a.book.accept(&declined.intro.nonce, NOW).is_err());

    let timed_out = take(&mut a, &b, &introduce(&b, "a", &c, NOW + 1), NOW + 1).unwrap();
    a.book.expire(NOW + 1 + OFFER_WAIT_SECS);
    assert!(a.book.offers().is_empty(), "the unanswered offer is gone");
    assert!(
        a.book
            .accept(&timed_out.intro.nonce, NOW + 1 + OFFER_WAIT_SECS)
            .is_err(),
        "and a late yes does nothing"
    );
    assert!(a.book.expectations(NOW + 200).is_empty());
}

#[test]
fn a_yes_runs_out_and_an_unpair_of_the_introducer_withdraws_what_it_offered() {
    let (mut a, b, c) = (peer("a"), peer("b"), peer("c"));
    let offer = take(&mut a, &b, &introduce(&b, "a", &c, NOW), NOW).unwrap();
    a.book.accept(&offer.intro.nonce, NOW).unwrap();
    let fp = fingerprint_of_pem(&c.pem).unwrap();
    assert!(a.book.expects("c", &fp, NOW + ACCEPTED_VALID_SECS - 1));
    assert!(!a.book.expects("c", &fp, NOW + ACCEPTED_VALID_SECS));
    a.book.expire(NOW + ACCEPTED_VALID_SECS);
    assert!(a.book.expectations(NOW).is_empty());

    let open = take(&mut a, &b, &introduce(&b, "a", &c, NOW + 400), NOW + 400).unwrap();
    a.book.forget_peer("b");
    assert!(a.book.offers().is_empty());
    assert!(a.book.accept(&open.intro.nonce, NOW + 401).is_err());
}

#[test]
fn an_introduction_about_a_known_device_or_oneself_is_not_taken() {
    let (mut a, b, c) = (peer("a"), peer("b"), peer("c"));
    let about_c = introduce(&b, "a", &c, NOW);
    assert!(a
        .book
        .receive("a", "b", Some(&b.pem), &|id| id == "c", &about_c, NOW)
        .unwrap_err()
        .contains("Already paired"));
    let about_a = introduce(&b, "a", &a, NOW);
    assert!(take(&mut a, &b, &about_a, NOW).is_err());
    let about_b = introduce(&b, "a", &b, NOW);
    assert!(take(&mut a, &b, &about_b, NOW).is_err());
}

#[test]
fn the_shape_is_checked_and_open_offers_are_bounded() {
    let (mut a, b, c) = (peer("a"), peer("b"), peer("c"));
    for (key, value) in [
        ("fingerprint", "ABCD".to_string()),
        ("name", "x".repeat(65)),
        ("name", String::new()),
    ] {
        let mut bad = introduce(&b, "a", &c, NOW);
        bad.set(key, value);
        assert!(take(&mut a, &b, &bad, NOW).is_err(), "{key}");
    }
    // One open offer per introducer and device: a newer one replaces it.
    let first = take(&mut a, &b, &introduce(&b, "a", &c, NOW), NOW).unwrap();
    let second = take(&mut a, &b, &introduce(&b, "a", &c, NOW + 1), NOW + 1).unwrap();
    assert_eq!(a.book.offers(), [second]);
    assert!(a.book.accept(&first.intro.nonce, NOW + 2).is_err());
    // Many different devices: the book stops at its limit.
    let mut refused = 0;
    for n in 0..MAX_OFFERS + 3 {
        let other = peer(&format!("d{n}"));
        if take(&mut a, &b, &introduce(&b, "a", &other, NOW), NOW).is_err() {
            refused += 1;
        }
    }
    assert!(refused >= 3);
    assert!(a.book.offers().len() <= MAX_OFFERS);
}

/// The shared vector: the phone verifies the same packet with the same input.
#[test]
fn the_shared_vector_verifies_and_its_freshness_rules_hold() {
    let f: serde_json::Value =
        serde_json::from_str(include_str!("../../../testdata/introduce.json")).unwrap();
    let body = &f["packet"]["body"];
    let mut packet = NetworkPacket::new(f["packet"]["type"].as_str().unwrap());
    for key in ["to", "name", "fingerprint", "nonce", "sig"] {
        packet.set(key, body[key].as_str().unwrap());
    }
    let (introducer, recipient) = (
        f["introducerId"].as_str().unwrap(),
        f["recipientId"].as_str().unwrap(),
    );
    let pem = f["introducerCertPem"].as_str().unwrap();
    let intro = verify(pem, introducer, recipient, &packet).unwrap();
    assert_eq!(
        sign_input(introducer, recipient, &intro),
        f["signInput"].as_str().unwrap()
    );
    assert!(verify(pem, introducer, "someone-else", &packet).is_err());
    assert_eq!(fingerprint_of_pem(pem).unwrap(), intro.fingerprint);
    let fresh = &f["freshness"];
    assert_eq!(fresh["maxAgeSeconds"], MAX_AGE_SECS);
    assert_eq!(fresh["maxFutureSeconds"], MAX_FUTURE_SECS);
    let limits = &f["limits"];
    assert_eq!(limits["offerWaitSeconds"], OFFER_WAIT_SECS);
    assert_eq!(limits["acceptedValiditySeconds"], ACCEPTED_VALID_SECS);
    assert_eq!(limits["maxNameChars"], MAX_NAME_CHARS);
    // The same book rules on the vector's nonces.
    let now = fresh["now"].as_i64().unwrap();
    let take_nonce = |nonce: &str| nonce_time(nonce).map(|at| (at, false));
    assert!(now - take_nonce(fresh["fresh"].as_str().unwrap()).unwrap().0 <= MAX_AGE_SECS);
    assert!(now - take_nonce(fresh["stale"].as_str().unwrap()).unwrap().0 > MAX_AGE_SECS);
    assert!(take_nonce(fresh["future"].as_str().unwrap()).unwrap().0 - now > MAX_FUTURE_SECS);
}
