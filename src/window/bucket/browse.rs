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
    pub(super) toggle: Option<glib::WeakRef<gtk::ToggleButton>>,
    /// The header's actions: those of browsing, and Done while selecting.
    pub(super) browsing_actions: Option<glib::WeakRef<gtk::Box>>,
    pub(super) done: Option<glib::WeakRef<gtk::Button>>,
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
        browse.selecting = false;
        browse.selected.clear();
        browse.anchor = None;
    });
    win.refresh_soon();
}

pub(super) fn set_selecting(on: bool) {
    BROWSE.with(|browse| {
        let mut browse = browse.borrow_mut();
        browse.selecting = on;
        if !on {
            browse.selected.clear();
            browse.anchor = None;
        }
    });
    refresh_selection();
}

/// Whether a plain click on a card opens it: not while selecting.
pub(super) fn opens_on_click(selecting: bool) -> bool {
    !selecting
}

/// Ctrl-click: one more in or out of the selection.
pub(super) fn toggle_item(path: &str) {
    BROWSE.with(|browse| {
        let mut browse = browse.borrow_mut();
        browse.selecting = true;
        if !browse.selected.remove(path) {
            browse.selected.insert(path.to_string());
        }
        browse.anchor = Some(path.to_string());
    });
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

/// Makes the widgets say what the selection is (outside the borrow:
/// setting the toggle runs its handler).
pub(super) fn refresh_selection() {
    type Shown = (
        bool,
        Vec<(bool, glib::WeakRef<gtk::Button>, glib::WeakRef<gtk::Box>)>,
        Option<glib::WeakRef<gtk::Box>>,
        Option<glib::WeakRef<gtk::ToggleButton>>,
        usize,
        Option<glib::WeakRef<DesklinkWindow>>,
        (
            Option<glib::WeakRef<gtk::Box>>,
            Option<glib::WeakRef<gtk::Button>>,
        ),
    );
    let (on, tiles, bar, toggle, selected, win, (browsing, done)): Shown = BROWSE.with(|browse| {
        let mut browse = browse.borrow_mut();
        browse.tiles.retain(|tile| tile.button.upgrade().is_some());
        (
            browse.selecting,
            browse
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
            browse.bar.clone(),
            browse.toggle.clone(),
            browse.selected.len(),
            browse.win.clone(),
            (browse.browsing_actions.clone(), browse.done.clone()),
        )
    });
    for (chosen, button, check) in tiles {
        if let (Some(button), Some(check)) = (button.upgrade(), check.upgrade()) {
            if chosen {
                button.add_css_class("selected");
                check.add_css_class("on");
            } else {
                button.remove_css_class("selected");
                check.remove_css_class("on");
            }
            check.set_visible(on);
            button.update_state(&[gtk::accessible::State::Selected(if on {
                Some(chosen)
            } else {
                None
            })]);
        }
    }
    if let Some(bar) = bar.and_then(|bar| bar.upgrade()) {
        bar.set_visible(on);
    }
    // While selecting the header says how many, and offers Done in place of
    // the browsing actions.
    if let Some(actions) = browsing.and_then(|actions| actions.upgrade()) {
        actions.set_visible(!on);
    }
    if let Some(done) = done.and_then(|done| done.upgrade()) {
        done.set_visible(on);
    }
    if let Some(win) = win.and_then(|win| win.upgrade()) {
        if on {
            if let Some(label) = win.imp().header_title.borrow().as_ref() {
                label.set_label(&selection_title(selected));
            }
        } else {
            win.update_title();
        }
    }
    if let Some(toggle) = toggle.and_then(|toggle| toggle.upgrade()) {
        if toggle.is_active() != on {
            toggle.set_active(on);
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
