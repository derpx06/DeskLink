//! Home when the phone cannot be reached (the board's "Offline"): what we
//! last saw, the name, and one card that says so with "Try again". The tiles
//! that cannot work stay out of the way, drawn dim and still.
//!
//! Sibling edges: `hero` (`phone_away`).

use super::*;

/// The away card: the mono "CAN'T REACH · LAST SEEN" line, the name in the
/// serif face, the card with the dashed device and the one filled button,
/// four dim places where the actions will be, and a line saying when they
/// come back. Colours are tokens only.
pub(super) fn card(daemon: &DaemonHandle, device: &DeviceView) -> gtk::Box {
    let root = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(18)
        .css_classes(["away"])
        .build();
    let seen = crate::window::last_seen_words(device)
        .map(|words| format!(" · {}", words.to_uppercase()))
        .unwrap_or_default();
    let kicker = gtk::Box::builder().spacing(8).build();
    kicker.append(&crate::window::ui_kit::status_dot(
        crate::window::ui_kit::Status::Idle,
    ));
    kicker.append(&text(&format!("CAN'T REACH{seen}"), &["dl-micro"]));
    root.append(&kicker);
    let name = crate::window::ui_kit::serif_title(&device.name, "dl-band-name");
    name.add_css_class("away-name");
    tidy_name(&name, &device.name);
    root.append(&name);

    let panel = gtk::Box::builder()
        .spacing(22)
        .css_classes(["away-card"])
        .build();
    // The device, drawn dashed in the accent's tint (decoration).
    let art = gtk::CenterBox::builder()
        .valign(gtk::Align::Center)
        .css_classes(["away-art"])
        .accessible_role(gtk::AccessibleRole::Presentation)
        .center_widget(&crate::window::ui_kit::device_art::device_art_away(
            &device.device_type,
            72,
        ))
        .build();
    art.set_widget_name("device-preview");
    panel.append(&art);
    let words = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(6)
        .hexpand(true)
        .valign(gtk::Align::Center)
        .build();
    words.append(&crate::window::ui_kit::serif_title(
        "Can't reach |this phone.",
        "away-title",
    ));
    words.append(&text(
        "Check both devices are on the same Wi-Fi and that DeskLink is open on the phone. We keep trying.",
        &["dl-secondary"],
    ));
    let retry = button(ButtonKind::Primary, "Try again", None);
    retry.set_widget_name("hero-reconnect");
    retry.set_halign(gtk::Align::Start);
    retry.set_margin_top(8);
    let (daemon, id, phone) = (daemon.clone(), device.id.clone(), device.name.clone());
    retry.connect_clicked(move |button| {
        daemon.send(DaemonCommand::Reconnect(id.clone()));
        daemon.send(DaemonCommand::Discover);
        toast_from(button, &format!("Looking for {phone}…"));
    });
    words.append(&retry);
    panel.append(&words);
    root.append(&panel);

    // Where the actions will be, dim: nothing here can be pressed.
    let places = gtk::Box::builder()
        .spacing(12)
        .homogeneous(true)
        .css_classes(["away-places"])
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    for _ in 0..4 {
        places.append(&gtk::Box::builder().css_classes(["away-place"]).build());
    }
    root.append(&places);
    root.append(&text(
        "Actions turn on again when the phone is back.",
        &["dl-secondary", "dl-caption"],
    ));
    root
}
