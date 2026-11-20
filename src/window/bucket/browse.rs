//! Where the Bucket page is and what is selected: the folder being browsed,
//! the tiles drawn, selection mode, toggling, ranges and select-all.
//!
//! Sibling edges: none (the parent's state types).

use super::*;

/// Where the page is and what is selected (F8c). Selection changes touch
/// the widgets in place: the page is not rebuilt, so scrolling stays.
#[derive(Default)]
pub(super) struct Browse {
    pub(super) device: String,
    /// The folder shown: "" the top, `A`, `A/B`.
    pub(super) current: String,
    pub(super) selecting: bool,
    pub(super) selected: BTreeSet<String>,
    /// For Shift-click ranges.
    pub(super) anchor: Option<String>,
    /// The items drawn, in order (never more than [`MAX_TILES`]): what
    /// Select All and Shift-click reach, so a destructive action only ever
    /// acts on what was on screen.
    pub(super) order: Vec<String>,
    /// Items in this folder that are not drawn.
    pub(super) hidden: usize,
    pub(super) tiles: Vec<TileRef>,
    /// Whether the Bucket is open (its list, breadcrumb and toolbar) rather
    /// than shown as a region of the Files page.
    pub(super) open: bool,
    pub(super) win: Option<glib::WeakRef<DesklinkWindow>>,
    /// The toolbar of what can be done to the selection, shown while selecting.
    pub(super) bar: Option<glib::WeakRef<gtk::Box>>,
    /// The page's own toolbar, which the bulk bar replaces while selecting.
    pub(super) tools: Option<glib::WeakRef<gtk::Box>>,
    /// "3 selected" on that toolbar.
    pub(super) count: Option<glib::WeakRef<gtk::Label>>,
    /// The table head's checkbox: none, some or all of the rows.
    pub(super) head_check: Option<glib::WeakRef<gtk::Box>>,
    /// What the live filter field holds.
    pub(super) query: String,
}

pub(super) struct TileRef {
    pub(super) path: String,
    pub(super) button: glib::WeakRef<gtk::Button>,
    pub(super) check: glib::WeakRef<gtk::Box>,
}

thread_local! {
    pub(super) static BROWSE: std::cell::RefCell<Browse> = std::cell::RefCell::default();
}

pub(super) fn current() -> String {
    BROWSE.with(|browse| browse.borrow().current.clone())
}

/// Folder levels of the folder shown (0 at the top).
pub(super) fn current_depth() -> usize {
    let current = current();
    if current.is_empty() {
        0
    } else {
        current.split('/').count()
    }
}

pub(super) fn selecting() -> bool {
    BROWSE.with(|browse| browse.borrow().selecting)
}

pub(super) fn selected_paths() -> Vec<String> {
    BROWSE.with(|browse| browse.borrow().selected.iter().cloned().collect())
}

/// Whether the Bucket is open on the Files page.
pub(in crate::window) fn browsing() -> bool {
    BROWSE.with(|browse| browse.borrow().open)
}

/// Opens the Bucket (`open`) or goes back to the Files page's overview; the
/// folder shown is the top either way, and selection ends.
pub(super) fn set_open(win: &DesklinkWindow, open: bool) {
    BROWSE.with(|browse| {
        let mut browse = browse.borrow_mut();
        browse.open = open;
        browse.current.clear();
        browse.query.clear();
        browse.selecting = false;
        browse.selected.clear();
        browse.anchor = None;
    });
    win.refresh_soon();
}

/// Shows the folder `path` ("" the top), opening the Bucket if it was not;
/// selection ends.
pub(super) fn go_to(win: &DesklinkWindow, path: &str) {
    BROWSE.with(|browse| {
        let mut browse = browse.borrow_mut();
        browse.open = true;
        browse.current = path.to_string();
        browse.query.clear();
        browse.selecting = false;
        browse.selected.clear();
        browse.anchor = None;
    });
    win.refresh_soon();
}

/// Ends the selection (Clear, or after an action on it).
pub(super) fn clear_selection() {
    BROWSE.with(|browse| {
        let mut browse = browse.borrow_mut();
        browse.selecting = false;
        browse.selected.clear();
        browse.anchor = None;
    });
    refresh_selection();
}

/// Whether a plain click on a card opens it: not while selecting.
pub(super) fn opens_on_click(selecting: bool) -> bool {
    !selecting
}

/// Ctrl-click: one more in or out of the selection.
pub(super) fn toggle_item(path: &str) {
    BROWSE.with(|browse| browse.borrow_mut().toggle(path));
    refresh_selection();
}

/// Shift-click: from the last one clicked to this one.
pub(super) fn range_to(path: &str) {
    BROWSE.with(|browse| {
        let mut browse = browse.borrow_mut();
        browse.selecting = true;
        let at = |name: &str, order: &[String]| order.iter().position(|item| item == name);
        let from = browse
            .anchor
            .as_deref()
            .and_then(|anchor| at(anchor, &browse.order))
            .or_else(|| at(path, &browse.order));
        if let (Some(from), Some(to)) = (from, at(path, &browse.order)) {
            let (low, high) = (from.min(to), from.max(to));
            let range: Vec<String> = browse.order[low..=high].to_vec();
            browse.selected.extend(range);
        }
    });
    refresh_selection();
}

/// Ctrl+A: everything drawn, but only in the open Bucket. On the overview it
/// would leave the page "selecting" with nothing to select, and a click on a
/// row would then no longer open it.
pub(super) fn select_all() {
    BROWSE.with(|browse| {
        let mut browse = browse.borrow_mut();
        if browse.open {
            browse.select_all();
        }
    });
    refresh_selection();
}

impl Browse {
    /// One more in or out of the selection; selecting lasts while anything
    /// is chosen (the last one unchecked ends it).
    pub(super) fn toggle(&mut self, path: &str) {
        if !self.selected.remove(path) {
            self.selected.insert(path.to_string());
        }
        self.selecting = !self.selected.is_empty();
        self.anchor = Some(path.to_string());
    }

    /// A level of the Bucket is drawn: what Select All and Shift-click reach
    /// is the part that got a tile, and a selection keeps only what is drawn.
    pub(super) fn show_level<'a>(&mut self, paths: impl Iterator<Item = &'a str>) {
        let (order, hidden) = drawn(paths);
        self.hidden = hidden;
        self.tiles.clear();
        self.selected.retain(|path| order.contains(path));
        self.order = order;
    }

    /// Everything drawn, and nothing that is not.
    pub(super) fn select_all(&mut self) {
        self.selecting = true;
        self.selected = self.order.iter().cloned().collect();
    }
}

/// Says the selection again when the page is shown once more (the header's
/// title was reset on the way).
pub(in crate::window) fn keep_selection_title() {
    if selecting() {
        refresh_selection();
    }
}

/// The header's title while selecting: how many are chosen.
pub(super) fn selection_title(selected: usize) -> String {
    match selected {
        0 => "Select items".to_string(),
        1 => "1 selected".to_string(),
        count => format!("{count} selected"),
    }
}

/// Makes the widgets say what the selection is (outside the borrow).
pub(super) fn refresh_selection() {
    type Row = (bool, glib::WeakRef<gtk::Button>, glib::WeakRef<gtk::Box>);
    struct Shown {
        on: bool,
        tiles: Vec<Row>,
        bar: Option<glib::WeakRef<gtk::Box>>,
        tools: Option<glib::WeakRef<gtk::Box>>,
        count: Option<glib::WeakRef<gtk::Label>>,
        head: Option<glib::WeakRef<gtk::Box>>,
        selected: usize,
        drawn: usize,
        win: Option<glib::WeakRef<DesklinkWindow>>,
    }
    let shown = BROWSE.with(|browse| {
        let mut browse = browse.borrow_mut();
        browse.tiles.retain(|tile| tile.button.upgrade().is_some());
        Shown {
            on: browse.selecting && !browse.selected.is_empty(),
            tiles: browse
                .tiles
                .iter()
                .map(|tile| {
                    (
                        browse.selected.contains(&tile.path),
                        tile.button.clone(),
                        tile.check.clone(),
                    )
                })
                .collect(),
            bar: browse.bar.clone(),
            tools: browse.tools.clone(),
            count: browse.count.clone(),
            head: browse.head_check.clone(),
            selected: browse.selected.len(),
            drawn: browse.order.len(),
            win: browse.win.clone(),
        }
    });
    let on = shown.on;
    for (chosen, button, check) in shown.tiles {
        if let (Some(button), Some(check)) = (button.upgrade(), check.upgrade()) {
            if chosen {
                button.add_css_class("selected");
                check.add_css_class("on");
            } else {
                button.remove_css_class("selected");
                check.remove_css_class("on");
            }
            // A card's mark shows on hover or focus, and on every card once
            // anything is chosen.
            if on {
                check.add_css_class("shown");
            } else {
                check.remove_css_class("shown");
            }
            if let Some(box_) = button.parent() {
                if chosen {
                    box_.add_css_class("chosen");
                } else {
                    box_.remove_css_class("chosen");
                }
            }
            button.update_state(&[gtk::accessible::State::Selected(Some(chosen))]);
        }
    }
    if let Some(bar) = shown.bar.and_then(|bar| bar.upgrade()) {
        bar.set_visible(on);
    }
    if let Some(tools) = shown.tools.and_then(|tools| tools.upgrade()) {
        tools.set_visible(!on);
    }
    if let Some(count) = shown.count.and_then(|count| count.upgrade()) {
        count.set_label(&selection_title(shown.selected));
    }
    if let Some(head) = shown.head.and_then(|head| head.upgrade()) {
        let state = chosen_of(shown.selected, shown.drawn);
        for (class, wanted) in [
            ("on", state == Chosen::All),
            ("some", state == Chosen::Some),
        ] {
            if wanted {
                head.add_css_class(class);
            } else {
                head.remove_css_class(class);
            }
        }
    }
    // While selecting the header says how many.
    if let Some(win) = shown.win.and_then(|win| win.upgrade()) {
        if on {
            if let Some(label) = win.imp().header_title.borrow().as_ref() {
                label.set_label(&selection_title(shown.selected));
            }
        } else {
            win.update_title();
        }
    }
}

/// Debug builds: shots without clicking.
#[cfg(debug_assertions)]
pub(in crate::window) fn debug_open(win: &DesklinkWindow, path: &str) {
    go_to(win, path);
}

#[cfg(debug_assertions)]
pub(in crate::window) fn debug_select(paths: Vec<String>) {
    BROWSE.with(|browse| {
        let mut browse = browse.borrow_mut();
        browse.selecting = true;
        browse.selected = paths.into_iter().collect();
    });
    refresh_selection();
}

/// Tiles: two a line at 360 px, more as the page allows.
/// Tiles drawn at once (the grid is built whole, so a big folder must not
/// cost a page of thousands of widgets); past it, a line says how many more
/// there are and where they are.
pub(super) const MAX_TILES: usize = 300;

/// The paths of a level that get a tile, and how many do not.
fn drawn<'a>(level: impl Iterator<Item = &'a str>) -> (Vec<String>, usize) {
    let all: Vec<&str> = level.collect();
    let shown: Vec<String> = all
        .iter()
        .take(MAX_TILES)
        .map(|path| path.to_string())
        .collect();
    (shown, all.len().saturating_sub(MAX_TILES))
}
