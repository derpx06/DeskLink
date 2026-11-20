//! How many cards a line of a card grid holds, by the width it has (Notes,
//! Terminals): as many as fit at the card's least width, up to `max`, one
//! when there is no width yet. Large text widens every card by half, so the
//! grid restacks sooner instead of cutting words.

/// Columns for a grid `width` px wide whose cards want `min_card` px each.
pub(crate) fn grid_columns(width: i32, min_card: i32, max: u32, large: bool) -> u32 {
    let want = if large { min_card * 3 / 2 } else { min_card };
    if width <= 0 || want <= 0 {
        return 1;
    }
    ((width / want).max(1) as u32).min(max.max(1))
}

/// Gives `grid` the columns for its own width (and the text size) now and
/// whenever it changes. Only changed counts are set, so a settled grid costs
/// one comparison a frame.
pub(crate) fn follow_width(grid: &gtk::FlowBox, min_card: i32, max: u32) {
    use gtk::prelude::*;
    grid.set_homogeneous(true);
    grid.add_tick_callback(move |grid, _| {
        let columns = grid_columns(grid.width(), min_card, max, crate::window::large_text());
        if grid.max_children_per_line() != columns {
            grid.set_min_children_per_line(1);
            grid.set_max_children_per_line(columns);
            grid.set_min_children_per_line(columns);
        }
        gtk::glib::ControlFlow::Continue
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Notes: cards of 240 px, four at most; Terminals: 320 px, three.
    #[test]
    fn the_columns_follow_the_width() {
        let notes = |width, large| grid_columns(width, 240, 4, large);
        assert_eq!(
            [1400, 960, 959, 720, 719, 480, 479, 300, 0, -5].map(|w| notes(w, false)),
            [4, 4, 3, 3, 2, 2, 1, 1, 1, 1]
        );
        let terms = |width, large| grid_columns(width, 320, 3, large);
        assert_eq!(
            [1300, 960, 959, 640, 639, 420].map(|w| terms(w, false)),
            [3, 3, 2, 2, 1, 1]
        );
        // Large text: each card wants half as much again, so fewer columns.
        assert_eq!(notes(960, true), 2);
        assert_eq!(notes(1440, true), 4);
        assert_eq!(terms(960, true), 2);
        assert_eq!(terms(700, true), 1);
    }
}
