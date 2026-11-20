//! The note editor of the Notes page: a title, a formatting toolbar, a
//! Markdown source view styled as you type (never executing or fetching
//! anything: it only styles text), a floating selection toolbar, find and
//! replace, a rendered preview and the outline and links panel. A note is
//! plain text: what is saved and synced is what is typed.
//!
//! Sibling edges: `notes` (the page that owns it), `notes_md` (the logic),
//! `notes_local` (colour and reminder, this computer only).

use std::cell::{Cell, RefCell};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use super::notes_local as local;
use super::notes_reminder as reminder;
use super::notes_md::{self as md, Block, Edit, LineKind, Style};
use super::toast_from;
use super::ui_kit::{self, ButtonKind};
use crate::device_links::notes::{self, Note};

/// Saved this long after the last keystroke.
const SAVE_AFTER: Duration = Duration::from_millis(800);
/// Styling gets this long per slice, so typing stays under a frame.
const SLICE: Duration = Duration::from_millis(6);
const TEXT_WIDTH: i32 = 720;

type EventHandler = Rc<dyn Fn(Event)>;
type Action = Box<dyn Fn(&Rc<Editor>)>;
type When = fn(&glib::DateTime) -> Option<glib::DateTime>;

/// What the editor tells the page.
#[derive(Debug, Clone)]
pub(super) enum Event {
    /// A `[[title]]` was followed.
    OpenTitle(String),
    /// A label, reminder or pin changed: the list should redraw.
    Changed,
}

pub(super) struct Editor {
    /// The whole pane (head, title, toolbar, text).
    pub(super) root: gtk::Box,
    pub(super) title: gtk::Entry,
    pub(super) body: gtk::TextView,
    preview: gtk::TextView,
    view: gtk::Stack,
    pub(super) pin: gtk::ToggleButton,
    pub(super) delete: gtk::Button,
    pub(super) copy: gtk::Button,
    /// "Saving…", "Saved": where the autosave stands.
    pub(super) saved: gtk::Label,
    pub(super) stack: gtk::Stack,
    pub(super) back: gtk::Button,
    meta: gtk::Label,
    chips: gtk::Box,
    toolbar_box: gtk::Widget,
    preview_toggle: gtk::ToggleButton,
    pub(super) outline_toggle: gtk::ToggleButton,
    reminder_button: gtk::Button,
    colour_buttons: Vec<(String, gtk::ToggleButton)>,
    more: gtk::MenuButton,
    float: gtk::Box,
    complete: gtk::ListBox,
    complete_box: gtk::Box,
    find: Find,
    side: gtk::Revealer,
    outline: gtk::Box,
    links: gtk::Box,
    look: RefCell<Look>,
    /// The note open, and the `modified` it had when loaded or saved.
    pub(super) open: RefCell<Option<(String, i64)>>,
    /// Typed and not saved yet.
    pub(super) pending: RefCell<Option<glib::SourceId>>,
    /// Setting the text from a note, not the user typing.
    pub(super) loading: Cell<bool>,
    /// The person changed something since the note was loaded or last saved. A
    /// save of an untouched editor must not run: it would adopt the stored
    /// version (a phone's edit that landed) as the editor's own unseen.
    pub(super) dirty: Cell<bool>,
    events: RefCell<Option<EventHandler>>,
    // Styling.
    sigs: RefCell<Vec<u64>>,
    snapshot: RefCell<Option<(String, Vec<LineKind>)>>,
    work: Cell<Option<(usize, usize)>>,
    styling: RefCell<Option<glib::SourceId>>,
    refresh: RefCell<Option<glib::SourceId>>,
    float_timer: RefCell<Option<glib::SourceId>>,
    dragging: Cell<bool>,
    float_dismissed: Cell<bool>,
    force_float: Cell<bool>,
    plain: Cell<bool>,
}

#[derive(Debug)]
struct Find {
    bar: gtk::Revealer,
    entry: gtk::SearchEntry,
    replace: gtk::Entry,
    case: gtk::ToggleButton,
    count: gtk::Label,
    matches: RefCell<Vec<(usize, usize)>>,
    at: Cell<usize>,
}

/// The colours the text styling reads from the stylesheet (so they follow
/// dark, light and high contrast).
#[derive(Debug, Clone, Copy)]
struct Look {
    dim: gdk::RGBA,
    accent: gdk::RGBA,
    hl_bg: gdk::RGBA,
    hl_fg: gdk::RGBA,
    code_bg: gdk::RGBA,
    quote_bg: gdk::RGBA,
    find_bg: gdk::RGBA,
}

impl Default for Look {
    fn default() -> Self {
        let none = gdk::RGBA::new(0.0, 0.0, 0.0, 0.0);
        Self {
            dim: none,
            accent: none,
            hl_bg: none,
            hl_fg: none,
            code_bg: none,
            quote_bg: none,
            find_bg: none,
        }
    }
}

/// A note as one text: the title, a blank line, the words (either may be
/// missing).
pub(super) fn note_text(title: &str, body: &str) -> String {
    let (title, body) = (title.trim(), body.trim());
    match (title.is_empty(), body.is_empty()) {
        (false, false) => format!("{title}\n\n{body}"),
        (false, true) => title.to_string(),
        _ => body.to_string(),
    }
}

/// What the status line says about a note just opened: "Saved · 5 min ago".
fn saved_words(modified: i64) -> String {
    let when = super::notes::modified_words(modified);
    if when.is_empty() {
        "Saved".to_string()
    } else {
        format!("Saved · {when}")
    }
}

fn wire(button: &gtk::Button, editor: &Rc<Editor>, act: impl Fn(&Rc<Editor>) + 'static) {
    let weak = Rc::downgrade(editor);
    button.connect_clicked(move |_| {
        if let Some(editor) = weak.upgrade() {
            act(&editor);
        }
    });
}

/// A toolbar button: `markup` drawn, `name` read out and shown on hover.
fn tool(markup: &str, name: &str) -> gtk::Button {
    let label = gtk::Label::new(None);
    label.set_markup(markup);
    let button = gtk::Button::builder()
        .child(&label)
        .tooltip_text(name)
        .focus_on_click(false)
        .css_classes(["dl-fmt"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(name)]);
    button
}

fn probe(class: &str) -> gtk::Label {
    gtk::Label::builder()
        .css_classes(["dl-md-probe", class])
        .can_target(false)
        .can_focus(false)
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build()
}

fn popover_item(label: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .label(label)
        .css_classes(["flat", "dl-menu-item"])
        .build();
    if let Some(child) = button.child().and_downcast::<gtk::Label>() {
        child.set_xalign(0.0);
    }
    button
}

fn hash_of(line: &str, kind: LineKind) -> u64 {
    let mut hasher = DefaultHasher::new();
    line.hash(&mut hasher);
    format!("{kind:?}").hash(&mut hasher);
    hasher.finish()
}

fn centre_margin(scroller: &gtk::ScrolledWindow, view: &gtk::TextView) {
    let last = Cell::new(-1);
    let view = view.downgrade();
    scroller.add_tick_callback(move |scroller, _| {
        let width = scroller.width();
        if width != last.get() {
            last.set(width);
            if let Some(view) = view.upgrade() {
                // The same left edge as the title above (a clamp of the text
                // width with 20 px beside it).
                let side = ((width - TEXT_WIDTH) / 2).max(20);
                view.set_left_margin(side);
                view.set_right_margin(side);
            }
        }
        glib::ControlFlow::Continue
    });
}

impl Editor {
    pub(super) fn new() -> Rc<Self> {
        let title = gtk::Entry::builder()
            .placeholder_text("Title")
            .hexpand(true)
            .css_classes(["flat", "note-title"])
            .build();
        title.update_property(&[gtk::accessible::Property::Label("Note title")]);
        let pin = gtk::ToggleButton::builder()
            .icon_name("desklink-keep-symbolic")
            .tooltip_text("Pin to the top (Ctrl+Shift+P)")
            .valign(gtk::Align::Center)
            .css_classes(["dl-icon-btn"])
            .build();
        pin.update_property(&[gtk::accessible::Property::Label("Pin to the top")]);
        let copy = popover_item("Copy note");
        let delete = popover_item("Delete note");
        delete.add_css_class("destructive-action");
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

        let preview_toggle = gtk::ToggleButton::builder()
            .label("Preview")
            .tooltip_text("Show the note formatted (Ctrl+Alt+P)")
            .valign(gtk::Align::Center)
            .css_classes(["dl-btn", "dl-btn-text", "dl-compact"])
            .build();
        let outline_toggle = gtk::ToggleButton::builder()
            .icon_name("desklink-description-symbolic")
            .tooltip_text("Outline and links")
            .valign(gtk::Align::Center)
            .css_classes(["dl-icon-btn"])
            .build();
        outline_toggle.update_property(&[gtk::accessible::Property::Label("Outline and links")]);

        // The reminder popover.
        let reminder_button = gtk::Button::builder()
            .icon_name("desklink-notifications-symbolic")
            .tooltip_text("Reminder")
            .valign(gtk::Align::Center)
            .css_classes(["dl-icon-btn"])
            .build();
        reminder_button.update_property(&[gtk::accessible::Property::Label("Reminder")]);

        // The more menu: colour, export, copy as.
        let more = gtk::MenuButton::builder()
            .icon_name("desklink-more-vert-symbolic")
            .tooltip_text("More")
            .valign(gtk::Align::Center)
            .css_classes(["dl-icon-btn"])
            .build();
        more.update_property(&[gtk::accessible::Property::Label("More actions")]);
        let colour_row = gtk::Box::builder().spacing(6).build();
        let mut colour_buttons = Vec::new();
        for (key, name, tone) in local::LABELS {
            let button = gtk::ToggleButton::builder()
                .tooltip_text(name)
                .focus_on_click(false)
                .css_classes(["dl-swatch", tone])
                .build();
            button.update_property(&[gtk::accessible::Property::Label(&format!("Colour {name}"))]);
            colour_row.append(&button);
            colour_buttons.push((key.to_string(), button));
        }

        let meta = gtk::Label::builder()
            .xalign(0.0)
            .hexpand(true)
            .wrap(true)
            .css_classes(["dl-secondary", "dl-note-meta"])
            .build();
        let chips = gtk::Box::builder().spacing(6).build();

        // The formatting toolbar.
        let toolbar = gtk::Box::builder()
            .spacing(2)
            .css_classes(["dl-md-toolbar"])
            .build();
        toolbar.update_property(&[gtk::accessible::Property::Label("Formatting")]);
        let toolbar_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Automatic)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .propagate_natural_width(true)
            .halign(gtk::Align::Start)
            .child(&toolbar)
            .build();

        let body = gtk::TextView::builder()
            .wrap_mode(gtk::WrapMode::WordChar)
            .top_margin(8)
            .bottom_margin(48)
            .pixels_below_lines(3)
            .vexpand(true)
            .css_classes(["note-body"])
            .build();
        body.update_property(&[gtk::accessible::Property::Label("Note text, Markdown")]);
        let preview = gtk::TextView::builder()
            .wrap_mode(gtk::WrapMode::WordChar)
            .editable(false)
            .cursor_visible(false)
            .top_margin(8)
            .bottom_margin(48)
            .pixels_below_lines(3)
            .vexpand(true)
            .css_classes(["note-body", "note-preview"])
            .build();
        preview.update_property(&[gtk::accessible::Property::Label("Formatted note")]);
        let edit_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&body)
            .build();
        let preview_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&preview)
            .build();
        centre_margin(&edit_scroll, &body);
        centre_margin(&preview_scroll, &preview);
        let view = gtk::Stack::new();
        view.add_named(&edit_scroll, Some("edit"));
        view.add_named(&preview_scroll, Some("preview"));

        // Find and replace.
        let find_entry = gtk::SearchEntry::builder()
            .placeholder_text("Find in note")
            .hexpand(true)
            .build();
        find_entry.update_property(&[gtk::accessible::Property::Label("Find in note")]);
        let replace = gtk::Entry::builder()
            .placeholder_text("Replace with")
            .hexpand(true)
            .build();
        replace.update_property(&[gtk::accessible::Property::Label("Replace with")]);
        let case = gtk::ToggleButton::builder()
            .label("Aa")
            .tooltip_text("Match case")
            .css_classes(["dl-fmt"])
            .build();
        case.update_property(&[gtk::accessible::Property::Label("Match case")]);
        let count = gtk::Label::builder()
            .css_classes(["dl-secondary"])
            .accessible_role(gtk::AccessibleRole::Status)
            .build();
        let find_row = gtk::Box::builder()
            .spacing(6)
            .css_classes(["dl-find-row"])
            .build();
        let prev = tool("&#8593;", "Previous match");
        let next = tool("&#8595;", "Next match");
        let one = popover_item("Replace");
        let all = popover_item("Replace all");
        let close = ui_kit::icon_button("desklink-close-symbolic", "Close find");
        for widget in [
            find_entry.upcast_ref::<gtk::Widget>(),
            replace.upcast_ref(),
            case.upcast_ref(),
            prev.upcast_ref(),
            next.upcast_ref(),
            count.upcast_ref(),
            one.upcast_ref(),
            all.upcast_ref(),
            close.upcast_ref(),
        ] {
            find_row.append(widget);
        }
        // Scrolls rather than widening the page when it is narrow.
        let find_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Automatic)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .child(&find_row)
            .build();
        let find_bar = gtk::Revealer::builder()
            .transition_type(gtk::RevealerTransitionType::SlideDown)
            .child(&find_scroll)
            .build();

        // The floating selection toolbar (an overlay of the text).
        let float = gtk::Box::builder()
            .spacing(2)
            .css_classes(["dl-float-bar"])
            .visible(false)
            .build();
        float.update_property(&[gtk::accessible::Property::Label("Format the selection")]);
        body.add_overlay(&float, 0, 0);
        let complete = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::Single)
            .css_classes(["dl-complete-list"])
            .build();
        complete.update_property(&[gtk::accessible::Property::Label("Notes to link")]);
        let complete_box = gtk::Box::builder()
            .css_classes(["dl-complete"])
            .visible(false)
            .build();
        complete_box.append(&complete);
        body.add_overlay(&complete_box, 0, 0);

        // Outline and backlinks panel.
        let outline = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(2)
            .build();
        let links = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(2)
            .build();
        let side_box = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .width_request(220)
            .css_classes(["dl-note-side"])
            .build();
        side_box.append(&super::text("Outline", &["dl-section"]));
        side_box.append(&outline);
        side_box.append(&super::text("Linked from", &["dl-section"]));
        side_box.append(&links);
        let side = gtk::Revealer::builder()
            .transition_type(gtk::RevealerTransitionType::SlideLeft)
            .child(
                &gtk::ScrolledWindow::builder()
                    .hscrollbar_policy(gtk::PolicyType::Never)
                    .child(&side_box)
                    .build(),
            )
            .build();

        // The probes the styling reads its colours from.
        let probes = gtk::Box::builder().height_request(0).build();
        probes.set_visible(true);
        for class in [
            "dl-md-p-dim",
            "dl-md-p-accent",
            "dl-md-p-hl-bg",
            "dl-md-p-hl-fg",
            "dl-md-p-code-bg",
            "dl-md-p-quote-bg",
            "dl-md-p-find-bg",
        ] {
            probes.append(&probe(class));
        }

        // The head: status on the left, the note's actions on the right.
        let left = gtk::Box::builder().spacing(4).hexpand(true).build();
        left.append(&back);
        left.append(&saved);
        let actions = gtk::Box::builder()
            .spacing(2)
            .halign(gtk::Align::End)
            .build();
        for widget in [
            preview_toggle.upcast_ref::<gtk::Widget>(),
            outline_toggle.upcast_ref(),
            reminder_button.upcast_ref(),
            pin.upcast_ref(),
            more.upcast_ref(),
        ] {
            actions.append(widget);
        }
        let head = gtk::Box::builder()
            .spacing(4)
            .margin_start(20)
            .margin_end(16)
            .margin_top(8)
            .build();
        head.set_widget_name("responsive");
        head.append(&left);
        head.append(&actions);
        let meta_row = gtk::Box::builder().spacing(8).build();
        meta_row.append(&meta);
        let top = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .build();
        top.append(&toolbar_scroll);
        top.append(&find_bar);
        top.append(&meta_row);
        top.append(&chips);
        top.append(&title);
        let clamp = adw::Clamp::builder()
            .maximum_size(TEXT_WIDTH)
            .tightening_threshold(TEXT_WIDTH)
            .margin_start(20)
            .margin_end(20)
            .child(&top)
            .build();

        let column = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .hexpand(true)
            .build();
        column.append(&head);
        column.append(&clamp);
        column.append(&view);
        column.append(&probes);
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        root.append(&column);
        root.append(&side);

        let stack = gtk::Stack::new();

        let editor = Rc::new(Self {
            root,
            title,
            body,
            preview,
            view,
            pin,
            delete,
            copy,
            saved,
            stack,
            back,
            meta,
            chips,
            toolbar_box: toolbar_scroll.upcast(),
            preview_toggle,
            outline_toggle,
            reminder_button,
            colour_buttons,
            more,
            float,
            complete,
            complete_box,
            find: Find {
                bar: find_bar,
                entry: find_entry,
                replace,
                case,
                count,
                matches: RefCell::new(Vec::new()),
                at: Cell::new(0),
            },
            side,
            outline,
            links,
            look: RefCell::new(Look::default()),
            open: RefCell::new(None),
            pending: RefCell::new(None),
            loading: Cell::new(false),
            dirty: Cell::new(false),
            events: RefCell::new(None),
            sigs: RefCell::new(Vec::new()),
            snapshot: RefCell::new(None),
            work: Cell::new(None),
            styling: RefCell::new(None),
            refresh: RefCell::new(None),
            float_timer: RefCell::new(None),
            dragging: Cell::new(false),
            float_dismissed: Cell::new(false),
            force_float: Cell::new(false),
            plain: Cell::new(false),
        });
        editor.build_toolbar(&toolbar);
        editor.build_floating();
        editor.build_menus();
        editor.connect_reminder();
        editor.build_find(&prev, &next, &one, &all, &close);
        editor.connect_text();
        editor.connect_keys();
        editor.connect_look();
        editor
    }

    pub(super) fn set_events(&self, f: EventHandler) {
        self.events.replace(Some(f));
    }

    fn emit(&self, event: Event) {
        let handler = self.events.borrow().clone();
        if let Some(handler) = handler {
            handler(event);
        }
    }

    // ── Colours ────────────────────────────────────────────────────────────

    fn connect_look(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.root.connect_map(move |_| {
            if let Some(editor) = weak.upgrade() {
                editor.read_look();
            }
        });
        let weak = Rc::downgrade(self);
        let manager = adw::StyleManager::default();
        for property in ["dark", "high-contrast", "accent-color"] {
            let weak = weak.clone();
            manager.connect_notify_local(Some(property), move |_, _| {
                if let Some(editor) = weak.upgrade() {
                    // The stylesheet swaps in this turn; read after it.
                    glib::idle_add_local_once(move || editor.read_look());
                }
            });
        }
    }

    fn read_look(&self) {
        let find = |class: &str| -> gdk::RGBA {
            let mut found = None;
            if let Some(column) = self.root.first_child() {
                if let Some(probes) = column.last_child() {
                    let mut probe = probes.first_child();
                    while let Some(widget) = probe {
                        if widget.has_css_class(class) {
                            found = Some(widget.color());
                            break;
                        }
                        probe = widget.next_sibling();
                    }
                }
            }
            found.unwrap_or_else(|| gdk::RGBA::new(0.0, 0.0, 0.0, 0.0))
        };
        let look = Look {
            dim: find("dl-md-p-dim"),
            accent: find("dl-md-p-accent"),
            hl_bg: find("dl-md-p-hl-bg"),
            hl_fg: find("dl-md-p-hl-fg"),
            code_bg: find("dl-md-p-code-bg"),
            quote_bg: find("dl-md-p-quote-bg"),
            find_bg: find("dl-md-p-find-bg"),
        };
        self.look.replace(look);
        for buffer in [self.body.buffer(), self.preview.buffer()] {
            self.ensure_tags(&buffer);
        }
    }

    /// Creates the styling tags of `buffer` (once) and gives them the colours.
    fn ensure_tags(&self, buffer: &gtk::TextBuffer) {
        let look = *self.look.borrow();
        let table = buffer.tag_table();
        let tag = |name: &str| {
            table.lookup(name).unwrap_or_else(|| {
                let tag = gtk::TextTag::new(Some(name));
                table.add(&tag);
                tag
            })
        };
        // Blocks first, inline next, marks last: later tags win.
        for (level, scale) in [
            (1, 1.55),
            (2, 1.32),
            (3, 1.15),
            (4, 1.05),
            (5, 1.0),
            (6, 1.0),
        ] {
            let tag = tag(&format!("h{level}"));
            tag.set_scale(scale);
            tag.set_weight(700);
            tag.set_pixels_above_lines(if level < 3 { 10 } else { 4 });
        }
        let quote = tag("quote");
        quote.set_paragraph_background_rgba(Some(&look.quote_bg));
        quote.set_left_margin(14);
        quote.set_pixels_above_lines(2);
        let block = tag("codeblock");
        block.set_family(Some("monospace"));
        block.set_paragraph_background_rgba(Some(&look.code_bg));
        block.set_left_margin(12);
        block.set_scale(0.92);
        let table = tag("table");
        table.set_family(Some("monospace"));
        table.set_scale(0.92);
        tag("rule").set_foreground_rgba(Some(&look.dim));
        tag("bold").set_weight(700);
        tag("italic").set_style(gtk::pango::Style::Italic);
        tag("strike").set_strikethrough(true);
        let code = tag("code");
        code.set_family(Some("monospace"));
        code.set_background_rgba(Some(&look.code_bg));
        code.set_scale(0.92);
        let highlight = tag("highlight");
        highlight.set_background_rgba(Some(&look.hl_bg));
        highlight.set_foreground_rgba(Some(&look.hl_fg));
        for name in ["link", "url", "wiki"] {
            let tag = tag(name);
            tag.set_foreground_rgba(Some(&look.accent));
            tag.set_underline(gtk::pango::Underline::Single);
        }
        let hash = tag("hashtag");
        hash.set_foreground_rgba(Some(&look.accent));
        hash.set_weight(600);
        let done = tag("done");
        done.set_strikethrough(true);
        done.set_foreground_rgba(Some(&look.dim));
        tag("mark").set_foreground_rgba(Some(&look.dim));
        tag("invisible").set_invisible(true);
        let found = tag("find");
        found.set_background_rgba(Some(&look.find_bg));
    }

    // ── Loading and saving ─────────────────────────────────────────────────

    pub(super) fn load(self: &Rc<Self>, note: Option<&Note>) {
        self.cancel_save();
        self.dirty.set(false);
        self.saved.set_label("");
        self.loading.set(true);
        self.hide_float();
        self.complete_box.set_visible(false);
        match note {
            Some(note) => {
                self.saved.set_label(&saved_words(note.modified));
                self.title.set_text(&note.title);
                let buffer = self.body.buffer();
                buffer.begin_irreversible_action();
                buffer.set_text(&note.body);
                buffer.end_irreversible_action();
                buffer.place_cursor(&buffer.start_iter());
                self.pin.set_active(note.pinned);
                self.open.replace(Some((note.id.clone(), note.modified)));
                self.stack.set_visible_child_name("editor");
                self.preview_toggle.set_active(false);
            }
            None => {
                self.open.replace(None);
                self.stack.set_visible_child_name("none");
            }
        }
        self.sigs.borrow_mut().clear();
        self.snapshot.replace(None);
        self.work.set(None);
        self.ensure_tags(&self.body.buffer());
        self.restyle();
        self.loading.set(false);
        self.find.matches.borrow_mut().clear();
        self.refresh_now();
        self.sync_share();
    }

    /// The note as text to copy: its title, a blank line, its words.
    pub(super) fn words(&self) -> String {
        note_text(&self.title.text(), &self.text())
    }

    pub(super) fn text(&self) -> String {
        let buffer = self.body.buffer();
        buffer
            .text(&buffer.start_iter(), &buffer.end_iter(), false)
            .to_string()
    }

    /// The note as Markdown: the title as its first heading.
    fn markdown(&self) -> String {
        let (title, body) = (self.title.text().trim().to_string(), self.text());
        if title.is_empty() {
            body
        } else {
            format!("# {title}\n\n{}", body.trim_start())
        }
    }

    /// Copy is for a note with words.
    pub(super) fn sync_share(&self) {
        self.copy.set_sensitive(!self.words().is_empty());
    }

    pub(super) fn cancel_save(&self) {
        if let Some(source) = self.pending.borrow_mut().take() {
            source.remove();
        }
    }

    /// Saves now what is typed.
    pub(super) fn save(&self) {
        self.cancel_save();
        if !self.dirty.get() {
            return;
        }
        let Some((id, loaded)) = self.open.borrow().clone() else {
            return;
        };
        let body = self.text();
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
            // Nothing to save (the text is what is stored).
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

    pub(super) fn schedule_save(self: &Rc<Self>) {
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

    // ── Reacting to the text ───────────────────────────────────────────────

    fn connect_text(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.title.connect_changed(move |_| {
            if let Some(editor) = weak.upgrade() {
                editor.schedule_save();
            }
        });
        let weak = Rc::downgrade(self);
        self.body.buffer().connect_changed(move |_| {
            if let Some(editor) = weak.upgrade() {
                if !editor.loading.get() {
                    editor.restyle();
                    editor.schedule_refresh();
                    editor.update_complete();
                }
                editor.schedule_save();
            }
        });
        let weak = Rc::downgrade(self);
        self.body.buffer().connect_mark_set(move |_, _, mark| {
            if let Some(editor) = weak.upgrade() {
                if matches!(mark.name().as_deref(), Some("insert" | "selection_bound")) {
                    editor.float_dismissed.set(false);
                    editor.schedule_float();
                }
            }
        });
        let weak = Rc::downgrade(self);
        self.body.connect_has_focus_notify(move |_| {
            if let Some(editor) = weak.upgrade() {
                editor.schedule_float();
            }
        });
        let weak = Rc::downgrade(self);
        self.complete.connect_row_activated(move |_, row| {
            if let Some(editor) = weak.upgrade() {
                editor.accept_complete(row.widget_name().as_str());
            }
        });
        // Checkboxes and links.
        let click = gtk::GestureClick::builder().button(1).build();
        let weak = Rc::downgrade(self);
        click.connect_pressed(move |_, _, _, _| {
            if let Some(editor) = weak.upgrade() {
                editor.dragging.set(true);
            }
        });
        let weak = Rc::downgrade(self);
        click.connect_released(move |gesture, presses, x, y| {
            let Some(editor) = weak.upgrade() else { return };
            editor.dragging.set(false);
            editor.schedule_float();
            if presses != 1 {
                return;
            }
            let ctrl = gesture
                .current_event_state()
                .contains(gdk::ModifierType::CONTROL_MASK);
            editor.click_at(x, y, ctrl);
        });
        self.body.add_controller(click);
        // The preview: links and checkboxes act on a plain click.
        let click = gtk::GestureClick::builder().button(1).build();
        let weak = Rc::downgrade(self);
        click.connect_released(move |_, presses, x, y| {
            if let Some(editor) = weak.upgrade() {
                if presses == 1 {
                    editor.click_in_preview(x, y);
                }
            }
        });
        self.preview.add_controller(click);
    }

    /// Where a click landed: (line, byte in the line) in `view`.
    fn line_at(view: &gtk::TextView, x: f64, y: f64) -> Option<(i32, i32)> {
        let (bx, by) =
            view.window_to_buffer_coords(gtk::TextWindowType::Widget, x as i32, y as i32);
        let iter = view.iter_at_location(bx, by)?;
        Some((iter.line(), iter.line_index()))
    }

    fn line_text(buffer: &gtk::TextBuffer, line: i32) -> Option<String> {
        let start = buffer.iter_at_line(line)?;
        let mut end = start;
        if !end.ends_line() {
            end.forward_to_line_end();
        }
        Some(buffer.text(&start, &end, false).to_string())
    }

    fn click_at(self: &Rc<Self>, x: f64, y: f64, ctrl: bool) {
        let buffer = self.body.buffer();
        if buffer.has_selection() {
            return;
        }
        let Some((line, index)) = Self::line_at(&self.body, x, y) else {
            return;
        };
        let Some(text) = Self::line_text(&buffer, line) else {
            return;
        };
        let index = index as usize;
        let kind = md::classify(&text);
        if matches!(kind, LineKind::Task { .. })
            && index < md::prefix_len(&text, kind).saturating_sub(1)
        {
            if let Some(flipped) = md::toggle_task_line(&text) {
                self.replace_line(line, &text, &flipped);
            }
            return;
        }
        if ctrl {
            if let Some(span) = md::link_at(&text, index) {
                self.follow(&span);
            }
        }
    }

    fn replace_line(self: &Rc<Self>, line: i32, old: &str, new: &str) {
        let buffer = self.body.buffer();
        let (Some(mut start), Some(mut end)) = (
            buffer.iter_at_line(line),
            buffer.iter_at_line_index(line, old.len() as i32),
        ) else {
            return;
        };
        buffer.begin_user_action();
        buffer.delete(&mut start, &mut end);
        buffer.insert(&mut start, new);
        buffer.end_user_action();
    }

    fn follow(&self, span: &md::Span) {
        let target = span.data.clone().unwrap_or_default();
        match span.style {
            Style::Wiki => self.emit(Event::OpenTitle(target)),
            _ => {
                if let Err(error) =
                    crate::device_links::daemon::packet_handler::open_link_now(&target)
                {
                    toast_from(&self.body, &error);
                }
            }
        }
    }


    /// Puts `text` in the editor as one edit (undoable) and saves it.
    fn set_text_from(&self, text: &str) {
        let buffer = self.body.buffer();
        buffer.begin_user_action();
        buffer.set_text(text);
        buffer.end_user_action();
    }

    // ── Live styling ───────────────────────────────────────────────────────

    /// Restyles what changed: the lines whose text or kind differ from what
    /// was styled last. A slice of it now, the rest between frames.
    fn restyle(self: &Rc<Self>) {
        let buffer = self.body.buffer();
        let text = buffer
            .text(&buffer.start_iter(), &buffer.end_iter(), false)
            .to_string();
        if text.len() > md::STYLE_LIMIT {
            if !self.plain.replace(true) {
                buffer.remove_all_tags(&buffer.start_iter(), &buffer.end_iter());
            }
            self.sigs.borrow_mut().clear();
            self.snapshot.replace(None);
            return;
        }
        if self.plain.replace(false) {
            self.sigs.borrow_mut().clear();
        }
        let kinds = md::line_kinds(&text);
        let new: Vec<u64> = text
            .split('\n')
            .zip(&kinds)
            .map(|(line, kind)| hash_of(line, *kind))
            .collect();
        let (from, to) = {
            let old = self.sigs.borrow();
            let prefix = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
            let suffix = old[prefix..]
                .iter()
                .rev()
                .zip(new[prefix..].iter().rev())
                .take_while(|(a, b)| a == b)
                .count();
            (prefix, new.len() - suffix)
        };
        self.sigs.replace(new);
        self.snapshot.replace(Some((text, kinds)));
        if from >= to {
            return;
        }
        // Lines still waiting from an earlier edit may have moved: redo from
        // the earlier start to the end.
        let work = match self.work.get() {
            Some((pending, _)) => (pending.min(from), self.sigs.borrow().len()),
            None => (from, to),
        };
        self.work.set(Some(work));
        self.run_slice();
    }

    fn run_slice(self: &Rc<Self>) {
        let started = Instant::now();
        let Some((mut at, end)) = self.work.get() else {
            return;
        };
        let snapshot = self.snapshot.borrow();
        let Some((text, kinds)) = snapshot.as_ref() else {
            return;
        };
        let buffer = self.body.buffer();
        let lines: Vec<&str> = text.split('\n').collect();
        let end = end.min(lines.len());
        while at < end {
            style_line(&buffer, at as i32, lines[at], kinds[at], false);
            at += 1;
            if started.elapsed() > SLICE && at < end {
                break;
            }
        }
        drop(snapshot);
        if at < end {
            self.work.set(Some((at, end)));
            if self.styling.borrow().is_none() {
                let weak = Rc::downgrade(self);
                let source = glib::idle_add_local_full(glib::Priority::DEFAULT_IDLE, move || {
                    let Some(editor) = weak.upgrade() else {
                        return glib::ControlFlow::Break;
                    };
                    editor.styling.replace(None);
                    editor.run_slice();
                    glib::ControlFlow::Break
                });
                self.styling.replace(Some(source));
            }
        } else {
            self.work.set(None);
            if self.find.bar.reveals_child() {
                self.refresh_find(false);
            }
        }
    }



    // ── Debounced refresh: counts, tags, outline, links ─────────────────────

    fn schedule_refresh(self: &Rc<Self>) {
        if self.refresh.borrow().is_some() {
            return;
        }
        let weak = Rc::downgrade(self);
        let source = glib::timeout_add_local_once(Duration::from_millis(250), move || {
            if let Some(editor) = weak.upgrade() {
                editor.refresh.replace(None);
                editor.refresh_now();
            }
        });
        self.refresh.replace(Some(source));
    }

    pub(super) fn refresh_now(self: &Rc<Self>) {
        if let Some(source) = self.refresh.borrow_mut().take() {
            source.remove();
        }
        let text = self.text();
        let open = self.open.borrow().clone();
        // Meta: the colour, when it was edited, the counts.
        let mut parts: Vec<String> = Vec::new();
        if let Some((id, modified)) = &open {
            let when = super::notes::modified_words(*modified);
            if !when.is_empty() {
                parts.push(format!("Edited {}", when.to_lowercase_first()));
            }
            let _ = id;
        }
        parts.push(md::counts_words(&text));
        if self.plain.get() {
            parts.push("Large note: shown as plain text".to_string());
        }
        self.meta.set_label(&parts.join(" · "));
        self.refresh_chips();
        self.refresh_side(&text);
    }

    /// The colour and the reminder, as chips under the title.
    pub(super) fn refresh_chips(self: &Rc<Self>) {
        while let Some(child) = self.chips.first_child() {
            self.chips.remove(&child);
        }
        let Some((id, _)) = self.open.borrow().clone() else {
            return;
        };
        if let Some((name, tone)) = local::read(|l| l.label(&id).map(str::to_string))
            .as_deref()
            .and_then(local::tone_of)
        {
            self.chips.append(&chip(name, tone));
        }
        match local::read(|l| l.reminder(&id)) {
            Some(r) => {
                let now = glib::real_time() / 1_000_000;
                let words = reminder::chip_words(&r, now, &glib::TimeZone::local(), reminder::clock_12h());
                self.chips.append(&chip(
                    &words,
                    if reminder::overdue(&r, now) { "error" } else { "accent" },
                ));
                self.reminder_button.add_css_class("on");
                self.reminder_button
                    .set_tooltip_text(Some(&format!("Reminder: {words}")));
            }
            None => {
                self.reminder_button.remove_css_class("on");
                self.reminder_button.set_tooltip_text(Some("Reminder"));
            }
        }
        let current = local::read(|l| l.label(&id).map(str::to_string));
        for (key, button) in &self.colour_buttons {
            let on = current.as_deref() == Some(key.as_str());
            button.set_active(on);
            button.set_label(if on { "\u{2713}" } else { "" });
        }
        self.chips.set_visible(self.chips.first_child().is_some());
    }


    pub(super) fn goto_line(&self, line: usize) {
        if self.view.visible_child_name().as_deref() == Some("preview") {
            self.preview_toggle.set_active(false);
        }
        let buffer = self.body.buffer();
        if let Some(iter) = buffer.iter_at_line(line as i32) {
            buffer.place_cursor(&iter);
            let mark = buffer.get_insert();
            self.body.scroll_to_mark(&mark, 0.1, true, 0.0, 0.2);
            self.body.grab_focus();
        }
    }

    // ── Edits from the toolbar and keys ────────────────────────────────────

    fn selection(&self) -> (usize, usize) {
        let buffer = self.body.buffer();
        match buffer.selection_bounds() {
            Some((a, b)) => (a.offset() as usize, b.offset() as usize),
            None => {
                let at = buffer.iter_at_mark(&buffer.get_insert()).offset() as usize;
                (at, at)
            }
        }
    }

    fn apply(&self, edit: &Edit) {
        let buffer = self.body.buffer();
        buffer.begin_user_action();
        let mut start = buffer.iter_at_offset(edit.start as i32);
        let mut end = buffer.iter_at_offset(edit.end as i32);
        if edit.end > edit.start {
            buffer.delete(&mut start, &mut end);
        }
        let mut at = buffer.iter_at_offset(edit.start as i32);
        if !edit.text.is_empty() {
            buffer.insert(&mut at, &edit.text);
        }
        buffer.end_user_action();
        buffer.select_range(
            &buffer.iter_at_offset(edit.select.0 as i32),
            &buffer.iter_at_offset(edit.select.1 as i32),
        );
        let mark = buffer.get_insert();
        self.body.scroll_to_mark(&mark, 0.05, false, 0.0, 0.0);
    }

    fn edit_with(&self, make: impl FnOnce(&str, (usize, usize)) -> Edit) {
        if self.view.visible_child_name().as_deref() == Some("preview") {
            return;
        }
        let edit = make(&self.text(), self.selection());
        self.apply(&edit);
        self.body.grab_focus();
    }

    fn wrap(&self, open: &'static str, close: &'static str) {
        self.edit_with(|t, s| md::toggle_wrap(t, s, open, close));
    }

    fn block(&self, block: Block) {
        self.edit_with(|t, s| md::toggle_block(t, s, block));
    }

    fn heading(&self, level: u8) {
        self.edit_with(|t, s| md::set_heading(t, s.0, level));
    }

    fn build_toolbar(self: &Rc<Self>, toolbar: &gtk::Box) {
        let undo = tool("&#8630;", "Undo (Ctrl+Z)");
        let redo = tool("&#8631;", "Redo (Ctrl+Shift+Z)");
        for (button, property) in [(&undo, "can-undo"), (&redo, "can-redo")] {
            self.body
                .buffer()
                .bind_property(property, button, "sensitive")
                .sync_create()
                .build();
        }
        let buffer = self.body.buffer();
        undo.connect_clicked({
            let buffer = buffer.clone();
            move |_| buffer.undo()
        });
        redo.connect_clicked(move |_| buffer.redo());
        toolbar.append(&undo);
        toolbar.append(&redo);
        toolbar.append(&gtk::Separator::new(gtk::Orientation::Vertical));

        // Heading menu.
        let menu = gtk::MenuButton::builder()
            .label("H")
            .tooltip_text("Heading level")
            .focus_on_click(false)
            .css_classes(["dl-fmt", "dl-fmt-menu"])
            .build();
        menu.update_property(&[gtk::accessible::Property::Label("Heading level")]);
        let popover = gtk::Popover::new();
        let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
        for (level, name) in [
            (1, "Heading 1"),
            (2, "Heading 2"),
            (3, "Heading 3"),
            (4, "Heading 4"),
            (0, "Plain text"),
        ] {
            let item = popover_item(name);
            let (weak, popover) = (Rc::downgrade(self), popover.clone());
            item.connect_clicked(move |_| {
                popover.popdown();
                if let Some(editor) = weak.upgrade() {
                    editor.heading(level);
                }
            });
            list.append(&item);
        }
        popover.set_child(Some(&list));
        menu.set_popover(Some(&popover));
        toolbar.append(&menu);

        let add = |markup: &str, name: &str, act: Action| {
            let button = tool(markup, name);
            wire(&button, self, act);
            toolbar.append(&button);
        };
        add(
            "<b>B</b>",
            "Bold (Ctrl+B)",
            Box::new(|e| e.wrap("**", "**")),
        );
        add(
            "<i>I</i>",
            "Italic (Ctrl+I)",
            Box::new(|e| e.wrap("*", "*")),
        );
        add(
            "<s>S</s>",
            "Strikethrough (Ctrl+Shift+X)",
            Box::new(|e| e.wrap("~~", "~~")),
        );
        add(
            "<tt>&lt;/&gt;</tt>",
            "Code (Ctrl+E)",
            Box::new(|e| e.wrap("`", "`")),
        );
        add(
            "==",
            "Highlight (Ctrl+Shift+H)",
            Box::new(|e| e.wrap("==", "==")),
        );
        toolbar.append(&gtk::Separator::new(gtk::Orientation::Vertical));
        add(
            "&#10077;",
            "Quote (Ctrl+Shift+.)",
            Box::new(|e| e.block(Block::Quote)),
        );
        add(
            "&#8226;",
            "Bullet list (Ctrl+Shift+8)",
            Box::new(|e| e.block(Block::Bullet)),
        );
        add(
            "1.",
            "Numbered list (Ctrl+Shift+7)",
            Box::new(|e| e.block(Block::Numbered)),
        );
        add(
            "&#9745;",
            "Checklist (Ctrl+Shift+9)",
            Box::new(|e| e.block(Block::Task)),
        );
        toolbar.append(&gtk::Separator::new(gtk::Orientation::Vertical));
        add(
            "Link",
            "Link (Ctrl+K)",
            Box::new(|e| e.edit_with(md::insert_link)),
        );
        add(
            "&#8213;",
            "Divider",
            Box::new(|e| e.edit_with(|t, s| md::insert_rule(t, s.1))),
        );
        add(
            "Find",
            "Find and replace (Ctrl+F)",
            Box::new(|e| e.open_find()),
        );
    }






    // ── Wiki link autocomplete ─────────────────────────────────────────────

    fn update_complete(self: &Rc<Self>) {
        let text = self.text();
        let caret = self.selection().1;
        let Some((_, query)) = md::wiki_query_at(&text, caret) else {
            self.complete_box.set_visible(false);
            return;
        };
        let me = self.open.borrow().as_ref().map(|(id, _)| id.clone());
        let mut found: Vec<(u32, String)> = notes::notes()
            .into_iter()
            .filter(|n| Some(&n.id) != me.as_ref())
            .filter_map(|n| {
                let label = n.label();
                md::fuzzy_score(&query, &label).map(|score| (score, label))
            })
            .filter(|(_, label)| !label.is_empty())
            .collect();
        found.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        found.truncate(6);
        while let Some(row) = self.complete.row_at_index(0) {
            self.complete.remove(&row);
        }
        if found.is_empty() {
            self.complete_box.set_visible(false);
            return;
        }
        for (_, label) in found {
            let row = gtk::ListBoxRow::builder()
                .child(
                    &gtk::Label::builder()
                        .label(&label)
                        .xalign(0.0)
                        .ellipsize(gtk::pango::EllipsizeMode::End)
                        .build(),
                )
                .build();
            row.set_widget_name(&label);
            row.update_property(&[gtk::accessible::Property::Label(&label)]);
            self.complete.append(&row);
        }
        self.complete
            .select_row(self.complete.row_at_index(0).as_ref());
        let buffer = self.body.buffer();
        let iter = buffer.iter_at_mark(&buffer.get_insert());
        let rect = self.body.iter_location(&iter);
        self.complete_box.set_visible(true);
        self.body.move_overlay(
            &self.complete_box,
            rect.x().max(0),
            rect.y() + rect.height() + 4,
        );
    }

    fn accept_complete(&self, title: &str) {
        let text = self.text();
        let caret = self.selection().1;
        if let Some((start, _)) = md::wiki_query_at(&text, caret) {
            let insert = format!("{title}]]");
            let at = start + insert.chars().count();
            self.apply(&Edit {
                start,
                end: caret,
                text: insert,
                select: (at, at),
            });
        }
        self.complete_box.set_visible(false);
        self.body.grab_focus();
    }

    // ── Keys ───────────────────────────────────────────────────────────────

    fn connect_keys(self: &Rc<Self>) {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, state| {
            let Some(editor) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            if editor.key(key, state) {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        self.body.add_controller(keys);
        // Ctrl+F, Ctrl+Shift+P (pin) and Ctrl+Alt+P (formatted) anywhere in the pane.
        let pane = gtk::EventControllerKey::new();
        pane.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        pane.connect_key_pressed(move |_, key, _, state| {
            let Some(editor) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
            let shift = state.contains(gdk::ModifierType::SHIFT_MASK);
            match key {
                gdk::Key::f | gdk::Key::F if ctrl && !shift => {
                    editor.open_find();
                    glib::Propagation::Stop
                }
                gdk::Key::p | gdk::Key::P if ctrl && shift => {
                    let on = !editor.pin.is_active();
                    editor.pin.set_active(on);
                    glib::Propagation::Stop
                }
                gdk::Key::p | gdk::Key::P if ctrl && state.contains(gdk::ModifierType::ALT_MASK) => {
                    let on = !editor.preview_toggle.is_active();
                    editor.preview_toggle.set_active(on);
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            }
        });
        self.root.add_controller(pane);
        let weak = Rc::downgrade(self);
        self.preview_toggle.connect_toggled(move |button| {
            if let Some(editor) = weak.upgrade() {
                editor.set_preview(button.is_active());
            }
        });
        let weak = Rc::downgrade(self);
        self.outline_toggle.connect_toggled(move |button| {
            if let Some(editor) = weak.upgrade() {
                editor.side.set_reveal_child(button.is_active());
            }
        });
    }

    fn key(self: &Rc<Self>, key: gdk::Key, state: gdk::ModifierType) -> bool {
        let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
        let shift = state.contains(gdk::ModifierType::SHIFT_MASK);
        let alt = state.contains(gdk::ModifierType::ALT_MASK);
        // The link list.
        if self.complete_box.is_visible() {
            match key {
                gdk::Key::Escape => {
                    self.complete_box.set_visible(false);
                    return true;
                }
                gdk::Key::Down | gdk::Key::Up => {
                    let at = self.complete.selected_row().map_or(0, |r| r.index());
                    let to = if key == gdk::Key::Down {
                        at + 1
                    } else {
                        at - 1
                    };
                    if let Some(row) = self.complete.row_at_index(to) {
                        self.complete.select_row(Some(&row));
                    }
                    return true;
                }
                gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::Tab => {
                    if let Some(row) = self.complete.selected_row() {
                        self.accept_complete(row.widget_name().as_str());
                        return true;
                    }
                }
                _ => {}
            }
        }
        if key == gdk::Key::Escape {
            if self.float.is_visible() {
                self.float_dismissed.set(true);
                self.hide_float();
                return true;
            }
            if self.find.bar.reveals_child() {
                self.close_find();
                return true;
            }
            return false;
        }
        if ctrl && !alt {
            let base = key.to_lower();
            match (base, shift) {
                (gdk::Key::b, false) => self.wrap("**", "**"),
                (gdk::Key::i, false) => self.wrap("*", "*"),
                (gdk::Key::e, false) => self.wrap("`", "`"),
                (gdk::Key::k, false) => self.edit_with(md::insert_link),
                (gdk::Key::x, true) => self.wrap("~~", "~~"),
                (gdk::Key::h, true) => self.wrap("==", "=="),
                (gdk::Key::_7 | gdk::Key::ampersand, true) => self.block(Block::Numbered),
                (gdk::Key::_8 | gdk::Key::asterisk, true) => self.block(Block::Bullet),
                (gdk::Key::_9 | gdk::Key::parenleft, true) => self.block(Block::Task),
                (gdk::Key::period | gdk::Key::greater, true) => self.block(Block::Quote),
                (gdk::Key::_1, false) => self.heading(1),
                (gdk::Key::_2, false) => self.heading(2),
                (gdk::Key::_3, false) => self.heading(3),
                _ => return false,
            }
            return true;
        }
        if alt && !ctrl && matches!(key, gdk::Key::Up | gdk::Key::Down) {
            let up = key == gdk::Key::Up;
            let text = self.text();
            if let Some(edit) = md::move_lines(&text, self.selection(), up) {
                self.apply(&edit);
            }
            return true;
        }
        if ctrl || alt {
            return false;
        }
        match key {
            gdk::Key::Return | gdk::Key::KP_Enter if !shift => {
                let text = self.text();
                let caret = self.selection();
                if caret.0 != caret.1 {
                    return false;
                }
                if let Some(edit) = md::on_enter(&text, caret.1) {
                    self.apply(&edit);
                    return true;
                }
                false
            }
            gdk::Key::Tab | gdk::Key::ISO_Left_Tab => {
                let outdent = shift || key == gdk::Key::ISO_Left_Tab;
                let text = self.text();
                if let Some(edit) = md::shift_indent(&text, self.selection(), outdent) {
                    self.apply(&edit);
                    return true;
                }
                false
            }
            _ => false,
        }
    }

    // ── Find and replace ───────────────────────────────────────────────────

    pub(super) fn open_find(self: &Rc<Self>) {
        if self.view.visible_child_name().as_deref() == Some("preview") {
            self.preview_toggle.set_active(false);
        }
        let buffer = self.body.buffer();
        if let Some((a, b)) = buffer.selection_bounds() {
            let picked = buffer.text(&a, &b, false);
            if !picked.contains('\n') && !picked.is_empty() {
                self.find.entry.set_text(&picked);
            }
        }
        self.find.bar.set_reveal_child(true);
        self.find.entry.grab_focus();
        self.refresh_find(false);
    }

    fn close_find(&self) {
        self.find.bar.set_reveal_child(false);
        let buffer = self.body.buffer();
        buffer.remove_tag_by_name("find", &buffer.start_iter(), &buffer.end_iter());
        self.body.grab_focus();
    }

    fn refresh_find(&self, jump: bool) {
        let buffer = self.body.buffer();
        buffer.remove_tag_by_name("find", &buffer.start_iter(), &buffer.end_iter());
        let query = self.find.entry.text();
        let found = md::find_all(&self.text(), &query, self.find.case.is_active());
        for (a, b) in &found {
            buffer.apply_tag_by_name(
                "find",
                &buffer.iter_at_offset(*a as i32),
                &buffer.iter_at_offset(*b as i32),
            );
        }
        let at = if jump {
            0
        } else {
            self.find.at.get().min(found.len().saturating_sub(1))
        };
        self.find.at.set(at);
        self.find
            .count
            .set_label(&match (query.is_empty(), found.len()) {
                (true, _) => String::new(),
                (false, 0) => "No matches".to_string(),
                (false, n) => format!("{} of {n}", at + 1),
            });
        self.find.matches.replace(found);
        if jump {
            self.show_match();
        }
    }

    fn show_match(&self) {
        let matches = self.find.matches.borrow();
        if let Some((a, b)) = matches.get(self.find.at.get()) {
            let buffer = self.body.buffer();
            buffer.select_range(
                &buffer.iter_at_offset(*a as i32),
                &buffer.iter_at_offset(*b as i32),
            );
            let mark = buffer.get_insert();
            self.body.scroll_to_mark(&mark, 0.15, true, 0.0, 0.3);
            self.find
                .count
                .set_label(&format!("{} of {}", self.find.at.get() + 1, matches.len()));
        }
    }

    fn step_find(&self, forward: bool) {
        let len = self.find.matches.borrow().len();
        if len == 0 {
            return;
        }
        let at = self.find.at.get();
        self.find.at.set(if forward {
            (at + 1) % len
        } else {
            (at + len - 1) % len
        });
        self.show_match();
    }

    fn replace_one(self: &Rc<Self>) {
        let at = self.find.at.get();
        let Some((a, b)) = self.find.matches.borrow().get(at).copied() else {
            return;
        };
        let with = self.find.replace.text().to_string();
        let n = with.chars().count();
        self.apply(&Edit {
            start: a,
            end: b,
            text: with,
            select: (a + n, a + n),
        });
        self.refresh_find(false);
        self.show_match();
    }

    fn replace_all(self: &Rc<Self>) {
        let matches = self.find.matches.borrow().clone();
        if matches.is_empty() {
            return;
        }
        let with = self.find.replace.text().to_string();
        let buffer = self.body.buffer();
        buffer.begin_user_action();
        for (a, b) in matches.iter().rev() {
            let mut start = buffer.iter_at_offset(*a as i32);
            let mut end = buffer.iter_at_offset(*b as i32);
            buffer.delete(&mut start, &mut end);
            buffer.insert(&mut start, &with);
        }
        buffer.end_user_action();
        toast_from(&self.body, &format!("Replaced {}", matches.len()));
        self.refresh_find(true);
    }

    fn build_find(
        self: &Rc<Self>,
        prev: &gtk::Button,
        next: &gtk::Button,
        one: &gtk::Button,
        all: &gtk::Button,
        close: &gtk::Button,
    ) {
        let weak = Rc::downgrade(self);
        self.find.entry.connect_search_changed(move |_| {
            if let Some(editor) = weak.upgrade() {
                editor.refresh_find(true);
            }
        });
        let weak = Rc::downgrade(self);
        self.find.entry.connect_activate(move |_| {
            if let Some(editor) = weak.upgrade() {
                editor.step_find(true);
            }
        });
        let weak = Rc::downgrade(self);
        self.find.entry.connect_stop_search(move |_| {
            if let Some(editor) = weak.upgrade() {
                editor.close_find();
            }
        });
        let weak = Rc::downgrade(self);
        self.find.case.connect_toggled(move |_| {
            if let Some(editor) = weak.upgrade() {
                editor.refresh_find(true);
            }
        });
        wire(prev, self, |e| e.step_find(false));
        wire(next, self, |e| e.step_find(true));
        wire(one, self, |e| e.replace_one());
        wire(all, self, |e| e.replace_all());
        wire(close, self, |e| e.close_find());
    }

    // ── The more menu and the reminder ─────────────────────────────────────

    fn build_menus(self: &Rc<Self>) {
        let popover = gtk::Popover::new();
        let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
        list.set_width_request(240);
        list.append(&super::text("Colour", &["dl-section"]));
        let row = self.colour_buttons.first().and_then(|(_, b)| b.parent());
        if let Some(row) = row {
            list.append(&row);
        }
        for (key, button) in &self.colour_buttons {
            let (weak, key) = (Rc::downgrade(self), key.clone());
            button.connect_clicked(move |button| {
                let Some(editor) = weak.upgrade() else { return };
                let Some((id, _)) = editor.open.borrow().clone() else {
                    return;
                };
                // A second click on the one that is on takes it off.
                let off = !button.is_active();
                local::change(|l| l.set_label(&id, if off { None } else { Some(&key) }));
                editor.refresh_chips();
                editor.emit(Event::Changed);
            });
        }
        list.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let export = popover_item("Export as Markdown file…");
        let md_copy = popover_item("Copy as Markdown");
        let plain = popover_item("Copy as plain text");
        let rich = popover_item("Copy as rich text");
        for item in [&self.copy, &md_copy, &plain, &rich, &export] {
            list.append(item);
        }
        list.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        list.append(&self.delete);
        popover.set_child(Some(&list));
        self.more.set_popover(Some(&popover));
        // Each item closes the menu.
        for item in [&self.copy, &md_copy, &plain, &rich, &export, &self.delete] {
            let popover = popover.clone();
            item.connect_clicked(move |_| popover.popdown());
        }
        wire(&md_copy, self, |e| {
            e.body.clipboard().set_text(&e.markdown());
            toast_from(&e.body, "Copied as Markdown");
        });
        wire(&plain, self, |e| {
            let text = md::plain_text(&e.words());
            e.body.clipboard().set_text(&text);
            toast_from(&e.body, "Copied as plain text");
        });
        wire(&rich, self, |e| {
            let html = md::to_html(&e.markdown());
            let provider = gdk::ContentProvider::new_union(&[
                gdk::ContentProvider::for_bytes("text/html", &glib::Bytes::from(html.as_bytes())),
                gdk::ContentProvider::for_value(&md::plain_text(&e.words()).to_value()),
            ]);
            let _ = e.body.clipboard().set_content(Some(&provider));
            toast_from(&e.body, "Copied as rich text");
        });
        wire(&export, self, |e| e.export());
    }


    /// The bell opens the reminder form for the open note.
    fn connect_reminder(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.reminder_button.connect_clicked(move |_| {
            if let Some(editor) = weak.upgrade() {
                editor.edit_reminder();
            }
        });
    }

    pub(super) fn edit_reminder(self: &Rc<Self>) {
        let Some((id, _)) = self.open.borrow().clone() else {
            return;
        };
        let title = self.title.text().to_string();
        let weak = Rc::downgrade(self);
        super::notes_reminder_ui::open(&self.root, &id, &title, move || {
            if let Some(editor) = weak.upgrade() {
                editor.refresh_chips();
                editor.emit(Event::Changed);
            }
        });
    }

    /// Draws `text` formatted into `buffer` (a preview elsewhere: the Notes
    /// grid's complete preview), with this editor's colours.
    pub(super) fn render_markdown(&self, buffer: &gtk::TextBuffer, text: &str) {
        if !self.root.is_mapped() {
            self.read_look();
        }
        self.ensure_tags(buffer);
        let doc = md::preview_doc(text);
        let shown: Vec<&str> = doc.iter().map(|(line, _, _)| line.as_str()).collect();
        buffer.set_text(&shown.join("\n"));
        for (number, (line, kind, _)) in doc.iter().enumerate() {
            style_line(buffer, number as i32, line, *kind, true);
        }
    }
}

/// A tinted chip: the words, the tone.
pub(super) fn chip(words: &str, tone: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(words)
        .valign(gtk::Align::Center)
        .css_classes(["dl-tag", tone])
        .build()
}

trait LowerFirst {
    fn to_lowercase_first(&self) -> String;
}

impl LowerFirst for String {
    /// "Today, 15:24" read after "Edited": "today, 15:24".
    fn to_lowercase_first(&self) -> String {
        let mut chars = self.chars();
        match chars.next() {
            Some(first) if self.chars().nth(1).is_some_and(|c| c.is_lowercase()) => {
                first.to_lowercase().chain(chars).collect()
            }
            _ => self.clone(),
        }
    }
}

/// Styles one line of `buffer` for its kind: the block's look, then the
/// inline styles. In the preview the marks are hidden, in the editor dim.
fn style_line(buffer: &gtk::TextBuffer, number: i32, line: &str, kind: LineKind, preview: bool) {
    let (Some(start), Some(end)) = (
        buffer.iter_at_line_index(number, 0),
        buffer.iter_at_line_index(number, line.len() as i32),
    ) else {
        return;
    };
    buffer.remove_all_tags(&start, &end);
    let block = match kind {
        LineKind::Heading(level) => Some(format!("h{level}")),
        LineKind::Quote => Some("quote".to_string()),
        LineKind::Code | LineKind::Fence => Some("codeblock".to_string()),
        LineKind::Table => Some("table".to_string()),
        LineKind::Rule => Some("rule".to_string()),
        _ => None,
    };
    if let Some(name) = block {
        buffer.apply_tag_by_name(&name, &start, &end);
    }
    if matches!(
        kind,
        LineKind::Code | LineKind::Fence | LineKind::Table | LineKind::Rule
    ) {
        return;
    }
    if let LineKind::Task { done: true } = kind {
        if !preview {
            let prefix = md::prefix_len(line, kind);
            if let Some(from) = buffer.iter_at_line_index(number, prefix as i32) {
                buffer.apply_tag_by_name("done", &from, &end);
            }
        } else if let Some(from) =
            buffer.iter_at_line_index(number, (line.len() - line.trim_start().len() + 5) as i32)
        {
            buffer.apply_tag_by_name("done", &from, &end);
        }
    }
    let spans = if preview {
        md::inline_spans(line, 0)
    } else {
        md::line_spans(line, kind)
    };
    for span in spans {
        let name = match span.style {
            Style::Bold => "bold",
            Style::Italic => "italic",
            Style::Strike => "strike",
            Style::Code => "code",
            Style::Highlight => "highlight",
            Style::Link => "link",
            Style::Url => "url",
            Style::Wiki => "wiki",
            Style::Tag => "hashtag",
            Style::Mark if preview => "invisible",
            Style::Mark => "mark",
        };
        if let (Some(a), Some(b)) = (
            buffer.iter_at_line_index(number, span.start as i32),
            buffer.iter_at_line_index(number, span.end.min(line.len()) as i32),
        ) {
            buffer.apply_tag_by_name(name, &a, &b);
        }
    }
}

#[cfg(debug_assertions)]
impl Editor {


    /// Opens the "more" menu or the reminder popover.
    pub(super) fn debug_popup(&self, which: &str) {
        match which {
            "more" => self.more.popup(),
            "remind" => self.reminder_button.emit_clicked(),
            _ => self.more.popdown(),
        }
    }

    /// "FROM-TO": selects those chars and shows the floating toolbar.
    pub(super) fn debug_select(&self, range: &str) {
        let buffer = self.body.buffer();
        if let Some((a, b)) = range
            .split_once('-')
            .and_then(|(a, b)| Some((a.parse::<i32>().ok()?, b.parse::<i32>().ok()?)))
        {
            buffer.select_range(&buffer.iter_at_offset(a), &buffer.iter_at_offset(b));
            self.force_float.set(a != b);
            self.update_float_for(true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(body: &str) -> Note {
        serde_json::from_value(serde_json::json!({
            "id": "n1", "title": "T", "body": body, "created": 0, "modified": 5
        }))
        .unwrap()
    }

    fn editor() -> Rc<Editor> {
        let resources = crate::load_resources().expect("the bundled resources");
        gtk::gio::resources_register(&resources);
        Editor::new()
    }

    fn tagged(editor: &Editor, name: &str, offset: i32) -> bool {
        let buffer = editor.body.buffer();
        buffer
            .tag_table()
            .lookup(name)
            .is_some_and(|tag| buffer.iter_at_offset(offset).has_tag(&tag))
    }

    /// The text is styled as Markdown as it loads, and edits restyle only what
    /// changed; a huge note is left as plain text with a notice.
    #[test]
    fn markdown_is_styled_live_and_a_huge_note_stays_plain() {
        crate::test_display::run(|| {
            let editor = editor();
            editor.load(Some(&note("# Head\nsome **bold** and #tag\n- [x] done")));
            assert!(tagged(&editor, "h1", 2));
            assert!(tagged(&editor, "bold", 15));
            assert!(tagged(&editor, "mark", 12), "the stars are marks");
            assert!(tagged(&editor, "hashtag", 26));
            assert!(tagged(&editor, "done", 37));
            // Typing turns the next line into a heading.
            let buffer = editor.body.buffer();
            let mut end = buffer.end_iter();
            buffer.insert(&mut end, "\n## Later");
            assert!(tagged(&editor, "h2", buffer.char_count() - 2));
            assert!(!editor.plain.get());
            // A note over the limit gets no styling at all.
            let huge = "word **x**\n".repeat(md::STYLE_LIMIT / 10);
            editor.load(Some(&note(&huge)));
            assert!(editor.plain.get());
            assert!(!tagged(&editor, "bold", 8));
            assert!(editor.meta.label().contains("plain text"));
        });
    }

    /// The preview shows the words without their marks, and a toggled box in
    /// it changes the note's text.
    #[test]
    fn the_preview_hides_marks_and_toggles_checkboxes() {
        crate::test_display::run(|| {
            let editor = editor();
            editor.load(Some(&note("**hi** there\n- [ ] one")));
            editor.set_preview(true);
            let buffer = editor.preview.buffer();
            let all = buffer.text(&buffer.start_iter(), &buffer.end_iter(), true);
            assert_eq!(all, "**hi** there\n☐  one");
            assert!(tagged_in(&buffer, "invisible", 0));
            assert!(tagged_in(&buffer, "bold", 3));
            let flipped = md::toggle_task_in(&editor.text(), 1).unwrap();
            editor.set_text_from(&flipped);
            editor.render_preview();
            let all = buffer.text(&buffer.start_iter(), &buffer.end_iter(), true);
            assert!(all.ends_with("☑  one"));
        });
    }

    fn tagged_in(buffer: &gtk::TextBuffer, name: &str, offset: i32) -> bool {
        buffer
            .tag_table()
            .lookup(name)
            .is_some_and(|tag| buffer.iter_at_offset(offset).has_tag(&tag))
    }
}
