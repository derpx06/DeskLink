//! The open Bucket as a file manager: the search field, the toolbar (Add
//! files, New folder, Sort by, grid or list), "Recently used" tiles and "All
//! files" as a table or a grid, redrawn in place when the filter, the sort or
//! the view mode changes (so the field keeps its focus and the page its
//! scroll), and the keys of the page.
//!
//! Sibling edges: `arrange` (what is shown), `browse` (query, selection),
//! `tiles` (rows and tiles), `toolbar` (breadcrumb, bulk bar, add).

use super::*;

/// "Recently used" shows this many.
const RECENT: usize = 5;
/// Tile width in px.
const TILE: i32 = 120;

thread_local! {
    static PREFS: std::cell::Cell<Option<Prefs>> = const { std::cell::Cell::new(None) };
    /// Draws the results again; set by the page when it is built.
    static REDRAW: std::cell::RefCell<Option<Rc<dyn Fn()>>> = const { std::cell::RefCell::new(None) };
    static FIELD: std::cell::RefCell<Option<glib::WeakRef<gtk::SearchEntry>>> = const { std::cell::RefCell::new(None) };
}

fn prefs_path() -> Option<PathBuf> {
    Some(dirs::config_dir()?.join("desklink").join("bucket-view"))
}

/// The remembered sort and view mode (test windows leave the file alone).
pub(super) fn prefs() -> Prefs {
    PREFS.with(|cell| {
        cell.get().unwrap_or_else(|| {
            let loaded = if cfg!(test) {
                Prefs::default()
            } else {
                prefs_path()
                    .and_then(|path| std::fs::read_to_string(path).ok())
                    .map(|text| Prefs::parse(&text))
                    .unwrap_or_default()
            };
            cell.set(Some(loaded));
            loaded
        })
    })
}

fn set_prefs(next: Prefs) {
    PREFS.with(|cell| cell.set(Some(next)));
    if cfg!(test) {
        return;
    }
    if let Some(path) = prefs_path() {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, next.render());
    }
}

/// A click on a column head or a choice in Sort by.
pub(super) fn choose_sort(key: SortKey) {
    let now = prefs();
    set_prefs(Prefs {
        sort: now.sort.chosen(key),
        ..now
    });
    redraw();
}

fn choose_mode(mode: ViewMode) {
    let now = prefs();
    if now.mode != mode {
        set_prefs(Prefs { mode, ..now });
        redraw();
    }
}

/// Draws the results again, once the click that asked is over.
pub(super) fn redraw() {
    glib::idle_add_local_once(|| {
        if let Some(draw) = REDRAW.with(|draw| draw.borrow().clone()) {
            draw();
        }
    });
}

/// A section's title with how many it holds at the end.
fn section(title: &str, count: Option<usize>) -> gtk::Box {
    let head = gtk::Box::builder().css_classes(["bucket-section"]).build();
    let label = text(title, &["bucket-section-title"]);
    label.set_hexpand(true);
    label.set_xalign(0.0);
    label.set_accessible_role(gtk::AccessibleRole::Heading);
    head.append(&label);
    if let Some(count) = count {
        head.append(&text(
            &match count {
                1 => "1 item".to_string(),
                count => format!("{count} items"),
            },
            &["dl-secondary", "numeric"],
        ));
    }
    head
}

/// The rounded search field: filters by name as you type, in the folder
/// shown, or in the whole Bucket once something is typed.
fn search_field() -> gtk::SearchEntry {
    let field = ui_kit::search::search_entry("Search the Bucket");
    // Ctrl+F finds it, as every page's search box.
    crate::window::find::register(&field);
    field.set_text(&BROWSE.with(|browse| browse.borrow().query.clone()));
    field.connect_search_changed(|field| {
        let query = field.text().to_string();
        let changed = BROWSE.with(|browse| {
            let mut browse = browse.borrow_mut();
            let changed = browse.query != query;
            browse.query = query;
            changed
        });
        if changed {
            redraw();
        }
    });
    // Enter: the first item found opens, as a click on it would.
    field.connect_activate(|field| {
        let Some(page) = field.ancestor(gtk::ScrolledWindow::static_type()) else {
            return;
        };
        let first = ui_kit::search::first_shown(&page, |widget| {
            widget.has_css_class("bucket-tile")
                || widget.is::<gtk::ListBoxRow>()
                    && widget
                        .parent()
                        .is_some_and(|list| list.has_css_class("files-list"))
        });
        if let Some(first) = first {
            first.activate();
        }
    });
    FIELD.with(|cell| *cell.borrow_mut() = Some(field.downgrade()));
    field
}

/// Add files (the one primary button), New folder, and at the end Sort by
/// and the grid or list switch.
fn toolbar(device: &DeviceView) -> gtk::Box {
    let bar = gtk::Box::builder()
        .spacing(12)
        .css_classes(["bucket-tools"])
        .build();
    bar.set_widget_name("responsive");
    // The three buttons wrap onto a second line rather than widen the page.
    let left = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .max_children_per_line(3)
        .column_spacing(8)
        .row_spacing(8)
        .homogeneous(false)
        .halign(gtk::Align::Start)
        .valign(gtk::Align::Center)
        .css_classes(["bucket-tool-flow"])
        .build();
    let add = ui_kit::button(
        ButtonKind::Primary,
        "Add files…",
        Some("desklink-add-symbolic"),
    );
    add.set_valign(gtk::Align::Center);
    let id = device.id.clone();
    add.connect_clicked(move |button| choose(button, &id));
    left.append(&add);
    let folder = ui_kit::button(
        ButtonKind::Tonal,
        "Add folder…",
        Some("desklink-folder-symbolic"),
    );
    folder.set_valign(gtk::Align::Center);
    folder.set_tooltip_text(Some(ADD_FOLDER_TIP));
    let id = device.id.clone();
    folder.connect_clicked(move |button| choose_folder(button, &id));
    left.append(&folder);
    if current_depth() < folders::MAX_BUCKET_DEPTH {
        let new = ui_kit::button(
            ButtonKind::Tonal,
            "New folder",
            Some("desklink-folder-symbolic"),
        );
        new.set_valign(gtk::Align::Center);
        new.connect_clicked(|_| begin_create());
        left.append(&new);
    }
    bar.append(&left);
    let right = gtk::Box::builder()
        .spacing(8)
        .hexpand(true)
        .halign(gtk::Align::End)
        .build();
    right.append(&sort_menu());
    right.append(&mode_switch());
    bar.append(&right);
    bar
}

fn sort_name(key: SortKey) -> &'static str {
    match key {
        SortKey::Name => "Name",
        SortKey::Modified => "Date modified",
        SortKey::Size => "Size",
    }
}

/// "Sort by Date modified ▾": a menu of the three columns; the chosen one
/// flips its direction.
fn sort_menu() -> gtk::MenuButton {
    let now = prefs().sort;
    let menu = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(2)
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(6)
        .margin_end(6)
        .build();
    let popover = gtk::Popover::builder().child(&menu).build();
    for key in [SortKey::Name, SortKey::Modified, SortKey::Size] {
        let row = gtk::Box::builder().spacing(12).build();
        let label = gtk::Label::builder()
            .label(sort_name(key))
            .xalign(0.0)
            .hexpand(true)
            .build();
        row.append(&label);
        if key == now.key {
            row.append(&ui_kit::icon(
                if now.descending {
                    "desklink-arrow-downward-symbolic"
                } else {
                    "desklink-arrow-upward-symbolic"
                },
                16,
            ));
        }
        let item = gtk::Button::builder()
            .child(&row)
            .css_classes(["dl-btn", "dl-btn-text", "bucket-sort-item"])
            .build();
        item.update_property(&[gtk::accessible::Property::Label(&format!(
            "Sort by {}{}",
            sort_name(key),
            if key == now.key {
                if now.descending {
                    ", now descending"
                } else {
                    ", now ascending"
                }
            } else {
                ""
            }
        ))]);
        let pop = popover.downgrade();
        item.connect_clicked(move |_| {
            if let Some(pop) = pop.upgrade() {
                pop.popdown();
            }
            choose_sort(key);
        });
        menu.append(&item);
    }
    let content = gtk::Box::builder().spacing(8).build();
    // Cut with an ellipsis before it widens a narrow page.
    content.append(
        &gtk::Label::builder()
            .label(format!("Sort by {}", sort_name(now.key)))
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .build(),
    );
    content.append(&ui_kit::icon("desklink-expand-more-symbolic", 16));
    let button = gtk::MenuButton::builder()
        .child(&content)
        .popover(&popover)
        .valign(gtk::Align::Center)
        .css_classes(["bucket-sort"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(&format!(
        "Sort by, now {}",
        sort_name(now.key)
    ))]);
    button
}

/// Two joined toggles: the table, the grid.
fn mode_switch() -> gtk::Box {
    let now = prefs().mode;
    let seg = gtk::Box::builder()
        .valign(gtk::Align::Center)
        .css_classes(["linked", "bucket-seg"])
        .build();
    let mut first: Option<gtk::ToggleButton> = None;
    for (mode, icon, tip) in [
        (ViewMode::List, "desklink-view-list-symbolic", "List"),
        (ViewMode::Grid, "desklink-grid-view-symbolic", "Grid"),
    ] {
        let toggle = gtk::ToggleButton::builder()
            .icon_name(icon)
            .tooltip_text(tip)
            .active(mode == now)
            .build();
        toggle.update_property(&[gtk::accessible::Property::Label(&format!("{tip} view"))]);
        if let Some(first) = &first {
            toggle.set_group(Some(first));
        } else {
            first = Some(toggle.clone());
        }
        toggle.connect_toggled(move |toggle| {
            if toggle.is_active() {
                choose_mode(mode);
            }
        });
        seg.append(&toggle);
    }
    seg
}

/// The whole open Bucket below the summary: search, toolbar, bulk bar and the
/// results.
pub(super) fn body(
    win: &DesklinkWindow,
    page: &gtk::Box,
    view: &PairView,
    device: &DeviceView,
    bar: gtk::Box,
) {
    page.append(&search_field());
    let controls = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .build();
    page.append(&controls);
    page.append(&bar);
    BROWSE.with(|browse| browse.borrow_mut().tools = Some(controls.downgrade()));
    let results = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(20)
        .build();
    page.append(&results);
    let (win, view, device) = (win.downgrade(), view.clone(), device.clone());
    let (controls, results) = (controls.downgrade(), results.downgrade());
    let draw: Rc<dyn Fn()> = Rc::new(move || {
        let (Some(win), Some(controls), Some(results)) =
            (win.upgrade(), controls.upgrade(), results.upgrade())
        else {
            return;
        };
        while let Some(child) = controls.first_child() {
            controls.remove(&child);
        }
        controls.append(&toolbar(&device));
        populate(&win, &results, &view, &device);
        refresh_selection();
        // What was just built is laid out for the window's width now (the
        // toolbar stacks, the "modified" column goes), not at the next resize.
        win.apply_layout();
    });
    draw();
    REDRAW.with(|cell| *cell.borrow_mut() = Some(draw));
}

fn populate(win: &DesklinkWindow, results: &gtk::Box, view: &PairView, device: &DeviceView) {
    while let Some(child) = results.first_child() {
        results.remove(&child);
    }
    let (query, here) = BROWSE.with(|browse| {
        let browse = browse.borrow();
        (browse.query.clone(), browse.current.clone())
    });
    let now = prefs();
    let searching = !query.trim().is_empty();
    // A search looks through the whole Bucket, else it is this folder.
    let pool: Vec<Item> = view
        .items
        .iter()
        .filter(|item| searching || folders::parent_of(&item.path) == here)
        .cloned()
        .collect();
    let mut items = arrange(&pool, &query, now.sort);
    // Many files in the queue: what is moving, then waiting, then failed,
    // then done (stable, so the chosen sort holds within each group).
    if items.iter().any(|item| item.state != ItemState::Synced) {
        items.sort_by_key(|item| sync_rank(item.state));
    }
    BROWSE.with(|browse| {
        browse
            .borrow_mut()
            .show_level(items.iter().map(|item| item.path.as_str()));
    });
    let level = Level::new(&items, view, device, searching);
    set_root(&view.pair.root);
    // A folder being named shows first, before it exists (see `naming`).
    let count = items.len();
    if !searching && creating_in(&here) {
        items.insert(0, placeholder(&here));
    }
    if !searching && here.is_empty() {
        let newest = recent(&view.items, RECENT);
        if !newest.is_empty() {
            let block = gtk::Box::builder()
                .orientation(gtk::Orientation::Vertical)
                .spacing(10)
                .build();
            block.append(&section("Recently used", None));
            let shelf = gtk::Box::builder()
                .spacing(12)
                .css_classes(["bucket-shelf"])
                .build();
            let recent_level = Level::new(&newest, view, device, true);
            for item in &newest {
                shelf.append(&tile(win, item, &recent_level, TILE, false));
            }
            block.append(
                &gtk::ScrolledWindow::builder()
                    .child(&shelf)
                    .hscrollbar_policy(gtk::PolicyType::Automatic)
                    .vscrollbar_policy(gtk::PolicyType::Never)
                    .propagate_natural_height(true)
                    .build(),
            );
            results.append(&block);
        }
    }
    let block = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(10)
        .build();
    block.append(&section(
        &if searching {
            format!("Results for “{}”", query.trim())
        } else if here.is_empty() {
            "All files".to_string()
        } else {
            format!("In {}", leaf(&here))
        },
        Some(count),
    ));
    if items.is_empty() {
        let state = if searching {
            let state = ui_kit::banner::empty_state_illustrated(
                ui_kit::empty_scenes::EmptyKind::NoResults,
                &ui_kit::search::nothing_matches(&query),
                "No file or folder in the Bucket has that in its name.",
            );
            ui_kit::banner::empty_action(&state, "Clear search", |_| {
                FIELD.with(|cell| {
                    if let Some(field) = cell.borrow().as_ref().and_then(|weak| weak.upgrade()) {
                        field.set_text("");
                        field.grab_focus();
                    }
                });
            });
            state
        } else {
            ui_kit::banner::empty_state_illustrated(
                ui_kit::empty_scenes::EmptyKind::Bucket,
                "This folder is empty",
                "Drop files here to add them.",
            )
        };
        state.root.add_css_class("bucket-empty");
        block.append(&state.root);
    } else if now.mode == ViewMode::List {
        block.append(&table(win, &items, &level, now.sort));
    } else {
        let grid = gtk::FlowBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .homogeneous(true)
            .css_classes(["bucket-grid"])
            .min_children_per_line(1)
            .max_children_per_line(4)
            .column_spacing(12)
            .row_spacing(12)
            .valign(gtk::Align::Start)
            .build();
        grid.update_property(&[gtk::accessible::Property::Label("Bucket items")]);
        for item in items.iter().take(MAX_TILES) {
            let card = tile(win, item, &level, 0, true);
            grid.append(&card);
            // The card is the focus target (arrows move in 2D between
            // cards), not the grid's own wrapper.
            if let Some(wrapper) = card.parent() {
                wrapper.set_focusable(false);
            }
        }
        block.append(&grid);
    }
    if current_depth() < folders::MAX_BUCKET_DEPTH {
        new_folder_on_right_click(&block);
    }
    results.append(&block);
    if let Some(note) = more_note(count) {
        let note = text(&note, &["dl-secondary"]);
        note.set_wrap(true);
        note.set_halign(gtk::Align::Center);
        results.append(&note);
    }
    if !items.is_empty() {
        let hint = text(
            "Drop files or folders anywhere here, or press Ctrl+V to paste.",
            &["dl-caption"],
        );
        hint.set_halign(gtk::Align::Center);
        hint.set_wrap(true);
        hint.set_justify(gtk::Justification::Center);
        results.append(&hint);
    }
}

/// A right-click on the list or grid's empty room offers "New folder".
fn new_folder_on_right_click(area: &gtk::Box) {
    let item = menu_item("New folder");
    item.set_tooltip_text(Some("Make a folder here and name it"));
    let popover = gtk::Popover::builder()
        .child(&item)
        .has_arrow(false)
        .halign(gtk::Align::Start)
        .build();
    popover.set_parent(area);
    let pop = popover.downgrade();
    item.connect_clicked(move |_| {
        if let Some(pop) = pop.upgrade() {
            pop.popdown();
        }
        begin_create();
    });
    let click = gtk::GestureClick::builder().button(3).build();
    click.connect_pressed(move |_, _, x, y| {
        popover.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        popover.popup();
    });
    area.add_controller(click);
}

/// Ctrl+F goes to the search field, Ctrl+A chooses every row (not while the
/// field has the focus: there it selects its text).
pub(super) fn install_keys(page: &gtk::Box) {
    let keys = gtk::ShortcutController::new();
    keys.set_scope(gtk::ShortcutScope::Global);
    let find = gtk::CallbackAction::new(|_, _| {
        FIELD.with(
            |cell| match cell.borrow().as_ref().and_then(|weak| weak.upgrade()) {
                Some(field) => {
                    field.grab_focus();
                    glib::Propagation::Stop
                }
                None => glib::Propagation::Proceed,
            },
        )
    });
    keys.add_shortcut(gtk::Shortcut::new(
        gtk::ShortcutTrigger::parse_string("<Control>f"),
        Some(find),
    ));
    let all = gtk::CallbackAction::new(|widget, _| {
        let typing = widget
            .root()
            .and_then(|root| root.focus())
            .is_some_and(|focus| focus.is::<gtk::Text>());
        if typing || !browsing() {
            return glib::Propagation::Proceed;
        }
        select_all();
        glib::Propagation::Stop
    });
    keys.add_shortcut(gtk::Shortcut::new(
        gtk::ShortcutTrigger::parse_string("<Control>a"),
        Some(all),
    ));
    let rename = gtk::CallbackAction::new(|widget, _| {
        let typing = widget
            .root()
            .and_then(|root| root.focus())
            .is_some_and(|focus| focus.is::<gtk::Text>());
        match selected_paths().as_slice() {
            [one] if !typing && browsing() => {
                begin_rename(&root().join(one));
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        }
    });
    keys.add_shortcut(gtk::Shortcut::new(
        gtk::ShortcutTrigger::parse_string("F2"),
        Some(rename),
    ));
    page.add_controller(keys);
}

/// Debug builds: the search, sort and view mode without clicking.
#[cfg(debug_assertions)]
pub(in crate::window) fn debug_view(verb: &str, arg: &str) {
    let now = prefs();
    match verb {
        "bucket-find" => {
            // The field's own change runs the filter, as typing does.
            FIELD.with(|cell| {
                if let Some(field) = cell.borrow().as_ref().and_then(|weak| weak.upgrade()) {
                    field.set_text(if arg == "none" { "" } else { arg });
                }
            });
        }
        "bucket-sort" => {
            let (key, direction) = arg.split_once(' ').unwrap_or((arg, ""));
            let key = match key {
                "name" => SortKey::Name,
                "size" => SortKey::Size,
                _ => SortKey::Modified,
            };
            let mut sort = Sort::first_for(key);
            match direction {
                "asc" => sort.descending = false,
                "desc" => sort.descending = true,
                _ => {}
            }
            set_prefs(Prefs { sort, ..now });
            redraw();
        }
        _ => {
            set_prefs(Prefs {
                mode: if arg == "grid" {
                    ViewMode::Grid
                } else {
                    ViewMode::List
                },
                ..now
            });
            redraw();
        }
    }
}
