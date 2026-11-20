//! Home's bento grid: the widgets on a 12-column grid, 14 px apart, that
//! becomes two columns and then one as the page narrows. The choice of
//! columns and where each widget goes are pure functions; the grid is
//! rebuilt from them whenever the page width crosses a step.
//!
//! Sibling edges: none.

use super::*;

/// The gap between widgets, px.
pub(super) const GAP: i32 = 14;

/// From this content width (px) the grid has twelve columns: three widgets of
/// 4 columns each stay at least 320 px wide (3 x 322 + the gaps + the page's
/// edges). Narrower, two columns hold two widgets of 300 px and more; below
/// `TWO_FROM`, one.
pub(super) const TWELVE_FROM: i32 = 1060;
/// From this content width, two columns; narrower, one.
pub(super) const TWO_FROM: i32 = 700;

/// How many columns the grid has at a content width of `width` px: one
/// whatever the width when the text is large (a widget's words need the row).
#[cfg(test)]
pub(in crate::window) fn grid_columns(width: i32, large: bool) -> i32 {
    settle_columns(width, 0, large)
}

/// [`grid_columns`] with the layout in place (`current`, 0 when none): it
/// changes only 24 px past a threshold (`ui_kit::grid::step_columns`).
pub(in crate::window) fn settle_columns(width: i32, current: i32, large: bool) -> i32 {
    if large {
        return 1;
    }
    crate::window::ui_kit::grid::step_columns(
        width,
        current.max(0) as u32,
        &[(TWELVE_FROM, 12), (TWO_FROM, 2), (0, 1)],
        24,
    ) as i32
}

/// How wide a widget is: its span on twelve columns and on two. On one
/// column every widget is the whole width.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Span {
    pub twelve: i32,
    pub two: i32,
}

impl Span {
    pub(super) fn at(self, columns: i32) -> i32 {
        match columns {
            12 => self.twelve,
            2 => self.two,
            _ => 1,
        }
    }
}

/// Each widget's span, by the name its cell carries.
pub(super) fn span_of(id: &str) -> Span {
    let (twelve, two) = match id {
        "home-w-device" => (8, 2),
        // Away there is no clipboard beside it: the card takes the row.
        "home-w-device-solo" => (12, 2),
        "home-w-clipboard" => (4, 2),
        "home-w-tiles" => (12, 2),
        "home-w-notifications" => (4, 2),
        "home-w-files" => (4, 1),
        "home-w-notes" => (4, 1),
        "home-w-terminals" => (6, 1),
        // Away there is no Activity beside it: the card takes the row.
        "home-w-terminals-solo" => (12, 2),
        "home-w-activity" => (6, 1),
        _ => (12, 2),
    };
    Span { twelve, two }
}

/// Where each widget goes: (column, row, width), in reading order, each
/// row filled left to right before the next begins. A widget that does not
/// fit the rest of a row starts the next one.
pub(super) fn place(columns: i32, widths: &[i32]) -> Vec<(i32, i32, i32)> {
    let (mut column, mut row) = (0, 0);
    widths
        .iter()
        .map(|&width| {
            let width = width.clamp(1, columns);
            if column + width > columns {
                column = 0;
                row += 1;
            }
            let at = (column, row, width);
            column += width;
            at
        })
        .collect()
}

/// Applies the window's layout once the page stack has a width (it has none
/// before its first allocation), trying again every 40 ms, `tries` times.
fn settle(grid: gtk::glib::WeakRef<gtk::Grid>, tries: u32) {
    use adw::subclass::prelude::ObjectSubclassIsExt;
    gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(40), move || {
        let Some(window) = grid
            .upgrade()
            .and_then(|grid| grid.root())
            .and_downcast::<crate::window::DesklinkWindow>()
        else {
            return;
        };
        if window.imp().page_stack.width() > 0 || tries == 0 {
            window.apply_layout();
        } else {
            settle(grid, tries - 1);
        }
    });
}

/// An empty grid for Home's widgets.
pub(super) fn grid() -> gtk::Grid {
    let grid = gtk::Grid::builder()
        .column_homogeneous(true)
        .column_spacing(GAP)
        .row_spacing(GAP)
        .hexpand(true)
        .build();
    grid.set_widget_name("home-bento");
    // The page's width is known once the grid has been on screen for a
    // frame or two: place it again then.
    grid.connect_map(|grid| settle(grid.downgrade(), 20));
    grid
}

/// Puts `widget` in the grid as the cell `id` (a plain box around it, so
/// the widget keeps its own name); it fills the cell, so the widgets of a
/// row are as tall as the tallest.
pub(super) fn add(grid: &gtk::Grid, id: &'static str, widget: &impl IsA<gtk::Widget>) {
    let cell = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .hexpand(true)
        .halign(gtk::Align::Fill)
        .valign(gtk::Align::Fill)
        .build();
    cell.set_widget_name(id);
    if matches!(id, "home-w-notifications" | "home-w-files" | "home-w-notes") {
        cell.add_css_class("home-tall");
    }
    let widget = widget.as_ref();
    widget.set_vexpand(true);
    widget.set_valign(gtk::Align::Fill);
    cell.append(widget);
    grid.attach(&cell, 0, 0, 1, 1);
}

/// Places every cell of `grid` for a page `width` px wide. Nothing happens
/// when the grid already has that many columns.
pub(in crate::window) fn relayout(grid: &gtk::Grid, width: i32, large: bool) {
    let current = ["cols-12", "cols-2", "cols-1"]
        .iter()
        .find(|class| grid.has_css_class(class))
        .and_then(|class| class.trim_start_matches("cols-").parse().ok())
        .unwrap_or(0);
    let columns = settle_columns(width, current, large);
    let class = format!("cols-{columns}");
    if grid.has_css_class(&class) {
        return;
    }
    for old in ["cols-12", "cols-2", "cols-1"] {
        grid.remove_css_class(old);
    }
    grid.add_css_class(&class);
    let mut cells = Vec::new();
    let mut child = grid.first_child();
    while let Some(widget) = child {
        child = widget.next_sibling();
        cells.push(widget);
    }
    let widths: Vec<i32> = cells
        .iter()
        .map(|cell| span_of(&cell.widget_name()).at(columns))
        .collect();
    for cell in &cells {
        grid.remove(cell);
    }
    for (cell, (column, row, width)) in cells.iter().zip(place(columns, &widths)) {
        grid.attach(cell, column, row, width, 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_columns_follow_the_width_in_three_steps() {
        assert_eq!(grid_columns(1100, false), 12);
        assert_eq!(grid_columns(TWELVE_FROM, false), 12);
        assert_eq!(grid_columns(TWELVE_FROM - 1, false), 2);
        // Dragged across the threshold the layout stays for 24 px.
        assert_eq!(settle_columns(TWELVE_FROM - 10, 12, false), 12);
        assert_eq!(settle_columns(TWELVE_FROM + 10, 2, false), 2);
        assert_eq!(grid_columns(TWO_FROM, false), 2);
        assert_eq!(grid_columns(TWO_FROM - 1, false), 1);
        assert_eq!(grid_columns(0, false), 1);
        // Large text is one column at any width.
        assert_eq!(grid_columns(1100, true), 1);
    }

    fn rows(columns: i32, ids: &[&str]) -> Vec<Vec<(String, i32)>> {
        let widths: Vec<i32> = ids.iter().map(|id| span_of(id).at(columns)).collect();
        let mut out: Vec<Vec<(String, i32)>> = Vec::new();
        for (id, (_, row, width)) in ids.iter().zip(place(columns, &widths)) {
            while out.len() <= row as usize {
                out.push(Vec::new());
            }
            out[row as usize].push((id.to_string(), width));
        }
        out
    }

    const ALL: [&str; 8] = [
        "home-w-device",
        "home-w-clipboard",
        "home-w-tiles",
        "home-w-notifications",
        "home-w-files",
        "home-w-notes",
        "home-w-terminals",
        "home-w-activity",
    ];

    #[test]
    fn twelve_columns_make_the_four_rows_of_the_design() {
        let rows = rows(12, &ALL);
        let spans: Vec<Vec<i32>> = rows
            .iter()
            .map(|r| r.iter().map(|(_, w)| *w).collect())
            .collect();
        assert_eq!(spans, vec![vec![8, 4], vec![12], vec![4, 4, 4], vec![6, 6]]);
        assert!(spans.iter().all(|row| row.iter().sum::<i32>() == 12));
    }

    #[test]
    fn two_columns_pair_the_small_widgets_and_one_column_stacks_all() {
        let spans: Vec<Vec<i32>> = rows(2, &ALL)
            .iter()
            .map(|r| r.iter().map(|(_, w)| *w).collect())
            .collect();
        assert_eq!(
            spans,
            vec![vec![2], vec![2], vec![2], vec![2], vec![1, 1], vec![1, 1]]
        );
        let one = rows(1, &ALL);
        assert_eq!(one.len(), ALL.len());
        assert!(one.iter().all(|row| row.len() == 1 && row[0].1 == 1));
    }

    #[test]
    fn a_missing_widget_closes_up_and_never_overflows() {
        // Away: no clipboard, no tiles. The device card is alone at full width.
        let rows = rows(
            12,
            &["home-w-device-solo", "home-w-notifications", "home-w-files"],
        );
        assert_eq!(rows[0], vec![("home-w-device-solo".to_string(), 12)]);
        assert!(rows
            .iter()
            .all(|r| r.iter().map(|(_, w)| *w).sum::<i32>() <= 12));
        // A span wider than the grid is cut to it.
        assert_eq!(place(2, &[5]), vec![(0, 0, 2)]);
    }
}
