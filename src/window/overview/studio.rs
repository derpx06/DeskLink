//! Home in the Studio layout: the hero (no box, a soft glow), the round action
//! dock, then shelves of cards: Notifications, Recent files, Notes, Terminals,
//! Clipboard and Activity. A shelf is a row of cards that scrolls sideways
//! (arrow keys, wheel, Tab through the cards); on a narrow window, or with
//! large text, it is a vertical list instead.
//!
//! Sibling edges: `cards`, `widgets`, `notes_card`, `avatar`, `hero`, `tiles`.

use super::cards::{empty_note, page_button, terminals_card};
use super::*;
use crate::device_links::notes;

/// A card's width on a shelf, px.
const CARD_PX: i32 = 214;
/// The widget cards (Terminals, Clipboard, Activity) are wider.
const WIDE_CARD_PX: i32 = 340;
/// How many cards a shelf holds.
const SHOWN: usize = 8;
/// Below this width (px), a shelf is a vertical list.
pub(super) const VERTICAL_BELOW: i32 = 640;

/// A shelf: a heading with its link or button, and a row of cards.
fn shelf(
    id: &'static str,
    title: &str,
    count: Option<&str>,
    end: Option<&gtk::Widget>,
    cards: &[gtk::Widget],
) -> gtk::Box {
    let root = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .css_classes(["home-shelf"])
        .build();
    root.set_widget_name(id);
    let head = gtk::Box::builder().spacing(10).build();
    let heading = ellipsized(title, &["home-shelf-title"]);
    head.set_visible(!title.is_empty());
    heading.set_accessible_role(gtk::AccessibleRole::Heading);
    heading.update_property(&[gtk::accessible::Property::Level(2)]);
    head.append(&heading);
    if let Some(count) = count {
        let pill = text(count, &["home-count-pill"]);
        pill.set_valign(gtk::Align::Center);
        head.append(&pill);
    }
    head.append(&gtk::Box::builder().hexpand(true).build());
    if let Some(end) = end {
        end.add_css_class("dl-end-link");
        head.append(end);
    }
    root.append(&head);
    let row = gtk::Box::builder()
        .spacing(12)
        .valign(gtk::Align::Start)
        .build();
    row.set_widget_name("home-shelf-row");
    for card in cards {
        row.append(card);
    }
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Automatic)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .overlay_scrolling(true)
        .child(&row)
        .css_classes(["home-shelf-scroll"])
        .build();
    scroll.set_widget_name("home-shelf-scroll");
    root.append(&scroll);
    root
}

/// A tappable card on a shelf.
fn card_button(child: &impl IsA<gtk::Widget>, label: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .child(child)
        .css_classes(["home-shelf-card"])
        .width_request(CARD_PX)
        .valign(gtk::Align::Fill)
        .build();
    button.update_property(&[gtk::accessible::Property::Label(label)]);
    button
}

fn card_body() -> gtk::Box {
    gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(4)
        .halign(gtk::Align::Fill)
        .build()
}

/// A shelf with one friendly line (and its action) instead of cards.
fn empty_card(words: &str, action: Option<gtk::Button>) -> gtk::Widget {
    let body = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(10)
        .css_classes(["home-shelf-card", "home-shelf-empty"])
        .valign(gtk::Align::Fill)
        .build();
    body.append(&empty_note(words));
    if let Some(action) = action {
        action.set_halign(gtk::Align::Start);
        body.append(&action);
    }
    body.upcast()
}

fn notifications_shelf(win: &DesklinkWindow, device: &DeviceView) -> gtk::Box {
    let shown = crate::device_links::config::app_settings().shows_notifications(&device.id);
    let away = phone_away(device);
    let mut cards: Vec<gtk::Widget> = Vec::new();
    if shown && !device.notifications.is_empty() {
        for note in device.notifications.iter().take(SHOWN) {
            let body = card_body();
            let top = gtk::Box::builder().spacing(8).build();
            top.append(&super::avatar::avatar(note));
            let (title, dim) = crate::window::notifications::heading_parts(
                note,
                &gtk::glib::DateTime::now_local().ok(),
            );
            let words = card_body();
            words.set_hexpand(true);
            let heading = ellipsized(&title, &["heading"]);
            heading.set_xalign(0.0);
            heading.set_tooltip_text(Some(&title));
            words.append(&heading);
            let dim = ellipsized(&dim, &["dl-secondary", "caption"]);
            dim.set_xalign(0.0);
            words.append(&dim);
            top.append(&words);
            body.append(&top);
            let first = ellipsized(note.text.lines().next().unwrap_or_default(), &["dl-secondary"]);
            first.set_xalign(0.0);
            first.set_wrap(true);
            first.set_lines(2);
            first.set_tooltip_text(Some(&note.text));
            body.append(&first);
            // Reply shows on hover or focus (CSS), never when it cannot work.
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
                body.append(&reply);
            }
            let card = card_button(&body, &format!("{title}, {dim}", dim = dim.label()));
            card.set_action_name(Some("win.show-page"));
            card.set_action_target_value(Some(&"notifications".to_variant()));
            cards.push(card.upcast());
        }
    } else if shown {
        cards.push(empty_card(
            &format!("{}'s notifications show up here.", device.name),
            None,
        ));
    } else {
        let turn_on = button(ButtonKind::Tonal, "Turn on", None);
        turn_on.set_action_name(Some("win.show-page"));
        turn_on.set_action_target_value(Some(&"settings".to_variant()));
        cards.push(empty_card(
            &format!("Notifications from {} are turned off.", device.name),
            Some(turn_on),
        ));
    }
    let count = (shown && !device.notifications.is_empty())
        .then(|| format!("{} new", device.notifications.len()));
    let link = page_button("View all", "notifications");
    let root = shelf(
        "home-w-notifications",
        "Notifications",
        count.as_deref(),
        Some(link.upcast_ref()),
        &cards,
    );
    root.add_css_class("home-card-notifications");
    if shown && !device.feature_transport_ready {
        root.add_css_class("stale");
    }
    let _ = win;
    root
}

/// A file's preview: the picture itself when it is a small image, else a
/// tinted tile with the type's glyph.
fn thumb(file: &crate::window::bucket::RecentFile) -> gtk::Widget {
    let frame = gtk::Box::builder()
        .height_request(96)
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
        if let Ok(pixbuf) = gtk::gdk_pixbuf::Pixbuf::from_file_at_scale(&file.path, 420, 200, true)
        {
            let picture = gtk::Picture::for_paintable(&gtk::gdk::Texture::for_pixbuf(&pixbuf));
            picture.set_content_fit(gtk::ContentFit::Cover);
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

fn files_shelf(device: &DeviceView) -> gtk::Box {
    let mut cards: Vec<gtk::Widget> = Vec::new();
    let recent = crate::window::bucket::recent_files(device, SHOWN);
    let on = recent.is_some();
    match recent {
        Some(files) if !files.is_empty() => {
            for file in &files {
                let body = card_body();
                body.append(&thumb(file));
                let name = ellipsized(&file.name, &["heading"]);
                name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
                name.set_xalign(0.0);
                name.set_tooltip_text(Some(&file.name));
                body.append(&name);
                let sub = ellipsized(&file.subtitle, &["dl-secondary", "caption"]);
                sub.set_xalign(0.0);
                sub.set_tooltip_text(Some(&file.subtitle));
                body.append(&sub);
                let card = card_button(&body, &format!("{}, {}", file.name, file.subtitle));
                card.set_action_name(Some("win.show-page"));
                card.set_action_target_value(Some(&"files".to_variant()));
                cards.push(card.upcast());
            }
        }
        Some(_) => cards.push(empty_card("Drop files here to put them in the Bucket.", None)),
        None => {
            let set_up = button(ButtonKind::Tonal, "Set up Files", None);
            set_up.set_action_name(Some("win.show-page"));
            set_up.set_action_target_value(Some(&"files".to_variant()));
            cards.push(empty_card(
                &format!("Share anything with {} in one place.", device.name),
                Some(set_up),
            ));
        }
    }
    let end = on.then(|| page_button("Open Files", "files"));
    let root = shelf(
        "home-w-files",
        "Recent files",
        None,
        end.as_ref().map(|b| b.upcast_ref()),
        &cards,
    );
    root.add_css_class("home-card-files");
    root
}

fn notes_shelf(win: &DesklinkWindow, device: &DeviceView) -> gtk::Box {
    let all = notes::notes();
    let mut cards: Vec<gtk::Widget> = Vec::new();
    for note in all.iter().take(SHOWN) {
        let body = card_body();
        let title = ellipsized(&note.label(), &["heading"]);
        title.set_xalign(0.0);
        title.set_tooltip_text(Some(&note.label()));
        body.append(&title);
        let preview = crate::window::notes::preview_of(note);
        if !preview.is_empty() {
            let detail = ellipsized(&preview, &["dl-secondary"]);
            detail.set_xalign(0.0);
            detail.set_wrap(true);
            detail.set_lines(2);
            detail.set_tooltip_text(Some(&preview));
            body.append(&detail);
        }
        let age = text(
            &crate::window::notes::modified_words(note.modified),
            &["dl-secondary", "caption"],
        );
        age.set_xalign(0.0);
        body.append(&age);
        let card = card_button(&body, &format!("Open the note {}", note.label()));
        let (window, id) = (win.downgrade(), note.id.clone());
        card.connect_clicked(move |_| {
            if let Some(window) = window.upgrade() {
                window.open_note(&id);
            }
        });
        cards.push(card.upcast());
    }
    if all.is_empty() {
        cards.push(empty_card("No notes yet. Start one and it shows here.", None));
    } else if phone_away(device) {
        cards.push(empty_card(
            &format!("Notes sync with {} when it is back.", device.name),
            None,
        ));
    }
    let new = button(ButtonKind::Tonal, "New note", Some("desklink-add-symbolic"));
    new.set_widget_name("home-new-note");
    let window = win.downgrade();
    new.connect_clicked(move |_| {
        if let Some(window) = window.upgrade() {
            window.new_note();
        }
    });
    let root = shelf(
        "home-w-notes",
        "Notes",
        None,
        Some(new.upcast_ref()),
        &cards,
    );
    root.add_css_class("home-card-notes");
    root
}

/// A widget card (Terminals, Clipboard, Activity) on a shelf, at its width.
fn widget_on_shelf(card: gtk::Box) -> gtk::Widget {
    card.set_width_request(WIDE_CARD_PX);
    card.set_valign(gtk::Align::Fill);
    card.set_hexpand(false);
    card.set_halign(gtk::Align::Start);
    card.upcast()
}

/// Everything under the hero: the dock and the shelves.
pub(super) fn body(
    win: &DesklinkWindow,
    daemon: &DaemonHandle,
    device: &DeviceView,
) -> gtk::Box {
    let away = phone_away(device);
    let root = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(28)
        .build();
    root.set_widget_name("home-shelves");
    if !away {
        root.append(&tiles(daemon, device));
    }
    root.append(&notifications_shelf(win, device));
    root.append(&files_shelf(device));
    root.append(&notes_shelf(win, device));
    // The widget cards carry their own headings: one row, no shelf title.
    let mut cards = vec![widget_on_shelf(terminals_card(win, device))];
    if !away {
        if desktop_sends(crate::device_links::packet::PACKET_TYPE_CLIPBOARD) {
            cards.push(widget_on_shelf(clipboard_card(device)));
        }
        cards.push(widget_on_shelf(activity_widget(daemon, device)));
    }
    root.append(&shelf("home-w-terminals", "", None, None, &cards));
    root
}

/// Shelves are rows of cards that scroll sideways; narrow (or with large
/// text) they are vertical lists. Only a change of state touches anything.
pub(in crate::window) fn relayout(root: &gtk::Box, width: i32, large: bool) {
    let vertical = large || width < VERTICAL_BELOW;
    if root.has_css_class("vertical") == vertical && root.has_css_class("laid") {
        return;
    }
    root.add_css_class("laid");
    if vertical {
        root.add_css_class("vertical");
    } else {
        root.remove_css_class("vertical");
    }
    for scroll in named_widgets(root.upcast_ref(), "home-shelf-scroll") {
        let Some(scroll) = scroll.downcast_ref::<gtk::ScrolledWindow>() else {
            continue;
        };
        scroll.set_hscrollbar_policy(if vertical {
            gtk::PolicyType::Never
        } else {
            gtk::PolicyType::Automatic
        });
        if let Some(row) = scroll
            .child()
            .and_then(|c| c.first_child())
            .and_downcast::<gtk::Box>()
        {
            row.set_orientation(if vertical {
                gtk::Orientation::Vertical
            } else {
                gtk::Orientation::Horizontal
            });
            let mut card = row.first_child();
            while let Some(c) = card {
                card = c.next_sibling();
                c.set_width_request(if vertical {
                    -1
                } else if c.has_css_class("home-widget") {
                    WIDE_CARD_PX
                } else {
                    CARD_PX
                });
            }
        }
    }
}
