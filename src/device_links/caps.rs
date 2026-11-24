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

use std::collections::{BTreeSet, HashMap};
use std::sync::Mutex;

use super::device_info::DeviceInfo;
use super::packet::*;

pub const SCREEN_SHARE: &str = "screen.share";
pub const SCREEN_VIEW: &str = "screen.view";
pub const CONTROL_HOST: &str = "control.host";
pub const CONTROL_CLIENT: &str = "control.client";
/// Bucket version vectors keyed by device id (`vv2`, `docs/ANY-TO-ANY.md` section 9).
pub const BUCKET_VV2: &str = "bucket.vv2";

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

/// This computer's caps: its packet lists, with the screen halves added only
/// where the media can really work (VP8 encode to share, a VP8 decoder and
/// the GTK sink to view).
pub fn local() -> Vec<String> {
    static LOCAL: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    LOCAL.get_or_init(compute_local).clone()
}

fn compute_local() -> Vec<String> {
    let registry = super::features::FeatureRegistry::desktop();
    let mut caps = derive(
        registry.incoming_capabilities(),
        registry.outgoing_capabilities(),
    );
    caps.remove(SCREEN_SHARE);
    caps.remove(SCREEN_VIEW);
    caps.extend(kind_halves(false).into_iter().map(String::from));
    caps.insert(BUCKET_VV2.to_string());
    let halves = probe_screen_halves();
    if halves.share {
        caps.insert(SCREEN_SHARE.to_string());
    }
    if halves.view {
        caps.insert(SCREEN_VIEW.to_string());
    }
    caps.into_iter().collect()
}

/// What screen media this computer can do (the platform `Capture` service
/// answers with this; the GStreamer probe is the only OS-facing code here).
pub(crate) fn probe_screen_halves() -> crate::platform::ScreenHalves {
    let _ = gst::init();
    let found = |name: &str| cfg!(test) || gst::ElementFactory::find(name).is_some();
    crate::platform::ScreenHalves {
        share: found("vp8enc"),
        view: found("vp8dec") && found("gtk4paintablesink"),
    }
}

/// Halves only a desktop has (its pointer leaving for a peer or arriving,
/// being kept awake or unlocked, hosting terminals, driving a phone's DND,
/// calls and contacts from a computer). A phone or tablet is never taken to
/// have them, whatever it lists or sends: it behaves as the matrix says
/// (`docs/ANY-TO-ANY.md` section 8), whether or not it is a tablet.
const DESKTOP_ONLY: [&str; 7] = [
    "glide.send",
    KEEPAWAKE_HOST,
    UNLOCK_HOST,
    TERMINAL_HOST,
    "dnd.client",
    "telephony.client",
    "contacts.client",
];

pub const TERMINAL_HOST: &str = "terminal.host";
pub const UNLOCK_HOST: &str = "unlock.host";
pub const KEEPAWAKE_HOST: &str = "keepawake.host";

/// What only a phone or tablet is: it can be unlocked-approved from, host
/// calls, contacts and Do Not Disturb, and attach to a terminal.
const MOBILE_HALVES: [&str; 6] = [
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
fn kind_halves(mobile: bool) -> Vec<&'static str> {
    if mobile {
        MOBILE_HALVES.to_vec()
    } else {
        DESKTOP_ONLY.to_vec()
    }
}

impl DeviceInfo {
    /// What this device can do: its own `caps`, else derived from its
    /// lists plus the halves of its kind. A phone or tablet never has a
    /// desktop-only one.
    pub fn effective_caps(&self) -> BTreeSet<String> {
        let mut caps: BTreeSet<String> = if self.caps.is_empty() {
            let mut caps = derive(&self.incoming_capabilities, &self.outgoing_capabilities);
            caps.extend(kind_halves(self.is_mobile()).into_iter().map(String::from));
            caps
        } else {
            self.caps.iter().cloned().collect()
        };
        if self.is_mobile() {
            caps.retain(|cap| !DESKTOP_ONLY.contains(&cap.as_str()));
        } else {
            caps.remove("glide.receive");
        }
        caps
    }

    /// Phones and tablets: the only peers that read the legacy screen
    /// `direction` values.
    pub fn is_mobile(&self) -> bool {
        matches!(self.device_type.as_str(), "phone" | "tablet")
    }
}

struct Peer {
    caps: BTreeSet<String>,
    mobile: bool,
}

fn peers() -> &'static Mutex<HashMap<String, Peer>> {
    static PEERS: std::sync::OnceLock<Mutex<HashMap<String, Peer>>> = std::sync::OnceLock::new();
    PEERS.get_or_init(Default::default)
}

/// Remembers an authenticated peer's caps (at its handover).
pub(crate) fn record_peer(info: &DeviceInfo) {
    if let Ok(mut peers) = peers().lock() {
        peers.insert(
            info.id.clone(),
            Peer {
                caps: info.effective_caps(),
                mobile: info.is_mobile(),
            },
        );
    }
}

pub(crate) fn forget_peer(device_id: &str) {
    if let Ok(mut peers) = peers().lock() {
        peers.remove(device_id);
    }
}

/// Whether the peer has `cap`; false for a peer not yet known.
pub fn peer_has(device_id: &str, cap: &str) -> bool {
    peers()
        .lock()
        .is_ok_and(|peers| peers.get(device_id).is_some_and(|p| p.caps.contains(cap)))
}

/// Whether `device_id` reads only the legacy wire values (a phone or tablet,
/// or a peer not known yet): what to send it besides the neutral ones.
pub fn legacy_peer(device_id: &str) -> bool {
    !peer_known(device_id) || peer_is_mobile(device_id)
}

/// Whether the peer's caps are recorded (its handover has happened).
pub fn peer_known(device_id: &str) -> bool {
    peers()
        .lock()
        .is_ok_and(|peers| peers.contains_key(device_id))
}

/// The peer's caps, `None` until its handover recorded them.
pub fn peer_caps(device_id: &str) -> Option<BTreeSet<String>> {
    peers()
        .lock()
        .ok()
        .and_then(|peers| peers.get(device_id).map(|peer| peer.caps.clone()))
}

/// Whether the peer is a phone or tablet (legacy `direction` values only).
pub fn peer_is_mobile(device_id: &str) -> bool {
    peers()
        .lock()
        .is_ok_and(|peers| peers.get(device_id).is_some_and(|peer| peer.mobile))
}

/// Why a screen exchange with `device_id` cannot work on this build, `None`
/// when it can. `peer_holds`: the peer's screen is the video (this computer
/// views it), else this computer's screen goes to the peer. A peer not yet
/// known is not refused (the handover has not said anything).
pub fn screen_unsupported(device_id: &str, peer_holds: bool) -> Option<String> {
    let known = peers()
        .lock()
        .is_ok_and(|peers| peers.contains_key(device_id));
    let (mine, theirs, mine_words, theirs_words) = if peer_holds {
        (
            SCREEN_VIEW,
            SCREEN_SHARE,
            "This computer cannot show another screen (it needs the GTK video sink and a VP8 decoder)",
            "That device cannot share its screen",
        )
    } else {
        (
            SCREEN_SHARE,
            SCREEN_VIEW,
            "This computer cannot share its screen (it needs the VP8 encoder)",
            "That device cannot show another screen",
        )
    };
    if !local().iter().any(|cap| cap == mine) {
        return Some(format!("Not supported on this build: {mine_words}"));
    }
    (known && !peer_has(device_id, theirs))
        .then(|| format!("Not supported on this build: {theirs_words}"))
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

    #[test]
    fn caps_in_the_identity_win_and_the_peer_kind_is_only_the_legacy_alias() {
        let mut info = DeviceInfo::local("a".repeat(32), "Desk".into());
        assert!(info.effective_caps().contains(SCREEN_VIEW));
        info.caps = list(&[SCREEN_SHARE]);
        let caps = info.effective_caps();
        assert!(caps.contains(SCREEN_SHARE) && !caps.contains(SCREEN_VIEW));
        let packet = info.to_identity_packet(1716);
        assert_eq!(
            DeviceInfo::from_identity_packet(&packet).unwrap().caps,
            list(&[SCREEN_SHARE])
        );
        info.device_type = "tablet".into();
        assert!(info.is_mobile());
        // Desktop-only features are never a phone's, whatever it lists.
        info.caps = list(&[
            SCREEN_VIEW,
            "glide.receive",
            "glide.send",
            TERMINAL_HOST,
            "dnd.host",
        ]);
        assert_eq!(
            info.effective_caps().into_iter().collect::<Vec<_>>(),
            list(&["dnd.host", "glide.receive", SCREEN_VIEW]),
            "a device receives Glide and hosts nothing a desktop hosts, tablet or not"
        );
        // Without caps: the halves of its kind come with its lists.
        info.caps.clear();
        let phone = info.effective_caps();
        assert!(phone.contains("telephony.host") && !phone.contains(KEEPAWAKE_HOST));
        info.device_type = "desktop".into();
        let desk = info.effective_caps();
        assert!(desk.contains(KEEPAWAKE_HOST) && desk.contains(TERMINAL_HOST));
        assert!(!desk.contains("telephony.host") && !desk.contains("dnd.host"));
    }

    #[test]
    fn a_peer_without_the_cap_is_refused_with_a_reason_instead_of_a_broken_tile() {
        let mut info = DeviceInfo::local("caps-peer-1".into(), "Other".into());
        info.caps = list(&[SCREEN_VIEW]);
        record_peer(&info);
        assert_eq!(screen_unsupported("caps-peer-1", false), None);
        let reason = screen_unsupported("caps-peer-1", true).unwrap();
        assert!(
            reason.starts_with("Not supported on this build"),
            "{reason}"
        );
        assert_eq!(screen_unsupported("caps-peer-unknown", true), None);
        forget_peer("caps-peer-1");
        assert!(!peer_has("caps-peer-1", SCREEN_VIEW));
    }

    /// `testdata/caps_derive.json` (the phone reads the same file): a device
    /// of each kind with the given lists has exactly these caps, whether it
    /// sends none (the desk derives them) or says them itself.
    #[test]
    fn the_shared_caps_fixture_holds_with_and_without_the_peers_own_caps() {
        let f: serde_json::Value =
            serde_json::from_str(include_str!("../../testdata/caps_derive.json")).unwrap();
        let strings = |v: &serde_json::Value| -> Vec<String> {
            v.as_array()
                .unwrap()
                .iter()
                .map(|s| s.as_str().unwrap().to_string())
                .collect()
        };
        for case in f["cases"].as_array().unwrap() {
            let name = case["name"].as_str().unwrap();
            let mut info = DeviceInfo::local("a".repeat(32), "Peer".into());
            info.device_type = case["kind"].as_str().unwrap().into();
            info.incoming_capabilities = strings(&case["incoming"]);
            info.outgoing_capabilities = strings(&case["outgoing"]);
            info.caps = Vec::new();
            let expected: BTreeSet<String> = strings(&case["expectedCaps"]).into_iter().collect();
            assert_eq!(
                info.effective_caps(),
                expected,
                "{name}: derived by the desk"
            );
            // The same peer saying its caps itself (plus the vv2 cap).
            let mut said = expected.clone();
            if case["sendsBucketVv2"] == true {
                said.insert(BUCKET_VV2.to_string());
            }
            info.caps = said.iter().cloned().collect();
            assert_eq!(info.effective_caps(), said, "{name}: sent by the peer");
            let mut without = said;
            without.remove(BUCKET_VV2);
            assert_eq!(without, expected, "{name}: only bucket.vv2 is added");
        }
    }
}
