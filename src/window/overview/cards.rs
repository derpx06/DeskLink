//! Home's cards: the live strip, the columns, files, terminals and
//! notifications cards, and transfer progress.
//!
//! Sibling edges: none (the parent's helpers).

use super::*;

/// "Pixel 9 is using this computer · viewing your screen · since 14:02",
/// with End all, which asks first.
pub(super) fn live_strip(
    daemon: &DaemonHandle,
    device: &DeviceView,
    summary: &str,
    since: Option<&str>,
) -> gtk::Box {
    let headline = if device.desktop_extended {
        format!("{} is a second display", device.name)
    } else {
        format!("{} is using this computer", device.name)
    };
    let strip = banner(
        BannerKind::Live,
        "desklink-mobile-screen-share-symbolic",
        &headline,
        Some(&live_detail(summary, since)),
    );
    // A second display (F2) is placed with the desktop's display settings.
    if device.desktop_extended && gtk::glib::find_program_in_path("gnome-control-center").is_some()
    {
        let arrange = button(ButtonKind::Outline, "Arrange…", None);
        arrange.set_tooltip_text(Some("Place the phone's display beside this screen"));
        arrange.connect_clicked(|_| crate::window::guide::open_display_settings());
        strip.add_action(&arrange);
    }
    // Its speaker toggle (F1): this computer's sound to the phone too.
    if device.desktop_session != DesktopSession::None {
        let on = crate::window::sound::is_on(device, "desk-sound");
        let label = if on {
            "Stop sending this computer's sound"
        } else {
            "Play this computer's sound on the phone"
        };
        let sound = kit_icon_button(
            if on {
                "desklink-volume-up-symbolic"
            } else {
                "desklink-volume-mute-symbolic"
            },
            label,
        );
        crate::window::sound::toggle(daemon, device, "desk-sound", &sound);
        strip.add_action(&sound);
    }
    let end = button(ButtonKind::Danger, "End all", None);
    end.set_tooltip_text(Some("End the phone's sessions on this computer"));
    let (daemon, id, name) = (daemon.clone(), device.id.clone(), device.name.clone());
    // Cutting the phone off loses nothing (the terminals keep running and
    // it can start again), so it happens at once, and the toast says so.
    end.connect_clicked(move |button| {
        daemon.send(DaemonCommand::EndPhoneSessions(Some(id.clone())));
        toast_from(
            button,
            &format!("Ended {name}'s sessions. The terminals keep running"),
        );
    });
    strip.add_action(&end);
    strip.root
}

/// "Viewing your screen · since 14:02": the summary with a capital.
pub(super) fn live_detail(summary: &str, since: Option<&str>) -> String {
    let mut detail = summary.to_string();
    if let Some(first) = detail.get(..1) {
        detail = first.to_uppercase() + &detail[1..];
    }
    if let Some(since) = since.filter(|since| !since.is_empty()) {
        detail.push_str(&format!(" · since {since}"));
    }
    detail
}

/// Reachable, the encrypted connection still being set up.
pub(super) fn reconnecting_row(device: &DeviceView) -> gtk::Box {
    banner(
        BannerKind::Info,
        "desklink-refresh-symbolic",
        &format!("Connecting to {}", device.name),
        Some("Setting up a secure connection. This takes a few seconds."),
    )
    .root
}

/// The Files card: the Bucket's summary and drop target, and the transfer
/// moving now, if one is.
pub(super) fn files_card(daemon: &DaemonHandle, device: &DeviceView) -> gtk::Box {
    let card = crate::window::bucket::overview_card(device);
    // A region like the others: no card around it.
    card.remove_css_class("dl-card");
    card.remove_css_class("feature-card");
    card.add_css_class("home-region");
    card.add_css_class("home-card-files");
    card.add_css_class("home-panel");
    card.add_css_class("wash-blue");
    // Headed like the other regions: the bucket's own icon and "Files"
    // title go (its summary line, the live bar and "Open"/"Set up" stay).
    if let Some(head) = card.first_child().and_downcast::<gtk::Box>() {
        if let Some(icon) = head
            .first_child()
            .filter(|icon| icon.has_css_class("feature-icon"))
        {
            head.remove(&icon);
        }
        if let Some(words) = head.first_child().and_downcast::<gtk::Box>() {
            if let Some(title) = words
                .first_child()
                .filter(|t| t.has_css_class("card-title"))
            {
                words.remove(&title);
            }
        }
    }
    let head = gtk::Box::builder()
        .css_classes(["home-region-head"])
        .build();
    head.append(&section_header("Files"));
    card.prepend(&head);
    // The card's own line gets its tile, like the Bucket's.
    if let Some(line) = card
        .first_child()
        .and_then(|w| w.next_sibling())
        .and_downcast::<gtk::Box>()
    {
        let tile = gtk::Box::builder()
            .halign(gtk::Align::Start)
            .valign(gtk::Align::Center)
            .hexpand(false)
            .width_request(40)
            .height_request(40)
            .css_classes(["dl-tint-square", "dl-tint-blue"])
            .build();
        tile.append(
            &gtk::Image::builder()
                .icon_name("desklink-folder-symbolic")
                .hexpand(true)
                .accessible_role(gtk::AccessibleRole::Presentation)
                .build(),
        );
        line.prepend(&tile);
    }
    if let Some(list) = card
        .last_child()
        .filter(|list| list.has_css_class("bucket-recent"))
    {
        align_file_rows(&list);
    }
    if let Some(progress) = transfer_progress(daemon, device) {
        card.append(&progress);
    }
    card
}

/// A file row's tile: one size for every row.
pub(super) const FILE_TILE_PX: i32 = 36;
/// No file row is taller than this.
pub(super) const FILE_ROW_MAX_PX: i32 = 44;

/// Lays the rows of the recent-files list out the same way: the type's tile
/// at one fixed size and one x (the glyph's expand made some tiles
/// stretch), the name left-aligned at one x and cut in the middle, the
/// source ("From this computer") muted and right-aligned.
pub(super) fn align_file_rows(list: &gtk::Widget) {
    let mut row = list.first_child();
    while let Some(current) = row {
        row = current.next_sibling();
        let (Some(tile), Some(name), Some(source)) = (
            current.first_child(),
            current.first_child().and_then(|t| t.next_sibling()),
            current.last_child(),
        ) else {
            continue;
        };
        if !tile.has_css_class("home-file-tile") {
            continue;
        }
        tile.set_halign(gtk::Align::Start);
        tile.set_valign(gtk::Align::Center);
        tile.set_hexpand(false);
        tile.set_size_request(FILE_TILE_PX, FILE_TILE_PX);
        if let Some(glyph) = tile.first_child() {
            glyph.set_hexpand(true);
            glyph.set_halign(gtk::Align::Center);
        }
        if let Some(label) = name.downcast_ref::<gtk::Label>() {
            label.set_xalign(0.0);
            label.set_halign(gtk::Align::Fill);
            label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
            label.set_width_chars(8);
            label.set_hexpand(true);
        }
        if let Some(label) = source.downcast_ref::<gtk::Label>() {
            label.set_xalign(1.0);
            label.set_halign(gtk::Align::End);
            label.set_hexpand(false);
        }
        current.set_size_request(-1, FILE_TILE_PX);
    }
}

/// A region of Home: a head (its title and a dim count at the start, an
/// optional widget at the end) and `body` below, with no card around it:
/// Home has one container per region, rows divided by hairlines. Dimmed
/// while what it shows is the last known (`stale`).
pub(super) fn feature_card(
    title: &str,
    subtitle: &str,
    end: Option<&gtk::Widget>,
    body: &impl IsA<gtk::Widget>,
    stale: bool,
) -> gtk::Box {
    let region = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .vexpand(false)
        .css_classes(["home-region"])
        .build();
    if stale {
        region.add_css_class("stale");
    }
    let head = gtk::Box::builder()
        .spacing(6)
        .css_classes(["home-region-head"])
        .build();
    let heading = crate::window::ui_kit::section_header(title);
    heading.set_wrap(false);
    heading.set_valign(gtk::Align::Center);
    head.append(&heading);
    // A dot, then the count: separate labels, so the words stay whole.
    head.append(&text("·", &["dl-secondary"]));
    let count = ellipsized(subtitle, &["dl-secondary"]);
    count.set_valign(gtk::Align::Center);
    count.set_tooltip_text(Some(subtitle));
    head.append(&count);
    let spacer = gtk::Box::builder().hexpand(true).build();
    head.append(&spacer);
    if let Some(end) = end {
        head.append(end);
        // The last link's own padding is not part of the edge: its words end
        // where the content does.
        match end
            .downcast_ref::<gtk::Box>()
            .and_then(|group| group.last_child())
        {
            Some(last) => last.add_css_class("dl-end-link"),
            None => end.add_css_class("dl-end-link"),
        }
    }
    region.append(&head);
    region.append(body);
    region
}

/// A text button that opens page `name`: "View all", "Open".
pub(super) fn page_button(label: &str, name: &str) -> gtk::Button {
    let button = button(ButtonKind::Text, label, None);
    button.set_valign(gtk::Align::Center);
    button.set_action_name(Some("win.show-page"));
    button.set_action_target_value(Some(&name.to_variant()));
    button
}

/// The Terminals card: how many are open, New terminal, and the newest one
/// as a strip to open it.
pub(super) fn terminals_card(win: &DesklinkWindow, device: &DeviceView) -> gtk::Box {
    let sessions = crate::terminal_previews::sessions();
    let shared = sessions
        .iter()
        .filter(|info| attached_devices(&info.id).contains(&device.id))
        .count();
    let words = terminals_words(sessions.len(), shared, &device.name);
    let body = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .build();
    if let Some(info) = sessions.first() {
        let strip = gtk::Box::builder().spacing(12).build();
        strip.append(&text(
            &crate::terminal_previews::display_title(&info.title),
            &["mono", "strip-title"],
        ));
        let last = ellipsized(" ", &["mono", "strip-line"]);
        last.set_hexpand(true);
        last.set_widget_name(&format!("strip-line:{}", info.id));
        strip.append(&last);
        if attached_devices(&info.id).contains(&device.id) {
            strip.append(&presence_dot(&format!("{} is attached", device.name)));
            strip.append(&text(&device.name, &["strip-phone"]));
        }
        let open = gtk::Button::builder()
            .child(&strip)
            .css_classes(["term-strip"])
            .build();
        open.update_property(&[gtk::accessible::Property::Label(&format!(
            "Open the {} terminal",
            crate::terminal_previews::display_title(&info.title)
        ))]);
        let (window, id) = (win.downgrade(), info.id.clone());
        open.connect_clicked(move |_| {
            if let Some(window) = window.upgrade() {
                window.show_page("terminals");
                if let Some(page) = window.imp().terminals.borrow().as_ref() {
                    page.open_detail(&window, &id);
                }
            }
        });
        body.append(&open);
    }
    let new = button(
        ButtonKind::Text,
        "New terminal",
        Some("desklink-add-symbolic"),
    );
    new.set_valign(gtk::Align::Center);
    new.set_action_name(Some("win.new-terminal"));
    new.set_action_target_value(Some(&"shell".to_variant()));
    let end = gtk::Box::builder().spacing(8).build();
    end.append(page_button("View all", "terminals").upcast_ref::<gtk::Widget>());
    end.append(&new);
    if sessions.is_empty() {
        // One calm row, one next step.
        let empty = gtk::Box::builder()
            .spacing(12)
            .css_classes(["home-panel", "wash-purple"])
            .build();
        let said = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .hexpand(true)
            .valign(gtk::Align::Center)
            .build();
        said.append(&text("No terminals open", &["heading"]));
        said.append(&wrapped(
            "Start one with New terminal and it shows here.",
            &["dl-secondary"],
        ));
        empty.append(&said);
        body.append(&empty);
    }
    let card = feature_card("Terminals", &words, Some(end.upcast_ref()), &body, false);
    card.add_css_class("home-card-terminals");
    card
}

/// "1 open", "2 open · 1 shared with Pixel 9".
pub(super) fn terminals_words(open: usize, shared: usize, phone: &str) -> String {
    let mut words = format!("{open} open");
    if shared > 0 {
        words.push_str(&format!(" · {shared} shared with {phone}"));
    }
    words
}

/// At most 200 characters of one line, so a huge copy cannot stretch a row.
pub(in crate::window) fn preview_line(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default();
    match line.char_indices().nth(200) {
        Some((at, _)) => format!("{}…", &line[..at]),
        None => line.to_string(),
    }
}

/// The Notifications card: the newest two, each with Reply when the phone
/// takes one; or why there is nothing.
pub(super) fn notifications_card(device: &DeviceView) -> gtk::Box {
    let shown = crate::device_links::config::app_settings().shows_notifications(&device.id);
    let mut words = match (shown, device.notifications.len()) {
        (false, _) => "Hidden on this computer".to_string(),
        (true, 0) => "None".to_string(),
        (true, count) => format!("{count} new"),
    };
    if let Some(seen) = crate::window::last_seen_words(device).filter(|_| shown) {
        words.push_str(&format!(" · {seen}"));
    }
    let body = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["dl-flat-list"])
        .build();
    if shown && !device.notifications.is_empty() {
        for newest in device.notifications.iter().take(3) {
            // The app's avatar at the top, then the heading, two lines of
            // the words and Reply under them (never centred beside them).
            let row = gtk::Box::builder()
                .spacing(12)
                .css_classes(["dl-flat-row"])
                .build();
            row.append(&super::avatar::avatar(newest));
            let words = gtk::Box::builder()
                .orientation(gtk::Orientation::Vertical)
                .spacing(2)
                .hexpand(true)
                .build();
            words.append(&crate::window::notifications::heading_line(newest));
            words.append(&crate::window::notifications::body_label(newest, 2));
            row.append(&words);
            // Away, Reply could not be sent: it is left out, not greyed.
            if newest.request_reply_id.is_some() && !phone_away(device) {
                let reply = button(ButtonKind::Text, "Reply", Some("desklink-reply-symbolic"));
                reply.set_halign(gtk::Align::Start);
                reply.add_css_class("dl-note-action");
                // Replies go to the phone: only while it is connected.
                reply.set_sensitive(device.feature_transport_ready);
                let id = newest.id.clone();
                reply.connect_clicked(move |button| {
                    if let Some(window) = button.root().and_downcast::<DesklinkWindow>() {
                        window.show_page("notifications");
                        if let Some(page) = window.imp().notifications.borrow().as_ref() {
                            page.open_reply(&id);
                        }
                    }
                });
                words.append(&reply);
            }
            body.append(&row);
        }
    } else if shown {
        body.append(&text(
            &format!("{}'s notifications show up here.", device.name),
            &["dl-secondary"],
        ));
    } else {
        body.append(&wrapped(
            &format!("Notifications from {} are turned off.", device.name),
            &["dl-secondary"],
        ));
        let turn_on = button(ButtonKind::Tonal, "Turn on", None);
        turn_on.set_halign(gtk::Align::Start);
        turn_on.set_action_name(Some("win.show-page"));
        turn_on.set_action_target_value(Some(&"settings".to_variant()));
        body.append(&turn_on);
    }
    let card = feature_card(
        "Notifications",
        &words,
        Some(page_button("View all", "notifications").upcast_ref()),
        &body,
        shown && !device.feature_transport_ready,
    );
    card.add_css_class("home-card-notifications");
    card
}

fn transfer_progress(daemon: &DaemonHandle, device: &DeviceView) -> Option<gtk::Box> {
    let row = crate::window::transfers::rows(daemon)
        .into_iter()
        .find(|row| crate::window::transfers::row_belongs(row, &device.id))?;
    let progress = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .margin_top(4)
        .build();
    let line = gtk::Box::builder().spacing(8).build();
    line.append(
        &gtk::Image::builder()
            .icon_name(if row.incoming {
                "desklink-arrow-downward-symbolic"
            } else {
                "desklink-arrow-upward-symbolic"
            })
            .css_classes(["text-dim"])
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build(),
    );
    // The middle goes, so the kind of file at the end stays.
    let name = ellipsized(&row.name, &["mono"]);
    name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    name.set_hexpand(true);
    line.append(&name);
    let label = text(&progress_words(&row), &["caption", "text-dim"]);
    label.set_widget_name("overview-transfer-label");
    line.append(&label);
    progress.append(&line);
    let bar = crate::window::ui_kit::progress(0.0);
    bar.set_widget_name("overview-transfer-bar");
    bar.update_property(&[gtk::accessible::Property::Label(&row.name)]);
    if let Some(fraction) = crate::window::transfers::fraction(&row) {
        bar.set_fraction(fraction);
    }
    progress.append(&bar);
    Some(progress)
}

/// "42% · sending", or "Preparing…".
pub(super) fn progress_words(row: &TransferRow) -> String {
    match crate::window::transfers::fraction(row) {
        Some(fraction) => format!(
            "{}% · {}",
            (fraction * 100.0).round() as u32,
            if row.incoming { "receiving" } else { "sending" }
        ),
        None => "Preparing…".to_string(),
    }
}
