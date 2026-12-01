//! The Bucket page's chrome: the selection bar and move dialog, the header with
//! its breadcrumb, add button and menu, size and problem banners, the empty zone.
//!
//! Sibling edges: `browse` (selection), `live` (progress), `tiles` (open and
//! show a path), `adding` (the add button).

use super::*;

/// What can be done to the selection: a bar under the toolbar, shown while
/// anything is chosen (Move, Copy, Remove, Clear).
pub(super) fn selection_bar(
    win: &DesklinkWindow,
    view: &PairView,
    device: &DeviceView,
) -> gtk::Box {
    let bar = gtk::Box::builder()
        .spacing(12)
        .css_classes(["bucket-bulk"])
        .visible(false)
        .build();
    bar.update_property(&[gtk::accessible::Property::Label("Selection actions")]);
    let count = text(&selection_title(0), &["bucket-bulk-count", "numeric"]);
    count.set_valign(gtk::Align::Center);
    count.set_accessible_role(gtk::AccessibleRole::Status);
    bar.append(&count);
    // The actions wrap on a narrow window.
    let actions = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .max_children_per_line(4)
        .column_spacing(4)
        .row_spacing(0)
        .homogeneous(false)
        .hexpand(true)
        .halign(gtk::Align::End)
        .build();
    let add = |button: &gtk::Button| {
        actions.append(button);
    };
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
        let (id, phone, view) = (device.id.clone(), device.name.clone(), view.clone());
        remove.connect_clicked(move |button| {
            let paths = selected_paths();
            if !paths.is_empty() {
                ask_remove(button, &id, &phone, paths, &view);
            }
        });
    }
    add(&remove);
    let clear = menu_item("Clear");
    clear.connect_clicked(|_| clear_selection());
    add(&clear);
    bar.append(&actions);
    let _ = win;
    BROWSE.with(|browse| {
        let mut browse = browse.borrow_mut();
        browse.bar = Some(bar.downgrade());
        browse.count = Some(count.downgrade());
    });
    bar
}

/// Asks before removing `paths` from the Bucket here and on the phone.
pub(super) fn ask_remove(
    anchor: &impl IsA<gtk::Widget>,
    device: &str,
    phone: &str,
    paths: Vec<String>,
    view: &PairView,
) {
    let count = paths.len();
    let folder = paths
        .iter()
        .any(|path| view.items.iter().any(|item| item.dir && item.path == *path));
    let heading = match paths.as_slice() {
        [one] => format!("Remove “{}”?", leaf(one)),
        _ => remove_heading(count),
    };
    let detail = format!(
        "{} the trash here and on {phone}.{}",
        if count == 1 {
            "It goes to"
        } else {
            "They go to"
        },
        if folder {
            " A folder takes what is inside it."
        } else {
            ""
        }
    );
    let id = device.to_string();
    crate::window::confirm(anchor, &heading, &detail, "Remove", move || {
        crate::window::folder_queued(folders::remove_items(&id, paths.clone()));
        clear_selection();
    });
}

/// "Remove 1 item?" / "Remove 3 items?".
pub(super) fn remove_heading(count: usize) -> String {
    match count {
        1 => "Remove 1 item?".to_string(),
        count => format!("Remove {count} items?"),
    }
}

/// "Move to Folder…": pick the Bucket or one of its folders.
pub(super) fn move_dialog(
    anchor: &impl IsA<gtk::Widget>,
    device: &str,
    paths: Vec<String>,
    view: &PairView,
) {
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
    let dialog = crate::window::ui_kit::alert(Some("Move to Folder"), None);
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
            crate::window::folder_queued(folders::move_items(&device, paths.clone(), dest));
            clear_selection();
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
    let failed_items = view
        .items
        .iter()
        .filter(|item| item.state == ItemState::Failed)
        .count();
    state.append(&ui_kit::status_dot(if !connected {
        Status::Idle
    } else if failed_items > 0 {
        Status::Err
    } else {
        Status::Ok
    }));
    let counts = Counts {
        total: view.items.len(),
        synced: view
            .items
            .iter()
            .filter(|item| item.state == ItemState::Synced)
            .count(),
        failed: view
            .items
            .iter()
            .filter(|item| item.state == ItemState::Failed)
            .count(),
        paused: crate::bucket_progress::summary(&device.id).is_some_and(|sum| sum.paused),
    };
    let (status, ages) = sync_status(connected, &device.name, &view.phase, &counts);
    let parts = vec![status];
    let size = format!(
        "{} of {}",
        crate::bucket_progress::size_words(view.bytes),
        folders::limit_words(folders::limit())
    );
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
    // The words stay on one line beside Retry.
    line.set_wrap(counts.failed == 0);
    state.append(&line);
    if counts.failed > 0 && connected {
        let retry = ui_kit::button(ButtonKind::Tonal, "Try again", None);
        retry.set_tooltip_text(Some("Try the files that failed again"));
        let id = device.id.clone();
        retry.connect_clicked(move |_| {
            crate::window::folder_queued(folders::retry_failed(&id));
        });
        state.append(&retry);
    }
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

/// What the one sync line is made from.
pub(super) struct Counts {
    pub(super) total: usize,
    pub(super) synced: usize,
    pub(super) failed: usize,
    /// Every file still moving is paused.
    pub(super) paused: bool,
}

/// The one overall sync line, and whether "last synced" may follow it (only
/// when idle): "Up to date", "Syncing 3 of 12", "Waiting for Pixel 9",
/// "Paused", "Sync problem: 2 files failed".
pub(super) fn sync_status(
    connected: bool,
    phone: &str,
    phase: &Phase,
    counts: &Counts,
) -> (String, bool) {
    if !connected {
        return (format!("Waiting for {phone}"), false);
    }
    if counts.failed > 0 {
        let files = if counts.failed == 1 { "file" } else { "files" };
        return (
            format!("Sync problem: {} {files} failed", counts.failed),
            false,
        );
    }
    match phase {
        Phase::Syncing(_) if counts.paused => ("Paused".into(), false),
        Phase::Syncing(_) => (
            format!(
                "Syncing {} of {}",
                counts.synced.min(counts.total),
                counts.total
            ),
            false,
        ),
        Phase::Scanning => ("Checking\u{2026}".into(), false),
        Phase::Problem(_) => ("Sync problem".into(), false),
        _ => ("Up to date".into(), true),
    }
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

/// The header bar's action while the Bucket is open: the "⋯" menu (Add
/// files and New folder are on the page's own toolbar).
pub(super) fn header_actions(win: &DesklinkWindow, view: &PairView, device: &DeviceView) {
    BROWSE.with(|browse| browse.borrow_mut().win = Some(win.downgrade()));
    ACTIONS.with(|actions| {
        *actions.borrow_mut() = vec![more_menu(view, device).upcast()];
    });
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

/// The Bucket card's own "Add" split button: the main click adds files, the
/// arrow offers files or a folder. Both go through `choose`/`choose_folder`,
/// the page's own paths.
pub(super) fn add_split(device: &str) -> adw::SplitButton {
    let menu = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(2)
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(6)
        .margin_end(6)
        .build();
    let popover = gtk::Popover::builder().child(&menu).build();
    let button = adw::SplitButton::builder()
        .child(
            &adw::ButtonContent::builder()
                .icon_name("desklink-add-symbolic")
                .label("Add")
                .build(),
        )
        .popover(&popover)
        .tooltip_text(ADD_FILES_TIP)
        .dropdown_tooltip("More ways to add")
        .valign(gtk::Align::Center)
        .css_classes(["bucket-add"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(ADD_FILES_TIP)]);
    let id = device.to_string();
    button.connect_clicked(move |button| choose(button, &id));
    for (label, tip, folder) in [
        ("Add files\u{2026}", ADD_FILES_TIP, false),
        ("Add folder\u{2026}", ADD_FOLDER_TIP, true),
    ] {
        let item = menu_item(label);
        item.set_tooltip_text(Some(tip));
        let (id, pop, anchor) = (device.to_string(), popover.downgrade(), button.downgrade());
        item.connect_clicked(move |_| {
            if let Some(pop) = pop.upgrade() {
                pop.popdown();
            }
            let Some(anchor) = anchor.upgrade() else {
                return;
            };
            if folder {
                choose_folder(&anchor, &id);
            } else {
                choose(&anchor, &id);
            }
        });
        menu.append(&item);
    }
    button
}

pub(super) const ADD_FILES_TIP: &str = "Add files to the Bucket";
pub(super) const ADD_FOLDER_TIP: &str = "Add a folder to the Bucket";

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
    menu.append(&text("Storage limit", &["dl-secondary"]));
    for gib in folders::LIMIT_CHOICES_GIB {
        let bytes = gib << 30;
        let mark = if folders::limit() == bytes {
            "\u{2713} "
        } else {
            "    "
        };
        let item = menu_item(&format!("{mark}{gib} GiB"));
        let pop = popover.downgrade();
        item.connect_clicked(move |button| {
            folders::set_limit(bytes);
            if let Some(pop) = pop.upgrade() {
                pop.popdown();
            }
            toast_from(button, &format!("Bucket limit: {gib} GiB"));
        });
        menu.append(&item);
    }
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
            move || crate::window::folder_queued(folders::remove(&id, BUCKET_ID)),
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
    let limit = folders::limit();
    let words = folders::limit_words(limit);
    if bytes >= limit {
        Some((
            format!("The Bucket is full ({words})"),
            "Nothing more can be added until you remove something or raise the limit (\u{22EF} menu).".to_string(),
        ))
    } else if bytes > folders::warn_at(limit) {
        Some((
            "The Bucket is getting big".to_string(),
            format!(
                "{} of {words} — the device keeps a copy of everything in it.",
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
            "Is its drive connected? Nothing is deleted on the device until you say so."
                .to_string(),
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
            "Not set up on the device".to_string(),
            "Turn on the Bucket in DeskLink on the device.".to_string(),
            false,
        ),
        _ if folders::held(&view.pair.device).is_some() => {
            let (headline, detail) = match folders::held(&view.pair.device) {
                Some(folders::Held::Disk) => (
                    "Syncing is paused: this computer is low on disk space",
                    "Free some space and it goes on by itself.",
                ),
                _ => (
                    "Syncing is paused: the Bucket is full",
                    "Remove something or raise the limit (\u{22EF} menu) and it goes on by itself.",
                ),
            };
            (
                "desklink-warning-symbolic",
                headline.to_string(),
                detail.to_string(),
                false,
            )
        }
        _ if crate::device_links::webrtc::transfer_board::waiting_for_space(&view.pair.device) => (
            "desklink-warning-symbolic",
            "The device has no space".to_string(),
            "Syncing waits and goes on by itself once the device has room. Nothing is deleted."
                .to_string(),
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
                "The device keeps its copy; nothing is deleted on either side.",
                "Turn off",
                move || crate::window::folder_queued(folders::remove(&id, BUCKET_ID)),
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
                "Empty the Bucket on the device too?",
                "Everything in it is removed from the device (to its trash).",
                "Empty it",
                move || crate::window::folder_queued(folders::confirm_empty(&id, BUCKET_ID)),
            );
        });
        notice.add_action(&button);
    }
    Some(notice.root)
}

/// Nothing here yet: the empty state, which teaches the ways in. The page
/// itself takes the drops (no box to aim at).
pub(super) fn empty_zone(device: &DeviceView) -> gtk::Box {
    let inner = crate::window::ui_kit::banner::empty_state_illustrated(
        crate::window::ui_kit::empty_scenes::EmptyKind::Bucket,
        "Nothing in the Bucket yet",
        &format!(
            "Add files or drop them here. They show up on {} too.",
            device.name
        ),
    );
    let inner = inner.root;
    inner.add_css_class("bucket-empty");
    let ways = text(
        "You can also press Ctrl+V, use Files \u{203a} Scripts \u{203a} Add to DeskLink \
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
