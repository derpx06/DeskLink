//! A masonry card grid (Notes): the cards keep the height of their own
//! content and are dealt, in order, into the shortest of N columns, so
//! nothing sits in a tall empty box. GTK's `FlowBox` gives every card of a line
//! the tallest one's height, so this is a row of vertical boxes instead.
//!
//! The deal needs each card's height before it is drawn: the caller gives an
//! estimate (pure, tested), and the columns follow the width of the grid.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;

/// Columns for a grid `width` px wide: as many cards of at least `min_card`
/// px (with `gap` between) as fit, one when there is no width yet. Large text
/// widens every card by half.
pub(crate) fn columns(width: i32, min_card: i32, gap: i32, large: bool) -> u32 {
    let want = if large { min_card * 3 / 2 } else { min_card };
    if width <= 0 || want <= 0 {
        return 1;
    }
    ((width + gap) / (want + gap)).max(1) as u32
}

/// The column each card goes to: in order, the one that is shortest so far
/// (the leftmost of equals). `heights` are the cards' heights without the gap.
pub(crate) fn pack(heights: &[i32], columns: usize, gap: i32) -> Vec<usize> {
    let mut filled = vec![0; columns.max(1)];
    heights
        .iter()
        .map(|height| {
            let at = (0..filled.len()).min_by_key(|c| filled[*c]).unwrap_or(0);
            filled[at] += height + gap;
            at
        })
        .collect()
}

struct Item {
    widget: gtk::Widget,
    height: i32,
}

type FilterFn = Box<dyn Fn(&str) -> bool>;

/// The grid: `root` goes in the page.
pub(crate) struct Masonry {
    pub(crate) root: gtk::Box,
    gap: i32,
    min_card: i32,
    items: RefCell<Vec<Item>>,
    count: Cell<u32>,
    filter: RefCell<Option<FilterFn>>,
}

impl Masonry {
    pub(crate) fn new(gap: i32, min_card: i32) -> Rc<Self> {
        let root = gtk::Box::builder()
            .spacing(gap)
            .homogeneous(true)
            .valign(gtk::Align::Start)
            .build();
        let me = Rc::new(Self {
            root,
            gap,
            min_card,
            items: RefCell::new(Vec::new()),
            count: Cell::new(0),
            filter: RefCell::new(None),
        });
        let weak = Rc::downgrade(&me);
        me.root.add_tick_callback(move |root, _| {
            if let Some(me) = weak.upgrade() {
                let wanted = columns(
                    root.width(),
                    me.min_card,
                    me.gap,
                    crate::window::large_text(),
                );
                if wanted != me.count.get() {
                    me.layout(wanted);
                }
            }
            gtk::glib::ControlFlow::Continue
        });
        me
    }

    /// Cards whose widget name `keep` says no to are left out (and the rest
    /// close up).
    pub(crate) fn set_filter(&self, keep: impl Fn(&str) -> bool + 'static) {
        self.filter.replace(Some(Box::new(keep)));
    }

    pub(crate) fn invalidate_filter(&self) {
        self.layout(self.count.get().max(1));
    }

    pub(crate) fn append(&self, widget: &impl IsA<gtk::Widget>, height: i32) {
        self.items.borrow_mut().push(Item {
            widget: widget.clone().upcast(),
            height,
        });
        self.layout(self.count.get().max(1));
    }

    pub(crate) fn clear(&self) {
        self.items.borrow_mut().clear();
        self.layout(self.count.get().max(1));
    }

    pub(crate) fn nth(&self, index: i32) -> Option<gtk::Widget> {
        self.items
            .borrow()
            .get(usize::try_from(index).ok()?)
            .map(|item| item.widget.clone())
    }

    /// The card `widget` is in (or is), if it is one of ours.
    pub(crate) fn card_of(&self, widget: &gtk::Widget) -> Option<gtk::Widget> {
        let mut at = Some(widget.clone());
        while let Some(candidate) = at {
            if self.items.borrow().iter().any(|i| i.widget == candidate) {
                return Some(candidate);
            }
            at = candidate.parent();
        }
        None
    }

    fn layout(&self, columns: u32) {
        self.count.set(columns);
        while let Some(child) = self.root.first_child() {
            // Take the cards out of their columns before the columns go.
            if let Some(column) = child.downcast_ref::<gtk::Box>() {
                while let Some(card) = column.first_child() {
                    column.remove(&card);
                }
            }
            self.root.remove(&child);
        }
        let boxes: Vec<gtk::Box> = (0..columns.max(1))
            .map(|_| {
                let column = gtk::Box::builder()
                    .orientation(gtk::Orientation::Vertical)
                    .spacing(self.gap)
                    .valign(gtk::Align::Start)
                    .build();
                self.root.append(&column);
                column
            })
            .collect();
        let items = self.items.borrow();
        let filter = self.filter.borrow();
        let shown: Vec<&Item> = items
            .iter()
            .filter(|i| {
                filter
                    .as_ref()
                    .is_none_or(|keep| keep(i.widget.widget_name().as_str()))
            })
            .collect();
        let heights: Vec<i32> = shown.iter().map(|i| i.height).collect();
        for (item, at) in shown.iter().zip(pack(&heights, boxes.len(), self.gap)) {
            boxes[at].append(&item.widget);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cards of 240 px at least with 14 px between them; 1580 px (a 1920
    /// window) holds six, the cards then 251 px wide.
    #[test]
    fn the_columns_follow_the_width() {
        assert_eq!(
            [1580, 1100, 800, 494, 493, 420, 0, -3].map(|w| columns(w, 240, 14, false)),
            [6, 4, 3, 2, 1, 1, 1, 1]
        );
        // Large text: 360 px cards.
        assert_eq!(columns(1580, 240, 14, true), 4);
    }

    /// Each card goes under the shortest column so far; equals take the left.
    #[test]
    fn cards_are_dealt_into_the_shortest_column() {
        assert_eq!(pack(&[100, 200, 100, 100], 2, 0), [0, 1, 0, 0]);
        assert_eq!(pack(&[100, 100, 100], 3, 14), [0, 1, 2]);
        assert_eq!(pack(&[300, 96, 96, 96, 260], 2, 10), [0, 1, 1, 1, 0]);
        assert_eq!(pack(&[], 3, 14), Vec::<usize>::new());
        // No columns asked: one.
        assert_eq!(pack(&[10, 10], 0, 0), [0, 0]);
    }
}
