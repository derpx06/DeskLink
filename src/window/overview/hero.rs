//! Home's hero: the phone's name, state, battery and the words under it.
//!
//! Sibling edges: `tiles` (`desktop_sends`, `unavailable`).

use super::*;

/// Whether the phone cannot be reached now: it is away, or the reconnect
/// ladder gave up ("Can't reach … · Try again") while it still reads as
/// paired. Home then says so once, in the hero, and leaves out what cannot
/// work (the tiles, Send, Reply, the setup steps, the feature list); a phone
/// still connecting is not away.
pub(super) fn phone_away(device: &DeviceView) -> bool {
    device.status == DeviceStatus::Unreachable
        || device
            .last_error
            .as_deref()
            .is_some_and(crate::device_links::webrtc::coordinator::is_unavailable)
}

/// The device card: the animated preview of the phone (or tablet), its name,
/// how it is connected, its battery and the two things most people came to
/// do (send files, send the clipboard; not while it is away), and, when the
/// phone plays music, the now-playing panel inside it (to the right on a
/// wide window, under the words otherwise). When the music controls are off
/// on the phone, one line says so, with the ask.
pub(super) fn hero(daemon: &DaemonHandle, device: &DeviceView, wide: bool, width: i32) -> gtk::Box {
    let away = device.status == DeviceStatus::Unreachable;
    // The pill and its detail. The round trip changes every reading and is
    // set in place (`show_round_trip`), so it is not part of the detail.
    let steady = DeviceView {
        rtt_ms: None,
        ..device.clone()
    };
    let words = Presentation::of(&steady);
    let panel = now_playing_panel(daemon, device, !wide);
    let root = gtk::Box::builder()
        .spacing(22)
        .orientation(if wide {
            gtk::Orientation::Horizontal
        } else {
            gtk::Orientation::Vertical
        })
        .css_classes(["dl-device-card"])
        .build();
    root.set_widget_name("device-layout");
    // Left, the preview; right, everything about the phone and, last, what
    // it plays (nothing when it plays nothing: no gap).
    // The drawing follows the hero's width (`dynamic`): bigger as the window
    // grows, and under 340 px a small chip with the charge and the link.
    let mode = super::dynamic::hero_mode(width, crate::window::refresh::large_text());
    let art = preview::preview(
        device,
        panel.is_some() && device.media_status.as_ref().is_some_and(|m| m.is_playing),
        super::dynamic::drawing_scale(0),
        super::dynamic::screen_cards(
            crate::device_links::config::app_settings().shows_notifications(&device.id),
            device.feature_transport_ready,
            &device
                .notifications
                .iter()
                .map(|n| {
                    (
                        n.app_name.clone(),
                        if n.title.is_empty() {
                            n.text.clone()
                        } else {
                            n.title.clone()
                        },
                    )
                })
                .collect::<Vec<_>>(),
        ),
    );
    art.set_widget_name("device-preview");
    art.set_halign(gtk::Align::End);
    art.set_visible(wide && width >= 1000);
    if mode == super::dynamic::HeroMode::Chip {
        let charge = device
            .battery_status
            .as_ref()
            .filter(|b| b.current_charge >= 0)
            .map_or(String::new(), |b| format!("{}%", b.current_charge));
        let chip = text(&charge, &["home-clip-chip", "dl-mono"]);
        chip.set_halign(gtk::Align::Start);
        root.append(&chip);
    }
    let identity = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(14)
        .hexpand(true)
        .valign(gtk::Align::Center)
        .build();
    let info = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .build();
    let name = gtk::Label::builder()
        .label(name_markup(&device.name))
        .use_markup(true)
        .xalign(0.0)
        .css_classes(["dl-band-name"])
        .build();
    info.append(&name);
    let pill = crate::window::ui_kit::status_pill(words.status, words.word);
    // The line above the grid already says "Connecting to ..., setting up a
    // secure connection" (`reconnecting_row`): not a third time here.
    let reconnecting = device.status == DeviceStatus::Paired
        && !device.feature_transport_ready
        && !phone_away(device);
    let detail = gtk::Label::builder()
        .label(&words.detail)
        .xalign(0.0)
        .wrap(true)
        .valign(gtk::Align::Center)
        .css_classes(["dl-secondary"])
        .visible(!words.detail.is_empty() && !reconnecting)
        .build();
    // Away, the line takes the room beside the pill; connected, it stays its
    // own width, with the round trip right after it.
    detail.set_hexpand(phone_away(device));
    let line = gtk::Box::builder().spacing(8).build();
    line.append(&pill);
    line.append(&detail);
    info.append(&line);
    identity.set_widget_name("device-identity");
    tidy_name(&name, &device.name);
    // Three equal buttons across the hero.
    let actions = wrap_row(if width >= 560 { 3 } else { 1 }, 3);
    actions.set_halign(gtk::Align::Fill);
    actions.set_hexpand(true);
    actions.set_homogeneous(true);
    actions.set_column_spacing(12);
    actions.set_row_spacing(12);
    // The status line's wording (`dynamic::status_line`) is the pill row's
    // tooltip and spoken description.
    {
        use super::dynamic::Reach;
        let reach = match LinkState::of(device) {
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
        line.set_tooltip_text(Some(&said));
        line.update_property(&[gtk::accessible::Property::Description(&said)]);
    }
    let (band_line, info) = (line, &info);
    // One muted line when the phone runs a different DeskLink (informational).
    if let Some(line) = crate::window::updates::skew_line(device) {
        info.append(&text(&line, &["dl-secondary", "dl-caption"]));
    }
    let rtt = text("", &["dl-mono", "dl-caption"]);
    rtt.set_widget_name("hero-rtt");
    rtt.set_tooltip_text(Some("Round trip to the phone"));
    rtt.set_valign(gtk::Align::Center);
    rtt.set_visible(false);
    band_line.append(&rtt);
    if let Some(battery) = device
        .battery_status
        .as_ref()
        .filter(|battery| battery.current_charge >= 0)
    {
        let line = gtk::Box::builder().spacing(10).build();
        // Charging is news only while it is live.
        let live = device.feature_transport_ready;
        let ring = battery_ring(battery.current_charge, battery.is_charging && live);
        let percent = text(
            &format!("{}%", battery.current_charge),
            &["mono", "battery-percent"],
        );
        // Not live: the last reading, dimmed so it does not pass for now.
        if !live {
            for stale in [ring.upcast_ref::<gtk::Widget>(), percent.upcast_ref()] {
                stale.add_css_class("dl-stale");
                stale.set_tooltip_text(Some("The last battery level DeskLink heard"));
            }
        }
        line.append(&ring);
        // "48% · charging, full in 40 min" (`dynamic::battery_line`) for the
        // tooltip and the screen reader.
        let said = super::dynamic::battery_line(
            battery.current_charge,
            battery.is_charging && live,
            battery
                .charge_time_remaining
                .map(|ms| (ms + 59_999) / 60_000),
        );
        line.set_tooltip_text(Some(&said));
        line.update_property(&[gtk::accessible::Property::Description(&said)]);
        // The percent, the dot and the words are three labels, not one string
        // with a leading " · ": right to left, that string's spaces went to
        // the far end and the line read "25 min82%".
        let words = gtk::Box::builder()
            .spacing(4)
            .valign(gtk::Align::Center)
            .build();
        words.append(&percent);
        let after = match crate::window::last_seen_words(device) {
            Some(seen) => Some(seen),
            None if battery.is_charging && live => {
                Some(charging_words(battery.charge_time_remaining))
            }
            None => None,
        };
        if let Some(after) = after {
            words.append(&text("·", &["text-dim", "caption-strong"]));
            words.append(&text(&after, &["text-dim", "caption-strong"]));
        }
        line.append(&words);
        info.append(&line);
    }
    let gave_up = device
        .last_error
        .as_deref()
        .is_some_and(crate::device_links::webrtc::coordinator::is_unavailable);
    // "Can't reach <phone>" from the ladder only repeats the pill when the
    // phone is away; what failed while connecting is still said.
    if let Some(error) = device.last_error.as_ref().filter(|_| !(away && gave_up)) {
        let (words, details) = crate::window::hero_error_words(error);
        let label = text(&words, &["dl-secondary", "error"]);
        label.set_wrap(true);
        info.append(&label);
        // The system's own words, one click away (selectable, for a bug report).
        if let Some(details) = details {
            let expander = gtk::Expander::builder().label("Details").build();
            let raw = text(&details, &["caption", "text-dim"]);
            raw.set_wrap(true);
            raw.set_selectable(true);
            raw.set_xalign(0.0);
            expander.set_child(Some(&raw));
            info.append(&expander);
        }
    }
    // Away, or the ladder gave up: the one "Try again" on the page. Every
    // address gets a fresh chance and this computer announces itself.
    if phone_away(device) {
        let retry = button(
            ButtonKind::Tonal,
            "Try again",
            Some("desklink-refresh-symbolic"),
        );
        retry.set_widget_name("hero-reconnect");
        retry.set_halign(gtk::Align::Start);
        let (daemon, id, name) = (daemon.clone(), device.id.clone(), device.name.clone());
        retry.connect_clicked(move |button| {
            daemon.send(DaemonCommand::Reconnect(id.clone()));
            daemon.send(DaemonCommand::Discover);
            toast_from(button, &format!("Looking for {name}…"));
        });
        info.append(&retry);
    }
    if phone_away(device) {
        identity.append(info);
        root.append(&identity);
        if mode != super::dynamic::HeroMode::Chip {
            root.append(&art);
        }
        return root;
    }

    // One primary and one tonal button, side by side; under the name when narrow.
    actions.set_widget_name("hero-actions");
    let phone = PhoneFacts::from_device(device);
    if desktop_sends(PACKET_TYPE_SHARE_REQUEST) {
        let send = button(
            ButtonKind::Primary,
            "Send files…",
            Some("desklink-upload-file-symbolic"),
        );
        send.set_tooltip_text(Some(&format!("Send files to {} (Ctrl+O)", device.name)));
        match blocker(Feature::Send(PACKET_TYPE_SHARE_REQUEST), &phone) {
            Some(need) => unavailable(&send, &need),
            None => {
                let (daemon, id) = (daemon.clone(), device.id.clone());
                send.connect_clicked(move |button| pick_and_send_files(&daemon, &id, button));
            }
        }
        send.set_hexpand(true);
        add_wrapped(&actions, &send);
    }
    let clipboard_type = crate::device_links::packet::PACKET_TYPE_CLIPBOARD;
    if desktop_sends(clipboard_type) {
        let clipboard = button(
            ButtonKind::Tonal,
            "Send clipboard",
            Some("desklink-content-paste-symbolic"),
        );
        match blocker(Feature::Send(clipboard_type), &phone) {
            Some(need) => unavailable(&clipboard, &need),
            None => {
                clipboard.connect_clicked(move |button| {
                    if let Some(window) = button.root().and_downcast::<DesklinkWindow>() {
                        window.quick_action(QuickAction::Clipboard);
                    }
                });
            }
        }
        clipboard.set_hexpand(true);
        add_wrapped(&actions, &clipboard);
    }
    if desktop_sends(PACKET_TYPE_MOUSEPAD_REQUEST) {
        let kind = device_type_label(&device.device_type);
        let screen = button(
            ButtonKind::Tonal,
            &format!("{kind} screen"),
            Some("desklink-mobile-screen-share-symbolic"),
        );
        screen.set_tooltip_text(Some(&format!("Show {kind} Screen")));
        screen.set_hexpand(true);
        // Only when it works: the shortcuts keep the disabled tile and its
        // reason, the hero has no greyed button.
        match blocker(Feature::Send(PACKET_TYPE_MOUSEPAD_REQUEST), &phone) {
            Some(_) => {}
            None => {
                let (daemon, id) = (daemon.clone(), device.id.clone());
                screen.connect_clicked(move |button| {
                    if let Some(root) = button.root().and_downcast::<gtk::Window>() {
                        crate::remote_control::show_remote_control_dialog(
                            daemon.clone(),
                            id.clone(),
                            &root,
                        );
                    }
                });
            }
        }
        if blocker(Feature::Send(PACKET_TYPE_MOUSEPAD_REQUEST), &phone).is_none() {
            add_wrapped(&actions, &screen);
        }
    }
    info.append(&actions);
    identity.append(info);
    match panel {
        Some(panel) => identity.append(&panel),
        None => {
            if let Some(hint) = media_off_hint(device) {
                identity.append(&hint);
            }
        }
    }
    root.append(&identity);
    // The small drawing sits at the end, beside the name.
    if mode != super::dynamic::HeroMode::Chip {
        root.append(&art);
    }
    root
}

/// The name as markup: light, with its last word (after the last "-", "_" or
/// space) bold, as on the phone ("manas-" **82xf**).
pub(super) fn name_markup(name: &str) -> String {
    let escape = |text: &str| gtk::glib::markup_escape_text(text).to_string();
    match name.rfind(['-', '_', ' ']) {
        Some(at) if at + 1 < name.len() => {
            let (head, tail) = name.split_at(at + 1);
            format!(
                "{}<span weight=\"700\">{}</span>",
                escape(head),
                escape(tail)
            )
        }
        _ => escape(name),
    }
}

/// One muted line under the buttons when the phone's music controls are off
/// there: what is off, and the ask (a prompt on the phone, which decides).
fn media_off_hint(device: &DeviceView) -> Option<gtk::Box> {
    let need = super::super::requirements::phone_step(&PhoneFacts::from_device(device), "media")?;
    let row = gtk::Box::builder()
        .spacing(8)
        .css_classes(["dl-device-hint"])
        .build();
    row.set_widget_name("device-media-off");
    let words = ellipsized(&need.title, &["dl-secondary", "caption"]);
    words.set_hexpand(true);
    row.append(&words);
    if let (Some(label), super::super::requirements::Fix::AskPhone(id, key, _)) =
        (need.fix.label(), need.fix.clone())
    {
        let ask = button(ButtonKind::Text, label, None);
        ask.connect_clicked(move |button| {
            crate::device_links::asks::ask_phone(&id, key, true);
            toast_from(button, "Asked. Tap Allow on the phone");
        });
        row.append(&ask);
    }
    Some(row)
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
