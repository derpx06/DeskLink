//! The Files page's transfers: what is moving right now (only while
//! something does, with a way to stop it), what failed and how to put it
//! right, and a flat list of the files received or sent in the last 30
//! days, each a row that opens in the viewer. Sending is the header bar's
//! Send files and a drop anywhere in the window.
//!
//! What a moving card says is decided by [`subtitle`] and [`fraction`],
//! which have no GTK in them and are unit-tested. Moving cards are updated
//! in place four times a second, so a progress bar never flickers and a
//! click on Cancel never lands on a card that was just rebuilt. Thumbnails
//! are made on a worker thread ([`crate::thumbnails`]).
//!
//! Layout: this file holds the rows the page reads, the debug rows, the grid
//! helpers and the [`Page`]; `present::files` is what a card says (no widgets), `live` the
//! moving rows and their timer, `failures` the failed transfers, `cards` the
//! received and sent rows with previews. No cycles.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::{gio, glib};

use adw::subclass::prelude::*;

use super::ui_kit::{self, ButtonKind};
use super::{ellipsized, text, DesklinkWindow};
use crate::device_links::daemon::{DaemonCommand, DaemonHandle};
use crate::device_links::device::DeviceView;
use crate::device_links::transfer_log::LoggedFile;
use crate::device_links::webrtc::transfer_board::TransferRow;

mod cards;
mod failures;
mod live;
use crate::present::files::*;
use crate::present::when::*;
use cards::*;
use failures::*;
use live::*;

// What the rest of the module's parent uses (everything else stays inside).
pub(super) use crate::present::files::{fraction, glyph_for, Filter};
pub(super) use crate::present::when::when_words;
pub(super) use cards::{
    card_tile, fill_preview, forget_pictures, reveal_on_hover, size_and_time, size_cell,
};

/// Often enough that a progress bar looks alive, rarely enough to cost nothing.
const POLL_INTERVAL: Duration = Duration::from_millis(250);

// Debug builds only: transfers injected by the `e2e` action, for screenshots.
#[cfg(debug_assertions)]
thread_local! {
    pub(crate) static FAKE_ROWS: RefCell<Vec<TransferRow>> = const { RefCell::new(Vec::new()) };
}

/// Whether `row` is `device_id`'s (a row with no phone is every phone's).
/// The one predicate for every surface that shows transfers of the selected
/// phone: Home, the Files page, the sidebar count.
pub(super) fn row_belongs(row: &TransferRow, device_id: &str) -> bool {
    row.device_id == device_id || row.device_id.is_empty()
}

/// `rows` that belong to `device_id`.
pub(super) fn rows_for(device_id: &str, rows: Vec<TransferRow>) -> Vec<TransferRow> {
    rows.into_iter()
        .filter(|row| row_belongs(row, device_id))
        .collect()
}

/// The transfers moving now, injected ones included in debug builds.
pub(super) fn rows(daemon: &DaemonHandle) -> Vec<TransferRow> {
    // Fakes first: one that names a lane is put on the real board.
    #[cfg(debug_assertions)]
    let fakes = debug_rows();
    #[allow(unused_mut)]
    let mut rows = daemon.transfer_rows();
    #[cfg(debug_assertions)]
    rows.extend(fakes);
    rows
}

/// Debug builds, for screenshots: what a `fake-transfer` name can say.
/// `paused:NAME` is a transfer whose link dropped; `fast:NAME`, `secure:NAME`
/// and `internet:NAME` are on that lane (they join the real board, so the row
/// says the lane's words); `failed:NAME|reason` is not moving at all (see
/// [`debug_failures`]).
#[cfg(debug_assertions)]
fn debug_rows() -> Vec<TransferRow> {
    use crate::device_links::webrtc::transfer_board as board;
    let fakes = FAKE_ROWS.with(|fake| fake.borrow().clone());
    let mut shown = Vec::new();
    for mut row in fakes {
        if row.name.starts_with("failed:") {
            continue;
        }
        if let Some(name) = row.name.strip_prefix("paused:") {
            row.name = name.to_string();
            row.paused = true;
        }
        let lane = [
            (
                "fast:",
                crate::device_links::webrtc::transfer_manager::words::fast_lane(),
            ),
            (
                "secure:",
                crate::device_links::webrtc::transfer_manager::words::over_webrtc(),
            ),
            (
                "internet:",
                crate::device_links::webrtc::transfer_manager::words::through_a_relay(),
            ),
        ]
        .into_iter()
        .find(|(prefix, _)| row.name.starts_with(prefix));
        if let Some((prefix, words)) = lane {
            row.name = row.name[prefix.len()..].to_string();
            if board::lane_of(&row.id).is_none() {
                board::begin(row.clone());
                board::set_lane(&row.id, Some(words));
            }
            // The board lists it now.
            continue;
        }
        shown.push(row);
    }
    shown
}

/// Debug builds: the `failed:NAME|reason` fakes, as failures of `device`.
#[cfg(debug_assertions)]
fn debug_failures(device: &str) -> Vec<Failure> {
    FAKE_ROWS.with(|fake| {
        fake.borrow()
            .iter()
            .filter_map(|row| {
                let (name, reason) = row.name.strip_prefix("failed:")?.split_once('|')?;
                Some(Failure {
                    id: row.id.clone(),
                    device_id: device.to_string(),
                    name: name.to_string(),
                    incoming: row.incoming,
                    reason: reason_words(&reason.replace('_', " ")),
                    retry: Some(std::path::PathBuf::from("/tmp").join(name)),
                })
            })
            .collect()
    })
}

/// What the page asked the presence worker for, and what it asked it with.
struct Pending {
    entries: Vec<LoggedFile>,
    device: String,
    filter: Filter,
    /// Whether the device has any entry at all (before the filter).
    any: bool,
}

#[derive(Debug)]
pub(super) struct Page {
    /// The Files page below the header bar: `sections` (failures, what
    /// moves, the history) and, at the end, the slot the Bucket and the
    /// phone's photos fill (`bucket::update`). Not scrolled: Files scrolls it.
    pub(super) content: gtk::Box,
    /// Everything but the Bucket's slot: hidden while the Bucket is open.
    pub(super) sections: gtk::Box,
    /// Where the Bucket and the phone's photos go: under what moves.
    pub(super) slot: gtk::Box,
    /// The header bar's two actions: Open received files, Send files.
    open_downloads: gtk::Button,
    choose: gtk::Button,
    /// The rows of the history.
    history: gtk::Box,
    empty: gtk::Box,
    empty_title: gtk::Label,
    empty_body: gtk::Label,
    /// The chips and the sort line above the page (nothing to filter while
    /// there is no history).
    controls: gtk::Box,
    /// Whether there is any history at all (the chips need some).
    any: Cell<bool>,
    /// Grid or list for the history (the view switch's choice).
    list: Rc<Cell<bool>>,
    view_switch: gtk::Box,
    filter: Rc<Cell<Filter>>,
    history_key: RefCell<String>,
    /// The presence check asked for last; a reply to an older one is
    /// dropped. With it, the entries and device name it was asked for.
    generation: Cell<u64>,
    pending: RefCell<Pending>,
    window: glib::WeakRef<DesklinkWindow>,
    /// The selected device: id and name.
    device: Rc<RefCell<(String, String)>>,
    /// Arms the progress timer (see [`follow`]).
    kick: Kick,
}

impl std::fmt::Debug for Pending {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Pending")
    }
}

/// The function that starts the progress timer.
type Start = Rc<dyn Fn()>;

/// What starts the progress timer, once the daemon is known.
#[derive(Clone, Default)]
struct Kick(Rc<RefCell<Option<Start>>>);

impl std::fmt::Debug for Kick {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Kick")
    }
}

impl Kick {
    fn set(&self, start: Start) {
        self.0.replace(Some(start));
    }

    fn run(&self) {
        if let Some(start) = self.0.borrow().as_ref() {
            start();
        }
    }
}

/// Cards a line in the grids: one to five, as wide allows (eight on a big
/// window, `apply_layout`).
pub(super) fn grid() -> gtk::FlowBox {
    let grid = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .homogeneous(true)
        .min_children_per_line(1)
        .max_children_per_line(5)
        .column_spacing(14)
        .row_spacing(14)
        .valign(gtk::Align::Start)
        .build();
    grid.set_widget_name("card-grid");
    grid
}

/// Adds `card` to `grid`; Tab and the arrow keys go card to card, not to
/// the FlowBox's wrapper around each.
pub(super) fn add_card(grid: &gtk::FlowBox, card: &impl IsA<gtk::Widget>) {
    grid.append(card);
    if let Some(child) = card.as_ref().parent() {
        child.set_focusable(false);
    }
}

impl Page {
    /// The chips and the sort line belong to the history, not the open Bucket.
    pub(super) fn show_controls(&self, bucket_open: bool) {
        self.controls.set_visible(self.any.get() && !bucket_open);
    }

    pub(super) fn new(win: &DesklinkWindow) -> Self {
        crate::thumbnails::set_delivery(deliver);
        WINDOW.with(|window| window.replace(win.downgrade()));
        let filter = Rc::new(Cell::new(Filter::All));

        // The header bar's actions: Open received files (secondary), Send files
        // (the one filled button). Their words go to icons on a narrow window.
        let open_downloads = open_downloads_button();
        // The page's one filled button, named as everywhere else.
        let choose = ui_kit::button(
            ButtonKind::Primary,
            "Send files",
            Some("desklink-upload-file-symbolic"),
        );
        mark_narrow(&choose);
        // The shortcut beside the words, in mono (the canvas's "Ctrl O").
        if let Some(content) = choose.child().and_downcast::<gtk::Box>() {
            let hint = text("Ctrl O", &["dl-micro", "dl-kbd-hint"]);
            hint.set_widget_name("compact-hide");
            content.append(&hint);
        }
        choose.set_tooltip_text(Some("Send files to the device (Ctrl+O)"));

        let failures = FailureList::new();
        let moving = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .visible(false)
            .build();
        moving.set_widget_name("moving");
        // One file sits in the middle of a card as tall as the Bucket's.
        moving.set_vexpand(true);
        moving.set_valign(gtk::Align::Center);
        moving.update_property(&[gtk::accessible::Property::Label("Moving now")]);
        // One card beside the Bucket, a row a file: no heading of its own.
        let moving_region = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .css_classes(["dl-moving-column"])
            // Said, or the list's own expanding would stretch the page's top.
            .vexpand(false)
            .build();
        moving_region.append(&moving);
        moving_region.set_visible(false);

        // Filter chips: one choice, scrolling sideways when they do not fit.
        let chips = gtk::Box::builder()
            .spacing(8)
            .css_classes(["files-chips-row"])
            .build();
        chips.update_property(&[gtk::accessible::Property::Label("Show")]);
        let mut first: Option<gtk::ToggleButton> = None;
        for choice in Filter::CHIPS {
            let chip = ui_kit::chip(choice.label(), None, choice == Filter::All);
            match &first {
                Some(first) => chip.set_group(Some(first)),
                None => first = Some(chip.clone()),
            }
            let (filter, window) = (Rc::clone(&filter), win.downgrade());
            chip.connect_toggled(move |chip| {
                if chip.is_active() && filter.replace(choice) != choice {
                    if let Some(window) = window.upgrade() {
                        window.refresh_soon();
                    }
                }
            });
            chips.append(&chip);
        }
        let chips = gtk::ScrolledWindow::builder()
            .child(&chips)
            .hscrollbar_policy(gtk::PolicyType::Automatic)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .hexpand(true)
            .build();
        // The chips and, at the end, how the list is ordered (newest first).
        let controls = gtk::Box::builder()
            .spacing(12)
            .css_classes(["dl-files-controls"])
            .build();
        controls.append(&chips);
        let sort = text("SORT \u{b7} NEWEST", &["dl-micro"]);
        // As high as a chip, from the top: a narrow row is higher, for the scrollbar.
        sort.set_valign(gtk::Align::Start);
        sort.set_height_request(38);
        controls.append(&sort);

        let history = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .css_classes(["files-list"])
            .build();
        history.update_property(&[gtk::accessible::Property::Label("Recent transfers")]);
        let kit_empty = ui_kit::banner::empty_state_illustrated(
            ui_kit::empty_scenes::EmptyKind::Files,
            "No files yet",
            "",
        );
        let (empty, empty_title, empty_body) = (kit_empty.root, kit_empty.title, kit_empty.body);
        empty.set_margin_top(8);
        empty.set_margin_bottom(8);
        // Not said before the first look at the list is done (`draw`).
        empty.set_visible(false);
        let sent_body = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(8)
            .build();
        sent_body.append(&history);
        sent_body.append(&empty);
        let sent = sent_body;

        let sections = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(16)
            .build();
        sections.append(&failures.list);
        sections.append(&sent);
        // What moves (only while something does), then the Bucket (`slot`,
        // filled by `bucket::update`), then what failed and the history.
        let slot = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(16)
            .build();
        let page = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(16)
            .build();
        // The Bucket and, while something moves, its card beside it
        // (stacked on a compact window).
        let top = gtk::Box::builder()
            .spacing(12)
            .css_classes(["dl-files-top"])
            .build();
        top.set_widget_name("responsive");
        slot.set_hexpand(true);
        top.append(&slot);
        top.append(&moving_region);
        // Beside each other they are halves, whatever the words say, so the
        // card keeps its width while a file moves.
        top.bind_property("orientation", &top, "homogeneous")
            .transform_to(|_, side: gtk::Orientation| Some(side == gtk::Orientation::Horizontal))
            .sync_create()
            .build();
        page.append(&controls);
        page.append(&top);
        page.append(&sections);

        let device: Rc<RefCell<(String, String)>> = Rc::default();
        {
            let (window, device) = (win.downgrade(), Rc::clone(&device));
            choose.connect_clicked(move |button| {
                if let Some(daemon) = window.upgrade().and_then(|window| window.daemon()) {
                    super::pick_and_send_files(&daemon, &device.borrow().0, button);
                }
            });
        }
        // Grid or list: two icons in one track, as the canvas has them.
        let list = Rc::new(Cell::new(false));
        let view_switch = gtk::Box::builder()
            .css_classes(["dl-segmented", "dl-view-switch"])
            .build();
        let grid_button = ui_kit::segment_icon("desklink-grid-view-symbolic", "Show as cards");
        let list_button = ui_kit::segment_icon("desklink-view-list-symbolic", "Show as a list");
        list_button.set_group(Some(&grid_button));
        grid_button.set_active(true);
        for (button, as_list) in [(&grid_button, false), (&list_button, true)] {
            let (list, window) = (Rc::clone(&list), win.downgrade());
            button.connect_toggled(move |button| {
                if button.is_active() && list.replace(as_list) != as_list {
                    if let Some(window) = window.upgrade() {
                        if let Some(page) = window.imp().transfers.borrow().as_ref() {
                            page.invalidate();
                        }
                        window.refresh_soon();
                    }
                }
            });
            view_switch.append(button);
        }
        let kick = Kick::default();
        if let Some(daemon) = win.daemon() {
            kick.set(follow(
                &moving,
                daemon,
                Rc::clone(&device),
                Rc::clone(&failures),
            ));
        } else {
            // The daemon is handed over after construction.
            let (window, moving, device, kick) = (
                win.downgrade(),
                moving.clone(),
                Rc::clone(&device),
                kick.clone(),
            );
            glib::idle_add_local_once(move || {
                if let Some(daemon) = window.upgrade().and_then(|window| window.daemon()) {
                    kick.set(follow(&moving, daemon, device, failures));
                }
            });
        }
        open_downloads.connect_clicked(open_downloads_folder);
        Self {
            content: page,
            sections,
            slot,
            open_downloads,
            choose,
            history,
            empty,
            empty_title,
            empty_body,
            controls,
            any: Cell::new(false),
            list,
            view_switch,
            filter,
            history_key: RefCell::default(),
            generation: Cell::new(0),
            pending: RefCell::new(Pending {
                entries: Vec::new(),
                device: String::new(),
                filter: Filter::All,
                any: false,
            }),
            window: win.downgrade(),
            device,
            kick,
        }
    }

    /// Starts following the transfers if something moves or the page shows
    /// (the window calls it on every tick; nothing runs between).
    pub(super) fn kick(&self) {
        self.kick.run();
    }

    /// Puts the page's actions at the end of the title: the view switch, Open
    /// received files, then Send files (the one filled button).
    pub(super) fn install_actions(&self, win: &DesklinkWindow) {
        win.set_title_actions(&[
            self.view_switch.clone().upcast(),
            self.open_downloads.clone().upcast(),
            self.choose.clone().upcast(),
        ]);
    }

    /// Empties the history rows (and their pictures); the next update
    /// draws them again.
    pub(super) fn release_cards(&self) {
        while let Some(child) = self.history.first_child() {
            self.history.remove(&child);
        }
        self.invalidate();
    }

    /// Redraws the history on its next update, e.g. after Remove from List.
    pub(super) fn invalidate(&self) {
        self.history_key.replace(String::new());
    }

    pub(super) fn update(
        &self,
        _win: &DesklinkWindow,
        _daemon: &DaemonHandle,
        device: &DeviceView,
    ) {
        self.device
            .replace((device.id.clone(), device.name.clone()));
        self.kick();
        self.choose.set_sensitive(device.feature_transport_ready);
        self.choose
            .set_tooltip_text(super::unavailable_reason(device).as_deref());

        // The 50 newest are listed, and only they decide a redraw. Whether
        // each is still there is asked of the worker (a stat on a network
        // mount can hang), and the grid is drawn when it answers.
        let filter = self.filter.get();
        let all: Vec<_> = crate::device_links::transfer_log::recent()
            .into_iter()
            .filter(|entry| entry.device_id == device.id)
            .collect();
        let any = !all.is_empty();
        let entries: Vec<_> = all
            .into_iter()
            .filter(|entry| filter.matches(entry))
            .take(50)
            .collect();
        let minute = super::clock_time(glib::DateTime::now_local().ok());
        let key = serde_json::to_string(&(&entries, &device.name, minute, filter.label(), any))
            .unwrap_or_default();
        if *self.history_key.borrow() == key {
            return;
        }
        self.history_key.replace(key);
        let generation = self.generation.get() + 1;
        self.generation.set(generation);
        let paths = entries.iter().map(|entry| entry.path.clone()).collect();
        self.pending.replace(Pending {
            entries,
            device: device.name.clone(),
            filter,
            any,
        });
        crate::thumbnails::check_presence(generation, paths);
    }

    /// Draws the history once the worker says which files are still there.
    fn draw(&self, generation: u64, files: &[crate::thumbnails::Presence]) {
        let Some(win) = self.window.upgrade() else {
            return;
        };
        if generation != self.generation.get() {
            return;
        }
        let (entries, device, filter, any) = {
            let pending = self.pending.borrow();
            (
                pending.entries.clone(),
                pending.device.clone(),
                pending.filter,
                pending.any,
            )
        };
        if files.len() != entries.len() {
            return;
        }
        // Thumbnails kept in memory: only those still listed.
        let keys: HashSet<&String> = files.iter().filter_map(|file| file.key.as_ref()).collect();
        SHOWN.with(|shown| shown.borrow_mut().retain(|key, _| keys.contains(key)));
        while let Some(child) = self.history.first_child() {
            self.history.remove(&child);
        }
        self.empty.set_visible(entries.is_empty());
        // Nothing to filter on a page with no files at all.
        self.any.set(any);
        self.controls.set_visible(any && self.sections.is_visible());
        let (title, body) = empty_words(filter, any, &device);
        self.empty_title.set_label(&title);
        self.empty_body.set_label(&body);
        // What the viewer pages through: the files still there.
        let viewable: Rc<Vec<LoggedFile>> = Rc::new(
            entries
                .iter()
                .zip(files)
                .filter(|(_, file)| file.exists)
                .map(|(entry, _)| entry.clone())
                .collect(),
        );
        // Columns by the width the page has (cards about 260 px, up to 6), so
        // a wide window gets small tiles, not two huge ones. Its own name
        // keeps `apply_layout`'s fixed counts off it.
        let cards = grid();
        cards.set_widget_name("history-grid");
        let list = self.list.get();
        if list {
            // One a line: a row with a small picture.
            cards.set_max_children_per_line(1);
            cards.set_homogeneous(false);
            cards.add_css_class("dl-file-list");
        } else {
            // Fixed 232 px cards, as many a line as the width fits.
            ui_kit::grid::follow_fixed(&cards, 232);
        }
        for (entry, file) in entries.iter().zip(files) {
            let card: gtk::Widget = if file.exists {
                file_row(&win, entry, file.key.as_deref(), &device, &viewable, list).upcast()
            } else {
                missing_row(&win, entry, &device).upcast()
            };
            add_card(&cards, &card);
        }
        self.history.append(&cards);
    }
}

/// A header-bar action that shows only its icon on a narrow window: its
/// words are named for the layout pass (`hide_for_narrow`).
pub(super) fn mark_narrow(button: &gtk::Button) {
    if let Some(label) = button
        .child()
        .and_then(|content| content.last_child())
        .and_downcast::<gtk::Label>()
    {
        label.set_widget_name("narrow-hide");
    }
}

/// The same for a page whose header is fuller (Notes, Notifications): its
/// words go as soon as the page is compact, not only when it is narrow.
pub(super) fn mark_compact(button: &gtk::Button) {
    if let Some(label) = button
        .child()
        .and_then(|content| content.last_child())
        .and_downcast::<gtk::Label>()
    {
        label.set_widget_name("compact-hide");
    }
}

/// "Open received files": the secondary header action.
fn open_downloads_button() -> gtk::Button {
    let button = ui_kit::button(
        ButtonKind::Text,
        "Open received files",
        Some("desklink-folder-symbolic"),
    );
    button.set_tooltip_text(Some(
        "Open the folder your received files are saved in (Downloads/DeskLink)",
    ));
    mark_compact(&button);
    button
}

fn open_downloads_folder(button: &gtk::Button) {
    let Some(dir) = crate::device_links::transfer_log::downloads_dir() else {
        return;
    };
    // Nothing received yet: the folder is made on the first file, not before.
    let _ = std::fs::create_dir_all(&dir);
    gtk::FileLauncher::new(Some(&gio::File::for_path(dir))).launch(
        button.root().and_downcast_ref::<gtk::Window>(),
        gio::Cancellable::NONE,
        crate::window::launched(
            button.root().and_downcast::<gtk::Window>(),
            "the received files",
        ),
    );
}

/// A history row, as the page draws it (for the tests of the whole page).
#[cfg(test)]
pub(super) fn file_row_for_tests(
    win: &DesklinkWindow,
    entry: &LoggedFile,
    viewable: &Rc<Vec<LoggedFile>>,
) -> gtk::Overlay {
    file_row(win, entry, None, "Pixel 9", viewable, false)
}

#[cfg(test)]
mod tests;
