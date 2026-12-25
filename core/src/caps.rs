//! Capabilities (`caps`, `docs/ANY-TO-ANY.md` section 1): what a device's
//! build *can* do, as one sorted list of neutral names in its identity. A
//! device never behaves differently because of its `deviceType`; features are
//! gated on these, on the peer's grants and on the OS.
//!
//! An older peer sends no `caps`: [`derive`] reads them off its
//! `incomingCapabilities`/`outgoingCapabilities`, so an old phone and a new
//! desktop still agree what a screen exchange is. Only the *legacy direction
//! values* of `desklink.remote-session.v1` look at the device kind
//! ([`peer_is_mobile`]), because an old build reads nothing else.

use super::packet::*;
use std::collections::BTreeSet;

pub const SCREEN_SHARE: &str = "screen.share";
pub const SCREEN_VIEW: &str = "screen.view";
pub const CONTROL_HOST: &str = "control.host";
pub const CONTROL_CLIENT: &str = "control.client";
/// Bucket version vectors keyed by device id (`vv2`, `docs/ANY-TO-ANY.md` section 9).
pub const BUCKET_VV2: &str = "bucket.vv2";
/// Capability for `desklink.fix.request` (`docs/HEALTH.md`): sent in every
/// desk's `caps` once both apps handle the packet. Not derived from lists.
pub const FIXREQUEST_V1: &str = "fixrequest.v1";

/// The caps implied by the packet lists of a peer that sends none.
pub fn derive(incoming: &[String], outgoing: &[String]) -> BTreeSet<String> {
    let has = |list: &[String], packet: &str| list.iter().any(|known| known == packet);
    let either = |packet: &str| has(incoming, packet) || has(outgoing, packet);
    let mut caps = BTreeSet::new();
    let mut add = |on: bool, cap: &str| {
        if on {
            caps.insert(cap.to_string());
        }
    };
    // The screen packet types exist so a peer's screen plugin loads: any of
    // them means both halves of the exchange.
    let screen = [
        PACKET_TYPE_SCREEN_REQUEST,
        PACKET_TYPE_SCREEN_READY,
        PACKET_TYPE_SCREEN_ERROR,
        PACKET_TYPE_SCREEN_STOP,
    ]
    .iter()
    .any(|packet| either(packet));
    add(screen, SCREEN_SHARE);
    add(screen, SCREEN_VIEW);
    add(has(incoming, PACKET_TYPE_MOUSEPAD_REQUEST), CONTROL_HOST);
    add(has(outgoing, PACKET_TYPE_MOUSEPAD_REQUEST), CONTROL_CLIENT);
    add(has(outgoing, PACKET_TYPE_NOTIFICATION), "notify.send");
    add(has(incoming, PACKET_TYPE_NOTIFICATION), "notify.receive");
    add(either(PACKET_TYPE_SHARE_REQUEST), "files");
    add(either(PACKET_TYPE_NOTES), "notes");
    add(either(PACKET_TYPE_CLIPBOARD), "clipboard");
    add(either(PACKET_TYPE_MPRIS), "media");
    add(
        has(outgoing, PACKET_TYPE_SHARE_INPUT_DEVICES_REQUEST),
        "glide.send",
    );
    add(
        has(incoming, PACKET_TYPE_SHARE_INPUT_DEVICES_REQUEST),
        "glide.receive",
    );
    caps
}

/// This computer's caps from the packet lists it advertises: the screen
/// halves only where the media can really work (`share`: an encoder to share,
/// `view`: a decoder and a sink to view).
pub fn local_caps(
    incoming: &[String],
    outgoing: &[String],
    share: bool,
    view: bool,
) -> Vec<String> {
    let mut caps = derive(incoming, outgoing);
    caps.remove(SCREEN_SHARE);
    caps.remove(SCREEN_VIEW);
    caps.extend(kind_halves(false).into_iter().map(String::from));
    caps.insert(BUCKET_VV2.to_string());
    caps.insert(FIXREQUEST_V1.to_string());
    if share {
        caps.insert(SCREEN_SHARE.to_string());
    }
    if view {
        caps.insert(SCREEN_VIEW.to_string());
    }
    caps.into_iter().collect()
}

/// Halves only a desktop has (its pointer leaving for a peer or arriving,
/// being kept awake or unlocked, hosting terminals, driving a phone's DND,
/// calls and contacts from a computer). A phone or tablet is never taken to
/// have them, whatever it lists or sends: it behaves as the matrix says
/// (`docs/ANY-TO-ANY.md` section 8), whether or not it is a tablet.
pub const DESKTOP_ONLY: [&str; 7] = [
    "glide.send",
    KEEPAWAKE_HOST,
    UNLOCK_HOST,
    TERMINAL_HOST,
    "dnd.client",
    "telephony.client",
    "contacts.client",
];

/// What a computer says it can never do, so a phone does not offer it. An older build sends none of them.
pub const NO_EXTEND_CAP: &str = "extend.none";
pub const NO_MIC_CAP: &str = "mic.none";
pub const NO_UNLOCK_CAP: &str = "unlock.none";
pub const NO_DND_CAP: &str = "dnd.none";

pub const TERMINAL_HOST: &str = "terminal.host";
pub const UNLOCK_HOST: &str = "unlock.host";
pub const KEEPAWAKE_HOST: &str = "keepawake.host";

/// What only a phone or tablet is: it can be unlocked-approved from, host
/// calls, contacts and Do Not Disturb, and attach to a terminal.
pub const MOBILE_HALVES: [&str; 6] = [
    // The phone receives the desktop's pointer (its Accessibility service);
    // no desktop receives one yet.
    "glide.receive",
    "unlock.approve",
    "terminal.client",
    "telephony.host",
    "contacts.host",
    "dnd.host",
];

/// The halves a peer of this kind has when it sent no `caps` (its lists say
/// nothing of them): a phone's, or a desktop's.
pub fn kind_halves(mobile: bool) -> Vec<&'static str> {
    if mobile {
        MOBILE_HALVES.to_vec()
    } else {
        DESKTOP_ONLY.to_vec()
    }
}

/// What a device of one kind can do: its own `caps` when it sent any, else
/// derived from its lists plus the halves of its kind. A phone or tablet
/// (`mobile`) never has a desktop-only one; a desktop never receives Glide.
pub fn effective(
    own: &[String],
    incoming: &[String],
    outgoing: &[String],
    mobile: bool,
) -> BTreeSet<String> {
    let mut caps: BTreeSet<String> = if own.is_empty() {
        let mut caps = derive(incoming, outgoing);
        caps.extend(kind_halves(mobile).into_iter().map(String::from));
        caps
    } else {
        own.iter().cloned().collect()
    };
    if mobile {
        caps.retain(|cap| !DESKTOP_ONLY.contains(&cap.as_str()));
    } else {
        caps.remove("glide.receive");
    }
    caps
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn an_old_phone_gets_its_caps_from_its_lists_and_a_desktop_does_not_depend_on_one_side() {
        let phone = derive(
            &list(&[PACKET_TYPE_SCREEN_REQUEST, PACKET_TYPE_MOUSEPAD_REQUEST]),
            &list(&[PACKET_TYPE_SCREEN_READY]),
        );
        assert!(phone.contains(SCREEN_SHARE) && phone.contains(SCREEN_VIEW));
        assert!(phone.contains(CONTROL_HOST) && !phone.contains(CONTROL_CLIENT));
        // One-sided lists (a screen type only in `outgoing`) still count.
        let one_sided = derive(&[], &list(&[PACKET_TYPE_SCREEN_STOP]));
        assert!(one_sided.contains(SCREEN_SHARE));
        assert!(derive(&[], &[]).is_empty());
    }
}
