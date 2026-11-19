//! Which Home column each card sits in: Notifications left, the rest right
//! (the design's fixed 3fr/2fr columns, no balancing by height), and the
//! width Home's content has.
//!
//! Sibling edges: none (the parent builds the cards).

use super::*;

/// The width Home's content area really has (the page stack), or, before its
/// first allocation, a guess from the window's. The Home key holds this in
/// 160 px steps, so the cards are placed again once the real width is known
/// and when a resize changes it.
pub(in crate::window) fn content_width(win: &DesklinkWindow) -> i32 {
    use adw::subclass::prelude::ObjectSubclassIsExt;
    match win.imp().page_stack.width() {
        0 => (win.width().max(1280) - 310).min(super::HOME_WIDE_WIDTH),
        width => width.min(super::HOME_WIDE_WIDTH),
    }
}

/// Splits `cards` (id, widget) between the two columns: Notifications on
/// the left (3fr), Files, Notes and Terminals on the right (2fr), as the
/// design has them, at any width (one column, in that order, when narrow).
pub(super) fn place(left: &gtk::Box, right: &gtk::Box, cards: Vec<(&'static str, gtk::Widget)>) {
    for (id, widget) in cards {
        if id == "notifications" { left } else { right }.append(&widget);
    }
}
