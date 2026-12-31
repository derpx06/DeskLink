//! The sealed link from one phone to this helper, over an app that is not trusted (docs/FULL-CONTROL.md). Pure: bytes
//! and clocks in, answers out.

use std::collections::HashSet;

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use openssl::pkey::{PKey, Private};
use openssl::x509::X509;
use serde_json::{json, Map, Value};

use crate::crypto::{self, Ephemeral, Role, Transcript};

/// Stands where the relay link has its identities, so that neither's signatures are any good for the other.
const PURPOSE: &str = "desklink-control-v1";
/// How far behind the newest number a packet may come: the realtime channel reorders.
const WINDOW: u64 = 1024;
/// How much later than the quickest packet one may come before it counts as held back on the way.
const LATE_MS: i64 = 1_500;
/// The phone counts from our `on`, so its first packet cannot have taken longer than the two ways: more is held back too.
const FIRST_MS: i64 = 5_000;
/// Two clocks drift apart, by less than a millisecond in this many.
const DRIFT_MS: i64 = 5_000;

/// What this helper is to the phones.
pub struct Own {
    pub key: PKey<Private>,
    pub certificate: X509,
}

fn field(body: &Value, name: &str) -> Result<Vec<u8>, String> {
    body.get(name)
        .and_then(Value::as_str)
        .and_then(|text| BASE64.decode(text).ok())
        .ok_or_else(|| format!("The phone's {name} is missing or damaged"))
}

/// Half a handshake: what the phone must sign next.
pub struct Waiting {
    keys: crypto::LinkKeys,
    transcript: Vec<u8>,
    phone: X509,
}

/// Answers the phone's `h1`. `ours` is new for every call.
pub fn answer(
    h1: &Value,
    phone: &X509,
    own: &Own,
    ours: &Ephemeral,
) -> Result<(Value, Waiting), String> {
    let (theirs, nonce) = (field(h1, "eph")?, field(h1, "nonce")?);
    if nonce.len() != 32 {
        return Err("The phone's nonce has the wrong length".into());
    }
    let der = own
        .certificate
        .to_der()
        .map_err(|error| error.to_string())?;
    let phone_der = phone.to_der().map_err(|error| error.to_string())?;
    let (fp_phone, fp_own) = (crypto::fingerprint(&phone_der), crypto::fingerprint(&der));
    let transcript = crypto::transcript(&Transcript {
        fp_initiator: &fp_phone,
        fp_responder: &fp_own,
        eph_initiator: &theirs,
        eph_responder: &ours.public,
        nonce_initiator: &nonce,
        nonce_responder: &ours.nonce,
        identity_initiator: PURPOSE,
        identity_responder: PURPOSE,
    });
    let keys = crypto::derive_keys(
        ours,
        &theirs,
        Role::Responder,
        &fp_phone,
        &fp_own,
        &nonce,
        &ours.nonce,
    )?;
    let h2 = json!({
        "k": "h2",
        "eph": BASE64.encode(&ours.public),
        "nonce": BASE64.encode(ours.nonce),
        "cert": BASE64.encode(der),
        "sig": crypto::sign(&own.key, Role::Responder, &transcript)?,
    });
    let phone = phone.clone();
    Ok((
        h2,
        Waiting {
            keys,
            transcript,
            phone,
        },
    ))
}

impl Waiting {
    /// The link, once the phone has proved with its pairing key that it is the one it says; and the `on` to answer.
    pub fn finish(self, fin: &Value) -> Result<(Link, Voice, Value), String> {
        let key = self.phone.public_key().map_err(|error| error.to_string())?;
        let signature = fin.get("sig").and_then(Value::as_str).unwrap_or_default();
        if !crypto::verify(&key, Role::Initiator, &self.transcript, signature) {
            return Err("The phone did not prove who it is".into());
        }
        let on = json!({ "k": "on", "ct": crypto::seal(&self.keys.send, 1, b"on")? });
        Ok((
            Link {
                receive: self.keys.receive,
                highest: 0,
                seen: HashSet::new(),
                quickest: FIRST_MS,
                drifted: 0,
            },
            Voice {
                send: self.keys.send,
                sent: 1,
            },
            on,
        ))
    }
}

/// The helper's own words to the phone, which the app cannot make or change.
pub struct Voice {
    send: [u8; 32],
    sent: u64,
}

impl Voice {
    /// What is in front: the `front`th desktop since the link was opened, and whether it is one of Windows' own.
    pub fn front(&mut self, front: u64, secure: bool) -> Result<Value, String> {
        self.sent += 1;
        let words = json!({ "front": front, "secure": secure }).to_string();
        Ok(
            json!({ "k": "front", "n": self.sent, "ct": crypto::seal(&self.send, self.sent, words.as_bytes())? }),
        )
    }
}

/// An open link: only the phone can make what [`Link::open`] accepts, and only once.
pub struct Link {
    receive: [u8; 32],
    highest: u64,
    seen: HashSet<u64>,
    /// The smallest difference between our clock and the phone's `at` so far.
    quickest: i64,
    /// Up to when the drift of the clocks is counted in it.
    drifted: i64,
}

/// One input packet's body, and whether it was held back on the way (then only its releases count).
#[derive(Debug, PartialEq)]
pub struct Input {
    pub body: Map<String, Value>,
    pub late: bool,
    /// Which of Windows' own screens the person saw when they pressed, as [`Voice::front`] told the phone.
    pub front: Option<u64>,
}

impl Link {
    pub fn open(&mut self, number: u64, sealed: &str, now_ms: i64) -> Result<Input, String> {
        if number == 0 || number + WINDOW <= self.highest || self.seen.contains(&number) {
            return Err("Replayed input".into());
        }
        // Only a packet that is the phone's own may move the window.
        let plain = crypto::open(&self.receive, number, sealed)?;
        self.seen.insert(number);
        if number > self.highest {
            self.highest = number;
            self.seen.retain(|seen| seen + WINDOW > number);
        }
        let Ok(Value::Object(mut body)) = serde_json::from_slice(&plain) else {
            return Err("The phone's input is not an object".into());
        };
        let at = body
            .remove("at")
            .and_then(|at| at.as_i64())
            .ok_or("The phone's input has no time")?;
        let took = now_ms.saturating_sub(at);
        let drift = now_ms.saturating_sub(self.drifted).max(0) / DRIFT_MS;
        self.drifted = self.drifted.saturating_add(drift * DRIFT_MS);
        self.quickest = self.quickest.saturating_add(drift).min(took);
        Ok(Input {
            front: body.remove("front").and_then(|front| front.as_u64()),
            body,
            late: took.saturating_sub(self.quickest) > LATE_MS,
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use openssl::asn1::Asn1Time;
    use openssl::ec::{EcGroup, EcKey};
    use openssl::hash::MessageDigest;
    use openssl::nid::Nid;
    use openssl::x509::X509NameBuilder;

    pub(crate) fn someone() -> Own {
        let group = EcGroup::from_curve_name(Nid::X9_62_PRIME256V1).unwrap();
        let key = PKey::from_ec_key(EcKey::generate(&group).unwrap()).unwrap();
        let mut name = X509NameBuilder::new().unwrap();
        name.append_entry_by_text("CN", "test").unwrap();
        let name = name.build();
        let mut builder = X509::builder().unwrap();
        builder.set_subject_name(&name).unwrap();
        builder.set_issuer_name(&name).unwrap();
        builder.set_pubkey(&key).unwrap();
        builder
            .set_not_before(&Asn1Time::days_from_now(0).unwrap())
            .unwrap();
        builder
            .set_not_after(&Asn1Time::days_from_now(1).unwrap())
            .unwrap();
        builder.sign(&key, MessageDigest::sha256()).unwrap();
        Own {
            certificate: builder.build(),
            key,
        }
    }

    /// The phone's half, as `ControlLink.kt` has it.
    pub(crate) struct Phone {
        pub(crate) send: [u8; 32],
        pub(crate) receive: [u8; 32],
        pub(crate) fin: Value,
    }

    pub(crate) fn phone(us: &Own, ours: &Ephemeral, helper: &X509, h2: &Value) -> Phone {
        let (theirs, nonce) = (field(h2, "eph").unwrap(), field(h2, "nonce").unwrap());
        let fp = |whose: &X509| crypto::fingerprint(&whose.to_der().unwrap());
        let transcript = crypto::transcript(&Transcript {
            fp_initiator: &fp(&us.certificate),
            fp_responder: &fp(helper),
            eph_initiator: &ours.public,
            eph_responder: &theirs,
            nonce_initiator: &ours.nonce,
            nonce_responder: &nonce,
            identity_initiator: PURPOSE,
            identity_responder: PURPOSE,
        });
        let signature = h2["sig"].as_str().unwrap();
        let helper_key = helper.public_key().unwrap();
        assert!(crypto::verify(
            &helper_key,
            Role::Responder,
            &transcript,
            signature
        ));
        let keys = crypto::derive_keys(
            ours,
            &theirs,
            Role::Initiator,
            &fp(&us.certificate),
            &fp(helper),
            &ours.nonce,
            &nonce,
        )
        .unwrap();
        Phone {
            send: keys.send,
            receive: keys.receive,
            fin: json!({ "k": "fin", "sig": crypto::sign(&us.key, Role::Initiator, &transcript).unwrap() }),
        }
    }

    pub(crate) fn hello(ours: &Ephemeral) -> Value {
        json!({ "k": "h1", "eph": BASE64.encode(&ours.public), "nonce": BASE64.encode(ours.nonce) })
    }

    fn opened() -> (Phone, Link) {
        let (us, helper, ours) = (someone(), someone(), Ephemeral::generate().unwrap());
        let (h2, waiting) = answer(
            &hello(&ours),
            &us.certificate,
            &helper,
            &Ephemeral::generate().unwrap(),
        )
        .unwrap();
        let phone = phone(&us, &ours, &helper.certificate, &h2);
        let (link, mut voice, on) = waiting.finish(&phone.fin).unwrap();
        assert_eq!(on["k"], "on");
        for (n, secure) in [(2, true), (3, false)] {
            let told = voice.front(9, secure).unwrap();
            assert_eq!((&told["k"], &told["n"]), (&json!("front"), &json!(n)));
            let words = crypto::open(&phone.receive, n, told["ct"].as_str().unwrap()).unwrap();
            let words: Value = serde_json::from_slice(&words).unwrap();
            assert_eq!(words, json!({ "front": 9, "secure": secure }));
        }
        (phone, link)
    }

    #[test]
    fn another_phone_or_a_changed_answer_opens_nothing() {
        let (us, other, helper, ours) = (
            someone(),
            someone(),
            someone(),
            Ephemeral::generate().unwrap(),
        );
        let fresh = || Ephemeral::generate().unwrap();
        let (h2, waiting) = answer(&hello(&ours), &us.certificate, &helper, &fresh()).unwrap();
        // The app's own try: it knows every byte but not the phone's key.
        let forged = Phone {
            fin: phone(
                &Own {
                    key: other.key,
                    certificate: us.certificate.clone(),
                },
                &ours,
                &helper.certificate,
                &h2,
            )
            .fin,
            send: [0; 32],
            receive: [0; 32],
        };
        assert!(waiting.finish(&forged.fin).is_err());
        // Yesterday's proof is no good for today's handshake.
        let (h2, waiting) = answer(&hello(&ours), &us.certificate, &helper, &fresh()).unwrap();
        let old = phone(&us, &ours, &helper.certificate, &h2).fin;
        assert!(waiting.finish(&old).is_ok());
        let (_, again) = answer(&hello(&ours), &us.certificate, &helper, &fresh()).unwrap();
        assert!(again.finish(&old).is_err());
        assert!(answer(&json!({"k": "h1"}), &us.certificate, &helper, &fresh()).is_err());
    }

    #[test]
    fn a_press_held_back_is_late_and_clocks_that_drift_apart_make_none_late() {
        let (phone, mut link) = opened();
        let mut number = 0;
        let mut late = |at: i64, now: i64| {
            number += 1;
            let body = format!(r#"{{"at":{at}}}"#);
            link.open(
                number,
                &crypto::seal(&phone.send, number, body.as_bytes()).unwrap(),
                now,
            )
            .unwrap()
            .late
        };
        assert!(!late(1_000, 2_000) && !late(2_000, 4_000));
        assert!(late(3_000, 7_000), "two seconds on the way");
        // Twelve hours, a press each minute, the phone's clock 50 millionths slower: 2.2 s apart at the end.
        for minute in 1..720 {
            let passed = minute * 60_000;
            assert!(
                !late(4_000 + passed - passed / 20_000, 6_000 + passed),
                "minute {minute}"
            );
        }
    }

    #[test]
    fn each_packet_counts_once_in_any_order_and_nobody_else_can_make_one() {
        let (phone, mut link) = opened();
        let sealed =
            |n: u64| crypto::seal(&phone.send, n, br#"{"dx":1,"at":5,"front":4}"#).unwrap();
        let input = link.open(2, &sealed(2), 5).unwrap();
        assert_eq!(input.body.get("dx"), Some(&json!(1)));
        assert!(!input.body.contains_key("at") && !input.body.contains_key("front"));
        assert_eq!(input.front, Some(4));
        assert!(link.open(1, &sealed(1), 5).is_ok());
        assert!(link.open(2, &sealed(2), 5).is_err());
        assert!(link.open(3, &sealed(4), 5).is_err());
        assert!(link.open(3, "AAAA", 5).is_err());
        // The failed tries did not use the number up.
        assert!(link.open(3, &sealed(3), 5).is_ok());
        assert!(link.open(5_000, &sealed(5_000), 5).is_ok());
        assert!(link.open(3, &sealed(3), 5).is_err());
        assert!(link
            .open(5_000 - WINDOW, &sealed(5_000 - WINDOW), 5)
            .is_err());
        assert!(link
            .open(5_001 - WINDOW, &sealed(5_001 - WINDOW), 5)
            .is_ok());
        assert!(link.open(0, &sealed(0), 5).is_err());
    }

    #[test]
    fn a_packet_held_back_on_the_way_is_known() {
        let (phone, mut link) = opened();
        let mut send = |n: u64, at: i64, now: i64| {
            let body = json!({ "singleclick": true, "at": at }).to_string();
            let sealed = crypto::seal(&phone.send, n, body.as_bytes()).unwrap();
            link.open(n, &sealed, now).unwrap().late
        };
        assert!(!send(1, 1_000, 2_000));
        assert!(!send(2, 2_000, 3_200));
        assert!(send(3, 3_000, 7_000));
        assert!(!send(4, 6_000, 7_100));
        let sealed = crypto::seal(&phone.send, 5, br#"{"dx":1}"#).unwrap();
        assert!(link.open(5, &sealed, 7_200).is_err());
    }

    #[test]
    fn packets_held_back_from_the_very_first_are_known() {
        let (phone, mut link) = opened();
        for n in 1..4u64 {
            let at = n as i64 * 1_000;
            let body = json!({ "singleclick": true, "at": at }).to_string();
            let sealed = crypto::seal(&phone.send, n, body.as_bytes()).unwrap();
            assert!(link.open(n, &sealed, at + 20_000).unwrap().late);
        }
    }

    /// Bytes both sides must agree on; the same numbers are in `ControlLinkTest.kt`.
    #[test]
    fn the_transcript_and_keys_are_those_of_the_phone() {
        let phone = Ephemeral::from_scalar(&[1; 32], [3; 32]).unwrap();
        let helper = Ephemeral::from_scalar(&[2; 32], [4; 32]).unwrap();
        let transcript = crypto::transcript(&Transcript {
            fp_initiator: "phone",
            fp_responder: "helper",
            eph_initiator: &phone.public,
            eph_responder: &helper.public,
            nonce_initiator: &phone.nonce,
            nonce_responder: &helper.nonce,
            identity_initiator: PURPOSE,
            identity_responder: PURPOSE,
        });
        let keys = crypto::derive_keys(
            &helper,
            &phone.public,
            Role::Responder,
            "phone",
            "helper",
            &phone.nonce,
            &helper.nonce,
        )
        .unwrap();
        let digest = openssl::sha::sha256(&transcript);
        let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        let sealed = crypto::seal(&keys.receive, 7, br#"{"singleclick":true,"at":12}"#).unwrap();
        assert_eq!(
            (hex(&digest), hex(&keys.receive), sealed),
            VECTOR.map(String::from).into()
        );
    }

    const VECTOR: [&str; 3] = [
        "ba3f31385b9db845d022316f00b09235aa57b3500b266bc5cd5fb4c74213c5db",
        "1d30ed2981ed4b7bfaf8d752da53b4c550abfba5e73e1576ebe0edad402eed73",
        "E+q4+wdqZlsU+aJxq7OZcU6RKer7LwRUI72FvDnBQZhVNSWzNFCMRYKZyp8=",
    ];
}
