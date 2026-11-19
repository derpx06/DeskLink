//! The Bucket page's chrome: the selection bar and move dialog, the header with
//! its breadcrumb, add button and menu, size and problem banners, the empty zone.
//!
//! Sibling edges: `browse` (selection), `live` (progress), `tiles` (open and
//! show a path), `adding` (the add button).

use super::*;

/// What can be done to the selection, in a flat row under the breadcrumb:
/// shown while selecting (the header says how many and has Done).
pub(super) fn selection_bar(
    win: &DesklinkWindow,
    view: &PairView,
    device: &DeviceView,
) -> gtk::Box {
    let bar = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["files-toolbar"])
        .visible(false)
        .build();
    bar.update_property(&[gtk::accessible::Property::Label("Selection actions")]);
    // The actions wrap on a narrow window.
    let actions = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .max_children_per_line(4)
        .column_spacing(4)
        .row_spacing(0)
        .homogeneous(false)
        .halign(gtk::Align::Start)
        .build();
    let add = |button: &gtk::Button| {
        actions.append(button);
    };
    // With more items than are drawn it says so, and reaches only those drawn.
    let hidden = BROWSE.with(|browse| browse.borrow().hidden);
    let all = menu_item(&if hidden > 0 {
        format!("Select all {MAX_TILES} shown")
    } else {
        "Select all".to_string()
    });
    all.connect_clicked(|_| select_all());
    add(&all);
    let move_to = menu_item("Move to folder…");
    {
        let (id, view) = (device.id.clone(), view.clone());
        move_to.connect_clicked(move |button| {
            let paths = selected_paths();
            if !paths.is_empty() {
                move_dialog(button, &id, paths, &view);
            }
        });
    }
    add(&move_to);
    let copy = menu_item("Copy");
    {
        let root = view.pair.root.clone();
        copy.connect_clicked(move |button| {
            let files: Vec<gio::File> = selected_paths()
                .iter()
                .map(|path| gio::File::for_path(root.join(path)))
                .collect();
            if files.is_empty() {
                return;
            }
            let list = gdk::FileList::from_array(&files);
            button
                .clipboard()
                .set_content(Some(&gdk::ContentProvider::for_value(&list.to_value())))
                .ok();
            toast_from(button, "Copied");
        });
    }
    add(&copy);
    let remove = menu_item("Remove from both…");
    mark_danger(&remove);
    {
        let (id, phone) = (device.id.clone(), device.name.clone());
        remove.connect_clicked(move |button| {
            let paths = selected_paths();
            let count = paths.len();
            if count == 0 {
                return;
            }
            let id = id.clone();
            crate::window::confirm(
                button,
                &remove_heading(count),
                &format!("They go to the trash here and on {phone}."),
                "Remove",
                move || {
                    folders::remove_items(&id, paths.clone());
                    set_selecting(false);
                },
            );
        });
    }
    add(&remove);
    bar.append(&actions);
    let _ = win;
    BROWSE.with(|browse| browse.borrow_mut().bar = Some(bar.downgrade()));
    bar
}

/// "Remove 1 item?" / "Remove 3 items?".
pub(super) fn remove_heading(count: usize) -> String {
    match count {
        1 => "Remove 1 item?".to_string(),
        count => format!("Remove {count} items?"),
    }
}

/// "Move to Folder…": pick the Bucket or one of its folders.
fn move_dialog(anchor: &gtk::Button, device: &str, paths: Vec<String>, view: &PairView) {
    let mut places = vec![String::new()];
    places.extend(
        view.items
            .iter()
            .filter(|item| item.dir)
            .map(|item| item.path.clone()),
    );
    places.sort();
    pick_folder_dialog(anchor, device, paths, places);
}

#[cfg(debug_assertions)]
pub(super) fn debug_move(anchor: &impl IsA<gtk::Widget>) {
    let places = ["", "Receipts", "Trips", "Trips/Rome"]
        .map(String::from)
        .to_vec();
    pick_folder_dialog(anchor, "none", vec!["a.txt".into()], places);
}

/// The dialog itself: `places` are the Bucket (empty) and its folders.
fn pick_folder_dialog(
    anchor: &impl IsA<gtk::Widget>,
    device: &str,
    paths: Vec<String>,
    places: Vec<String>,
) {
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::Single)
        .css_classes(["boxed-list"])
        .build();
    list.update_property(&[gtk::accessible::Property::Label("Folders")]);
    for place in &places {
        let name = if place.is_empty() {
            "Bucket".to_string()
        } else {
            place.replace('/', " › ")
        };
        list.append(
            &gtk::Label::builder()
                .label(&name)
                .xalign(0.0)
                .margin_top(8)
                .margin_bottom(8)
                .margin_start(10)
                .build(),
        );
    }
    if let Some(first) = list.row_at_index(0) {
        list.select_row(Some(&first));
    }
    let scroll = gtk::ScrolledWindow::builder()
        .width_request(340)
        .child(&list)
        .min_content_height(120)
        .max_content_height(280)
        .propagate_natural_height(true)
        .build();
    let dialog = adw::AlertDialog::new(Some("Move to Folder"), None);
    dialog.set_extra_child(Some(&scroll));
    dialog.add_responses(&[("cancel", "_Cancel"), ("move", "_Move")]);
    dialog.set_response_appearance("move", adw::ResponseAppearance::Suggested);
    dialog.set_close_response("cancel");
    let device = device.to_string();
    dialog.choose(anchor, gio::Cancellable::NONE, move |response| {
        if response != "move" {
            return;
        }
        let index = list.selected_row().map_or(0, |row| row.index()) as usize;
        if let Some(dest) = places.get(index) {
            folders::move_items(&device, paths.clone(), dest);
            set_selecting(false);
        }
    });
}

/// "Not synced: folders" — folders put in the Bucket folder from outside.
pub(super) fn not_synced(folders: &[String]) -> gtk::Box {
    let line = gtk::Box::builder()
        .spacing(8)
        .halign(gtk::Align::Center)
        .build();
    line.append(
        &gtk::Image::builder()
            .icon_name("desklink-folder-symbolic")
            .pixel_size(16)
            .css_classes(["bucket-folder-icon"])
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build(),
    );
    let names = folders.join(", ");
    let label = text(
        &format!("Not synced ({}): {names}", folders.len()),
        &["dl-caption"],
    );
    label.set_wrap(true);
    line.append(&label);
    line
}

/// "Up to date · Last synced 2 min ago · 14 MB" with its status dot, and
/// under it, while files move, a thin bar for the whole sync and its speed.
pub(super) fn summary(view: &PairView, device: &DeviceView) -> gtk::Box {
    let words = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(4)
        .valign(gtk::Align::Center)
        .build();
    let state = gtk::Box::builder().spacing(8).build();
    let connected = device.feature_transport_ready;
    state.append(&ui_kit::status_dot(if connected {
        Status::Ok
    } else {
        Status::Idle
    }));
    let mut parts = Vec::new();
    let mut ages = false;
    if connected {
        match &view.phase {
            Phase::Syncing(count) => parts.push(format!(
                "Syncing {count} {}",
                if *count == 1 { "item" } else { "items" }
            )),
            Phase::Scanning => parts.push("Checking…".into()),
            _ => {
                parts.push("Up to date".to_string());
                ages = true;
            }
        }
    } else {
        parts.push(format!(
            "{} is away · changes sync when it is back",
            device.name
        ));
    }
    let size = crate::bucket_progress::size_words(view.bytes).to_string();
    // "Last synced 2 min ago" changes by itself: worked out again on each
    // tick, so the page is not rebuilt (and its menus closed) every minute.
    let last_sync = view.last_sync;
    let idle_now: std::rc::Rc<dyn Fn() -> String> = {
        let (parts, size) = (parts.clone(), size.clone());
        std::rc::Rc::new(move || {
            let mut words = parts.clone();
            if ages {
                words.extend(synced_words(last_sync));
            }
            words.push(size.clone());
            words.join(" · ")
        })
    };
    let idle = idle_now();
    let line = text(&idle, &["dl-secondary", "numeric"]);
    line.set_wrap(true);
    state.append(&line);
    words.append(&state);
    // While files move: a thin bar for the whole sync, and its speed.
    let progress = gtk::Box::builder().spacing(10).margin_top(2).build();
    let bar = thin_bar("Bucket sync progress");
    bar.set_visible(false);
    progress.append(&bar);
    let speed = text("", &["dl-secondary", "numeric"]);
    speed.set_visible(false);
    progress.append(&speed);
    words.append(&progress);
    watch(Live::Summary {
        device: device.id.clone(),
        idle,
        idle_now: Some(idle_now),
        line: line.downgrade(),
        bar: bar.downgrade(),
        speed: Some(speed.downgrade()),
    });
    words
}

thread_local! {
    /// The header bar's actions for the open Bucket, as last built.
    static ACTIONS: std::cell::RefCell<Vec<gtk::Widget>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Puts the open Bucket's actions in the header bar (the page built them).
pub(in crate::window) fn install_actions(win: &DesklinkWindow) {
    let actions = ACTIONS.with(|actions| actions.borrow().clone());
    win.set_page_actions(&actions);
}

/// The header bar's actions while the Bucket is open: Add files, New folder,
/// Select and the menu; while selecting, Done in their place.
pub(super) fn header_actions(win: &DesklinkWindow, view: &PairView, device: &DeviceView) {
    let browsing = gtk::Box::builder()
        .spacing(8)
        .valign(gtk::Align::Center)
        .build();
    let add = add_button(&device.id);
    crate::window::transfers::mark_narrow(&add);
    browsing.append(&add);
    // F8c: a new folder (not inside a level-2 folder) and selection.
    if current_depth() < folders::MAX_BUCKET_DEPTH {
        let new = ui_kit::icon_button("folder-new-symbolic", "New folder");
        new.set_valign(gtk::Align::Center);
        // On a narrow window it is in the menu (the bar has no room).
        new.set_widget_name("narrow-hide");
        let id = device.id.clone();
        new.connect_clicked(move |_| {
            folders::new_folder(&id, &current());
        });
        browsing.append(&new);
    }
    let select = gtk::ToggleButton::builder()
        .icon_name("desklink-check-circle-symbolic")
        .tooltip_text("Select")
        .valign(gtk::Align::Center)
        .css_classes(["dl-icon-btn"])
        .active(selecting())
        .build();
    select.update_property(&[gtk::accessible::Property::Label("Select items")]);
    select.connect_toggled(|button| set_selecting(button.is_active()));
    select.set_widget_name("narrow-hide");
    browsing.append(&select);
    browsing.append(&more_menu(view, device));
    let done = ui_kit::button(ButtonKind::Primary, "Done", None);
    done.set_valign(gtk::Align::Center);
    done.set_tooltip_text(Some("Stop selecting"));
    done.connect_clicked(|_| set_selecting(false));
    browsing.set_visible(!selecting());
    done.set_visible(selecting());
    BROWSE.with(|browse| {
        let mut browse = browse.borrow_mut();
        browse.toggle = Some(select.downgrade());
        browse.browsing_actions = Some(browsing.downgrade());
        browse.done = Some(done.downgrade());
        browse.win = Some(win.downgrade());
    });
    ACTIONS.with(|actions| *actions.borrow_mut() = vec![browsing.upcast(), done.upcast()]);
}

/// "Files › Bucket › Trips › 2026": every part but the last goes back there;
/// "Files" closes the Bucket.
pub(super) fn breadcrumb(win: &DesklinkWindow) -> gtk::Box {
    let here = current();
    let crumbs = gtk::Box::builder()
        .spacing(4)
        .css_classes(["files-crumbs"])
        .build();
    crumbs.update_property(&[gtk::accessible::Property::Label(
        "Where you are in the Bucket",
    )]);
    let mut parts = vec![
        (None, "Files".to_string()),
        (Some(String::new()), "Bucket".to_string()),
    ];
    let mut path = String::new();
    if !here.is_empty() {
        for segment in here.split('/') {
            if !path.is_empty() {
                path.push('/');
            }
            path.push_str(segment);
            parts.push((Some(path.clone()), segment.to_string()));
        }
    }
    let last = parts.len() - 1;
    for (index, (target, name)) in parts.into_iter().enumerate() {
        if index > 0 {
            crumbs.append(
                &gtk::Image::builder()
                    .icon_name("go-next-symbolic")
                    .pixel_size(12)
                    .css_classes(["files-crumb-sep"])
                    .accessible_role(gtk::AccessibleRole::Presentation)
                    .build(),
            );
        }
        if index == last {
            let label = text(&name, &["files-crumb-here"]);
            label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
            label.set_max_width_chars(24);
            label.set_accessible_role(gtk::AccessibleRole::Heading);
            crumbs.append(&label);
        } else {
            let button = gtk::Button::builder()
                .label(&name)
                .css_classes(["flat", "files-crumb"])
                .build();
            button.update_property(&[gtk::accessible::Property::Label(&format!("Back to {name}"))]);
            let win = win.downgrade();
            button.connect_clicked(move |_| {
                if let Some(win) = win.upgrade() {
                    match &target {
                        None => set_open(&win, false),
                        Some(target) => go_to(&win, target),
                    }
                }
            });
            crumbs.append(&button);
        }
    }
    crumbs
}

/// "Add files…".
fn add_button(device: &str) -> gtk::Button {
    let button = ui_kit::button(
        ButtonKind::Tonal,
        "Add files…",
        Some("desklink-add-symbolic"),
    );
    button.set_valign(gtk::Align::Center);
    let device = device.to_string();
    button.connect_clicked(move |button| choose(button, &device));
    button
}

/// "Add files…" as the Bucket card's one primary button.
pub(super) fn add_button_primary(device: &str) -> gtk::Button {
    let button = ui_kit::button(
        ButtonKind::Primary,
        "Add files…",
        Some("desklink-add-symbolic"),
    );
    button.set_valign(gtk::Align::Center);
    let device = device.to_string();
    button.connect_clicked(move |button| choose(button, &device));
    button
}

/// The page's "⋯": turning the Bucket off.
pub(super) fn more_menu(view: &PairView, device: &DeviceView) -> gtk::MenuButton {
    let menu = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(2)
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(6)
        .margin_end(6)
        .build();
    let popover = gtk::Popover::builder().child(&menu).build();
    let open_files = menu_item("Open in Files");
    {
        let (root, pop) = (view.pair.root.clone(), popover.downgrade());
        open_files.connect_clicked(move |button| {
            if let Some(pop) = pop.upgrade() {
                pop.popdown();
            }
            launch(button, &root);
        });
    }
    menu.append(&open_files);
    // The bar's New folder and Select, for a window too narrow to show them.
    if current_depth() < folders::MAX_BUCKET_DEPTH {
        let new = menu_item("New folder");
        let (id, pop) = (device.id.clone(), popover.downgrade());
        new.connect_clicked(move |_| {
            if let Some(pop) = pop.upgrade() {
                pop.popdown();
            }
            folders::new_folder(&id, &current());
        });
        menu.append(&new);
    }
    let select = menu_item("Select items");
    {
        let pop = popover.downgrade();
        select.connect_clicked(move |_| {
            if let Some(pop) = pop.upgrade() {
                pop.popdown();
            }
            set_selecting(true);
        });
    }
    menu.append(&select);
    let add_folder = menu_item("Add folder…");
    {
        let (id, pop) = (device.id.clone(), popover.downgrade());
        add_folder.connect_clicked(move |button| {
            if let Some(pop) = pop.upgrade() {
                pop.popdown();
            }
            choose_folder(button, &id);
        });
    }
    menu.append(&add_folder);
    let off = menu_item("Turn off the Bucket…");
    mark_danger(&off);
    let (id, name, root) = (
        device.id.clone(),
        device.name.clone(),
        view.pair.root.clone(),
    );
    let pop = popover.downgrade();
    off.connect_clicked(move |button| {
        if let Some(pop) = pop.upgrade() {
            pop.popdown();
        }
        let id = id.clone();
        crate::window::confirm(
            button,
            "Turn off the Bucket?",
            &format!(
                "Things stop syncing with {name}. Nothing is deleted: everything stays in {} \
                 and on the phone.",
                shown_path(&root)
            ),
            "Turn off",
            move || folders::remove(&id, BUCKET_ID),
        );
    });
    menu.append(&off);
    let button = gtk::MenuButton::builder()
        .icon_name("desklink-more-vert-symbolic")
        .popover(&popover)
        .valign(gtk::Align::Center)
        .css_classes(["dl-icon-btn"])
        .tooltip_text("More")
        .build();
    button.update_property(&[gtk::accessible::Property::Label("More Bucket options")]);
    button
}

/// What needs the user: a size warning, a held empty folder, a problem.
/// What the Bucket's size says: a warning from 8 GiB, "full" at 10 GiB, where
/// adding more is refused.
pub(super) fn size_notice(bytes: u64) -> Option<(String, String)> {
    if bytes >= folders::BUCKET_FULL_BYTES {
        Some((
            "The Bucket is full (10 GiB)".to_string(),
            "Nothing more can be added until you remove something.".to_string(),
        ))
    } else if bytes > folders::BUCKET_WARN_BYTES {
        Some((
            "The Bucket is getting big".to_string(),
            format!(
                "{} of 10 GiB — the phone keeps a copy of everything in it.",
                crate::bucket_progress::size_words(bytes)
            ),
        ))
    } else {
        None
    }
}

pub(super) fn problem_banner(view: &PairView) -> Option<gtk::Box> {
    let (icon, headline, detail, confirm) = match &view.phase {
        Phase::EmptyHeld => (
            "desklink-warning-symbolic",
            "The Bucket folder is empty here".to_string(),
            "Is its drive connected? Nothing is deleted on the phone until you say so.".to_string(),
            true,
        ),
        Phase::Problem(problem) => (
            "desklink-warning-symbolic",
            "Something needs a look".to_string(),
            problem.clone(),
            false,
        ),
        Phase::TooMany => (
            "desklink-warning-symbolic",
            "The Bucket is full".to_string(),
            "Only the first 10,000 items sync.".to_string(),
            false,
        ),
        Phase::NotOnPhone => (
            "desklink-warning-symbolic",
            "Not set up on the phone".to_string(),
            "Turn on the Bucket in DeskLink on the phone.".to_string(),
            false,
        ),
        _ if size_notice(view.bytes).is_some() => {
            let (headline, detail) = size_notice(view.bytes).unwrap_or_default();
            ("desklink-inventory-symbolic", headline, detail, false)
        }
        _ => return None,
    };
    let notice = ui_kit::banner::banner(
        ui_kit::banner::BannerKind::Warn,
        icon,
        &headline,
        Some(&detail),
    );
    notice.root.add_css_class("files-notice");
    if matches!(&view.phase, Phase::Problem(problem) if problem == folders::FOLDER_MISSING) {
        let create = ui_kit::button(ButtonKind::Outline, "Create folder", None);
        create.set_valign(gtk::Align::Center);
        let root = view.pair.root.clone();
        create.connect_clicked(move |button| {
            if let Err(error) = folders::recreate_root(&root) {
                crate::window::toast_from(
                    button,
                    &format!(
                        "Could not create the folder{}",
                        crate::window::because(&error.to_string())
                    ),
                );
            }
        });
        notice.add_action(&create);
        let off = ui_kit::button(ButtonKind::Text, "Turn off", None);
        off.set_valign(gtk::Align::Center);
        let id = view.pair.device.clone();
        off.connect_clicked(move |button| {
            let id = id.clone();
            crate::window::confirm(
                button,
                "Turn off the Bucket?",
                "The phone keeps its copy; nothing is deleted on either side.",
                "Turn off",
                move || folders::remove(&id, BUCKET_ID),
            );
        });
        notice.add_action(&off);
    }
    if confirm {
        let button = ui_kit::button(ButtonKind::Outline, "It's empty on purpose", None);
        button.set_valign(gtk::Align::Center);
        let id = view.pair.device.clone();
        button.connect_clicked(move |button| {
            let id = id.clone();
            crate::window::confirm(
                button,
                "Empty the Bucket on the phone too?",
                "Everything in it is removed from the phone (to its trash).",
                "Empty it",
                move || folders::confirm_empty(&id, BUCKET_ID),
            );
        });
        notice.add_action(&button);
    }
    Some(notice.root)
}

/// Nothing here yet: the empty state, which teaches the ways in. The page
/// itself takes the drops (no box to aim at).
pub(super) fn empty_zone(device: &DeviceView) -> gtk::Box {
    let inner = crate::window::ui_kit::banner::empty_state(
        "desklink-inventory-symbolic",
        "Nothing here yet",
        &format!(
            "Drop files here from either device, or press Ctrl+V. They show up on {} too.",
            device.name
        ),
    );
    let inner = inner.root;
    inner.add_css_class("bucket-empty");
    let ways = text(
        "You can also choose Add files, use Files \u{203a} Scripts \u{203a} Add to DeskLink \
         Bucket, or save files straight into the DeskLink Bucket folder.",
        &["dl-caption"],
    );
    ways.set_wrap(true);
    ways.set_justify(gtk::Justification::Center);
    ways.set_max_width_chars(56);
    ways.set_halign(gtk::Align::Center);
    inner.append(&ways);
    inner
}
