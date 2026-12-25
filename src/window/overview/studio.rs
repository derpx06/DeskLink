//! Home's body (canvas): the head, the hero tile beside the Quick panel, the
//! setup pill, then the Notifications and Notes cards. Wide, the hero and
//! Quick share a row (1 : 2); narrower, they stack; the cards sit side by
//! side down to `TWO_FROM`, one column under it.
//!
//! Sibling edges: `cards`, `avatar`, `hero`, `tiles`.

use super::cards::{empty_note, page_button};
use super::*;
use crate::device_links::notes;

/// The page width from which the hero and Quick share a row; the cards stay
/// side by side down to `TWO_FROM`, under it one column.
pub(super) const SIDE_FROM: i32 = 840;
pub(super) const TWO_FROM: i32 = 760;
/// The hero's and the Quick panel's height, px.
const BENTO_HEIGHT: i32 = 190;
/// How many notification rows, files and notes the cards hold.
const NOTIFS: usize = 3;
const NOTES: usize = 3;

fn card_body() -> gtk::Box {
    gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(2)
        .halign(gtk::Align::Fill)
        .build()
}

/// The Notifications card: the serif title with "See all", up to three rows
/// (avatar, "title · app", first line, time; Reply on hover or focus).
fn notifications_card_studio(daemon: &DaemonHandle, device: &DeviceView) -> gtk::Box {
    let shown = crate::device_links::config::app_settings().shows_notifications(&device.id);
    let away = phone_away(device);
    let card = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["home-notif-card", "home-widget"])
        .build();
    card.set_widget_name("home-w-notifications");
    card.add_css_class("home-card-notifications");
    if shown && !device.feature_transport_ready {
        card.add_css_class("stale");
    }
    let head = gtk::Box::builder()
        .css_classes(["home-widget-head"])
        .build();
    let title = ellipsized("Notifications", &["home-widget-title"]);
    title.set_accessible_role(gtk::AccessibleRole::Heading);
    title.update_property(&[gtk::accessible::Property::Level(2)]);
    head.append(&title);
    head.append(&gtk::Box::builder().hexpand(true).build());
    let link = page_button("See all", "notifications");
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
            // (a flow: the two buttons go on two lines in a narrow card)
            let actions = gtk::FlowBox::builder()
                .selection_mode(gtk::SelectionMode::None)
                .column_spacing(4)
                .row_spacing(0)
                .homogeneous(false)
                .build();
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
                actions.insert(&reply, 0);
            }
            row.append(&words);
            if !when.is_empty() {
                let when = text(when, &["dl-secondary", "caption"]);
                when.set_valign(gtk::Align::Start);
                row.append(&when);
            }
            // Reply and Dismiss are a line under the text, always in view, so the
            // row never reads as read-only (they used to float over it on hover).
            if actions.first_child().is_some() {
                actions.add_css_class("home-notif-actions");
                actions.set_halign(gtk::Align::Start);
                words.append(&actions);
            }
            let overlay = gtk::Overlay::builder()
                .child(&row)
                .css_classes(["dl-flat-row", "home-notif-row"])
                .build();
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
        // In line with the words above it (`.home-empty` insets them 18 px).
        turn_on.set_margin_start(18);
        turn_on.set_margin_bottom(8);
        turn_on.set_action_name(Some("win.show-page"));
        turn_on.set_action_target_value(Some(&"settings".to_variant()));
        list.append(&turn_on);
    }
    card.append(&list);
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
        title.set_hexpand(true);
        title.set_tooltip_text(Some(&note.label()));
        let age = crate::present::notes::modified_words(note.modified);
        let top = gtk::Box::builder().spacing(10).build();
        top.append(&title);
        top.append(&text(&age.to_uppercase(), &["home-when"]));
        words.append(&top);
        let preview = crate::window::notes::preview_of(note);
        if !preview.is_empty() {
            let detail = ellipsized(&preview, &["dl-secondary"]);
            detail.set_xalign(0.0);
            detail.set_tooltip_text(Some(&preview));
            words.append(&detail);
        }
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
        body.append(&empty_note(&format!(
            "Notes sync with {} when it is back.",
            device.name
        )));
    }
    let new = button(ButtonKind::Tonal, "New note", Some("desklink-add-symbolic"));
    new.set_widget_name("home-new-note");
    let window = win.downgrade();
    new.connect_clicked(move |_| {
        if let Some(window) = window.upgrade() {
            window.new_note();
        }
    });
    if all.is_empty() {
        new.set_halign(gtk::Align::Start);
        new.set_margin_start(18);
        new.set_margin_bottom(8);
        body.append(&new);
    }
    let link = (!all.is_empty()).then(|| page_button("See all", "notes"));
    let card = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["home-widget", "home-card-notes"])
        .build();
    card.set_widget_name("home-w-notes");
    let head = gtk::Box::builder()
        .css_classes(["home-widget-head"])
        .build();
    let title = ellipsized("Notes", &["home-widget-title"]);
    title.set_accessible_role(gtk::AccessibleRole::Heading);
    title.update_property(&[gtk::accessible::Property::Level(2)]);
    head.append(&title);
    head.append(&gtk::Box::builder().hexpand(true).build());
    if let Some(link) = link {
        link.add_css_class("dl-end-link");
        head.append(&link);
    }
    card.append(&head);
    card.append(&body);
    card
}

/// The Quick panel (canvas): its serif title, the hint, the drop strip and chips, with
/// a running transfer as one slim line under them.
fn quick_card(daemon: &DaemonHandle, device: &DeviceView) -> gtk::Box {
    let dock = tiles(daemon, device);
    let panel = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(10)
        .css_classes(["dl-quick-panel"])
        .build();
    panel.set_widget_name("home-w-quick");
    let head = gtk::Box::builder()
        .spacing(12)
        .css_classes(["home-q-head"])
        .build();
    head.append(
        &gtk::Label::builder()
            .label("Quick")
            .xalign(0.0)
            .css_classes(["dl-serif", "dl-quick-title"])
            .build(),
    );
    head.append(&gtk::Box::builder().hexpand(true).build());
    // Everything else DeskLink does, in words (the phone's "Shortcuts · All").
    let all = page_button("All actions", "actions");
    all.add_css_class("dl-end-link");
    head.append(&all);
    // No "hover for shortcuts" line: each tile's tooltip carries its key, and
    // the shortcuts dialog lists them all.
    panel.append(&head);
    panel.append(&dock);
    if let Some(moving) = transfer_progress(daemon, device) {
        moving.add_css_class("home-moving");
        panel.append(&moving);
    }
    panel
}

/// Home's body: one grid of 3 units. Row 0 is the head; then the hero
/// beside Quick; the setup pill; Notifications and Notes.
pub(super) fn body(
    win: &DesklinkWindow,
    daemon: &DaemonHandle,
    device: &DeviceView,
    head: gtk::Box,
    setup: Option<gtk::Widget>,
) -> gtk::Grid {
    let away = phone_away(device);
    let root = gtk::Grid::builder()
        .column_homogeneous(true)
        .column_spacing(12)
        .row_spacing(18)
        .css_classes(["home-bento"])
        .build();
    root.set_widget_name("home-studio");
    root.add_css_class(&super::arrangement_tag(win));
    head.set_widget_name("home-w-head");
    let mut cells = vec![head.upcast::<gtk::Widget>()];
    if !away {
        let hero = hero_tile(daemon, device);
        hero.set_widget_name("home-w-device");
        hero.set_height_request(BENTO_HEIGHT);
        let quick = quick_card(daemon, device);
        quick.set_height_request(BENTO_HEIGHT);
        cells.push(hero.upcast());
        cells.push(quick.upcast());
    }
    if !away {
        if let Some(playing) = super::media::now_playing_card(daemon, device) {
            cells.push(playing.upcast());
        } else if let Some(off) = super::media::media_off_card(device) {
            cells.push(off.upcast());
        }
    }
    if let Some(setup) = setup {
        cells.push(setup);
    }
    cells.push(notifications_card_studio(daemon, device).upcast());
    cells.push(notes_section(win, device).upcast());
    for cell in &cells {
        cell.set_hexpand(true);
        // Spare height is left at the bottom, never spread between the rows.
        cell.set_vexpand(false);
        // The two cards of a row share one height; everything else is its own
        // (the bento stays 190 px however tall the window is).
        let card = matches!(
            cell.widget_name().as_str(),
            "home-w-notifications" | "home-w-notes"
        );
        cell.set_valign(if card {
            gtk::Align::Fill
        } else {
            gtk::Align::Start
        });
        // A cell never asks for more than its share (no 2000 px requests).
        cell.set_overflow(gtk::Overflow::Hidden);
        root.attach(cell, 0, 0, 1, 1);
    }
    place(&root, 12);
    root
}

/// Home's step for a page `width` px wide: 12 (hero beside Quick), 2 (they
/// stack, the cards side by side) or 1 (everything one column); large text
/// is always 1. `current` (0 when nothing is placed) gives the hysteresis.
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

/// Puts every cell where `columns` says, in 6 units.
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
        "home-w-head",
        // Above the cards, not among them: it is what is left to do, not content.
        "finish-setup",
        "home-w-device",
        "home-w-quick",
        "home-w-media",
        "home-w-media-off",
        "home-w-notifications",
        "home-w-notes",
    ];
    let mut row = -1;
    for name in order {
        let Some(widget) = found.iter().find(|w| w.widget_name() == name) else {
            continue;
        };
        // (column, width, new row): the hero and Quick share a row when wide,
        // the cards when the page holds two columns.
        let (column, span, new_row) = match (columns, name) {
            (12, "home-w-quick") => (2, 4, false),
            (12, "home-w-device") => (0, 2, true),
            (1, _) => (0, 6, true),
            (_, "home-w-notifications") => (0, 3, true),
            (_, "home-w-notes") => (3, 3, false),
            _ => (0, 6, true),
        };
        if new_row {
            row += 1;
        }
        root.attach(widget, column, row, span, 1);
    }
}

/// Places the cells for a page `width` px wide. The layout changes only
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
    // In one column the player's three parts go under each other: side by
    // side they are wider than a narrow window.
    for card in named_widgets(root.upcast_ref(), "home-w-media") {
        if let Some(card) = card.downcast_ref::<gtk::Box>() {
            card.set_orientation(if columns == 1 {
                card.add_css_class("stacked");
                gtk::Orientation::Vertical
            } else {
                card.remove_css_class("stacked");
                gtk::Orientation::Horizontal
            });
        }
    }
    // The battery chip makes way for the name and the buttons on a narrow page.
    for chip in named_widgets(root.upcast_ref(), "home-battery") {
        chip.set_visible(columns >= 2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Wide from 840 px, two columns from 760, one under; large text is one.
    #[test]
    fn the_columns_follow_the_page_width_with_hysteresis() {
        assert_eq!(
            [1320, 840, 839, 760, 759, 0].map(|w| columns_for(w, 0, false)),
            [12, 12, 2, 2, 1, 1]
        );
        assert_eq!(columns_for(830, 12, false), 12, "held for 24 px");
        assert_eq!(columns_for(810, 12, false), 2);
        assert_eq!(columns_for(850, 2, false), 2, "taken only 24 px past");
        assert_eq!(columns_for(864, 2, false), 12);
        assert_eq!(columns_for(1320, 0, true), 1);
    }
}
