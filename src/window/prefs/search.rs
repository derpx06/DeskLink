//! Finding a setting: the rows of each group with their search words and
//! synonyms (`ROWS`, `GROUPS`), and filtering the groups by a query.
//!
//! Sibling edges: none.

use super::*;
use crate::present::settings::keywords_of;

/// Every settings row inside `widget`.
pub(super) fn rows_in(widget: &gtk::Widget, found: &mut Vec<adw::PreferencesRow>) {
    if let Some(row) = widget.downcast_ref::<adw::PreferencesRow>() {
        found.push(row.clone());
    }
    let mut child = widget.first_child();
    while let Some(next) = child {
        rows_in(&next, found);
        child = next.next_sibling();
    }
}

/// The widget name of a row whose visibility is its own state (the glide
/// arrangement follows the glide switch): the search leaves it alone.
pub(super) const OWN_VISIBILITY: &str = "own-visibility";

/// A markup string as the plain text it shows ("Privacy &amp; security" is
/// "Privacy & security"); text that is not markup is itself.
pub(super) fn plain(markup: &str) -> String {
    gtk::pango::parse_markup(markup, '\0')
        .map_or_else(|_| markup.to_string(), |(_, text, _)| text.to_string())
}

/// A group as the search sees it: the group, its rows, and which of them
/// were shown before any search (a row hidden on purpose stays hidden).
pub(super) struct Searchable {
    group: adw::PreferencesGroup,
    rows: Vec<(adw::PreferencesRow, bool)>,
    shown: bool,
}

pub(super) fn searchable(groups: &[adw::PreferencesGroup]) -> Vec<Searchable> {
    groups
        .iter()
        .map(|group| {
            let mut rows = Vec::new();
            rows_in(group.upcast_ref(), &mut rows);
            Searchable {
                group: group.clone(),
                rows: rows
                    .into_iter()
                    .filter(|row| row.widget_name() != OWN_VISIBILITY)
                    .map(|row| {
                        let shown = row.is_visible();
                        (row, shown)
                    })
                    .collect(),
                shown: group.is_visible(),
            }
        })
        .collect()
}

/// Shows only the rows (and groups) whose title, line or search words hold
/// every word of `query`; a group whose own title does shows whole. True
/// when anything shows.
pub(super) fn filter_groups(groups: &[Searchable], query: &str) -> bool {
    // Typed text against the plain words of the rows, not their markup.
    let query = query.trim();
    let all_in = |text: &str| settings::holds(text, query);
    let mut any = false;
    for Searchable { group, rows, shown } in groups {
        let whole = query.is_empty() || all_in(&plain(&group.title()));
        let mut matching = 0;
        for (row, was_shown) in rows {
            let title = plain(&row.title());
            let mut text = format!("{title} {}", keywords_of(&title));
            if let Some(subtitle) = row
                .downcast_ref::<adw::ActionRow>()
                .and_then(|action| action.subtitle())
            {
                text.push(' ');
                text.push_str(&plain(&subtitle));
            }
            let matches = whole || all_in(&text);
            row.set_visible(*was_shown && matches);
            matching += usize::from(*was_shown && matches);
        }
        let visible = *shown && (matching > 0 || rows.is_empty());
        group.set_visible(visible);
        any |= visible;
    }
    any
}
