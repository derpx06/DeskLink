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
const NOTIF_PX: i32 = 380;
const NOTIF_WIDE_PX: i32 = 440;
/// The page width from which the notifications sit beside the hero, and
/// from which the first row is side by side; Recent files and Notes stay side
/// by side (7 + 5) down to `TWO_FROM`, under it one column.
pub(super) const SIDE_FROM: i32 = 1100;
pub(super) const TWO_FROM: i32 = 840;
/// How many notification rows, files and notes the cards hold.
const NOTIFS: usize = 5;
const FILES: usize = 3;
const NOTES: usize = 3;

/// A file's preview: the picture itself when it is a small image, else a
/// tinted tile with the type's glyph.
fn thumb(file: &crate::window::bucket::RecentFile) -> gtk::Widget {
    let frame = gtk::Box::builder()
        .height_request(72)
        .css_classes(["home-thumb"])
        .overflow(gtk::Overflow::Hidden)
        .build();
    let is_image = file
        .path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| {
            matches!(
                e.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp"
            )
        });
    let small = std::fs::metadata(&file.path).is_ok_and(|m| m.len() < 12 << 20);
    if is_image && small {
        if let Ok(pixbuf) = gtk::gdk_pixbuf::Pixbuf::from_file_at_scale(&file.path, 160, 120, true)
        {
            let picture = gtk::Picture::for_paintable(&gtk::gdk::Texture::for_pixbuf(&pixbuf));
            picture.set_content_fit(gtk::ContentFit::Cover);
            picture.set_can_shrink(true);
            picture.set_height_request(72);
            picture.set_hexpand(true);
            picture.set_accessible_role(gtk::AccessibleRole::Presentation);
            frame.append(&picture);
            return frame.upcast();
        }
    }
    let icon = if file.dir {
        "desklink-folder-symbolic".to_string()
    } else {
        let kind = gtk::gio::content_type_guess(Some(&file.name), &[]).0;
        gtk::gio::content_type_get_symbolic_icon(&kind)
            .downcast::<gtk::gio::ThemedIcon>()
            .ok()
            .and_then(|icon| icon.names().first().map(|n| n.to_string()))
            .unwrap_or_else(|| "desklink-folder-symbolic".to_string())
    };
    frame.add_css_class("home-thumb-tile");
    frame.append(
        &gtk::Image::builder()
            .icon_name(&icon)
            .hexpand(true)
            .halign(gtk::Align::Center)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build(),
    );
    frame.upcast()
}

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
            // Three to a line; under their width they wrap, never overflow.
            let row = gtk::FlowBox::builder()
                .selection_mode(gtk::SelectionMode::None)
                .homogeneous(true)
                .min_children_per_line(1)
                .max_children_per_line(3)
                .column_spacing(10)
                .row_spacing(10)
                .build();
            row.set_widget_name("home-file-tiles");
            for file in &files {
                let tile = card_body();
                tile.append(&thumb(file));
                let name = ellipsized(&file.name, &["heading"]);
                name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
                name.set_xalign(0.0);
                name.set_tooltip_text(Some(&file.name));
                tile.append(&name);
                let sub = ellipsized(&file.subtitle, &["dl-secondary", "caption"]);
                sub.set_xalign(0.0);
                sub.set_tooltip_text(Some(&file.subtitle));
                tile.append(&sub);
                let open = gtk::Button::builder()
                    .child(&tile)
                    .css_classes(["home-file-card"])
                    .build();
                open.update_property(&[gtk::accessible::Property::Label(&format!(
                    "{}, {}",
                    file.name, file.subtitle
                ))]);
                open.set_action_name(Some("win.show-page"));
                open.set_action_target_value(Some(&"files".to_variant()));
                row.append(&open);
                if let Some(child) = open.parent() {
                    child.set_focusable(false);
                }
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
            icon: "desklink-folder-symbolic",
            tone: "blue",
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
        .spacing(4)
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
            .css_classes(["home-note"])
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
            icon: "desklink-edit-note-symbolic",
            tone: "amber",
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

/// With more than one paired phone, a small chip over the hero ("Pixel 9 ▾")
/// that lists the others and switches to one.
fn switcher_chip(
    win: &DesklinkWindow,
    daemon: &DaemonHandle,
    device: &DeviceView,
) -> Option<gtk::MenuButton> {
    let others: Vec<DeviceView> = daemon
        .devices()
        .into_iter()
        .filter(|other| other.trusted && other.id != device.id)
        .collect();
    if others.is_empty() {
        return None;
    }
    let list = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(4)
        .build();
    let popover = gtk::Popover::builder()
        .child(&list)
        .css_classes(["dl-popover"])
        .build();
    for other in others {
        let pick = button(ButtonKind::Text, &other.name, None);
        let (window, id, popover) = (win.downgrade(), other.id.clone(), popover.downgrade());
        pick.connect_clicked(move |_| {
            if let Some(popover) = popover.upgrade() {
                popover.popdown();
            }
            if let Some(window) = window.upgrade() {
                window.show_device(&id);
            }
        });
        list.append(&pick);
    }
    let face = gtk::Box::builder().spacing(6).build();
    face.append(&ellipsized(&device.name, &["dl-secondary"]));
    face.append(
        &gtk::Image::builder()
            .icon_name("desklink-expand-more-symbolic")
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build(),
    );
    let chip = gtk::MenuButton::builder()
        .child(&face)
        .popover(&popover)
        .halign(gtk::Align::Start)
        .tooltip_text("Switch phone")
        .css_classes(["flat", "home-switcher"])
        .build();
    chip.update_property(&[gtk::accessible::Property::Label("Switch phone")]);
    Some(chip)
}

/// The page under the call, banners and strips: row one (the hero, the
/// notifications beside it), the dock, row two (Recent files and Notes), and
/// the Terminals card across the bottom.
pub(super) fn body(
    win: &DesklinkWindow,
    daemon: &DaemonHandle,
    device: &DeviceView,
    hero: gtk::Box,
) -> gtk::Box {
    let away = phone_away(device);
    let root = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(24)
        .build();
    root.set_widget_name("home-studio");
    root.add_css_class(&super::arrangement_tag(win));
    let top = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(24)
        .build();
    top.set_widget_name("home-top");
    let left = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(16)
        .hexpand(true)
        .build();
    hero.set_vexpand(false);
    if let Some(chip) = switcher_chip(win, daemon, device) {
        left.append(&chip);
    }
    left.append(&hero);
    top.append(&left);
    let notifications = notifications_card_studio(daemon, device);
    // As tall as the hero; more rows than fit scroll inside it.
    notifications.set_valign(gtk::Align::Fill);
    top.append(&notifications);
    // The first row may be wider than the window for a moment (it is built
    // for the size it had, and built again when the size crosses a width): it
    // is clipped then, not allowed to hold the window open.
    let clip = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::External)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_width(true)
        .propagate_natural_height(true)
        .child(&top)
        .build();
    root.append(&clip);
    if !away {
        let dock = tiles(daemon, device);
        dock.set_halign(gtk::Align::Center);
        root.append(&dock);
        // A transfer that is running: one slim line under the dock.
        if let Some(moving) = transfer_progress(daemon, device) {
            moving.add_css_class("home-moving");
            // At most 420 px wide, never wider than the page (a fixed width
            // would hold a narrow window open).
            let clamp = adw::Clamp::builder()
                .maximum_size(420)
                .tightening_threshold(420)
                .child(&moving)
                .build();
            root.append(&clamp);
        }
    }
    let row = gtk::Grid::builder()
        .column_homogeneous(true)
        .column_spacing(16)
        .row_spacing(16)
        .hexpand(true)
        .build();
    row.set_widget_name("home-row2");
    let files = files_section(device);
    let notes = notes_section(win, device);
    for card in [&files, &notes] {
        card.set_vexpand(true);
        card.set_valign(gtk::Align::Fill);
        card.set_hexpand(true);
        row.attach(card, 0, 0, 1, 1);
    }
    root.append(&row);
    let terminals = terminals_card(win, device);
    terminals.set_widget_name("home-w-terminals");
    terminals.set_hexpand(true);
    root.append(&terminals);
    root
}

/// Home's column step for a page `width` px wide: 12 (Recent files and Notes
/// side by side, the notifications beside the hero), 2 or 1; large text is
/// always 1. `current` (0 when nothing is placed) gives the hysteresis.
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

/// Places the rows for a page `width` px wide: Recent files and Notes as 7 + 5
/// of twelve columns from `TWO_FROM`, else one; the notifications sit beside
/// the hero from `SIDE_FROM` and stack under it below. The layout changes
/// only 24 px past a threshold (`ui_kit::grid::step_columns`).
pub(in crate::window) fn relayout(root: &gtk::Box, width: i32, large: bool) {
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
    if let Some(top) = named_widgets(root.upcast_ref(), "home-top")
        .into_iter()
        .next()
        .and_downcast::<gtk::Box>()
    {
        let side = columns == 12;
        top.set_orientation(if side {
            gtk::Orientation::Horizontal
        } else {
            gtk::Orientation::Vertical
        });
        if let Some(card) = top.last_child() {
            // 380 px, up to 440 on a wide window, but never more than what is
            // left beside a hero of about 640 px (a card that wants more
            // would push the window wider than it is).
            card.set_width_request(if side {
                (width - 64 - 24 - 640).clamp(NOTIF_PX - 100, NOTIF_WIDE_PX)
            } else {
                -1
            });
            card.set_halign(gtk::Align::Fill);
            card.set_hexpand(!side);
        }
    }
    // How many file tiles fit a line: about 190 px each in the card's width.
    for tiles in named_widgets(root.upcast_ref(), "home-file-tiles") {
        if let Some(tiles) = tiles.downcast_ref::<gtk::FlowBox>() {
            let card = if columns == 1 {
                width - 24
            } else {
                width * 7 / 12
            };
            tiles.set_max_children_per_line(((card - 56) / 190).clamp(1, 3) as u32);
        }
    }
    if let Some(grid) = named_widgets(root.upcast_ref(), "home-row2")
        .into_iter()
        .next()
        .and_downcast::<gtk::Grid>()
    {
        let mut cells = Vec::new();
        let mut child = grid.first_child();
        while let Some(widget) = child {
            child = widget.next_sibling();
            cells.push(widget);
        }
        for cell in &cells {
            grid.remove(cell);
        }
        grid.set_column_homogeneous(true);
        for (index, cell) in cells.iter().enumerate() {
            let index = index as i32;
            match columns {
                // Recent files 1.4 : Notes 1 (7 + 5 of twelve).
                12 | 2 => grid.attach(cell, [0, 7][index as usize], 0, [7, 5][index as usize], 1),
                _ => grid.attach(cell, 0, index, 1, 1),
            }
        }
    }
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
