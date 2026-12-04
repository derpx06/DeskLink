//! One layout policy for every page: how wide the content may be and how far
//! it sits from the window's edges, by the width the page has. Pure
//! functions (tested) plus [`apply`], which gives an `AdwClamp` the policy.
//!
//! * `Reading` pages (Notifications, Settings, the Notes editor): lines stay
//!   readable, 960 px at most (Settings' own content: [`SETTINGS_CONTENT`]).
//! * `Grid` pages (Files, the Bucket, Terminals, the Notes grid): up to 1500 px,
//!   the columns follow the width (`grid`).
//! * `ListDetail` pages (Contacts): the whole width; the divider is the user's.
//!
//! Every page is centred in what is left when it is narrower than the
//! window, and has a 16 / 24 / 32 px inset that grows with the window.

use adw::prelude::*;

/// The three kinds of page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PageKind {
    Reading,
    /// A long list of rows (Notifications): wider, its words are cut at two lines.
    List,
    Grid,
    ListDetail,
}

/// Widest reading column.
pub(crate) const READING_MAX: i32 = 960;
/// Widest list page.
pub(crate) const LIST_MAX: i32 = 1200;
/// Widest grid page.
pub(crate) const GRID_MAX: i32 = 1500;
/// Settings' content beside its list (about 100 characters of text).
pub(crate) const SETTINGS_CONTENT: i32 = 1040;

/// Where a page sits when the window is wider than it needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    Centre,
    /// Fills the width (no gutters to place).
    Fill,
}

/// The side inset for a page `width` px wide: 16, 24, then 32.
pub(crate) fn inset(width: i32) -> i32 {
    match width {
        ..=599 => 16,
        600..=1199 => 24,
        _ => 32,
    }
}

/// The widest content of a page kind (0: no limit).
pub(crate) fn max_width(kind: PageKind) -> i32 {
    match kind {
        PageKind::Reading => READING_MAX,
        PageKind::List => LIST_MAX,
        PageKind::Grid => GRID_MAX,
        PageKind::ListDetail => 0,
    }
}

/// How a page of `kind` sits in `width` px.
pub(crate) fn place(kind: PageKind, width: i32) -> Place {
    let max = max_width(kind);
    if max == 0 || width <= max + 2 * inset(width) {
        Place::Fill
    } else {
        Place::Centre
    }
}

/// The content's width in `width` px: what is left after the insets, up to
/// the kind's maximum.
pub(crate) fn content_width(kind: PageKind, width: i32) -> i32 {
    let room = (width - 2 * inset(width)).max(0);
    match max_width(kind) {
        0 => room,
        max => room.min(max),
    }
}

/// Settings: the list is docked left with its inset and the content takes
/// the rest up to [`SETTINGS_CONTENT`]; the pair is centred only when the
/// window is wide enough for it to be narrower than the window.
pub(crate) fn settings_group_width(list: i32) -> i32 {
    list + 40 + SETTINGS_CONTENT
}

/// Gives `clamp` the policy for `kind`, and keeps its side margins to the
/// inset for the width it has.
pub(crate) fn apply(clamp: &adw::Clamp, kind: PageKind) {
    let max = match max_width(kind) {
        0 => i32::MAX,
        max => max + 2 * 32,
    };
    clamp.set_maximum_size(max);
    // A hard limit: the clamp's easing would size the page under its width.
    clamp.set_tightening_threshold(max);
    clamp.add_tick_callback(move |clamp, _| {
        let side = inset(clamp.width());
        if clamp.margin_start() != side {
            clamp.set_margin_start(side);
            clamp.set_margin_end(side);
        }
        gtk::glib::ControlFlow::Continue
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_inset_grows_with_the_window() {
        assert_eq!(
            [420, 599, 600, 1199, 1200, 1920].map(inset),
            [16, 16, 24, 24, 32, 32]
        );
    }

    #[test]
    fn each_kind_has_its_widest_content() {
        assert_eq!(content_width(PageKind::Reading, 1920), 960);
        assert_eq!(content_width(PageKind::List, 1920), 1200);
        assert_eq!(content_width(PageKind::Grid, 1920), 1500);
        assert_eq!(content_width(PageKind::Grid, 1000), 952);
        assert_eq!(content_width(PageKind::ListDetail, 1920), 1856);
        assert_eq!(content_width(PageKind::Reading, 420), 388);
        assert_eq!(content_width(PageKind::Grid, 0), 0);
    }

    #[test]
    fn a_page_is_centred_only_with_room_to_spare() {
        assert_eq!(place(PageKind::Reading, 800), Place::Fill);
        assert_eq!(place(PageKind::Reading, 1920), Place::Centre);
        assert_eq!(place(PageKind::Grid, 1920), Place::Centre);
        assert_eq!(place(PageKind::Grid, 1280), Place::Fill);
        assert_eq!(place(PageKind::ListDetail, 1920), Place::Fill);
    }

    #[test]
    fn settings_group_is_list_plus_content() {
        assert_eq!(settings_group_width(260), 1340);
    }
}
