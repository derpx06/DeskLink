//! The Notes page (F6): the user's notes, here and on the phone, as a grid
//! of note cards (or a list beside the editor, chosen in the header and
//! remembered). A slim row of filters (All, Pinned, Reminders, Tasks) and a
//! search sit above them. A card opens the editor (`notes_editor`): the note
//! shown rendered as you write it. Tasks are read out of the text, so they
//! sync as text; pins sync as before; colours and reminders stay on this
//! computer (`notes_local`, `notes_reminder`).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};

use super::notes_editor::{self as ed, Editor, Event};
use super::notes_local as local;
use super::notes_md::{self as md, Query, Task};
use super::notes_reminder as rem;
use super::ui_kit::{self, ButtonKind};
use super::{clipboard, toast_from, DesklinkWindow};
use crate::device_links::notes::{self, Note};

/// Reminders are checked this often.
const REMIND_EVERY: u32 = 15;

/// Which notes the page shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum View {
    All,
    Pinned,
    Recent,
    Tasks,
    Reminders,
    Archive,
    Trash,
}

/// "Recent": changed within a week.
const RECENT_MS: i64 = 7 * 24 * 3600 * 1000;

impl View {
    const ALL: [View; 7] = [
        View::All,
        View::Pinned,
        View::Recent,
        View::Tasks,
        View::Reminders,
        View::Archive,
        View::Trash,
    ];

    /// Whether `note` (a trashed one only in [`View::Trash`], whose list is
    /// the trash) belongs to this view at `now` (ms).
    fn includes(self, note: &Note, now: i64) -> bool {
        match self {
            Self::Trash => true,
            Self::Archive => note.is_archived(),
            Self::All | Self::Tasks | Self::Reminders => !note.is_archived(),
            Self::Pinned => note.pinned && !note.is_archived(),
            Self::Recent => !note.is_archived() && now - note.modified < RECENT_MS,
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::All => "All notes",
            Self::Pinned => "Pinned",
            Self::Reminders => "Reminders",
            Self::Tasks => "To-dos",
            Self::Recent => "Recent",
            Self::Archive => "Archive",
            Self::Trash => "Trash",
        }
    }

    #[cfg(any(debug_assertions, test))]
    fn key(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Pinned => "pinned",
            Self::Reminders => "reminders",
            Self::Tasks => "tasks",
            Self::Recent => "recent",
            Self::Archive => "archive",
            Self::Trash => "trash",
        }
    }

    #[cfg(any(debug_assertions, test))]
    fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|view| view.key() == key)
    }

    /// Lists of tasks or reminders, not of notes.
    fn is_items(self) -> bool {
        matches!(self, Self::Tasks | Self::Reminders)
    }

    /// What an empty list says: (title, words).
    fn empty(self) -> (&'static str, &'static str) {
        match self {
            Self::Pinned => (
                "Nothing pinned",
                "Pin a note from its card or header to keep it first.",
            ),
            Self::Reminders => (
                "No reminders",
                "Use the bell in a note to be reminded on this computer.",
            ),
            Self::Tasks => ("No to-dos", "Checklist items in a note appear here."),
            Self::Recent => ("Nothing recent", "Notes changed this week appear here."),
            Self::Archive => (
                "Nothing archived",
                "Archive a note from its menu to tuck it away. It stays in search.",
            ),
            Self::Trash => (
                "The trash is empty",
                "Deleted notes stay here for 30 days, then go for good.",
            ),
            _ => ("No matching notes", "Try other words."),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TaskShow {
    Open,
    Done,
    All,
}

#[derive(Debug, Default)]
struct NoteIndex {
    tasks: Vec<Task>,
}

/// A note is read for tasks only up to this size.
const INDEX_LIMIT: usize = 400_000;

/// marks and its bold, italic and code marks left out.
pub(in crate::window) fn plain_words(line: &str) -> String {
    // An attachment's line is its name, not the reference's text.
    match crate::device_links::notes::parse_ref(line) {
        Some(reference) => reference.name,
        None => md::plain_line(line),
    }
}

fn body_lines(note: &Note) -> impl Iterator<Item = &str> {
    let label = note.label();
    note.body
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .filter(move |line| line.trim_start_matches(['#', ' ']) != label)
}

/// A note's first line other than its title, as plain words ("" when it has none).
pub(in crate::window) fn preview_of(note: &Note) -> String {
    body_lines(note).next().map(plain_words).unwrap_or_default()
}

/// Fires the reminders that are due (a notification each); whether any was.
/// Needs no window: the app's own tick calls it too (the autostarted service
/// has none), and a locked or blocked vault is left alone, not read as "note
/// gone".
fn fire_due_reminders() -> bool {
    if !notes::available() {
        return false;
    }
    let (now, tz, clock12) = (now_secs(), glib::TimeZone::local(), rem::clock_12h());
    let due: Vec<(String, i64)> = local::read(|l| {
        l.reminders_by_time(now)
            .into_iter()
            .filter_map(|(id, r)| rem::due(&r, &tz, now).map(|fire| (id, fire)))
            .collect()
    });
    if due.is_empty() {
        return false;
    }
    let all = notes::every_note();
    for (id, fire) in due {
        let note = all.iter().find(|(_, note)| note.id == id).map(|(_, n)| n);
        match (note, local::read(|l| l.reminder(&id))) {
            (Some(note), Some(r)) => {
                let (title, body) =
                    rem::notification(&r, &note.label(), now, &tz, clock12, &card_preview(note));
                let notification = crate::application::desk_notification(&title);
                notification.set_body(Some(&body));
                let target = id.to_variant();
                notification.add_button_with_target_value(
                    "Snooze 10 min",
                    "app.note-snooze",
                    Some(&target),
                );
                notification.add_button_with_target_value(
                    "Open note",
                    "app.note-open",
                    Some(&target),
                );
                notification.set_default_action_and_target_value("app.note-open", Some(&target));
                if let Some(app) = gio::Application::default() {
                    app.send_notification(Some(&format!("note-reminder-{id}")), &notification);
                }
                local::change(|l| l.with_reminder(&id, |r| rem::mark_told(r, fire)));
            }
            _ => local::change(|l| l.set_reminder(&id, None)),
        }
    }
    true
}

/// What the app's tick does for notes with no window open.
pub(crate) fn tick_reminders() {
    if notes::available() {
        fire_due_reminders();
        notes::purge_expired(now_secs() * 1000);
    }
}

/// The first words of a note's text, for its card: up to 3 lines' worth.
fn card_preview(note: &Note) -> String {
    let mut out = String::new();
    for line in body_lines(note).take(6) {
        let words = plain_words(line);
        if words.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&words);
        if out.chars().count() > 240 {
            break;
        }
    }
    out.chars().take(240).collect()
}

pub(in crate::window) fn modified_words(modified: i64) -> String {
    let now = glib::DateTime::now_local().ok();
    glib::DateTime::from_unix_local(modified / 1000)
        .ok()
        .zip(now.as_ref())
        .map(|(when, now)| crate::present::when::time_label(now, &when))
        .unwrap_or_default()
}

fn now_secs() -> i64 {
    glib::real_time() / 1_000_000
}

/// How the notes are laid out: a grid of cards (the default), or a list
/// beside the editor. Kept as the local pref `list_view`.
fn grid_wanted() -> bool {
    !local::read(|l| l.list_view())
}

struct Inner {
    shell: gtk::Stack,
    /// The notebook picker of the blank page.
    elsewhere: gtk::MenuButton,
    split: adw::NavigationSplitView,
    list: gtk::ListBox,
    grid: Rc<super::ui_kit::masonry::Masonry>,
    items: gtk::ListBox,
    list_stack: gtk::Stack,
    search: gtk::SearchEntry,
    editor: Rc<Editor>,
    tidy: gtk::Button,
    empty_trash: gtk::Button,
    tag_row: gtk::FlowBox,
    /// The `#tag` the list is narrowed to.
    tag: RefCell<Option<String>>,
    tasks_bar: gtk::Box,
    title_label: gtk::Label,
    count: gtk::Label,
    filters: Vec<(View, gtk::ToggleButton)>,
    none_title: gtk::Label,
    none_body: gtk::Label,
    mode_grid: gtk::ToggleButton,
    mode_list: gtk::ToggleButton,
    view: Cell<View>,
    query: RefCell<Query>,
    task_show: Cell<TaskShow>,
    index: RefCell<HashMap<String, (i64, Rc<NoteIndex>)>>,
    item_text: RefCell<HashMap<String, String>>,
    /// The notes the current view lists (by id), in order.
    listed: RefCell<Vec<String>>,
    grid_mode: Cell<bool>,
    shown: Cell<u64>,
}

#[derive(Clone)]
pub(super) struct Page {
    pub(super) root: gtk::Widget,
    /// The header's actions: the grid/list switch and "New note" (the one
    /// filled action). The window puts them in the header bar (the solo
    /// view in its own).
    pub(super) bar: gtk::Box,
    pub(super) add: gtk::Button,
    inner: Rc<Inner>,
}

impl std::fmt::Debug for Page {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("notes::Page")
    }
}

/// A grid card's preview: up to 8 lines of the note read from its Markdown
/// (`md::card_lines`), a long line cut at 160 characters, 600 in all. The flag
/// says more was left out (the card fades its last line).
fn grid_preview(note: &Note) -> (String, bool) {
    let lines = md::card_lines(&note.body, &note.label());
    let mut out = String::new();
    let mut more = false;
    for (n, line) in lines.iter().enumerate() {
        if n >= 8 || out.chars().count() > 600 {
            more = true;
            break;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        let cut: String = line.chars().take(160).collect();
        more |= cut.len() < line.len();
        out.push_str(&cut);
    }
    (out.chars().take(600).collect(), more)
}

/// About how tall a grid card is, for dealing it into a column: the title, the
/// preview wrapped at `per_line` characters (8 lines at most; "No text yet" is
/// one), a chip and the footer. Between 96 and 260 px.
fn card_height(preview: &str, per_line: usize, chip: bool) -> i32 {
    let per_line = per_line.max(8);
    let lines: usize = if preview.is_empty() {
        1
    } else {
        preview
            .lines()
            .map(|l| l.chars().count().div_ceil(per_line).max(1))
            .sum()
    };
    let body = 18 * lines.min(8) as i32;
    (16 + 22 + 8 + body + 8 + if chip { 32 } else { 0 } + 30 + 12).clamp(96, 260)
}

fn menu_item(label: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .label(label)
        .css_classes(["flat", "dl-menu-item"])
        .build();
    if let Some(child) = button.child().and_downcast::<gtk::Label>() {
        child.set_xalign(0.0);
    }
    button
}

/// The paired phones as `(id, name)`, from the window `widget` is in.
fn paired_of(widget: &impl IsA<gtk::Widget>) -> Vec<(String, String)> {
    widget
        .root()
        .and_downcast::<DesklinkWindow>()
        .map(|window| {
            window
                .paired_devices()
                .into_iter()
                .map(|device| (device.id, device.name))
                .collect()
        })
        .unwrap_or_default()
}

/// A notebook's name in the picker: an unpaired phone's says so.
fn notebook_words(book: &notes::Notebook) -> String {
    if book.paired {
        book.name.clone()
    } else {
        format!("{} (not paired)", book.name)
    }
}

/// Shows the notebook of the phone the window is about, when that phone
/// changes: one picked by hand stays until then. (Chosen here, not when the
/// picker appears: an empty notebook has no picker, so the first note from a
/// phone never showed.)
pub(super) fn follow_phone(window: &DesklinkWindow, phone: &str) {
    use adw::subclass::prelude::ObjectSubclassIsExt;
    let imp = window.imp();
    if !notes::available() || imp.notebook_for.borrow().as_deref() == Some(phone) {
        return;
    }
    // What is being typed belongs to the notebook still on show: it stays while it cannot be saved.
    if !window.flush_unsaved() {
        return;
    }
    imp.notebook_for.replace(Some(phone.to_string()));
    notes::select(phone);
    for picker in super::named_widgets(window.upcast_ref(), PICKER) {
        if let Some(picker) = picker.downcast_ref() {
            label_picker(picker);
        }
    }
}

const PICKER: &str = "notebook-picker";

/// Puts the selected notebook's name on `button`.
fn label_picker(button: &gtk::MenuButton) {
    let books = notes::notebooks(&paired_of(button));
    let selected = notes::selected();
    let words = books
        .iter()
        .find(|book| book.id == selected)
        .map_or_else(|| "This computer".to_string(), notebook_words);
    if let Some(label) = button.child().and_downcast::<gtk::Label>() {
        label.set_label(&words);
    }
    button.set_tooltip_text(Some(&format!(
        "Notebook: {words}. Each device syncs only its own notebook; a note made here goes to the one shown."
    )));
}

/// The notebook picker: one notebook per paired phone, "This computer" (syncs
/// with no phone) and an unpaired phone's, kept until deleted here.
pub(super) fn notebook_picker() -> gtk::MenuButton {
    let button = gtk::MenuButton::builder()
        .valign(gtk::Align::Center)
        .css_classes(["flat", "dl-notebook-picker"])
        .name(PICKER)
        .always_show_arrow(true)
        .build();
    // Ellipsized, so a long phone name never widens the page header.
    button.set_child(Some(
        &gtk::Label::builder()
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .max_width_chars(14)
            .build(),
    ));
    button.update_property(&[gtk::accessible::Property::Label("Notebook")]);
    let popover = gtk::Popover::new();
    button.set_popover(Some(&popover));
    button.connect_map(label_picker);
    {
        let button = button.downgrade();
        popover.connect_show(move |popover| {
            let Some(button) = button.upgrade() else {
                return;
            };
            fill_picker(&button, popover);
        });
    }
    button
}

fn fill_picker(button: &gtk::MenuButton, popover: &gtk::Popover) {
    let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let selected = notes::selected();
    for book in notes::notebooks(&paired_of(button)) {
        let row = gtk::Box::builder().spacing(4).build();
        let words = format!(
            "{}{} \u{b7} {} {}",
            if book.id == selected { "\u{2713} " } else { "" },
            notebook_words(&book),
            book.notes,
            if book.notes == 1 { "note" } else { "notes" }
        );
        let item = menu_item(&words);
        item.set_hexpand(true);
        {
            let (id, button, popover) = (book.id.clone(), button.clone(), popover.clone());
            item.connect_clicked(move |_| {
                popover.popdown();
                // Text that could not be saved belongs to the notebook on show.
                let window = button.root().and_downcast::<DesklinkWindow>();
                if window.is_some_and(|window| !window.flush_unsaved()) {
                    toast_from(
                        &button,
                        "The open note is not saved yet. It may be too long: shorten it, then switch.",
                    );
                    return;
                }
                notes::select(&id);
                label_picker(&button);
            });
        }
        row.append(&item);
        if !book.paired {
            let delete = ui_kit::icon_button(
                "desklink-delete-symbolic",
                &format!("Delete the notebook of {}", book.name),
            );
            let (book, button, popover) = (book.clone(), button.clone(), popover.clone());
            delete.connect_clicked(move |_| {
                popover.popdown();
                let (id, label) = (book.id.clone(), button.clone());
                confirm(
                    &button,
                    &format!("Delete the notebook of {}?", book.name),
                    &format!(
                        "Its {} {} and snippets are deleted from this computer. {} is not paired, so nothing changes on it.",
                        book.notes,
                        if book.notes == 1 { "note" } else { "notes" },
                        book.name
                    ),
                    "_Delete",
                    move || {
                        notes::delete_notebook(&id);
                        label_picker(&label);
                    },
                );
            });
            row.append(&delete);
        }
        list.append(&row);
    }
    popover.set_child(Some(&list));
}

/// "Move to <notebook>" items for note `id`, filled when its menu opens.
fn fill_move_items(
    into: &gtk::Box,
    id: &str,
    popover: &gtk::Popover,
    anchor: &gtk::Widget,
    weak: &std::rc::Weak<Inner>,
) {
    while let Some(child) = into.first_child() {
        into.remove(&child);
    }
    let selected = notes::selected();
    for book in notes::notebooks(&paired_of(anchor)) {
        if book.id == selected || !book.paired {
            continue;
        }
        let item = menu_item(&format!("Move to {}", book.name));
        let (id, popover, anchor, weak) = (
            id.to_string(),
            popover.clone(),
            anchor.clone(),
            weak.clone(),
        );
        item.connect_clicked(move |_| {
            popover.popdown();
            let Some(inner) = weak.upgrade() else {
                return;
            };
            let open = (inner.editor.open.borrow().as_ref()).is_some_and(|(open, _)| *open == id);
            if open && inner.holds_unsaved() {
                return;
            }
            match notes::move_note(&id, &book.id) {
                Ok(()) => {
                    toast_from(&anchor, &format!("Moved to {}", book.name));
                    inner.after_removal(&id);
                }
                Err(error) => toast_from(&anchor, &error),
            }
        });
        into.append(&item);
    }
}

impl Inner {
    /// The reminder chip's words and tone for a note's card, if it has one.
    fn reminder_chip(local: &local::Local, id: &str) -> Option<(String, &'static str)> {
        let r = local.reminder(id)?;
        let now = now_secs();
        let words = rem::chip_words(&r, now, &glib::TimeZone::local(), rem::clock_12h());
        Some((
            words,
            if rem::overdue(&r, now) {
                "error"
            } else {
                "accent"
            },
        ))
    }

    /// What a screen reader says of a card.
    fn spoken(note: &Note, chip: Option<&str>) -> String {
        let mut spoken = vec![note.label()];
        if note.pinned {
            spoken.push("pinned".into());
        }
        spoken.extend(chip.map(str::to_string));
        spoken.push(modified_words(note.modified));
        spoken.join(", ")
    }

    /// A note's foot line: its reminder chip, when it has one.
    fn foot(note: &Note, local: &local::Local) -> (gtk::Box, Option<String>) {
        let foot = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .build();
        foot.set_widget_name("note-line");
        let chip = Self::reminder_chip(local, &note.id);
        if let Some((words, tone)) = &chip {
            // Whole, never cut: it says what and when ("Meeting · Fri 17:00 ·
            // reminder 10 min before").
            let label = ed::chip(words, tone);
            label.set_wrap(true);
            label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
            label.set_xalign(0.0);
            label.set_halign(gtk::Align::Start);
            foot.append(&label);
        }
        foot.set_visible(chip.is_some());
        (foot, chip.map(|(words, _)| words))
    }

    /// When the note changed, in mono.
    fn when_label(note: &Note) -> gtk::Label {
        gtk::Label::builder()
            .label(modified_words(note.modified))
            .halign(gtk::Align::End)
            .css_classes(["dl-secondary", "dl-when"])
            .build()
    }

    /// A note's card in the list beside the editor.
    fn card(&self, note: &Note, local: &local::Local, terms: &[String]) -> gtk::ListBoxRow {
        let column = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(4)
            .build();
        let head = gtk::Box::builder().spacing(6).build();
        let title = super::ellipsized(&note.label(), &["dl-note-title"]);
        title.set_xalign(0.0);
        title.set_hexpand(true);
        if !terms.is_empty() {
            title.set_markup(&md::highlight_markup(&note.label(), terms));
        }
        head.append(&title);
        if note.pinned {
            head.append(&pin_mark());
        }
        // The canvas's row: the time in mono at the end of the title's line,
        // one line of the words under it.
        head.append(&Self::when_label(note));
        column.append(&head);
        let preview = card_preview(note);
        if !preview.is_empty() {
            let label = gtk::Label::builder()
                .label(&preview)
                .xalign(0.0)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .css_classes(["dl-secondary", "dl-note-preview"])
                .build();
            if !terms.is_empty() {
                label.set_markup(&md::highlight_markup(&preview, terms));
            }
            column.append(&label);
        }
        let (foot, chip) = Self::foot(note, local);
        column.append(&foot);
        let row = gtk::ListBoxRow::builder()
            .child(&column)
            .css_classes(["dl-note-card"])
            .build();
        row.set_widget_name(&note.id);
        row.update_property(&[gtk::accessible::Property::Label(&Self::spoken(
            note,
            chip.as_deref(),
        ))]);
        row
    }

    /// A note's card in the grid, as high as its content: the title, up to
    /// eight lines of the note (faded when more was left out, "No text yet" in
    /// faint italics when there are none), its reminder chip, and a quiet
    /// footer with the pin mark and the time. On hover and keyboard focus
    /// Preview, Pin and a menu take the footer's right end over the time, so
    /// nothing moves. Returns the card and the height it is dealt by.
    fn grid_card(
        self: &Rc<Self>,
        note: &Note,
        local: &local::Local,
        terms: &[String],
    ) -> (gtk::Box, i32) {
        let view = self.view.get();
        let column = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(8)
            .focusable(true)
            .css_classes(["dl-gcard"])
            .build();
        let title = super::ellipsized(&note.label(), &["dl-note-title"]);
        title.set_xalign(0.0);
        title.set_hexpand(true);
        if !terms.is_empty() {
            title.set_markup(&md::highlight_markup(&note.label(), terms));
        }
        column.append(&title);

        let (preview, more) = grid_preview(note);
        if preview.is_empty() {
            column.append(
                &gtk::Label::builder()
                    .label("No text yet")
                    .xalign(0.0)
                    .css_classes(["dl-gcard-empty"])
                    .build(),
            );
        } else {
            let label = gtk::Label::builder()
                .label(&preview)
                .xalign(0.0)
                .yalign(0.0)
                .wrap(true)
                .wrap_mode(gtk::pango::WrapMode::WordChar)
                .lines(8)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .css_classes(["dl-gcard-preview"])
                .build();
            if !terms.is_empty() {
                label.set_markup(&md::highlight_markup(&preview, terms));
            }
            let overlay = gtk::Overlay::builder().child(&label).build();
            if more {
                overlay.add_overlay(
                    &gtk::Box::builder()
                        .valign(gtk::Align::End)
                        .height_request(28)
                        .can_target(false)
                        .css_classes(["dl-gcard-fade"])
                        .build(),
                );
            }
            column.append(&overlay);
        }
        let chip = Self::reminder_chip(local, &note.id);
        if let Some((words, tone)) = &chip {
            // Whole, never cut: it says what and when.
            let label = ed::chip(words, tone);
            label.set_wrap(true);
            label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
            label.set_xalign(0.0);
            label.set_halign(gtk::Align::Start);
            column.append(&label);
        }

        // The footer: the pin mark and the time; the actions over the time.
        let id = note.id.clone();
        let peek = ui_kit::icon_button("desklink-visibility-symbolic", "Preview this note");
        let pin = gtk::ToggleButton::builder()
            .icon_name(if note.pinned {
                "desklink-keep-filled-symbolic"
            } else {
                "desklink-keep-symbolic"
            })
            .active(note.pinned)
            .css_classes(["dl-icon-btn"])
            .build();
        let pin_words = if note.pinned {
            "Unpin"
        } else {
            "Pin to the top"
        };
        pin.set_tooltip_text(Some(pin_words));
        pin.update_property(&[gtk::accessible::Property::Label(pin_words)]);
        let menu = gtk::MenuButton::builder()
            .icon_name("desklink-more-vert-symbolic")
            .tooltip_text("More")
            .css_classes(["dl-icon-btn"])
            .build();
        menu.update_property(&[gtk::accessible::Property::Label("More")]);
        let actions = gtk::Box::builder()
            .halign(gtk::Align::End)
            .valign(gtk::Align::Center)
            .css_classes(["dl-gcard-acts"])
            .build();
        pin.set_visible(view != View::Trash);
        for button in [
            peek.upcast_ref::<gtk::Widget>(),
            pin.upcast_ref(),
            menu.upcast_ref(),
        ] {
            button.add_css_class("dl-gcard-act");
            actions.append(button);
        }
        let when = gtk::Label::builder()
            .label(modified_words(note.modified))
            .halign(gtk::Align::End)
            .valign(gtk::Align::Center)
            .css_classes(["dl-secondary", "dl-when"])
            .build();
        let foot_end = gtk::Overlay::builder()
            .child(&when)
            .hexpand(true)
            .halign(gtk::Align::End)
            .build();
        foot_end.add_overlay(&actions);
        let foot = gtk::Box::builder()
            .spacing(6)
            .height_request(28)
            .css_classes(["dl-gcard-foot"])
            .build();
        if note.pinned {
            let mark = pin_mark();
            mark.set_valign(gtk::Align::Center);
            foot.append(&mark);
        }
        foot.append(&foot_end);
        column.append(&foot);

        column.set_widget_name(&note.id);
        column.update_property(&[gtk::accessible::Property::Label(&Self::spoken(
            note,
            chip.as_ref().map(|(words, _)| words.as_str()),
        ))]);
        let height = card_height(&preview, 34, chip.is_some());

        // Click and Enter open it.
        let weak = Rc::downgrade(self);
        let click = gtk::GestureClick::builder().button(1).build();
        {
            let (weak, id) = (weak.clone(), id.clone());
            click.connect_released(move |_, _, _, _| {
                if let Some(inner) = weak.upgrade() {
                    inner.open_note(&id, None);
                }
            });
        }
        column.add_controller(click);
        let keys = gtk::EventControllerKey::new();
        {
            let (weak, id, column) = (weak.clone(), id.clone(), column.clone());
            keys.connect_key_pressed(move |_, key, _, _| {
                // Only the card's own Enter: a button inside has its own.
                if matches!(key, gtk::gdk::Key::Return | gtk::gdk::Key::KP_Enter)
                    && column.is_focus()
                {
                    if let Some(inner) = weak.upgrade() {
                        inner.open_note(&id, None);
                        return glib::Propagation::Stop;
                    }
                }
                glib::Propagation::Proceed
            });
        }
        column.add_controller(keys);
        {
            let (weak, id, column) = (weak.clone(), id.clone(), column.clone());
            peek.connect_clicked(move |_| {
                if let Some(inner) = weak.upgrade() {
                    inner.peek(&id, column.upcast_ref());
                }
            });
        }
        {
            let (weak, id) = (weak.clone(), id.clone());
            pin.connect_clicked(move |_| {
                if let Some(inner) = weak.upgrade() {
                    inner.toggle_pin(&id);
                }
            });
        }
        let popover = gtk::Popover::new();
        let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
        let pin_words = if note.pinned {
            "Unpin"
        } else {
            "Pin to the top"
        };
        let entries: Vec<(&str, CardAction)> = if view == View::Trash {
            vec![
                ("Preview", CardAction::Preview),
                ("Restore", CardAction::Restore),
                ("Delete forever", CardAction::DeleteForever),
            ]
        } else {
            vec![
                ("Preview", CardAction::Preview),
                ("Open", CardAction::Open),
                (pin_words, CardAction::Pin),
                ("Reminder\u{2026}", CardAction::Remind),
                ("Copy note", CardAction::Copy),
                ("Duplicate", CardAction::Duplicate),
                (
                    if note.is_archived() {
                        "Unarchive"
                    } else {
                        "Archive"
                    },
                    CardAction::Archive,
                ),
                ("Move to trash", CardAction::Trash),
            ]
        };
        for (label, action) in entries {
            let item = menu_item(label);
            let (weak, id, popover, column) =
                (weak.clone(), id.clone(), popover.clone(), column.clone());
            item.connect_clicked(move |_| {
                popover.popdown();
                if let Some(inner) = weak.upgrade() {
                    inner.card_action(&id, action, column.upcast_ref());
                }
            });
            list.append(&item);
        }
        if view != View::Trash {
            let moves = gtk::Box::new(gtk::Orientation::Vertical, 2);
            list.append(&moves);
            let (weak, id, column) = (weak.clone(), id.clone(), column.clone());
            popover.connect_show(move |popover| {
                fill_move_items(&moves, &id, popover, column.upcast_ref(), &weak);
            });
        }
        popover.set_child(Some(&list));
        menu.set_popover(Some(&popover));
        (column, height)
    }

    /// Pins or unpins note `id`: the same flag the phone has, so it syncs.
    fn toggle_pin(self: &Rc<Self>, id: &str) {
        let open = self
            .editor
            .open
            .borrow()
            .as_ref()
            .map(|(open, _)| open.clone());
        if open.as_deref() == Some(id) {
            // The editor's own toggle saves what is typed and the flag together.
            self.editor.pin.set_active(!self.editor.pin.is_active());
            return;
        }
        if let Some(note) = notes::note(id) {
            if let Err(error) = notes::edit_note(id, |n| n.pinned = !note.pinned) {
                toast_from(&self.list, &error);
            }
        }
        self.refresh_now();
    }

    /// The reminder form for note `id`.
    fn edit_reminder(self: &Rc<Self>, id: &str, anchor: &gtk::Widget) {
        let title = notes::note(id).map(|n| n.label()).unwrap_or_default();
        let weak = Rc::downgrade(self);
        super::notes_reminder_ui::open(anchor, id, &title, move || {
            if let Some(inner) = weak.upgrade() {
                inner.refresh_now();
                inner.editor.refresh_chips();
            }
        });
    }

    /// The complete note, read-only and rendered, in a popover on `anchor`:
    /// Esc closes it, Edit opens the editor. Not an editor mode.
    fn peek(self: &Rc<Self>, id: &str, anchor: &gtk::Widget) {
        let Some(note) = notes::note(id) else { return };
        let buffer = gtk::TextBuffer::new(None);
        self.editor.render_markdown(&buffer, &note.body);
        let view = gtk::TextView::builder()
            .buffer(&buffer)
            .editable(false)
            .cursor_visible(false)
            .wrap_mode(gtk::WrapMode::WordChar)
            .left_margin(4)
            .right_margin(4)
            .pixels_below_lines(3)
            .css_classes(["note-body", "note-preview"])
            .build();
        view.update_property(&[gtk::accessible::Property::Label("Complete note")]);
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .min_content_width(440)
            .min_content_height(260)
            .max_content_height(480)
            .propagate_natural_height(true)
            .child(&view)
            .build();
        let title = super::ellipsized(&note.label(), &["dl-note-title"]);
        title.set_xalign(0.0);
        title.set_hexpand(true);
        let edit = ui_kit::button(ButtonKind::Tonal, "Edit", Some("desklink-edit-symbolic"));
        let head = gtk::Box::builder().spacing(8).margin_bottom(8).build();
        head.append(&title);
        head.append(&edit);
        let column = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .margin_top(12)
            .margin_bottom(12)
            .margin_start(14)
            .margin_end(14)
            .build();
        column.append(&head);
        column.append(&scroll);
        let popover = gtk::Popover::builder().child(&column).build();
        popover.set_parent(anchor);
        popover.connect_closed(|popover| {
            let popover = popover.clone();
            glib::idle_add_local_once(move || popover.unparent());
        });
        let (weak, id, popover_edit) = (Rc::downgrade(self), id.to_string(), popover.clone());
        edit.connect_clicked(move |_| {
            popover_edit.popdown();
            if let Some(inner) = weak.upgrade() {
                inner.open_note(&id, None);
            }
        });
        popover.popup();
        edit.grab_focus();
    }

    fn set_view(self: &Rc<Self>, view: View) {
        self.view.set(view);
        self.rebuild();
        self.split.set_show_content(false);
    }

    /// Grid or list beside the editor; remembered.
    fn set_grid_mode(self: &Rc<Self>, grid: bool) {
        local::change(|l| l.set_list_view(!grid));
        self.apply_mode();
        self.rebuild();
        if self.editor.open.borrow().is_some() {
            self.split.set_show_content(true);
        }
    }

    /// The layout the pref asks for: single pane (grid) or split (list).
    fn apply_mode(&self) {
        let grid = grid_wanted();
        self.grid_mode.set(grid);
        if grid {
            self.split.add_css_class("dl-grid-mode");
        } else {
            self.split.remove_css_class("dl-grid-mode");
        }
        // The switch shows the layout in use (without firing its own signal).
        let (on, off) = if grid {
            (&self.mode_grid, &self.mode_list)
        } else {
            (&self.mode_list, &self.mode_grid)
        };
        if !on.is_active() {
            on.set_active(true);
        }
        let _ = off;
        // The window sets `collapsed` from its width (`apply_layout`); the grid is one pane at any width.
        if let Some(window) = self.split.root().and_downcast::<DesklinkWindow>() {
            window.apply_layout();
        } else if grid {
            self.split.set_collapsed(true);
        }
    }

    fn index_of(&self, note: &Note) -> Rc<NoteIndex> {
        if let Some((modified, index)) = self.index.borrow().get(&note.id) {
            if *modified == note.modified {
                return Rc::clone(index);
            }
        }
        let index = if note.body.len() > INDEX_LIMIT {
            NoteIndex::default()
        } else {
            NoteIndex {
                tasks: md::tasks(&note.body),
            }
        };
        let index = Rc::new(index);
        self.index
            .borrow_mut()
            .insert(note.id.clone(), (note.modified, Rc::clone(&index)));
        index
    }

    fn task_row(self: &Rc<Self>, note: &Note, task: &Task) -> gtk::ListBoxRow {
        let check = gtk::CheckButton::builder()
            .active(task.done)
            .valign(gtk::Align::Start)
            .build();
        check.update_property(&[gtk::accessible::Property::Label(&format!(
            "{}: {}",
            if task.done { "Done" } else { "Open" },
            task.text
        ))]);
        let words = gtk::Label::builder()
            .label(if task.text.is_empty() {
                "(empty task)"
            } else {
                &task.text
            })
            .xalign(0.0)
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .css_classes(if task.done {
                vec!["dl-task-done"]
            } else {
                vec!["dl-note-title"]
            })
            .build();
        let from = gtk::Label::builder()
            .label(note.label())
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes(["dl-secondary"])
            .build();
        let column = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(2)
            .hexpand(true)
            .build();
        column.append(&words);
        column.append(&from);
        let line = gtk::Box::builder().spacing(10).build();
        line.append(&check);
        line.append(&column);
        let row = gtk::ListBoxRow::builder()
            .child(&line)
            .css_classes(["dl-note-card"])
            .build();
        let name = format!("{}\t{}", note.id, task.line);
        row.set_widget_name(&name);
        self.item_text.borrow_mut().insert(
            name.clone(),
            format!("{} {}", task.text, note.label()).to_lowercase(),
        );
        let (weak, id, line_no) = (Rc::downgrade(self), note.id.clone(), task.line);
        check.connect_toggled(move |_| {
            if let Some(page) = weak.upgrade() {
                page.toggle_task(&id, line_no);
            }
        });
        row
    }

    /// A reminder's row in the Reminders list: what it is about, its chip,
    /// the note it belongs to; a click opens the note, the bell edits it.
    fn reminder_row(self: &Rc<Self>, note: &Note, r: &rem::Reminder) -> gtk::ListBoxRow {
        let now = now_secs();
        let words = rem::chip_words(r, now, &glib::TimeZone::local(), rem::clock_12h());
        let what = if r.text.trim().is_empty() {
            note.label()
        } else {
            r.text.trim().to_string()
        };
        let column = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(3)
            .hexpand(true)
            .build();
        column.append(&super::ellipsized(&what, &["dl-note-title"]));
        let chip = ed::chip(
            &words,
            if rem::overdue(r, now) {
                "error"
            } else {
                "accent"
            },
        );
        chip.set_halign(gtk::Align::Start);
        column.append(&chip);
        if what != note.label() {
            column.append(&super::ellipsized(&note.label(), &["dl-secondary"]));
        }
        let edit = ui_kit::icon_button("desklink-notifications-symbolic", "Edit reminder");
        let line = gtk::Box::builder().spacing(8).build();
        line.append(&column);
        line.append(&edit);
        let row = gtk::ListBoxRow::builder()
            .child(&line)
            .css_classes(["dl-note-card"])
            .build();
        let name = format!("{}\treminder", note.id);
        row.set_widget_name(&name);
        row.update_property(&[gtk::accessible::Property::Label(&format!(
            "{what}, {words}"
        ))]);
        self.item_text
            .borrow_mut()
            .insert(name, format!("{what} {}", note.label()).to_lowercase());
        let (weak, id) = (Rc::downgrade(self), note.id.clone());
        edit.connect_clicked(move |button| {
            if let Some(inner) = weak.upgrade() {
                inner.edit_reminder(&id, button.upcast_ref());
            }
        });
        row
    }

    fn group_row(words: &str) -> gtk::ListBoxRow {
        let row = gtk::ListBoxRow::builder()
            .child(
                &gtk::Label::builder()
                    .label(words)
                    .xalign(0.0)
                    .css_classes(["dl-section"])
                    .build(),
            )
            .selectable(false)
            .activatable(false)
            .build();
        row.set_widget_name("");
        row
    }

    /// Redraws the cards (or list rows) and the filters from the notes.
    fn rebuild(self: &Rc<Self>) {
        let all = notes::notes();
        let local = local::read(|l| l.clone());
        let view = self.view.get();
        let grid = self.grid_mode.get();
        self.title_label.set_label(&view.title().to_uppercase());
        let (title, words) = view.empty();
        let typed = self.search.text();
        if typed.trim().is_empty() {
            self.none_title.set_label(title);
            self.none_body.set_label(words);
        } else {
            // A search that finds nothing says what was searched.
            self.none_title
                .set_label(&ui_kit::search::nothing_matches(&typed));
            self.none_body
                .set_label("Try other words, or clear the search.");
        }
        self.index
            .borrow_mut()
            .retain(|id, _| all.iter().any(|n| n.id == *id));
        self.item_text.borrow_mut().clear();
        let open = self.editor.open.borrow().clone();
        // Rows only: `first_child` can be the list's placeholder, and removing
        // that is how the empty pane lost its prompt.
        for list in [&self.list, &self.items] {
            while let Some(row) = list.row_at_index(0) {
                list.remove(&row);
            }
        }
        self.grid.clear();
        self.tasks_bar.set_visible(view == View::Tasks);
        self.tag_row.set_visible(false);
        let mut shown = 0;
        let mut listed = Vec::new();
        if view == View::Tasks {
            for note in all.iter().filter(|n| !n.is_archived()) {
                for task in &self.index_of(note).tasks {
                    let wanted = match self.task_show.get() {
                        TaskShow::Open => !task.done,
                        TaskShow::Done => task.done,
                        TaskShow::All => true,
                    };
                    if wanted {
                        self.items.append(&self.task_row(note, task));
                        shown += 1;
                    }
                }
            }
        } else if view == View::Reminders {
            let now = now_secs();
            let tz = glib::TimeZone::local();
            let mut last = None;
            for (id, r) in local.reminders_by_time(now) {
                let Some(note) = all.iter().find(|n| n.id == id) else {
                    continue;
                };
                let group = rem::group_of(&r, now, &tz);
                if last != Some(group) {
                    self.items.append(&Self::group_row(group.words()));
                    last = Some(group);
                }
                self.items.append(&self.reminder_row(note, &r));
                shown += 1;
            }
        } else {
            let trash = view == View::Trash;
            let source = if trash {
                notes::trashed_notes()
            } else {
                all.clone()
            };
            let now_ms = now_secs() * 1000;
            let in_view: Vec<&Note> = source.iter().filter(|n| view.includes(n, now_ms)).collect();
            self.refresh_tags(&in_view);
            let tag = self.tag.borrow().clone();
            let terms = self.query.borrow().terms.clone();
            for note in in_view
                .into_iter()
                .filter(|n| tag.as_ref().is_none_or(|t| md::tags(&n.body).contains(t)))
            {
                if grid {
                    let (card, height) = self.grid_card(note, &local, &terms);
                    self.grid.append(&card, height);
                } else {
                    let row = self.card(note, &local, &terms);
                    self.list.append(&row);
                    if open.as_ref().is_some_and(|(id, _)| *id == note.id) {
                        self.list.select_row(Some(&row));
                    }
                }
                listed.push(note.id.clone());
                shown += 1;
            }
            self.list.invalidate_filter();
            self.grid.invalidate_filter();
        }
        self.items.invalidate_filter();
        self.listed.replace(listed);
        self.count.set_label(&if shown == 0 {
            String::new()
        } else {
            shown.to_string()
        });
        let (removable, kept) = notes::duplicate_copies_preview();
        self.tidy
            .set_visible(removable + kept > 0 && view != View::Trash);
        self.empty_trash
            .set_visible(view == View::Trash && shown > 0);
        self.elsewhere
            .set_visible(all.is_empty() && !notes::every_note().is_empty());
        self.shell
            .set_visible_child_name(if all.is_empty() { "blank" } else { "notes" });
        for (v, chip) in &self.filters {
            chip.set_active(*v == view);
        }
        self.sync_stack();
    }

    /// The tag chips: the `#tags` of the notes the view lists (most used
    /// first), one of which narrows the list. A tag nobody has any more is
    /// let go.
    fn refresh_tags(self: &Rc<Self>, listed: &[&Note]) {
        let mut counts: HashMap<String, usize> = HashMap::new();
        for note in listed {
            for tag in md::tags(&note.body) {
                *counts.entry(tag).or_default() += 1;
            }
        }
        let mut tags: Vec<(String, usize)> = counts.into_iter().collect();
        tags.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        tags.truncate(24);
        if self
            .tag
            .borrow()
            .as_ref()
            .is_some_and(|t| !tags.iter().any(|(name, _)| name == t))
        {
            self.tag.replace(None);
        }
        while let Some(child) = self.tag_row.first_child() {
            self.tag_row.remove(&child);
        }
        let current = self.tag.borrow().clone();
        for (name, _) in &tags {
            let chip = ui_kit::chip(
                &format!("#{name}"),
                None,
                current.as_deref() == Some(name.as_str()),
            );
            let (weak, name) = (Rc::downgrade(self), name.clone());
            chip.connect_clicked(move |_| {
                let (weak, name) = (weak.clone(), name.clone());
                glib::idle_add_local_once(move || {
                    if let Some(inner) = weak.upgrade() {
                        let same = inner.tag.borrow().as_deref() == Some(name.as_str());
                        inner.tag.replace(if same { None } else { Some(name) });
                        inner.rebuild();
                    }
                });
            });
            self.tag_row.append(&chip);
            if let Some(cell) = chip.parent() {
                cell.set_focusable(false);
            }
        }
        self.tag_row.set_visible(!tags.is_empty());
    }

    /// What a card's menu does to note `id`.
    fn card_action(self: &Rc<Self>, id: &str, action: CardAction, anchor: &gtk::Widget) {
        let was_open = self
            .editor
            .open
            .borrow()
            .as_ref()
            .is_some_and(|(open, _)| open == id);
        // What is typed in this note goes first: the change is made on what is stored.
        self.editor.save();
        // Text that cannot be saved would go with the note's place in the editor.
        let gone = matches!(action, CardAction::Trash | CardAction::Restore);
        if was_open && gone && self.holds_unsaved() {
            return;
        }
        let note = notes::note(id);
        let done = match action {
            CardAction::Preview => return self.peek(id, anchor),
            CardAction::Open => return self.open_note(id, None),
            CardAction::Pin => return self.toggle_pin(id),
            CardAction::Remind => return self.edit_reminder(id, anchor),
            CardAction::Copy => {
                if let Some(note) = note {
                    anchor
                        .clipboard()
                        .set_text(&ed::note_text(&note.title, &note.body));
                    toast_from(anchor, "Note copied");
                }
                return;
            }
            CardAction::Duplicate => notes::duplicate(id)
                .map(|_| "Note duplicated")
                .ok_or_else(|| "Could not duplicate this note".to_string()),
            CardAction::Archive => {
                let on = note.as_ref().is_none_or(|n| !n.is_archived());
                notes::archive(id, on).map(|()| if on { "Archived" } else { "Unarchived" })
            }
            CardAction::Trash => notes::trash(id).map(|()| "Moved to trash"),
            CardAction::Restore => notes::restore(id).map(|()| "Restored"),
            CardAction::DeleteForever => {
                let weak = Rc::downgrade(self);
                let id = id.to_string();
                confirm(
                    anchor,
                    "Delete this note for good?",
                    "It is deleted here and on your device, and cannot be restored.",
                    "_Delete",
                    move || {
                        if let Some(inner) = weak.upgrade() {
                            if let Err(error) = notes::delete_forever(&id) {
                                toast_from(&inner.list, &error);
                                return;
                            }
                            inner.after_removal(&id);
                        }
                    },
                );
                return;
            }
        };
        match done {
            Ok(words) => toast_from(anchor, words),
            Err(error) => toast_from(anchor, &error),
        }
        // A note that leaves the list leaves the editor too.
        if was_open && gone {
            self.after_removal(id);
        } else {
            self.refresh_now();
        }
    }

    /// The editor lets go of note `id` if it shows it; the list redraws.
    fn after_removal(self: &Rc<Self>, id: &str) {
        let open = self
            .editor
            .open
            .borrow()
            .as_ref()
            .is_some_and(|(open, _)| open == id);
        if open {
            self.editor.cancel_save();
            self.editor.load(None);
            self.split.set_show_content(false);
        }
        self.refresh_now();
    }

    /// Which of the page's lists shows: the cards, the list, the items, or
    /// the empty words when the view or the search finds nothing.
    fn sync_stack(&self) {
        let view = self.view.get();
        let page = if view.is_items() {
            "items"
        } else if self.listed.borrow().iter().any(|id| self.visible(id)) {
            if self.grid_mode.get() {
                "grid"
            } else {
                "notes"
            }
        } else {
            "none"
        };
        self.list_stack.set_visible_child_name(page);
    }

    fn toggle_task(self: &Rc<Self>, id: &str, line: usize) {
        // What is typed in this note goes first: the change below is made on
        // what is stored.
        self.editor.save();
        let Some(note) = notes::note(id) else { return };
        if let Some(body) = md::toggle_task_in(&note.body, line) {
            if let Err(error) = notes::edit_note(id, |n| n.body = body) {
                toast_from(&self.list, &error);
            }
        }
        self.refresh_now();
    }

    /// Redraws now, whatever the generation says (a local change).
    fn refresh_now(self: &Rc<Self>) {
        self.shown.set(u64::MAX);
        self.update();
    }

    fn update(self: &Rc<Self>) {
        let generation = notes::generation();
        if self.shown.replace(generation) == generation {
            return;
        }
        // Reminders of notes that are gone: not those only in the trash (a
        // restore brings them back), and nothing while the shelf is not loaded.
        if notes::available() {
            let all = notes::every_note();
            let known: std::collections::HashSet<&str> =
                all.iter().map(|(_, n)| n.id.as_str()).collect();
            if local::read(|l| l.clone().prune(|id| known.contains(id))) {
                local::change(|l| {
                    l.prune(|id| known.contains(id));
                });
            }
        }
        self.rebuild();
        let open = self.editor.open.borrow().clone();
        if let Some((id, modified)) = open {
            let typing = self.editor.pending.borrow().is_some() || self.editor.dirty.get();
            match notes::note(&id) {
                // Deleted on the phone.
                None if !typing => self.editor.load(None),
                Some(note) if note.modified != modified && !typing => self.editor.load(Some(&note)),
                // Only its meta moved (archive, trash, page options: the phone's).
                Some(note) => self.editor.sync_meta(Some(&note)),
                _ => {}
            }
        }
    }

    fn visible(&self, id: &str) -> bool {
        let query = self.query.borrow();
        query.is_empty() || notes::note(id).is_some_and(|n| query.matches(&n.title, &n.body))
    }

    fn open_title(self: &Rc<Self>, title: &str) {
        let wanted = title.trim().to_lowercase();
        if let Some(note) = notes::notes()
            .iter()
            .find(|n| n.label().to_lowercase() == wanted)
        {
            self.open_note(&note.id, None);
        } else {
            self.new_note_with(title.trim(), "");
        }
    }

    /// Whether the open note still holds text that could not be saved (over
    /// the size limit, say; the editor said why): it is brought to the front,
    /// since opening another note over it would throw that text away.
    fn holds_unsaved(&self) -> bool {
        self.editor.save();
        if !self.editor.dirty.get() {
            return false;
        }
        self.split.set_show_content(true);
        self.editor.body.grab_focus();
        if let Some(why) = self.editor.saved.tooltip_text() {
            toast_from(&self.editor.body, &why);
        }
        true
    }

    fn new_note_with(self: &Rc<Self>, title: &str, body: &str) {
        if self.holds_unsaved() {
            return;
        }
        self.search.set_text("");
        let Some(id) = notes::new_note(body) else {
            toast_from(&self.list, "Too many notes (2000 at most)");
            return;
        };
        if !title.is_empty() {
            let _ = notes::edit_note(&id, |n| n.title = title.to_string());
        }
        if self.view.get() != View::All {
            self.view.set(View::All);
        }
        self.refresh_now();
        self.open_note(&id, None);
        if title.is_empty() {
            self.editor.title.grab_focus();
        } else {
            self.editor.body.grab_focus();
        }
    }

    /// Opens the note `id` in the editor, whatever view is shown.
    fn open_note(self: &Rc<Self>, id: &str, line: Option<usize>) {
        if self.holds_unsaved() {
            return;
        }
        notes::select_book_of(id);
        self.update();
        let Some(note) = notes::note(id) else { return };
        let listed = self.listed.borrow().iter().any(|l| l == id);
        if !listed || !self.query.borrow().is_empty() && !self.visible(id) {
            self.search.set_text("");
            self.view.set(View::All);
            self.rebuild();
        }
        self.editor.load(Some(&note));
        let mut at = 0;
        while let Some(row) = self.list.row_at_index(at) {
            if row.widget_name() == id {
                self.list.select_row(Some(&row));
            }
            at += 1;
        }
        self.split.set_show_content(true);
        if let Some(line) = line {
            self.editor.goto_line(line);
        }
    }

    /// The id of the card that has the keyboard focus, if one has.
    fn focused_card(&self) -> Option<String> {
        let focus = gtk::prelude::RootExt::focus(&self.grid.root.root()?)?;
        self.grid
            .card_of(&focus)
            .map(|card| card.widget_name().to_string())
    }

    /// Reminders that have come, a notification each (once; one that was
    /// missed while the app was closed too), with Snooze and Open note.
    fn remind(self: &Rc<Self>) {
        if fire_due_reminders() {
            self.rebuild();
            self.editor.refresh_chips();
        }
    }

    fn quick_switcher(self: &Rc<Self>) {
        let Some(window) = self.list.root().and_downcast::<DesklinkWindow>() else {
            return;
        };
        let entry = ui_kit::search::search_entry("Go to note");
        let results = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::Single)
            .css_classes(["dl-complete-list"])
            .build();
        results.update_property(&[gtk::accessible::Property::Label("Matching notes")]);
        results.set_placeholder(Some(
            &ui_kit::search::no_results(&entry, "Try another word, or a part of the title.").root,
        ));
        let column = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(8)
            .margin_top(12)
            .margin_bottom(12)
            .margin_start(12)
            .margin_end(12)
            .build();
        column.append(&entry);
        column.append(
            &gtk::ScrolledWindow::builder()
                .vexpand(true)
                .hscrollbar_policy(gtk::PolicyType::Never)
                .child(&results)
                .build(),
        );
        let dialog = adw::Dialog::builder()
            .title("Go to note")
            .content_width(460)
            .content_height(380)
            .child(&column)
            .build();
        let fill = {
            let results = results.clone();
            Rc::new(move |query: &str| {
                while let Some(row) = results.row_at_index(0) {
                    results.remove(&row);
                }
                let mut found: Vec<(u32, Note)> = notes::notes()
                    .into_iter()
                    .filter_map(|n| md::fuzzy_score(query, &n.label()).map(|s| (s, n)))
                    .collect();
                found.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.modified.cmp(&a.1.modified)));
                for (_, note) in found.into_iter().take(12) {
                    let label = gtk::Label::builder()
                        .label(ui_kit::search::highlighted(&note.label(), query))
                        .use_markup(true)
                        .xalign(0.0)
                        .ellipsize(gtk::pango::EllipsizeMode::End)
                        .build();
                    let row = gtk::ListBoxRow::builder().child(&label).build();
                    row.set_widget_name(&note.id);
                    row.update_property(&[gtk::accessible::Property::Label(&note.label())]);
                    results.append(&row);
                }
                results.select_row(results.row_at_index(0).as_ref());
            })
        };
        fill("");
        {
            let fill = Rc::clone(&fill);
            entry.connect_search_changed(move |entry| fill(&entry.text()));
        }
        let go = {
            let (weak, dialog) = (Rc::downgrade(self), dialog.clone());
            Rc::new(move |id: &str| {
                dialog.close();
                if let Some(inner) = weak.upgrade() {
                    inner.open_note(id, None);
                }
            })
        };
        {
            let (results, go) = (results.clone(), Rc::clone(&go));
            entry.connect_activate(move |_| {
                if let Some(row) = results.selected_row() {
                    go(row.widget_name().as_str());
                }
            });
        }
        {
            let go = Rc::clone(&go);
            results.connect_row_activated(move |_, row| go(row.widget_name().as_str()));
        }
        for (down, signal) in [(true, "next-match"), (false, "previous-match")] {
            let results = results.clone();
            entry.connect_local(signal, false, move |_| {
                let at = results.selected_row().map_or(0, |r| r.index());
                if let Some(row) = results.row_at_index(if down { at + 1 } else { at - 1 }) {
                    results.select_row(Some(&row));
                }
                None
            });
        }
        dialog.present(Some(&window));
        entry.grab_focus();
    }
}

/// What a note card's menu can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CardAction {
    Preview,
    Open,
    Pin,
    Remind,
    Copy,
    Duplicate,
    Archive,
    Trash,
    Restore,
    DeleteForever,
}

/// A question before something that cannot be undone; `yes` runs on the
/// destructive answer.
fn confirm(
    anchor: &impl IsA<gtk::Widget>,
    heading: &str,
    body: &str,
    verb: &str,
    yes: impl Fn() + 'static,
) {
    let Some(window) = anchor.root().and_downcast::<DesklinkWindow>() else {
        return;
    };
    let dialog = crate::window::ui_kit::alert(Some(heading), Some(body));
    dialog.add_responses(&[("cancel", "_Cancel"), ("yes", verb)]);
    dialog.set_response_appearance("yes", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    dialog.connect_response(Some("yes"), move |_, _| yes());
    dialog.present(Some(&window));
}

fn confirm_remove_duplicates(button: &gtk::Button) {
    let (removable, kept) = notes::duplicate_copies_preview();
    let Some(window) = button.root().and_downcast::<DesklinkWindow>() else {
        return;
    };
    if removable == 0 {
        window.show_feature_toast(&format!(
            "No duplicate copies. {kept} {} different text, kept.",
            if kept == 1 { "copy has" } else { "copies have" }
        ));
        return;
    }
    let dialog = crate::window::ui_kit::alert(
        Some("Remove duplicate copies?"),
        Some(&format!(
            "{removable} conflicted {} the same text as another note and will be deleted, here and on your device.{}",
            if removable == 1 { "copy has" } else { "copies have" },
            if kept == 0 {
                String::new()
            } else {
                format!(" {kept} with different text will be kept.")
            }
        )),
    );
    dialog.add_responses(&[("cancel", "_Cancel"), ("remove", "_Remove")]);
    dialog.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    let weak = window.downgrade();
    dialog.connect_response(Some("remove"), move |_, _| {
        let removed = notes::remove_duplicate_copies();
        if let Some(window) = weak.upgrade() {
            window.show_feature_toast(&format!(
                "Removed {removed} duplicate {}",
                if removed == 1 { "copy" } else { "copies" }
            ));
        }
    });
    dialog.present(Some(&window));
}

fn pin_mark() -> gtk::Image {
    gtk::Image::builder()
        .icon_name("desklink-keep-filled-symbolic")
        .pixel_size(14)
        .valign(gtk::Align::Center)
        .tooltip_text("Pinned")
        .css_classes(["dl-glyph", "dl-pin-mark"])
        .build()
}

impl Page {
    pub(super) fn new(win: &DesklinkWindow) -> Self {
        let search = ui_kit::search::search_entry("Search notes");
        super::find::register(&search);
        let add = ui_kit::button(
            ButtonKind::Primary,
            "New note",
            Some("desklink-add-symbolic"),
        );
        super::transfers::mark_compact(&add);
        add.set_tooltip_text(Some("New note (Ctrl+N)"));
        // Grid or list: a two-button segmented switch, an icon each.
        let mode_grid = ui_kit::segment_icon("desklink-grid-view-symbolic", "Grid view");
        let mode_list = ui_kit::segment_icon("desklink-view-list-symbolic", "List view");
        mode_list.set_group(Some(&mode_grid));
        mode_grid.set_active(true);
        let mode = gtk::Box::builder()
            .spacing(4)
            .valign(gtk::Align::Center)
            .css_classes(["dl-segmented"])
            .accessible_role(gtk::AccessibleRole::Group)
            .build();
        mode.update_property(&[gtk::accessible::Property::Label("Notes layout")]);
        mode.append(&mode_grid);
        mode.append(&mode_list);
        let bar = gtk::Box::builder().spacing(6).build();
        bar.append(&mode);
        bar.append(&add);

        // The head of the page: the view and its count.
        let title_label = gtk::Label::builder()
            .xalign(0.0)
            .css_classes(["dl-list-title"])
            .label("ALL NOTES")
            .build();
        let count = gtk::Label::builder()
            .css_classes(["dl-secondary", "dl-when"])
            .valign(gtk::Align::Center)
            .build();
        let top = gtk::Box::builder()
            .spacing(6)
            .margin_start(12)
            .margin_end(10)
            .margin_top(10)
            .build();
        top.append(&title_label);
        top.append(&count);
        top.append(&gtk::Box::builder().hexpand(true).build());
        // Whose notes these are: beside the list's own head, not in the page
        // header, where it squeezed the Clipboard tab to "Clipbo…".
        top.append(&notebook_picker());
        let search_row = gtk::Box::builder()
            .margin_start(12)
            .margin_end(12)
            .margin_top(8)
            .margin_bottom(8)
            .build();
        search_row.append(&search);

        // The filters: a slim row of chips, one choice, wrapping when narrow.
        let chip_box = gtk::Box::builder().spacing(6).build();
        chip_box.set_widget_name("notes-filters");
        let mut filters: Vec<(View, gtk::ToggleButton)> = Vec::new();
        for view in View::ALL {
            let chip = ui_kit::chip(view.title(), None, view == View::All);
            if let Some((_, first)) = filters.first() {
                chip.set_group(Some(first));
            }
            chip_box.append(&chip);
            filters.push((view, chip));
        }
        // One line, sideways when the pane is narrow (seven chips never fit).
        let chip_row = gtk::ScrolledWindow::builder()
            .child(&chip_box)
            .hscrollbar_policy(gtk::PolicyType::Automatic)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .margin_start(12)
            .margin_end(12)
            .margin_bottom(4)
            .build();

        let list = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::Single)
            .css_classes(["dl-cards"])
            .build();
        list.update_property(&[gtk::accessible::Property::Label("Notes")]);
        let grid = super::ui_kit::masonry::Masonry::new(14, 240);
        grid.root.set_widget_name("notes-grid");
        grid.root.set_margin_start(12);
        grid.root.set_margin_end(12);
        grid.root.set_margin_top(4);
        grid.root.set_margin_bottom(20);
        grid.root.add_css_class("dl-grid");
        grid.root
            .update_property(&[gtk::accessible::Property::Label("Notes")]);
        let items = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["dl-cards"])
            .build();
        items.update_property(&[gtk::accessible::Property::Label("Tasks and reminders")]);
        let none = clipboard::empty_state(
            ui_kit::empty_scenes::EmptyKind::NoResults,
            "No matching notes",
            "Try other words.",
        );
        let none_items = clipboard::empty_state(
            ui_kit::empty_scenes::EmptyKind::NoResults,
            "Nothing here",
            "Try other words.",
        );
        items.set_placeholder(Some(&none_items.root));
        // Both say what was searched, with "Clear search", while something is typed.
        ui_kit::search::follow(&search, &none.title, &none.root);
        ui_kit::search::follow(&search, &none_items.title, &none_items.root);
        let blank = clipboard::empty_state(
            ui_kit::empty_scenes::EmptyKind::Notes,
            "A blank page",
            "Notes you write here appear on your other devices, and the other way round.",
        );
        let first = ui_kit::button(ButtonKind::Tonal, "New note", Some("desklink-add-symbolic"));
        first.set_halign(gtk::Align::Center);
        blank.root.append(&first);
        // Notes in another notebook are not lost: the way to them.
        let elsewhere = notebook_picker();
        elsewhere.set_halign(gtk::Align::Center);
        blank.root.append(&elsewhere);

        let tidy = ui_kit::button(ButtonKind::Text, "Remove duplicate copies", None);
        tidy.set_tooltip_text(Some(
            "Deletes conflicted copies that say exactly what another note says",
        ));
        tidy.set_margin_start(12);
        tidy.set_margin_end(12);
        tidy.set_margin_bottom(6);
        tidy.set_visible(false);
        tidy.connect_clicked(confirm_remove_duplicates);
        let empty_trash = ui_kit::button(ButtonKind::Text, "Empty trash", None);
        empty_trash.set_tooltip_text(Some("Deletes every note in the trash for good"));
        empty_trash.set_margin_start(12);
        empty_trash.set_margin_end(12);
        empty_trash.set_margin_bottom(6);
        empty_trash.set_visible(false);
        let tag_row = gtk::FlowBox::builder()
            .halign(gtk::Align::Start)
            .selection_mode(gtk::SelectionMode::None)
            .min_children_per_line(1)
            .max_children_per_line(8)
            .column_spacing(6)
            .row_spacing(6)
            .margin_start(12)
            .margin_end(12)
            .margin_bottom(8)
            .visible(false)
            .build();
        tag_row.set_widget_name("notes-tags");
        tag_row.update_property(&[gtk::accessible::Property::Label("Tags")]);
        let tasks_bar_inner = gtk::Box::builder()
            .margin_start(12)
            .margin_end(12)
            .margin_bottom(8)
            .build();
        let tasks_bar = gtk::Box::builder().visible(false).build();
        tasks_bar.append(&tasks_bar_inner);

        let list_stack = gtk::Stack::builder()
            .hhomogeneous(false)
            .transition_type(gtk::StackTransitionType::Crossfade)
            .build();
        for (name, widget) in [
            ("grid", grid.root.upcast_ref::<gtk::Widget>()),
            ("notes", list.upcast_ref()),
            ("items", items.upcast_ref()),
        ] {
            list_stack.add_named(
                &gtk::ScrolledWindow::builder()
                    .hscrollbar_policy(gtk::PolicyType::Never)
                    .vexpand(true)
                    .child(widget)
                    .build(),
                Some(name),
            );
        }
        list_stack.add_named(&none.root, Some("none"));
        let sidebar_box = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .build();
        for widget in [
            top.upcast_ref::<gtk::Widget>(),
            search_row.upcast_ref(),
            chip_row.upcast_ref(),
            tag_row.upcast_ref(),
            tidy.upcast_ref(),
            empty_trash.upcast_ref(),
            tasks_bar.upcast_ref(),
            list_stack.upcast_ref(),
        ] {
            sidebar_box.append(widget);
        }

        // The editor.
        let editor = Editor::new();
        let empty = clipboard::empty_state(
            ui_kit::empty_scenes::EmptyKind::Notes,
            "No note selected",
            "Pick a note, or use New note.",
        );
        editor.stack.add_named(&editor.root, Some("editor"));
        editor.stack.add_named(&empty.root, Some("none"));
        editor.stack.set_visible_child_name("none");

        let split = adw::NavigationSplitView::builder()
            .sidebar(&adw::NavigationPage::new(&sidebar_box, "Notes"))
            .content(&adw::NavigationPage::new(&editor.stack, "Note"))
            .min_sidebar_width(240.0)
            .max_sidebar_width(340.0)
            .hexpand(true)
            .build();
        split.set_widget_name("notes-split");
        split
            .bind_property("collapsed", &editor.back, "visible")
            .sync_create()
            .build();
        {
            let split = split.downgrade();
            editor.back.connect_clicked(move |_| {
                if let Some(split) = split.upgrade() {
                    split.set_show_content(false);
                }
            });
        }
        let shell = gtk::Stack::builder()
            .hhomogeneous(false)
            .transition_type(gtk::StackTransitionType::Crossfade)
            .build();
        let panes = ui_kit::split::attach(&split, &ui_kit::split::NOTES);
        panes.add_css_class("dl-page-edges");
        shell.add_named(&panes, Some("notes"));
        shell.add_named(&blank.root, Some("blank"));

        let inner = Rc::new(Inner {
            shell: shell.clone(),
            elsewhere,
            split,
            list,
            grid,
            items,
            list_stack,
            search,
            editor,
            tidy,
            empty_trash,
            tag_row,
            tag: RefCell::new(None),
            tasks_bar,
            title_label,
            count,
            filters,
            none_title: none.title.clone(),
            none_body: none.body.clone(),
            mode_grid,
            mode_list,
            view: Cell::new(View::All),
            query: RefCell::new(Query::default()),
            task_show: Cell::new(TaskShow::Open),
            index: RefCell::default(),
            item_text: RefCell::default(),
            listed: RefCell::default(),
            grid_mode: Cell::new(true),
            shown: Cell::new(u64::MAX),
        });
        inner.apply_mode();
        let page = Self {
            root: shell.upcast(),
            bar,
            add: add.clone(),
            inner: Rc::clone(&inner),
        };
        page.connect(win, &first, &tasks_bar_inner);
        page
    }

    fn connect(&self, win: &DesklinkWindow, first: &gtk::Button, tasks_bar: &gtk::Box) {
        let inner = &self.inner;
        let weak = |inner: &Rc<Inner>| Rc::downgrade(inner);
        let editor = &inner.editor;

        // New notes.
        for button in [self.add.clone(), first.clone()] {
            let win = win.downgrade();
            button.connect_clicked(move |_| {
                if let Some(win) = win.upgrade() {
                    win.new_note();
                }
            });
        }
        // Grid or list.
        let w = weak(inner);
        for (button, grid) in [(&inner.mode_grid, true), (&inner.mode_list, false)] {
            let w = w.clone();
            button.connect_toggled(move |button| {
                if let Some(inner) = w.upgrade() {
                    if button.is_active() && inner.grid_mode.get() != grid {
                        inner.set_grid_mode(grid);
                    }
                }
            });
        }
        // The filters.
        for (view, chip) in &inner.filters {
            let (w, view) = (weak(inner), *view);
            chip.connect_clicked(move |_| {
                let w = w.clone();
                // After this click: the chips are set by the rebuild.
                glib::idle_add_local_once(move || {
                    if let Some(inner) = w.upgrade() {
                        inner.set_view(view);
                    }
                });
            });
        }

        // The editor's own events and buttons.
        let w = weak(inner);
        editor.set_events(Rc::new(move |event| {
            let Some(inner) = w.upgrade() else { return };
            match event {
                Event::OpenTitle(title) => inner.open_title(&title),
                Event::Changed => inner.refresh_now(),
            }
        }));
        let w = weak(inner);
        editor.pin.connect_toggled(move |_| {
            if let Some(inner) = w.upgrade() {
                if !inner.editor.loading.get() {
                    inner.editor.dirty.set(true);
                    inner.editor.save();
                    inner.refresh_now();
                }
            }
        });
        let w = weak(inner);
        editor.delete.connect_clicked(move |button| {
            let Some(inner) = w.upgrade() else { return };
            let open = inner.editor.open.borrow().clone();
            if let Some((id, _)) = open {
                inner.editor.save();
                if inner.editor.dirty.get() {
                    // The save failed (it said so): trashing would drop the text.
                    return;
                }
                if let Err(error) = notes::trash(&id) {
                    // Kept open: nothing was moved.
                    toast_from(button, &format!("Could not move it to the trash. {error}"));
                    return;
                }
                toast_from(button, "Moved to trash");
            }
            inner.editor.load(None);
            inner.split.set_show_content(false);
            inner.refresh_now();
        });
        // The trash banner of a trashed note.
        let w = weak(inner);
        editor.restore.connect_clicked(move |button| {
            let Some(inner) = w.upgrade() else { return };
            let open = inner.editor.open.borrow().clone();
            if let Some((id, _)) = open {
                if let Err(error) = notes::restore(&id) {
                    toast_from(button, &format!("Could not restore it. {error}"));
                    return;
                }
                toast_from(button, "Restored");
                if let Some(note) = notes::note(&id) {
                    inner.editor.load(Some(&note));
                }
            }
            inner.refresh_now();
        });
        let w = weak(inner);
        editor.forever.connect_clicked(move |button| {
            let open = w
                .upgrade()
                .and_then(|inner| inner.editor.open.borrow().clone());
            let Some((id, _)) = open else { return };
            let w = w.clone();
            confirm(
                button,
                "Delete this note for good?",
                "It is deleted here and on your device, and cannot be restored.",
                "_Delete",
                move || {
                    if let Some(inner) = w.upgrade() {
                        if let Err(error) = notes::delete_forever(&id) {
                            toast_from(
                                &inner.empty_trash,
                                &format!("Could not delete it. {error}"),
                            );
                            return;
                        }
                        inner.after_removal(&id);
                    }
                },
            );
        });
        let w = weak(inner);
        inner.empty_trash.connect_clicked(move |button| {
            let n = notes::trashed_notes().len();
            let w = w.clone();
            confirm(
                button,
                "Empty the trash?",
                &format!(
                    "{n} {} deleted for good, here and on your device.",
                    if n == 1 { "note is" } else { "notes are" }
                ),
                "_Empty trash",
                move || {
                    if let Some(inner) = w.upgrade() {
                        notes::empty_trash();
                        if !inner.holds_unsaved() {
                            inner.editor.load(None);
                        }
                        inner.refresh_now();
                    }
                },
            );
        });
        for (item, action) in [
            (&editor.duplicate, CardAction::Duplicate),
            (&editor.archive, CardAction::Archive),
        ] {
            let w = weak(inner);
            item.connect_clicked(move |button| {
                let Some(inner) = w.upgrade() else { return };
                let open = inner.editor.open.borrow().clone();
                if let Some((id, _)) = open {
                    inner.card_action(&id, action, button.upcast_ref());
                    if let Some(note) = notes::note(&id) {
                        inner.editor.set_trashed(Some(&note));
                    }
                }
            });
        }
        let w = weak(inner);
        editor.copy.connect_clicked(move |button| {
            if let Some(inner) = w.upgrade() {
                button.clipboard().set_text(&inner.editor.words());
                toast_from(button, "Note copied");
            }
        });

        // Search filters the cards as you type.
        let w = weak(inner);
        let visible = move |name: &str| w.upgrade().is_none_or(|inner| inner.visible(name));
        let v = visible.clone();
        inner
            .list
            .set_filter_func(move |row| v(row.widget_name().as_str()));
        inner.grid.set_filter(move |name| visible(name));
        let w = weak(inner);
        inner.items.set_filter_func(move |row| {
            let Some(inner) = w.upgrade() else {
                return true;
            };
            let query = inner.query.borrow();
            let text = inner.item_text.borrow();
            let hay = text.get(row.widget_name().as_str());
            query
                .terms
                .iter()
                .all(|t| hay.is_some_and(|h| h.contains(t)))
        });
        let w = weak(inner);
        inner.search.connect_search_changed(move |entry| {
            if let Some(inner) = w.upgrade() {
                inner.query.replace(md::parse_query(&entry.text()));
                // Redrawn: the cards show what matched.
                inner.refresh_now();
            }
        });
        // Enter in the search: the first note it found opens.
        let w = weak(inner);
        inner.search.connect_activate(move |_| {
            if let Some(inner) = w.upgrade() {
                let first = inner
                    .listed
                    .borrow()
                    .iter()
                    .find(|id| inner.visible(id))
                    .cloned();
                if let Some(id) = first {
                    inner.open_note(&id, None);
                }
            }
        });
        let w = weak(inner);
        inner.list.connect_row_activated(move |_, row| {
            if let Some(inner) = w.upgrade() {
                inner.open_note(row.widget_name().as_str(), None);
            }
        });
        // Space on a card: the complete note, read-only.
        let space = gtk::EventControllerKey::new();
        space.set_propagation_phase(gtk::PropagationPhase::Capture);
        let w = weak(inner);
        space.connect_key_pressed(move |_, key, _, state| {
            let Some(inner) = w.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let plain = !state.intersects(
                gtk::gdk::ModifierType::CONTROL_MASK | gtk::gdk::ModifierType::ALT_MASK,
            );
            if key == gtk::gdk::Key::space && plain {
                let card = inner
                    .grid
                    .root
                    .root()
                    .and_then(|root| gtk::prelude::RootExt::focus(&root))
                    .and_then(|focus| inner.grid.card_of(&focus));
                if let Some(card) = card {
                    inner.peek(card.widget_name().as_str(), &card);
                    return glib::Propagation::Stop;
                }
            }
            glib::Propagation::Proceed
        });
        inner.grid.root.add_controller(space);
        let w = weak(inner);
        inner.items.connect_row_activated(move |_, row| {
            let Some(inner) = w.upgrade() else { return };
            let name = row.widget_name();
            let mut parts = name.split('\t');
            match (parts.next(), parts.next()) {
                (Some(id), Some("reminder")) => inner.open_note(id, None),
                (Some(id), Some(line)) => {
                    if let Ok(line) = line.parse() {
                        inner.open_note(id, Some(line));
                    }
                }
                _ => {}
            }
        });

        // Open and done tasks.
        let w = weak(inner);
        let seg = ui_kit::segmented(&["Open", "Done", "All"], 0, move |index| {
            if let Some(inner) = w.upgrade() {
                inner
                    .task_show
                    .set([TaskShow::Open, TaskShow::Done, TaskShow::All][index]);
                inner.rebuild();
            }
        });
        seg.update_property(&[gtk::accessible::Property::Label("Show tasks")]);
        tasks_bar.append(&seg);

        // Keys: new note, quick switcher, pin.
        let keys = gtk::ShortcutController::new();
        keys.set_scope(gtk::ShortcutScope::Local);
        for (accel, act) in [
            ("<Control>n", 0),
            ("<Control>p", 1),
            ("<Control><Shift>p", 2),
        ] {
            let w = weak(inner);
            let win = win.downgrade();
            let action = gtk::CallbackAction::new(move |_, _| {
                match act {
                    0 => {
                        if let Some(win) = win.upgrade() {
                            win.new_note();
                        }
                    }
                    1 => {
                        if let Some(inner) = w.upgrade() {
                            inner.quick_switcher();
                        }
                    }
                    _ => {
                        if let Some(inner) = w.upgrade() {
                            let open = inner
                                .editor
                                .open
                                .borrow()
                                .as_ref()
                                .map(|(id, _)| id.clone());
                            if let Some(id) = inner.focused_card().or(open) {
                                inner.toggle_pin(&id);
                            }
                        }
                    }
                }
                glib::Propagation::Stop
            });
            keys.add_shortcut(gtk::Shortcut::new(
                gtk::ShortcutTrigger::parse_string(accel),
                Some(action),
            ));
        }
        self.root.add_controller(keys);

        // Reminders come due while the app runs (and any missed while it was
        // closed, a moment after it starts).
        let w = weak(inner);
        glib::timeout_add_seconds_local(REMIND_EVERY, move || match w.upgrade() {
            Some(inner) => {
                inner.remind();
                // Every device deletes what has been in the trash long enough.
                if notes::purge_expired(now_secs() * 1000) > 0 {
                    inner.refresh_now();
                }
                glib::ControlFlow::Continue
            }
            None => glib::ControlFlow::Break,
        });
        let w = weak(inner);
        glib::timeout_add_seconds_local_once(3, move || {
            if let Some(inner) = w.upgrade() {
                inner.remind();
            }
        });
    }

    /// Saves what is typed but not yet saved (the window is closing, another
    /// notebook is chosen). False: it could not be saved, and is still there.
    pub(super) fn flush(&self) -> bool {
        // `dirty` too: an autosave that failed cleared `pending` but left the text unsaved.
        if self.inner.editor.dirty.get() || self.inner.editor.pending.borrow().is_some() {
            self.inner.editor.save();
        }
        !self.inner.editor.dirty.get()
    }

    pub(super) fn on_show(&self) -> bool {
        self.inner.list_stack.is_mapped()
    }

    /// Redraws the list when the notes changed (here, or from the phone),
    /// and the open note when the phone changed it and nothing is typed.
    pub(super) fn update(&self) {
        self.inner.update();
    }

    /// Opens the note `id`, as if its card were chosen ("Find anything").
    pub(super) fn open_id(&self, id: &str) {
        self.inner.update();
        self.inner.open_note(id, None);
    }

    /// Opens the `index`th note listed (debug e2e).
    #[cfg(debug_assertions)]
    pub(super) fn open_nth(&self, index: i32) {
        if let Some(card) = self.inner.grid.nth(index) {
            self.inner.open_note(card.widget_name().as_str(), None);
        } else if let Some(row) = self.inner.list.row_at_index(index) {
            row.emit_activate();
        }
    }

    /// Debug e2e: `view` ("all", "tasks"...), `mode` (grid, list), the search
    /// text, `peek N`, `pin N`, the reminder form: what a shot needs.
    #[cfg(debug_assertions)]
    pub(super) fn debug(&self, what: &str, arg: &str) {
        let inner = &self.inner;
        let nth = || arg.parse::<i32>().unwrap_or(0);
        match what {
            "view" => {
                if let Some(view) = View::from_key(arg) {
                    inner.set_view(view);
                }
            }
            "mode" => inner.set_grid_mode(arg != "list"),
            "search" => inner.search.set_text(arg),
            "peek" => {
                if let Some(child) = inner.grid.nth(nth()) {
                    inner.peek(child.widget_name().as_str(), child.upcast_ref());
                }
            }
            "pin" => {
                if let Some(child) = inner.grid.nth(nth()) {
                    inner.toggle_pin(child.widget_name().as_str());
                }
            }
            "popup" => inner.editor.debug_popup(arg),
            "select" => inner.editor.debug_select(arg),
            // "remind SECONDS [meeting]": a reminder on the open note that long from now.
            "remind" => {
                if let Some((id, _)) = inner.editor.open.borrow().clone() {
                    let mut parts = arg.split_whitespace();
                    let at = now_secs()
                        + parts
                            .next()
                            .and_then(|s| s.parse::<i64>().ok())
                            .unwrap_or(3600);
                    let mut r = rem::Reminder::new(at);
                    if parts.next() == Some("meeting") {
                        r.kind = rem::Kind::Meeting;
                        r.lead = vec![10];
                        r.place = "Room 4".into();
                    }
                    if parts.next() == Some("overdue") {
                        r.at = now_secs() - 7200;
                    }
                    local::change(|l| l.set_reminder(&id, Some(r)));
                    inner.refresh_now();
                    inner.editor.refresh_chips();
                }
            }
            "remind-form" => {
                if let Some((id, _)) = inner.editor.open.borrow().clone() {
                    inner.edit_reminder(&id, inner.grid.root.upcast_ref());
                }
            }
            "switcher" => inner.quick_switcher(),
            _ => {}
        }
    }

    /// Starts a new note and opens it, the title ready to type.
    pub(super) fn new_note(&self) {
        self.inner.new_note_with("", "");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_smart_views_pick_their_notes() {
        let now = 100 * RECENT_MS;
        let mut n = Note {
            modified: now - 1,
            ..Default::default()
        };
        assert!(View::All.includes(&n, now) && View::Recent.includes(&n, now));
        assert!(!View::Pinned.includes(&n, now) && !View::Archive.includes(&n, now));
        n.pinned = true;
        assert!(View::Pinned.includes(&n, now));
        n.modified = now - RECENT_MS;
        assert!(
            !View::Recent.includes(&n, now),
            "a week is no longer recent"
        );
        let mut meta = crate::device_links::notes::meta_for_test();
        meta.set("archived", serde_json::json!(true), 1);
        n.meta = Some(meta);
        assert!(View::Archive.includes(&n, now));
        assert!(!View::All.includes(&n, now) && !View::Pinned.includes(&n, now));
        assert_eq!(View::from_key("trash"), Some(View::Trash));
    }

    /// The list shows a note's words, not its marks.
    #[test]
    fn a_notes_preview_in_the_list_has_no_markdown_marks() {
        assert_eq!(
            plain_words("Ship **F6** after the *real-phone* run."),
            "Ship F6 after the real-phone run."
        );
        assert_eq!(plain_words("- [x] contract"), "contract");
        assert_eq!(plain_words("- `cargo test` green"), "cargo test green");
        assert_eq!(plain_words("## Plan"), "Plan");
        assert_eq!(
            plain_words("==key== [[Other]] and [a](https://b.io)"),
            "key Other and a"
        );
    }

    fn note(title: &str, body: &str) -> Note {
        serde_json::from_value(serde_json::json!({
            "id": "n", "title": title, "body": body, "created": 0, "modified": 0
        }))
        .unwrap()
    }

    /// A list card shows up to three lines' worth of the words after the title.
    #[test]
    fn a_card_previews_the_words_after_the_title() {
        let n = note("Plan", "# Plan\n\nFirst **line**.\n- [ ] second\n\n> third");
        assert_eq!(card_preview(&n), "First line. second third");
        assert_eq!(preview_of(&n), "First line.");
        assert_eq!(card_preview(&note("Only a title", "")), "");
    }

    /// A grid card shows more: a line each, up to 8 lines, read from the
    /// Markdown; a long line is cut, and more being left out is said.
    #[test]
    fn a_grid_card_previews_up_to_eight_lines() {
        let n = note("Plan", "# Plan\n\nFirst **line**.\n- [ ] second\n\n> third");
        assert_eq!(
            grid_preview(&n),
            ("First line.\n\u{2610}  second\nthird".to_string(), false)
        );
        let body: String = (1..=12).map(|i| format!("line {i}\n")).collect();
        let (long, more) = grid_preview(&note("T", &body));
        assert_eq!(long.lines().count(), 8);
        assert!(long.ends_with("line 8") && more);
        let (wide, more) = grid_preview(&note("T", &"x".repeat(500)));
        assert_eq!(wide.chars().count(), 160);
        assert!(more);
        assert_eq!(
            grid_preview(&note("Only a title", "")),
            (String::new(), false)
        );
    }

    /// The height a card is dealt by: a line of preview 18 px on a 114 px
    /// card, a chip 32, 260 at most.
    #[test]
    fn a_cards_estimated_height_is_between_96_and_260() {
        assert_eq!(card_height("", 34, false), 114);
        assert_eq!(card_height("one line", 34, false), 114);
        assert_eq!(card_height("a\nb\nc", 34, false), 150);
        assert_eq!(card_height("a\nb\nc", 34, true), 182);
        assert_eq!(card_height(&"x".repeat(100), 34, false), 150);
        assert_eq!(card_height(&"line\n".repeat(8), 34, true), 260);
    }

    /// The layout pref is a local pref: grid unless the list was chosen.
    #[test]
    fn the_view_pref_round_trips_and_defaults_to_the_grid() {
        let mut l = local::Local::default();
        assert!(!l.list_view());
        l.set_list_view(true);
        let json = serde_json::to_string(&l).unwrap();
        assert!(json.contains("\"list_view\":true"));
        let back: local::Local = serde_json::from_str(&json).unwrap();
        assert!(back.list_view());
        l.set_list_view(false);
        assert!(!serde_json::to_string(&l).unwrap().contains("list_view"));
    }

    /// Text the store refused (over the limit) is not thrown away by opening
    /// another note, making one, or changing the notebook. (Needs a display.)
    #[test]
    fn text_that_could_not_be_saved_stays_in_its_editor() {
        let _shelf = notes::tests::ONE_SHELF
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        notes::install(
            std::env::temp_dir().join(format!("desklink-long-{}", uuid::Uuid::new_v4())),
        );
        crate::test_display::run(|| {
            let resources = crate::load_resources().expect("the bundled resources");
            gio::resources_register(&resources);
            let app = adw::Application::builder()
                .application_id("derx06.desklink.com.test")
                .build();
            let window = DesklinkWindow::new(&app);
            let (a, b) = (
                notes::new_note("first note").expect("a"),
                notes::new_note("second note").expect("b"),
            );
            let page = Page::new(&window);
            page.open_id(&a);
            let long = "word ".repeat(crate::core::notes::MAX_NOTE_BYTES / 5 + 10);
            let editor = Rc::clone(&page.inner.editor);
            editor.body.buffer().set_text(&long);
            editor.dirty.set(true);
            page.open_id(&b);
            let open = || editor.open.borrow().as_ref().map(|(id, _)| id.clone());
            assert_eq!(open().as_deref(), Some(a.as_str()));
            let count = notes::notes().len();
            page.inner.new_note_with("", "");
            assert_eq!(notes::notes().len(), count);
            assert!(!page.flush(), "the picker asks this before it switches");
            let anchor = page.inner.list.clone();
            page.inner
                .card_action(&a, CardAction::Trash, anchor.upcast_ref());
            assert!(
                !notes::note(&a).unwrap().is_trashed(),
                "not over unsaved text"
            );
            assert!(editor.saved.tooltip_text().is_some(), "the reason is kept");
            assert_eq!(editor.text(), long);
            // Shortened, it saves, and the other note opens.
            editor.body.buffer().set_text("short again");
            editor.dirty.set(true);
            page.open_id(&b);
            assert_eq!(open().as_deref(), Some(b.as_str()));
            assert_eq!(notes::note(&a).unwrap().body, "short again");
        });
    }

    /// Pinning goes through the synced `pinned` flag: the pinned note is
    /// listed first, and both the pin and the unpin are stored.
    #[test]
    fn a_pin_sorts_first_and_unpinning_puts_it_back() {
        let _shelf = notes::tests::ONE_SHELF
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        notes::install(std::env::temp_dir().join(format!("desklink-pin-{}", uuid::Uuid::new_v4())));
        let (a, b) = (
            notes::new_note("first note").expect("a"),
            notes::new_note("second note").expect("b"),
        );
        let order = || notes::notes().into_iter().map(|n| n.id).collect::<Vec<_>>();
        // Newest first without a pin.
        let before = order();
        let oldest = before.last().cloned().unwrap();
        assert!(before.contains(&a) && before.contains(&b));
        notes::edit_note(&oldest, |n| n.pinned = true).unwrap();
        assert_eq!(order().first(), Some(&oldest));
        assert!(notes::note(&oldest).unwrap().pinned);
        notes::edit_note(&oldest, |n| n.pinned = false).unwrap();
        assert!(!notes::note(&oldest).unwrap().pinned);
        assert!(notes::notes().iter().all(|n| !n.pinned), "no pin left");
    }
}

/// Notes and Snippets with no phone to show pages for (they are the user's,
/// paired or not): its own view in the window, switched between the two.
#[derive(Debug)]
pub(super) struct Solo {
    pub(super) root: gtk::Widget,
    pub(super) notes: Page,
    stack: adw::ViewStack,
    snippets: gtk::Box,
    shown: Cell<u64>,
}

impl Solo {
    pub(super) fn new(win: &DesklinkWindow) -> Self {
        let notes = Page::new(win);
        let snippets = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .margin_top(12)
            .margin_bottom(28)
            .margin_start(18)
            .margin_end(18)
            .build();
        let stack = adw::ViewStack::new();
        stack.add_titled_with_icon(
            &notes.root,
            Some("notes"),
            "Notes",
            "desklink-edit-note-symbolic",
        );
        stack.add_titled_with_icon(
            &gtk::ScrolledWindow::builder()
                .hscrollbar_policy(gtk::PolicyType::Never)
                .child(
                    &adw::Clamp::builder()
                        .maximum_size(720)
                        .child(&snippets)
                        .build(),
                )
                .build(),
            Some("snippets"),
            "Snippets",
            "desklink-keep-symbolic",
        );
        let back = gtk::Button::builder()
            .icon_name("go-previous-symbolic")
            .tooltip_text("Back")
            .build();
        back.update_property(&[gtk::accessible::Property::Label("Back")]);
        {
            let win = win.downgrade();
            back.connect_clicked(move |_| {
                if let Some(win) = win.upgrade() {
                    win.leave_solo();
                }
            });
        }
        // The switcher is in the header, or along the bottom when narrow
        // (`apply_layout`).
        let switcher = adw::ViewSwitcher::builder()
            .stack(&stack)
            .policy(adw::ViewSwitcherPolicy::Wide)
            .build();
        switcher.set_widget_name("solo-switcher");
        let header = adw::HeaderBar::builder().title_widget(&switcher).build();
        header.pack_start(&back);
        // New note is the notes tab's action only.
        header.pack_end(&notes.bar);
        {
            let add = notes.bar.clone();
            stack.connect_visible_child_name_notify(move |stack| {
                add.set_visible(stack.visible_child_name().as_deref() == Some("notes"));
            });
        }
        let bar = adw::ViewSwitcherBar::builder().stack(&stack).build();
        bar.set_widget_name("solo-bar");
        let view = adw::ToolbarView::new();
        view.add_top_bar(&header);
        view.add_bottom_bar(&bar);
        view.set_content(Some(&stack));
        Self {
            root: view.upcast(),
            notes,
            stack,
            snippets,
            shown: Cell::new(u64::MAX),
        }
    }

    pub(super) fn show(&self, which: &str) {
        self.stack.set_visible_child_name(which);
        self.update();
    }

    pub(super) fn update(&self) {
        self.notes.update();
        let generation = notes::generation();
        if self.shown.replace(generation) != generation {
            super::clipboard::fill_snippets(&self.snippets);
        }
    }
}
