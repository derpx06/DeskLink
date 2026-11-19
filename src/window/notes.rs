//! The Notes page (F6): the user's notes, here and on the phone. A list
//! (search, pinned first) beside an editor that saves as you type, with
//! markdown-lite shown as you write it: headings, bold, italic, code, lists
//! and checkboxes.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::glib;

use super::ui_kit::{self, ButtonKind};
use super::{clipboard, text, toast_from, DesklinkWindow};
use crate::device_links::daemon::DaemonCommand;
use crate::device_links::device::DeviceView;
use crate::device_links::notes::{self, Note};

/// Saved this long after the last keystroke.
const SAVE_AFTER: Duration = Duration::from_millis(800);

#[derive(Debug)]
pub(super) struct Page {
    pub(super) root: gtk::Widget,
    /// The list and the note, or (no notes at all) one empty state.
    shell: gtk::Stack,
    split: adw::NavigationSplitView,
    list: gtk::ListBox,
    search: gtk::SearchEntry,
    editor: Rc<Editor>,
    /// "Remove duplicate copies", shown while conflicted copies exist.
    tidy: gtk::Button,
    /// "New note": the page's one filled action. The window puts it in the
    /// header bar (the solo view in its own).
    pub(super) add: gtk::Button,
    /// The notes generation the list shows.
    shown: Cell<u64>,
}

#[derive(Debug)]
struct Editor {
    title: gtk::Entry,
    body: gtk::TextView,
    pin: gtk::ToggleButton,
    delete: gtk::Button,
    copy: gtk::Button,
    /// "Send to phone": only with a phone to send to ([`Page::set_phone`]).
    send: gtk::Button,
    /// Why Send to phone is off while the phone is away, as words.
    away: gtk::Label,
    /// The phone can be reached.
    phone_ready: Cell<bool>,
    /// "Saving…", "Saved": where the autosave stands.
    saved: gtk::Label,
    stack: gtk::Stack,
    /// The note open, and the `modified` it had when loaded or saved.
    open: RefCell<Option<(String, i64)>>,
    /// Typed and not saved yet.
    pending: RefCell<Option<glib::SourceId>>,
    /// Setting the text from a note, not the user typing.
    loading: Cell<bool>,
    /// The person changed something since the note was loaded or last saved. A
    /// save of an untouched editor must not run: it would adopt the stored version
    /// (a phone's edit that landed) as the editor's own without showing it.
    dirty: Cell<bool>,
}

/// A note as one text: the title, a blank line, the words (either may be
/// missing).
fn note_text(title: &str, body: &str) -> String {
    let (title, body) = (title.trim(), body.trim());
    match (title.is_empty(), body.is_empty()) {
        (false, false) => format!("{title}\n\n{body}"),
        (false, true) => title.to_string(),
        _ => body.to_string(),
    }
}

/// What the status line says about a note just opened: "Saved · 5 min ago".
fn saved_words(modified: i64) -> String {
    let when = modified_words(modified);
    if when.is_empty() {
        "Saved".to_string()
    } else {
        format!("Saved · {when}")
    }
}

impl Editor {
    fn load(&self, note: Option<&Note>) {
        self.cancel_save();
        self.dirty.set(false);
        self.saved.set_label("");
        self.loading.set(true);
        match note {
            Some(note) => {
                self.saved.set_label(&saved_words(note.modified));
                self.title.set_text(&note.title);
                self.body.buffer().set_text(&note.body);
                self.pin.set_active(note.pinned);
                self.open.replace(Some((note.id.clone(), note.modified)));
                self.stack.set_visible_child_name("editor");
            }
            None => {
                self.open.replace(None);
                self.stack.set_visible_child_name("none");
            }
        }
        style(&self.body.buffer());
        self.loading.set(false);
        self.sync_share();
    }

    /// The note as text to copy or send: its title, a blank line, its words.
    fn words(&self) -> String {
        let buffer = self.body.buffer();
        note_text(
            &self.title.text(),
            &buffer.text(&buffer.start_iter(), &buffer.end_iter(), false),
        )
    }

    /// Copy and Send to phone are for a note with words; Send also needs the
    /// phone.
    fn sync_share(&self) {
        let empty = self.words().is_empty();
        self.copy.set_sensitive(!empty);
        self.send.set_sensitive(!empty && self.phone_ready.get());
    }

    fn cancel_save(&self) {
        if let Some(source) = self.pending.borrow_mut().take() {
            source.remove();
        }
    }

    /// Saves now what is typed.
    fn save(&self) {
        self.cancel_save();
        if !self.dirty.get() {
            return;
        }
        let Some((id, loaded)) = self.open.borrow().clone() else {
            return;
        };
        let buffer = self.body.buffer();
        let body = buffer
            .text(&buffer.start_iter(), &buffer.end_iter(), false)
            .to_string();
        let title = self.title.text().to_string();
        let pinned = self.pin.is_active();
        match notes::edit_note_from(&id, Some(loaded), |note| {
            note.title = title;
            note.body = body;
            note.pinned = pinned;
        }) {
            // The version this save left, read in the same step as the save: one
            // read afterwards could be a phone's edit that landed in between.
            Ok(Some(modified)) => {
                self.dirty.set(false);
                self.open.replace(Some((id, modified)));
                self.saved.set_label("Saved");
            }
            // Nothing to save (the text is what is stored): the version stays as loaded.
            Ok(None) => {
                self.dirty.set(false);
                self.saved.set_label("Saved");
            }
            Err(error) => {
                // The text stays in the editor; nothing is thrown away.
                self.saved.set_label("Not saved");
                toast_from(&self.body, &error);
            }
        }
    }

    fn schedule_save(self: &Rc<Self>) {
        if self.loading.get() {
            return;
        }
        self.cancel_save();
        self.dirty.set(true);
        self.sync_share();
        self.saved.set_label("Saving…");
        let editor = Rc::downgrade(self);
        let source = glib::timeout_add_local_once(SAVE_AFTER, move || {
            if let Some(editor) = editor.upgrade() {
                editor.pending.replace(None);
                editor.save();
            }
        });
        self.pending.replace(Some(source));
    }
}

/// Markdown-lite, shown in place: the marks stay, the text takes the look.
fn style(buffer: &gtk::TextBuffer) {
    let table = buffer.tag_table();
    let tag = |name: &str, build: &dyn Fn(&gtk::TextTag)| {
        table.lookup(name).unwrap_or_else(|| {
            let tag = gtk::TextTag::new(Some(name));
            build(&tag);
            table.add(&tag);
            tag
        })
    };
    let h1 = tag("h1", &|tag| {
        tag.set_scale(1.6);
        tag.set_weight(700);
    });
    let h2 = tag("h2", &|tag| {
        tag.set_scale(1.3);
        tag.set_weight(700);
    });
    let bold = tag("bold", &|tag| tag.set_weight(700));
    let italic = tag("italic", &|tag| tag.set_style(gtk::pango::Style::Italic));
    let code = tag("code", &|tag| tag.set_family(Some("monospace")));
    let mark = tag("mark", &|tag| {
        tag.set_foreground_rgba(Some(&gtk::gdk::RGBA::new(0.5, 0.5, 0.5, 1.0)))
    });
    let done = tag("done", &|tag| tag.set_strikethrough(true));
    buffer.remove_all_tags(&buffer.start_iter(), &buffer.end_iter());
    let text = buffer
        .text(&buffer.start_iter(), &buffer.end_iter(), false)
        .to_string();
    for (number, content) in text.split('\n').enumerate() {
        let at = |byte: usize| buffer.iter_at_line_index(number as i32, byte as i32);
        for (span, tag) in spans(content) {
            let tag = match tag {
                Span::H1 => &h1,
                Span::H2 => &h2,
                Span::Bold => &bold,
                Span::Italic => &italic,
                Span::Code => &code,
                Span::Mark => &mark,
                Span::Done => &done,
            };
            if let (Some(start), Some(end)) = (at(span.0), at(span.1.min(content.len()))) {
                buffer.apply_tag(tag, &start, &end);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Span {
    H1,
    H2,
    Bold,
    Italic,
    Code,
    /// A list or checkbox mark, dimmed.
    Mark,
    /// A checked item's text.
    Done,
}

/// The styled byte ranges of one line.
fn spans(line: &str) -> Vec<((usize, usize), Span)> {
    let mut found = Vec::new();
    if line.starts_with("## ") {
        return vec![((0, line.len()), Span::H2)];
    }
    if line.starts_with("# ") {
        return vec![((0, line.len()), Span::H1)];
    }
    let indent = line.len() - line.trim_start().len();
    let trimmed = &line[indent..];
    for (mark, checked) in [("- [x] ", true), ("- [X] ", true), ("- [ ] ", false)] {
        if trimmed.starts_with(mark) {
            found.push(((indent, indent + mark.len()), Span::Mark));
            if checked {
                found.push(((indent + mark.len(), line.len()), Span::Done));
            }
            return found;
        }
    }
    let number = trimmed.chars().take_while(char::is_ascii_digit).count();
    if trimmed.starts_with("- ") || trimmed.starts_with("* ") {
        found.push(((indent, indent + 2), Span::Mark));
    } else if number > 0 && trimmed[number..].starts_with(". ") {
        found.push(((indent, indent + number + 2), Span::Mark));
    }
    // Inline: `code`, **bold**, *italic*, in that order of precedence.
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let rest = &line[i..];
        let (open, kind) = if rest.starts_with('`') {
            ("`", Span::Code)
        } else if rest.starts_with("**") {
            ("**", Span::Bold)
        } else if rest.starts_with('*') && i >= found.last().map_or(0, |((_, end), _)| *end) {
            ("*", Span::Italic)
        } else {
            i += rest.chars().next().map_or(1, char::len_utf8);
            continue;
        };
        let inner = i + open.len();
        match line[inner..].find(open) {
            Some(length) if length > 0 => {
                let end = inner + length + open.len();
                found.push(((i, end), kind));
                i = end;
            }
            _ => i += open.len(),
        }
    }
    found
}

/// A line of a note as plain words for the list: its list, task and heading
/// marks and its bold, italic and code marks left out.
pub(in crate::window) fn plain_words(line: &str) -> String {
    line.trim_start_matches(['#', '>', ' ', '-', '*'])
        .trim_start_matches("[ ] ")
        .trim_start_matches("[x] ")
        .replace("**", "")
        .replace(['*', '`'], "")
}

/// A note's first line other than its title, as plain words ("" when it has none).
pub(in crate::window) fn preview_of(note: &Note) -> String {
    note.body
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .find(|line| line.trim_start_matches(['#', ' ']) != note.label())
        .map(plain_words)
        .unwrap_or_default()
}

fn note_row(note: &Note) -> gtk::ListBoxRow {
    let words = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(2)
        .hexpand(true)
        .build();
    // The title, then the pin and the time (tabular) at the end.
    let line = gtk::Box::builder().spacing(8).build();
    // The time goes under the title when the text is large (`apply_layout`).
    line.set_widget_name("note-line");
    let title = super::ellipsized(&note.label(), &["heading"]);
    title.set_xalign(0.0);
    title.set_hexpand(true);
    line.append(&title);
    if note.pinned {
        line.append(
            &gtk::Image::builder()
                .icon_name("desklink-keep-filled-symbolic")
                .pixel_size(14)
                .valign(gtk::Align::Center)
                .tooltip_text("Pinned")
                .css_classes(["dl-glyph"])
                .build(),
        );
    }
    line.append(
        &gtk::Label::builder()
            .label(modified_words(note.modified))
            .xalign(0.0)
            .valign(gtk::Align::Center)
            .css_classes(["dl-secondary", "dl-when"])
            .build(),
    );
    words.append(&line);
    let preview = preview_of(note);
    if !preview.is_empty() {
        let detail = super::ellipsized(&preview, &["dl-secondary"]);
        detail.set_xalign(0.0);
        words.append(&detail);
    }
    let row = gtk::ListBoxRow::builder().child(&words).build();
    row.set_widget_name(&note.id);
    row.update_property(&[gtk::accessible::Property::Label(&note.label())]);
    row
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
    let dialog = adw::AlertDialog::new(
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

pub(in crate::window) fn modified_words(modified: i64) -> String {
    let now = glib::DateTime::now_local().ok();
    glib::DateTime::from_unix_local(modified / 1000)
        .ok()
        .zip(now.as_ref())
        .map(|(when, now)| super::history::time_label(now, &when))
        .unwrap_or_default()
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
        add.set_tooltip_text(Some("New note"));
        let top = gtk::Box::builder()
            .spacing(6)
            .margin_start(12)
            .margin_end(12)
            .margin_top(10)
            .margin_bottom(8)
            .build();
        top.append(&search);
        let list = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::Single)
            .css_classes(["dl-note-list"])
            .build();
        list.update_property(&[gtk::accessible::Property::Label("Notes")]);
        // A search with no hits says so (no notes at all is the whole page's
        // empty state, `blank`).
        let none = clipboard::empty_state(
            "desklink-search-symbolic",
            "No matching notes",
            "Try other words.",
        );
        list.set_placeholder(Some(&none.root));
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
        list.set_vexpand(true);
        let sidebar_box = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .css_classes(["dl-note-list-pane"])
            .build();
        sidebar_box.append(&top);
        let tidy = ui_kit::button(ButtonKind::Text, "Remove duplicate copies", None);
        tidy.set_tooltip_text(Some(
            "Deletes conflicted copies that say exactly what another note says",
        ));
        tidy.set_margin_start(12);
        tidy.set_margin_end(12);
        tidy.set_margin_bottom(6);
        tidy.set_visible(false);
        tidy.connect_clicked(confirm_remove_duplicates);
        sidebar_box.append(&tidy);
        sidebar_box.append(
            &gtk::ScrolledWindow::builder()
                .hscrollbar_policy(gtk::PolicyType::Never)
                .vexpand(true)
                .child(&list)
                .build(),
        );

        let title = gtk::Entry::builder()
            .placeholder_text("Title")
            .hexpand(true)
            .css_classes(["flat", "note-title"])
            .build();
        title.update_property(&[gtk::accessible::Property::Label("Note title")]);
        let pin = gtk::ToggleButton::builder()
            .icon_name("desklink-keep-symbolic")
            .tooltip_text("Pin to the top")
            .valign(gtk::Align::Center)
            .css_classes(["dl-icon-btn"])
            .build();
        pin.update_property(&[gtk::accessible::Property::Label("Pin to the top")]);
        let copy = ui_kit::icon_button("desklink-content-copy-symbolic", "Copy note");
        copy.set_valign(gtk::Align::Center);
        let send = ui_kit::button(
            ButtonKind::Text,
            "Send to phone",
            Some("desklink-upload-symbolic"),
        );
        send.set_valign(gtk::Align::Center);
        send.set_visible(false);
        super::transfers::mark_compact(&send);
        send.set_tooltip_text(Some("Send to phone"));
        let delete = ui_kit::icon_button("desklink-delete-symbolic", "Delete note");
        delete.set_valign(gtk::Align::Center);
        // Back to the list, when only one of them fits.
        let back = ui_kit::icon_button("desklink-arrow-back-symbolic", "All notes");
        back.set_valign(gtk::Align::Center);
        let saved = gtk::Label::builder()
            .css_classes(["dl-saved"])
            .valign(gtk::Align::Center)
            .hexpand(true)
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .accessible_role(gtk::AccessibleRole::Status)
            .build();
        // The status and the note's actions on one line, then the title and
        // the words: the note first. Two lines (the status over the actions)
        // when the page is compact (`responsive`).
        let left = gtk::Box::builder().spacing(4).hexpand(true).build();
        left.append(&back);
        left.append(&saved);
        let actions = gtk::Box::builder()
            .spacing(4)
            .halign(gtk::Align::End)
            .build();
        actions.append(&send);
        actions.append(&pin);
        actions.append(&copy);
        actions.append(&delete);
        let head = gtk::Box::builder().spacing(4).build();
        head.set_widget_name("responsive");
        head.append(&left);
        head.append(&actions);
        let body = gtk::TextView::builder()
            .wrap_mode(gtk::WrapMode::WordChar)
            .top_margin(8)
            .bottom_margin(24)
            .left_margin(0)
            .right_margin(4)
            .vexpand(true)
            .css_classes(["note-body"])
            .build();
        body.update_property(&[gtk::accessible::Property::Label("Note")]);
        let editing = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .margin_start(24)
            .margin_end(24)
            .margin_top(8)
            .build();
        let away = gtk::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .visible(false)
            .css_classes(["dl-secondary"])
            .build();
        editing.append(&head);
        editing.append(&away);
        editing.append(&title);
        editing.append(
            &gtk::ScrolledWindow::builder()
                .hscrollbar_policy(gtk::PolicyType::Never)
                .vexpand(true)
                .child(&body)
                .build(),
        );
        let hint = text(
            "Synced with your phone and kept here, encrypted, even if you unpair it.",
            &["dl-caption"],
        );
        hint.set_wrap(true);
        hint.set_margin_bottom(8);
        editing.append(&hint);
        let empty = clipboard::empty_state(
            "desklink-edit-note-symbolic",
            "No note selected",
            "Pick a note on the left, or use New note.",
        );
        let stack = gtk::Stack::new();
        stack.add_named(&editing, Some("editor"));
        stack.add_named(&empty.root, Some("none"));
        stack.set_visible_child_name("none");

        let split = adw::NavigationSplitView::builder()
            .sidebar(&adw::NavigationPage::new(&sidebar_box, "Notes"))
            .content(&adw::NavigationPage::new(&stack, "Note"))
            .min_sidebar_width(220.0)
            .max_sidebar_width(320.0)
            .build();
        split.set_widget_name("notes-split");
        split
            .bind_property("collapsed", &back, "visible")
            .sync_create()
            .build();
        {
            let split = split.downgrade();
            back.connect_clicked(move |_| {
                if let Some(split) = split.upgrade() {
                    split.set_show_content(false);
                }
            });
        }

        let editor = Rc::new(Editor {
            title,
            body,
            pin,
            delete,
            copy,
            send,
            away,
            phone_ready: Cell::new(false),
            saved,
            stack,
            open: RefCell::new(None),
            pending: RefCell::new(None),
            loading: Cell::new(false),
            dirty: Cell::new(false),
        });
        {
            let weak = Rc::downgrade(&editor);
            editor.title.connect_changed(move |_| {
                if let Some(editor) = weak.upgrade() {
                    editor.schedule_save();
                }
            });
            let weak = Rc::downgrade(&editor);
            editor.body.buffer().connect_changed(move |buffer| {
                if let Some(editor) = weak.upgrade() {
                    if !editor.loading.get() {
                        style(buffer);
                    }
                    editor.schedule_save();
                }
            });
            let weak = Rc::downgrade(&editor);
            editor.pin.connect_toggled(move |_| {
                if let Some(editor) = weak.upgrade() {
                    if !editor.loading.get() {
                        editor.dirty.set(true);
                        editor.save();
                    }
                }
            });
            let (weak, split_weak) = (Rc::downgrade(&editor), split.downgrade());
            editor.delete.connect_clicked(move |button| {
                let Some(editor) = weak.upgrade() else {
                    return;
                };
                if let Some((id, _)) = editor.open.borrow().clone() {
                    editor.cancel_save();
                    let _ = notes::edit_note(&id, |note| note.deleted = true);
                    toast_from(button, "Note deleted");
                }
                editor.load(None);
                if let Some(split) = split_weak.upgrade() {
                    split.set_show_content(false);
                }
            });
        }
        {
            let weak = Rc::downgrade(&editor);
            editor.copy.connect_clicked(move |button| {
                if let Some(editor) = weak.upgrade() {
                    button.clipboard().set_text(&editor.words());
                    toast_from(button, "Note copied");
                }
            });
            let weak = Rc::downgrade(&editor);
            editor.send.connect_clicked(move |button| {
                let Some(editor) = weak.upgrade() else {
                    return;
                };
                let Some(window) = button.root().and_downcast::<DesklinkWindow>() else {
                    return;
                };
                let words = editor.words();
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
        }
        let terms = Rc::new(RefCell::new(String::new()));
        {
            let filter_terms = Rc::clone(&terms);
            list.set_filter_func(move |row| {
                let terms = filter_terms.borrow();
                if terms.is_empty() {
                    return true;
                }
                notes::note(row.widget_name().as_str()).is_some_and(|note| {
                    let haystack = format!("{} {}", note.title, note.body).to_lowercase();
                    terms.split_whitespace().all(|term| haystack.contains(term))
                })
            });
            let (list, terms) = (list.clone(), Rc::clone(&terms));
            search.connect_search_changed(move |entry| {
                terms.replace(entry.text().trim().to_lowercase());
                list.invalidate_filter();
            });
        }
        {
            let (editor, split) = (Rc::clone(&editor), split.clone());
            list.connect_row_activated(move |_, row| {
                editor.save();
                editor.load(notes::note(row.widget_name().as_str()).as_ref());
                split.set_show_content(true);
            });
        }
        let shell = gtk::Stack::new();
        shell.add_named(&split, Some("notes"));
        shell.add_named(&blank.root, Some("blank"));
        let page = Self {
            root: shell.clone().upcast(),
            shell,
            split,
            list,
            search,
            editor,
            tidy,
            add: add.clone(),
            shown: Cell::new(u64::MAX),
        };
        for button in [add, first] {
            let win = win.downgrade();
            button.connect_clicked(move |_| {
                if let Some(win) = win.upgrade() {
                    win.new_note();
                }
            });
        }
        page
    }

    /// With a phone to show the page for: "Send to phone" is there, and
    /// works while the phone can be reached. (`None`: the solo view.)
    pub(super) fn set_phone(&self, device: Option<&DeviceView>) {
        let (send, away) = (&self.editor.send, &self.editor.away);
        send.set_visible(device.is_some());
        let reason = device.and_then(super::unavailable_reason);
        self.editor
            .phone_ready
            .set(device.is_some() && reason.is_none());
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
        self.editor.sync_share();
    }

    /// Saves what is typed but not yet saved (the window is closing).
    pub(super) fn flush(&self) {
        if self.editor.pending.borrow().is_some() {
            self.editor.save();
        }
    }

    /// Redraws the list when the notes changed (here, or from the phone),
    /// and the open note when the phone changed it and nothing is typed.
    pub(super) fn update(&self) {
        let generation = notes::generation();
        if self.shown.replace(generation) == generation {
            return;
        }
        let (removable, kept) = notes::duplicate_copies_preview();
        self.tidy.set_visible(removable + kept > 0);
        self.shell
            .set_visible_child_name(if notes::notes().is_empty() {
                "blank"
            } else {
                "notes"
            });
        let open = self.editor.open.borrow().clone();
        // Rows only: `first_child` can be the list's placeholder, and removing
        // that is how the empty pane lost its "No Notes Yet" prompt.
        while let Some(row) = self.list.row_at_index(0) {
            self.list.remove(&row);
        }
        for note in notes::notes() {
            let row = note_row(&note);
            self.list.append(&row);
            if open.as_ref().is_some_and(|(id, _)| *id == note.id) {
                self.list.select_row(Some(&row));
            }
        }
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

    /// Opens the note `id`, as if its row were chosen ("Find anything").
    pub(super) fn open_id(&self, id: &str) {
        self.update();
        self.search.set_text("");
        let mut index = 0;
        while let Some(row) = self.list.row_at_index(index) {
            if row.widget_name() == id {
                self.list.select_row(Some(&row));
                row.emit_activate();
                return;
            }
            index += 1;
        }
    }

    /// Opens the `index`th note listed (debug e2e).
    #[cfg(debug_assertions)]
    pub(super) fn open_nth(&self, index: i32) {
        if let Some(row) = self.list.row_at_index(index) {
            row.emit_activate();
        }
    }

    /// Starts a new note and opens it, the title ready to type.
    pub(super) fn new_note(&self) {
        self.editor.save();
        self.search.set_text("");
        let Some(id) = notes::new_note("") else {
            toast_from(&self.list, "Too many notes (2000 at most)");
            return;
        };
        self.update();
        self.editor.load(notes::note(&id).as_ref());
        self.split.set_show_content(true);
        self.editor.title.grab_focus();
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
            let editor = &page.editor;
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
            note_text("Quiz prep", "Chapters 4 to 7."),
            "Quiz prep\n\nChapters 4 to 7."
        );
        assert_eq!(note_text("  Quiz prep ", "\n"), "Quiz prep");
        assert_eq!(note_text("", "Just words\n"), "Just words");
        assert_eq!(note_text("", ""), "");
    }

    #[test]
    fn markdown_lite_marks_headings_lists_and_inline_styles() {
        assert_eq!(spans("# Title"), vec![((0, 7), Span::H1)]);
        assert_eq!(spans("## Sub"), vec![((0, 6), Span::H2)]);
        assert_eq!(spans("#nope"), vec![]);
        assert_eq!(
            spans("- [x] done"),
            vec![((0, 6), Span::Mark), ((6, 10), Span::Done)]
        );
        assert_eq!(spans("  - [ ] todo"), vec![((2, 8), Span::Mark)]);
        assert_eq!(spans("12. item"), vec![((0, 4), Span::Mark)]);
        assert_eq!(
            spans("- a **b** and *c* `d*e`"),
            vec![
                ((0, 2), Span::Mark),
                ((4, 9), Span::Bold),
                ((14, 17), Span::Italic),
                ((18, 23), Span::Code)
            ]
        );
        assert_eq!(spans("2 * 3 = 6"), vec![], "a lone star is not italic");
        assert_eq!(spans("é **ü**"), vec![((3, 9), Span::Bold)]);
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
