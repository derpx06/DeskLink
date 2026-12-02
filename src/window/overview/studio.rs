//! Home in the Studio layout. Row one: the hero (no box, a soft glow) with the
//! round action dock under it, and the Notifications card beside it (fixed
//! 380 px, 440 on a wide window). Row two: Recent files, Notes and Terminals
//! in three cards of one height (1.2 : 1 : 1). Under 980 px the first row
//! stacks and the second is two columns, under 840 one.
//!
//! Sibling edges: `cards`, `widgets`, `notes_card`, `avatar`, `hero`, `tiles`.

use super::cards::{empty_note, page_button, terminals_card, widget_card, Head};
use super::*;
use crate::device_links::notes;

/// The notifications card's width, px (wider on a big window).
/// The page width from which the notifications sit beside the hero, and
/// from which the first row is side by side; Recent files and Notes stay side
/// by side (7 + 5) down to `TWO_FROM`, under it one column.
pub(super) const SIDE_FROM: i32 = 1100;
pub(super) const TWO_FROM: i32 = 840;
/// How many notification rows, files and notes the cards hold.
const NOTIFS: usize = 5;
const FILES: usize = 3;
const NOTES: usize = 3;

fn card_body() -> gtk::Box {
    gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(2)
        .halign(gtk::Align::Fill)
        .build()
}

/// The raised Notifications card: a head with the count and View all, up to
/// five rows (avatar, "title · app", first line, time; Reply on hover or
/// focus), scrolling inside when there are more, and the newest clipboard
/// item as a footer chip.
fn notifications_card_studio(daemon: &DaemonHandle, device: &DeviceView) -> gtk::Box {
    let shown = crate::device_links::config::app_settings().shows_notifications(&device.id);
    let away = phone_away(device);
    let card = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .css_classes(["home-notif-card"])
        .build();
    card.set_widget_name("home-w-notifications");
    card.add_css_class("home-card-notifications");
    if shown && !device.feature_transport_ready {
        card.add_css_class("stale");
    }
    let head = gtk::Box::builder().spacing(8).build();
    let title = text("Notifications", &["home-shelf-title"]);
    title.set_accessible_role(gtk::AccessibleRole::Heading);
    title.update_property(&[gtk::accessible::Property::Level(2)]);
    head.append(&title);
    if shown && !device.notifications.is_empty() {
        head.append(&text(
            &format!("· {} new", device.notifications.len()),
            &["dl-secondary", "caption"],
        ));
    }
    head.append(&gtk::Box::builder().hexpand(true).build());
    let link = page_button("View all", "notifications");
    link.add_css_class("dl-end-link");
    head.append(&link);
    card.append(&head);
    let list = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["dl-flat-list"])
        .build();
    if shown && !device.notifications.is_empty() {
        for note in device.notifications.iter().take(NOTIFS) {
            let row = gtk::Box::builder()
                .spacing(12)
                .css_classes(["home-notif-line"])
                .build();
            row.append(&super::avatar::avatar(note));
            let words = card_body();
            words.set_hexpand(true);
            let (title, dim) = crate::window::notifications::heading_parts(
                note,
                &gtk::glib::DateTime::now_local().ok(),
            );
            let line = gtk::Box::builder().spacing(6).build();
            let heading = ellipsized(&title, &["heading"]);
            heading.set_xalign(0.0);
            heading.set_tooltip_text(Some(&title));
            line.append(&heading);
            let (app, when) = dim.split_once(" · ").unwrap_or((dim.as_str(), ""));
            let (app, when) = if when.is_empty() && note.time > 0 {
                ("", app)
            } else {
                (app, when)
            };
            if !app.is_empty() {
                let app = ellipsized(&format!("· {app}"), &["dl-secondary"]);
                line.append(&app);
            }
            words.append(&line);
            let first = ellipsized(
                note.text.lines().next().unwrap_or_default(),
                &["dl-secondary"],
            );
            first.set_xalign(0.0);
            first.set_tooltip_text(Some(&note.text));
            words.append(&first);
            let actions = gtk::Box::builder().spacing(4).build();
            // Reply and Dismiss show on hover or focus, and only when they
            // can work (the phone reachable).
            if note.is_clearable && !away {
                let dismiss = button(ButtonKind::Text, "Dismiss", None);
                dismiss.add_css_class("home-reply");
                dismiss.set_sensitive(device.feature_transport_ready);
                let (daemon, device_id, id) = (daemon.clone(), device.id.clone(), note.id.clone());
                dismiss.connect_clicked(move |_| {
                    daemon.send(DaemonCommand::DismissNotification(
                        device_id.clone(),
                        id.clone(),
                    ));
                });
                actions.append(&dismiss);
            }
            if note.request_reply_id.is_some() && !away {
                let reply = button(ButtonKind::Text, "Reply", Some("desklink-reply-symbolic"));
                reply.add_css_class("home-reply");
                reply.set_halign(gtk::Align::Start);
                reply.set_sensitive(device.feature_transport_ready);
                let id = note.id.clone();
                reply.connect_clicked(move |button| {
                    if let Some(window) = button.root().and_downcast::<DesklinkWindow>() {
                        window.show_page("notifications");
                        if let Some(page) = window.imp().notifications.borrow().as_ref() {
                            page.open_reply(&id);
                        }
                    }
                });
                actions.prepend(&reply);
            }
            row.append(&words);
            if !when.is_empty() {
                let when = text(when, &["dl-secondary", "caption"]);
                when.set_valign(gtk::Align::Start);
                row.append(&when);
            }
            // The row sits in an overlay: Reply and Dismiss appear over its
            // end on hover or focus, taking no room of their own (no jump).
            let overlay = gtk::Overlay::builder()
                .child(&row)
                .css_classes(["dl-flat-row", "home-notif-row"])
                .build();
            if actions.first_child().is_some() {
                actions.add_css_class("home-notif-actions");
                actions.set_halign(gtk::Align::End);
                actions.set_valign(gtk::Align::Center);
                overlay.add_overlay(&actions);
            }
            list.append(&overlay);
        }
    } else if shown {
        list.append(&empty_note(&format!(
            "{}'s notifications show up here.",
            device.name
        )));
    } else {
        list.append(&empty_note(&format!(
            "Notifications from {} are turned off.",
            device.name
        )));
        let turn_on = button(ButtonKind::Tonal, "Turn on", None);
        turn_on.set_halign(gtk::Align::Start);
        turn_on.set_action_name(Some("win.show-page"));
        turn_on.set_action_target_value(Some(&"settings".to_variant()));
        list.append(&turn_on);
    }
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .min_content_height(230)
        .vexpand(true)
        .child(&list)
        .build();
    card.append(&scroll);
    if let Some(chip) = clipboard_chip(device) {
        card.append(&chip);
    }
    card
}

/// The newest clipboard item as one line, with Send: the old Clipboard
/// widget, folded into the notifications card's foot.
fn clipboard_chip(device: &DeviceView) -> Option<gtk::Box> {
    let history = crate::device_links::daemon::clipboard::history();
    let newest = history.first()?;
    let row = gtk::Box::builder()
        .spacing(8)
        .css_classes(["home-clip-chip"])
        .build();
    row.append(
        &gtk::Image::builder()
            .icon_name("desklink-content-paste-symbolic")
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build(),
    );
    let words = ellipsized(&preview_line(&newest.text), &["dl-mono", "dl-secondary"]);
    words.set_hexpand(true);
    words.set_xalign(0.0);
    words.set_tooltip_text(Some(&newest.text.chars().take(400).collect::<String>()));
    row.append(&words);
    if newest.from.as_deref() == Some(device.name.as_str()) {
        let copy = button(ButtonKind::Text, "Copy here", None);
        let text = newest.text.clone();
        copy.connect_clicked(move |button| {
            button.clipboard().set_text(&text);
            toast_from(button, "Copied");
        });
        row.append(&copy);
    }
    Some(row)
}

fn files_section(device: &DeviceView) -> gtk::Box {
    let body = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(10)
        .build();
    let recent = crate::window::bucket::recent_files(device, FILES);
    let on = recent.is_some();
    match recent {
        Some(files) if !files.is_empty() => {
            // One quiet row per file: picture, name, "from · size · age".
            let row = gtk::Box::builder()
                .orientation(gtk::Orientation::Vertical)
                .css_classes(["home-rows"])
                .build();
            row.set_widget_name("home-file-tiles");
            for file in &files {
                let open = crate::window::ui_kit::file_row::file_row(
                    &file.path,
                    &file.name,
                    file.dir,
                    &file.subtitle,
                    file.modified,
                );
                open.set_action_name(Some("win.show-page"));
                open.set_action_target_value(Some(&"files".to_variant()));
                row.append(&open);
            }
            body.append(&row);
        }
        Some(_) => body.append(&empty_note("Drop files here to put them in the Bucket.")),
        None => {
            body.append(&empty_note(&format!(
                "Share anything with {} in one place.",
                device.name
            )));
            let set_up = button(ButtonKind::Tonal, "Set up Files", None);
            set_up.set_halign(gtk::Align::Start);
            set_up.set_action_name(Some("win.show-page"));
            set_up.set_action_target_value(Some(&"files".to_variant()));
            body.append(&set_up);
        }
    }
    let link = on.then(|| page_button("Open Files", "files"));
    let card = widget_card(
        Head {
            title: "Recent files",
            count: None,
            subtitle: "",
            end: link.as_ref().map(|l| l.upcast_ref()),
            stale: false,
        },
        &body,
    );
    card.set_widget_name("home-w-files");
    card.add_css_class("home-card-files");
    card
}

fn notes_section(win: &DesklinkWindow, device: &DeviceView) -> gtk::Box {
    let all = notes::notes();
    let body = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["home-rows"])
        .build();
    for note in all.iter().take(NOTES) {
        let words = card_body();
        let title = ellipsized(&note.label(), &["heading"]);
        title.set_xalign(0.0);
        title.set_tooltip_text(Some(&note.label()));
        words.append(&title);
        let preview = crate::window::notes::preview_of(note);
        let age = crate::window::notes::modified_words(note.modified);
        let line = if preview.is_empty() {
            age
        } else {
            format!("{preview} · {age}")
        };
        let detail = ellipsized(&line, &["dl-secondary"]);
        detail.set_xalign(0.0);
        detail.set_tooltip_text(Some(&line));
        words.append(&detail);
        let card = gtk::Button::builder()
            .child(&words)
            .css_classes(["home-note", "home-row"])
            .build();
        card.update_property(&[gtk::accessible::Property::Label(&format!(
            "Open the note {}",
            note.label()
        ))]);
        let (window, id) = (win.downgrade(), note.id.clone());
        card.connect_clicked(move |_| {
            if let Some(window) = window.upgrade() {
                window.open_note(&id);
            }
        });
        body.append(&card);
    }
    if all.is_empty() {
        body.append(&empty_note("No notes yet. Start one and it shows here."));
    } else if phone_away(device) {
        body.append(&wrapped(
            &format!("Notes sync with {} when it is back.", device.name),
            &["dl-secondary", "caption"],
        ));
    }
    let new = button(
        if all.is_empty() {
            ButtonKind::Tonal
        } else {
            ButtonKind::Text
        },
        "New note",
        if all.is_empty() {
            Some("desklink-add-symbolic")
        } else {
            None
        },
    );
    new.set_widget_name("home-new-note");
    let window = win.downgrade();
    new.connect_clicked(move |_| {
        if let Some(window) = window.upgrade() {
            window.new_note();
        }
    });
    if all.is_empty() {
        new.set_halign(gtk::Align::Start);
        body.append(&new);
    }
    let link = (!all.is_empty()).then(|| new.clone());
    let card = widget_card(
        Head {
            title: "Notes",
            count: None,
            subtitle: "",
            end: link.as_ref().map(|l| l.upcast_ref()),
            stale: false,
        },
        &body,
    );
    card.set_widget_name("home-w-notes");
    card.add_css_class("home-card-notes");
    card
}

/// The Quick card (canvas): its serif title, the hint, and the icon-only
/// actions, with a running transfer as one slim line under them.
fn quick_card(daemon: &DaemonHandle, device: &DeviceView) -> gtk::Box {
    let dock = tiles(daemon, device);
    dock.set_halign(gtk::Align::Fill);
    dock.set_hexpand(true);
    dock.set_valign(gtk::Align::Start);
    let panel = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .css_classes(["dl-quick-panel"])
        .build();
    panel.set_widget_name("home-w-quick");
    let head = gtk::Box::builder().spacing(12).build();
    head.append(
        &gtk::Label::builder()
            .label("Quick")
            .xalign(0.0)
            .css_classes(["dl-serif", "dl-quick-title"])
            .build(),
    );
    head.append(&gtk::Box::builder().hexpand(true).build());
    head.append(
        &gtk::Label::builder()
            .label("HOVER FOR SHORTCUTS")
            .valign(gtk::Align::Center)
            .css_classes(["dl-mono", "dl-secondary"])
            .build(),
    );
    panel.append(&head);
    panel.append(&dock);
    if let Some(moving) = transfer_progress(daemon, device) {
        moving.add_css_class("home-moving");
        panel.append(&moving);
    }
    panel
}

/// The bento (canvas 6): a 33-unit grid, so 13 : 10 : 10 is the three
/// columns. Row 0: the hero beside the Quick card; then the setup line;
/// then Notifications, Recent files and Notes; Terminals across the bottom.
pub(super) fn body(
    win: &DesklinkWindow,
    daemon: &DaemonHandle,
    device: &DeviceView,
    hero: gtk::Box,
    setup: Option<gtk::Widget>,
) -> gtk::Grid {
    let away = phone_away(device);
    let root = gtk::Grid::builder()
        .column_homogeneous(true)
        // The gap is each card's own side margin: spacing between 33 unit
        // columns would add up to 384 px.
        .column_spacing(0)
        .row_spacing(12)
        .css_classes(["home-bento"])
        .build();
    root.set_widget_name("home-studio");
    root.add_css_class(&super::arrangement_tag(win));
    hero.set_vexpand(true);
    hero.set_valign(gtk::Align::Fill);
    let mut cells = vec![hero.upcast::<gtk::Widget>()];
    if !away {
        cells.push(quick_card(daemon, device).upcast());
    }
    if let Some(setup) = setup {
        cells.push(setup);
    }
    let notifications = notifications_card_studio(daemon, device);
    let files = files_section(device);
    let notes = notes_section(win, device);
    let terminals = terminals_card(win, device);
    terminals.set_widget_name("home-w-terminals");
    for card in [
        notifications.upcast::<gtk::Widget>(),
        files.upcast(),
        notes.upcast(),
        terminals.upcast(),
    ] {
        cells.push(card);
    }
    for cell in &cells {
        cell.set_hexpand(true);
        cell.set_margin_start(6);
        cell.set_margin_end(6);
        cell.set_valign(gtk::Align::Fill);
        root.attach(cell, 0, 0, 1, 1);
    }
    place(&root, 12);
    root
}

/// Home's column step for a page `width` px wide: 12 (the bento in three
/// columns), 2 or 1; large text is always 1. `current` (0 when nothing is
/// placed) gives the hysteresis.
pub(super) fn columns_for(width: i32, current: i32, large: bool) -> i32 {
    if large {
        return 1;
    }
    crate::window::ui_kit::grid::step_columns(
        width,
        current.max(0) as u32,
        &[(SIDE_FROM, 12), (TWO_FROM, 2), (0, 1)],
        24,
    ) as i32
}

/// Puts every card where `columns` (12, 2 or 1) says: grid units of 33,
/// by the card's widget name.
fn place(root: &gtk::Grid, columns: i32) {
    let mut found = Vec::new();
    let mut child = root.first_child();
    while let Some(widget) = child {
        child = widget.next_sibling();
        found.push(widget);
    }
    for widget in &found {
        root.remove(widget);
    }
    let order = [
        "home-w-device",
        "home-w-quick",
        "finish-setup",
        "home-w-notifications",
        "home-w-files",
        "home-w-notes",
        "home-w-terminals",
    ];
    let mut row = 0;
    for name in order {
        let Some(widget) = found.iter().find(|w| w.widget_name() == name) else {
            continue;
        };
        // (column, row, width) in units of 33.
        let (column, at, span) = match (columns, name) {
            (12, "home-w-device") => (0, 0, 13),
            (12, "home-w-quick") => (13, 0, 20),
            (12, "finish-setup") => (0, 1, 33),
            (12, "home-w-notifications") => (0, 2, 13),
            (12, "home-w-files") => (13, 2, 10),
            (12, "home-w-notes") => (23, 2, 10),
            (12, _) => (0, 3, 33),
            (2, "home-w-notifications") => (0, 3, 17),
            (2, "home-w-files") => (17, 3, 16),
            (2, "home-w-notes") => (0, 4, 17),
            (2, "home-w-terminals") => (17, 4, 16),
            _ => {
                let at = row;
                row += 1;
                (0, at, 33)
            }
        };
        // Beside the hero the Quick card keeps its own height (the hero grows
        // with the music); everywhere else a row's cards are alike.
        widget.set_valign(if columns == 12 && name == "home-w-quick" {
            gtk::Align::Start
        } else {
            gtk::Align::Fill
        });
        root.attach(widget, column, at, span, 1);
    }
}

/// Places the cards for a page `width` px wide. The layout changes only
/// 24 px past a threshold (`ui_kit::grid::step_columns`).
pub(in crate::window) fn relayout(root: &gtk::Grid, width: i32, large: bool) {
    let current = ["cols-12", "cols-2", "cols-1"]
        .iter()
        .find(|class| root.has_css_class(class))
        .and_then(|class| class.trim_start_matches("cols-").parse().ok())
        .unwrap_or(0);
    let columns = columns_for(width, current, large);
    let class = format!("cols-{columns}");
    if root.has_css_class(&class) {
        return;
    }
    for old in ["cols-12", "cols-2", "cols-1"] {
        root.remove_css_class(old);
    }
    root.add_css_class(&class);
    place(root, columns);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Twelve columns from 1100 px, two from 840, one under; large text is one.
    #[test]
    fn the_columns_follow_the_page_width_with_hysteresis() {
        assert_eq!(
            [1320, 1100, 1099, 840, 839, 0].map(|w| columns_for(w, 0, false)),
            [12, 12, 2, 2, 1, 1]
        );
        assert_eq!(columns_for(1090, 12, false), 12, "held for 24 px");
        assert_eq!(columns_for(1070, 12, false), 2);
        assert_eq!(columns_for(1110, 2, false), 2, "taken only 24 px past");
        assert_eq!(columns_for(1124, 2, false), 12);
        assert_eq!(columns_for(1320, 0, true), 1);
    }
}
