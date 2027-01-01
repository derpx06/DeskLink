//! The note editor of the Notes page: a big title, a small toolbar and the
//! note edited in its rendered form. The text is plain Markdown (what is
//! saved and synced is what is typed); its marks are hidden except on the
//! line the cursor is on, so headings look like headings, bold bold, and a
//! `- [ ]` line is a real checkbox. Nothing is executed or fetched: it only
//! styles text.
//!
//! Sibling edges: `notes` (the page that owns it), `notes_md` (the logic),
//! `notes_local` (colour, this computer only), `notes_reminder(_ui)`.

use std::cell::{Cell, RefCell};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gdk, glib};

mod att;

use super::notes_md::{self as md, Block, Edit, LineKind, Style};
use super::notes_page::{self as page, Options};
use super::notes_reminder as reminder;
use super::toast_from;
use super::ui_kit;
use crate::device_links::notes::{self, Note};
use crate::present::notes::note_text;

/// Saved this long after the last keystroke.
const SAVE_AFTER: Duration = Duration::from_millis(400);
/// Styling gets this long per slice, so typing stays under a frame.
const SLICE: Duration = Duration::from_millis(6);
const TEXT_WIDTH: i32 = 720;
/// The room (px) between lines. Always above a line, never below: GTK ends the
/// program when the pointer is in the room below a line with hidden text
/// (`gtk_text_iter_set_visible_line_index` counts the hidden bytes twice).
pub(super) const LINE_GAP: i32 = 3;
/// The keys a note has with Ctrl that the window has too: Find, a link, the
/// three headings.
const ASKED_FIRST: [gdk::Key; 5] = [
    gdk::Key::f,
    gdk::Key::k,
    gdk::Key::_1,
    gdk::Key::_2,
    gdk::Key::_3,
];
/// The room (px) a rendered list line leaves for its box or dot, and how much
/// further in each level of nesting goes.
const MARKER_ROOM: i32 = 26;
const STEP: i32 = 22;
const MAX_DEPTH: usize = 3;

/// How deep a list line is nested: two spaces (or a tab) a level.
fn depth_of(line: &str) -> usize {
    let indent = &line[..line.len() - line.trim_start().len()];
    (indent
        .chars()
        .map(|c| if c == '\t' { 2 } else { 1 })
        .sum::<usize>()
        / 2)
    .min(MAX_DEPTH)
}

type EventHandler = Rc<dyn Fn(Event)>;
type Action = Box<dyn Fn(&Rc<Editor>)>;

/// What the editor tells the page.
#[derive(Debug, Clone)]
pub(super) enum Event {
    /// A `[[title]]` was followed.
    OpenTitle(String),
    /// A reminder or pin changed: the list should redraw.
    Changed,
}

pub(super) struct Editor {
    /// The whole pane (head, toolbar, title, text).
    pub(super) root: gtk::Box,
    pub(super) title: gtk::Entry,
    pub(super) body: gtk::TextView,
    pub(super) pin: gtk::ToggleButton,
    pub(super) delete: gtk::Button,
    pub(super) copy: gtk::Button,
    pub(super) duplicate: gtk::Button,
    pub(super) archive: gtk::Button,
    /// The banner of a note in the trash, with its two answers.
    trash_bar: gtk::Box,
    trash_words: gtk::Label,
    pub(super) restore: gtk::Button,
    pub(super) forever: gtk::Button,
    /// The formatting toolbar (off while the note cannot be edited).
    tools: gtk::FlowBox,
    /// "12 words · 80 characters" under the title.
    count: gtk::Label,
    outline: gtk::MenuButton,
    outline_list: gtk::Box,
    options: Rc<Options>,
    /// The column that gives the text its width, the icon before the title,
    /// the cover band above it.
    clamp: adw::Clamp,
    icon_label: gtk::Label,
    cover: gtk::Box,
    /// The list shows the quick-insert items, not note links.
    completing_slash: Cell<bool>,
    /// The text column's width (a page option).
    text_width: Cell<i32>,
    /// "Saving…", "Saved": where the autosave stands.
    pub(super) saved: gtk::Label,
    pub(super) stack: gtk::Stack,
    pub(super) back: gtk::Button,
    chips: gtk::Box,
    reminder_button: gtk::Button,
    style_label: gtk::Label,
    style_menu: gtk::MenuButton,
    more: gtk::MenuButton,
    complete: gtk::ListBox,
    complete_box: gtk::Box,
    find: Find,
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
    plain: Cell<bool>,
    /// Where the caret was last (line, byte in it), to tell which way it moved.
    last_caret: Cell<(i32, i32)>,
    caret_pending: Cell<bool>,
    /// The caret is being moved off a mark by us.
    fixing: Cell<bool>,
    bold: gtk::ToggleButton,
    italic: gtk::ToggleButton,
    bullet: gtk::ToggleButton,
    check: gtk::ToggleButton,
    /// The checkboxes drawn over the `[ ]` of the task lines.
    checks: RefCell<Vec<(gtk::CheckButton, Rc<Cell<i32>>)>>,
    /// The margin that centres the text column (px), and what the tags add to it.
    side: Cell<i32>,
    /// Setting a box from the text, not the person ticking it.
    syncing: Cell<bool>,
    /// The dots drawn at the bullet lines.
    dots: RefCell<Vec<gtk::Label>>,
    checks_timer: RefCell<Option<glib::SourceId>>,
    /// The attachment cards, the status line and what keeps them current.
    att: att::State,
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
    code_bg: gdk::RGBA,
    quote_bg: gdk::RGBA,
    find_bg: gdk::RGBA,
    /// The `==highlight==` background.
    hl_bg: gdk::RGBA,
    /// The inline colours, in the order of [`md::COLOURS`].
    colours: [gdk::RGBA; 6],
}

impl Default for Look {
    fn default() -> Self {
        let none = gdk::RGBA::new(0.0, 0.0, 0.0, 0.0);
        Self {
            dim: none,
            accent: none,
            code_bg: none,
            quote_bg: none,
            find_bg: none,
            hl_bg: none,
            colours: [none; 6],
        }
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

/// A toolbar button: a symbolic icon, `name` read out and shown on hover.
fn tool(icon: &str, name: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .icon_name(icon)
        .tooltip_text(name)
        .focus_on_click(false)
        .css_classes(["dl-fmt"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(
        name.split(" (").next().unwrap_or(name),
    )]);
    button
}

/// The words the Text style menu shows for a line.
fn style_words(kind: LineKind) -> &'static str {
    match kind {
        LineKind::Heading(1) => "Title",
        LineKind::Heading(2) => "Heading",
        LineKind::Heading(_) => "Subheading",
        _ => "Text",
    }
}

/// A toolbar button with a few styled letters (Pango markup) for its face.
fn text_tool(markup: &str, name: &str) -> gtk::Button {
    let face = gtk::Label::new(None);
    face.set_markup(markup);
    let button = gtk::Button::builder()
        .child(&face)
        .tooltip_text(name)
        .focus_on_click(false)
        .css_classes(["dl-fmt"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(
        name.split(" (").next().unwrap_or(name),
    )]);
    button
}

/// A toolbar toggle: pressed while the caret is in what it applies.
fn tool_toggle(icon: &str, name: &str) -> gtk::ToggleButton {
    let button = gtk::ToggleButton::builder()
        .icon_name(icon)
        .tooltip_text(name)
        .focus_on_click(false)
        .css_classes(["dl-fmt"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(
        name.split(" (").next().unwrap_or(name),
    )]);
    button
}

/// Where the last word of a title starts (a byte index), when there is more
/// than one word.
fn last_word_start(title: &str) -> Option<usize> {
    let title = title.trim_end();
    let at = title.rfind(char::is_whitespace)?;
    let space = title[at..].chars().next().map_or(1, char::len_utf8);
    (at + space < title.len()).then_some(at + space)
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

impl Editor {
    pub(super) fn new() -> Rc<Self> {
        let title = gtk::Entry::builder()
            .placeholder_text("Untitled")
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
        let delete = popover_item("Move to trash");
        let duplicate = popover_item("Duplicate");
        let archive = popover_item("Archive");
        let trash_words = gtk::Label::builder()
            .xalign(0.0)
            .hexpand(true)
            .wrap(true)
            .css_classes(["dl-secondary"])
            .build();
        let restore = ui_kit::button(ui_kit::ButtonKind::Text, "Restore", None);
        let forever = ui_kit::button(ui_kit::ButtonKind::Text, "Delete forever", None);
        let trash_bar = gtk::Box::builder()
            .spacing(8)
            .visible(false)
            .css_classes(["dl-trash-bar"])
            .build();
        for widget in [
            trash_words.upcast_ref::<gtk::Widget>(),
            restore.upcast_ref(),
            forever.upcast_ref(),
        ] {
            trash_bar.append(widget);
        }
        delete.add_css_class("destructive-action");
        let back = ui_kit::icon_button("desklink-arrow-back-symbolic", "Back to notes");
        back.set_valign(gtk::Align::Center);
        let saved = gtk::Label::builder()
            .css_classes(["dl-saved", "dl-micro"])
            .valign(gtk::Align::Center)
            .hexpand(true)
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .accessible_role(gtk::AccessibleRole::Status)
            .build();
        let reminder_button = gtk::Button::builder()
            .icon_name("desklink-notifications-symbolic")
            .tooltip_text("Reminder")
            .valign(gtk::Align::Center)
            .css_classes(["dl-icon-btn"])
            .build();
        reminder_button.update_property(&[gtk::accessible::Property::Label("Reminder")]);
        let more = gtk::MenuButton::builder()
            .icon_name("desklink-more-vert-symbolic")
            .tooltip_text("More")
            .valign(gtk::Align::Center)
            .css_classes(["dl-icon-btn"])
            .build();
        more.update_property(&[gtk::accessible::Property::Label("More actions")]);
        let chips = gtk::Box::builder().spacing(6).build();
        let att = att::State::new();
        let att_row = att.row.clone();
        let meta_count = gtk::Label::builder()
            .css_classes(["dl-secondary", "dl-when"])
            .xalign(0.0)
            .margin_start(2)
            .build();
        let outline = gtk::MenuButton::builder()
            .icon_name("desklink-view-list-symbolic")
            .tooltip_text("Outline")
            .valign(gtk::Align::Center)
            .css_classes(["dl-icon-btn"])
            .build();
        outline.update_property(&[gtk::accessible::Property::Label("Outline")]);
        let outline_list = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(2)
            .width_request(240)
            .build();
        let outline_pop = gtk::Popover::new();
        outline_pop.set_child(Some(&outline_list));
        outline.set_popover(Some(&outline_pop));
        let options = Options::new();
        let icon_label = gtk::Label::builder()
            .css_classes(["note-icon"])
            .visible(false)
            .build();
        let cover = gtk::Box::builder()
            .visible(false)
            .css_classes(["dl-cover"])
            .build();

        // The toolbar wraps onto a second row rather than clip.
        let toolbar = gtk::FlowBox::builder()
            .halign(gtk::Align::Center)
            .selection_mode(gtk::SelectionMode::None)
            .homogeneous(false)
            .max_children_per_line(30)
            .column_spacing(2)
            .row_spacing(2)
            .activate_on_single_click(false)
            .css_classes(["dl-md-toolbar"])
            .build();
        toolbar.update_property(&[gtk::accessible::Property::Label("Formatting")]);
        let style_label = gtk::Label::new(Some("Text"));
        let style_face = gtk::Box::builder().spacing(6).build();
        style_face.append(&gtk::Image::from_icon_name("desklink-format-size-symbolic"));
        style_face.append(&style_label);
        style_face.append(&gtk::Image::from_icon_name("desklink-expand-more-symbolic"));
        let style_menu = gtk::MenuButton::builder()
            .child(&style_face)
            .tooltip_text("Text style")
            .focus_on_click(false)
            .css_classes(["dl-fmt", "dl-fmt-menu"])
            .build();
        style_menu.update_property(&[gtk::accessible::Property::Label("Text style")]);

        let bold = tool_toggle("desklink-format-bold-symbolic", "Bold (Ctrl+B)");
        let italic = tool_toggle("desklink-format-italic-symbolic", "Italic (Ctrl+I)");
        let bullet = tool_toggle(
            "desklink-format-list-bulleted-symbolic",
            "Bullet list (Ctrl+Shift+8)",
        );
        let check = tool_toggle("desklink-checklist-symbolic", "Checklist (Ctrl+Shift+9)");
        let body = gtk::TextView::builder()
            .wrap_mode(gtk::WrapMode::WordChar)
            .left_margin(20)
            .right_margin(20)
            .top_margin(8 - LINE_GAP)
            .bottom_margin(96)
            .pixels_above_lines(LINE_GAP)
            .vexpand(true)
            .css_classes(["note-body"])
            .build();
        body.update_property(&[gtk::accessible::Property::Label("Note text")]);
        let edit_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&body)
            .build();

        // Find and replace (Ctrl+F).
        let find_entry = ui_kit::search::search_entry("Find in note");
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
        let prev = tool("desklink-arrow-upward-symbolic", "Previous match");
        let next = tool("desklink-arrow-downward-symbolic", "Next match");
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

        // The probes the styling reads its colours from.
        let probes = gtk::Box::builder().height_request(0).build();
        probes.set_visible(true);
        for class in [
            "dl-md-p-dim",
            "dl-md-p-accent",
            "dl-md-p-code-bg",
            "dl-md-p-quote-bg",
            "dl-md-p-find-bg",
            "dl-md-p-hl",
            "dl-md-p-c-red",
            "dl-md-p-c-orange",
            "dl-md-p-c-yellow",
            "dl-md-p-c-green",
            "dl-md-p-c-blue",
            "dl-md-p-c-purple",
        ] {
            probes.append(&probe(class));
        }

        // The head: back and the autosave state on the left, the bell, pin
        // and menu on the right.
        let head = gtk::Box::builder()
            .spacing(4)
            .margin_start(20)
            .margin_end(16)
            .margin_top(8)
            .build();
        head.append(&back);
        head.append(&saved);
        for widget in [
            outline.upcast_ref::<gtk::Widget>(),
            options.button.upcast_ref(),
            reminder_button.upcast_ref(),
            pin.upcast_ref(),
            more.upcast_ref(),
        ] {
            head.append(widget);
        }
        let top = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .build();
        let title_row = gtk::Box::builder().spacing(8).build();
        title_row.append(&icon_label);
        title_row.append(&title);
        top.append(&trash_bar);
        top.append(&find_bar);
        top.append(&title_row);
        top.append(&meta_count);
        top.append(&chips);
        top.append(&att_row);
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
        column.append(&cover);
        column.append(&clamp);
        // The formatting bar floats over the foot of the text, as the canvas has it.
        let edit_area = gtk::Overlay::builder()
            .child(&edit_scroll)
            .vexpand(true)
            .build();
        toolbar.set_valign(gtk::Align::End);
        toolbar.set_margin_bottom(24);
        toolbar.set_margin_start(8);
        toolbar.set_margin_end(8);
        edit_area.add_overlay(&toolbar);
        column.append(&edit_area);
        column.append(&probes);
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        root.append(&column);

        let stack = gtk::Stack::builder()
            .transition_type(gtk::StackTransitionType::Crossfade)
            .build();
        let editor = Rc::new(Self {
            root,
            title,
            body,
            pin,
            delete,
            copy,
            duplicate,
            archive,
            trash_bar,
            trash_words,
            restore,
            forever,
            tools: toolbar.clone(),
            count: meta_count,
            outline,
            outline_list,
            options,
            clamp,
            icon_label,
            cover,
            completing_slash: Cell::new(false),
            text_width: Cell::new(TEXT_WIDTH),
            saved,
            stack,
            back,
            chips,
            reminder_button,
            style_label,
            style_menu,
            more,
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
            plain: Cell::new(false),
            last_caret: Cell::new((0, 0)),
            caret_pending: Cell::new(false),
            fixing: Cell::new(false),
            bold,
            italic,
            bullet,
            check,
            checks: RefCell::new(Vec::new()),
            side: Cell::new(20),
            syncing: Cell::new(false),
            dots: RefCell::new(Vec::new()),
            checks_timer: RefCell::new(None),
            att,
        });
        editor.build_toolbar(&toolbar);
        editor.connect_options();
        editor.connect_outline();
        editor.build_menus();
        editor.connect_reminder();
        editor.build_find(&prev, &next, &one, &all, &close);
        editor.connect_text();
        editor.connect_keys();
        editor.connect_look();
        editor.connect_atts();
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

    /// The title's last word in italics and the accent, as the canvas draws
    /// a hero line (a one-word title stays plain).
    fn style_title(&self) {
        use gtk::pango;
        let text = self.title.text();
        let list = pango::AttrList::new();
        if let Some(at) = last_word_start(&text) {
            let mut italic = pango::AttrInt::new_style(pango::Style::Italic);
            italic.set_start_index(at as u32);
            list.insert(italic);
            let accent = self.look.borrow().accent;
            if accent.alpha() > 0.0 {
                let channel = |value: f32| (value * 65535.0) as u16;
                let mut colour = pango::AttrColor::new_foreground(
                    channel(accent.red()),
                    channel(accent.green()),
                    channel(accent.blue()),
                );
                colour.set_start_index(at as u32);
                list.insert(colour);
            }
        }
        self.title.set_attributes(&list);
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
            code_bg: find("dl-md-p-code-bg"),
            quote_bg: find("dl-md-p-quote-bg"),
            find_bg: find("dl-md-p-find-bg"),
            hl_bg: find("dl-md-p-hl"),
            colours: md::COLOURS.map(|name| find(&format!("dl-md-p-c-{name}"))),
        };
        self.look.replace(look);
        self.style_title();
        self.ensure_tags(&self.body.buffer(), self.side.get());
    }

    /// Creates the styling tags of `buffer` (once) and gives them the colours.
    fn ensure_tags(&self, buffer: &gtk::TextBuffer, side: i32) {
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
            tag.set_pixels_above_lines(LINE_GAP + if level < 3 { 10 } else { 4 });
        }
        let quote = tag("quote");
        quote.set_paragraph_background_rgba(Some(&look.quote_bg));
        quote.set_left_margin(side + 14);
        quote.set_pixels_above_lines(LINE_GAP + 2);
        let block = tag("codeblock");
        block.set_family(Some("monospace"));
        block.set_paragraph_background_rgba(Some(&look.code_bg));
        block.set_left_margin(side + 12);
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
        for name in ["link", "url", "wiki"] {
            let tag = tag(name);
            tag.set_foreground_rgba(Some(&look.accent));
            tag.set_underline(gtk::pango::Underline::Single);
        }
        let done = tag("done");
        done.set_strikethrough(true);
        done.set_foreground_rgba(Some(&look.dim));
        tag("mark").set_foreground_rgba(Some(&look.dim));
        // A list line rendered: its marker is hidden and a widget (a box or a
        // dot) sits in the room the margin leaves, a step further in per level.
        for depth in 0..=MAX_DEPTH {
            tag(&format!("list{depth}")).set_left_margin(side + MARKER_ROOM + STEP * depth as i32);
        }
        tag("invisible").set_invisible(true);
        let found = tag("find");
        found.set_background_rgba(Some(&look.find_bg));
        tag("underline").set_underline(gtk::pango::Underline::Single);
        tag("hl").set_background_rgba(Some(&look.hl_bg));
        for (name, colour) in md::COLOURS.iter().zip(look.colours) {
            tag(&format!("c-{name}")).set_foreground_rgba(Some(&colour));
        }
        let callout = tag("callout");
        callout.set_paragraph_background_rgba(Some(&look.quote_bg));
        callout.set_left_margin(side + 14);
        callout.set_pixels_above_lines(LINE_GAP + 2);
        tag("summary").set_weight(700);
    }

    // ── Loading and saving ─────────────────────────────────────────────────

    pub(super) fn load(self: &Rc<Self>, note: Option<&Note>) {
        self.cancel_save();
        self.dirty.set(false);
        self.saved.set_label("");
        self.loading.set(true);
        self.complete_box.set_visible(false);
        match note {
            Some(note) => {
                self.saved.set_label(&saved_words(
                    crate::device_links::desk_features::ready_devices().len(),
                ));
                self.title.set_text(&note.title);
                let buffer = self.body.buffer();
                buffer.begin_irreversible_action();
                buffer.set_text(&note.body);
                buffer.end_irreversible_action();
                buffer.place_cursor(&buffer.start_iter());
                self.pin.set_active(note.pinned);
                self.sync_meta(Some(note));
                self.open.replace(Some((note.id.clone(), note.modified)));
                att::set_entries(Some(note));
                self.stack.set_visible_child_name("editor");
            }
            None => {
                self.sync_meta(None);
                self.open.replace(None);
                att::set_entries(None);
                self.stack.set_visible_child_name("none");
            }
        }
        self.sigs.borrow_mut().clear();
        self.snapshot.replace(None);
        self.work.set(None);
        self.ensure_tags(&self.body.buffer(), self.side.get());
        // Before the restyle, which finds them again in this note.
        self.find.matches.borrow_mut().clear();
        self.restyle();
        self.loading.set(false);
        self.refresh_chips();
        self.sync_share();
        self.refresh_atts();
    }

    /// What the note's meta shows: the trash banner, the page options.
    pub(super) fn sync_meta(self: &Rc<Self>, note: Option<&Note>) {
        self.set_trashed(note);
        self.options.show(note);
        let look = page::look_of(&note.cloned().unwrap_or_default());
        self.icon_label.set_label(&look.icon);
        self.icon_label.set_visible(!look.icon.is_empty());
        for class in ["note-font-serif", "note-font-mono", "note-small"] {
            self.body.remove_css_class(class);
        }
        if let Some(class) = look.font_class {
            self.body.add_css_class(class);
        }
        if look.small {
            self.body.add_css_class("note-small");
        }
        for name in page::COVERS {
            self.cover.remove_css_class(&format!("dl-cover-{name}"));
        }
        self.cover.set_visible(look.cover.is_some());
        if let Some(cover) = look.cover {
            self.cover.add_css_class(&format!("dl-cover-{cover}"));
        }
        self.clamp.set_maximum_size(look.width);
        self.clamp.set_tightening_threshold(look.width);
        if self.text_width.replace(look.width) != look.width {
            self.side.set(-1);
            self.fit_margins(self.body.width());
        }
        // The boxes, dots and attachments sit at the text's margin and its
        // lines: a width or a font that moves them moves these too.
        self.sync_checks_soon();
    }

    /// The options write meta fields of the open note; they sync like any.
    fn connect_options(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.options.connect(move |field, value| {
            let Some(editor) = weak.upgrade() else { return };
            let open = editor.open.borrow().clone();
            let Some((id, _)) = open else { return };
            match notes::set_field(&id, field, value) {
                Ok(()) => {
                    if let Some(note) = notes::note(&id) {
                        editor.sync_meta(Some(&note));
                    }
                    editor.emit(Event::Changed);
                }
                Err(error) => toast_from(&editor.body, &error),
            }
        });
    }

    /// The outline lists the headings when it opens.
    fn connect_outline(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.outline
            .connect_notify_local(Some("active"), move |button, _| {
                let Some(editor) = weak.upgrade() else { return };
                if !button.is_active() {
                    return;
                }
                while let Some(child) = editor.outline_list.first_child() {
                    editor.outline_list.remove(&child);
                }
                let headings = md::outline(&editor.text());
                if headings.is_empty() {
                    editor.outline_list.append(
                        &gtk::Label::builder()
                            .label("No headings yet")
                            .css_classes(["dl-secondary"])
                            .margin_top(8)
                            .margin_bottom(8)
                            .build(),
                    );
                }
                for (line, level, words) in headings {
                    let item = popover_item(&words);
                    item.set_margin_start(12 * (i32::from(level) - 1));
                    let weak = Rc::downgrade(&editor);
                    let pop = editor.outline.popover();
                    item.connect_clicked(move |_| {
                        if let Some(pop) = &pop {
                            pop.popdown();
                        }
                        if let Some(editor) = weak.upgrade() {
                            editor.goto_line(line);
                        }
                    });
                    editor.outline_list.append(&item);
                }
            });
    }

    /// A note in the trash is shown read-only with its banner; any other is
    /// editable. Also the archive item's words.
    pub(super) fn set_trashed(&self, note: Option<&Note>) {
        let trashed = note.is_some_and(Note::is_trashed);
        self.trash_bar.set_visible(trashed);
        if let Some(note) = note.filter(|n| n.is_trashed()) {
            let left = notes::trash_days_left(note, glib::real_time() / 1000);
            self.trash_words.set_label(&format!(
                "In the trash. It is deleted for good in {left} {}.",
                if left == 1 { "day" } else { "days" }
            ));
        }
        self.title.set_editable(!trashed);
        self.body.set_editable(!trashed);
        self.tools.set_sensitive(!trashed);
        self.find.replace.set_sensitive(!trashed);
        self.pin.set_sensitive(!trashed);
        self.reminder_button.set_sensitive(!trashed);
        self.delete.set_visible(!trashed);
        self.archive.set_visible(!trashed);
        self.duplicate.set_visible(!trashed);
        self.archive
            .set_label(if note.is_some_and(Note::is_archived) {
                "Unarchive"
            } else {
                "Archive"
            });
    }

    /// The note as text to copy: its title, a blank line, its words.
    pub(super) fn words(&self) -> String {
        note_text(&self.title.text(), &att::without_refs(&self.text()))
    }

    pub(super) fn text(&self) -> String {
        let buffer = self.body.buffer();
        buffer
            .text(&buffer.start_iter(), &buffer.end_iter(), true)
            .to_string()
    }

    /// Copy is for a note with words; the count follows.
    pub(super) fn sync_share(&self) {
        let (words, chars) = md::counts(&att::without_refs(&self.text()));
        self.count.set_label(&format!(
            "{words} {} \u{b7} {chars} {}",
            if words == 1 { "word" } else { "words" },
            if chars == 1 {
                "character"
            } else {
                "characters"
            },
        ));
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
            // Attachments whose last reference the edit removed are removed
            // from the manifest (the blob stays for its 7-day grace); ones whose
            // reference came back (an undo, a paste) are brought back.
            let (gone, back) = notes::body_changes(&note.body, &body);
            let now = notes::now_for_edits();
            note.title = title;
            note.body = body;
            note.pinned = pinned;
            notes::tombstone_in(note, &gone, now);
            notes::revive_in(note, &back, now);
        }) {
            // The version this save left, read in the same step as the save: one
            // read afterwards could be a phone's edit that landed in between.
            Ok(Some(modified)) => {
                self.dirty.set(false);
                self.open.replace(Some((id, modified)));
                self.saved.set_label(&saved_words(
                    crate::device_links::desk_features::ready_devices().len(),
                ));
            }
            // Nothing to save (the text is what is stored).
            Ok(None) => {
                self.dirty.set(false);
                self.saved.set_label(&saved_words(
                    crate::device_links::desk_features::ready_devices().len(),
                ));
            }
            Err(error) => {
                // The text stays in the editor; nothing is thrown away.
                self.saved.set_tooltip_text(Some(&error));
                // Said once an edit: the window asks again by itself while it follows a phone.
                if self.saved.label() != "Not saved" {
                    self.saved.set_label("Not saved");
                    toast_from(&self.body, &error);
                }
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
        self.saved.set_tooltip_text(None);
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
        // Enter in the title goes on to the text.
        let body = self.body.downgrade();
        self.title.connect_activate(move |_| {
            if let Some(body) = body.upgrade() {
                let buffer = body.buffer();
                buffer.place_cursor(&buffer.start_iter());
                body.grab_focus();
            }
        });
        let weak = Rc::downgrade(self);
        self.title.connect_changed(move |_| {
            if let Some(editor) = weak.upgrade() {
                editor.style_title();
                editor.schedule_save();
            }
        });
        let weak = Rc::downgrade(self);
        self.body.buffer().connect_changed(move |_| {
            if let Some(editor) = weak.upgrade() {
                if !editor.loading.get() {
                    editor.restyle();
                    editor.update_complete();
                }
                editor.schedule_save();
            }
        });
        // The cursor moving (a key, a click or a typed character) changes
        // which line shows its marks: settled once the text is.
        let weak = Rc::downgrade(self);
        self.body
            .buffer()
            .connect_notify_local(Some("cursor-position"), move |_, _| {
                if let Some(editor) = weak.upgrade() {
                    editor.on_caret();
                }
            });
        let weak = Rc::downgrade(self);
        self.complete.connect_row_activated(move |_, row| {
            if let Some(editor) = weak.upgrade() {
                editor.accept_complete(row.widget_name().as_str());
            }
        });
        // Links: Ctrl+click.
        let click = gtk::GestureClick::builder().button(1).build();
        let weak = Rc::downgrade(self);
        click.connect_released(move |gesture, presses, x, y| {
            let Some(editor) = weak.upgrade() else { return };
            if presses != 1 {
                return;
            }
            let ctrl = gesture
                .current_event_state()
                .contains(gdk::ModifierType::CONTROL_MASK);
            editor.click_at(x, y, ctrl);
        });
        self.body.add_controller(click);
        // The boxes sit at the characters: they follow the width.
        let last = Cell::new(-1);
        let weak = Rc::downgrade(self);
        self.body.add_tick_callback(move |body, _| {
            if body.width() != last.replace(body.width()) {
                if let Some(editor) = weak.upgrade() {
                    editor.fit_margins(body.width());
                    editor.sync_checks_soon();
                }
            }
            glib::ControlFlow::Continue
        });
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
        Some(buffer.text(&start, &end, true).to_string())
    }

    fn click_at(self: &Rc<Self>, x: f64, y: f64, ctrl: bool) {
        let buffer = self.body.buffer();
        if buffer.has_selection() || !ctrl {
            return;
        }
        let Some((line, index)) = Self::line_at(&self.body, x, y) else {
            return;
        };
        let Some(text) = Self::line_text(&buffer, line) else {
            return;
        };
        if let Some(span) = md::link_at(&text, index as usize) {
            self.follow(&span);
        }
    }

    /// Flips the box of the task on `line`.
    fn toggle_task(self: &Rc<Self>, line: i32) {
        let buffer = self.body.buffer();
        let Some(text) = Self::line_text(&buffer, line) else {
            return;
        };
        if let Some(flipped) = md::toggle_task_line(&text) {
            self.replace_line(line, &text, &flipped);
        }
    }

    fn replace_line(self: &Rc<Self>, line: i32, old: &str, new: &str) {
        if !self.body.is_editable() {
            return;
        }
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

    // ── Live styling ───────────────────────────────────────────────────────

    /// The caret moved (a key, a click, a typed character). It never rests on
    /// a hidden mark: put beside it at once, so what is typed next goes where
    /// it looks. The toolbar's state follows once the text has settled.
    fn on_caret(self: &Rc<Self>) {
        if self.fixing.get() || self.loading.get() {
            return;
        }
        let buffer = self.body.buffer();
        let iter = buffer.iter_at_mark(&buffer.get_insert());
        let (line, col) = (iter.line(), iter.line_index());
        if let Some(text) = Self::line_text(&buffer, line) {
            let kind = self.kind_of(line, &text);
            let (before_line, before_col) = self.last_caret.get();
            let left = before_line == line && col < before_col;
            let fixed = md::fix_caret(&text, kind, col as usize, left) as i32;
            if fixed != col {
                self.fixing.set(true);
                let leaving = left
                    && line > 0
                    && md::at_block_start(&text, kind, before_col as usize)
                    && col < md::prefix_len(&text, kind) as i32;
                let to = if leaving {
                    // Left of a block's first word: the end of the line above.
                    buffer.iter_at_line(line - 1).map(|mut up| {
                        if !up.ends_line() {
                            up.forward_to_line_end();
                        }
                        up
                    })
                } else {
                    buffer.iter_at_line_index(line, fixed)
                };
                if let Some(to) = to {
                    buffer.move_mark(&buffer.get_insert(), &to);
                    self.last_caret.set((to.line(), to.line_index()));
                }
                self.fixing.set(false);
            } else {
                self.last_caret.set((line, col));
            }
        }
        self.caret_moved();
    }

    /// The kind of buffer line `line` whose text is `text`: what the last
    /// styling knew of it if that is still the line (a fence makes lines
    /// code), else read from the line.
    fn kind_of(&self, line: i32, text: &str) -> LineKind {
        let snapshot = self.snapshot.borrow();
        if let Some((all, kinds)) = snapshot.as_ref() {
            if all.split('\n').nth(line as usize) == Some(text) {
                if let Some(kind) = kinds.get(line as usize) {
                    return *kind;
                }
            }
        }
        md::classify(text)
    }

    /// The toolbar's state after the caret or the text moved.
    fn caret_moved(self: &Rc<Self>) {
        if self.caret_pending.replace(true) {
            return;
        }
        let weak = Rc::downgrade(self);
        glib::idle_add_local_once(move || {
            let Some(editor) = weak.upgrade() else { return };
            editor.caret_pending.set(false);
            editor.refresh_caret();
        });
    }

    fn refresh_caret(self: &Rc<Self>) {
        let buffer = self.body.buffer();
        let iter = buffer.iter_at_mark(&buffer.get_insert());
        let text = Self::line_text(&buffer, iter.line()).unwrap_or_default();
        let kind = self.kind_of(iter.line(), &text);
        self.style_label.set_label(style_words(kind));
        let (bold, italic) = md::inline_state(&text, kind, iter.line_index() as usize);
        self.bold.set_active(bold);
        self.italic.set_active(italic);
        self.bullet.set_active(kind == LineKind::Bullet);
        self.check.set_active(matches!(kind, LineKind::Task { .. }));
    }

    /// Restyles what changed: the lines whose text or kind differ from what
    /// was styled last. A slice of it now, the rest between frames.
    fn restyle(self: &Rc<Self>) {
        let buffer = self.body.buffer();
        let text = buffer
            .text(&buffer.start_iter(), &buffer.end_iter(), true)
            .to_string();
        if text.len() > md::STYLE_LIMIT {
            if !self.plain.replace(true) {
                buffer.remove_all_tags(&buffer.start_iter(), &buffer.end_iter());
            }
            self.sigs.borrow_mut().clear();
            self.snapshot.replace(None);
            self.clear_checks();
            self.hide_atts();
            return;
        }
        if self.plain.replace(false) {
            self.sigs.borrow_mut().clear();
        }
        let kinds = md::line_kinds(&text);
        let new: Vec<u64> = text
            .split('\n')
            .zip(&kinds)
            .map(|(line, kind)| hash_of(line, *kind) ^ att::state_key(line))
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
        self.sync_checks_soon();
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
            style_line(&buffer, at as i32, lines[at], kinds[at], Mode::Live);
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
            self.sync_checks_soon();
            if self.find.bar.reveals_child() {
                self.refresh_find(false);
            }
        }
    }

    /// Centres the text column: the same left edge as the title above (a
    /// clamp of the text width with 20 px beside it). A tag's margin replaces
    /// the view's, so the margins of the tags that indent follow it.
    fn fit_margins(&self, width: i32) {
        let side = ((width - self.text_width.get()) / 2).max(20);
        if side == self.side.replace(side) {
            return;
        }
        self.body.set_left_margin(side);
        self.body.set_right_margin(side);
        self.ensure_tags(&self.body.buffer(), self.side.get());
    }

    // ── The checkboxes ─────────────────────────────────────────────────────

    fn clear_checks(&self) {
        for (check, _) in self.checks.borrow().iter() {
            check.set_visible(false);
        }
        for dot in self.dots.borrow().iter() {
            dot.set_visible(false);
        }
    }

    fn sync_checks_soon(self: &Rc<Self>) {
        if self.checks_timer.borrow().is_some() {
            return;
        }
        let weak = Rc::downgrade(self);
        let source = glib::timeout_add_local_once(Duration::from_millis(40), move || {
            if let Some(editor) = weak.upgrade() {
                editor.checks_timer.replace(None);
                editor.sync_checks();
                // GTK measures the lines a little later: once more settled.
                let weak = Rc::downgrade(&editor);
                glib::timeout_add_local_once(Duration::from_millis(260), move || {
                    if let Some(editor) = weak.upgrade() {
                        editor.sync_checks();
                    }
                });
            }
        });
        self.checks_timer.replace(Some(source));
    }

    /// A real check button on every task line, a dot on every bullet and a
    /// number on every numbered line, in the room their margin leaves. The widgets are kept and moved, not made again, so a redraw
    /// never flickers or loses one under the pointer.
    fn sync_checks(self: &Rc<Self>) {
        self.clear_checks();
        if self.plain.get() {
            self.hide_atts();
            return;
        }
        let snapshot = self.snapshot.borrow();
        let Some((text, kinds)) = snapshot.as_ref() else {
            return;
        };
        let buffer = self.body.buffer();
        let (mut boxes, mut dots) = (0, 0);
        for (number, (line, kind)) in text.split('\n').zip(kinds).enumerate() {
            if !matches!(
                kind,
                LineKind::Bullet | LineKind::Task { .. } | LineKind::Numbered
            ) {
                continue;
            }
            let prefix = md::prefix_len(line, *kind);
            let Some(at) = buffer.iter_at_line_index(number as i32, prefix as i32) else {
                continue;
            };
            let rect = self.body.iter_location(&at);
            let x = self.side.get() + STEP * depth_of(line) as i32;
            let line_height = rect.height();
            if let LineKind::Task { done } = kind {
                let y = rect.y() + (line_height - 20).max(0) / 2;
                if boxes == self.checks.borrow().len() {
                    let check = gtk::CheckButton::builder()
                        .focus_on_click(false)
                        .css_classes(["dl-note-check"])
                        .build();
                    let at_line = Rc::new(Cell::new(0));
                    let (weak, line_of) = (Rc::downgrade(self), at_line.clone());
                    check.connect_toggled(move |_| {
                        if let Some(editor) = weak.upgrade() {
                            if !editor.syncing.get() {
                                editor.toggle_task(line_of.get());
                            }
                        }
                    });
                    self.body.add_overlay(&check, x, y);
                    self.checks.borrow_mut().push((check, at_line));
                }
                let checks = self.checks.borrow();
                let (check, at_line) = &checks[boxes];
                at_line.set(number as i32);
                self.syncing.set(true);
                check.set_active(*done);
                self.syncing.set(false);
                check.update_property(&[gtk::accessible::Property::Label(if *done {
                    "Done"
                } else {
                    "Not done"
                })]);
                self.body.move_overlay(check, x, y);
                check.set_visible(true);
                boxes += 1;
            } else {
                if dots == self.dots.borrow().len() {
                    let dot = gtk::Label::builder()
                        .label("\u{2022}")
                        .css_classes(["dl-note-dot"])
                        .accessible_role(gtk::AccessibleRole::Presentation)
                        .can_target(false)
                        .build();
                    self.body.add_overlay(&dot, x, rect.y());
                    self.dots.borrow_mut().push(dot);
                }
                let dots_ref = self.dots.borrow();
                let dot = &dots_ref[dots];
                let mark = if *kind == LineKind::Numbered {
                    let indent = line.len() - line.trim_start().len();
                    let digits: String = line[indent..]
                        .chars()
                        .take_while(char::is_ascii_digit)
                        .collect();
                    format!("{digits}.")
                } else {
                    "\u{2022}".to_string()
                };
                dot.set_label(&mark);
                self.body.move_overlay(dot, x + 6, rect.y());
                dot.set_visible(true);
                dots += 1;
            }
        }
        drop(snapshot);
        self.sync_atts();
    }

    #[cfg(test)]
    fn check_count(&self) -> usize {
        self.checks
            .borrow()
            .iter()
            .filter(|(c, _)| c.is_visible())
            .count()
    }

    pub(super) fn goto_line(&self, line: usize) {
        let buffer = self.body.buffer();
        if let Some(iter) = buffer.iter_at_line(line as i32) {
            buffer.place_cursor(&iter);
            let mark = buffer.get_insert();
            self.body.scroll_to_mark(&mark, 0.1, true, 0.0, 0.2);
            self.body.grab_focus();
        }
    }

    /// The reminder as a chip under the title, and the bell lit.
    pub(super) fn refresh_chips(self: &Rc<Self>) {
        while let Some(child) = self.chips.first_child() {
            self.chips.remove(&child);
        }
        let Some((id, _)) = self.open.borrow().clone() else {
            return;
        };
        match super::notes_local::read(|l| l.reminder(&id)) {
            Some(r) => {
                let now = glib::real_time() / 1_000_000;
                let words = reminder::chip_words(
                    &r,
                    now,
                    &glib::TimeZone::local(),
                    crate::desktop_env::clock_12h(),
                );
                self.chips.append(&chip(
                    &words,
                    if reminder::overdue(&r, now) {
                        "error"
                    } else {
                        "accent"
                    },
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
        self.chips.set_visible(self.chips.first_child().is_some());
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
        // A note in the trash: read-only stops the person's typing, not this.
        if !self.body.is_editable() {
            return;
        }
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
        let edit = make(&self.text(), self.selection());
        self.apply(&edit);
        self.body.grab_focus();
    }

    fn wrap(&self, open: &'static str, close: &'static str) {
        self.edit_with(|t, s| md::toggle_wrap(t, s, open, close));
    }

    /// Asks where the chosen words lead (Ctrl+K, the link button).
    fn ask_link(self: &Rc<Self>) {
        let (address, is_link) = md::link_address(&self.text(), self.selection());
        let entry = gtk::Entry::builder()
            .text(&address)
            .placeholder_text("example.org")
            .input_purpose(gtk::InputPurpose::Url)
            .activates_default(true)
            .width_request(320)
            .build();
        entry.update_property(&[gtk::accessible::Property::Label("Address")]);
        let dialog = ui_kit::alert(Some("Link"), Some("Where the words lead."));
        dialog.set_extra_child(Some(&entry));
        dialog.add_response("cancel", "_Cancel");
        if is_link {
            dialog.add_response("remove", "_Remove link");
        }
        dialog.add_response("save", if is_link { "_Save" } else { "_Add" });
        dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("save"));
        dialog.set_close_response("cancel");
        let filled = |entry: &gtk::Entry| !entry.text().trim().is_empty();
        dialog.set_response_enabled("save", filled(&entry));
        let weak = dialog.downgrade();
        entry.connect_changed(move |entry| {
            if let Some(dialog) = weak.upgrade() {
                dialog.set_response_enabled("save", filled(entry));
            }
        });
        let (weak, field) = (Rc::downgrade(self), entry.clone());
        dialog.choose(&self.body, gtk::gio::Cancellable::NONE, move |response| {
            let Some(editor) = weak.upgrade() else { return };
            match response.as_str() {
                "save" => editor.edit_with(|t, s| md::set_link(t, s, &field.text())),
                "remove" => editor.edit_with(|t, s| md::set_link(t, s, "")),
                _ => {
                    editor.body.grab_focus();
                }
            }
        });
        entry.grab_focus();
    }

    fn block(&self, block: Block) {
        self.edit_with(|t, s| md::toggle_block(t, s, block));
    }

    fn heading(&self, level: u8) {
        self.edit_with(|t, s| md::set_heading(t, s.0, level));
    }

    fn build_toolbar(self: &Rc<Self>, toolbar: &gtk::FlowBox) {
        // The Text style menu.
        let popover = gtk::Popover::new();
        let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
        for (level, name) in [(0, "Text"), (1, "Title"), (2, "Heading"), (3, "Subheading")] {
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
        self.style_menu.set_popover(Some(&popover));
        let add = |widget: &gtk::Widget| {
            toolbar.append(widget);
            // The button takes the focus, not the box around it.
            if let Some(child) = widget.parent() {
                child.set_focusable(false);
            }
        };
        add(self.style_menu.upcast_ref());
        let toggles: [(&gtk::ToggleButton, Action); 4] = [
            (&self.bold, Box::new(|e| e.wrap("**", "**"))),
            (&self.italic, Box::new(|e| e.wrap("*", "*"))),
            (&self.bullet, Box::new(|e| e.block(Block::Bullet))),
            (&self.check, Box::new(|e| e.block(Block::Task))),
        ];
        for (button, act) in toggles {
            wire(button.upcast_ref(), self, act);
            add(button.upcast_ref());
        }
        let link = tool("desklink-link-symbolic", "Link (Ctrl+K)");
        wire(&link, self, |e| e.ask_link());
        add(link.upcast_ref());
        // Underline, strikethrough and highlight: the marks the phone writes.
        let marks: [(&str, &str, Action); 3] = [
            (
                "<u>U</u>",
                "Underline (Ctrl+U)",
                Box::new(|e| e.wrap("<u>", "</u>")),
            ),
            (
                "<s>S</s>",
                "Strikethrough (Ctrl+Shift+X)",
                Box::new(|e| e.wrap("~~", "~~")),
            ),
            (
                "H",
                "Highlight (Ctrl+Shift+H)",
                Box::new(|e| e.wrap("==", "==")),
            ),
        ];
        for (markup, name, act) in marks {
            let button = text_tool(markup, name);
            wire(&button, self, act);
            add(button.upcast_ref());
        }
        // Colour: the six names the phone has.
        let colours = gtk::Popover::new();
        let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
        for name in md::COLOURS.iter().copied().chain(["none"]) {
            let words = if name == "none" {
                "No colour".to_string()
            } else {
                let mut c = name.chars();
                c.next()
                    .map(|f| f.to_uppercase().chain(c).collect())
                    .unwrap_or_default()
            };
            let item = popover_item(&words);
            let (weak, colours) = (Rc::downgrade(self), colours.clone());
            item.connect_clicked(move |_| {
                colours.popdown();
                if let Some(editor) = weak.upgrade() {
                    let name = if name == "none" { "" } else { name };
                    editor.edit_with(|text, sel| md::set_colour(text, sel, name));
                    editor.body.grab_focus();
                }
            });
            list.append(&item);
        }
        colours.set_child(Some(&list));
        let colour = gtk::MenuButton::builder()
            .icon_name("desklink-palette-symbolic")
            .tooltip_text("Text colour")
            .focus_on_click(false)
            .popover(&colours)
            .css_classes(["dl-fmt"])
            .build();
        colour.update_property(&[gtk::accessible::Property::Label("Text colour")]);
        add(colour.upcast_ref());
        // Insert: every block the quick-insert menu (type "/" on an empty line) has.
        let blocks = gtk::Popover::new();
        let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
        for (id, title) in md::slash_items("") {
            let item = popover_item(title);
            let (weak, blocks) = (Rc::downgrade(self), blocks.clone());
            item.connect_clicked(move |_| {
                blocks.popdown();
                if let Some(editor) = weak.upgrade() {
                    editor.insert_block(id);
                }
            });
            list.append(&item);
        }
        blocks.set_child(Some(&list));
        let insert = gtk::MenuButton::builder()
            .icon_name("desklink-add-symbolic")
            .tooltip_text("Insert block (type / on an empty line)")
            .focus_on_click(false)
            .popover(&blocks)
            .css_classes(["dl-fmt"])
            .build();
        insert.update_property(&[gtk::accessible::Property::Label("Insert block")]);
        add(insert.upcast_ref());
        // Attach: pictures and files, several at once (also dropped, or pasted).
        let attach = tool(
            "desklink-upload-file-symbolic",
            "Attach pictures or files (or drop them here, or paste)",
        );
        wire(&attach, self, |e| e.choose_attachments());
        add(attach.upcast_ref());
        // The line is asked for its own tools only: a flow keeps the spacing
        // of every column it may have, which left the bar's end empty.
        toolbar.set_max_children_per_line(toolbar.observe_children().n_items().max(1));
    }

    /// Puts quick-insert block `id` at the caret.
    fn insert_block(self: &Rc<Self>, id: &str) {
        let caret = self.selection().1;
        if let Some(edit) = md::insert_block(&self.text(), caret, id) {
            self.apply(&edit);
        }
        self.body.grab_focus();
    }

    // ── Wiki link autocomplete ─────────────────────────────────────────────

    fn update_complete(self: &Rc<Self>) {
        let text = self.text();
        let caret = self.selection().1;
        let Some((_, query)) = md::wiki_query_at(&text, caret) else {
            self.update_slash(&text, caret);
            return;
        };
        self.completing_slash.set(false);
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

    /// `/word` alone on a line lists the blocks that can be inserted.
    fn update_slash(self: &Rc<Self>, text: &str, caret: usize) {
        let items = md::slash_query_at(text, caret).map(|(_, word)| md::slash_items(&word));
        while let Some(row) = self.complete.row_at_index(0) {
            self.complete.remove(&row);
        }
        let Some(items) = items.filter(|items| !items.is_empty()) else {
            self.completing_slash.set(false);
            self.complete_box.set_visible(false);
            return;
        };
        self.completing_slash.set(true);
        for (id, title) in items {
            let row = gtk::ListBoxRow::builder()
                .child(&gtk::Label::builder().label(title).xalign(0.0).build())
                .build();
            row.set_widget_name(id);
            row.update_property(&[gtk::accessible::Property::Label(title)]);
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
        if self.completing_slash.replace(false) {
            if let (Some((start, _)), Some((snippet, at))) =
                (md::slash_query_at(&text, caret), md::slash_text(title))
            {
                self.apply(&Edit {
                    start,
                    end: caret,
                    text: snippet.to_string(),
                    select: (start + at, start + at),
                });
            }
            self.complete_box.set_visible(false);
            self.body.grab_focus();
            return;
        }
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
        // Some of a note's keys are the window's too (`ASKED_FIRST`), and the
        // window's shortcuts run before any widget's: in a note they are the
        // note's. Added to the window after those, so this runs first (as
        // `hand_keys_to_terminals`).
        let (weak, done) = (Rc::downgrade(self), Cell::new(false));
        self.body.connect_realize(move |body| {
            let Some(window) = body.root().filter(|_| !done.replace(true)) else {
                return;
            };
            let keys = gtk::EventControllerKey::new();
            keys.set_propagation_phase(gtk::PropagationPhase::Capture);
            let weak = weak.clone();
            keys.connect_key_pressed(move |_, key, _, state| {
                let chord = gdk::ModifierType::CONTROL_MASK
                    | gdk::ModifierType::SHIFT_MASK
                    | gdk::ModifierType::ALT_MASK;
                let Some(editor) = weak.upgrade().filter(|_| {
                    state & chord == gdk::ModifierType::CONTROL_MASK
                        && ASKED_FIRST.contains(&key.to_lower())
                }) else {
                    return glib::Propagation::Proceed;
                };
                let focus = editor.body.root().and_then(|root| root.focus());
                let inside = focus.is_some_and(|focus| focus.is_ancestor(&editor.root));
                // Find is for the whole note, the rest for its text.
                if key.to_lower() == gdk::Key::f && inside {
                    editor.open_find();
                } else if !(editor.body.has_focus() && editor.key(key, state)) {
                    return glib::Propagation::Proceed;
                }
                glib::Propagation::Stop
            });
            window.add_controller(keys);
        });
        // Ctrl+Shift+P (pin) anywhere in the pane.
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
                gdk::Key::p | gdk::Key::P if ctrl && shift => {
                    let on = !editor.pin.is_active();
                    editor.pin.set_active(on);
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            }
        });
        self.root.add_controller(pane);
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
        if self.att_key(key, state) {
            return true;
        }
        if key == gdk::Key::Escape {
            if self.find.bar.reveals_child() {
                self.close_find();
                return true;
            }
            return false;
        }
        // Read-only: only copying is ours, the rest is the text view's.
        let copying = ctrl && !alt && !shift && key.to_lower() == gdk::Key::c;
        if !self.body.is_editable() && !copying {
            return false;
        }
        if ctrl && !alt {
            let base = key.to_lower();
            match (base, shift) {
                (gdk::Key::b, false) => self.wrap("**", "**"),
                (gdk::Key::i, false) => self.wrap("*", "*"),
                (gdk::Key::k, false) => self.ask_link(),
                (gdk::Key::u, false) => self.wrap("<u>", "</u>"),
                (gdk::Key::x, true) => self.wrap("~~", "~~"),
                (gdk::Key::h, true) => self.wrap("==", "=="),
                (gdk::Key::y, false) => self.body.buffer().redo(),
                // Files or a picture on the clipboard are attached; text pastes as ever.
                (gdk::Key::v, false) => return self.paste_attachment(),
                (gdk::Key::c | gdk::Key::x, false) => {
                    let (a, b) = self.selection();
                    if a == b {
                        return false;
                    }
                    self.body
                        .clipboard()
                        .set_text(&md::copy_text(&self.text(), (a, b)));
                    if base == gdk::Key::x {
                        self.apply(&Edit {
                            start: a.min(b),
                            end: a.max(b),
                            text: String::new(),
                            select: (a.min(b), a.min(b)),
                        });
                    }
                }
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
        let (here, collapsed) = (self.selection(), self.selection().0 == self.selection().1);
        // A card is removed as a unit, never half-deleted.
        if collapsed && matches!(key, gdk::Key::BackSpace | gdk::Key::Delete) {
            if let Some(edit) = att::delete_edit(&self.text(), here.1, key == gdk::Key::Delete) {
                self.apply(&edit);
                return true;
            }
        }
        match key {
            gdk::Key::BackSpace if collapsed => {
                if let Some(edit) = md::backspace(&self.text(), here.1) {
                    self.apply(&edit);
                    return true;
                }
                false
            }
            gdk::Key::Delete if collapsed => {
                if let Some(edit) = md::delete_forward(&self.text(), here.1) {
                    self.apply(&edit);
                    return true;
                }
                false
            }
            gdk::Key::space if collapsed && !shift => {
                if let Some(edit) = md::space_shortcut(&self.text(), here.1) {
                    self.apply(&edit);
                    return true;
                }
                false
            }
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
        let text = self.text();
        let found = outside_refs(
            &text,
            md::find_all(&text, &query, self.find.case.is_active()),
        );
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
        if matches.is_empty() || !self.body.is_editable() {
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
        list.set_width_request(200);
        list.append(&self.copy);
        list.append(&self.duplicate);
        list.append(&self.archive);
        let free = popover_item("Free attachment space");
        free.set_tooltip_text(Some(
            "Delete attachments no note uses any more, now instead of after 7 days",
        ));
        let weak = Rc::downgrade(self);
        free.connect_clicked(move |_| {
            if let Some(editor) = weak.upgrade() {
                editor.free_attachment_space();
            }
        });
        list.append(&free);
        list.append(&self.delete);
        popover.set_child(Some(&list));
        self.more.set_popover(Some(&popover));
        // Each item closes the menu.
        for item in [
            &self.copy,
            &self.duplicate,
            &self.archive,
            &free,
            &self.delete,
        ] {
            let popover = popover.clone();
            item.connect_clicked(move |_| popover.popdown());
        }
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
        self.ensure_tags(buffer, 4);
        let doc = md::preview_doc(text);
        let shown: Vec<&str> = doc.iter().map(|(line, _, _)| line.as_str()).collect();
        buffer.set_text(&shown.join("\n"));
        for (number, (line, kind, _)) in doc.iter().enumerate() {
            style_line(buffer, number as i32, line, *kind, Mode::Preview);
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

/// How a line is drawn: the rendered peek (display text, no marks) or the
/// editor (the Markdown itself, its marks hidden unless this is the line the
/// cursor is on).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Preview,
    Live,
}

/// Styles one line of `buffer` for its kind: the block's look, then the
/// inline styles.
fn style_line(buffer: &gtk::TextBuffer, number: i32, line: &str, kind: LineKind, mode: Mode) {
    let (Some(start), Some(end)) = (
        buffer.iter_at_line_index(number, 0),
        buffer.iter_at_line_index(number, line.len() as i32),
    ) else {
        return;
    };
    buffer.remove_all_tags(&start, &end);
    // An attachment's line is drawn as a card over the text: hidden here.
    if mode == Mode::Live && att::style(buffer, number, line) {
        return;
    }
    let block = match kind {
        LineKind::Heading(level) => Some(format!("h{level}")),
        LineKind::Quote => Some("quote".to_string()),
        LineKind::Callout(_) => Some("callout".to_string()),
        LineKind::Summary => Some("summary".to_string()),
        LineKind::Code | LineKind::Fence => Some("codeblock".to_string()),
        LineKind::Table => Some("table".to_string()),
        LineKind::Rule => Some("rule".to_string()),
        _ => None,
    };
    if let Some(name) = block {
        buffer.apply_tag_by_name(&name, &start, &end);
    }
    if matches!(kind, LineKind::Fence | LineKind::DetailsEdge) && mode == Mode::Live {
        buffer.apply_tag_by_name("invisible", &start, &end);
    }
    if matches!(
        kind,
        LineKind::Code | LineKind::Fence | LineKind::Table | LineKind::Rule | LineKind::DetailsEdge
    ) {
        return;
    }
    let at = |byte: usize| buffer.iter_at_line_index(number, byte.min(line.len()) as i32);
    let tag = |from: usize, to: usize, name: &str| {
        if let (Some(a), Some(b)) = (at(from), at(to)) {
            buffer.apply_tag_by_name(name, &a, &b);
        }
    };
    let prefix = md::prefix_len(line, kind);
    let indent = line.len() - line.trim_start().len();
    match mode {
        Mode::Preview => {
            if let LineKind::Task { done: true } = kind {
                tag(indent + 5, line.len(), "done");
            }
        }
        Mode::Live => {
            if let LineKind::Task { done: true } = kind {
                tag(prefix, line.len(), "done");
            }
            if prefix > 0 {
                match kind {
                    // Rendered: the marker goes, the heading or quote stays.
                    LineKind::Heading(_) | LineKind::Quote | LineKind::Callout(_) => {
                        tag(0, prefix, "invisible")
                    }
                    LineKind::Summary => {
                        tag(0, prefix, "invisible");
                        tag(line.len() - 10, line.len(), "invisible");
                    }
                    // A box, a dot or a number is drawn in the room the margin leaves.
                    LineKind::Bullet | LineKind::Task { .. } | LineKind::Numbered => {
                        tag(0, prefix, "invisible");
                        tag(0, line.len(), &format!("list{}", depth_of(line)));
                    }
                    _ => {}
                }
            }
        }
    }
    // A callout's `[!kind]` word keeps its tone (the phone's tones, as theme colours).
    if let (LineKind::Callout(n), Mode::Live) = (kind, mode) {
        let word = md::CALLOUTS[n as usize];
        let tone = ["blue", "green", "orange", "purple", "red"][n as usize];
        tag(2, 2 + word.len() + 3, &format!("c-{tone}"));
        tag(2, 2 + word.len() + 3, "bold");
    }
    let spans = md::inline_spans(line, if mode == Mode::Preview { 0 } else { prefix });
    for span in spans {
        let name = match span.style {
            Style::Bold => "bold",
            Style::Italic => "italic",
            Style::Strike => "strike",
            Style::Code => "code",
            Style::Link => "link",
            Style::Url => "url",
            Style::Wiki => "wiki",
            Style::Mark => "invisible",
            Style::Highlight => "hl",
            Style::Underline => "underline",
            Style::Colour(n) => {
                tag(
                    span.start,
                    span.end,
                    &format!("c-{}", md::COLOURS[n as usize]),
                );
                continue;
            }
            // Tags have no look of their own.
            Style::Tag => continue,
        };
        tag(span.start, span.end, name);
    }
}

#[cfg(debug_assertions)]
impl Editor {
    /// Opens the "more" menu, the Text style menu or the reminder form.
    pub(super) fn debug_popup(&self, which: &str) {
        match which {
            "more" => self.more.popup(),
            "style" => self.style_menu.popup(),
            "remind" => self.reminder_button.emit_clicked(),
            _ => {
                self.more.popdown();
                self.style_menu.popdown();
            }
        }
    }

    /// "FROM-TO": selects those chars (FROM-FROM puts the cursor there).
    pub(super) fn debug_select(&self, range: &str) {
        let buffer = self.body.buffer();
        if let Some((a, b)) = range
            .split_once('-')
            .and_then(|(a, b)| Some((a.parse::<i32>().ok()?, b.parse::<i32>().ok()?)))
        {
            self.body.grab_focus();
            buffer.select_range(&buffer.iter_at_offset(a), &buffer.iter_at_offset(b));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The title's accent word is its last: none for one word, and it
    /// survives trailing spaces and multi-byte letters.
    #[test]
    fn the_last_word_of_a_title_is_found() {
        assert_eq!(last_word_start("Meeting 2026-11-20"), Some(8));
        assert_eq!(last_word_start("Meeting"), None);
        assert_eq!(last_word_start(""), None);
        assert_eq!(last_word_start("Ideas  "), None);
        assert_eq!(last_word_start("A calmer way "), Some(9));
        assert_eq!(&"Åsa räv"["Åsa räv".len() - "räv".len()..], "räv");
        assert_eq!(last_word_start("Åsa räv"), Some("Åsa ".len()));
    }

    fn note(body: &str) -> Note {
        serde_json::from_value(serde_json::json!({
            "id": "n1", "title": "T", "body": body, "created": 0, "modified": 5
        }))
        .unwrap()
    }

    fn editor() -> Rc<Editor> {
        let resources = crate::load_resources().expect("the bundled resources");
        gtk::gio::resources_register(&resources);
        let editor = Editor::new();
        // The page puts the pane in the stack; so does a test.
        editor.stack.add_named(&editor.root, Some("editor"));
        editor
    }

    fn tagged(editor: &Editor, name: &str, offset: i32) -> bool {
        let buffer = editor.body.buffer();
        buffer
            .tag_table()
            .lookup(name)
            .is_some_and(|tag| buffer.iter_at_offset(offset).has_tag(&tag))
    }

    fn put_cursor(editor: &Rc<Editor>, offset: i32) {
        let buffer = editor.body.buffer();
        buffer.place_cursor(&buffer.iter_at_offset(offset));
        editor.refresh_caret();
    }

    /// Find and Replace never touch the hidden line behind an attachment, and
    /// Find still has its matches after another note is opened.
    #[test]
    fn replace_leaves_attachments_alone_and_find_follows_the_note() {
        crate::test_display::run(|| {
            let line = format!("![desk.png](desklink-attachment:{})", "be10".repeat(16));
            assert!(notes::parse_ref(&line).is_some());
            let editor = editor();
            editor.load(Some(&note(&format!("a desk\n{line}\ndesk b"))));
            editor.find.entry.set_text("desk");
            editor.refresh_find(true);
            assert_eq!(editor.find.matches.borrow().len(), 2);
            editor.find.replace.set_text("table");
            editor.replace_all();
            assert_eq!(editor.text(), format!("a table\n{line}\ntable b"));
            editor.find.bar.set_reveal_child(true);
            editor.load(Some(&note("one desk")));
            assert_eq!(editor.find.matches.borrow().len(), 1);
        });
    }

    /// A trashed note is read-only under its banner; restoring it (a later
    /// load) makes it editable again.
    #[test]
    fn a_trashed_note_is_read_only_with_a_banner() {
        crate::test_display::run(|| {
            let editor = editor();
            let mut trashed = note("text");
            let mut meta = notes::meta_for_test();
            meta.set("trashed", serde_json::json!(1_000), 1_000);
            trashed.meta = Some(meta);
            editor.load(Some(&trashed));
            assert!(editor.trash_bar.property::<bool>("visible") && !editor.body.is_editable());
            assert!(!editor.title.is_editable() && !editor.delete.property::<bool>("visible"));
            // DeskLink's own keys and the task boxes leave it alone too.
            trashed.body = "- [ ] milk\n".into();
            editor.load(Some(&trashed));
            let buffer = editor.body.buffer();
            buffer.place_cursor(&buffer.iter_at_offset(6));
            for (key, state) in [
                (gdk::Key::BackSpace, gdk::ModifierType::empty()),
                (gdk::Key::_1, gdk::ModifierType::CONTROL_MASK),
                (gdk::Key::b, gdk::ModifierType::CONTROL_MASK),
            ] {
                assert!(!editor.key(key, state));
            }
            editor.toggle_task(0);
            assert_eq!(editor.text(), "- [ ] milk\n");
            editor.load(Some(&note("text")));
            assert!(!editor.trash_bar.property::<bool>("visible") && editor.body.is_editable());
            assert!(editor.delete.property::<bool>("visible"));
        });
    }

    /// The phone's underline, colour, highlight, callout and toggle are drawn
    /// (marks hidden), and the page options show.
    #[test]
    fn the_phones_constructs_are_drawn_and_page_options_show() {
        crate::test_display::run(|| {
            let editor = editor();
            let body = "<u>under</u> <span data-c=\"red\">red</span> ==hl==\n> [!tip] hint\n<details>\n<summary>Why</summary>\nbecause\n</details>";
            let mut with_options = note(body);
            for (field, value) in [
                ("icon", serde_json::json!("🔥")),
                ("font", serde_json::json!("mono")),
                ("small", serde_json::json!(true)),
                ("cover", serde_json::json!("green")),
            ] {
                notes::set_field_in_test(&mut with_options, field, value);
            }
            editor.load(Some(&with_options));
            assert!(tagged(&editor, "underline", 5));
            assert!(tagged(&editor, "invisible", 0), "the <u> tag");
            assert!(tagged(&editor, "c-red", 33));
            assert!(tagged(&editor, "hl", 45));
            assert!(tagged(&editor, "callout", 60));
            assert!(tagged(&editor, "c-green", 54), "the tip's tone");
            assert!(tagged(&editor, "invisible", 66), "<details>");
            assert!(tagged(&editor, "summary", 84));
            assert_eq!(editor.text(), body, "the text is never rewritten");
            assert_eq!(editor.icon_label.label(), "🔥");
            assert!(editor.body.has_css_class("note-font-mono"));
            assert!(editor.body.has_css_class("note-small"));
            assert!(editor.cover.has_css_class("dl-cover-green"));
            let (words, chars) = md::counts(body);
            assert_eq!(
                editor.count.label(),
                format!("{words} words \u{b7} {chars} characters")
            );
            editor.load(Some(&note("plain")));
            assert!(
                !editor.body.has_css_class("note-font-mono")
                    && !editor.cover.property::<bool>("visible")
            );
        });
    }

    /// "/" alone on a line lists the blocks; Enter inserts the picked one.
    #[test]
    fn the_slash_menu_inserts_the_blocks() {
        crate::test_display::run(|| {
            let editor = editor();
            editor.load(Some(&note("intro\n")));
            let buffer = editor.body.buffer();
            buffer.place_cursor(&buffer.end_iter());
            buffer.insert_at_cursor("/div");
            assert!(
                editor.complete_box.property::<bool>("visible") && editor.completing_slash.get()
            );
            let first = editor.complete.row_at_index(0).unwrap();
            assert_eq!(first.widget_name(), "divider");
            editor.accept_complete("divider");
            assert_eq!(editor.text(), "intro\n---\n");
            assert!(!editor.complete_box.property::<bool>("visible"));
            // Not alone on its line: no menu.
            buffer.insert_at_cursor("a /x");
            assert!(!editor.completing_slash.get());
        });
    }

    /// No mark is ever drawn, on the caret's line either; the stored text is
    /// the Markdown as typed.
    #[test]
    fn no_mark_is_visible_anywhere() {
        crate::test_display::run(|| {
            let editor = editor();
            editor.load(Some(&note("# Head\nsome **bold** end\n> quoted\n1. one")));
            assert!(tagged(&editor, "h1", 2));
            assert!(tagged(&editor, "invisible", 0), "the # of the caret's line");
            assert!(tagged(&editor, "invisible", 12), "the stars");
            assert!(tagged(&editor, "bold", 14));
            assert!(tagged(&editor, "invisible", 25), "the quote mark");
            assert!(tagged(&editor, "invisible", 34), "the number");
            put_cursor(&editor, 10);
            assert!(
                tagged(&editor, "invisible", 12),
                "still, with the caret there"
            );
            assert_eq!(editor.text(), "# Head\nsome **bold** end\n> quoted\n1. one");
        });
    }

    /// The caret is moved off a hidden mark at once, so typing goes where it
    /// looks: after a block's marker, outside an inline mark's middle.
    #[test]
    fn the_caret_never_rests_inside_a_mark() {
        crate::test_display::run(|| {
            let editor = editor();
            editor.load(Some(&note("## abc\nx **b** y")));
            let at = |editor: &Rc<Editor>| {
                let buffer = editor.body.buffer();
                buffer.iter_at_mark(&buffer.get_insert()).offset()
            };
            put_cursor(&editor, 0);
            assert_eq!(at(&editor), 3, "the start of a heading is after its marker");
            put_cursor(&editor, 1);
            assert_eq!(at(&editor), 3);
            put_cursor(&editor, 10);
            assert!(
                matches!(at(&editor), 9 | 11),
                "not between the stars: {}",
                at(&editor)
            );
            // Typing there lands in the words.
            put_cursor(&editor, 0);
            let buffer = editor.body.buffer();
            buffer.insert_at_cursor("Z");
            assert_eq!(editor.text(), "## Zabc\nx **b** y");
        });
    }

    /// Backspace at the start of a bullet takes the bullet off, in the text.
    #[test]
    fn backspace_at_a_block_start_removes_its_marker() {
        crate::test_display::run(|| {
            let editor = editor();
            editor.load(Some(&note("intro\n- item")));
            put_cursor(&editor, 8);
            assert!(editor.key(gdk::Key::BackSpace, gdk::ModifierType::empty()));
            assert_eq!(editor.text(), "intro\nitem");
            // Typing `[] ` makes a checkbox line without a stray space.
            editor.load(Some(&note("[]")));
            put_cursor(&editor, 2);
            assert!(editor.key(gdk::Key::space, gdk::ModifierType::empty()));
            assert_eq!(editor.text(), "- [ ] ");
        });
    }

    /// The toolbar follows the caret: the block's name, bold and italic.
    #[test]
    fn the_toolbar_shows_what_the_caret_is_in() {
        crate::test_display::run(|| {
            let editor = editor();
            editor.load(Some(&note("## Head\na **b** *c*\n- item")));
            put_cursor(&editor, 3);
            assert_eq!(editor.style_label.label(), "Heading");
            put_cursor(&editor, 13);
            assert!(editor.bold.is_active() && !editor.italic.is_active());
            assert_eq!(editor.style_label.label(), "Text");
            put_cursor(&editor, 18);
            assert!(editor.italic.is_active() && !editor.bold.is_active());
            put_cursor(&editor, 25);
            assert!(editor.bullet.is_active());
        });
    }

    /// A task line gets a real check button; ticking it rewrites the
    /// Markdown; numbered and bullet lines get their number and dot.
    #[test]
    fn task_lines_get_real_checkboxes_that_edit_the_text() {
        crate::test_display::run(|| {
            let editor = editor();
            editor.load(Some(&note("plain\n- [ ] one\n- [x] two\n3. three\n- dot")));
            editor.sync_checks();
            assert_eq!(editor.check_count(), 2);
            assert!(tagged(&editor, "list0", 9));
            assert!(tagged(&editor, "invisible", 6));
            let labels: Vec<String> = editor
                .dots
                .borrow()
                .iter()
                .filter(|d| d.is_visible())
                .map(|d| d.label().to_string())
                .collect();
            assert_eq!(labels, ["3.", "\u{2022}"]);
            let first = editor.checks.borrow()[0].0.clone();
            first.set_active(true);
            assert_eq!(
                editor.text(),
                "plain\n- [x] one\n- [x] two\n3. three\n- dot"
            );
        });
    }

    /// Choosing a wider page moves the text's margin: the check boxes (and the
    /// attachment cards) move with it, instead of staying where the old
    /// margin left them, far to the right of their lines.
    #[test]
    fn a_page_width_change_moves_the_check_boxes_with_the_text() {
        crate::test_display::run(|| {
            let editor = editor();
            let window = gtk::Window::builder()
                .default_width(1400)
                .default_height(900)
                .build();
            window.set_child(Some(&editor.stack));
            window.present();
            let settle = || {
                let until = std::time::Instant::now() + std::time::Duration::from_millis(900);
                while std::time::Instant::now() < until {
                    glib::MainContext::default().iteration(false);
                }
            };
            let page = note("hio\n- [ ] one\n- [ ] two");
            editor.load(Some(&page));
            settle();
            let beside_text = |editor: &Rc<Editor>| {
                let (check, _) = editor.checks.borrow()[0].clone();
                let bounds = check.compute_bounds(&editor.body).expect("placed");
                let at = editor.body.buffer().iter_at_line_index(1, 6).unwrap();
                (bounds.x(), editor.body.iter_location(&at).x() as f32)
            };
            let (before_box, before_text) = beside_text(&editor);
            assert!(before_text > before_box && before_text - before_box < 80.0);
            let mut wide = page.clone();
            let mut meta = notes::meta_for_test();
            meta.set("width", serde_json::json!("wide"), 1_000);
            wide.meta = Some(meta);
            editor.sync_meta(Some(&wide));
            settle();
            let (after_box, after_text) = beside_text(&editor);
            assert_ne!(after_text, before_text, "the margin moved");
            assert!(
                after_text > after_box && after_text - after_box < 80.0,
                "the box ({after_box}) follows its line's text ({after_text})"
            );
        });
    }

    /// The pointer may be anywhere in a note: GTK ends the program ("Byte index
    /// 130 is off the end of the line") when it is in the room below a line
    /// with hidden text, so no line may have room below it.
    #[test]
    fn the_pointer_can_be_anywhere_in_a_note() {
        crate::test_display::run(|| {
            let hash = "a".repeat(64);
            let card = format!("[drop me.txt](desklink-attachment:{hash})");
            assert!(notes::parse_ref(&card).is_some());
            let body = format!(
                "# **Plan**\nx\n{card}\n\n{card}\ny\n> **q**\nz\n- [ ] **a**\n1. b\n**last**"
            );
            let editor = editor();
            let window = gtk::Window::builder()
                .default_width(900)
                .default_height(900)
                .build();
            window.set_child(Some(&editor.stack));
            window.present();
            editor.load(Some(&note(&body)));
            let peek = gtk::TextBuffer::new(None);
            editor.render_markdown(&peek, &body);
            let until = std::time::Instant::now() + std::time::Duration::from_millis(600);
            while std::time::Instant::now() < until {
                glib::MainContext::default().iteration(false);
            }
            let view = &editor.body;
            for buffer in [view.buffer(), peek] {
                view.set_buffer(Some(&buffer));
                let (top, height) = view.line_yrange(&buffer.end_iter());
                for y in 0..top + height + 200 {
                    for x in [0, 60, 200, 800] {
                        // Its answer is "outside the letters" for most; that
                        // it answers is the test.
                        let _ = view.iter_at_position(x, y);
                    }
                }
            }
        });
    }

    /// A key the note binds with Ctrl and the window binds too never reaches
    /// the note unless it is asked first.
    #[test]
    fn a_notes_keys_the_window_has_too_are_asked_first() {
        let window = crate::application::ACCELS.iter();
        let pages = crate::window::PAGE_ACCELS.iter();
        for (_, accel) in window.chain(pages) {
            let Some(name) = accel.strip_prefix("<control>") else {
                continue;
            };
            let Some(key) = gdk::Key::from_name(name) else {
                continue;
            };
            let notes = "b i u k f y v c x 1 2 3".split(' ');
            if notes.into_iter().any(|own| own == name) {
                assert!(ASKED_FIRST.contains(&key), "{accel}");
            }
        }
    }

    /// Typing `- ` makes a bullet, `# ` a heading: the marker is the text,
    /// hidden at once.
    #[test]
    fn typed_markers_become_the_rendered_block_at_once() {
        crate::test_display::run(|| {
            let editor = editor();
            editor.load(Some(&note("")));
            let buffer = editor.body.buffer();
            let mut end = buffer.end_iter();
            buffer.insert(&mut end, "## Sub\n- item\n");
            assert!(tagged(&editor, "h2", 4));
            assert!(tagged(&editor, "invisible", 0));
            assert!(tagged(&editor, "list0", 8));
            editor.sync_checks();
            assert_eq!(
                editor
                    .dots
                    .borrow()
                    .iter()
                    .filter(|d| d.is_visible())
                    .count(),
                1
            );
            assert_eq!(editor.text(), "## Sub\n- item\n");
        });
    }

    /// Nesting is a step further in a level for every two spaces, to a depth of three.
    #[test]
    fn nesting_depth_is_two_spaces_a_level() {
        assert_eq!(
            ["- a", "  - a", "    - a", "\t- a", "          - a"].map(depth_of),
            [0, 1, 2, 1, 3]
        );
    }

    /// The Text style menu names the line it is on.
    #[test]
    fn the_text_style_follows_the_line() {
        assert_eq!(
            [
                LineKind::Text,
                LineKind::Heading(1),
                LineKind::Heading(2),
                LineKind::Heading(3),
                LineKind::Heading(5)
            ]
            .map(style_words),
            ["Text", "Title", "Heading", "Subheading", "Subheading"]
        );
    }

    /// A note over the limit gets no styling and no boxes.
    #[test]
    fn a_huge_note_stays_plain() {
        crate::test_display::run(|| {
            let editor = editor();
            let huge = "word **x**\n- [ ] t\n".repeat(md::STYLE_LIMIT / 10);
            editor.load(Some(&note(&huge)));
            assert!(editor.plain.get());
            assert!(!tagged(&editor, "bold", 8));
            editor.sync_checks();
            assert_eq!(editor.check_count(), 0);
        });
    }
}

/// The matches a person can see: the line behind an attachment's card is not
/// text to find, and a Replace in it would cut the note off from its file.
fn outside_refs(text: &str, mut found: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    let mut at = 0;
    for line in text.split('\n') {
        let end = at + line.chars().count();
        if notes::parse_ref(line).is_some() {
            found.retain(|(a, b)| *b <= at || *a >= end);
        }
        at = end + 1;
    }
    found
}

/// Where the note stands, for the small line under it.
fn saved_words(ready_devices: usize) -> String {
    crate::present::notes::saved_words(ready_devices).to_string()
}

#[cfg(test)]
mod saved_words_tests {
    #[test]
    fn synced_is_said_only_with_a_device_connected() {
        assert!(super::saved_words(1).contains("synced with"));
        assert!(super::saved_words(0).contains("when your device connects"));
    }
}
