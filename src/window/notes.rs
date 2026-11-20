//! The Notes page (F6): the user's notes, here and on the phone. Quick links
//! (views of the notes), a list of note cards (search, tags, colour, time)
//! beside the editor (`notes_editor`): Markdown as the text, shown styled as
//! you write it. Tags, tasks, highlights and links are read out of the text,
//! so they sync as text; pins sync as before; colours, reminders and saved
//! searches stay on this computer (`notes_local`).

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};

use super::notes_editor::{self as ed, Editor, Event};
use super::notes_local as local;
use super::notes_md::{self as md, Highlight, Query, Task};
use super::ui_kit::{self, ButtonKind};
use super::{clipboard, text, toast_from, DesklinkWindow};
use crate::device_links::daemon::DaemonCommand;
use crate::device_links::device::DeviceView;
use crate::device_links::notes::{self, Note};

/// The page is wide enough for Quick links as a column of their own.
const WIDE: i32 = 1180;
/// Reminders are checked this often.
const REMIND_EVERY: u32 = 15;

/// Which notes the list shows.
#[derive(Debug, Clone, PartialEq, Eq)]
enum View {
    All,
    Pinned,
    Recent,
    Reminders,
    Tasks,
    Highlights,
    Tag(String),
    Saved(String),
}

impl View {
    fn title(&self) -> String {
        match self {
            Self::All => "All notes".into(),
            Self::Pinned => "Pinned".into(),
            Self::Recent => "Recent".into(),
            Self::Reminders => "Reminders".into(),
            Self::Tasks => "Tasks".into(),
            Self::Highlights => "Highlights".into(),
            Self::Tag(tag) => format!("#{tag}"),
            Self::Saved(query) => query.clone(),
        }
    }

    fn key(&self) -> String {
        match self {
            Self::All => "all".into(),
            Self::Pinned => "pinned".into(),
            Self::Recent => "recent".into(),
            Self::Reminders => "reminders".into(),
            Self::Tasks => "tasks".into(),
            Self::Highlights => "highlights".into(),
            Self::Tag(tag) => format!("tag:{tag}"),
            Self::Saved(query) => format!("saved:{query}"),
        }
    }

    /// Lists of tasks or highlights, not of notes.
    fn is_items(&self) -> bool {
        matches!(self, Self::Tasks | Self::Highlights)
    }

    /// What an empty list says: (title, words).
    fn empty(&self) -> (&'static str, &'static str) {
        match self {
            Self::Pinned => (
                "Nothing pinned",
                "Pin a note from its header to keep it at the top.",
            ),
            Self::Reminders => (
                "No reminders",
                "Use the bell in a note to be reminded on this computer.",
            ),
            Self::Tasks => (
                "No tasks",
                "Lines like - [ ] call the bank in a note appear here.",
            ),
            Self::Highlights => (
                "No highlights",
                "Wrap words in ==double equals== to highlight them.",
            ),
            Self::Tag(_) => ("No notes with this tag", "Type #tag in a note to tag it."),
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

/// What is read out of one note's text, kept until the note changes.
#[derive(Debug, Default)]
struct NoteIndex {
    tags: Vec<String>,
    tasks: Vec<Task>,
    highlights: Vec<Highlight>,
}

/// A note is read for tags and tasks only up to this size.
const INDEX_LIMIT: usize = 400_000;

/// Shows another tab of the page the notes are in ("snippets", "clipboard").
type TabSwitch = Rc<dyn Fn(&str)>;

struct Inner {
    shell: gtk::Stack,
    split: adw::NavigationSplitView,
    list: gtk::ListBox,
    items: gtk::ListBox,
    list_stack: gtk::Stack,
    search: gtk::SearchEntry,
    editor: Rc<Editor>,
    tidy: gtk::Button,
    save_search: gtk::Button,
    tasks_bar: gtk::Box,
    title_button: gtk::MenuButton,
    title_label: gtk::Label,
    title_plain: gtk::Label,
    count: gtk::Label,
    quick: gtk::ListBox,
    quick_scroll: gtk::ScrolledWindow,
    links_col: gtk::Box,
    quick_popover: gtk::Popover,
    none_title: gtk::Label,
    none_body: gtk::Label,
    view: RefCell<View>,
    query: RefCell<Query>,
    task_show: Cell<TaskShow>,
    index: RefCell<HashMap<String, (i64, Rc<NoteIndex>)>>,
    item_text: RefCell<HashMap<String, String>>,
    tags_open: Cell<bool>,
    tab: RefCell<Option<TabSwitch>>,
    clipboard_tab: Cell<bool>,
    shown: Cell<u64>,
    wide: Cell<bool>,
}

#[derive(Clone)]
pub(super) struct Page {
    pub(super) root: gtk::Widget,
    /// "New note": the page's one filled action. The window puts it in the
    /// header bar (the solo view in its own).
    pub(super) add: gtk::Button,
    inner: Rc<Inner>,
}

impl std::fmt::Debug for Page {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("notes::Page")
    }
}

/// A line of a note as plain words for the list: its list, task and heading
/// marks and its bold, italic and code marks left out.
pub(in crate::window) fn plain_words(line: &str) -> String {
    md::plain_line(line)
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
        .map(|(when, now)| super::history::time_label(now, &when))
        .unwrap_or_default()
}

fn now_secs() -> i64 {
    glib::real_time() / 1_000_000
}

fn icon(name: &str) -> gtk::Image {
    gtk::Image::builder()
        .icon_name(name)
        .pixel_size(16)
        .css_classes(["dl-glyph"])
        .build()
}

/// The words a row of Quick links reads out, with its count.
fn quick_row(key: &str, glyph: &str, words: &str, count: Option<usize>) -> gtk::ListBoxRow {
    let line = gtk::Box::builder().spacing(10).build();
    line.append(&icon(glyph));
    line.append(
        &gtk::Label::builder()
            .label(words)
            .xalign(0.0)
            .hexpand(true)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .build(),
    );
    if let Some(count) = count.filter(|c| *c > 0) {
        line.append(
            &gtk::Label::builder()
                .label(count.to_string())
                .css_classes(["dl-secondary", "dl-when"])
                .build(),
        );
    }
    let row = gtk::ListBoxRow::builder()
        .child(&line)
        .css_classes(["dl-quick-row"])
        .build();
    row.set_widget_name(key);
    let name = match count {
        Some(count) if count > 0 => format!("{words}, {count}"),
        _ => words.to_string(),
    };
    row.update_property(&[gtk::accessible::Property::Label(&name)]);
    row
}

fn quick_header(words: &str, key: Option<&str>) -> gtk::ListBoxRow {
    let label = gtk::Label::builder()
        .label(words)
        .xalign(0.0)
        .css_classes(["dl-section"])
        .build();
    let row = gtk::ListBoxRow::builder()
        .child(&label)
        .selectable(false)
        .activatable(key.is_some())
        .css_classes(["dl-quick-head"])
        .build();
    row.set_widget_name(key.unwrap_or(""));
    row
}

impl Inner {
    fn index_of(&self, note: &Note) -> Rc<NoteIndex> {
        if let Some((modified, index)) = self.index.borrow().get(&note.id) {
            if *modified == note.modified {
                return Rc::clone(index);
            }
        }
        let index = if note.body.len() > INDEX_LIMIT {
            NoteIndex::default()
        } else {
            let all = format!("{}\n{}", note.title, note.body);
            NoteIndex {
                tags: md::hashtags(&all),
                tasks: md::tasks(&note.body),
                highlights: md::highlights(&note.body),
            }
        };
        let index = Rc::new(index);
        self.index
            .borrow_mut()
            .insert(note.id.clone(), (note.modified, Rc::clone(&index)));
        index
    }

    fn set_view(self: &Rc<Self>, view: View) {
        self.view.replace(view);
        self.rebuild();
        self.quick_popover.popdown();
        self.split.set_show_content(false);
    }

    fn select_key(self: &Rc<Self>, key: &str) {
        match key {
            "all" => self.set_view(View::All),
            "pinned" => self.set_view(View::Pinned),
            "recent" => self.set_view(View::Recent),
            "reminders" => self.set_view(View::Reminders),
            "tasks" => self.set_view(View::Tasks),
            "highlights" => self.set_view(View::Highlights),
            "tags-toggle" => {
                self.tags_open.set(!self.tags_open.get());
                self.rebuild_links(&self.last_counts());
            }
            "snippets" | "clipboard" => {
                let handler = self.tab.borrow().clone();
                self.quick_popover.popdown();
                if let Some(handler) = handler {
                    handler(key);
                }
            }
            _ => {
                if let Some(tag) = key.strip_prefix("tag:") {
                    self.set_view(View::Tag(tag.to_string()));
                } else if let Some(query) = key.strip_prefix("saved:") {
                    self.set_view(View::Saved(query.to_string()));
                }
            }
        }
    }

    fn last_counts(&self) -> Counts {
        let notes = notes::notes();
        self.counts(&notes)
    }

    fn counts(&self, notes: &[Note]) -> Counts {
        let mut counts = Counts {
            all: notes.len(),
            ..Counts::default()
        };
        let local = local::read(|l| l.clone());
        for note in notes {
            let index = self.index_of(note);
            counts.pinned += usize::from(note.pinned);
            counts.open_tasks += index.tasks.iter().filter(|t| !t.done).count();
            counts.highlights += index.highlights.len();
            counts.reminders += usize::from(local.reminder(&note.id).is_some());
            for tag in &index.tags {
                *counts.tags.entry(tag.clone()).or_default() += 1;
            }
        }
        counts.saved = local.searches().to_vec();
        counts
    }

    /// Quick links: the views, the tags, the saved searches, the other tabs.
    fn rebuild_links(self: &Rc<Self>, counts: &Counts) {
        while let Some(row) = self.quick.row_at_index(0) {
            self.quick.remove(&row);
        }
        self.quick.append(&quick_header("Quick links", None));
        for (key, glyph, words, count) in [
            (
                "all",
                "desklink-description-symbolic",
                "All notes",
                Some(counts.all),
            ),
            (
                "pinned",
                "desklink-keep-symbolic",
                "Pinned",
                Some(counts.pinned),
            ),
            ("recent", "desklink-history-symbolic", "Recent", None),
            (
                "reminders",
                "desklink-notifications-symbolic",
                "Reminders",
                Some(counts.reminders),
            ),
            (
                "tasks",
                "desklink-check-box-symbolic",
                "Tasks",
                Some(counts.open_tasks),
            ),
            (
                "highlights",
                "desklink-edit-symbolic",
                "Highlights",
                Some(counts.highlights),
            ),
        ] {
            self.quick.append(&quick_row(key, glyph, words, count));
        }
        if !counts.tags.is_empty() {
            let header = quick_header(
                if self.tags_open.get() {
                    "Tags  \u{25BE}"
                } else {
                    "Tags  \u{25B8}"
                },
                Some("tags-toggle"),
            );
            header.update_property(&[gtk::accessible::Property::Label("Tags, show or hide")]);
            self.quick.append(&header);
            if self.tags_open.get() {
                for (tag, count) in &counts.tags {
                    self.quick.append(&quick_row(
                        &format!("tag:{tag}"),
                        "desklink-badge-symbolic",
                        &format!("#{tag}"),
                        Some(*count),
                    ));
                }
            }
        }
        if !counts.saved.is_empty() {
            self.quick.append(&quick_header("Saved searches", None));
            for query in &counts.saved {
                let row = quick_row(
                    &format!("saved:{query}"),
                    "desklink-search-symbolic",
                    query,
                    None,
                );
                // A saved search can be taken away again.
                if let Some(line) = row.child().and_downcast::<gtk::Box>() {
                    let remove = ui_kit::icon_button(
                        "desklink-close-symbolic",
                        &format!("Remove saved search {query}"),
                    );
                    let (weak, query) = (Rc::downgrade(self), query.clone());
                    remove.connect_clicked(move |_| {
                        let Some(inner) = weak.upgrade() else { return };
                        local::change(|l| l.remove_search(&query));
                        if *inner.view.borrow() == View::Saved(query.clone()) {
                            inner.view.replace(View::All);
                        }
                        // After this click: it removes the button's own row.
                        glib::idle_add_local_once(move || inner.rebuild());
                    });
                    line.append(&remove);
                }
                self.quick.append(&row);
            }
        }
        self.quick.append(&quick_header("Other", None));
        self.quick.append(&quick_row(
            "snippets",
            "desklink-keep-symbolic",
            "Snippets",
            None,
        ));
        if self.clipboard_tab.get() {
            self.quick.append(&quick_row(
                "clipboard",
                "desklink-content-paste-symbolic",
                "Clipboard",
                None,
            ));
        }
        let key = self.view.borrow().key();
        let mut index = 0;
        while let Some(row) = self.quick.row_at_index(index) {
            if row.widget_name() == key {
                self.quick.select_row(Some(&row));
            }
            index += 1;
        }
    }

    fn card(&self, note: &Note, local: &local::Local) -> gtk::ListBoxRow {
        let index = self.index_of(note);
        let column = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(4)
            .build();
        let head = gtk::Box::builder().spacing(6).build();
        let title = super::ellipsized(&note.label(), &["dl-note-title"]);
        title.set_xalign(0.0);
        title.set_hexpand(true);
        head.append(&title);
        if note.pinned {
            head.append(
                &gtk::Image::builder()
                    .icon_name("desklink-keep-filled-symbolic")
                    .pixel_size(14)
                    .valign(gtk::Align::Center)
                    .tooltip_text("Pinned")
                    .css_classes(["dl-glyph"])
                    .build(),
            );
        }
        column.append(&head);
        let preview = card_preview(note);
        if !preview.is_empty() {
            let label = gtk::Label::builder()
                .label(&preview)
                .xalign(0.0)
                .wrap(true)
                .wrap_mode(gtk::pango::WrapMode::WordChar)
                .lines(3)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .css_classes(["dl-secondary", "dl-note-preview"])
                .build();
            column.append(&label);
        }
        let foot = gtk::Box::builder().spacing(6).build();
        foot.set_widget_name("note-line");
        let chips = gtk::Box::builder().spacing(4).hexpand(true).build();
        let mut spoken = vec![note.label()];
        if let Some((name, tone)) = local.label(&note.id).and_then(local::tone_of) {
            chips.append(&ed::chip(name, tone));
            spoken.push(name.to_string());
        }
        for tag in index.tags.iter().take(2) {
            chips.append(&ed::chip(&format!("#{tag}"), local::tag_tone(tag)));
            spoken.push(format!("tag {tag}"));
        }
        if index.tags.len() > 2 {
            chips.append(&ed::chip(&format!("+{}", index.tags.len() - 2), "neutral"));
        }
        if let Some(reminder) = local.reminder(&note.id) {
            let overdue = reminder.at <= now_secs();
            let words = if overdue {
                "Overdue".to_string()
            } else {
                ed::reminder_words(reminder.at)
            };
            chips.append(&ed::chip(&words, if overdue { "error" } else { "accent" }));
            spoken.push(format!("reminder {words}"));
        }
        foot.append(&chips);
        let when = modified_words(note.modified);
        foot.append(
            &gtk::Label::builder()
                .label(&when)
                .valign(gtk::Align::Center)
                .css_classes(["dl-secondary", "dl-when"])
                .build(),
        );
        spoken.push(when);
        column.append(&foot);
        let row = gtk::ListBoxRow::builder()
            .child(&column)
            .css_classes(["dl-note-card"])
            .build();
        row.set_widget_name(&note.id);
        row.update_property(&[gtk::accessible::Property::Label(&spoken.join(", "))]);
        row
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

    fn highlight_row(&self, note: &Note, highlight: &Highlight, number: usize) -> gtk::ListBoxRow {
        let words = gtk::Label::builder()
            .label(&highlight.text)
            .xalign(0.0)
            .wrap(true)
            .css_classes(["dl-hl-text"])
            .build();
        let from = gtk::Label::builder()
            .label(note.label())
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes(["dl-secondary"])
            .build();
        let column = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(4)
            .build();
        column.append(&words);
        column.append(&from);
        let row = gtk::ListBoxRow::builder()
            .child(&column)
            .css_classes(["dl-note-card"])
            .build();
        let name = format!("{}\t{}\t{number}", note.id, highlight.line);
        row.set_widget_name(&name);
        self.item_text.borrow_mut().insert(
            name,
            format!("{} {}", highlight.text, note.label()).to_lowercase(),
        );
        row
    }
}

#[derive(Debug, Default)]
struct Counts {
    all: usize,
    pinned: usize,
    reminders: usize,
    open_tasks: usize,
    highlights: usize,
    tags: BTreeMap<String, usize>,
    saved: Vec<String>,
}

impl Inner {
    /// Redraws the list and Quick links from the notes.
    fn rebuild(self: &Rc<Self>) {
        let all = notes::notes();
        let counts = self.counts(&all);
        let local = local::read(|l| l.clone());
        let view = self.view.borrow().clone();
        self.title_label.set_label(&view.title());
        self.title_plain.set_label(&view.title());
        let (title, words) = view.empty();
        self.none_title.set_label(title);
        self.none_body.set_label(words);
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
        self.list_stack
            .set_visible_child_name(if view.is_items() { "items" } else { "notes" });
        self.tasks_bar.set_visible(view == View::Tasks);
        let mut shown = 0;
        if view.is_items() {
            for note in &all {
                let index = self.index_of(note);
                if view == View::Tasks {
                    for task in &index.tasks {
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
                } else {
                    for (number, highlight) in index.highlights.iter().enumerate() {
                        self.items
                            .append(&self.highlight_row(note, highlight, number));
                        shown += 1;
                    }
                }
            }
            self.items.invalidate_filter();
        } else {
            let mut chosen: Vec<&Note> = all
                .iter()
                .filter(|note| match &view {
                    View::Pinned => note.pinned,
                    View::Reminders => local.reminder(&note.id).is_some(),
                    View::Tag(tag) => {
                        let query = Query {
                            terms: Vec::new(),
                            tags: vec![tag.clone()],
                        };
                        query.matches("", "", &self.index_of(note).tags)
                    }
                    View::Saved(text) => {
                        let tags = self.index_of(note).tags.clone();
                        md::parse_query(text).matches(&note.title, &note.body, &tags)
                    }
                    _ => true,
                })
                .collect();
            match view {
                View::Recent => {
                    chosen.sort_by_key(|n| std::cmp::Reverse(n.modified));
                    chosen.truncate(30);
                }
                View::Reminders => {
                    chosen.sort_by_key(|n| local.reminder(&n.id).map_or(i64::MAX, |r| r.at))
                }
                _ => {}
            }
            for note in chosen {
                let row = self.card(note, &local);
                self.list.append(&row);
                shown += 1;
                if open.as_ref().is_some_and(|(id, _)| *id == note.id) {
                    self.list.select_row(Some(&row));
                }
            }
            self.list.invalidate_filter();
        }
        self.count.set_label(&if shown == 0 {
            String::new()
        } else {
            shown.to_string()
        });
        let (removable, kept) = notes::duplicate_copies_preview();
        self.tidy.set_visible(removable + kept > 0);
        self.shell
            .set_visible_child_name(if all.is_empty() { "blank" } else { "notes" });
        self.save_search
            .set_visible(!self.query.borrow().is_empty() && !view.is_items());
        self.rebuild_links(&counts);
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
        // Colours and reminders of notes that are gone.
        let all = notes::notes();
        if local::read(|l| l.reminders_by_time().len()) > 0
            || local::read(|l| all.iter().any(|n| l.label(&n.id).is_some()))
        {
            let known: std::collections::HashSet<&str> =
                all.iter().map(|n| n.id.as_str()).collect();
            if local::read(|l| l.clone().prune(|id| known.contains(id))) {
                local::change(|l| {
                    l.prune(|id| known.contains(id));
                });
            }
        }
        self.rebuild();
        let open = self.editor.open.borrow().clone();
        if let Some((id, modified)) = open {
            let typing = self.editor.pending.borrow().is_some();
            match notes::note(&id) {
                // Deleted on the phone.
                None if !typing => self.editor.load(None),
                Some(note) if note.modified != modified && !typing => self.editor.load(Some(&note)),
                _ => {}
            }
        }
    }

    /// Opens the note `id` in the editor, whatever view is shown.
    fn open_note(self: &Rc<Self>, id: &str, line: Option<usize>) {
        self.editor.save();
        self.update();
        let Some(note) = notes::note(id) else { return };
        let listed = |inner: &Inner| {
            let mut at = 0;
            while let Some(row) = inner.list.row_at_index(at) {
                if row.widget_name() == id {
                    return Some(row);
                }
                at += 1;
            }
            None
        };
        if listed(self).is_none() || !self.query.borrow().is_empty() && !self.visible(id) {
            self.search.set_text("");
            self.view.replace(View::All);
            self.rebuild();
        }
        self.editor.load(Some(&note));
        if let Some(row) = listed(self) {
            self.list.select_row(Some(&row));
        }
        self.split.set_show_content(true);
        if let Some(line) = line {
            self.editor.goto_line(line);
        }
    }

    fn visible(&self, id: &str) -> bool {
        let query = self.query.borrow();
        query.is_empty()
            || notes::note(id)
                .is_some_and(|n| query.matches(&n.title, &n.body, &self.index_of(&n).tags))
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

    fn new_note_with(self: &Rc<Self>, title: &str, body: &str) {
        self.editor.save();
        self.search.set_text("");
        let Some(id) = notes::new_note(body) else {
            toast_from(&self.list, "Too many notes (2000 at most)");
            return;
        };
        if !title.is_empty() {
            let _ = notes::edit_note(&id, |n| n.title = title.to_string());
        }
        if !matches!(*self.view.borrow(), View::All | View::Recent) {
            self.view.replace(View::All);
        }
        self.refresh_now();
        self.open_note(&id, None);
        if title.is_empty() {
            self.editor.title.grab_focus();
        } else {
            self.editor.body.grab_focus();
        }
    }

    /// Notes whose reminder has come: a desktop notification each, once.
    fn remind(self: &Rc<Self>) {
        let due = local::read(|l| l.due(now_secs()));
        if due.is_empty() {
            return;
        }
        for id in due {
            match notes::note(&id) {
                Some(note) => {
                    let notification = crate::application::desk_notification(&format!(
                        "Reminder: {}",
                        note.label()
                    ));
                    let preview = card_preview(&note);
                    if !preview.is_empty() {
                        notification.set_body(Some(&preview));
                    }
                    if let Some(app) = gio::Application::default() {
                        app.send_notification(Some(&format!("note-reminder-{id}")), &notification);
                    }
                    local::change(|l| l.mark_fired(&id));
                }
                None => local::change(|l| l.set_reminder(&id, None)),
            }
        }
        self.rebuild();
        self.editor.refresh_chips();
    }

    /// Ctrl+P: type a few letters of a title, Enter.
    fn quick_switcher(self: &Rc<Self>) {
        let Some(window) = self.list.root().and_downcast::<DesklinkWindow>() else {
            return;
        };
        let entry = gtk::SearchEntry::builder()
            .placeholder_text("Go to note")
            .hexpand(true)
            .build();
        entry.update_property(&[gtk::accessible::Property::Label("Go to note")]);
        let results = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::Single)
            .css_classes(["dl-complete-list"])
            .build();
        results.update_property(&[gtk::accessible::Property::Label("Matching notes")]);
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
                        .label(note.label())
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

    /// Quick links as a column when the page is wide, else behind the title.
    fn place_links(&self, wide: bool) {
        if self.wide.replace(wide) == wide {
            return;
        }
        if wide {
            self.quick_popover.set_child(None::<&gtk::Widget>);
            self.links_col.append(&self.quick_scroll);
            self.title_button.set_popover(None::<&gtk::Popover>);
            self.title_button.set_visible(false);
            self.title_plain.set_visible(true);
        } else {
            self.links_col.remove(&self.quick_scroll);
            self.quick_popover.set_child(Some(&self.quick_scroll));
            self.title_button.set_popover(Some(&self.quick_popover));
            self.title_button.set_visible(true);
            self.title_plain.set_visible(false);
        }
        self.links_col.set_visible(wide);
    }
}

fn pin_save_search(inner: &Rc<Inner>) {
    let query = inner.search.text().trim().to_string();
    if query.is_empty() {
        return;
    }
    local::change(|l| l.add_search(&query));
    toast_from(&inner.list, "Search saved in Quick links");
    inner.rebuild();
}

/// Asks, with the counts, before deleting duplicate conflicted copies. A copy
/// with text found nowhere else is never deleted; it is only counted.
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
            "{removable} conflicted {} the same text as another note and will be deleted, here and on your phone.{}",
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
            window.show_feature_toast(&format!("Removed {removed} duplicate copies"));
        }
    });
    dialog.present(Some(&window));
}

impl Page {
    pub(super) fn new(win: &DesklinkWindow) -> Self {
        let search = gtk::SearchEntry::builder()
            .placeholder_text("Search notes")
            .hexpand(true)
            .build();
        search.update_property(&[gtk::accessible::Property::Label("Search notes")]);
        super::find::register(&search);
        let add = ui_kit::button(
            ButtonKind::Primary,
            "New note",
            Some("desklink-add-symbolic"),
        );
        super::transfers::mark_compact(&add);
        add.set_tooltip_text(Some("New note (Ctrl+N)"));

        // The head of the list: the view, its count, new from a template.
        let title_label = gtk::Label::builder()
            .xalign(0.0)
            .css_classes(["dl-list-title"])
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .build();
        let chevron = icon("desklink-expand-more-symbolic");
        let title_box = gtk::Box::builder().spacing(4).build();
        title_box.append(&title_label);
        title_box.append(&chevron);
        let title_button = gtk::MenuButton::builder()
            .child(&title_box)
            .tooltip_text("Quick links")
            .css_classes(["flat", "dl-title-button"])
            .build();
        title_button.update_property(&[gtk::accessible::Property::Label("Quick links")]);
        let count = gtk::Label::builder()
            .css_classes(["dl-secondary", "dl-when"])
            .valign(gtk::Align::Center)
            .build();
        let templates = gtk::MenuButton::builder()
            .icon_name("desklink-add-symbolic")
            .tooltip_text("New note from a template")
            .css_classes(["dl-icon-btn"])
            .valign(gtk::Align::Center)
            .build();
        templates.update_property(&[gtk::accessible::Property::Label("New note from a template")]);
        let template_pop = gtk::Popover::new();
        let template_list = gtk::Box::new(gtk::Orientation::Vertical, 2);
        template_list.append(&text("New from template", &["dl-section"]));
        let top = gtk::Box::builder()
            .spacing(6)
            .margin_start(12)
            .margin_end(10)
            .margin_top(10)
            .build();
        let title_plain = gtk::Label::builder()
            .xalign(0.0)
            .css_classes(["dl-list-title"])
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .visible(false)
            .margin_start(8)
            .build();
        top.append(&title_button);
        top.append(&title_plain);
        top.append(&count);
        top.append(&gtk::Box::builder().hexpand(true).build());
        top.append(&templates);
        let search_row = gtk::Box::builder()
            .margin_start(12)
            .margin_end(12)
            .margin_top(8)
            .margin_bottom(8)
            .build();
        search_row.append(&search);

        let list = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::Single)
            .css_classes(["dl-cards"])
            .build();
        list.update_property(&[gtk::accessible::Property::Label("Notes")]);
        let items = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["dl-cards"])
            .build();
        items.update_property(&[gtk::accessible::Property::Label("Tasks and highlights")]);
        // A search with no hits says so (no notes at all is the whole page's
        // empty state, `blank`).
        let none = clipboard::empty_state(
            "desklink-search-symbolic",
            "No matching notes",
            "Try other words.",
        );
        list.set_placeholder(Some(&none.root));
        let none_items = clipboard::empty_state(
            "desklink-check-box-symbolic",
            "Nothing here",
            "Try other words.",
        );
        items.set_placeholder(Some(&none_items.root));
        let blank = clipboard::empty_state(
            "desklink-edit-note-symbolic",
            "No notes yet",
            "Notes you write here also appear on your phone, and the other way round.",
        );
        let first = ui_kit::button(
            ButtonKind::Primary,
            "New note",
            Some("desklink-add-symbolic"),
        );
        first.set_halign(gtk::Align::Center);
        blank.root.append(&first);

        let tidy = ui_kit::button(ButtonKind::Text, "Remove duplicate copies", None);
        tidy.set_tooltip_text(Some(
            "Deletes conflicted copies that say exactly what another note says",
        ));
        tidy.set_margin_start(12);
        tidy.set_margin_end(12);
        tidy.set_margin_bottom(6);
        tidy.set_visible(false);
        tidy.connect_clicked(confirm_remove_duplicates);
        let save_search = ui_kit::button(
            ButtonKind::Text,
            "Save this search",
            Some("desklink-search-symbolic"),
        );
        save_search.set_margin_start(12);
        save_search.set_margin_end(12);
        save_search.set_margin_bottom(6);
        save_search.set_halign(gtk::Align::Start);
        save_search.set_visible(false);
        let tasks_bar_inner = gtk::Box::builder()
            .margin_start(12)
            .margin_end(12)
            .margin_bottom(8)
            .build();
        let tasks_bar = gtk::Box::builder().visible(false).build();
        tasks_bar.append(&tasks_bar_inner);

        let list_stack = gtk::Stack::new();
        for (name, widget) in [("notes", &list), ("items", &items)] {
            list_stack.add_named(
                &gtk::ScrolledWindow::builder()
                    .hscrollbar_policy(gtk::PolicyType::Never)
                    .vexpand(true)
                    .child(widget)
                    .build(),
                Some(name),
            );
        }
        let sidebar_box = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .css_classes(["dl-note-list-pane"])
            .build();
        for widget in [
            top.upcast_ref::<gtk::Widget>(),
            search_row.upcast_ref(),
            tidy.upcast_ref(),
            save_search.upcast_ref(),
            tasks_bar.upcast_ref(),
            list_stack.upcast_ref(),
        ] {
            sidebar_box.append(widget);
        }

        // The editor.
        let editor = Editor::new();
        let empty = clipboard::empty_state(
            "desklink-edit-note-symbolic",
            "No note selected",
            "Pick a note on the left, or use New note.",
        );
        editor.stack.add_named(&editor.root, Some("editor"));
        editor.stack.add_named(&empty.root, Some("none"));
        editor.stack.set_visible_child_name("none");

        let split = adw::NavigationSplitView::builder()
            .sidebar(&adw::NavigationPage::new(&sidebar_box, "Notes"))
            .content(&adw::NavigationPage::new(&editor.stack, "Note"))
            .min_sidebar_width(240.0)
            .max_sidebar_width(340.0)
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

        // Quick links.
        let quick = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::Single)
            .css_classes(["dl-quick-links"])
            .build();
        quick.update_property(&[gtk::accessible::Property::Label("Quick links")]);
        let quick_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .propagate_natural_width(true)
            .child(&quick)
            .build();
        let quick_popover = gtk::Popover::new();
        quick_popover.set_child(Some(&quick_scroll));
        title_button.set_popover(Some(&quick_popover));
        let links_col = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .width_request(200)
            .visible(false)
            .css_classes(["dl-note-links"])
            .build();

        let outer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        outer.append(&links_col);
        split.set_hexpand(true);
        outer.append(&split);
        let shell = gtk::Stack::new();
        shell.add_named(&outer, Some("notes"));
        shell.add_named(&blank.root, Some("blank"));

        let inner = Rc::new(Inner {
            shell: shell.clone(),
            split,
            list,
            items,
            list_stack,
            search,
            editor,
            tidy,
            save_search,
            tasks_bar,
            title_button,
            title_label,
            title_plain,
            count,
            quick,
            quick_scroll,
            links_col,
            quick_popover,
            none_title: none.title.clone(),
            none_body: none.body.clone(),
            view: RefCell::new(View::All),
            query: RefCell::new(Query::default()),
            task_show: Cell::new(TaskShow::Open),
            index: RefCell::default(),
            item_text: RefCell::default(),
            tags_open: Cell::new(true),
            tab: RefCell::new(None),
            clipboard_tab: Cell::new(true),
            shown: Cell::new(u64::MAX),
            wide: Cell::new(false),
        });
        inner.title_label.set_label("All notes");
        let page = Self {
            root: shell.upcast(),
            add: add.clone(),
            inner: Rc::clone(&inner),
        };
        page.connect(
            win,
            &first,
            &templates,
            &template_pop,
            &template_list,
            &tasks_bar_inner,
            &outer,
        );
        page
    }

    #[allow(clippy::too_many_arguments)]
    fn connect(
        &self,
        win: &DesklinkWindow,
        first: &gtk::Button,
        templates: &gtk::MenuButton,
        template_pop: &gtk::Popover,
        template_list: &gtk::Box,
        tasks_bar: &gtk::Box,
        outer: &gtk::Box,
    ) {
        let inner = &self.inner;
        let weak = |inner: &Rc<Inner>| Rc::downgrade(inner);
        let editor = &inner.editor;

        // New notes, blank and from a template.
        for button in [self.add.clone(), first.clone()] {
            let win = win.downgrade();
            button.connect_clicked(move |_| {
                if let Some(win) = win.upgrade() {
                    win.new_note();
                }
            });
        }
        let today = glib::DateTime::now_local()
            .ok()
            .and_then(|d| d.format("%Y-%m-%d").ok())
            .map(|s| s.to_string())
            .unwrap_or_default();
        for (name, title, body) in md::templates(&today) {
            let item = gtk::Button::builder()
                .label(name)
                .css_classes(["flat", "dl-menu-item"])
                .build();
            if let Some(label) = item.child().and_downcast::<gtk::Label>() {
                label.set_xalign(0.0);
            }
            let (w, popover) = (weak(inner), template_pop.clone());
            item.connect_clicked(move |_| {
                popover.popdown();
                if let Some(inner) = w.upgrade() {
                    inner.new_note_with(&title, &body);
                }
            });
            template_list.append(&item);
        }
        template_pop.set_child(Some(template_list));
        templates.set_popover(Some(template_pop));

        // The editor's own events and buttons.
        let w = weak(inner);
        editor.set_events(Rc::new(move |event| {
            let Some(inner) = w.upgrade() else { return };
            match event {
                Event::OpenTag(tag) => inner.set_view(View::Tag(tag)),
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
            if let Some((id, _)) = inner.editor.open.borrow().clone() {
                inner.editor.cancel_save();
                let _ = notes::edit_note(&id, |note| note.deleted = true);
                toast_from(button, "Note deleted");
            }
            inner.editor.load(None);
            inner.split.set_show_content(false);
            inner.refresh_now();
        });
        let w = weak(inner);
        editor.copy.connect_clicked(move |button| {
            if let Some(inner) = w.upgrade() {
                button.clipboard().set_text(&inner.editor.words());
                toast_from(button, "Note copied");
            }
        });
        let w = weak(inner);
        editor.send.connect_clicked(move |button| {
            let Some(inner) = w.upgrade() else { return };
            let Some(window) = button.root().and_downcast::<DesklinkWindow>() else {
                return;
            };
            let words = inner.editor.words();
            if words.is_empty() {
                return;
            }
            // Fire and forget: the phone's answer is not waited for, so
            // it says it is sending, not that it was sent.
            if let (Some(daemon), Some(id)) = (window.daemon(), window.selected_id()) {
                daemon.send(DaemonCommand::SendShareText(id, words));
                toast_from(button, "Sending your note to the phone");
            }
        });

        // Search filters the list as you type.
        let w = weak(inner);
        inner.list.set_filter_func(move |row| {
            let Some(inner) = w.upgrade() else {
                return true;
            };
            inner.visible(row.widget_name().as_str())
        });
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
                inner.list.invalidate_filter();
                inner.items.invalidate_filter();
                inner.save_search.set_visible(
                    !inner.query.borrow().is_empty() && !inner.view.borrow().is_items(),
                );
            }
        });
        let w = weak(inner);
        inner.save_search.connect_clicked(move |_| {
            if let Some(inner) = w.upgrade() {
                pin_save_search(&inner);
            }
        });
        let w = weak(inner);
        inner.list.connect_row_activated(move |_, row| {
            if let Some(inner) = w.upgrade() {
                inner.open_note(row.widget_name().as_str(), None);
            }
        });
        let w = weak(inner);
        inner.items.connect_row_activated(move |_, row| {
            let Some(inner) = w.upgrade() else { return };
            let name = row.widget_name();
            let mut parts = name.split('\t');
            if let (Some(id), Some(line)) =
                (parts.next(), parts.next().and_then(|l| l.parse().ok()))
            {
                inner.open_note(id, Some(line));
            }
        });
        let w = weak(inner);
        inner.quick.connect_row_activated(move |_, row| {
            // After this signal: the rows are rebuilt by the choice.
            let (w, key) = (w.clone(), row.widget_name().to_string());
            glib::idle_add_local_once(move || {
                if let Some(inner) = w.upgrade() {
                    inner.select_key(&key);
                }
            });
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

        // Keys: new note, quick switcher.
        let keys = gtk::ShortcutController::new();
        keys.set_scope(gtk::ShortcutScope::Local);
        for (accel, act) in [("<Control>n", 0), ("<Control>p", 1)] {
            let w = weak(inner);
            let win = win.downgrade();
            let action = gtk::CallbackAction::new(move |_, _| {
                match act {
                    0 => {
                        if let Some(win) = win.upgrade() {
                            win.new_note();
                        }
                    }
                    _ => {
                        if let Some(inner) = w.upgrade() {
                            inner.quick_switcher();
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

        // Quick links as a column when the page is wide.
        let w = weak(inner);
        outer.add_tick_callback(move |outer, _| {
            if let Some(inner) = w.upgrade() {
                inner.place_links(outer.width() >= WIDE);
            }
            glib::ControlFlow::Continue
        });
        // Reminders come due while the app runs.
        let w = weak(inner);
        glib::timeout_add_seconds_local(REMIND_EVERY, move || match w.upgrade() {
            Some(inner) => {
                inner.remind();
                glib::ControlFlow::Continue
            }
            None => glib::ControlFlow::Break,
        });
    }

    /// With a phone to show the page for: "Send to phone" is there, and
    /// works while the phone can be reached. (`None`: the solo view.)
    pub(super) fn set_phone(&self, device: Option<&DeviceView>) {
        let editor = &self.inner.editor;
        let (send, away) = (&editor.send, &editor.away);
        send.set_visible(device.is_some());
        let reason = device.and_then(super::unavailable_reason);
        editor.phone_ready.set(device.is_some() && reason.is_none());
        if let Some(device) = device {
            let words = match &reason {
                Some(reason) => format!("{reason}. Send to phone works again once it is back."),
                None => format!("Send this note to {}", device.name),
            };
            send.set_tooltip_text(Some(&words));
            send.update_property(&[gtk::accessible::Property::Description(&words)]);
            away.set_label(&words);
        }
        // The reason is on the page, not only in a tooltip.
        away.set_visible(reason.is_some());
        editor.sync_share();
    }

    /// Where the Snippets and Clipboard quick links go (`clipboard`: there is
    /// a Clipboard tab).
    pub(super) fn set_tabs(&self, go: TabSwitch, clipboard: bool) {
        self.inner.tab.replace(Some(go));
        self.inner.clipboard_tab.set(clipboard);
        self.inner.shown.set(u64::MAX);
    }

    /// Saves what is typed but not yet saved (the window is closing).
    pub(super) fn flush(&self) {
        if self.inner.editor.pending.borrow().is_some() {
            self.inner.editor.save();
        }
    }

    /// Redraws the list when the notes changed (here, or from the phone),
    /// and the open note when the phone changed it and nothing is typed.
    pub(super) fn update(&self) {
        self.inner.update();
    }

    /// Opens the note `id`, as if its row were chosen ("Find anything").
    pub(super) fn open_id(&self, id: &str) {
        self.inner.update();
        self.inner.open_note(id, None);
    }

    /// Opens the `index`th note listed (debug e2e).
    #[cfg(debug_assertions)]
    pub(super) fn open_nth(&self, index: i32) {
        if let Some(row) = self.inner.list.row_at_index(index) {
            row.emit_activate();
        }
    }

    /// Debug e2e: `view` ("all", "tasks", "tag:work"...), the search text, the
    /// preview, find, the outline: what a shot of the page needs.
    #[cfg(debug_assertions)]
    pub(super) fn debug(&self, what: &str, arg: &str) {
        let inner = &self.inner;
        match what {
            "view" => inner.select_key(arg),
            "search" => inner.search.set_text(arg),
            "save-search" => {
                inner.search.set_text(arg);
                pin_save_search(inner);
            }
            "preview" => inner.editor.set_preview_button(arg == "on"),
            "popup" => inner.editor.debug_popup(arg),
            "outline" => inner.editor.outline_toggle.set_active(arg == "on"),
            "find" => inner.editor.debug_find(arg),
            "select" => inner.editor.debug_select(arg),
            "colour" => {
                if let Some((id, _)) = inner.editor.open.borrow().clone() {
                    local::change(|l| l.set_label(&id, Some(arg)));
                    inner.refresh_now();
                    inner.editor.refresh_chips();
                }
            }
            "remind" => {
                if let Some((id, _)) = inner.editor.open.borrow().clone() {
                    let at = now_secs() + arg.parse::<i64>().unwrap_or(3600);
                    local::change(|l| l.set_reminder(&id, Some(at)));
                    inner.refresh_now();
                    inner.editor.refresh_chips();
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

    /// A card shows up to three lines of the words after the title.
    #[test]
    fn a_card_previews_the_words_after_the_title() {
        let n = note("Plan", "# Plan\n\nFirst **line**.\n- [ ] second\n\n> third");
        assert_eq!(card_preview(&n), "First line. second third");
        assert_eq!(preview_of(&n), "First line.");
        assert_eq!(card_preview(&note("Only a title", "")), "");
    }

    /// An empty note has nothing to copy or send; with words, Copy works and
    /// Send needs the phone, and says why while it is away, in words on the
    /// page. (Needs a display.)
    #[test]
    fn copy_and_send_need_words_and_send_needs_the_phone() {
        crate::test_display::run(|| {
            let resources = crate::load_resources().expect("the bundled resources");
            gtk::gio::resources_register(&resources);
            let app = adw::Application::builder()
                .application_id("derx06.desklink.com.test")
                .build();
            let window = DesklinkWindow::new(&app);
            let page = Page::new(&window);
            let editor = &page.inner.editor;
            let away = super::super::debug_fake_device("unreachable", "Pixel 9");
            let here = super::super::debug_fake_device("paired", "Pixel 9");
            page.set_phone(Some(&here));
            editor.load(None);
            assert!(!editor.copy.is_sensitive() && !editor.send.is_sensitive());
            editor.body.buffer().set_text("Chapters 4 to 7");
            editor.sync_share();
            assert!(editor.copy.is_sensitive() && editor.send.is_sensitive());
            assert!(!editor.away.is_visible());
            page.set_phone(Some(&away));
            assert!(editor.copy.is_sensitive() && !editor.send.is_sensitive());
            assert!(editor.away.is_visible());
            assert_eq!(
                editor.away.label(),
                "Pixel 9 is offline. Send to phone works again once it is back."
            );
            editor.body.buffer().set_text("  \n");
            editor.sync_share();
            assert!(!editor.copy.is_sensitive());
        });
    }

    /// Copy and Send to phone give the title, a blank line and the words.
    #[test]
    fn a_note_as_text_is_its_title_then_its_words() {
        assert_eq!(
            ed::note_text("Quiz prep", "Chapters 4 to 7."),
            "Quiz prep\n\nChapters 4 to 7."
        );
        assert_eq!(ed::note_text("  Quiz prep ", "\n"), "Quiz prep");
        assert_eq!(ed::note_text("", "Just words\n"), "Just words");
        assert_eq!(ed::note_text("", ""), "");
    }

    #[test]
    fn views_have_keys_titles_and_empty_words() {
        assert_eq!(View::Tag("work".into()).title(), "#work");
        assert_eq!(View::Tag("work".into()).key(), "tag:work");
        assert_eq!(View::Saved("a #b".into()).key(), "saved:a #b");
        assert!(View::Tasks.is_items() && !View::All.is_items());
        assert_eq!(View::Pinned.empty().0, "Nothing pinned");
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
        {
            let stack = stack.downgrade();
            notes.set_tabs(
                Rc::new(move |tab| {
                    if let Some(stack) = stack.upgrade() {
                        stack.set_visible_child_name(tab);
                    }
                }),
                false,
            );
        }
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
        header.pack_end(&notes.add);
        {
            let add = notes.add.clone();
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
            while let Some(child) = self.snippets.first_child() {
                self.snippets.remove(&child);
            }
            self.snippets.append(&super::clipboard::snippets_section());
        }
    }
}
