//! The width Home's content has.
//!
//! Sibling edges: none.

use super::*;

/// The width Home's content area really has (the page stack), or, before its
/// first allocation, a guess from the window's.
pub(in crate::window) fn content_width(win: &DesklinkWindow) -> i32 {
    use adw::subclass::prelude::ObjectSubclassIsExt;
    match win.imp().page_stack.width() {
        0 => (win.width().max(1280) - 310).min(super::HOME_WIDE_WIDTH),
        // Never more than the window: a page whose content once demanded
        // more than it had would otherwise keep measuring itself wide.
        width => width.min(win.width().max(1)).min(super::HOME_WIDE_WIDTH),
    }
}
