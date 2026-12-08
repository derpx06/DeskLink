//! "Your devices" (`docs/ANY-TO-ANY.md` section 5): every paired device with
//! its live connection, round trip and what it lets this computer do, and the
//! "Connect <A> and <B>" offer for two paired devices that may not know each
//! other. The model is plain data so it is tested without a display.
//!
//! This computer does not know whom its devices are paired with, so every
//! pair of connected devices that take introductions is offered once; a
//! device that already knows the other refuses the introduction quietly.

use super::*;
use crate::device_links::permissions::{Effective, Key};
use crate::window::requirements::{blocker, Feature, PhoneFacts, Reach};

/// One paired device as a row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct DeviceLine {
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
pub(super) struct Offer {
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

pub(super) fn lines(devices: &[DeviceView]) -> Vec<DeviceLine> {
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
                round_trip: crate::link_glyph::rtt_chip(device).map(|chip| chip.text),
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
pub(super) fn offers(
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

/// What the group shows without the round trip, to know when to redraw it.
pub(super) fn signature(daemon: &DaemonHandle) -> String {
    let devices = daemon.devices();
    let mut lines = lines(&devices);
    for line in &mut lines {
        line.round_trip = None;
    }
    let takes = |id: &str| {
        crate::device_links::features::peer_accepts(
            id,
            crate::device_links::packet::PACKET_TYPE_INTRODUCE,
        )
    };
    let offered = offered_now();
    format!("{lines:?}{:?}", offers(&devices, &takes, &offered))
}

thread_local! {
    /// Pairs offered since the window opened (ids sorted), so a click is
    /// not offered again at once.
    static OFFERED: std::cell::RefCell<Vec<((String, String), std::time::Instant)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// An offer nobody answered lapses on the other side after two minutes;
/// forget it here then, so the pair can be offered again.
fn offered_now() -> Vec<(String, String)> {
    OFFERED.with(|offered| {
        let mut offered = offered.borrow_mut();
        offered.retain(|(_, at)| at.elapsed() < std::time::Duration::from_secs(120));
        offered.iter().map(|(pair, _)| pair.clone()).collect()
    })
}

thread_local! {
    /// "Connect" buttons clicked a moment ago whose offer no error has answered yet.
    static PENDING: std::cell::RefCell<Vec<glib::WeakRef<gtk::Button>>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// An error came back: the offers sent just now are put back on their buttons to try again.
pub(in crate::window) fn offers_failed() {
    for button in PENDING.with(|pending| pending.take()) {
        if let Some(button) = button.upgrade() {
            button.set_label("Connect");
            button.set_sensitive(true);
        }
    }
}

/// The "Your devices" group, or `None` with nobody paired.
pub(super) fn group(daemon: &DaemonHandle) -> Option<adw::PreferencesGroup> {
    let devices = daemon.devices();
    let lines = lines(&devices);
    if lines.is_empty() {
        return None;
    }
    let group = groups::group("Your devices");
    group.set_description(Some(
        "Everything paired with this computer, and what each lets it do",
    ));
    for line in &lines {
        let allowed = if line.allowed.is_empty() {
            "Nothing allowed yet".to_string()
        } else {
            line.allowed.join(", ")
        };
        let subtitle = match &line.blocker {
            Some(blocked) => format!("{} \u{b7} {blocked}", line.state),
            None => format!("{} \u{b7} {allowed}", line.state),
        };
        let row = adw::ActionRow::builder()
            .title(esc(&line.name))
            .subtitle(esc(subtitle))
            .build();
        if let Some(text) = &line.round_trip {
            let chip = gtk::Label::new(Some(text));
            chip.add_css_class("dim-label");
            chip.set_valign(gtk::Align::Center);
            row.add_suffix(&chip);
        }
        group.add(&row);
    }
    let offered = offered_now();
    for offer in offers(
        &devices,
        &|id| {
            crate::device_links::features::peer_accepts(
                id,
                crate::device_links::packet::PACKET_TYPE_INTRODUCE,
            )
        },
        &offered,
    ) {
        let row = adw::ActionRow::builder()
            .title(esc(format!("Offer to connect {} and {}", offer.a.1, offer.b.1)))
            .subtitle("This computer cannot tell whether they already know each other; one that does ignores it. Each asks its owner first; nothing is shared until they agree.")
            .build();
        let button = gtk::Button::with_label("Connect");
        button.set_valign(gtk::Align::Center);
        let (a, b) = (offer.a.0.clone(), offer.b.0.clone());
        let daemon = daemon.clone();
        button.connect_clicked(move |button| {
            daemon.send(DaemonCommand::Introduce(a.clone(), b.clone()));
            // "Offered" only once no error answered it; an error puts the button back.
            button.set_label("Offering\u{2026}");
            button.set_sensitive(false);
            let pair = (a.clone(), b.clone());
            let weak = button.downgrade();
            PENDING.with(|pending| pending.borrow_mut().push(weak.clone()));
            glib::timeout_add_local_once(std::time::Duration::from_secs(4), move || {
                let Some(button) = weak.upgrade() else { return };
                let still_pending = PENDING.with(|pending| {
                    let mut pending = pending.borrow_mut();
                    let before = pending.len();
                    pending.retain(|other| other != &weak);
                    pending.len() != before
                });
                if still_pending {
                    OFFERED.with(|offered| {
                        offered.borrow_mut().push((pair, std::time::Instant::now()))
                    });
                    button.set_label("Offered");
                }
            });
        });
        row.add_suffix(&button);
        group.add(&row);
    }
    Some(group)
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
