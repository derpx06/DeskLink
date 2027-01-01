//! "Find anything": Ctrl+K opens a search over what the window can do and
//! show (actions, pages, phones, terminals, recent files, notes, snippets,
//! the clipboard history, contacts, settings). `present/find.rs` decides
//! what is listed and how a query ranks it; this file gathers the data from
//! the live window, draws the dialog and maps a chosen row onto the action
//! or command the same button already runs. Nothing is done twice: a row
//! only calls what the Home tiles, the pages and the menus call.
//!
//! The data is in memory, so the list is filtered on every keystroke on the
//! main loop; it is gathered once, when the palette opens.
//!
//! Keys: type to search (from anywhere in the dialog), Up and Down move the
//! selection (the focus goes with it, so a screen reader reads the row),
//! Page Up and Page Down move by a screenful, Home and End by the ends,
//! Enter opens the selected row (the first one is selected for you), Esc
//! closes, Tab moves between the search box and the list, Ctrl+K closes.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::gio;
use gtk::glib;

use super::palette_model::{self as model, Action, Group, Item, PhoneState, Sources, Target};
use super::ui_kit::{self, Tone};
use super::{DesklinkWindow, QuickAction};
use crate::device_links::daemon::DaemonCommand;
use crate::device_links::device::DeviceView;

/// Rows a Page Up or Page Down moves by.
const PAGE_ROWS: isize = 6;

/// The dialog on screen, while there is one. Owned here so that a closure
/// holding a widget never makes a cycle: the handlers hold it weakly.
struct Palette {
    dialog: adw::Dialog,
    window: glib::WeakRef<DesklinkWindow>,
    entry: gtk::SearchEntry,
    list: gtk::ListBox,
    stack: gtk::Stack,
    count: gtk::Label,
    items: Vec<Item>,
    /// The group and the item of each row, top to bottom.
    order: Rc<RefCell<Vec<(Group, usize)>>>,
    /// The row chosen: done once the dialog has gone.
    chosen: RefCell<Option<Target>>,
    /// The dialog is narrow: no key caps, they would squeeze the titles.
    narrow: Cell<bool>,
    /// What had the focus before, to give it back.
    before: glib::WeakRef<gtk::Widget>,
}

thread_local! {
    static OPEN: RefCell<Option<Rc<Palette>>> = const { RefCell::new(None) };
}

/// Opens the palette over `window` (with `query` typed, for the e2e verb), or
/// closes it when it is open already.
pub(super) fn toggle(window: &DesklinkWindow, query: &str) {
    if let Some(open) = OPEN.with(|slot| slot.borrow().clone()) {
        open.dialog.close();
        return;
    }
    // Not over another dialog, as Ctrl+N and Ctrl+O are not.
    if window.visible_dialog().is_some() {
        return;
    }
    let sources = gather(window);
    let items = model::build(&sources);
    present(window, items, &sources, query);
}

/// Whether the palette is on screen.
pub(super) fn is_open() -> bool {
    OPEN.with(|slot| slot.borrow().is_some())
}

/// Whether the focus is in something the person types in, where Ctrl+F is
/// theirs.
pub(super) fn typing_in(window: &DesklinkWindow) -> bool {
    gtk::prelude::GtkWindowExt::focus(window).is_some_and(|focus| {
        focus.is::<gtk::Text>() || focus.is::<gtk::TextView>() || focus.is::<gtk::Editable>()
    })
}

// ── Gathering ─────────────────────────────────────────────────────────────

/// What the palette knows of one phone: its state and its feature rows.
/// Desktop search (`search_actions_for`) reads the same, so the two cannot
/// list different things.
fn phone_part(device: &DeviceView) -> (PhoneState, Vec<model::FeatureEntry>) {
    let base = super::requirements::Facts::now(Some(device));
    (
        PhoneState::from_device(device),
        feature_entries(&super::everything::rows(&super::everything::Facts::now(
            base, device,
        ))),
    )
}

/// The palette's actions for each of `devices`, for GNOME Shell search and
/// KRunner (`crate::search_provider`).
pub(crate) fn search_actions_for(devices: &[DeviceView]) -> Vec<model::SearchAction> {
    let per_phone: Vec<(String, String, Sources)> = devices
        .iter()
        .map(|device| {
            let (phone, features) = phone_part(device);
            (
                device.id.clone(),
                device.name.clone(),
                Sources {
                    paired: true,
                    phone: Some(phone),
                    pages: super::PAGES.to_vec(),
                    features,
                    ..Sources::default()
                },
            )
        })
        .collect();
    // With no phone paired, the actions that live on this computer still are.
    if per_phone.is_empty() {
        let sources = Sources {
            pages: super::PAGES.to_vec(),
            ..Sources::default()
        };
        return model::search_actions(&[(String::new(), String::new(), sources)]);
    }
    model::search_actions(&per_phone)
}

/// Does what search result `(device, title)` stands for, found again in the
/// current list (a change of state since it was shown cannot redirect it).
pub(crate) fn run_search_action(
    window: &DesklinkWindow,
    devices: &[DeviceView],
    device: &str,
    title: &str,
) {
    if let Some(action) = search_actions_for(devices)
        .into_iter()
        .find(|action| action.device == device && action.title == title)
    {
        // It names its own device, whichever the window has selected: the page
        // it opens and the ring it sends are that one's.
        if !device.is_empty() && window.selected_id().as_deref() != Some(device) {
            window.select_device(device);
        }
        run(window, &action.target);
    }
}

/// The palette's rows for Home's feature rows: a row whose button goes
/// somewhere goes there; any other shows the row on the All actions page.
pub(super) fn feature_entries(rows: &[super::everything::Row]) -> Vec<model::FeatureEntry> {
    use super::everything::Go;
    use super::guide::Do;
    rows.iter()
        .map(|row| model::FeatureEntry {
            id: row.id,
            title: row.title.clone(),
            line: row.line.clone(),
            icon: row.icon,
            target: match &row.button {
                Some((_, Go::Do(Do::Run(target)))) => target.clone(),
                _ => Target::Feature(row.id),
            },
        })
        .collect()
}

fn gather(window: &DesklinkWindow) -> Sources {
    let devices: Vec<DeviceView> = window.paired_devices();
    let selected = window.selected_id();
    let contacts = window
        .application()
        .and_downcast::<crate::application::DesklinkApplication>()
        .map(|app| crate::search_provider::paired_contacts(&app))
        .unwrap_or_default();
    let mut sources = model::gather(&devices, selected.as_deref(), contacts);
    sources.features = devices
        .iter()
        .find(|device| Some(&device.id) == selected.as_ref())
        .map(|device| phone_part(device).1)
        .unwrap_or_default();
    sources
}

// ── The dialog ────────────────────────────────────────────────────────────

fn section_title(group: Group) -> gtk::Widget {
    let header = ui_kit::section_header(group.title());
    header.add_css_class("dl-palette-group");
    header.set_margin_top(12);
    header.set_margin_bottom(4);
    header.set_margin_start(20);
    header.set_margin_end(20);
    header.upcast()
}

use ui_kit::search::highlighted;

fn row_for(item: &Item, group: Group, keys: bool, idle: bool, query: &str) -> adw::ActionRow {
    let subtitle = (!(item.subtitle.is_empty() || idle && item.private_subtitle))
        .then_some(item.subtitle.as_str());
    let row = ui_kit::list_row(
        item.icon,
        if group == Group::Actions {
            Tone::Accent
        } else {
            Tone::Neutral
        },
        &item.title,
        subtitle,
    );
    row.add_css_class("dl-palette-row");
    if !query.trim().is_empty() {
        row.set_title(&highlighted(&item.title, query));
        if let Some(subtitle) = subtitle {
            row.set_subtitle(&highlighted(subtitle, query));
        }
    }
    if matches!(item.target, Target::Blocked(_)) {
        // Listed, looks unavailable; choosing it says why, with the fix.
        row.add_css_class("dl-unavailable");
    }
    row.set_activatable(true);
    row.set_title_lines(1);
    row.set_subtitle_lines(1);
    if item.title.ends_with('…') {
        row.set_tooltip_text(Some(&item.title));
    }
    if let Some(accel) = item.accel.filter(|_| keys) {
        // Plain words, as the sidebar writes them ("Ctrl O"); the row itself is
        // what a screen reader reads.
        let words = gtk::accelerator_parse(accel)
            .map(|(key, mods)| gtk::accelerator_get_label(key, mods).replace('+', " "))
            .unwrap_or_default();
        let keys = gtk::Label::builder()
            .label(words)
            .valign(gtk::Align::Center)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build();
        keys.add_css_class("dl-palette-keys");
        row.add_suffix(&keys);
    }
    let spoken = match subtitle {
        Some(subtitle) if matches!(item.target, Target::Blocked(_)) => {
            format!("{}, unavailable: {}", item.title, subtitle)
        }
        Some(subtitle) => format!("{}, {}", item.title, subtitle),
        None => item.title.clone(),
    };
    row.update_property(&[gtk::accessible::Property::Label(&spoken)]);
    row
}

impl Palette {
    /// Lists what `query` finds, selects the first row and says how many.
    fn refill(&self, query: &str) {
        let sections = model::search(&self.items, query);
        let shown = model::count(&sections);
        while let Some(row) = self.list.row_at_index(0) {
            self.list.remove(&row);
        }
        // The order first: the group titles are drawn as rows are added.
        let order: Vec<(Group, usize)> = sections
            .iter()
            .flat_map(|section| section.items.iter().map(|index| (section.group, *index)))
            .collect();
        self.order.replace(order.clone());
        let keys = !self.narrow.get();
        let idle = query.trim().is_empty();
        for (group, index) in order {
            self.list
                .append(&row_for(&self.items[index], group, keys, idle, query));
        }
        self.stack
            .set_visible_child_name(if shown == 0 { "empty" } else { "list" });
        if let Some(first) = self.list.row_at_index(0) {
            self.list.select_row(Some(&first));
        }
        if let Some(scroll) = self.list.ancestor(gtk::ScrolledWindow::static_type()) {
            if let Some(scroll) = scroll.downcast_ref::<gtk::ScrolledWindow>() {
                scroll.vadjustment().set_value(0.0);
            }
        }
        let words = model::count_words(shown, query.trim().is_empty());
        self.count.set_label(&words);
        self.entry
            .update_property(&[gtk::accessible::Property::Description(&words)]);
    }

    fn rows(&self) -> usize {
        self.order.borrow().len()
    }

    fn selected(&self) -> Option<usize> {
        self.list
            .selected_row()
            .and_then(|row| usize::try_from(row.index()).ok())
    }

    /// The focus is in the search box (not on a row).
    fn in_box(&self) -> bool {
        self.dialog.focus().is_none_or(|focus| {
            focus == *self.entry.upcast_ref::<gtk::Widget>() || focus.is_ancestor(&self.entry)
        })
    }

    /// Moves the selection by `by` rows and the focus with it. From the box
    /// the first row is already selected, so Down goes to the second.
    fn move_by(&self, by: isize) {
        let current = self.selected();
        let target = model::step(current.or(Some(0)), self.rows(), by);
        if self.in_box() && target == current.or(Some(0)) {
            return;
        }
        self.focus_row(target);
    }

    fn focus_row(&self, index: Option<usize>) {
        let Some(row) = index.and_then(|index| self.list.row_at_index(index as i32)) else {
            return;
        };
        self.list.select_row(Some(&row));
        row.grab_focus();
    }

    /// The dialog's capture-phase keys. `GtkSearchEntry` binds next/previous
    /// match to Ctrl+G, not the arrows, so Up and Down are ours: from the box
    /// they move to the rows, on a row the list moves itself and only Up from
    /// the first row (back to the box) is ours.
    fn key_pressed(&self, key: gtk::gdk::Key) -> glib::Propagation {
        use gtk::gdk::Key;
        let in_box = self.in_box();
        match key {
            Key::Down | Key::KP_Down if in_box => self.move_by(1),
            Key::Up | Key::KP_Up if in_box => self.move_by(-1),
            Key::Page_Down | Key::KP_Page_Down if in_box => self.move_by(PAGE_ROWS),
            Key::Page_Up | Key::KP_Page_Up if in_box => self.move_by(-PAGE_ROWS),
            Key::Up | Key::KP_Up if self.selected() == Some(0) => {
                self.entry.grab_focus();
            }
            _ => return glib::Propagation::Proceed,
        }
        glib::Propagation::Stop
    }

    /// Chooses row `index`: the dialog goes first, then the row is done.
    fn choose(&self, index: usize) {
        let Some((_, item)) = self.order.borrow().get(index).copied() else {
            return;
        };
        self.chosen.replace(Some(self.items[item].target.clone()));
        self.dialog.close();
    }
}

fn present(window: &DesklinkWindow, items: Vec<Item>, sources: &Sources, query: &str) {
    let entry = ui_kit::search::search_entry("Type to search");
    entry.set_search_delay(0);
    entry.update_property(&[gtk::accessible::Property::Label("Find anything")]);
    let scope = gtk::Label::builder()
        .label(model::scope_line(sources.paired, sources.phone.as_ref()))
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .css_classes(["dl-secondary", "dl-palette-scope"])
        .build();
    let head = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .css_classes(["dl-palette-head"])
        .build();
    // The search row: the field and an Esc key cap (canvas 15).
    let top = gtk::Box::builder().spacing(10).build();
    top.append(&entry);
    top.append(
        &gtk::Label::builder()
            .label("Esc")
            .valign(gtk::Align::Center)
            .css_classes(["dl-mono", "dl-palette-esc"])
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build(),
    );
    head.append(&top);

    let order: Rc<RefCell<Vec<(Group, usize)>>> = Rc::default();
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::Single)
        .activate_on_single_click(true)
        .css_classes(["dl-palette"])
        .build();
    list.update_property(&[gtk::accessible::Property::Label("Results")]);
    {
        // Titles between the groups; only the order is captured.
        let order = Rc::clone(&order);
        list.set_header_func(move |row, before| {
            let order = order.borrow();
            let group_of = |row: &gtk::ListBoxRow| {
                usize::try_from(row.index())
                    .ok()
                    .and_then(|i| order.get(i))
                    .map(|(group, _)| *group)
            };
            let group = group_of(row);
            match group.filter(|group| Some(*group) != before.and_then(group_of)) {
                Some(group) => row.set_header(Some(&section_title(group))),
                None => row.set_header(None::<&gtk::Widget>),
            }
        });
    }
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .focusable(false)
        .child(&list)
        .build();
    let empty = ui_kit::banner::empty_state_illustrated(
        ui_kit::empty_scenes::EmptyKind::NoResults,
        model::NOTHING.0,
        model::NOTHING.1,
    );
    ui_kit::search::follow(&entry, &empty.title, &empty.root);
    let stack = gtk::Stack::builder()
        .vexpand(true)
        .transition_type(gtk::StackTransitionType::Crossfade)
        .build();
    stack.add_named(&scroll, Some("list"));
    stack.add_named(&empty.root, Some("empty"));

    let count = gtk::Label::builder()
        .xalign(0.0)
        .hexpand(true)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .css_classes(["dl-secondary"])
        .accessible_role(gtk::AccessibleRole::Status)
        .build();
    let hint = gtk::Label::builder()
        .label("↑↓ move · ↵ run · Esc close")
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .css_classes(["dl-secondary"])
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    let foot = gtk::Box::builder()
        .spacing(12)
        .css_classes(["dl-palette-foot"])
        .build();
    // The canvas footer: the count and keys at the left, the scope (whose
    // actions these are) at the right.
    foot.append(&count);
    foot.append(&hint);
    scope.set_halign(gtk::Align::End);
    foot.append(&scope);

    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .build();
    content.append(&head);
    content.append(&stack);
    content.append(&foot);
    // Typing anywhere in the dialog goes to the box, so the focus can sit on
    // a row (for a screen reader) and a keystroke still searches.
    entry.set_key_capture_widget(Some(&content));

    // Narrow: the key hints go, the count stays.
    let bin = adw::BreakpointBin::builder()
        .width_request(280)
        .height_request(240)
        .child(&content)
        .build();
    let narrow = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
        adw::BreakpointConditionLengthType::MaxWidth,
        440.0,
        adw::LengthUnit::Sp,
    ));
    narrow.add_setter(&hint, "visible", Some(&false.to_value()));
    narrow.add_setter(&scope, "visible", Some(&false.to_value()));
    bin.add_breakpoint(narrow.clone());

    let dialog = adw::Dialog::builder()
        .title("Find anything")
        .content_width(640)
        .content_height(560)
        .child(&bin)
        .focus_widget(&entry)
        .build();

    // What is typed in the moments before the box is on screen: the keys come
    // here already, but a box that is not shown yet takes none.
    let early = gtk::EventControllerKey::new();
    early.set_propagation_phase(gtk::PropagationPhase::Capture);
    early.connect_key_pressed({
        let entry = entry.downgrade();
        move |_, key, _, state| {
            let plain = !state.intersects(
                gtk::gdk::ModifierType::CONTROL_MASK
                    | gtk::gdk::ModifierType::ALT_MASK
                    | gtk::gdk::ModifierType::SUPER_MASK,
            );
            let letter = key.to_unicode().filter(|c| plain && !c.is_control());
            match (entry.upgrade().filter(|e| !e.is_mapped()), letter) {
                (Some(entry), Some(letter)) => {
                    entry.set_text(&format!("{}{letter}", entry.text()));
                    entry.set_position(-1);
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            }
        }
    });
    dialog.add_controller(early);

    let palette = Rc::new(Palette {
        dialog: dialog.clone(),
        window: window.downgrade(),
        entry: entry.clone(),
        list: list.clone(),
        stack,
        count,
        items,
        order,
        chosen: RefCell::new(None),
        narrow: Cell::new(false),
        before: gtk::prelude::GtkWindowExt::focus(window)
            .map(|w| w.downgrade())
            .unwrap_or_default(),
    });
    wire(&palette);
    for (apply, is_narrow) in [(true, true), (false, false)] {
        let weak = Rc::downgrade(&palette);
        let changed = move |_: &adw::Breakpoint| {
            if let Some(palette) = weak.upgrade() {
                palette.narrow.set(is_narrow);
                palette.refill(&palette.entry.text());
            }
        };
        if apply {
            narrow.connect_apply(changed);
        } else {
            narrow.connect_unapply(changed);
        }
    }
    palette.refill("");
    OPEN.with(|slot| slot.replace(Some(palette)));
    dialog.present(Some(window));
    entry.grab_focus();
    if !query.is_empty() {
        entry.set_text(query);
        entry.set_position(-1);
    }
    // The dialog focuses the box again once it is up, which selects what is
    // typed by then: the next key would replace it. Undone at once, until the
    // box has been up for a moment (nobody has selected anything by then).
    let id = entry.connect_notify_local(Some("selection-bound"), |entry, _| {
        if entry.selection_bounds().is_some() {
            entry.set_position(-1);
        }
    });
    let id = Cell::new(Some(id));
    entry.connect_map(move |entry| {
        if let Some(id) = id.take() {
            let entry = entry.downgrade();
            glib::timeout_add_local_once(std::time::Duration::from_millis(300), move || {
                if let Some(entry) = entry.upgrade() {
                    entry.disconnect(id);
                }
            });
        }
    });
}

fn wire(palette: &Rc<Palette>) {
    let weak = Rc::downgrade(palette);
    palette.entry.connect_changed({
        let weak = weak.clone();
        move |entry| {
            if let Some(palette) = weak.upgrade() {
                palette.refill(&entry.text());
            }
        }
    });
    palette.entry.connect_activate({
        let weak = weak.clone();
        move |_| {
            if let Some(palette) = weak.upgrade() {
                if let Some(index) = palette.selected().or((palette.rows() > 0).then_some(0)) {
                    palette.choose(index);
                }
            }
        }
    });
    palette.entry.connect_next_match({
        let weak = weak.clone();
        move |_| {
            if let Some(palette) = weak.upgrade() {
                palette.move_by(1);
            }
        }
    });
    palette.entry.connect_previous_match({
        let weak = weak.clone();
        move |_| {
            if let Some(palette) = weak.upgrade() {
                palette.move_by(-1);
            }
        }
    });
    // Esc in the box closes the palette (it would only stop the search).
    palette.entry.connect_stop_search({
        let weak = weak.clone();
        move |_| {
            if let Some(palette) = weak.upgrade() {
                palette.dialog.close();
            }
        }
    });
    palette.list.connect_row_activated({
        let weak = weak.clone();
        move |_, row| {
            if let (Some(palette), Ok(index)) = (weak.upgrade(), usize::try_from(row.index())) {
                palette.choose(index);
            }
        }
    });

    // Page Up and Page Down from the box; Up from the first row goes back to
    // it. The list moves itself for everything else.
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed({
        let weak = weak.clone();
        move |_, key, _, _| match weak.upgrade() {
            Some(palette) => palette.key_pressed(key),
            None => glib::Propagation::Proceed,
        }
    });
    palette.dialog.add_controller(keys);

    palette.dialog.connect_closed(move |_| {
        // Takes the palette out of its slot: nothing keeps it after this.
        let Some(palette) = OPEN.with(|slot| slot.borrow_mut().take()) else {
            return;
        };
        let Some(window) = palette.window.upgrade() else {
            return;
        };
        // The focus goes back to where it was; what is chosen may move it
        // again.
        if let Some(widget) = palette.before.upgrade() {
            if widget.root().is_some() {
                widget.grab_focus();
            }
        }
        if let Some(target) = palette.chosen.take() {
            // Out of the dialog's own close: a dialog the action opens needs
            // the window free of this one.
            glib::idle_add_local_once(move || run(&window, &target));
        }
    });
}

// ── Doing what was chosen ─────────────────────────────────────────────────

fn app_action(window: &DesklinkWindow, name: &str) {
    if let Some(app) = window.application() {
        gio::prelude::ActionGroupExt::activate_action(&app, name, None);
    }
}

fn win_action(window: &DesklinkWindow, name: &str, parameter: Option<&glib::Variant>) {
    gio::prelude::ActionGroupExt::activate_action(window, name, parameter);
}

/// What choosing `target` does: the same call the equivalent button makes.
pub(super) fn run(window: &DesklinkWindow, target: &Target) {
    match target {
        Target::Action(action) => run_desk_action(window, *action),
        Target::PhoneAction(device, action) => run_phone_action(window, device, *action),
        Target::Page(name) => {
            let paired = window.selected_is_paired();
            if *name == "settings" && !paired {
                app_action(window, "preferences");
            } else if !window.show_page(name) {
                window.show_feature_toast("Pair a device to open that page");
            }
        }
        Target::Settings(index) => {
            if window.selected_is_paired() {
                super::prefs::show_group(*index);
                window.show_page("settings");
            } else {
                app_action(window, "preferences");
            }
        }
        Target::Phone(id) => window.show_device(id),
        Target::Terminal(id) => crate::device_links::pty::desk::open_on_desktop(id),
        Target::File(path) => {
            let uri = gio::File::for_path(path).uri();
            if gio::AppInfo::launch_default_for_uri(&uri, gio::AppLaunchContext::NONE).is_err() {
                // No path in the log: file names are personal data.
                eprintln!("[UI] Could not open a file from the palette");
                window.show_feature_toast("Could not open the file");
            }
        }
        Target::Note(id) => window.open_note(id),
        Target::Snippet(text) | Target::Clip(text) => {
            gtk::prelude::WidgetExt::clipboard(window).set_text(text);
            window.show_feature_toast("Copied");
        }
        Target::Contact { device, uid } => window.show_contact(device, uid),
        Target::Blocked(need) => super::requirements::explain(window, need),
        Target::Feature(id) => window.show_feature_row(id),
    }
}

fn run_desk_action(window: &DesklinkWindow, action: Action) {
    match action {
        Action::NewNote => window.new_note(),
        Action::NewTerminal => {
            win_action(window, "new-terminal", Some(&"shell".to_variant()));
            // The session opens a window at the desk; the page lists it, so
            // there is something to see here too.
            if window.selected_is_paired() {
                window.show_page("terminals");
            }
        }
        Action::Dial => window.show_dial_pad(),
        Action::PairAnother => win_action(window, "pair-new", None),
        Action::History => app_action(window, "history"),
        Action::Shortcuts => app_action(window, "shortcuts"),
        Action::Guide => win_action(window, "guide", None),
        Action::About => app_action(window, "about"),
        _ => {}
    }
}

/// An action on the phone it was drawn for, if that is still the selected
/// one and it is ready: the Home tiles are greyed the same way, with the same
/// words.
fn run_phone_action(window: &DesklinkWindow, id: &str, action: Action) {
    if window.selected_id().as_deref() != Some(id) {
        window.show_feature_toast("The selected phone changed. Open Find anything again");
        return;
    }
    let Some(daemon) = window.daemon() else {
        window.show_feature_toast("Pair a device first");
        return;
    };
    let Some(device) = window
        .paired_devices()
        .into_iter()
        .find(|device| device.id == id)
    else {
        window.show_feature_toast("Pair a device first");
        return;
    };
    if let Some(reason) = super::unavailable_reason(&device) {
        window.show_feature_toast(&reason);
        return;
    }
    match action {
        Action::SendFiles => win_action(window, "send-files", None),
        Action::SendClipboard => window.quick_action(QuickAction::Clipboard),
        Action::SendLink => {
            super::overview::show_send_link_dialog(daemon, device.id.clone(), &device.name, window)
        }
        Action::Ring => window.quick_action(QuickAction::Ring),
        Action::Nudge => window.quick_action(QuickAction::Ping),
        Action::Lock => window.quick_action(QuickAction::Lock),
        Action::PhoneScreen => {
            crate::remote_control::show_remote_control_dialog(daemon, device.id.clone(), window)
        }
        Action::Insert(index) => {
            if let Some((kind, target, _, _)) = super::insert::CAPTURES.get(index) {
                daemon.send(DaemonCommand::Capture(
                    device.id.clone(),
                    (*kind).into(),
                    (*target).into(),
                ));
            }
        }
        Action::Sound(what, on) => {
            daemon.send(DaemonCommand::Sound(device.id.clone(), what.into(), on))
        }
        // As the Home tile: with no open terminal it offers to start one.
        Action::HandOff => super::overview::hand_off(window, &device.id, &device.name),
        Action::NewNote
        | Action::NewTerminal
        | Action::Dial
        | Action::PairAnother
        | Action::History
        | Action::Shortcuts
        | Action::Guide
        | Action::About => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use adw::subclass::prelude::ObjectSubclassIsExt;

    fn pump() {
        let context = glib::MainContext::default();
        for _ in 0..50 {
            while context.iteration(false) {}
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    #[test]
    fn a_page_is_shown_with_the_key_the_window_binds() {
        for (index, (_, accel)) in super::super::PAGE_ACCELS.iter().enumerate() {
            assert_eq!(model::PAGE_ACCELS_TEXT[index], *accel);
        }
    }

    /// Desktop search and the palette read one source.
    #[test]
    fn the_palette_and_desktop_search_share_one_source() {
        let palette = crate::source_scan::production(include_str!("palette.rs"));
        assert!(palette.contains("fn phone_part("));
        assert!(
            palette.matches("phone_part(").count() >= 3,
            "gather and search both call it"
        );
        let provider = crate::source_scan::production(include_str!("../search_provider.rs"));
        assert!(provider.contains("search_actions_for("));
        assert!(
            !provider.contains("\"Ring \""),
            "no private list of actions"
        );
    }

    /// The same list, through the provider's matching: synonyms find actions,
    /// whole words rank first, and a two-letter term meets titles only.
    #[test]
    fn the_provider_finds_actions_by_the_palettes_titles_and_synonyms() {
        use crate::search_provider::{candidates, matching, Sources as Found};
        let phone = PhoneState::from_device(&super::super::debug_fake_device("paired", "Pixel 9"));
        let found = model::search_actions(&[(
            phone.id.clone(),
            phone.name.clone(),
            Sources {
                paired: true,
                phone: Some(phone),
                ..Sources::default()
            },
        )]);
        let all = candidates(&Found {
            terminals: &[],
            transfers: &[],
            actions: &found,
            notes: &[("n1".to_string(), "Groceries".to_string())],
            contacts: &[],
        });
        let ids = |terms: &[&str]| {
            let terms: Vec<String> = terms.iter().map(|t| t.to_string()).collect();
            matching(&all, &terms)
        };
        assert!(ids(&["ring"])
            .iter()
            .any(|id| id.starts_with("act:") && id.contains(":Ring ")));
        assert!(!ids(&["send"]).is_empty());
        assert!(!ids(&["lock"]).is_empty());
        assert_eq!(ids(&["grocer"]), ["note:n1"]);
        assert!(ids(&["r"]).is_empty(), "one letter finds nothing");
        // "ri" is a title prefix; "fi" would only be in hidden words.
        assert!(!ids(&["ri"]).is_empty());
        let ring_first = ids(&["ring"]);
        assert!(ring_first[0].contains(":Ring "), "{ring_first:?}");
    }

    fn open_palette() -> Rc<Palette> {
        OPEN.with(|slot| slot.borrow().clone())
            .expect("the palette is open")
    }

    /// The dialog opens over the window with the first row selected, filters
    /// as text is typed, says "Nothing matches", chooses with Enter and gives
    /// the focus back. (Needs a display.)
    #[test]
    fn the_palette_opens_filters_chooses_and_gives_the_focus_back() {
        crate::test_display::run(|| {
            let resources = crate::load_resources().expect("the bundled resources");
            gio::resources_register(&resources);
            let app = adw::Application::builder()
                .application_id("derx06.desklink.com.test")
                .build();
            let window = DesklinkWindow::new(&app);
            let (daemon, _commands) = crate::device_links::daemon::DaemonHandle::detached();
            window.set_daemon(daemon);
            let mut phone = super::super::debug_fake_device("paired", "Pixel 9");
            phone.name = "Pixel 9".into();
            window.imp().fake_devices.borrow_mut().push(phone);
            window.select_device(&window.imp().fake_devices.borrow()[0].id.clone());
            window.present();
            let before = gtk::Button::new();
            pump();

            toggle(&window, "");
            pump();
            let open = window.visible_dialog().and_downcast::<adw::Dialog>();
            assert!(open.is_some(), "the palette is the visible dialog");
            let palette = open_palette();
            assert!(palette.rows() > 5, "idle lists the actions");
            assert_eq!(palette.selected(), Some(0), "the first row is selected");
            assert_eq!(palette.stack.visible_child_name().as_deref(), Some("list"));
            assert!(palette.count.label().contains("suggestions"));

            palette.entry.set_text("send fil");
            let first = palette.items[palette.order.borrow()[0].1].title.clone();
            assert_eq!(first, "Send files");
            // Home's feature rows that say "send" and "files" follow it.
            assert!(palette.count.label().contains("result"));
            assert_eq!(palette.selected(), Some(0));

            palette.entry.set_text("qqqzzz");
            assert_eq!(palette.rows(), 0);
            assert_eq!(palette.stack.visible_child_name().as_deref(), Some("empty"));
            assert_eq!(palette.count.label(), "No results");

            // The keys: Down from the box goes to the second row (the first is
            // already selected), the focus with it; Up from the first row
            // comes back to the box; the ends stop.
            palette.entry.set_text("e");
            assert!(palette.rows() > 8, "{} rows", palette.rows());
            assert_eq!(palette.selected(), Some(0));
            palette.entry.emit_by_name::<()>("next-match", &[]);
            assert_eq!(palette.selected(), Some(1));
            assert!(!palette.in_box(), "the focus is on the row");
            palette.move_by(PAGE_ROWS);
            assert_eq!(palette.selected(), Some(1 + PAGE_ROWS as usize));
            palette.move_by(1000);
            assert_eq!(
                palette.selected(),
                Some(palette.rows() - 1),
                "the end stops"
            );
            palette.entry.grab_focus();
            assert!(palette.in_box());

            // Enter opens the selected row: the dialog goes, then the row is
            // done. (Keyboard shortcuts: nothing in this test app answers it.)
            palette.entry.set_text("keyboard shortc");
            assert_eq!(palette.rows(), 1);
            palette.entry.emit_by_name::<()>("activate", &[]);
            pump();
            assert!(
                OPEN.with(|slot| slot.borrow().is_none()),
                "closed after a choice"
            );

            // The focus goes back to where it was; Ctrl+K again closes it.
            let focus_before = window.imp().nav_list.clone();
            focus_before.grab_focus();
            let focus = || gtk::prelude::GtkWindowExt::focus(&window);
            assert_eq!(
                focus().as_ref(),
                Some(focus_before.upcast_ref::<gtk::Widget>()),
                "the list can take the focus"
            );
            toggle(&window, "");
            pump();
            assert!(OPEN.with(|slot| slot.borrow().is_some()));
            assert_ne!(
                focus().as_ref(),
                Some(focus_before.upcast_ref::<gtk::Widget>()),
                "the palette has the focus while open"
            );
            toggle(&window, "");
            pump();
            assert!(OPEN.with(|slot| slot.borrow().is_none()));
            assert!(window.visible_dialog().is_none());
            assert_eq!(
                focus().as_ref(),
                Some(focus_before.upcast_ref::<gtk::Widget>()),
                "the focus is given back"
            );

            // Letters typed at once, before the box is on screen.
            toggle(&window, "s");
            let press = |letter: gtk::gdk::Key| {
                let controllers = open_palette().dialog.observe_controllers();
                for at in 0..controllers.n_items() {
                    if let Some(keys) = controllers
                        .item(at)
                        .and_downcast::<gtk::EventControllerKey>()
                    {
                        let none = gtk::gdk::ModifierType::empty();
                        keys.emit_by_name::<bool>("key-pressed", &[&letter, &0u32, &none]);
                    }
                }
            };
            press(gtk::gdk::Key::e);
            press(gtk::gdk::Key::minus);
            press(gtk::gdk::Key::Return);
            assert_eq!(open_palette().entry.text(), "se-");
            pump();
            press(gtk::gdk::Key::x);
            assert_eq!(
                open_palette().entry.text(),
                "se-",
                "the box takes it itself"
            );
            assert_eq!(open_palette().entry.selection_bounds(), None);
            toggle(&window, "");
            pump();
            drop(before);
        });
    }

    /// A window with one ready phone selected and a daemon whose commands
    /// this test reads. (Needs a display.)
    fn fixture() -> (
        DesklinkWindow,
        std::sync::mpsc::Receiver<DaemonCommand>,
        String,
    ) {
        let resources = crate::load_resources().expect("the bundled resources");
        gio::resources_register(&resources);
        let app = adw::Application::builder()
            .application_id("derx06.desklink.com.test")
            .build();
        let window = DesklinkWindow::new(&app);
        let (daemon, commands) = crate::device_links::daemon::DaemonHandle::detached();
        window.set_daemon(daemon);
        let phone = super::super::debug_fake_device("paired", "Pixel 9");
        let id = phone.id.clone();
        window.imp().fake_devices.borrow_mut().push(phone);
        window.select_device(&id);
        window.present();
        pump();
        while commands.try_recv().is_ok() {}
        (window, commands, id)
    }

    /// A row is done for the phone it was drawn for: not another one, not a
    /// phone that is not ready, and a Sound row does what it said.
    #[test]
    fn a_phone_row_acts_on_its_own_phone_only_while_it_is_ready() {
        crate::test_display::run(|| {
            let (window, commands, id) = fixture();
            let sent = || commands.try_iter().collect::<Vec<_>>();

            run(&window, &Target::PhoneAction(id.clone(), Action::Ring));
            let now = sent();
            assert!(
                matches!(now.as_slice(), [DaemonCommand::SendFindPhone(to)] if *to == id),
                "{now:?}"
            );
            // Sound rows carry the state they were drawn with.
            for turn_on in [true, false] {
                run(
                    &window,
                    &Target::PhoneAction(id.clone(), Action::Sound("phone-mic", turn_on)),
                );
                let now = sent();
                assert!(
                    matches!(now.as_slice(),
                        [DaemonCommand::Sound(to, what, on)] if *to == id && what == "phone-mic" && *on == turn_on),
                    "{now:?}"
                );
            }
            run(&window, &Target::PhoneAction(id.clone(), Action::Insert(0)));
            assert!(matches!(sent().as_slice(), [DaemonCommand::Capture(to, ..)] if *to == id));

            // Drawn for another phone than the selected one: nothing is sent.
            for action in [
                Action::Ring,
                Action::Lock,
                Action::Nudge,
                Action::SendClipboard,
            ] {
                run(
                    &window,
                    &Target::PhoneAction("some-other-phone".into(), action),
                );
            }
            assert!(
                sent().is_empty(),
                "the selection changed since the row was drawn"
            );

            // The selected phone went away: the Home tiles are greyed, so is this.
            let away = super::super::debug_fake_device("unreachable", "Pixel 9");
            let away_id = away.id.clone();
            window.imp().fake_devices.borrow_mut().push(away);
            window.select_device(&away_id);
            for action in [
                Action::Ring,
                Action::Lock,
                Action::Sound("desk-sound", true),
            ] {
                run(&window, &Target::PhoneAction(away_id.clone(), action));
            }
            assert!(sent().is_empty(), "not ready, nothing sent");
            // And the row of the phone that was selected is not this one's.
            run(&window, &Target::PhoneAction(id, Action::Ring));
            assert!(sent().is_empty());
        });
    }

    /// Up and Down reach the rows from the search box through the dialog's
    /// own key controller (the entry binds them to nothing); a row moves
    /// itself, and Up from the first returns to the box. Ctrl+F does not
    /// reach the page's search while the palette is open.
    #[test]
    fn the_arrows_move_from_the_box_and_back_and_ctrl_f_leaves_the_palette_alone() {
        use gtk::gdk::{Key, ModifierType};
        crate::test_display::run(|| {
            let (window, _commands, _id) = fixture();
            toggle(&window, "");
            pump();
            let palette = open_palette();
            palette.entry.set_text("e");
            assert!(palette.rows() > 3);
            assert!(palette.in_box());
            let controller = palette
                .dialog
                .observe_controllers()
                .into_iter()
                .filter_map(|c| c.ok())
                .filter_map(|c| c.downcast::<gtk::EventControllerKey>().ok())
                .find(|c| c.propagation_phase() == gtk::PropagationPhase::Capture)
                .expect("the dialog's capture-phase key controller");
            let press = |key: Key| {
                controller
                    .emit_by_name::<bool>("key-pressed", &[&key, &0u32, &ModifierType::empty()])
            };
            assert!(press(Key::Down), "Down from the box is handled");
            assert_eq!(palette.selected(), Some(1));
            assert!(!palette.in_box(), "the focus went to the row");
            assert!(!press(Key::Down), "on a row the list moves itself");
            assert!(!press(Key::Up), "Up from the second row is the list's");
            palette.move_by(-1);
            assert_eq!(palette.selected(), Some(0));
            assert!(press(Key::Up), "Up from the first row goes back to the box");
            assert!(palette.in_box());
            assert!(!press(Key::Up) || palette.selected() == Some(0));
            assert!(press(Key::Page_Down));
            assert_eq!(palette.selected(), Some(PAGE_ROWS as usize));
            assert!(!press(Key::a), "letters are the box's");

            // Ctrl+F (the terminals' search) leaves the open palette alone.
            win_action(&window, "toggle-search", None);
            pump();
            assert!(is_open(), "Ctrl+F is not Ctrl+K");
            toggle(&window, "");
            pump();
            assert!(!is_open());
        });
    }

    /// Opening the palette shows no snippet and none of a note's text: those
    /// can be secrets on a shared screen.
    #[test]
    fn idle_rows_show_no_snippets_and_no_note_text() {
        crate::test_display::run(|| {
            let items = vec![
                Item::probe_note("Groceries", "milk, eggs"),
                Item::probe_snippet("ssh login", "ssh user@secret"),
            ];
            let idle = model::search(&items, "");
            assert_eq!(model::count(&idle), 1, "no snippet idle");
            let note = &items[idle[0].items[0]];
            let hidden = row_for(note, Group::Notes, true, true, "");
            assert!(hidden.subtitle().is_none_or(|s| s.is_empty()), "title only");
            let typed = row_for(note, Group::Notes, true, false, "");
            assert_eq!(typed.subtitle().as_deref(), Some("milk, eggs"));
            assert_eq!(model::count(&model::search(&items, "ssh")), 1);
        });
    }

    /// What was typed is marked in the title and the subtitle of a result
    /// (bold on an accent tint); the words stay the words.
    #[test]
    fn the_typed_text_is_marked_in_a_result() {
        crate::test_display::run(|| {
            let items = [Item::probe_note("Quiz prep", "Chapters 4 to 7")];
            let note = &items[0];
            let row = row_for(note, Group::Notes, true, false, "qui");
            let title = row.title();
            assert!(
                title.starts_with("<span weight=\"bold\" bgcolor=\"#")
                    && title.contains(">Qui</span>z prep"),
                "{title}"
            );
            assert_eq!(row.subtitle().as_deref(), Some("Chapters 4 to 7"));
            let row = row_for(note, Group::Notes, true, false, "chap");
            // Read from the drawn label: libadwaita 1.5 and 1.7 hand `subtitle()` back with the
            // markup stripped (the row still draws it), newer ones return the markup.
            fn drawn_labels(widget: &gtk::Widget, out: &mut Vec<String>) {
                if let Some(label) = widget.downcast_ref::<gtk::Label>() {
                    out.push(label.label().to_string());
                }
                let mut child = widget.first_child();
                while let Some(next) = child {
                    drawn_labels(&next, out);
                    child = next.next_sibling();
                }
            }
            let mut drawn = Vec::new();
            drawn_labels(row.upcast_ref(), &mut drawn);
            assert!(
                drawn.iter().any(|s| s.contains(">Chap</span>ters 4 to 7")),
                "{drawn:?}"
            );
            // Nothing typed, nothing marked.
            assert_eq!(
                row_for(note, Group::Notes, true, false, "").title(),
                "Quiz prep"
            );
            // Markup characters in the words are escaped, never parsed.
            let marked = highlighted("A & B <i>", "b");
            assert!(
                marked.starts_with("A &amp; <span") && marked.ends_with(">B</span> &lt;i&gt;"),
                "{marked}"
            );
        });
    }
}
