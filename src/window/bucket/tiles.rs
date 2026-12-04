//! The Bucket's list: which items are drawn, each row with its state and
//! menu, renaming and opening an item.
//!
//! Sibling edges: `browse` (selection, tiles drawn), `live` (progress).

use super::*;

/// "Showing 300 of 1,204. The rest are in the folder on this computer." once
/// a level has more items than are drawn.
pub(super) fn more_note(count: usize) -> Option<String> {
    (count > MAX_TILES).then(|| {
        format!(
            "Showing {MAX_TILES} of {count}. The rest are in the Bucket folder on this computer; \
             put them in folders to see them here."
        )
    })
}

/// What every row and tile of one level shares.
pub(super) struct Level {
    pub(super) root: PathBuf,
    pub(super) files: Rc<Vec<LoggedFile>>,
    pub(super) view: PairView,
    pub(super) device: DeviceView,
    /// Rows of a search: they say which folder each is in.
    pub(super) flat: bool,
}

impl Level {
    pub(super) fn new(items: &[Item], view: &PairView, device: &DeviceView, flat: bool) -> Self {
        let root = view.pair.root.clone();
        // What the viewer can page through: this level's files.
        let files = Rc::new(
            items
                .iter()
                .filter(|item| item.state != ItemState::Receiving && !item.dir)
                .map(|item| LoggedFile {
                    ts: (item.mtime / 1000).max(0) as u64,
                    device_id: device.id.clone(),
                    device_name: device.name.clone(),
                    name: item.path.clone(),
                    path: root.join(&item.path),
                    size: item.size,
                    incoming: item.from == Side::Phone,
                })
                .collect(),
        );
        Self {
            root,
            files,
            view: view.clone(),
            device: device.clone(),
            flat,
        }
    }
}

/// The table: its head (select all, sortable columns) over one row per
/// item, in one rounded panel.
pub(super) fn table(win: &DesklinkWindow, items: &[Item], level: &Level, sort: Sort) -> gtk::Box {
    let panel = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["bucket-panel"])
        .build();
    panel.append(&table_head(sort));
    let list = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["files-list", "compact"])
        .build();
    list.set_widget_name("bucket-list");
    list.update_property(&[gtk::accessible::Property::Label("Bucket items")]);
    for item in items.iter().take(MAX_TILES) {
        list.append(&row(win, item, level));
    }
    panel.append(&list);
    panel
}

/// Name, Last modified and Size: each a button that sorts by it (a second
/// click flips it), the sorted one with an arrow.
fn table_head(sort: Sort) -> gtk::Box {
    let head = gtk::Box::builder()
        .spacing(12)
        .css_classes(["bucket-head"])
        .build();
    let check = gtk::Box::builder()
        .valign(gtk::Align::Center)
        .css_classes(["files-check"])
        .tooltip_text("Select all")
        .build();
    check.append(&gtk::Image::from_icon_name("desklink-check-symbolic"));
    check.update_property(&[gtk::accessible::Property::Label("Select all")]);
    check.set_accessible_role(gtk::AccessibleRole::Checkbox);
    let click = gtk::GestureClick::builder().button(1).build();
    click.connect_pressed(|_, _, _, _| {
        let all = BROWSE.with(|browse| {
            let browse = browse.borrow();
            !browse.order.is_empty() && browse.selected.len() >= browse.order.len()
        });
        if all {
            clear_selection();
        } else {
            BROWSE.with(|browse| browse.borrow_mut().select_all());
            refresh_selection();
        }
    });
    check.add_controller(click);
    BROWSE.with(|browse| browse.borrow_mut().head_check = Some(check.downgrade()));
    head.append(&check);
    // The icon column.
    head.append(&gtk::Box::builder().width_request(28).build());
    let column = |key: SortKey, label: &str| {
        let content = gtk::Box::builder()
            .spacing(4)
            .halign(if key == SortKey::Size {
                gtk::Align::End
            } else {
                gtk::Align::Start
            })
            .build();
        content.append(&gtk::Label::new(Some(label)));
        let active = sort.key == key;
        if active {
            content.append(&ui_kit::icon(
                if sort.descending {
                    "desklink-arrow-downward-symbolic"
                } else {
                    "desklink-arrow-upward-symbolic"
                },
                14,
            ));
        }
        let button = gtk::Button::builder()
            .child(&content)
            .css_classes(["bucket-col"])
            .build();
        if active {
            button.add_css_class("sorted");
        }
        button.update_property(&[gtk::accessible::Property::Label(&format!(
            "Sort by {label}{}",
            if active {
                if sort.descending {
                    ", sorted descending"
                } else {
                    ", sorted ascending"
                }
            } else {
                ""
            }
        ))]);
        button.connect_clicked(move |_| choose_sort(key));
        button
    };
    let name = column(SortKey::Name, "Name");
    name.set_hexpand(true);
    name.set_halign(gtk::Align::Start);
    head.append(&name);
    let modified = column(SortKey::Modified, "Last modified");
    modified.set_width_request(150);
    modified.set_halign(gtk::Align::Start);
    modified.set_widget_name("files-modified");
    head.append(&modified);
    let size = column(SortKey::Size, "Size");
    size.set_width_request(88);
    size.set_halign(gtk::Align::End);
    head.append(&size);
    // Where the row's menu is.
    head.append(&gtk::Box::builder().width_request(32).build());
    head
}

/// "From Pixel 9" / "From this computer".
pub(super) fn from_words(item: &Item, device: &DeviceView) -> String {
    match item.from {
        Side::Phone => format!("From {}", device.name),
        Side::Desk => "From this computer".to_string(),
    }
}

/// "Yesterday 18:32": when an item changed.
fn modified_words(item: &Item) -> String {
    glib::DateTime::from_unix_local(item.mtime / 1000)
        .ok()
        .zip(glib::DateTime::now_local().ok())
        .map(|(when, now)| crate::window::transfers::when_words(&now, &when))
        .unwrap_or_default()
}

/// A rounded square in the kind's tint with its glyph (`size` px).
pub(super) fn tint_icon(path: &str, dir: bool, size: i32, tint: &str) -> gtk::Box {
    let square = gtk::Box::builder()
        .valign(gtk::Align::Center)
        .halign(gtk::Align::Center)
        .hexpand(false)
        .width_request(size)
        .height_request(size)
        .css_classes(["bucket-ico".to_string(), format!("dl-tint-{tint}")])
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    square.append(
        &gtk::Image::builder()
            .icon_name(if dir {
                "desklink-folder-symbolic"
            } else {
                crate::window::transfers::glyph_for(path)
            })
            .pixel_size(size * 5 / 9)
            .hexpand(true)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build(),
    );
    square
}

/// The item as shown: a folder's state rolls up from what is inside it.
fn shown_item(item: &Item, view: &PairView) -> Item {
    let mut shown = item.clone();
    if shown.dir {
        let below = format!("{}/", item.path);
        shown.state = folders::rollup(
            view.items
                .iter()
                .filter(|other| other.path.starts_with(&below))
                .map(|other| other.state),
        );
    }
    shown
}

/// "3 items" / "2.4 MiB": the size column.
fn size_text(item: &Item, view: &PairView) -> String {
    if item.dir {
        match folders::totals(&view.items, &item.path).0 {
            1 => "1 item".to_string(),
            count => format!("{count} items"),
        }
    } else {
        crate::bucket_progress::size_words(item.size)
    }
}

/// What an item is doing, under its name, only when that is news: a bar that
/// is kept current while it moves, or why it waits.
fn status_lines(words: &gtk::Box, item: &Item, device: &DeviceView) {
    if item.dir {
        // Everything moving inside it, added up; nothing said when idle.
        let line = ellipsized("", &["dl-secondary", "numeric"]);
        line.set_visible(false);
        words.append(&line);
        let bar = thin_bar(&format!("Progress of {}", leaf(&item.path)));
        bar.set_margin_top(2);
        bar.set_visible(false);
        words.append(&bar);
        watch(Live::Folder {
            device: device.id.clone(),
            prefix: item.path.clone(),
            idle: String::new(),
            line: line.downgrade(),
            bar: bar.downgrade(),
        });
    } else if matches!(item.state, ItemState::Sending | ItemState::Receiving) {
        // "340 MB of 1.2 GiB · 2 min left" and a bar.
        let line = ellipsized("Waiting…", &["dl-secondary", "numeric"]);
        words.append(&line);
        let bar = thin_bar(&format!("Progress of {}", leaf(&item.path)));
        bar.set_margin_top(2);
        words.append(&bar);
        watch(Live::Tile {
            device: device.id.clone(),
            path: item.path.clone(),
            incoming: item.state == ItemState::Receiving,
            line: line.downgrade(),
            bar: bar.downgrade(),
        });
    } else if matches!(
        item.state,
        ItemState::Waiting | ItemState::Conflict | ItemState::Failed
    ) {
        let line = ellipsized(&state_words(item, device), &["dl-secondary"]);
        if matches!(item.state, ItemState::Conflict | ItemState::Failed) {
            line.add_css_class("files-conflict");
        }
        words.append(&line);
    }
}

/// A small mark of where an item is in the sync, with its words as the
/// tooltip: check (synced), arrows (moving), clock (waiting), alert (failed).
pub(super) fn sync_badge(item: &Item, device: &DeviceView) -> gtk::Image {
    let (icon, class) = match item.state {
        ItemState::Synced => ("desklink-check-circle-symbolic", "synced"),
        ItemState::Sending | ItemState::Receiving => ("desklink-directory-sync-symbolic", "moving"),
        ItemState::Waiting => ("desklink-schedule-symbolic", "waiting"),
        ItemState::Failed => ("desklink-warning-symbolic", "failed"),
        ItemState::Conflict => ("desklink-warning-symbolic", "failed"),
    };
    let badge = gtk::Image::builder()
        .icon_name(icon)
        .pixel_size(16)
        .valign(gtk::Align::Center)
        .css_classes(["bucket-badge", class])
        .tooltip_text(match item.state {
            ItemState::Synced => format!("On {} too", device.name),
            _ => {
                let words = state_words(item, device);
                format!("{}{}", words[..1].to_uppercase(), &words[1..])
            }
        })
        .build();
    badge.update_property(&[gtk::accessible::Property::Label(&state_words(item, device))]);
    badge
}

/// The selection mark: a box that shows a tick when chosen.
fn check_box() -> gtk::Box {
    let check = gtk::Box::builder()
        .valign(gtk::Align::Center)
        .css_classes(["files-check"])
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    check.append(&gtk::Image::from_icon_name("desklink-check-symbolic"));
    check
}

/// One item as a table row: select mark, tinted icon, name (and under it
/// what it is doing, or the folder it is in on a search), when it changed,
/// size, and its menu on hover or focus. A folder opens on a click; a file
/// whose copy here is gone is muted and offers "Remove from list".
fn row(win: &DesklinkWindow, item: &Item, level: &Level) -> gtk::Overlay {
    if let Some(naming) = inline(item, level, true) {
        return naming;
    }
    let path = level.root.join(&item.path);
    let item = &shown_item(item, &level.view);
    let gone = is_gone(item, std::fs::symlink_metadata(&path).is_ok());
    let content = gtk::Box::builder().spacing(12).build();
    let check = check_box();
    content.append(&check);
    content.append(&tint_icon(
        &item.path,
        item.dir,
        28,
        tint_for(&item.path, item.dir),
    ));
    let words = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(1)
        .hexpand(true)
        .valign(gtk::Align::Center)
        .build();
    let name = ellipsized(leaf(&item.path), &["files-name"]);
    name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    words.append(&name);
    let place = folders::parent_of(&item.path);
    if gone {
        words.append(&ellipsized(
            "Moved or deleted on this computer",
            &["dl-secondary"],
        ));
    } else {
        status_lines(&words, item, &level.device);
        if level.flat && !place.is_empty() {
            words.append(&ellipsized(&format!("in {place}"), &["dl-secondary"]));
        }
    }
    content.append(&words);
    let modified = text(
        &modified_words(item),
        &["dl-secondary", "numeric", "files-modified"],
    );
    modified.set_xalign(0.0);
    modified.set_valign(gtk::Align::Center);
    modified.set_width_request(150);
    modified.set_ellipsize(gtk::pango::EllipsizeMode::End);
    // The layout pass hides it on a narrow window.
    modified.set_widget_name("files-modified");
    content.append(&modified);
    if !item.dir && !gone {
        content.append(&sync_badge(item, &level.device));
    }
    let size = size_text(item, &level.view);
    let size_label = crate::window::transfers::size_cell(&size);
    size_label.set_width_request(88);
    content.append(&size_label);
    // The room the menu takes at the row's end.
    content.append(&gtk::Box::builder().width_request(32).build());
    let meta = if item.dir {
        format!(
            "{size}, {}",
            crate::bucket_progress::size_words(folders::totals(&level.view.items, &item.path).1)
        )
    } else {
        format!("{size}, {}", from_words(item, &level.device))
    };
    let button = gtk::Button::builder()
        .child(&content)
        .css_classes(["files-li"])
        .tooltip_text(&item.path)
        .build();
    button.update_property(&[gtk::accessible::Property::Label(&format!(
        "{}, {}{}, {}",
        leaf(&item.path),
        if item.dir { "folder, " } else { "" },
        meta,
        if gone {
            "moved or deleted on this computer".to_string()
        } else {
            state_words(item, &level.device)
        }
    ))]);
    let overlay = gtk::Overlay::builder()
        .child(&button)
        .css_classes(["files-item"])
        .build();
    attach(
        win, &overlay, &button, &check, item, &path, level, gone, true,
    );
    overlay
}

/// A tile: a picture (or the kind's tinted glyph) over the name and what it
/// is; the menu is always at its corner. `selectable` tiles (the grid) have
/// a select mark; "Recently used" ones only open.
pub(super) fn tile(
    win: &DesklinkWindow,
    item: &Item,
    level: &Level,
    width: i32,
    selectable: bool,
) -> gtk::Overlay {
    if let Some(naming) = inline(item, level, false) {
        return naming;
    }
    let path = level.root.join(&item.path);
    let item = &shown_item(item, &level.view);
    let gone = is_gone(item, std::fs::symlink_metadata(&path).is_ok());
    // `width` 0 is a grid card: it fills its column, a folder is a tinted
    // folder tile and the select mark shows on hover, focus or when chosen.
    let fluid = width == 0;
    // One folder tint everywhere (Recently used and the grid).
    let tint = if item.dir {
        "blue"
    } else {
        tint_for(&item.path, false)
    };
    let preview = crate::window::transfers::card_tile();
    preview.remove_css_class("files-thumb-clip");
    preview.add_css_class("bucket-tile-preview");
    preview.add_css_class(&format!("dl-tint-{tint}"));
    if let Some(base) = preview.child() {
        if fluid {
            base.set_size_request(-1, 112);
            base.set_hexpand(true);
        } else {
            base.set_size_request(width, width * 3 / 4);
            base.set_hexpand(false);
        }
    }
    let kind = crate::thumbnails::kind_of(&path);
    let key = std::fs::metadata(&path).ok().and_then(|metadata| {
        Some(crate::thumbnails::cache_key(
            &path,
            metadata.modified().ok()?,
            metadata.len(),
        ))
    });
    let media = matches!(
        kind,
        crate::thumbnails::FileKind::Image
            | crate::thumbnails::FileKind::Video
            | crate::thumbnails::FileKind::Pdf
    );
    if gone {
        // "Remove from list" sits where the picture would be.
    } else if item.dir || !media || item.state == ItemState::Receiving {
        preview.add_overlay(
            &gtk::Image::builder()
                .icon_name(if item.dir {
                    "desklink-folder-symbolic"
                } else {
                    crate::window::transfers::glyph_for(&item.path)
                })
                .pixel_size(36)
                .halign(gtk::Align::Center)
                .valign(gtk::Align::Center)
                .accessible_role(gtk::AccessibleRole::Presentation)
                .build(),
        );
    } else {
        crate::window::transfers::fill_preview(&preview, key.as_deref(), &path, &item.path, kind);
    }
    if !item.dir && !gone && fluid {
        let badge = sync_badge(item, &level.device);
        badge.set_halign(gtk::Align::End);
        badge.set_valign(gtk::Align::Start);
        badge.set_margin_top(6);
        badge.set_margin_end(6);
        preview.add_overlay(&badge);
    }
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(2)
        .width_request(if fluid { 168 } else { width })
        .build();
    content.append(&preview);
    let name = ellipsized(leaf(&item.path), &["files-name", "bucket-tile-name"]);
    name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    name.set_margin_top(6);
    name.set_max_width_chars(14);
    content.append(&name);
    let sub = if gone {
        "Moved or deleted".to_string()
    } else if item.dir {
        let place = folders::parent_of(&item.path);
        if place.is_empty() {
            size_text(item, &level.view)
        } else {
            format!("{} · in {place}", size_text(item, &level.view))
        }
    } else if fluid {
        format!(
            "{} · {}",
            size_text(item, &level.view),
            modified_words(item)
        )
    } else {
        format!(
            "{} · {}",
            type_label(&item.path),
            size_text(item, &level.view)
        )
    };
    let sub_line = ellipsized(&sub, &["dl-secondary", "numeric"]);
    sub_line.set_max_width_chars(14);
    content.append(&sub_line);
    // Progress or conflict still show under it.
    if !gone && (item.dir || item.state != ItemState::Synced) {
        let extra = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .build();
        status_lines(&extra, item, &level.device);
        // What they say later (progress) must not widen the tile.
        let mut child = extra.first_child();
        while let Some(next) = child {
            if let Some(label) = next.downcast_ref::<gtk::Label>() {
                label.set_max_width_chars(14);
            }
            child = next.next_sibling();
        }
        content.append(&extra);
    }
    let button = gtk::Button::builder()
        .child(&content)
        .css_classes(["files-cardbtn", "bucket-tile"])
        .tooltip_text(&item.path)
        .build();
    button.update_property(&[gtk::accessible::Property::Label(&format!(
        "{}, {}{}",
        leaf(&item.path),
        if item.dir { "folder, " } else { "" },
        sub
    ))]);
    let overlay = gtk::Overlay::builder()
        .child(&button)
        .css_classes(["files-item", "bucket-tile-box"])
        .halign(if fluid {
            gtk::Align::Fill
        } else {
            gtk::Align::Start
        })
        // A progress bar inside would make it expand and leave a gap after it.
        .hexpand(fluid)
        .build();
    let check = check_box();
    if selectable {
        check.set_halign(gtk::Align::Start);
        check.set_valign(gtk::Align::Start);
        check.set_margin_top(16);
        check.set_margin_start(16);
        check.add_css_class("tile-check");
        overlay.add_overlay(&check);
    }
    attach(
        win, &overlay, &button, &check, item, &path, level, gone, selectable,
    );
    overlay
}

/// What a click, a key, a drag and the menu do to one item.
#[allow(clippy::too_many_arguments)]
fn attach(
    win: &DesklinkWindow,
    overlay: &gtk::Overlay,
    button: &gtk::Button,
    check: &gtk::Box,
    item: &Item,
    path: &Path,
    level: &Level,
    gone: bool,
    selectable: bool,
) {
    let device = &level.device;
    if gone {
        overlay.add_css_class("missing");
    }
    if selectable {
        BROWSE.with(|browse| {
            browse.borrow_mut().tiles.push(TileRef {
                path: item.path.clone(),
                button: button.downgrade(),
                check: check.downgrade(),
            });
        });
    }
    // The widget at the item's end that has its own click: the menu, or
    // "Remove from list".
    let action: gtk::Widget = if gone {
        let remove = ui_kit::button(ButtonKind::Text, "Remove from list", None);
        remove.set_halign(gtk::Align::End);
        remove.set_valign(gtk::Align::Center);
        if overlay.has_css_class("bucket-tile-box") {
            // Where the picture would be.
            remove.set_halign(gtk::Align::Center);
            remove.set_valign(gtk::Align::Start);
            remove.set_margin_top(45);
        }
        remove.add_css_class("bucket-remove-gone");
        remove.update_property(&[gtk::accessible::Property::Label(&format!(
            "Remove {} from the list",
            leaf(&item.path)
        ))]);
        let (id, rel) = (device.id.clone(), item.path.clone());
        remove.connect_clicked(move |_| {
            crate::window::folder_queued(folders::remove_items(&id, vec![rel.clone()]));
        });
        overlay.add_overlay(&remove);
        remove.upcast()
    } else if item.dir || item.state != ItemState::Receiving {
        let menu = item_menu(&win.downgrade(), item, path, device, &level.view);
        menu.set_margin_end(8);
        if overlay.has_css_class("bucket-tile-box") {
            // The corner of the tile's picture.
            menu.set_valign(gtk::Align::Start);
            menu.set_margin_top(16);
            menu.set_margin_end(16);
        }
        overlay.add_overlay(&menu);
        if item.state == ItemState::Conflict {
            // Its menu holds the choice: never hidden until hover.
            overlay.add_css_class("chosen");
        }
        // A conflict waits for a choice that is in this menu, and a tile's
        // menu is how it is reached: always shown for them (a touch or a
        // pen has no hover).
        if item.state != ItemState::Conflict && !overlay.has_css_class("bucket-tile-box") {
            crate::window::transfers::reveal_on_hover(overlay, &menu);
        }
        // Right-click, the menu key and Shift+F10 open the same menu.
        let click = gtk::GestureClick::builder().button(3).build();
        let weak = menu.downgrade();
        click.connect_pressed(move |_, _, _, _| {
            if let Some(menu) = weak.upgrade() {
                menu.popup();
            }
        });
        button.add_controller(click);
        menu.upcast()
    } else {
        gtk::Box::new(gtk::Orientation::Horizontal, 0).upcast()
    };
    if !gone {
        let (item, win) = (item.clone(), win.downgrade());
        let (files, device_name, path) = (
            Rc::clone(&level.files),
            device.name.clone(),
            path.to_path_buf(),
        );
        button.connect_clicked(move |_| {
            let Some(win) = win.upgrade() else {
                return;
            };
            // While selecting a click only selects (the capture-phase click
            // below claims the press, but the button's own `clicked` still
            // fires on release): it never opens the file or enters a folder.
            if !opens_on_click(selecting()) {
                return;
            }
            if item.dir {
                go_to(&win, &item.path);
            } else if item.state != ItemState::Receiving {
                let index = files.iter().position(|file| file.path == path).unwrap_or(0);
                crate::window::viewer::show(&win, &files, index, &device_name);
            }
        });
    }
    if selectable {
        // Ctrl-click, Shift-click and the select mark; any click while
        // selecting. On the overlay, so the mark of a tile (laid over its
        // button) is reached too.
        let click = gtk::GestureClick::builder()
            .button(1)
            .propagation_phase(gtk::PropagationPhase::Capture)
            .build();
        let rel = item.path.clone();
        let (mark, end) = (check.downgrade(), action.downgrade());
        let over = overlay.downgrade();
        click.connect_pressed(move |gesture, _, x, y| {
            let hit = |widget: Option<gtk::Widget>| {
                let over = over.upgrade();
                widget
                    .zip(over)
                    .and_then(|(widget, over)| widget.compute_bounds(&over))
                    .is_some_and(|bounds| {
                        bounds.contains_point(&gtk::graphene::Point::new(x as f32, y as f32))
                    })
            };
            if hit(end.upgrade()) {
                return;
            }
            let state = gesture.current_event_state();
            if state.contains(gdk::ModifierType::SHIFT_MASK) {
                range_to(&rel);
            } else if state.contains(gdk::ModifierType::CONTROL_MASK)
                || selecting()
                || hit(mark.upgrade().map(|mark| mark.upcast()))
            {
                toggle_item(&rel);
            } else {
                return;
            }
            gesture.set_state(gtk::EventSequenceState::Claimed);
        });
        overlay.add_controller(click);
        // Space chooses, Delete asks to remove what is chosen (or this),
        // the menu key opens the menu.
        let keys = gtk::EventControllerKey::new();
        let (rel, id, phone) = (item.path.clone(), device.id.clone(), device.name.clone());
        let view = level.view.clone();
        let (weak, menu) = (button.downgrade(), action.downgrade());
        keys.connect_key_pressed(move |_, key, _, state| {
            match key {
                gdk::Key::space => toggle_item(&rel),
                gdk::Key::Delete | gdk::Key::KP_Delete if !gone => {
                    let chosen = selected_paths();
                    let paths = if chosen.contains(&rel) {
                        chosen
                    } else {
                        vec![rel.clone()]
                    };
                    if let Some(anchor) = weak.upgrade() {
                        ask_remove(&anchor, &id, &phone, paths, &view);
                    }
                }
                gdk::Key::Menu => open_menu(&menu),
                gdk::Key::F10 if state.contains(gdk::ModifierType::SHIFT_MASK) => open_menu(&menu),
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        });
        button.add_controller(keys);
    }
    // Dragging out: this file, or everything chosen when it is one of them.
    if !gone {
        let drag = gtk::DragSource::builder()
            .actions(gdk::DragAction::COPY)
            .build();
        let (root, rel) = (level.root.clone(), item.path.clone());
        drag.connect_prepare(move |_, _, _| {
            let chosen = selected_paths();
            let paths = if chosen.contains(&rel) {
                chosen
            } else {
                vec![rel.clone()]
            };
            let files: Vec<gio::File> = paths
                .iter()
                .map(|path| gio::File::for_path(root.join(path)))
                .collect();
            Some(gdk::ContentProvider::for_value(
                &gdk::FileList::from_array(&files).to_value(),
            ))
        });
        overlay.add_controller(drag);
    }
}

fn open_menu(menu: &glib::WeakRef<gtk::Widget>) {
    if let Some(button) = menu.upgrade().and_downcast::<gtk::MenuButton>() {
        button.popup();
    }
}

fn state_words(item: &Item, device: &DeviceView) -> String {
    match item.state {
        ItemState::Synced => format!("on {} too", device.name),
        ItemState::Sending => format!("going to {}", device.name),
        ItemState::Receiving => format!("coming from {}", device.name),
        ItemState::Waiting => format!("waiting for {}", device.name),
        ItemState::Failed => "could not sync, try again".to_string(),
        ItemState::Conflict => "changed on both, needs a choice".to_string(),
    }
}

/// The item's "⋯": Open, Rename, Move to folder, Copy path, Show in folder,
/// Copy, Remove from both, and for a conflict, its choices.
pub(super) fn item_menu(
    win: &glib::WeakRef<DesklinkWindow>,
    item: &Item,
    path: &Path,
    device: &DeviceView,
    view: &PairView,
) -> gtk::MenuButton {
    let menu = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(2)
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(6)
        .margin_end(6)
        .build();
    let popover = gtk::Popover::builder().child(&menu).build();
    let add = |label: &str, run: Box<dyn Fn(&gtk::Button)>| {
        let button = menu_item(label);
        let popover = popover.downgrade();
        button.connect_clicked(move |button| {
            if let Some(popover) = popover.upgrade() {
                popover.popdown();
            }
            run(button);
        });
        menu.append(&button);
        button
    };
    let path = path.to_path_buf();
    {
        let (path, win, rel, dir) = (path.clone(), win.clone(), item.path.clone(), item.dir);
        add(
            "Open",
            Box::new(move |button| match win.upgrade() {
                // A folder opens here, a file where the system opens it.
                Some(win) if dir => go_to(&win, &rel),
                _ => launch(button, &path),
            }),
        );
    }
    {
        let path = path.clone();
        add("Rename", Box::new(move |_| begin_rename(&path)));
    }
    {
        let (id, rel, view) = (device.id.clone(), item.path.clone(), view.clone());
        add(
            "Move to folder…",
            Box::new(move |button| move_dialog(button, &id, vec![rel.clone()], &view)),
        );
    }
    {
        let path = path.clone();
        add(
            "Copy path",
            Box::new(move |button| {
                button.clipboard().set_text(&path.to_string_lossy());
                toast_from(button, "Path copied");
            }),
        );
    }
    {
        let path = path.clone();
        add(
            "Show in folder",
            Box::new(move |button| {
                gtk::FileLauncher::new(Some(&gio::File::for_path(&path))).open_containing_folder(
                    button.root().and_downcast_ref::<gtk::Window>(),
                    gio::Cancellable::NONE,
                    crate::window::launched(
                        button.root().and_downcast::<gtk::Window>(),
                        "the folder",
                    ),
                );
            }),
        );
    }
    {
        let path = path.clone();
        add(
            "Copy",
            Box::new(move |button| {
                let list = gdk::FileList::from_array(&[gio::File::for_path(&path)]);
                button
                    .clipboard()
                    .set_content(Some(&gdk::ContentProvider::for_value(&list.to_value())))
                    .ok();
                toast_from(button, "Copied");
            }),
        );
    }
    if item.state == ItemState::Conflict {
        let conflict = view
            .conflicts
            .iter()
            .find(|conflict| conflict.path == item.path || conflict.copy == item.path)
            .cloned();
        if let Some(conflict) = conflict {
            for (label, how) in [
                ("Keep both".to_string(), folders::Resolve::Both),
                ("Keep this computer's".to_string(), folders::Resolve::Desk),
                (format!("Keep {}'s", device.name), folders::Resolve::Phone),
            ]
            .into_iter()
            .chain(
                folders::replace_anyway_offered(&device.id, &conflict.path).then(|| {
                    (
                        format!("Replace with {}'s anyway", device.name),
                        folders::Resolve::PhoneAnyway,
                    )
                }),
            ) {
                let (id, conflict) = (device.id.clone(), conflict.clone());
                add(
                    &label,
                    Box::new(move |_| {
                        crate::window::folder_queued(folders::resolve(
                            &id,
                            BUCKET_ID,
                            &conflict.path,
                            how,
                        ));
                    }),
                );
            }
        }
    }
    let (phone, rel, id, all) = (
        device.name.clone(),
        item.path.clone(),
        device.id.clone(),
        view.clone(),
    );
    let remove = add(
        "Remove from both…",
        Box::new(move |button| ask_remove(button, &id, &phone, vec![rel.clone()], &all)),
    );
    mark_danger(&remove);
    let button = gtk::MenuButton::builder()
        .icon_name("desklink-more-vert-symbolic")
        .popover(&popover)
        .halign(gtk::Align::End)
        .valign(gtk::Align::Center)
        .margin_end(4)
        .css_classes(["dl-icon-btn", "bucket-menu"])
        .tooltip_text("More")
        .build();
    button.update_property(&[gtk::accessible::Property::Label(&format!(
        "More for {}",
        item.path
    ))]);
    button
}

/// The old dialog, kept for the debug `dialog rename` verb (the page names in place now: `naming`).
#[cfg(debug_assertions)]
pub(super) fn rename(button: &impl IsA<gtk::Widget>, path: &Path) {
    let current = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_string();
    let entry = gtk::Entry::builder()
        .text(&current)
        .activates_default(true)
        .build();
    entry.update_property(&[gtk::accessible::Property::Label("New name")]);
    entry.set_width_request(320);
    let dialog = crate::window::ui_kit::alert(Some("Rename"), None);
    dialog.set_extra_child(Some(&entry));
    dialog.add_responses(&[("cancel", "_Cancel"), ("rename", "_Rename")]);
    dialog.set_response_appearance("rename", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("rename"));
    dialog.set_close_response("cancel");
    let path = path.to_path_buf();
    let anchor = button.as_ref().clone();
    let field = entry.clone();
    dialog.choose(button, gio::Cancellable::NONE, move |response| {
        if response != "rename" {
            return;
        }
        let name = field.text().trim().to_string();
        match rename_to(&path, &name) {
            Ok(()) => {}
            Err(error) => toast_from(&anchor, &error),
        }
    });
    entry.grab_focus();
}

/// Renames `path` to `name` beside it; refuses an unsafe or taken name.
pub(super) fn rename_to(path: &Path, name: &str) -> Result<(), String> {
    // What the scan would drop (and so delete on the phone) is refused here.
    if !folders::name_ok(name) || name.starts_with('.') {
        return Err("That name cannot be used".into());
    }
    let target = path.with_file_name(name);
    if target == path {
        return Ok(());
    }
    if target.exists() {
        return Err("Something with that name is already there".into());
    }
    // A name that differs from a neighbour's only in capital letters is one
    // name to the phone: one of the two would silently stop syncing.
    let own = path.file_name().map(|own| own.to_os_string());
    let wanted = folders::fold_name(name);
    let clashes = target.parent().is_some_and(|dir| {
        std::fs::read_dir(dir).is_ok_and(|entries| {
            entries.flatten().any(|entry| {
                Some(entry.file_name()) != own
                    && folders::fold_name(&entry.file_name().to_string_lossy()) == wanted
            })
        })
    });
    if clashes {
        return Err("A name that differs only in capital letters is already there".into());
    }
    std::fs::rename(path, &target).map_err(|_| "Could not rename it".to_string())
}

pub(super) fn launch(widget: &impl IsA<gtk::Widget>, path: &Path) {
    gtk::FileLauncher::new(Some(&gio::File::for_path(path))).launch(
        widget.root().and_downcast_ref::<gtk::Window>(),
        gio::Cancellable::NONE,
        crate::window::launched(widget.root().and_downcast::<gtk::Window>(), "the file"),
    );
}

/// "~/DeskLink Bucket".
pub(super) fn shown_path(path: &Path) -> String {
    let home = glib::home_dir();
    match path.strip_prefix(&home) {
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}
