use serde_json::Value;

use super::features::FeatureRegistry;
use super::packet::{
    NetworkPacket, PACKET_TYPE_IDENTITY, PACKET_TYPE_WEBRTC_SIGNAL_V1, PROTOCOL_VERSION,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub device_type: String,
    pub protocol_version: i64,
    pub incoming_capabilities: Vec<String>,
    pub outgoing_capabilities: Vec<String>,
    /// Neutral capabilities (`super::caps`), sorted; empty from an older
    /// build, whose [`DeviceInfo::effective_caps`] come from its lists.
    pub caps: Vec<String>,
    /// Random per process start ("restart epoch"). A peer presenting a
    /// different one has restarted, so any WebRTC peer of its previous process
    /// is dead and must be dropped at once rather than after the 15 s silence
    /// budget. Optional on the wire: older builds omit it.
    pub instance_id: Option<String>,
    /// The product version the peer says it runs (J15): shown, never trusted.
    pub app_version: Option<String>,
}

/// This process's restart epoch; see [`DeviceInfo::instance_id`].
pub fn process_instance_id() -> &'static str {
    static INSTANCE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    INSTANCE.get_or_init(|| uuid::Uuid::new_v4().simple().to_string())
}

/// This desk's capability lists, sorted and de-duplicated, with the WebRTC
/// signaling type every identity carries. They are fixed for the life of the
/// process, and built once: an identity is read for every inbound packet and
/// every beacon, and sorting ~100 strings twice each time was waste a noisy
/// LAN host could multiply.
fn local_capabilities() -> &'static (Vec<String>, Vec<String>) {
    static CAPABILITIES: std::sync::OnceLock<(Vec<String>, Vec<String>)> =
        std::sync::OnceLock::new();
    CAPABILITIES.get_or_init(|| {
        let registry = FeatureRegistry::desktop();
        let mut incoming_capabilities = registry.incoming_capabilities().to_vec();
        let mut outgoing_capabilities = registry.outgoing_capabilities().to_vec();
        // WebRTC signaling is bootstrap transport metadata, not a feature
        // handler.  It must be present in every DeskLink v9 identity so a
        // peer can negotiate a fresh data-channel session after re-pairing or
        // a bootstrap socket replacement.
        incoming_capabilities.push(PACKET_TYPE_WEBRTC_SIGNAL_V1.to_string());
        outgoing_capabilities.push(PACKET_TYPE_WEBRTC_SIGNAL_V1.to_string());
        incoming_capabilities.sort();
        incoming_capabilities.dedup();
        outgoing_capabilities.sort();
        outgoing_capabilities.dedup();
        (incoming_capabilities, outgoing_capabilities)
    })
}

impl DeviceInfo {
    pub fn local(id: String, name: String) -> Self {
        let (incoming_capabilities, outgoing_capabilities) = local_capabilities().clone();
        Self {
            id,
            name,
            device_type: local_device_type().to_string(),
            protocol_version: PROTOCOL_VERSION,
            incoming_capabilities,
            outgoing_capabilities,
            caps: super::caps::local(),
            instance_id: Some(process_instance_id().to_string()),
            app_version: Some(crate::config::VERSION.to_string()),
        }
    }

    pub fn to_identity_packet(&self, tcp_port: u16) -> NetworkPacket {
        let mut packet = NetworkPacket::new(PACKET_TYPE_IDENTITY);
        packet.set("deviceId", self.id.clone());
        packet.set("deviceName", self.name.clone());
        packet.set("deviceType", self.device_type.clone());
        packet.set("protocolVersion", self.protocol_version);
        packet.set("incomingCapabilities", self.incoming_capabilities.clone());
        packet.set("outgoingCapabilities", self.outgoing_capabilities.clone());
        if !self.caps.is_empty() {
            packet.set("caps", self.caps.clone());
        }
        packet.set("tcpPort", i64::from(tcp_port));
        if let Some(instance_id) = &self.instance_id {
            packet.set("instanceId", instance_id.clone());
        }
        if let Some(version) = &self.app_version {
            packet.set("appVersion", version.clone());
        }
        packet
    }

    pub fn from_identity_packet(packet: &NetworkPacket) -> Option<Self> {
        if packet.packet_type != PACKET_TYPE_IDENTITY {
            return None;
        }
        let id = packet.get_str("deviceId")?.to_string();
        let name = filter_name(packet.get_str("deviceName")?);
        if !is_valid_device_id(&id) || name.is_empty() {
            return None;
        }
        Some(Self {
            id,
            name,
            device_type: packet
                .get_str("deviceType")
                .filter(|kind| kind.len() <= 32)
                .unwrap_or("unknown")
                .to_string(),
            protocol_version: packet.get_i64("protocolVersion").unwrap_or(-1),
            incoming_capabilities: bounded_capabilities(packet.body.get("incomingCapabilities")),
            outgoing_capabilities: bounded_capabilities(packet.body.get("outgoingCapabilities")),
            caps: {
                let mut caps = string_array(packet.body.get("caps"));
                caps.retain(|cap| cap.len() <= 48);
                caps.truncate(64);
                caps.sort();
                caps.dedup();
                caps
            },
            instance_id: packet
                .get_str("instanceId")
                .filter(|id| !id.is_empty() && id.len() <= 64)
                .map(str::to_string),
            app_version: packet
                .get_str("appVersion")
                .filter(|version| !version.is_empty() && version.len() <= 32)
                .map(str::to_string),
        })
    }
}

/// "laptop" or "desktop" for this machine, so the phone shows the right
/// icon. Read from the firmware's SMBIOS chassis type, the same source
/// `hostnamectl` uses; anything unreadable counts as a desktop.
fn local_device_type() -> &'static str {
    // Firmware data: read once, not from sysfs on every identity.
    static TYPE: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();
    TYPE.get_or_init(|| {
        let chassis = std::fs::read_to_string("/sys/class/dmi/id/chassis_type").unwrap_or_default();
        device_type_for_chassis(chassis.trim().parse().unwrap_or(0))
    })
}

/// SMBIOS chassis types: 8 portable, 9 laptop, 10 notebook, 11 hand held,
/// 14 sub notebook, 30 tablet, 31 convertible, 32 detachable.
fn device_type_for_chassis(chassis: u32) -> &'static str {
    match chassis {
        8 | 9 | 10 | 11 | 14 | 30 | 31 | 32 => "laptop",
        _ => "desktop",
    }
}

fn string_array(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn filter_name(input: &str) -> String {
    input
        .chars()
        .filter(|c| !"\"',;:.!?()[]<>".contains(*c))
        .take(32)
        .collect()
}

fn is_valid_device_id(id: &str) -> bool {
    (32..=38).contains(&id.len())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// A peer's capability list as it announced it, but no more than a real peer has (a packet type name is short and there
/// are a few dozen): a hostile identity packet must not make every device record carry thousands of long strings.
fn bounded_capabilities(value: Option<&serde_json::Value>) -> Vec<String> {
    let mut list = string_array(value);
    list.retain(|capability| capability.len() <= 96);
    list.truncate(256);
    list
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_app_version_travels_in_the_identity_and_is_optional() {
        let info =
            super::DeviceInfo::local("abcdefgh_1234_abcdefgh_1234_abcd".into(), "Desk".into());
        let packet = info.to_identity_packet(1716);
        assert_eq!(packet.get_str("appVersion"), Some(crate::config::VERSION));
        let back = super::DeviceInfo::from_identity_packet(&packet).unwrap();
        assert_eq!(back.app_version.as_deref(), Some(crate::config::VERSION));
        let mut old = packet.clone();
        old.body.remove("appVersion");
        assert_eq!(
            super::DeviceInfo::from_identity_packet(&old)
                .unwrap()
                .app_version,
            None
        );
    }

    /// A hostile identity packet cannot make a device record carry thousands of long strings.
    #[test]
    fn an_identity_packets_lists_and_type_are_bounded() {
        let info =
            super::DeviceInfo::local("abcdefgh_1234_abcdefgh_1234_abcd".into(), "Desk".into());
        let mut packet = info.to_identity_packet(1716);
        let many: Vec<serde_json::Value> = (0..5000)
            .map(|n| serde_json::Value::from(format!("desklink.type.{n}")))
            .chain([serde_json::Value::from("x".repeat(500))])
            .collect();
        packet
            .body
            .insert("incomingCapabilities".into(), many.clone().into());
        packet
            .body
            .insert("outgoingCapabilities".into(), many.into());
        packet
            .body
            .insert("deviceType".into(), "y".repeat(200).into());
        let back = super::DeviceInfo::from_identity_packet(&packet).unwrap();
        assert_eq!(back.incoming_capabilities.len(), 256);
        assert_eq!(back.outgoing_capabilities.len(), 256);
        assert!(back.incoming_capabilities.iter().all(|c| c.len() <= 96));
        assert_eq!(back.device_type, "unknown");
    }

    #[test]
    fn laptops_and_convertibles_report_as_laptops() {
        for chassis in [8, 9, 10, 14, 31, 32] {
            assert_eq!(super::device_type_for_chassis(chassis), "laptop");
        }
        for chassis in [0, 3, 4, 7, 13, 35] {
            assert_eq!(super::device_type_for_chassis(chassis), "desktop");
        }
    }

    use crate::device_links::packet::PACKET_TYPE_PING;

    use super::*;

    #[test]
    fn parses_valid_identity_packets() {
        let local = DeviceInfo::local("0123456789abcdef0123456789abcdef".into(), "DeskLink".into());
        let packet = local.to_identity_packet(1716);
        let parsed = DeviceInfo::from_identity_packet(&packet).unwrap();

        assert_eq!(parsed.id, local.id);
        assert_eq!(parsed.name, "DeskLink");
        assert_eq!(parsed.protocol_version, 9);
        // The restart epoch survives the round trip and is this process's.
        assert_eq!(parsed.instance_id.as_deref(), Some(process_instance_id()));
        assert!(parsed
            .incoming_capabilities
            .contains(&"desklink.ping".into()));
    }

    #[test]
    fn local_identity_advertises_only_registered_capabilities() {
        let local = DeviceInfo::local("0123456789abcdef0123456789abcdef".into(), "DeskLink".into());

        assert!(local
            .incoming_capabilities
            .contains(&PACKET_TYPE_PING.to_string()));
        assert!(local
            .incoming_capabilities
            .contains(&"desklink.clipboard".to_string()));
        assert!(local
            .incoming_capabilities
            .contains(&"desklink.notification".to_string()));
        assert!(local
            .outgoing_capabilities
            .contains(&"desklink.findmyphone.request".to_string()));
        assert!(local
            .outgoing_capabilities
            .contains(&"desklink.lock.request".to_string()));
        assert!(local
            .outgoing_capabilities
            .contains(&"desklink.mousepad.request".to_string()));

        // Remote input is handled only under a portal-approved control lease.
        // Media control runs both ways.
        assert!(local
            .incoming_capabilities
            .contains(&"desklink.mousepad.request".to_string()));
        assert!(local
            .outgoing_capabilities
            .contains(&"desklink.mpris.request".to_string()));
    }

    #[test]
    fn local_identity_always_advertises_webrtc_bootstrap_signaling() {
        let local = DeviceInfo::local("0123456789abcdef0123456789abcdef".into(), "DeskLink".into());

        assert!(local
            .incoming_capabilities
            .contains(&"desklink.webrtc.signal.v1".to_string()));
        assert!(local
            .outgoing_capabilities
            .contains(&"desklink.webrtc.signal.v1".to_string()));
    }

    #[test]
    fn rejects_invalid_identity_packets() {
        let mut packet = NetworkPacket::new(PACKET_TYPE_IDENTITY);
        packet.set("deviceId", "not valid");
        packet.set("deviceName", "Phone");

        assert!(DeviceInfo::from_identity_packet(&packet).is_none());
    }

    /// The identity is read for every packet and beacon: its capability lists
    /// are built once (same allocation, sorted, signaling included) and a
    /// second identity is the same as the first.
    #[test]
    fn the_local_identity_is_cheap_and_stable() {
        let first = DeviceInfo::local("id-1".into(), "Desk".into());
        let second = DeviceInfo::local("id-1".into(), "Desk".into());
        assert_eq!(first, second);
        assert!(std::ptr::eq(local_capabilities(), local_capabilities()));
        let mut sorted = first.incoming_capabilities.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(first.incoming_capabilities, sorted);
        assert!(first
            .outgoing_capabilities
            .iter()
            .any(|kind| kind == PACKET_TYPE_WEBRTC_SIGNAL_V1));
        assert_eq!(local_device_type(), local_device_type());
    }
}
