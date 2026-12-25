//! "Your devices" (`docs/ANY-TO-ANY.md` section 5): every paired device with its live connection, round trip and what
//! it lets this computer do, and the "Connect <A> and <B>" offer for two paired devices that may not know each other.
//!
//! This computer does not know whom its devices are paired with, so every pair of connected devices that take
//! introductions is offered once; a device that already knows the other refuses the introduction quietly.

use super::needs::{blocker, Feature, PhoneFacts, Reach};
use crate::device_links::device::DeviceView;
use crate::device_links::permissions::{Effective, Key};

/// One paired device as a row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DeviceLine {
    pub id: String,
    pub name: String,
    /// "Connected", "Connecting…" or "Not connected".
    pub state: String,
    /// The latency chip's text, when there is one.
    pub round_trip: Option<String>,
    /// What it allows now, in words ("Screen, Files").
    pub allowed: Vec<&'static str>,
    /// The first thing in the way (from `requirements::blocker`), if any.
    pub blocker: Option<String>,
}

/// Two paired, connected devices to offer to each other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Offer {
    pub a: (String, String),
    pub b: (String, String),
}

fn label(key: Key) -> &'static str {
    match key {
        Key::Screen => "Screen",
        Key::Control => "Control",
        Key::Notifications => "Notifications",
        Key::Clipboard => "Clipboard",
        Key::Files => "Files",
        Key::Terminals => "Terminals",
        Key::Glide => "Glide",
        Key::Unlock => "Unlock",
        Key::Photos => "Photos",
        Key::Contacts => "Contacts",
        Key::Calls => "Calls",
        Key::Media => "Media",
        Key::Dnd => "Do Not Disturb",
        Key::KeepAwake => "Keep awake",
    }
}

fn paired(devices: &[DeviceView]) -> impl Iterator<Item = &DeviceView> {
    devices.iter().filter(|device| device.trusted)
}

pub(crate) fn lines(devices: &[DeviceView]) -> Vec<DeviceLine> {
    paired(devices)
        .map(|device| {
            let facts = PhoneFacts::from_device(device);
            let blocker = blocker(
                Feature::Send(crate::device_links::packet::PACKET_TYPE_SHARE_REQUEST),
                &facts,
            );
            DeviceLine {
                id: device.id.clone(),
                name: device.name.clone(),
                state: match facts.reach {
                    Reach::Ready => "Connected",
                    Reach::Checking => "Checking connection…",
                    Reach::Connecting => "Connecting…",
                    Reach::Offline => "Not connected",
                }
                .to_string(),
                round_trip: crate::present::rtt_chip(device).map(|chip| chip.text),
                allowed: device
                    .permissions
                    .iter()
                    .filter(|row| row.effective == Effective::Enabled)
                    .map(|row| label(row.key))
                    .collect(),
                blocker: blocker.map(|need| need.title),
            }
        })
        .collect()
}

/// Every pair of connected devices that `takes` introductions, once, in a
/// stable order; `offered` pairs (already sent this session) are left out.
pub(crate) fn offers(
    devices: &[DeviceView],
    takes: &dyn Fn(&str) -> bool,
    offered: &[(String, String)],
) -> Vec<Offer> {
    let mut ready: Vec<&DeviceView> = paired(devices)
        .filter(|device| {
            device.status == crate::device_links::device::DeviceStatus::Paired
                && device.feature_transport_ready
                && takes(&device.id)
        })
        .collect();
    ready.sort_by(|x, y| x.id.cmp(&y.id));
    let mut out = Vec::new();
    for (at, a) in ready.iter().enumerate() {
        for b in &ready[at + 1..] {
            if !offered.contains(&(a.id.clone(), b.id.clone())) {
                out.push(Offer {
                    a: (a.id.clone(), a.name.clone()),
                    b: (b.id.clone(), b.name.clone()),
                });
            }
        }
    }
    out
}

impl DeviceLine {
    /// Its connection, and what is in the way or allowed.
    pub(crate) fn words(&self) -> String {
        let rest = match &self.blocker {
            Some(blocked) => blocked.clone(),
            None if self.allowed.is_empty() => "Nothing allowed yet".to_string(),
            None => self.allowed.join(", "),
        };
        format!("{} \u{b7} {rest}", self.state)
    }
}

impl Offer {
    pub(crate) fn title(&self) -> String {
        format!("Offer to connect {} and {}", self.a.1, self.b.1)
    }
}

pub(crate) const OFFER_LINE: &str =
    "Each asks its owner first. Nothing is shared until both agree.";

/// Whether the device takes an introduction to another.
pub(crate) fn takes(id: &str) -> bool {
    crate::device_links::features::peer_accepts(
        id,
        crate::device_links::packet::PACKET_TYPE_INTRODUCE,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_links::device::DeviceStatus;

    fn device(id: &str, name: &str, ready: bool) -> DeviceView {
        let info = crate::device_links::device_info::DeviceInfo {
            id: id.to_string(),
            name: name.to_string(),
            device_type: "phone".to_string(),
            protocol_version: 9,
            incoming_capabilities: Vec::new(),
            outgoing_capabilities: Vec::new(),
            caps: Vec::new(),
            instance_id: None,
            app_version: None,
        };
        let mut device = DeviceView::from_info(&info, String::new(), true);
        device.feature_transport_ready = ready;
        device.status = if ready {
            DeviceStatus::Paired
        } else {
            DeviceStatus::Unreachable
        };
        device
    }

    #[test]
    fn a_line_per_paired_device_says_state_and_what_is_allowed() {
        let mut ready = device("a", "Pixel", true);
        ready.rtt_ms = Some(12);
        ready.incoming_capabilities =
            vec![crate::device_links::packet::PACKET_TYPE_SHARE_REQUEST.to_string()];
        ready.permissions = vec![
            crate::device_links::permissions::PermissionRow {
                key: Key::Files,
                effective: Effective::Enabled,
            },
            crate::device_links::permissions::PermissionRow {
                key: Key::Control,
                effective: Effective::AskPeer(Key::Control),
            },
        ];
        let mut stranger = device("s", "Stranger", true);
        stranger.trusted = false;
        let lines = lines(&[ready, device("b", "Tablet", false), stranger]);
        assert_eq!(lines.len(), 2, "only paired devices");
        assert_eq!(lines[0].name, "Pixel");
        assert_eq!(lines[0].state, "Connected");
        assert_eq!(lines[0].allowed, ["Files"], "an ask is not allowed");
        assert!(lines[0]
            .round_trip
            .as_deref()
            .is_some_and(|t| t.contains("12")));
        assert!(lines[0].blocker.is_none());
        assert_eq!(lines[1].state, "Not connected");
        assert!(lines[1]
            .blocker
            .as_deref()
            .unwrap()
            .contains("Can't reach Tablet"));
    }

    #[test]
    fn two_connected_devices_that_take_introductions_are_offered_once() {
        let devices = [
            device("b", "Tablet", true),
            device("a", "Pixel", true),
            device("c", "Laptop", true),
            device("d", "Old phone", true),
            device("e", "Away", false),
        ];
        let takes = |id: &str| id != "d";
        let all = offers(&devices, &takes, &[]);
        let names: Vec<_> = all
            .iter()
            .map(|o| (o.a.1.as_str(), o.b.1.as_str()))
            .collect();
        assert_eq!(
            names,
            [
                ("Pixel", "Tablet"),
                ("Pixel", "Laptop"),
                ("Tablet", "Laptop")
            ],
            "not the one that takes none, not the one that is away"
        );
        let later = offers(&devices, &takes, &[("a".into(), "b".into())]);
        assert_eq!(later.len(), 2, "an offered pair is not offered again");
        assert!(
            offers(&devices[..1], &takes, &[]).is_empty(),
            "one device is no pair"
        );
    }
}
