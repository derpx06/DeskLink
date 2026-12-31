//! The daemon's side of introductions (see `device_links::introductions` for
//! the rules). Takes the [`Book`] as a parameter, so tests run three devices
//! in one process; production passes `introductions::global()`.
//!
//! An introduction grants nothing. A yes from this device's person only lets
//! [`drive`] pair with the device it named: a link must be up whose certificate
//! hashes to the fingerprint the introducer vouched for, the lower device id
//! sends the pair request, and the other side accepts it only if its own
//! person said yes as well. Otherwise the request is the ordinary prompt with
//! its key to compare.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::handle::DaemonEvent;
use super::pairing_commands::PairingContext;
use super::state::{push_error, push_event};
use crate::device_links::config::Config;
use crate::device_links::introductions::{self as intro, Book, Intro};
use crate::device_links::packet::NetworkPacket;
use crate::device_links::pairing::PairState;

/// A taken-in introduction, for the person to answer.
pub(crate) fn on_packet(
    book: &Mutex<Book>,
    config: &Arc<Mutex<Config>>,
    events: &Arc<Mutex<Vec<DaemonEvent>>>,
    introducer_id: &str,
    packet: &NetworkPacket,
    now: i64,
) -> Result<(), String> {
    let (local_id, certificate, introducer_name, trusted) = {
        let config = config
            .lock()
            .map_err(|_| "Config lock poisoned".to_string())?;
        let name = config
            .trusted_devices()
            .find(|device| device.id == introducer_id)
            .map(|device| device.name.clone())
            .unwrap_or_default();
        let trusted: Vec<String> = config
            .trusted_devices()
            .map(|device| device.id.clone())
            .collect();
        (
            config.local_device_id().to_string(),
            config.trusted_certificate_pem(introducer_id),
            name,
            trusted,
        )
    };
    let offer = intro::lock(book).receive(
        &local_id,
        introducer_id,
        certificate.as_deref(),
        &|id| trusted.iter().any(|known| known == id),
        packet,
        now,
    )?;
    push_event(
        events,
        DaemonEvent::IntroductionOffered {
            nonce: offer.intro.nonce,
            introducer_name,
            name: offer.intro.name,
        },
    );
    Ok(())
}

/// The packets that offer `a` and `b` to each other: `(recipient, packet)`
/// twice. Both must be paired with this device; their certificates are the
/// stored ones, so the fingerprints are what this device really paired.
pub(crate) fn build_introductions(
    config: &Arc<Mutex<Config>>,
    a: &str,
    b: &str,
    now: i64,
) -> Result<Vec<(String, NetworkPacket)>, String> {
    if a == b {
        return Err("Pick two different devices".to_string());
    }
    let config = config
        .lock()
        .map_err(|_| "Config lock poisoned".to_string())?;
    let me = config.local_device_id().to_string();
    let known = |id: &str| {
        config
            .trusted_devices()
            .find(|device| device.id == id)
            .map(|device| (device.name.clone(), device.certificate_pem.clone()))
            .ok_or_else(|| "Both devices must be paired with this computer".to_string())
    };
    let (name_a, pem_a) = known(a)?;
    let (name_b, pem_b) = known(b)?;
    // A is told about B, and B about A. (`to` is the introduced device.)
    let mut out = Vec::new();
    for (recipient, introduced, name, pem) in [(a, b, name_b, pem_b), (b, a, name_a, pem_a)] {
        let packet = intro::packet(
            config.key(),
            &me,
            recipient,
            &Intro {
                to: introduced.to_string(),
                name,
                fingerprint: intro::fingerprint_of_pem(&pem)?,
                nonce: intro::new_nonce(now)?,
            },
        )?;
        out.push((recipient.to_string(), packet));
    }
    Ok(out)
}

/// The person's answer to an offer.
pub(crate) fn answer(
    ctx: &PairingContext,
    book: &Mutex<Book>,
    nonce: &str,
    accept: bool,
    now: i64,
) {
    if accept {
        if let Err(error) = intro::lock(book).accept(nonce, now) {
            push_error(&ctx.errors, error);
            return;
        }
        drive(ctx, book, now);
    } else {
        intro::lock(book).decline(nonce);
    }
}

/// Once a second: moves every live yes one step towards a pairing, or drops
/// it. Never trusts anything itself; pairing goes through `PairingContext`.
pub(crate) fn drive(ctx: &PairingContext, book: &Mutex<Book>, now: i64) {
    let yeses = {
        let mut book = intro::lock(book);
        book.expire(now);
        book.expectations(now)
    };
    let (local_id, trusted): (String, HashMap<String, ()>) = match ctx.config.lock() {
        Ok(config) => (
            config.local_device_id().to_string(),
            config
                .trusted_devices()
                .map(|device| (device.id.clone(), ()))
                .collect(),
        ),
        Err(_) => return,
    };
    for yes in yeses {
        if trusted.contains_key(&yes.peer_id) {
            intro::lock(book).forget_expectation(&yes.peer_id);
            continue;
        }
        let Some(binding) = ctx.sessions.current_binding(&yes.peer_id) else {
            continue;
        };
        // The pinned check: the certificate this link really presented.
        let presented = intro::fingerprint_of_pem(&binding.link.certificate_pem);
        if presented.as_deref() != Ok(yes.fingerprint.as_str()) {
            intro::lock(book).forget_expectation(&yes.peer_id);
            push_error(
                &ctx.errors,
                format!(
                    "{} did not present the certificate it was introduced with, so it was not paired",
                    yes.name
                ),
            );
            continue;
        }
        let state = ctx
            .sessions
            .with_session(&binding, |session| {
                let pairing = &session.pairing;
                (pairing.state, pairing.has_code() && !pairing.confirmed())
            })
            .ok();
        match state {
            // Both sides said yes, for this very certificate: no code to compare.
            Some((PairState::RequestedByPeer | PairState::Requested, true)) => {
                ctx.accept_pair(&yes.peer_id, None)
            }
            Some((PairState::NotPaired, _)) if local_id < yes.peer_id && yes.due_to_ask(now) => {
                intro::lock(book).mark_asked(&yes.peer_id, now);
                ctx.send_pair_request(&yes.peer_id);
            }
            _ => {}
        }
    }
}
