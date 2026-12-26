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
    let kicker_words = ellipsized(&format!("CAN'T REACH{seen}"), &["dl-micro"]);
    // The whole row: at its natural width the letter-spaced line is cut.
    kicker_words.set_hexpand(true);
    kicker_words.set_xalign(0.0);
    kicker.append(&kicker_words);
    root.append(&kicker);
    let name = crate::window::ui_kit::serif_title(&device.name, "dl-band-name");
    name.add_css_class("away-name");
    tidy_name(&name, &device.name);
    root.append(&name);

    let noun = crate::peer_words::peer_noun(&device.device_type);
    let panel = gtk::Box::builder()
        .spacing(22)
        .css_classes(["away-card"])
        .build();
    // The picture goes over the words when the window is compact.
    panel.set_widget_name("responsive");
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
        &format!("Can't reach |this {noun}."),
        "away-title",
    ));
    let advice = text(
        &format!("Check both devices are on the same Wi-Fi and that DeskLink is open on the {noun}. We keep trying."),
        &["dl-secondary"],
    );
    // Wraps: one long line would set the page's least width.
    advice.set_wrap(true);
    advice.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    advice.set_xalign(0.0);
    words.append(&advice);
    let retry = button(ButtonKind::Primary, "Try again", None);
    retry.set_widget_name("hero-reconnect");
    let (daemon_for_retry, id, phone) = (daemon.clone(), device.id.clone(), device.name.clone());
    retry.connect_clicked(move |button| {
        daemon_for_retry.send(DaemonCommand::Reconnect(id.clone()));
        daemon_for_retry.send(DaemonCommand::Discover);
        toast_from(button, &format!("Looking for {phone}…"));
    });
    let by_address = button(ButtonKind::Tonal, "Add by address", None);
    by_address.set_widget_name("add-address");
    // (a flow: the second button goes under the first on a narrow card)
    let buttons = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .column_spacing(8)
        .row_spacing(8)
        .homogeneous(false)
        .halign(gtk::Align::Start)
        .margin_top(8)
        .build();
    buttons.append(&retry);
    buttons.append(&by_address);
    words.append(&buttons);
    let entry = address_row(daemon, &device.id);
    entry.set_visible(false);
    let shown = entry.downgrade();
    by_address.connect_clicked(move |_| {
        if let Some(row) = shown.upgrade() {
            row.set_visible(!row.is_visible());
            if row.is_visible() {
                if let Some(field) = named_widgets(row.upcast_ref(), "address-entry").first() {
                    field.grab_focus();
                }
            }
        }
    });
    words.append(&entry);
    panel.append(&words);
    root.append(&panel);

    // Where the actions will be, dim: nothing here can be pressed.
    // They wrap where the window is narrow or the text is large.
    let places = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .min_children_per_line(2)
        .max_children_per_line(4)
        .column_spacing(12)
        .row_spacing(12)
        .homogeneous(true)
        .can_focus(false)
        .can_target(false)
        .css_classes(["away-places"])
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    for (icon, name) in [
        ("desklink-content-paste-symbolic", "Clipboard"),
        ("desklink-photo-camera-symbolic", "Photo"),
        ("desklink-ring-volume-symbolic", "Ring"),
        ("desklink-lock-symbolic", "Lock"),
    ] {
        let place = gtk::Box::builder().css_classes(["away-place"]).build();
        let inner = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .valign(gtk::Align::Center)
            .hexpand(true)
            .build();
        inner.append(&gtk::Image::from_icon_name(icon));
        inner.append(
            &gtk::Label::builder()
                .label(name)
                .css_classes(["dl-caption"])
                .build(),
        );
        place.append(&inner);
        places.insert(&place, -1);
    }
    root.append(&places);
    let back = text(
        &format!("Actions turn on again when the {noun} is back."),
        &["dl-secondary", "dl-caption"],
    );
    back.set_wrap(true);
    back.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    back.set_xalign(0.0);
    root.append(&back);
    root
}

/// The typed-address path: one field and Connect, an error line under it
/// (never a toast) and, once sent, a line saying what is being tried. The
/// address is only a candidate for the daemon until the phone proves itself.
pub(super) fn address_row(daemon: &DaemonHandle, device_id: &str) -> gtk::Box {
    let column = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .margin_top(8)
        .build();
    column.set_widget_name("address-row");
    let field = gtk::Entry::builder()
        .placeholder_text("192.168.1.20 or phone.local")
        .hexpand(true)
        .width_chars(8)
        .build();
    field.set_widget_name("address-entry");
    field.update_property(&[gtk::accessible::Property::Label(
        "The device's address, with a port if it has one",
    )]);
    let connect = button(ButtonKind::Tonal, "Connect", None);
    connect.set_widget_name("address-connect");
    let line = gtk::Box::builder().spacing(8).build();
    line.append(&field);
    line.append(&connect);
    let note = gtk::Label::builder()
        .xalign(0.0)
        .wrap(true)
        .visible(false)
        .css_classes(["dl-field-error"])
        .accessible_role(gtk::AccessibleRole::Alert)
        .build();
    note.set_widget_name("address-note");
    column.append(&line);
    column.append(&note);
    let (daemon, id) = (daemon.clone(), device_id.to_string());
    let submit = {
        let (field, note) = (field.downgrade(), note.downgrade());
        move || {
            let (Some(field), Some(note)) = (field.upgrade(), note.upgrade()) else {
                return;
            };
            let typed = field.text().to_string();
            match crate::device_links::daemon::typed_address::parse(&typed) {
                Err(why) => {
                    note.set_label(why);
                    note.remove_css_class("dl-secondary");
                    note.add_css_class("dl-field-error");
                    note.set_visible(true);
                    field.grab_focus();
                }
                Ok(target) => {
                    daemon.send(DaemonCommand::DialAddress(id.clone(), target));
                    note.set_label(&format!(
                        "Trying {}. This page changes by itself when the device answers.",
                        typed.trim()
                    ));
                    note.remove_css_class("dl-field-error");
                    note.add_css_class("dl-secondary");
                    note.set_visible(true);
                }
            }
        }
    };
    let again = submit.clone();
    connect.connect_clicked(move |_| submit());
    field.connect_activate(move |_| again());
    column
}
