//! Home's head (canvas): the status row (link, battery, search, more), the
//! serif name with its subtitle, and the "Phone screen" hero tile.
//!
//! Sibling edges: `tiles` (`desktop_sends`, `unavailable`).

use super::*;

/// The status line: "Connected · Wi-Fi" (the round trip follows, in place:
/// `hero-rtt`).
fn status_words(device: &DeviceView) -> String {
    let words = Presentation::of(&DeviceView {
        rtt_ms: None,
        ..device.clone()
    });
    match LinkState::of(device) {
        LinkState::Direct | LinkState::Relay => {
            let route = if words.detail.contains("internet") {
                "internet"
            } else {
                "Wi-Fi"
            };
            format!("Connected · {route}")
        }
        LinkState::Connecting => "Connecting".to_string(),
        LinkState::Checking => "Checking connection".to_string(),
        LinkState::Offline => "Offline".to_string(),
    }
}

/// Row one: the live dot and words on the left; the battery chip on the
/// right.
fn status_row(device: &DeviceView) -> gtk::Box {
    let row = gtk::Box::builder().spacing(8).build();
    let state = LinkState::of(device);
    let steady = Presentation::of(&DeviceView {
        rtt_ms: None,
        ..device.clone()
    });
    let left = gtk::Box::builder()
        .spacing(8)
        .valign(gtk::Align::Center)
        .hexpand(true)
        .halign(gtk::Align::Start)
        .css_classes(["home-status"])
        .build();
    left.append(&crate::window::ui_kit::status_dot(steady.status));
    let said = text(&status_words(device), &["home-status-words"]);
    left.append(&said);
    let rtt = text("", &["home-status-words"]);
    rtt.set_widget_name("hero-rtt");
    rtt.set_tooltip_text(Some("Round trip to the device"));
    rtt.set_visible(false);
    left.append(&rtt);
    // The status line's wording (`dynamic::status_line`) is the row's tooltip
    // and spoken description.
    {
        use super::dynamic::Reach;
        let reach = match state {
            LinkState::Direct | LinkState::Checking => Reach::Wifi,
            LinkState::Relay => Reach::Relay,
            LinkState::Connecting => Reach::Connecting,
            LinkState::Offline => Reach::Away,
        };
        let seen = crate::window::last_seen_words(device);
        let said = super::dynamic::status_line(
            reach,
            device.rtt_ms.map(i64::from),
            seen.as_deref()
                .map(|s| s.trim_start_matches("last seen ").trim()),
        );
        left.set_tooltip_text(Some(&said));
        left.update_property(&[gtk::accessible::Property::Description(&said)]);
    }
    row.append(&left);
    if let Some(battery) = device
        .battery_status
        .as_ref()
        .filter(|battery| battery.current_charge >= 0)
    {
        let live = device.feature_transport_ready;
        let chip = gtk::Box::builder()
            .spacing(6)
            .valign(gtk::Align::Center)
            .css_classes(["home-chip"])
            .build();
        chip.set_widget_name("home-battery");
        chip.append(
            &gtk::Image::builder()
                .icon_name("desklink-battery-full-symbolic")
                .accessible_role(gtk::AccessibleRole::Presentation)
                .build(),
        );
        let charging = battery.is_charging && live;
        let words = if charging {
            format!("{}% · Charging", battery.current_charge)
        } else {
            format!("{}%", battery.current_charge)
        };
        let battery_words = text(&words, &["home-chip-words"]);
        chip.append(&battery_words);
        if live {
            chip.set_tooltip_text(Some(&crate::present::battery_line(
                battery.current_charge,
                charging,
                battery
                    .charge_time_remaining
                    .map(|ms| ms.saturating_add(59_999) / 60_000),
            )));
        } else {
            chip.add_css_class("dl-stale");
            chip.set_tooltip_text(Some("The last battery level DeskLink heard"));
        }
        row.append(&chip);
    }
    row
}

/// How many of `device`'s files are on their way.
fn waiting(daemon: &DaemonHandle, device: &DeviceView) -> usize {
    crate::window::transfers::rows(daemon)
        .iter()
        .filter(|row| crate::window::transfers::row_belongs(row, &device.id))
        .count()
}

/// The head of Home: the status row, the name and the subtitle. When the
/// phone is away it is the away card instead.
pub(super) fn head(daemon: &DaemonHandle, device: &DeviceView) -> gtk::Box {
    if crate::present::phone_away(device) {
        return super::away::card(daemon, device);
    }
    let root = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(18)
        .build();
    root.append(&status_row(device));
    let block = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(6)
        .build();
    let name = crate::window::ui_kit::serif_title(
        &crate::present::title_words(&device.name),
        "home-title",
    );
    tidy_name(&name, &device.name);
    block.append(&name);
    block.append(&ellipsized(
        &crate::present::subtitle(device, waiting(daemon, device)),
        &["home-sub"],
    ));
    // One muted line when the phone runs a different DeskLink.
    if let Some(line) = crate::window::updates::skew_line(device) {
        block.append(&text(&line, &["dl-secondary", "dl-caption"]));
    }
    // What failed while connecting is still said.
    if let Some(error) = device.last_error.as_ref() {
        let (words, details) = crate::window::hero_error_words(error);
        let label = text(&words, &["dl-secondary", "error"]);
        label.set_wrap(true);
        block.append(&label);
        if let Some(details) = details {
            let expander = gtk::Expander::builder().label("Details").build();
            let raw = text(&details, &["caption", "text-dim"]);
            raw.set_wrap(true);
            raw.set_selectable(true);
            raw.set_xalign(0.0);
            expander.set_child(Some(&raw));
            block.append(&expander);
        }
    }
    root.append(&block);
    root
}

/// A rounded box of `class`, the building block of the little phone.
fn piece(class: &str) -> gtk::Box {
    gtk::Box::builder().css_classes([class]).build()
}

/// The little tilted phone on the hero (decoration), or a tablet lying
/// wide, with a third cell on its row, when the device is one.
fn phone_mock(tablet: bool) -> gtk::Box {
    let body = piece("home-mock");
    if tablet {
        // Small, at the top right: the words sit below it.
        body.add_css_class("tablet");
    }
    body.set_halign(gtk::Align::End);
    body.set_valign(gtk::Align::Start);
    body.set_accessible_role(gtk::AccessibleRole::Presentation);
    let screen = piece("home-mock-screen");
    screen.set_orientation(gtk::Orientation::Vertical);
    screen.set_hexpand(true);
    screen.set_vexpand(true);
    let bar = piece("home-mock-bar");
    bar.set_halign(gtk::Align::Start);
    screen.append(&bar);
    screen.append(&piece("home-mock-block"));
    let row = gtk::Box::builder()
        .spacing(4)
        .homogeneous(true)
        .css_classes(["home-mock-row"])
        .build();
    row.append(&piece("home-mock-cell"));
    row.append(&piece("home-mock-cell"));
    if tablet {
        row.append(&piece("home-mock-cell"));
    }
    screen.append(&row);
    body.append(&screen);
    body
}

/// A little laptop: the wide screen of [`phone_mock`] on its base.
fn laptop_mock() -> gtk::Box {
    let screen = phone_mock(true);
    screen.set_halign(gtk::Align::Fill);
    let laptop = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .halign(gtk::Align::End)
        .valign(gtk::Align::Start)
        .accessible_role(gtk::AccessibleRole::Presentation)
        .css_classes(["home-mock-laptop"])
        .build();
    laptop.append(&screen);
    laptop.append(&piece("home-mock-base"));
    laptop
}

/// Room `.home-mock` (home.css) takes on the tile: its width, padding, margin and tilt.
const PHONE_MOCK_WIDTH: i32 = 82;

/// The hero tile: "Phone screen", its line and an Open pill; a click shows
/// the phone's screen in a window.
pub(super) fn hero_tile(daemon: &DaemonHandle, device: &DeviceView) -> gtk::Button {
    let kind = device_type_label(&device.device_type);
    let overlay = gtk::Overlay::new();
    let words = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .valign(gtk::Align::End)
        .vexpand(true)
        .build();
    // The little phone is laid over the tile's right side: the words keep clear
    // of it and wrap. (A tablet's or a laptop's picture sits above the words.)
    let tablet = device.device_type.eq_ignore_ascii_case("tablet");
    let computer = crate::peer_words::is_computer(&device.device_type);
    if !tablet && !computer {
        words.set_margin_end(PHONE_MOCK_WIDTH);
    }
    words.append(
        &gtk::Label::builder()
            .label(format!("{kind} screen"))
            .xalign(0.0)
            .wrap(true)
            .css_classes(["home-hero-title"])
            .build(),
    );
    words.append(
        &gtk::Label::builder()
            .label("See it and control it")
            .xalign(0.0)
            .wrap(true)
            .css_classes(["home-hero-sub"])
            .build(),
    );
    let open = gtk::Box::builder()
        .spacing(6)
        .halign(gtk::Align::Start)
        .css_classes(["home-hero-open"])
        .build();
    open.append(&gtk::Label::new(Some("Open")));
    open.append(&gtk::Image::from_icon_name(
        "desklink-chevron-right-symbolic",
    ));
    words.append(&open);
    overlay.set_child(Some(&words));
    overlay.add_overlay(&if computer {
        laptop_mock()
    } else {
        phone_mock(tablet)
    });
    let button = gtk::Button::builder()
        .css_classes(["home-hero"])
        .child(&overlay)
        .tooltip_text(format!("See and control {} in a window here", device.name))
        .build();
    button.update_property(&[gtk::accessible::Property::Label(&format!("{kind} screen"))]);
    let phone = PhoneFacts::from_device(device);
    match blocker(Feature::Send(PACKET_TYPE_MOUSEPAD_REQUEST), &phone) {
        Some(need) => super::tiles::unavailable(&button, &need),
        None => {
            let (daemon, id) = (daemon.clone(), device.id.clone());
            button.connect_clicked(move |button| {
                if let Some(window) = button.root().and_downcast::<DesklinkWindow>() {
                    crate::remote_control::show_remote_control_dialog(
                        daemon.clone(),
                        id.clone(),
                        &window,
                    );
                }
            });
        }
    }
    button
}

/// The phone's name, at most two lines, then an ellipsis with the whole name
/// as its tooltip and its accessible label.
pub(super) fn tidy_name(label: &gtk::Label, name: &str) {
    label.set_wrap(true);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    label.set_lines(2);
    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    label.set_accessible_role(gtk::AccessibleRole::Heading);
    label.update_property(&[
        gtk::accessible::Property::Label(name),
        gtk::accessible::Property::Level(1),
    ]);
    crate::window::tooltip_when_cut(label);
}
