#![allow(dead_code)] // Wired into the live GStreamer transport in the next slice.

pub(crate) mod audio;
pub(crate) mod audio_session;
mod beside;
pub(crate) mod capture;
pub(crate) mod coordinator;
pub(crate) mod desktop_session;
pub(crate) mod file_lane;
pub(crate) use crate::core::file_protocol;
mod handover;
pub(crate) mod ice;
mod peer_backend;
mod peer_connection;
#[cfg(debug_assertions)]
pub(crate) use coordinator::debug_inject_desktop_input;
pub(crate) mod remote_session;
pub(crate) mod screen;
mod signaling;
pub(crate) mod terminal_bridge;
pub(crate) use crate::core::terminal_protocol;
pub(crate) mod transfer_board;
pub(crate) mod transfer_manager;

// This system's screen, sound and typing focus. Another system brings files with the first three names (`crate::os`);
// the rest are only named by Linux files.
#[cfg(not(target_os = "linux"))]
pub(crate) use crate::os::{desk_screen, desk_sound, text_focus};
#[cfg(target_os = "linux")]
pub(crate) mod desk_screen;
#[cfg(target_os = "linux")]
pub(crate) mod desk_sound;
#[cfg(target_os = "linux")]
pub(crate) mod ime_focus;
#[cfg(target_os = "linux")]
pub(crate) mod pulse;
#[cfg(target_os = "linux")]
pub(crate) mod remote_desktop_portal;
#[cfg(target_os = "linux")]
pub(crate) mod text_focus;
#[cfg(target_os = "linux")]
pub(crate) mod virtual_display;
#[cfg(target_os = "linux")]
pub(crate) mod wlr_extend;
#[cfg(target_os = "linux")]
pub(crate) mod wlr_input;
#[cfg(target_os = "linux")]
pub(crate) mod x11_desktop;
#[cfg(target_os = "linux")]
pub(crate) mod x11_extend;

#[cfg(target_os = "linux")]
pub(crate) use desk_screen::clear_dead_screens;
#[allow(unused_imports)]
pub use handover::{
    AuthenticationTranscript, HandoverControlKind, HandoverControlMessage, HandoverRuntime,
    HandoverState, HANDOVER_MESSAGE_TYPE,
};
pub(crate) use peer_backend::create_peer;
#[allow(unused_imports)]
pub use peer_backend::PeerBackend;
pub(crate) use peer_connection::{plugin_problem, receive_buffer_is_small, REQUIRED_ELEMENTS};
#[allow(unused_imports)]
pub use peer_connection::{DesktopWebRtcPeer, PeerEvent};
#[allow(unused_imports)]
pub use signaling::{SignalingMessageType, WebRtcSignalingMessage};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::device_links::packet::{
    NetworkPacket, PACKET_TYPE_HEARTBEAT, PACKET_TYPE_MOUSEPAD_REQUEST, PACKET_TYPE_PAIR,
    PACKET_TYPE_WEBRTC_SIGNAL_V1,
};

pub const ENVELOPE_VERSION: u32 = 1;
pub const NETWORK_PACKET_MESSAGE_TYPE: &str = "desklink.packet.v1";
pub const MAX_PAYLOAD_BYTES: usize = 128 * 1024;
pub const MAX_ENVELOPE_BYTES: usize = 256 * 1024;
/// The largest message one data channel may carry: 64 KiB.
///
/// Our SDP carries no `a=max-message-size`, so webrtcbin assumes RFC 8841's
/// 64 KiB default, and so does the phone's libwebrtc. A larger send does not
/// fail cleanly: GStreamer's `sctpenc` puts the whole SCTP association in an
/// error state ("Could not write to resource") and every channel goes silent,
/// so the peer is rebuilt every ~16 s for as long as the sender retries (seen
/// with 100 KiB contact replies). Envelopes over this are refused before they
/// reach a data channel, as an ordinary send error.
pub const MAX_WIRE_MESSAGE_BYTES: usize = 64 * 1024;
/// What a feature packet's JSON may take so that, enveloped (base64 ×4/3 and
/// about half a kilobyte of fields), it always fits one wire message. Every
/// sender that packs a list splits or trims to this.
pub use crate::core::wire::MAX_FEATURE_PACKET_BYTES;

/// A message on the liveness channel is a heartbeat: a larger inbound one is
/// dropped and logged (the channel stays). Mirrored by Android.
pub const MAX_LIVENESS_ENVELOPE_BYTES: usize = 2048;
/// A heartbeat is not sent while this much is already queued on the liveness
/// channel: the next one supersedes it (every heartbeat carries `dozing`).
pub const LIVENESS_MAX_BUFFERED_BYTES: u64 = 8192;
/// Flow control on `events`: a send above the high-water mark waits in order
/// and resumes under the low-water mark. Nothing user-visible is dropped.
pub const EVENTS_HIGH_WATER: u64 = 256 * 1024;
pub const EVENTS_LOW_WATER: u64 = 64 * 1024;
/// What may wait for `events` to drain (messages, bytes); past it a send
/// fails with an error the caller reports.
pub const EVENTS_MAX_HELD_MESSAGES: usize = 1024;
pub const EVENTS_MAX_HELD_BYTES: usize = 8 * 1024 * 1024;

/// How long `packet`'s envelope is on the wire (with the longest ids a
/// binding has), for senders and tests to check against
/// [`MAX_WIRE_MESSAGE_BYTES`].
pub fn enveloped_len(packet: &NetworkPacket) -> Result<usize, String> {
    let binding = WebRtcWireBinding {
        sender_device_id: "d".repeat(64),
        peer_device_id: "p".repeat(64),
        session_id: u64::MAX,
        generation: u64::MAX,
    };
    WebRtcPacketBridge::encode(&binding, packet, i64::MAX)?
        .to_json()
        .map(|json| json.len())
}

/// Whether `packet` fits one data-channel message once enveloped.
pub fn fits_on_wire(packet: &NetworkPacket) -> bool {
    enveloped_len(packet).is_ok_and(|length| length <= MAX_WIRE_MESSAGE_BYTES)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WebRtcChannel {
    Control,
    Events,
    InputReliable,
    InputRealtime,
    FileControl,
    FileData,
    /// Reserved for a future explicitly authorised terminal feature. No
    /// packet bridge operation may currently select this channel.
    Terminal,
    /// Heartbeats only (probe, reply, doze report): small and reliable, so a
    /// feature burst on `events` can never queue a probe behind it.
    Liveness,
}

impl WebRtcChannel {
    pub const ALL: [Self; 8] = [
        Self::Control,
        Self::Events,
        Self::InputReliable,
        Self::InputRealtime,
        Self::FileControl,
        Self::FileData,
        Self::Terminal,
        Self::Liveness,
    ];

    /// Interactive channels outrank the bulk one. webrtcbin 1.28 records the
    /// priority (and sends it in the channel-open message) but its SCTP layer
    /// has no stream scheduler, so today this is a declaration; the real
    /// protection of glide, terminal echo and liveness from a file burst is
    /// the file window (4 MiB buffered, 8 MiB unacknowledged) and liveness
    /// having its own channel. A scheduler would make it effective.
    pub const fn priority(self) -> gst_webrtc::WebRTCPriorityType {
        use gst_webrtc::WebRTCPriorityType as P;
        match self {
            Self::Control | Self::Liveness | Self::InputRealtime | Self::InputReliable => P::High,
            Self::Events | Self::Terminal | Self::FileControl => P::Medium,
            Self::FileData => P::Low,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Control => "desklink-control-v1",
            Self::Events => "desklink-events-v1",
            Self::InputReliable => "desklink-input-reliable-v1",
            Self::InputRealtime => "desklink-input-realtime-v1",
            Self::FileControl => "desklink-file-control-v1",
            Self::FileData => "desklink-file-data-v2",
            Self::Terminal => "desklink-terminal-v1",
            Self::Liveness => "desklink-liveness-v1",
        }
    }

    /// The longest text message accepted on this channel.
    pub const fn max_inbound_bytes(self) -> usize {
        match self {
            Self::Liveness => MAX_LIVENESS_ENVELOPE_BYTES,
            _ => MAX_ENVELOPE_BYTES,
        }
    }

    /// The channels a link needs open before it can be feature-ready.
    pub const REQUIRED: [Self; 3] = [Self::Control, Self::Events, Self::Liveness];

    pub const fn ordered(self) -> bool {
        !matches!(self, Self::InputRealtime)
    }

    pub const fn max_retransmits(self) -> Option<u16> {
        if matches!(self, Self::InputRealtime) {
            Some(0)
        } else {
            None
        }
    }

    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "desklink-control-v1" => Ok(Self::Control),
            "desklink-events-v1" => Ok(Self::Events),
            "desklink-input-reliable-v1" => Ok(Self::InputReliable),
            "desklink-input-realtime-v1" => Ok(Self::InputRealtime),
            "desklink-file-control-v1" => Ok(Self::FileControl),
            "desklink-file-data-v2" => Ok(Self::FileData),
            "desklink-terminal-v1" => Ok(Self::Terminal),
            "desklink-liveness-v1" => Ok(Self::Liveness),
            _ => Err("Unknown DeskLink WebRTC data channel".to_string()),
        }
    }
}

pub use crate::core::wire::WebRtcWireBinding;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebRtcEnvelope {
    pub protocol_version: u32,
    pub message_id: String,
    pub device_id: String,
    pub session_id: u64,
    pub connection_generation: u64,
    pub channel: String,
    pub message_type: String,
    pub timestamp: i64,
    pub flags: u32,
    pub payload_length: usize,
    pub payload_base64: String,
}

impl WebRtcEnvelope {
    pub fn create(
        binding: &WebRtcWireBinding,
        channel: WebRtcChannel,
        message_type: impl Into<String>,
        payload: &[u8],
        timestamp: i64,
    ) -> Result<Self, String> {
        if payload.len() > MAX_PAYLOAD_BYTES {
            return Err("WebRTC envelope payload is too large".to_string());
        }
        Ok(Self {
            protocol_version: ENVELOPE_VERSION,
            message_id: Uuid::new_v4().to_string(),
            device_id: binding.sender_device_id.clone(),
            session_id: binding.session_id,
            connection_generation: binding.generation,
            channel: channel.label().to_string(),
            message_type: message_type.into(),
            timestamp,
            flags: 0,
            payload_length: payload.len(),
            payload_base64: BASE64.encode(payload),
        })
    }

    pub fn validate(&self, binding: &WebRtcWireBinding) -> Result<Vec<u8>, String> {
        if self.protocol_version != ENVELOPE_VERSION {
            return Err("Unsupported DeskLink WebRTC envelope version".to_string());
        }
        if self.device_id != binding.peer_device_id {
            return Err("WebRTC envelope device binding mismatch".to_string());
        }
        if self.session_id != binding.session_id || self.connection_generation != binding.generation
        {
            return Err("WebRTC envelope generation is stale".to_string());
        }
        if self.message_id.is_empty()
            || Uuid::parse_str(&self.message_id).is_err()
            || self.message_type.is_empty()
        {
            return Err("Malformed WebRTC envelope".to_string());
        }
        WebRtcChannel::parse(&self.channel)?;
        let bytes = BASE64
            .decode(&self.payload_base64)
            .map_err(|_| "Malformed WebRTC envelope payload".to_string())?;
        if bytes.len() != self.payload_length {
            return Err("WebRTC envelope payload length mismatch".to_string());
        }
        if bytes.len() > MAX_PAYLOAD_BYTES {
            return Err("WebRTC envelope payload is too large".to_string());
        }
        Ok(bytes)
    }

    pub fn to_json(&self) -> Result<Vec<u8>, String> {
        serde_json::to_vec(self).map_err(|error| error.to_string())
    }

    pub fn from_json(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_ENVELOPE_BYTES {
            return Err("WebRTC envelope is too large".to_string());
        }
        serde_json::from_slice(bytes).map_err(|error| error.to_string())
    }
}

pub struct WebRtcPacketBridge;

impl WebRtcPacketBridge {
    pub fn encode(
        binding: &WebRtcWireBinding,
        packet: &NetworkPacket,
        timestamp: i64,
    ) -> Result<WebRtcEnvelope, String> {
        Self::ensure_feature_packet(packet)?;
        let channel = Self::channel_for(packet);
        let payload = packet.serialize().map_err(|error| error.to_string())?;
        WebRtcEnvelope::create(
            binding,
            channel,
            NETWORK_PACKET_MESSAGE_TYPE,
            &payload,
            timestamp,
        )
    }

    pub fn decode(
        binding: &WebRtcWireBinding,
        envelope: &WebRtcEnvelope,
    ) -> Result<NetworkPacket, String> {
        if envelope.message_type != NETWORK_PACKET_MESSAGE_TYPE {
            return Err("Unsupported DeskLink WebRTC message type".to_string());
        }
        let payload = envelope.validate(binding)?;
        let packet = NetworkPacket::deserialize(&payload).map_err(|error| error.to_string())?;
        Self::ensure_feature_packet(&packet)?;
        let lenient_heartbeat = packet.packet_type == PACKET_TYPE_HEARTBEAT
            && envelope.channel == WebRtcChannel::Events.label();
        if envelope.channel != Self::channel_for(&packet).label() && !lenient_heartbeat {
            return Err("DeskLink packet arrived on the wrong WebRTC channel".to_string());
        }
        Ok(packet)
    }

    pub fn channel_for(packet: &NetworkPacket) -> WebRtcChannel {
        if packet.packet_type == PACKET_TYPE_HEARTBEAT {
            WebRtcChannel::Liveness
        } else if Self::is_replaceable_pointer_motion(packet) {
            WebRtcChannel::InputRealtime
        } else if packet.packet_type == PACKET_TYPE_MOUSEPAD_REQUEST {
            WebRtcChannel::InputReliable
        } else {
            WebRtcChannel::Events
        }
    }

    fn is_replaceable_pointer_motion(packet: &NetworkPacket) -> bool {
        // `motion`: what a sealed packet says of itself (docs/FULL-CONTROL.md).
        let has_motion = ["dx", "dy", "x", "y", "motion"]
            .iter()
            .any(|key| packet.body.contains_key(*key));
        if !has_motion {
            return false;
        }
        if packet.packet_type != PACKET_TYPE_MOUSEPAD_REQUEST {
            return false;
        }
        let discrete = [
            "singleclick",
            "doubleclick",
            "middleclick",
            "rightclick",
            "singlehold",
            "singlerelease",
            "scroll",
        ]
        .iter()
        .any(|key| packet.get_bool(key).unwrap_or(false));
        !discrete && packet.get_str("key").is_none() && packet.get_i64("specialKey").is_none()
    }

    fn ensure_feature_packet(packet: &NetworkPacket) -> Result<(), String> {
        if packet.payload_size.is_some() || packet.payload_transfer_info.is_some() {
            return Err("Payload packet must not use the WebRTC event bridge".to_string());
        }
        if matches!(
            packet.packet_type.as_str(),
            crate::device_links::packet::PACKET_TYPE_IDENTITY
                | PACKET_TYPE_PAIR
                | PACKET_TYPE_WEBRTC_SIGNAL_V1
        ) {
            return Err(
                "Handshake or signaling packet must not use the WebRTC event bridge".to_string(),
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every number of the connection contract that Android must share,
    /// pinned to the fixture both apps read (`testdata/connection_constants.json`,
    /// a copy of which Android's `ConnectionConstantsTest` reads).
    #[test]
    fn connection_constants_match_the_shared_fixture() {
        use crate::device_links::webrtc::coordinator as c;
        let f: serde_json::Value =
            serde_json::from_str(include_str!("../../../testdata/connection_constants.json"))
                .unwrap();
        let ms = |key: &str| f[key].as_u64().unwrap_or_else(|| panic!("{key}"));
        let ladder: Vec<u64> = (0..)
            .map_while(c::recovery_delay)
            .map(|delay| delay.as_millis() as u64)
            .collect();
        let expected: Vec<u64> = f["recoveryLadderMillis"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_u64().unwrap())
            .collect();
        assert_eq!(ladder, expected);
        assert_eq!(
            c::HEALTHY_AFTER.as_millis() as u64,
            ms("healthyAfterMillis")
        );
        assert_eq!(
            c::PEER_PROBE_AFTER.as_millis() as u64,
            ms("peerProbeAfterMillis")
        );
        assert_eq!(
            c::PEER_DEAD_AFTER.as_millis() as u64,
            ms("peerDeadAfterMillis")
        );
        assert_eq!(
            c::TRANSIENT_DISCONNECT_GRACE.as_millis() as u64,
            ms("transientDisconnectGraceMillis")
        );
        assert_eq!(
            crate::device_links::core::LINK_RACE_WINDOW.as_millis() as u64,
            ms("linkRaceWindowMillis")
        );
        assert_eq!(MAX_PAYLOAD_BYTES as u64, ms("maxPayloadBytes"));
        assert_eq!(MAX_ENVELOPE_BYTES as u64, ms("maxEnvelopeBytes"));
        assert_eq!(
            MAX_LIVENESS_ENVELOPE_BYTES as u64,
            ms("maxLivenessEnvelopeBytes")
        );
        assert_eq!(LIVENESS_MAX_BUFFERED_BYTES, ms("livenessMaxBufferedBytes"));
        assert_eq!(EVENTS_HIGH_WATER, ms("eventsHighWaterBytes"));
        assert_eq!(EVENTS_LOW_WATER, ms("eventsLowWaterBytes"));
        assert_eq!(
            crate::device_links::core::PENDING_FEATURE_MAX_AGE.as_millis() as u64,
            ms("pendingFeatureMaxAgeMillis")
        );
        assert_eq!(
            crate::device_links::core::PENDING_FEATURE_LIMIT as u64,
            f["pendingFeatureLimit"]["desktop"].as_u64().unwrap()
        );
        // Desk-only numbers (the phone answers LAN and data probes already).
        assert_eq!(
            c::DESK_PROBE_AFTER.as_millis() as u64,
            ms("deskProbeAfterMillis")
        );
        assert_eq!(c::QUIET_AFTER.as_millis() as u64, ms("quietAfterMillis"));
        assert_eq!(
            c::FAST_DEAD_AFTER.as_millis() as u64,
            ms("fastDeadAfterMillis")
        );
        assert_eq!(
            c::LAN_FIN_DEAD_AFTER.as_millis() as u64,
            ms("lanFinDeadAfterMillis")
        );
        assert_eq!(
            c::LEAVING_DEAD_AFTER.as_millis() as u64,
            ms("leavingDeadAfterMillis")
        );
        assert_eq!(
            c::PREFLIGHT_WAIT.as_millis() as u64,
            ms("preflightWaitMillis")
        );
        use crate::device_links::daemon as d;
        assert_eq!(
            d::LAN_ESCALATE_AFTER.as_millis() as u64,
            ms("lanEscalateAfterMillis")
        );
        assert_eq!(
            d::HEARTBEAT_IDLE_AWAKE.as_millis() as u64,
            ms("desktopHeartbeatIdleAwakeMillis")
        );
        assert_eq!(
            d::HEARTBEAT_IDLE.as_millis() as u64,
            ms("desktopHeartbeatIdleMillis")
        );
        assert_eq!(
            d::HEARTBEAT_DEAD.as_millis() as u64,
            ms("desktopHeartbeatDeadMillis")
        );
        assert_eq!(
            d::HEARTBEAT_DEAD_DOZING.as_millis() as u64,
            ms("desktopHeartbeatDeadDozingMillis")
        );
        // `desklink.heartbeat {leaving}`: the one optional state report both
        // apps agree on (`dozing`'s sibling); absent is not leaving.
        let mut bye = crate::device_links::packet::NetworkPacket::new(
            crate::device_links::packet::PACKET_TYPE_HEARTBEAT,
        );
        assert!(!c::reports_leaving_for_test(&bye));
        bye.set(f["heartbeatLeavingField"].as_str().unwrap(), true);
        assert!(c::reports_leaving_for_test(&bye));
        // The phone's reader gives up a little after the desk does, never before.
        assert!(ms("androidLanReaderIdleMillis") > ms("desktopHeartbeatDeadMillis"));
        assert_eq!(f["bundlePolicy"], "max-bundle");
        assert!(include_str!("peer_connection/mod.rs")
            .contains("\"bundle-policy\", gst_webrtc::WebRTCBundlePolicy::MaxBundle"));
        let required: Vec<&str> = WebRtcChannel::REQUIRED.iter().map(|c| c.label()).collect();
        assert_eq!(serde_json::json!(required), f["requiredChannels"]);
        let channels: Vec<serde_json::Value> = WebRtcChannel::ALL
            .iter()
            .map(|c| {
                serde_json::json!({"label": c.label(), "ordered": c.ordered(),
                    "maxRetransmits": c.max_retransmits()})
            })
            .collect();
        assert_eq!(serde_json::json!(channels), f["channels"]);
        let lane = transfer_manager::Tunables::default();
        assert_eq!(
            lane.lane_retry.as_millis() as u64,
            ms("laneRetryFirstMillis")
        );
        assert_eq!(
            file_lane::PENALTY_MAX.as_millis() as u64,
            ms("laneRetryMaxMillis")
        );
    }

    #[test]
    fn the_feature_budget_always_fits_one_wire_message() {
        // A packet whose JSON is the whole budget, of characters that need
        // no escaping, fits; one well over it does not.
        let mut packet = NetworkPacket::new("desklink.notes");
        let pad = MAX_FEATURE_PACKET_BYTES - packet.serialize().unwrap().len() - 16;
        packet.set("pad", "x".repeat(pad));
        assert!(packet.serialize().unwrap().len() <= MAX_FEATURE_PACKET_BYTES);
        assert!(fits_on_wire(&packet), "{:?}", enveloped_len(&packet));
        packet.set("pad", "x".repeat(MAX_FEATURE_PACKET_BYTES + 10_000));
        assert!(!fits_on_wire(&packet));
    }
    use crate::device_links::packet::PACKET_TYPE_CLIPBOARD;

    #[test]
    fn wire_binding_is_stable_for_one_attempt() {
        let binding = WebRtcWireBinding::from_attempt(
            "desktop",
            "phone",
            "01234567-89ab-cdef-0123-456789abcdef",
        )
        .unwrap();

        assert_eq!(binding.session_id, 0x0123456789abcde);
        assert_eq!(WebRtcChannel::Events.label(), "desklink-events-v1");
        assert_eq!(WebRtcChannel::Liveness.label(), "desklink-liveness-v1");
        assert_eq!(MAX_LIVENESS_ENVELOPE_BYTES, 2048);
        assert_eq!(LIVENESS_MAX_BUFFERED_BYTES, 8192);
        assert_eq!(
            (EVENTS_HIGH_WATER, EVENTS_LOW_WATER),
            (256 * 1024, 64 * 1024)
        );
    }

    /// Heartbeats ride the liveness channel and nothing else does; a
    /// heartbeat on `events` (a mixed build) is still understood.
    #[test]
    fn only_heartbeats_use_the_liveness_channel() {
        let local = WebRtcWireBinding::from_attempt(
            "desktop",
            "phone",
            "01234567-89ab-cdef-0123-456789abcdef",
        )
        .unwrap();
        let remote = WebRtcWireBinding::from_attempt(
            "phone",
            "desktop",
            "01234567-89ab-cdef-0123-456789abcdef",
        )
        .unwrap();
        let mut beat = NetworkPacket::new(PACKET_TYPE_HEARTBEAT);
        beat.set("reply", true);
        beat.set("dozing", true);
        assert_eq!(
            WebRtcPacketBridge::channel_for(&beat),
            WebRtcChannel::Liveness
        );
        let envelope = WebRtcPacketBridge::encode(&local, &beat, 1).unwrap();
        assert_eq!(envelope.channel, "desklink-liveness-v1");
        assert!(envelope.to_json().unwrap().len() <= MAX_LIVENESS_ENVELOPE_BYTES);
        assert!(WebRtcChannel::Liveness.ordered());
        assert_eq!(
            WebRtcChannel::Liveness.max_retransmits(),
            None,
            "fully reliable"
        );
        assert!(WebRtcChannel::ALL.contains(&WebRtcChannel::Liveness));
        assert_eq!(
            WebRtcChannel::parse("desklink-liveness-v1"),
            Ok(WebRtcChannel::Liveness)
        );
        assert_eq!(WebRtcChannel::Liveness.max_inbound_bytes(), 2048);
        assert_eq!(
            WebRtcChannel::Events.max_inbound_bytes(),
            MAX_ENVELOPE_BYTES
        );
        assert!(WebRtcChannel::REQUIRED.contains(&WebRtcChannel::Liveness));
        let decoded = WebRtcPacketBridge::decode(&remote, &envelope).unwrap();
        assert!(decoded.get_bool("dozing").unwrap());
        // On `events` (an older build): accepted.
        let mut on_events = envelope.clone();
        on_events.channel = WebRtcChannel::Events.label().to_string();
        assert!(WebRtcPacketBridge::decode(&remote, &on_events).is_ok());
        // Anything else on the liveness channel: refused.
        for other in [
            PACKET_TYPE_CLIPBOARD,
            "desklink.notification",
            "desklink.mpris",
        ] {
            let packet = NetworkPacket::new(other);
            let mut sneaky = WebRtcPacketBridge::encode(&local, &packet, 1).unwrap();
            sneaky.channel = WebRtcChannel::Liveness.label().to_string();
            assert!(
                WebRtcPacketBridge::decode(&remote, &sneaky).is_err(),
                "{other}"
            );
        }
    }

    #[test]
    fn packet_bridge_round_trips_an_event_packet() {
        let local = WebRtcWireBinding::from_attempt(
            "desktop",
            "phone",
            "01234567-89ab-cdef-0123-456789abcdef",
        )
        .unwrap();
        let remote = WebRtcWireBinding::from_attempt(
            "phone",
            "desktop",
            "01234567-89ab-cdef-0123-456789abcdef",
        )
        .unwrap();
        let mut packet = NetworkPacket::new(PACKET_TYPE_CLIPBOARD);
        packet.set("content", "DeskLink clipboard");

        let envelope = WebRtcPacketBridge::encode(&local, &packet, 1).unwrap();
        let decoded = WebRtcPacketBridge::decode(&remote, &envelope).unwrap();

        assert_eq!(decoded.packet_type, PACKET_TYPE_CLIPBOARD);
        assert_eq!(decoded.get_str("content"), Some("DeskLink clipboard"));
    }

    #[test]
    fn packet_bridge_rejects_bootstrap_packets() {
        let binding = WebRtcWireBinding::from_attempt(
            "desktop",
            "phone",
            "01234567-89ab-cdef-0123-456789abcdef",
        )
        .unwrap();
        let packet = NetworkPacket::new(PACKET_TYPE_PAIR);

        assert!(WebRtcPacketBridge::encode(&binding, &packet, 1).is_err());
    }

    #[test]
    fn envelope_rejects_a_non_uuid_message_id() {
        let binding = WebRtcWireBinding::from_attempt(
            "desktop",
            "phone",
            "01234567-89ab-cdef-0123-456789abcdef",
        )
        .unwrap();
        let mut packet = NetworkPacket::new(PACKET_TYPE_CLIPBOARD);
        packet.set("content", "DeskLink clipboard");
        let mut envelope = WebRtcPacketBridge::encode(&binding, &packet, 1).unwrap();
        envelope.message_id = "not-a-uuid".to_string();

        assert!(WebRtcPacketBridge::decode(&binding, &envelope).is_err());
    }
}

#[cfg(test)]
mod priority_tests {
    use super::WebRtcChannel;
    use gst_webrtc::glib::translate::IntoGlib;
    use gst_webrtc::WebRTCPriorityType as P;

    /// The bulk channel ranks below every interactive one.
    #[test]
    fn file_data_is_the_lowest_priority_and_liveness_the_highest() {
        for channel in WebRtcChannel::ALL {
            assert!(
                channel.priority().into_glib() >= WebRtcChannel::FileData.priority().into_glib(),
                "{channel:?}"
            );
        }
        assert_eq!(WebRtcChannel::Liveness.priority(), P::High);
        assert_eq!(WebRtcChannel::FileData.priority(), P::Low);
    }
}

#[cfg(test)]
mod sync_have_tests {
    use crate::core::packet::{NetworkPacket, PACKET_TYPE_SYNC_HAVE};
    use crate::core::sync::{FEATURES, MAX_REV_CHARS};

    /// A `desklink.sync.have` with every feature and 64-char revs still fits
    /// one enveloped data-channel message.
    #[test]
    fn a_full_sync_have_fits_the_wire() {
        let all: Vec<(&str, String)> = FEATURES
            .iter()
            .map(|f| (*f, "x".repeat(MAX_REV_CHARS)))
            .collect();
        let pairs: Vec<(&str, &str)> = all.iter().map(|(a, b)| (*a, b.as_str())).collect();
        let mut packet = NetworkPacket::new(PACKET_TYPE_SYNC_HAVE);
        packet.set("peerInstance", "i".repeat(64));
        packet.set(
            "have",
            serde_json::to_value(
                pairs
                    .iter()
                    .map(|(f, r)| (f.to_string(), r.to_string()))
                    .collect::<std::collections::BTreeMap<_, _>>(),
            )
            .unwrap(),
        );
        assert!(super::fits_on_wire(&packet));
    }
}

#[cfg(test)]
mod shared_envelope_tests {
    use super::*;

    const FIXTURE: &str = include_str!("../../../testdata/envelope.json");

    /// The wire frame is larger than [`crate::core::terminal_protocol::MAX_TERMINAL_CHUNK_BYTES`]: base64 and
    /// the envelope add roughly 37%. Nothing this module can encode may be
    /// refused by the transport for size, or the sender's pump would stop.
    #[test]
    fn every_frame_fits_the_envelope_limit() {
        let chunk = crate::core::terminal_protocol::TerminalChunk {
            kind: crate::core::terminal_protocol::ChunkKind::Output,
            terminal_id: "x".repeat(128),
            offset: u64::MAX,
            data: vec![0xff; crate::core::terminal_protocol::MAX_TERMINAL_CHUNK_BYTES],
        };
        let payload = chunk.encode().unwrap();
        assert!(payload.len() <= MAX_PAYLOAD_BYTES);
        let envelope = WebRtcEnvelope::create(
            &binding(),
            WebRtcChannel::Terminal,
            crate::core::terminal_protocol::TERMINAL_CHUNK_MESSAGE_TYPE,
            &payload,
            i64::MAX,
        )
        .unwrap();
        let text = envelope.to_json().unwrap().len();
        assert!(text < 24 * 1024, "a full frame is {text} bytes of text");
        assert!(text < 64 * 1024, "over GStreamer's default message size");
        assert!(text <= MAX_ENVELOPE_BYTES);
    }

    fn binding() -> WebRtcWireBinding {
        WebRtcWireBinding {
            sender_device_id: "desk".into(),
            peer_device_id: "phone-test-device".into(),
            session_id: 12,
            generation: 4,
        }
    }

    /// The phone's envelope (`protocol/testdata/desklink_v9/envelope.json`,
    /// the same bytes in both repos) is read, validated and written back
    /// field for field.
    #[test]
    fn the_phones_envelope_fixture_validates_and_round_trips() {
        let envelope: WebRtcEnvelope = serde_json::from_str(FIXTURE).unwrap();
        assert_eq!(envelope.validate(&binding()).unwrap(), b"hello");
        let again = serde_json::to_value(&envelope).unwrap();
        assert_eq!(
            again,
            serde_json::from_str::<serde_json::Value>(FIXTURE).unwrap()
        );
    }

    /// Whatever a peer sends in place of an envelope, parsing and validating
    /// it never panics, and only the fixture's own shape is accepted.
    #[test]
    fn mutated_envelopes_never_panic_and_never_validate_by_accident() {
        let original: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
        let mut state = 0x2545_F491_4F6C_DD1Du64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let junk = [
            serde_json::json!(null),
            serde_json::json!(-1),
            serde_json::json!(u64::MAX),
            serde_json::json!(""),
            serde_json::json!("not base64!!"),
            serde_json::json!([1, 2]),
            serde_json::json!({"a": 1}),
        ];
        let keys: Vec<String> = original.as_object().unwrap().keys().cloned().collect();
        for _ in 0..3000 {
            let mut value = original.clone();
            for _ in 0..(1 + next() % 3) {
                let key = &keys[(next() % keys.len() as u64) as usize];
                let object = value.as_object_mut().unwrap();
                match next() % 3 {
                    0 => {
                        object.remove(key);
                    }
                    _ => {
                        object.insert(
                            key.clone(),
                            junk[(next() % junk.len() as u64) as usize].clone(),
                        );
                    }
                }
            }
            if let Ok(envelope) = serde_json::from_value::<WebRtcEnvelope>(value.clone()) {
                if envelope.validate(&binding()).is_ok() {
                    // Only a mutation that left the meaning alone passes.
                    assert_eq!(
                        envelope.payload_length,
                        envelope.payload_base64.len() * 3 / 4 - padding(&envelope.payload_base64)
                    );
                }
            }
        }
    }

    fn padding(text: &str) -> usize {
        text.bytes().rev().take_while(|byte| *byte == b'=').count()
    }
}

#[cfg(test)]
mod chaos;
