use std::collections::HashMap;
use std::sync::Mutex;

use crate::device_links::packet::{
    PACKET_TYPE_ACTIVITY, PACKET_TYPE_BATTERY, PACKET_TYPE_CLIPBOARD,
    PACKET_TYPE_CLIPBOARD_CONNECT, PACKET_TYPE_CONTACTS_REQUEST_ALL_UIDS_TIMESTAMPS,
    PACKET_TYPE_CONTACTS_REQUEST_VCARDS_BY_UID, PACKET_TYPE_CONTACTS_RESPONSE_UIDS_TIMESTAMPS,
    PACKET_TYPE_CONTACTS_RESPONSE_VCARDS, PACKET_TYPE_CONTROL, PACKET_TYPE_FILE_LANE,
    PACKET_TYPE_FINDMYPHONE_REQUEST, PACKET_TYPE_FIX_REQUEST, PACKET_TYPE_FOLDERS,
    PACKET_TYPE_HANDOFF, PACKET_TYPE_INTRODUCE, PACKET_TYPE_LOCK, PACKET_TYPE_LOCK_REQUEST,
    PACKET_TYPE_MOUSEPAD_REQUEST, PACKET_TYPE_MPRIS, PACKET_TYPE_MPRIS_REQUEST, PACKET_TYPE_NOTES,
    PACKET_TYPE_NOTES_ATT_V1, PACKET_TYPE_NOTES_META_V1, PACKET_TYPE_NOTIFICATION,
    PACKET_TYPE_NOTIFICATION_ACTION, PACKET_TYPE_NOTIFICATION_REPLY,
    PACKET_TYPE_NOTIFICATION_REQUEST, PACKET_TYPE_PERMISSIONS, PACKET_TYPE_PING,
    PACKET_TYPE_SCREEN_ERROR, PACKET_TYPE_SCREEN_READY, PACKET_TYPE_SCREEN_REQUEST,
    PACKET_TYPE_SCREEN_STOP, PACKET_TYPE_SETTINGS, PACKET_TYPE_SETTINGS_REQUEST,
    PACKET_TYPE_SHARE_INPUT_DEVICES, PACKET_TYPE_SHARE_INPUT_DEVICES_REQUEST,
    PACKET_TYPE_SHARE_REQUEST, PACKET_TYPE_SNIPPETS, PACKET_TYPE_SYNC_HAVE, PACKET_TYPE_TELEPHONY,
    PACKET_TYPE_TELEPHONY_REQUEST, PACKET_TYPE_UNLOCK_REQUEST,
};

/// Packets the desktop can act on when they arrive over the authenticated
/// WebRTC transport. Each entry has a matching arm in
/// `packet_handler::dispatch_webrtc_feature_packet` and a DeskLink Android
/// plugin that actually sends it.
const DESKTOP_INCOMING: [&str; 36] = [
    // Full control (Windows only): the phone's half of proving who is who. See `here`.
    PACKET_TYPE_CONTROL,
    // Live activities (W13): the phone's ongoing items.
    PACKET_TYPE_ACTIVITY,
    // The fast file lane (W18): a marker both ways.
    PACKET_TYPE_FILE_LANE,
    // Folder sync (F8): both ways.
    PACKET_TYPE_FOLDERS,
    // Delta resync (W2): the revs the phone holds, first on every ready.
    PACKET_TYPE_SYNC_HAVE,
    // Any-to-any: what the peer allows this computer to do to it (a report).
    PACKET_TYPE_PERMISSIONS,
    // Ask the device (`docs/HEALTH.md`): a request to fix what blocks a feature, both ways.
    PACKET_TYPE_FIX_REQUEST,
    // Any-to-any: a paired device offers another to this computer.
    PACKET_TYPE_INTRODUCE,
    // Glide (F4): the phone handing the pointer back.
    PACKET_TYPE_SHARE_INPUT_DEVICES,
    // Snippets and notes (F6): both ways.
    PACKET_TYPE_NOTES,
    PACKET_TYPE_NOTES_META_V1,
    // Attachments (notes-att-v1): advertised because the ops and the `notes-att` transfer work.
    PACKET_TYPE_NOTES_ATT_V1,
    PACKET_TYPE_SNIPPETS,
    PACKET_TYPE_CONTACTS_RESPONSE_UIDS_TIMESTAMPS,
    PACKET_TYPE_CONTACTS_RESPONSE_VCARDS,
    PACKET_TYPE_BATTERY,
    PACKET_TYPE_CLIPBOARD,
    PACKET_TYPE_CLIPBOARD_CONNECT,
    PACKET_TYPE_FINDMYPHONE_REQUEST,
    // The phone's answer to the desk's Lock (`lockResult`): a report only,
    // in its own arm (`packet_handler::lock_report_notice`) that never locks
    // or unlocks this computer, so a failed lock is told here (F30).
    PACKET_TYPE_LOCK,
    // The phone's Lock button, and its approval of an unlock (with the desk's
    // nonce; see `unlock`). Handled by `packet_handler::apply_lock_request`.
    PACKET_TYPE_LOCK_REQUEST,
    // Android's mousepad plugin is loaded only when the peer advertises this
    // receive capability. The WebRTC dispatcher validates a host-approved
    // portal lease before any input can reach the desktop.
    PACKET_TYPE_MOUSEPAD_REQUEST,
    // The phone's music (state), and the phone controlling the desk's players.
    PACKET_TYPE_MPRIS,
    PACKET_TYPE_MPRIS_REQUEST,
    PACKET_TYPE_NOTIFICATION,
    // The phone dismissing one of this computer's notifications (C1).
    PACKET_TYPE_NOTIFICATION_REQUEST,
    PACKET_TYPE_PING,
    // Screen sharing. `desklink.screen.frame` is deliberately absent on both
    // sides: video is a WebRTC media track, and the frame type is a vestige of
    // an earlier data-channel design that neither application implements.
    PACKET_TYPE_SCREEN_ERROR,
    PACKET_TYPE_SCREEN_READY,
    PACKET_TYPE_SCREEN_REQUEST,
    PACKET_TYPE_SCREEN_STOP,
    // The phone's own settings report (Ask on device: what it has on).
    PACKET_TYPE_SETTINGS,
    // A phone changing an allow-listed desk setting, or asking for one
    // (Ask on computer: a prompt here, never a change).
    PACKET_TYPE_SETTINGS_REQUEST,
    PACKET_TYPE_SHARE_REQUEST,
    // The phone's calls: the incoming-call bar, Answer/Decline, the timer.
    PACKET_TYPE_TELEPHONY,
    // The phone asking for an unlock nonce ("Unlock desk").
    PACKET_TYPE_UNLOCK_REQUEST,
];

/// Packets the desktop can construct from a command path, and that a DeskLink
/// Android plugin can consume. `desklink.systemvolume.request` is absent: the
/// phone has no receiver for it.
const DESKTOP_OUTGOING: [&str; 37] = [
    // Full control (Windows only): the helper's half.
    PACKET_TYPE_CONTROL,
    // Folder sync (F8): both ways.
    PACKET_TYPE_FILE_LANE,
    PACKET_TYPE_FOLDERS,
    // Delta resync (W2): the revs this desk holds.
    PACKET_TYPE_SYNC_HAVE,
    // Any-to-any: what this computer allows the peer to do to it.
    PACKET_TYPE_PERMISSIONS,
    // Ask the device (`docs/HEALTH.md`): a request to fix what blocks a feature, both ways.
    PACKET_TYPE_FIX_REQUEST,
    // Glide (F4): the pointer crossing onto the phone.
    PACKET_TYPE_SHARE_INPUT_DEVICES_REQUEST,
    // Snippets and notes (F6): both ways.
    PACKET_TYPE_NOTES,
    PACKET_TYPE_NOTES_META_V1,
    // Attachments (notes-att-v1): advertised because the ops and the `notes-att` transfer work.
    PACKET_TYPE_NOTES_ATT_V1,
    PACKET_TYPE_SNIPPETS,
    PACKET_TYPE_CONTACTS_REQUEST_ALL_UIDS_TIMESTAMPS,
    PACKET_TYPE_CONTACTS_REQUEST_VCARDS_BY_UID,
    PACKET_TYPE_CLIPBOARD,
    PACKET_TYPE_CLIPBOARD_CONNECT,
    PACKET_TYPE_FINDMYPHONE_REQUEST,
    // Lock & Hand Off: the terminal to continue on the phone.
    PACKET_TYPE_HANDOFF,
    // The lock-state confirmation sent back to the phone, and an unlock
    // refusal. A phone's lock *state* is never an instruction.
    // Any-to-any introductions (a report, both ways): "connect to this device?".
    PACKET_TYPE_INTRODUCE,
    PACKET_TYPE_LOCK,
    PACKET_TYPE_LOCK_REQUEST,
    PACKET_TYPE_MOUSEPAD_REQUEST,
    // The desk's players (state), and the desk controlling the phone's.
    PACKET_TYPE_MPRIS,
    PACKET_TYPE_MPRIS_REQUEST,
    // This computer's notifications on the phone (C1).
    PACKET_TYPE_NOTIFICATION,
    PACKET_TYPE_NOTIFICATION_ACTION,
    PACKET_TYPE_NOTIFICATION_REPLY,
    PACKET_TYPE_NOTIFICATION_REQUEST,
    PACKET_TYPE_PING,
    // Glide: the person asks the phone to turn Glide on there (a prompt on
    // the phone, which decides). Sent only to a phone that takes it.
    PACKET_TYPE_SETTINGS_REQUEST,
    PACKET_TYPE_SCREEN_ERROR,
    PACKET_TYPE_SCREEN_READY,
    PACKET_TYPE_SCREEN_REQUEST,
    PACKET_TYPE_SCREEN_STOP,
    // The desk's settings, on feature-ready and on every change.
    PACKET_TYPE_SETTINGS,
    PACKET_TYPE_SHARE_REQUEST,
    // Answer, decline, end, silence, mute and dial a call on the phone.
    PACKET_TYPE_TELEPHONY_REQUEST,
    // The desk's unlock nonce.
    PACKET_TYPE_UNLOCK_REQUEST,
];

/// Packet types this desktop carries over the authenticated WebRTC feature
/// bridge.
///
/// The Android application has its own list (`WebRtcFeatureProfile.enabled`).
/// They no longer have to be identical: after the handover the types used with
/// a peer are the **intersection** of the two (see [`record_peer_profile`]),
/// so updating one app before the other loses only the features the older one
/// lacks, never ping and the rest. Both lists are still pinned by tests.
///
/// `desklink.screen.*` is advertised but deliberately absent here: the screen
/// control plane is `desklink.remote-session.v1` on the control channel, and
/// the screen packet types exist only so the Android application loads its
/// screen plugin (see `DESKTOP_INCOMING`). They never cross the wire.
const WEBRTC_PROFILE: [&str; 39] = [
    // Full control (docs/FULL-CONTROL.md).
    PACKET_TYPE_CONTROL,
    // Live activities (W13).
    PACKET_TYPE_ACTIVITY,
    // Folder sync (F8).
    PACKET_TYPE_FILE_LANE,
    PACKET_TYPE_FOLDERS,
    // Delta resync (W2).
    PACKET_TYPE_SYNC_HAVE,
    // Any-to-any permissions report (both ways).
    PACKET_TYPE_PERMISSIONS,
    // Ask the device (`docs/HEALTH.md`): a request to fix what blocks a feature, both ways.
    PACKET_TYPE_FIX_REQUEST,
    // Glide (F4).
    PACKET_TYPE_SHARE_INPUT_DEVICES,
    PACKET_TYPE_SHARE_INPUT_DEVICES_REQUEST,
    // Snippets and notes (F6): both ways.
    PACKET_TYPE_NOTES,
    PACKET_TYPE_NOTES_META_V1,
    // Attachments (notes-att-v1): advertised because the ops and the `notes-att` transfer work.
    PACKET_TYPE_NOTES_ATT_V1,
    PACKET_TYPE_SNIPPETS,
    PACKET_TYPE_CONTACTS_REQUEST_ALL_UIDS_TIMESTAMPS,
    PACKET_TYPE_CONTACTS_REQUEST_VCARDS_BY_UID,
    PACKET_TYPE_CONTACTS_RESPONSE_UIDS_TIMESTAMPS,
    PACKET_TYPE_CONTACTS_RESPONSE_VCARDS,
    PACKET_TYPE_BATTERY,
    PACKET_TYPE_CLIPBOARD,
    PACKET_TYPE_CLIPBOARD_CONNECT,
    PACKET_TYPE_FINDMYPHONE_REQUEST,
    PACKET_TYPE_HANDOFF,
    // Any-to-any introductions (a report, both ways): "connect to this device?".
    PACKET_TYPE_INTRODUCE,
    PACKET_TYPE_LOCK,
    PACKET_TYPE_LOCK_REQUEST,
    PACKET_TYPE_MOUSEPAD_REQUEST,
    PACKET_TYPE_MPRIS,
    PACKET_TYPE_MPRIS_REQUEST,
    PACKET_TYPE_NOTIFICATION,
    PACKET_TYPE_NOTIFICATION_ACTION,
    PACKET_TYPE_NOTIFICATION_REPLY,
    PACKET_TYPE_NOTIFICATION_REQUEST,
    PACKET_TYPE_PING,
    PACKET_TYPE_SETTINGS,
    PACKET_TYPE_SETTINGS_REQUEST,
    PACKET_TYPE_SHARE_REQUEST,
    PACKET_TYPE_TELEPHONY,
    PACKET_TYPE_TELEPHONY_REQUEST,
    PACKET_TYPE_UNLOCK_REQUEST,
];

/// What a peer said in its handover it carries, filtered by our profile: the
/// types it accepts (`incoming`) and sends (`outgoing`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct PeerProfile {
    incoming: Vec<String>,
    outgoing: Vec<String>,
}

fn peer_profiles() -> &'static Mutex<HashMap<String, PeerProfile>> {
    static PROFILES: std::sync::OnceLock<Mutex<HashMap<String, PeerProfile>>> =
        std::sync::OnceLock::new();
    PROFILES.get_or_init(Default::default)
}

/// Forgets what `device_id` confirmed in its handover.
pub(crate) fn forget_peer_profile(device_id: &str) {
    if let Ok(mut profiles) = peer_profiles().lock() {
        profiles.remove(device_id);
    }
}

/// Records what `device_id` confirmed in its handover. From then on only the
/// intersection of its lists and ours is sent to it or accepted from it.
pub(crate) fn record_peer_profile(device_id: &str, incoming: &[String], outgoing: &[String]) {
    if let Ok(mut profiles) = peer_profiles().lock() {
        profiles.insert(
            device_id.to_string(),
            PeerProfile {
                incoming: webrtc_capabilities(incoming),
                outgoing: webrtc_capabilities(outgoing),
            },
        );
    }
}

/// Whether `device_id` takes `packet_type`: in our profile, and in what it
/// said it receives. A peer with no handover yet answers by our profile alone
/// (nothing is sent to it before the handover anyway).
pub(crate) fn peer_accepts(device_id: &str, packet_type: &str) -> bool {
    is_webrtc_feature(packet_type)
        && peer_profiles().lock().is_ok_and(|profiles| {
            profiles
                .get(device_id)
                .is_none_or(|peer| peer.incoming.iter().any(|known| known == packet_type))
        })
}

/// Whether `device_id` has completed its handover (its lists are recorded):
/// before that [`peer_accepts`] and [`peer_sends`] answer by our profile
/// alone, which says nothing about the peer.
pub(crate) fn has_peer_profile(device_id: &str) -> bool {
    peer_profiles()
        .lock()
        .is_ok_and(|profiles| profiles.contains_key(device_id))
}

/// Whether `device_id` has the capability `marker` (notes meta): in both its
/// recorded handover lists. Unlike [`peer_accepts`], no handover recorded is
/// *not* capable (nothing richer than today's format goes to it).
pub(crate) fn peer_has_capability(device_id: &str, marker: &str) -> bool {
    peer_profiles().lock().is_ok_and(|profiles| {
        profiles.get(device_id).is_some_and(|peer| {
            peer.incoming.iter().any(|known| known == marker)
                && peer.outgoing.iter().any(|known| known == marker)
        })
    })
}

/// Whether `packet_type` from `device_id` is accepted: in our profile, and in
/// what it said it sends.
pub(crate) fn peer_sends(device_id: &str, packet_type: &str) -> bool {
    is_webrtc_feature(packet_type)
        && peer_profiles().lock().is_ok_and(|profiles| {
            profiles
                .get(device_id)
                .is_none_or(|peer| peer.outgoing.iter().any(|known| known == packet_type))
        })
}

/// Whether a peer's handover list may stand for its identity: once both are
/// filtered by our profile, the handover may claim nothing the authenticated
/// identity did not. It may claim less (an older or newer build).
pub(crate) fn handover_list_is_consistent(handover: &[String], identity: &[String]) -> bool {
    let identity = webrtc_capabilities(identity);
    webrtc_capabilities(handover)
        .iter()
        .all(|capability| identity.contains(capability))
}

/// The WebRTC profile, for the shared-fixture test.
#[cfg(test)]
pub(crate) fn webrtc_profile() -> &'static [&'static str] {
    &WEBRTC_PROFILE
}

pub(crate) fn is_webrtc_feature(packet_type: &str) -> bool {
    WEBRTC_PROFILE.contains(&packet_type)
}

/// Returns the enabled WebRTC subset of an authenticated identity capability
/// list, sorted. The identity may describe future or legacy features; only
/// our profile is ever activated, and with a peer only the intersection.
pub(crate) fn webrtc_capabilities(capabilities: &[String]) -> Vec<String> {
    let mut result: Vec<_> = capabilities
        .iter()
        .filter(|capability| is_webrtc_feature(capability))
        .cloned()
        .collect();
    result.sort();
    result.dedup();
    result
}

/// 0.3 removed these features; their types are in no list and nobody
/// may send or accept them, whatever a peer advertises.
#[cfg(test)]
pub(crate) const REMOVED_TYPES: [&str; 15] = [
    "desklink.mousepad.keyboardstate",
    "desklink.automations",
    "desklink.runcommand",
    "desklink.runcommand.request",
    "desklink.digitizer",
    "desklink.digitizer.session",
    "desklink.presenter",
    "desklink.mousepad.echo",
    "desklink.systemvolume",
    "desklink.systemvolume.request",
    "desklink.connectivity_report",
    "desklink.share.request.update",
    "desklink.notification.cancel",
    "desklink.telephony.request_mute",
    "desklink.sms.request",
];

/// The capability contract for the desktop feature layer.  A packet is listed
/// only when the current desktop process has a handler that can consume it or
/// a command path that can construct it.  Portal and host-backend dependent
/// features are deliberately absent until their adapters are installed.
#[derive(Debug, Clone)]
pub struct FeatureRegistry {
    incoming: Vec<String>,
    outgoing: Vec<String>,
}

impl FeatureRegistry {
    /// The process-wide desktop capability contract.
    ///
    /// Built once. It is consulted on every feature send, including the
    /// remote-input path that runs at pointer-refresh rate, so rebuilding and
    /// re-sorting two `Vec<String>`s per call was pure waste.
    pub fn desktop() -> &'static Self {
        static DESKTOP: std::sync::OnceLock<FeatureRegistry> = std::sync::OnceLock::new();
        DESKTOP.get_or_init(|| Self {
            incoming: capabilities(&DESKTOP_INCOMING),
            outgoing: capabilities(&DESKTOP_OUTGOING),
        })
    }

    pub fn incoming_capabilities(&self) -> &[String] {
        &self.incoming
    }

    pub fn outgoing_capabilities(&self) -> &[String] {
        &self.outgoing
    }
}

/// Whether this computer has a handler for `packet_type`. Only Windows needs a helper for full control.
fn here(packet_type: &str) -> bool {
    packet_type != PACKET_TYPE_CONTROL || cfg!(windows)
}

fn capabilities(values: &[&str]) -> Vec<String> {
    let mut result: Vec<_> = values
        .iter()
        .filter(|value| here(value))
        .map(|value| (*value).to_string())
        .collect();
    result.sort();
    result.dedup();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn feature_registry_advertises_each_capability_once() {
        let registry = FeatureRegistry::desktop();
        for list in [
            registry.incoming_capabilities(),
            registry.outgoing_capabilities(),
        ] {
            let mut sorted = list.to_vec();
            sorted.sort();
            sorted.dedup();
            assert_eq!(sorted, list);
        }
    }

    /// A list without full control, which is offered on Windows alone; the rest is the same on every system.
    fn everywhere(list: &[String]) -> Vec<String> {
        let rest: Vec<String> = list
            .iter()
            .filter(|capability| *capability != PACKET_TYPE_CONTROL)
            .cloned()
            .collect();
        assert_eq!(rest.len() != list.len(), cfg!(windows), "desklink.control");
        rest
    }

    #[test]
    fn stable_webrtc_profile_advertises_only_implemented_directions() {
        let registry = FeatureRegistry::desktop();
        assert_eq!(
            everywhere(registry.incoming_capabilities()),
            strings(&[
                "desklink.activity",
                "desklink.battery",
                "desklink.clipboard",
                "desklink.clipboard.connect",
                "desklink.contacts.response_uids_timestamps",
                "desklink.contacts.response_vcards",
                "desklink.filelane.v1",
                "desklink.findmyphone.request",
                "desklink.fix.request",
                "desklink.folders",
                "desklink.introduce",
                "desklink.lock",
                "desklink.lock.request",
                "desklink.mousepad.request",
                "desklink.mpris",
                "desklink.mpris.request",
                "desklink.notes",
                "desklink.notes.att.v1",
                "desklink.notes.meta.v1",
                "desklink.notification",
                "desklink.notification.request",
                "desklink.permissions",
                "desklink.ping",
                "desklink.screen.error",
                "desklink.screen.ready",
                "desklink.screen.request",
                "desklink.screen.stop",
                "desklink.settings",
                "desklink.settings.request",
                "desklink.share.request",
                "desklink.shareinputdevices",
                "desklink.snippets",
                "desklink.sync.have",
                "desklink.telephony",
                "desklink.unlock.request",
            ])
        );
        assert_eq!(
            everywhere(registry.outgoing_capabilities()),
            strings(&[
                "desklink.clipboard",
                "desklink.clipboard.connect",
                "desklink.contacts.request_all_uids_timestamps",
                "desklink.contacts.request_vcards_by_uid",
                "desklink.filelane.v1",
                "desklink.findmyphone.request",
                "desklink.fix.request",
                "desklink.folders",
                "desklink.handoff",
                "desklink.introduce",
                "desklink.lock",
                "desklink.lock.request",
                "desklink.mousepad.request",
                "desklink.mpris",
                "desklink.mpris.request",
                "desklink.notes",
                "desklink.notes.att.v1",
                "desklink.notes.meta.v1",
                "desklink.notification",
                "desklink.notification.action",
                "desklink.notification.reply",
                "desklink.notification.request",
                "desklink.permissions",
                "desklink.ping",
                "desklink.screen.error",
                "desklink.screen.ready",
                "desklink.screen.request",
                "desklink.screen.stop",
                "desklink.settings",
                "desklink.settings.request",
                "desklink.share.request",
                "desklink.shareinputdevices.request",
                "desklink.snippets",
                "desklink.sync.have",
                "desklink.telephony.request",
                "desklink.unlock.request",
            ])
        );
    }

    /// Pinned so a one-sided edit is noticed; Android pins the same list in
    /// `profileMatchesTheDesktopFeatureRegistry`. A mismatch no longer breaks
    /// the handover (the intersection is used), but it does lose features.
    #[test]
    fn profile_matches_the_android_webrtc_feature_profile() {
        let mut profile: Vec<&str> = WEBRTC_PROFILE.to_vec();
        profile.sort_unstable();
        profile.dedup();
        assert_eq!(
            profile,
            vec![
                "desklink.activity",
                "desklink.battery",
                "desklink.clipboard",
                "desklink.clipboard.connect",
                "desklink.contacts.request_all_uids_timestamps",
                "desklink.contacts.request_vcards_by_uid",
                "desklink.contacts.response_uids_timestamps",
                "desklink.contacts.response_vcards",
                "desklink.control",
                "desklink.filelane.v1",
                "desklink.findmyphone.request",
                "desklink.fix.request",
                "desklink.folders",
                "desklink.handoff",
                "desklink.introduce",
                "desklink.lock",
                "desklink.lock.request",
                "desklink.mousepad.request",
                "desklink.mpris",
                "desklink.mpris.request",
                "desklink.notes",
                "desklink.notes.att.v1",
                "desklink.notes.meta.v1",
                "desklink.notification",
                "desklink.notification.action",
                "desklink.notification.reply",
                "desklink.notification.request",
                "desklink.permissions",
                "desklink.ping",
                "desklink.settings",
                "desklink.settings.request",
                "desklink.share.request",
                "desklink.shareinputdevices",
                "desklink.shareinputdevices.request",
                "desklink.snippets",
                "desklink.sync.have",
                "desklink.telephony",
                "desklink.telephony.request",
                "desklink.unlock.request",
            ]
        );
        assert!(!profile.contains(&"desklink.sftp"), "SFTP is gone");
    }

    #[test]
    fn removed_feature_types_are_in_no_list_and_never_accepted_or_sent() {
        let registry = FeatureRegistry::desktop();
        let advertised = strings(&REMOVED_TYPES);
        for removed in REMOVED_TYPES {
            assert!(!is_webrtc_feature(removed), "{removed}");
            assert!(!registry
                .incoming_capabilities()
                .iter()
                .any(|c| c == removed));
            assert!(!registry
                .outgoing_capabilities()
                .iter()
                .any(|c| c == removed));
            // Even a peer that confirms them in its handover gets nothing.
            record_peer_profile("removed-peer", &advertised, &advertised);
            assert!(!peer_accepts("removed-peer", removed), "{removed}");
            assert!(!peer_sends("removed-peer", removed), "{removed}");
        }
        assert!(webrtc_capabilities(&advertised).is_empty());
        assert_eq!(
            WEBRTC_PROFILE.len(),
            39,
            "Android's WebRtcFeatureProfile.enabled"
        );
    }

    /// What the desk puts in its own handover (`Capabilities` control): the
    /// profile's part of each registry list, sorted. Pinned in full so a type
    /// that drops out of one direction (the way `desklink.sync.have` once did
    /// on the phone) fails here, and so the two lists can be compared with
    /// the phone's by eye.
    #[test]
    fn the_desks_handover_lists_are_pinned_both_ways() {
        let registry = FeatureRegistry::desktop();
        let incoming = everywhere(&webrtc_capabilities(registry.incoming_capabilities()));
        let outgoing = everywhere(&webrtc_capabilities(registry.outgoing_capabilities()));
        // Delta resync is sent and received by both sides.
        for list in [&incoming, &outgoing] {
            assert!(
                list.iter()
                    .any(|capability| capability == PACKET_TYPE_SYNC_HAVE),
                "desklink.sync.have must be in both of the desk's handover lists"
            );
        }
        // Every profile type is in at least one list, and the ones in only
        // one are exactly the directional pairs below (a type in one list on
        // the desk and in neither on the phone is a feature that never
        // arrives).
        let mut one_way: Vec<String> = WEBRTC_PROFILE
            .iter()
            .filter(|capability| **capability != PACKET_TYPE_CONTROL)
            .filter(|capability| {
                let (i, o) = (
                    incoming.iter().any(|c| c == *capability),
                    outgoing.iter().any(|c| c == *capability),
                );
                assert!(i || o, "{capability} is in no handover list");
                i != o
            })
            .map(|capability| {
                let side = if incoming.iter().any(|c| c == capability) {
                    "incoming only"
                } else {
                    "outgoing only"
                };
                format!("{capability} ({side})")
            })
            .collect();
        one_way.sort();
        // The exact lists. The phone's `HandoverCapabilitiesTest` pins the same
        // two (`deskAccepts` = these incoming, `deskSends` = these outgoing).
        assert_eq!(
            incoming,
            [
                "desklink.activity",
                "desklink.battery",
                "desklink.clipboard",
                "desklink.clipboard.connect",
                "desklink.contacts.response_uids_timestamps",
                "desklink.contacts.response_vcards",
                "desklink.filelane.v1",
                "desklink.findmyphone.request",
                "desklink.fix.request",
                "desklink.folders",
                "desklink.introduce",
                "desklink.lock",
                "desklink.lock.request",
                "desklink.mousepad.request",
                "desklink.mpris",
                "desklink.mpris.request",
                "desklink.notes",
                "desklink.notes.att.v1",
                "desklink.notes.meta.v1",
                "desklink.notification",
                "desklink.notification.request",
                "desklink.permissions",
                "desklink.ping",
                "desklink.settings",
                "desklink.settings.request",
                "desklink.share.request",
                "desklink.shareinputdevices",
                "desklink.snippets",
                "desklink.sync.have",
                "desklink.telephony",
                "desklink.unlock.request"
            ]
        );
        assert_eq!(
            outgoing,
            [
                "desklink.clipboard",
                "desklink.clipboard.connect",
                "desklink.contacts.request_all_uids_timestamps",
                "desklink.contacts.request_vcards_by_uid",
                "desklink.filelane.v1",
                "desklink.findmyphone.request",
                "desklink.fix.request",
                "desklink.folders",
                "desklink.handoff",
                "desklink.introduce",
                "desklink.lock",
                "desklink.lock.request",
                "desklink.mousepad.request",
                "desklink.mpris",
                "desklink.mpris.request",
                "desklink.notes",
                "desklink.notes.att.v1",
                "desklink.notes.meta.v1",
                "desklink.notification",
                "desklink.notification.action",
                "desklink.notification.reply",
                "desklink.notification.request",
                "desklink.permissions",
                "desklink.ping",
                "desklink.settings",
                "desklink.settings.request",
                "desklink.share.request",
                "desklink.shareinputdevices.request",
                "desklink.snippets",
                "desklink.sync.have",
                "desklink.telephony.request",
                "desklink.unlock.request"
            ]
        );
        // The types in one direction only are directional pairs: what the
        // phone sends the desk accepts, what the desk sends the phone accepts.
        assert_eq!(one_way.len(), 13, "{one_way:?}");
    }

    /// Every type each registry lists, except the screen types, rides the
    /// bridge; nothing is in the profile that no direction implements.
    #[test]
    fn the_profile_is_what_the_registries_implement() {
        let registry = FeatureRegistry::desktop();
        for capability in WEBRTC_PROFILE
            .iter()
            .filter(|capability| **capability != PACKET_TYPE_CONTROL || cfg!(windows))
        {
            assert!(
                registry
                    .incoming_capabilities()
                    .iter()
                    .any(|c| c == capability)
                    || registry
                        .outgoing_capabilities()
                        .iter()
                        .any(|c| c == capability),
                "{capability} is in the profile but not implemented"
            );
        }
    }

    #[test]
    fn screen_capabilities_are_advertised_but_never_bridged() {
        for screen in [
            "desklink.screen.request",
            "desklink.screen.ready",
            "desklink.screen.stop",
            "desklink.screen.error",
        ] {
            assert!(DESKTOP_INCOMING.contains(&screen) && DESKTOP_OUTGOING.contains(&screen));
            assert!(!is_webrtc_feature(screen));
        }
    }

    #[test]
    fn capability_filtering_drops_types_outside_the_profile() {
        assert!(is_webrtc_feature("desklink.mpris"));
        assert!(!is_webrtc_feature("desklink.sftp"));
        assert_eq!(
            webrtc_capabilities(&strings(&[
                "desklink.sftp",
                "desklink.ping",
                "desklink.battery",
                "desklink.ping",
            ])),
            strings(&["desklink.battery", "desklink.ping"])
        );
    }

    /// An older phone (a subset) still gets everything both have; a type only
    /// one side has is neither sent nor accepted.
    #[test]
    fn a_peer_with_a_subset_still_gets_the_common_features() {
        let device = "intersection-peer";
        record_peer_profile(
            device,
            &strings(&["desklink.ping", "desklink.clipboard", "desklink.sftp"]),
            &strings(&["desklink.ping", "desklink.battery"]),
        );
        assert!(peer_accepts(device, "desklink.ping"));
        assert!(peer_accepts(device, "desklink.clipboard"));
        assert!(
            !peer_accepts(device, "desklink.mpris"),
            "the old phone lacks it"
        );
        assert!(!peer_accepts(device, "desklink.sftp"), "we lack it");
        assert!(peer_sends(device, "desklink.battery"));
        assert!(!peer_sends(device, "desklink.mpris.request"));
        // A device with no handover yet is judged by our profile.
        assert!(peer_accepts("never-handed-over", "desklink.ping"));
        assert!(!peer_accepts("never-handed-over", "desklink.sftp"));
    }

    #[test]
    fn a_handover_may_claim_less_than_the_identity_never_more() {
        let identity = strings(&[
            "desklink.ping",
            "desklink.battery",
            "desklink.screen.request",
        ]);
        assert!(handover_list_is_consistent(
            &strings(&["desklink.ping"]),
            &identity
        ));
        // Types outside our profile do not count either way.
        assert!(handover_list_is_consistent(
            &strings(&["desklink.ping", "desklink.future.thing"]),
            &identity
        ));
        assert!(!handover_list_is_consistent(
            &strings(&["desklink.ping", "desklink.mpris"]),
            &identity
        ));
    }
}
