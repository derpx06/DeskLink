//! Introductions (`docs/ANY-TO-ANY.md` section 5, fixture
//! `testdata/introduce.json`, shared with the phone).
//!
//! B is paired with A and with C. B offers A and C to each other with one
//! `desklink.introduce {to, name, fingerprint, nonce, sig}` per side, signed
//! with B's pairing key. Each side shows "Connect to <name>?". **An
//! introduction alone grants nothing**: it only lets this device's own person
//! say yes, and a yes only means "when a link to that device whose
//! certificate hashes to the fingerprint B vouched for is up, pair with it
//! without comparing a PIN". The pairing itself is the ordinary pinned
//! handshake, and the pair request still has to be asked by the lower id and
//! accepted by the other side (see `daemon::introductions`).
//!
//! This file is the part with no I/O: signing, checking and the book of
//! offers and accepted introductions ([`Book`]). A decline or a timeout
//! leaves no offer and no expectation behind; only the nonce stays, in
//! `seen`, so the same packet cannot ask again.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use openssl::hash::MessageDigest;
use openssl::pkey::{PKey, Private};
use openssl::sign::{Signer, Verifier};
use openssl::x509::X509;

use super::packet::{NetworkPacket, PACKET_TYPE_INTRODUCE};

const LABEL: &str = "desklink-introduce-v1";
/// A nonce older than this is stale.
pub const MAX_AGE_SECS: i64 = 600;
/// A nonce this far ahead of our clock is refused (clocks differ).
pub const MAX_FUTURE_SECS: i64 = 120;
/// An offer nobody answered vanishes after this long.
pub const OFFER_WAIT_SECS: i64 = 120;
/// How long a yes stays good for the link to come up and pair.
pub const ACCEPTED_VALID_SECS: i64 = 300;
/// A pair request unanswered for this long (the pairing wait is 30 s) may be sent again.
const ASK_AGAIN_SECS: i64 = 35;
/// A longer name is refused; this computer's own is cut to it (`Config::local_device_info`).
pub const MAX_NAME_CHARS: usize = 64;
const MAX_OFFERS: usize = 8;
const MAX_SEEN: usize = 256;

/// What one introduction says about the device to connect to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Intro {
    /// The id of the device the recipient is invited to connect to.
    pub to: String,
    pub name: String,
    /// Lowercase hex SHA-256 of that device's certificate (DER).
    pub fingerprint: String,
    pub nonce: String,
}

/// An introduction that passed every check and waits for this device's person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    pub introducer_id: String,
    pub intro: Intro,
    pub received_at: i64,
}

/// A yes: pair with `peer_id` if a link shows exactly `fingerprint`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expectation {
    pub peer_id: String,
    pub name: String,
    pub fingerprint: String,
    pub introducer_id: String,
    pub until: i64,
    /// When the pair request was last sent (only the lower id sends it).
    pub asked_at: Option<i64>,
}

impl Expectation {
    /// Whether the lower id should send its pair request now: never sent, or
    /// sent long enough ago that the 30 s negotiation has ended unanswered.
    pub fn due_to_ask(&self, now: i64) -> bool {
        self.asked_at.is_none_or(|at| now - at >= ASK_AGAIN_SECS)
    }
}

/// Lowercase hex SHA-256 of a certificate in PEM.
pub fn fingerprint_of_pem(pem: &str) -> Result<String, String> {
    let der = X509::from_pem(pem.as_bytes())
        .and_then(|certificate| certificate.to_der())
        .map_err(|error| error.to_string())?;
    Ok(super::pairing_qr::fingerprint(&der)?
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// `<unix seconds>.<32 lowercase hex>`: the time makes it stale, the random
/// part makes it one packet.
pub fn new_nonce(now: i64) -> Result<String, String> {
    let mut random = [0u8; 16];
    openssl::rand::rand_bytes(&mut random).map_err(|error| error.to_string())?;
    let hex: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(format!("{now}.{hex}"))
}

/// The bytes the introducer signs: label, introducer, recipient, `to`, name,
/// fingerprint and nonce, one per line. The recipient is in it so a copy
/// cannot be forwarded to another device.
pub fn sign_input(introducer_id: &str, recipient_id: &str, intro: &Intro) -> String {
    format!(
        "{LABEL}\n{introducer_id}\n{recipient_id}\n{}\n{}\n{}\n{}",
        intro.to, intro.name, intro.fingerprint, intro.nonce
    )
}

/// The packet the introducer `introducer_id` sends to `recipient_id`.
pub fn packet(
    key: &PKey<Private>,
    introducer_id: &str,
    recipient_id: &str,
    intro: &Intro,
) -> Result<NetworkPacket, String> {
    let mut signer =
        Signer::new(MessageDigest::sha256(), key).map_err(|error| error.to_string())?;
    signer
        .update(sign_input(introducer_id, recipient_id, intro).as_bytes())
        .map_err(|error| error.to_string())?;
    let signature = signer.sign_to_vec().map_err(|error| error.to_string())?;
    let mut packet = NetworkPacket::new(PACKET_TYPE_INTRODUCE);
    packet.set("to", intro.to.clone());
    packet.set("name", intro.name.clone());
    packet.set("fingerprint", intro.fingerprint.clone());
    packet.set("nonce", intro.nonce.clone());
    packet.set("sig", BASE64.encode(signature));
    Ok(packet)
}

fn parse(packet: &NetworkPacket) -> Result<(Intro, &str), String> {
    if packet.packet_type != PACKET_TYPE_INTRODUCE {
        return Err("Not an introduction".to_string());
    }
    let field = |key: &str| {
        packet
            .get_str(key)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| format!("The introduction has no {key}"))
    };
    let name = field("name")?;
    if name.chars().count() > MAX_NAME_CHARS {
        return Err("The introduced device's name is too long".to_string());
    }
    let fingerprint = field("fingerprint")?;
    if fingerprint.len() != 64
        || !fingerprint
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err("The introduction's fingerprint is malformed".to_string());
    }
    Ok((
        Intro {
            to: field("to")?.to_string(),
            name: name.to_string(),
            fingerprint: fingerprint.to_string(),
            nonce: field("nonce")?.to_string(),
        },
        field("sig")?,
    ))
}

/// The time in a nonce, or an error when it is not `<seconds>.<32 hex>`.
fn nonce_time(nonce: &str) -> Result<i64, String> {
    let (time, random) = nonce
        .split_once('.')
        .ok_or("The introduction's nonce is malformed")?;
    if random.len() != 32 || !random.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("The introduction's nonce is malformed".to_string());
    }
    time.parse()
        .map_err(|_| "The introduction's nonce is malformed".to_string())
}

/// Checks the shape and the signature of an introduction against the
/// introducer's *stored* pairing certificate (never one the packet carries).
pub fn verify(
    introducer_certificate_pem: &str,
    introducer_id: &str,
    recipient_id: &str,
    packet: &NetworkPacket,
) -> Result<Intro, String> {
    let (intro, signature) = parse(packet)?;
    let signature = BASE64
        .decode(signature)
        .map_err(|_| "The introduction's signature is malformed".to_string())?;
    let key = X509::from_pem(introducer_certificate_pem.as_bytes())
        .and_then(|certificate| certificate.public_key())
        .map_err(|error| error.to_string())?;
    let mut verifier =
        Verifier::new(MessageDigest::sha256(), &key).map_err(|error| error.to_string())?;
    let good = verifier
        .update(sign_input(introducer_id, recipient_id, &intro).as_bytes())
        .and_then(|()| verifier.verify(&signature))
        .unwrap_or(false);
    if good {
        Ok(intro)
    } else {
        Err("The introduction's signature is not the introducer's".to_string())
    }
}

/// The offers and yeses one device holds. Memory only: a restart forgets
/// every introduction, which is the safe direction.
#[derive(Default)]
pub struct Book {
    offers: Vec<Offer>,
    expecting: Vec<Expectation>,
    /// Every nonce that was ever taken in, with when, to refuse a replay.
    seen: HashMap<String, i64>,
}

impl Book {
    /// Takes in an introduction `packet` that arrived from the paired
    /// `introducer_id` (whose stored certificate is `introducer_certificate`).
    /// `is_paired` says whether this device is already paired with an id.
    pub fn receive(
        &mut self,
        local_id: &str,
        introducer_id: &str,
        introducer_certificate: Option<&str>,
        is_paired: &dyn Fn(&str) -> bool,
        packet: &NetworkPacket,
        now: i64,
    ) -> Result<Offer, String> {
        self.expire(now);
        let certificate =
            introducer_certificate.ok_or("Introductions are taken only from a paired device")?;
        let intro = verify(certificate, introducer_id, local_id, packet)?;
        if intro.to == local_id || intro.to == introducer_id {
            return Err("The introduction is not about another device".to_string());
        }
        if is_paired(&intro.to) {
            return Err("Already paired with that device".to_string());
        }
        let age = now.saturating_sub(nonce_time(&intro.nonce)?);
        if age > MAX_AGE_SECS {
            return Err("The introduction is stale".to_string());
        }
        if age.saturating_neg() > MAX_FUTURE_SECS {
            return Err("The introduction is from the future: the clocks differ".to_string());
        }
        if self.seen.contains_key(&intro.nonce) {
            return Err("The introduction was already received".to_string());
        }
        if self.seen.len() >= MAX_SEEN {
            let oldest = self
                .seen
                .iter()
                .min_by_key(|(_, at)| **at)
                .map(|(nonce, _)| nonce.clone());
            if let Some(oldest) = oldest {
                self.seen.remove(&oldest);
            }
        }
        self.seen.insert(intro.nonce.clone(), now);
        // One open offer per introducer and device: the newer replaces it.
        self.offers
            .retain(|offer| !(offer.introducer_id == introducer_id && offer.intro.to == intro.to));
        if self.offers.len() >= MAX_OFFERS {
            return Err("Too many introductions are waiting".to_string());
        }
        let offer = Offer {
            introducer_id: introducer_id.to_string(),
            intro,
            received_at: now,
        };
        self.offers.push(offer.clone());
        Ok(offer)
    }

    /// What waits for this device's person.
    #[cfg(any(test, feature = "test-support"))]
    pub fn offers(&self) -> Vec<Offer> {
        self.offers.clone()
    }

    /// The person said yes to the offer with `nonce`.
    pub fn accept(&mut self, nonce: &str, now: i64) -> Result<Expectation, String> {
        self.expire(now);
        let at = self
            .offers
            .iter()
            .position(|offer| offer.intro.nonce == nonce)
            .ok_or("That introduction is no longer open")?;
        let offer = self.offers.remove(at);
        let yes = Expectation {
            peer_id: offer.intro.to,
            name: offer.intro.name,
            fingerprint: offer.intro.fingerprint,
            introducer_id: offer.introducer_id,
            until: now + ACCEPTED_VALID_SECS,
            asked_at: None,
        };
        self.expecting.retain(|other| other.peer_id != yes.peer_id);
        self.expecting.push(yes.clone());
        Ok(yes)
    }

    /// The person said no (or closed it): nothing is left but the nonce.
    pub fn decline(&mut self, nonce: &str) -> bool {
        let before = self.offers.len();
        self.offers.retain(|offer| offer.intro.nonce != nonce);
        self.offers.len() != before
    }

    /// Drops offers nobody answered, yeses nothing used, and old nonces.
    pub fn expire(&mut self, now: i64) {
        self.offers
            .retain(|offer| now - offer.received_at < OFFER_WAIT_SECS);
        self.expecting.retain(|yes| now < yes.until);
        self.seen
            .retain(|_, at| now - *at <= MAX_AGE_SECS + MAX_FUTURE_SECS);
    }

    /// Every live yes.
    pub fn expectations(&self, now: i64) -> Vec<Expectation> {
        self.expecting
            .iter()
            .filter(|yes| now < yes.until)
            .cloned()
            .collect()
    }

    #[cfg(test)]
    /// Whether the person said yes to exactly this device: its id *and* the
    /// fingerprint of the certificate its link presented.
    pub fn expects(&self, peer_id: &str, fingerprint: &str, now: i64) -> bool {
        self.expecting
            .iter()
            .any(|yes| yes.peer_id == peer_id && yes.fingerprint == fingerprint && now < yes.until)
    }

    pub fn mark_asked(&mut self, peer_id: &str, now: i64) {
        for yes in self.expecting.iter_mut().filter(|y| y.peer_id == peer_id) {
            yes.asked_at = Some(now);
        }
    }

    /// The yes for `peer_id` is spent (paired) or wrong (another certificate).
    pub fn forget_expectation(&mut self, peer_id: &str) {
        self.expecting.retain(|yes| yes.peer_id != peer_id);
    }

    /// Everything about a device that was unpaired or replaced: what it
    /// offered, and what was said yes to about it.
    pub fn forget_peer(&mut self, device_id: &str) {
        self.offers
            .retain(|offer| offer.introducer_id != device_id && offer.intro.to != device_id);
        self.expecting
            .retain(|yes| yes.peer_id != device_id && yes.introducer_id != device_id);
    }
}

static BOOK: LazyLock<Mutex<Book>> = LazyLock::new(Default::default);

/// This device's book. The daemon takes the book as a parameter (so tests can
/// run several devices in one process); production passes this one.
pub fn global() -> &'static Mutex<Book> {
    &BOOK
}

/// Locks a book (a poisoned lock is recovered: it holds plain data).
pub fn lock(book: &Mutex<Book>) -> std::sync::MutexGuard<'_, Book> {
    book.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() as i64)
}

pub fn forget_peer(device_id: &str) {
    lock(global()).forget_peer(device_id);
}

#[cfg(test)]
mod tests;
