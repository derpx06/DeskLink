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

/// Columns for `items` equal choices of which `fit` fit a line: all of them
/// in one row when they fit, else the rows are balanced (4 in a space for 3
/// make 2 + 2, never 3 + 1).
pub(crate) fn balanced_columns(items: u32, fit: u32) -> u32 {
    let (items, fit) = (items.max(1), fit.max(1));
    if fit >= items {
        return items;
    }
    let rows = items.div_ceil(fit);
    items.div_ceil(rows)
}

/// Keeps a wrapping `FlowBox` of choices to balanced rows for the width of
/// its parent.
pub(crate) fn follow_balanced(flow: &gtk::FlowBox) {
    use gtk::prelude::*;
    flow.add_tick_callback(|flow, _| {
        let (mut items, mut child) = (0u32, flow.first_child());
        while let Some(next) = child {
            items += 1;
            child = next.next_sibling();
        }
        let (Some(first), Some(parent)) = (flow.first_child(), flow.parent()) else {
            return gtk::glib::ControlFlow::Continue;
        };
        let gap = flow.column_spacing() as i32;
        let each = first.width() + gap;
        if each > gap && parent.width() > 0 {
            let fit = ((parent.width() + gap) / each).max(1) as u32;
            let columns = balanced_columns(items, fit);
            if flow.max_children_per_line() != columns {
                flow.set_max_children_per_line(columns);
            }
        }
        gtk::glib::ControlFlow::Continue
    });
}

/// Columns for a layout that changes by steps: `steps` lists (least width,
/// columns), widest first, ending in a step of width 0. With the `current`
/// count and a `slack` in px the choice has hysteresis: a wider layout is
/// taken only `slack` past its threshold and the present one kept until the
/// width is `slack` under its own, so a window dragged across a threshold does
/// not flap between two layouts. `current` of 0 (nothing laid out yet) takes
/// the plain answer.
pub(crate) fn step_columns(width: i32, current: u32, steps: &[(i32, u32)], slack: i32) -> u32 {
    let plain = steps
        .iter()
        .find(|(least, _)| width >= *least)
        .map_or(1, |(_, columns)| *columns);
    let Some(at) = steps.iter().position(|(_, columns)| *columns == current) else {
        return plain;
    };
    if let Some((_, wider)) = steps[..at].iter().find(|(least, _)| width >= least + slack) {
        return *wider;
    }
    if width >= steps[at].0 - slack {
        return current;
    }
    plain
}

/// Cards of a fixed `card` px width (a file manager's gallery): the grid sits
/// at the start of its parent and holds as many cards a line as the parent's
/// width fits, however many that is, so a wide window shows more cards, never
/// bigger ones. A card's words must ellipsize with `max_width_chars(1)`,
/// or their natural width widens every card.
pub(crate) fn follow_fixed(grid: &gtk::FlowBox, card: i32) {
    use gtk::prelude::*;
    grid.set_homogeneous(true);
    grid.set_halign(gtk::Align::Start);
    grid.set_min_children_per_line(1);
    grid.add_tick_callback(move |grid, _| {
        let mut child = grid.first_child();
        while let Some(next) = child {
            if next.width_request() != card {
                next.set_size_request(card, -1);
            }
            child = next.next_sibling();
        }
        let gap = grid.column_spacing() as i32;
        let width = grid.parent().map_or(0, |parent| parent.width());
        let columns = fixed_columns(width, card, gap);
        if grid.max_children_per_line() != columns {
            grid.set_max_children_per_line(columns);
        }
        gtk::glib::ControlFlow::Continue
    });
}

/// Cards of `card` px with `gap` between them that fit `width`; one when
/// there is no width yet.
pub(crate) fn fixed_columns(width: i32, card: i32, gap: i32) -> u32 {
    if width <= 0 || card <= 0 {
        return 1;
    }
    ((width + gap) / (card + gap)).max(1) as u32
}

/// Gives `grid` the columns for its own width (and the text size) now and
/// whenever it changes. Only changed counts are set, so a settled grid costs
/// one comparison a frame.
pub(crate) fn follow_width(grid: &gtk::FlowBox, min_card: i32, max: u32) {
    use gtk::prelude::*;
    grid.set_homogeneous(true);
    grid.add_tick_callback(move |grid, _| {
        let mut columns = grid_columns(grid.width(), min_card, max, crate::window::large_text());
        // Two or three cards fill the line instead of sitting at its start.
        let (mut items, mut child) = (0u32, grid.first_child());
        while let Some(next) = child {
            items += 1;
            child = next.next_sibling();
        }
        if items >= 2 {
            columns = columns.min(items);
        }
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

    /// Three layouts at 1060 and 700 px with 24 px of slack: the layout stays
    /// through a drag around a threshold and changes only past the slack.
    #[test]
    fn choices_wrap_in_balanced_rows() {
        assert_eq!(
            [
                (4, 6),
                (4, 4),
                (4, 3),
                (4, 2),
                (3, 3),
                (3, 2),
                (5, 4),
                (6, 4)
            ]
            .map(|(items, fit)| balanced_columns(items, fit)),
            [4, 4, 2, 2, 3, 2, 3, 3]
        );
        assert_eq!(balanced_columns(0, 0), 1);
    }

    #[test]
    fn the_steps_have_hysteresis() {
        let steps = [(1060, 12), (700, 2), (0, 1)];
        let at = |width, current| step_columns(width, current, &steps, 24);
        // Nothing laid out yet: the plain answer.
        assert_eq!(
            [1100, 1060, 1059, 700, 699, 0].map(|w| at(w, 0)),
            [12, 12, 2, 2, 1, 1]
        );
        // Wide stays wide until 24 px under its threshold.
        assert_eq!(at(1040, 12), 12);
        assert_eq!(at(1035, 12), 2);
        // Two columns go wide only 24 px past 1060.
        assert_eq!(at(1070, 2), 2);
        assert_eq!(at(1084, 2), 12);
        // Same at the lower threshold; a jump over a step lands on the right one.
        assert_eq!(at(690, 2), 2);
        assert_eq!(at(670, 2), 1);
        assert_eq!(at(710, 1), 1);
        assert_eq!(at(724, 1), 2);
        assert_eq!(at(1200, 1), 12);
        assert_eq!(at(300, 12), 1);
    }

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

    /// A grid of long-named cards keeps every card at 232 px; the columns
    /// grow with the parent's width (1 at 300, 2 at 600, 5 at 1200, 10 at 2460).
    #[test]
    fn fixed_cards_gain_columns_not_width() {
        assert_eq!(
            [0, 300, 600, 1200, 2460].map(|w| fixed_columns(w, 232, 14)),
            [1, 1, 2, 4, 10]
        );
        crate::test_display::run(|| {
            use gtk::prelude::*;
            let flow = gtk::FlowBox::builder()
                .row_spacing(14)
                .column_spacing(14)
                .build();
            for _ in 0..12 {
                let label = gtk::Label::new(Some(&"a very long file name ".repeat(6)));
                label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
                label.set_max_width_chars(1);
                flow.append(&label);
            }
            follow_fixed(&flow, 232);
            let parent = gtk::Box::new(gtk::Orientation::Vertical, 0);
            parent.append(&flow);
            let spin = || {
                for _ in 0..60 {
                    gtk::glib::MainContext::default().iteration(false);
                    std::thread::sleep(std::time::Duration::from_millis(8));
                }
            };
            let mut seen = vec![];
            for width in [600, 1200, 2460] {
                let window = gtk::Window::builder()
                    .default_width(width)
                    .default_height(600)
                    .child(&parent)
                    .build();
                window.present();
                spin();
                let first = flow.first_child().unwrap();
                let mut per_line = 0;
                let mut at = flow.first_child();
                while let Some(child) = at {
                    if child.compute_bounds(&flow).unwrap().y() > 1.0 {
                        break;
                    }
                    per_line += 1;
                    at = child.next_sibling();
                }
                seen.push((
                    first.width(),
                    per_line.min(fixed_columns(parent.width(), 232, 14) as usize),
                ));
                assert_eq!(per_line, fixed_columns(parent.width(), 232, 14) as usize);
                window.set_child(gtk::Widget::NONE);
                window.destroy();
            }
            eprintln!("{seen:?}");
            assert!(seen.iter().all(|(w, _)| *w == 232 - 6), "{seen:?}");
            // The display may be narrower than 2460: the columns still grow.
            assert!(
                seen[0].1 == 2 && seen[1].1 == 4 && seen[2].1 > 4,
                "{seen:?}"
            );
        });
    }
}
