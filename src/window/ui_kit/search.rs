//! The one search field, and what goes with it: every search box in the
//! window is [`search_entry`] (or, for a box libadwaita builds itself,
//! [`dress`]): one height (40), a pill, the kit's search glyph, a clear
//! button, the accent ring on focus, flat in light and dark (`ui-kit.css`,
//! `.dl-search`). A search that finds nothing says what was searched and
//! offers "Clear search" ([`no_results`]); results mark what matched
//! ([`highlighted`]).
//!
//! Keys (`find::register` for a page's box): Ctrl+F focuses it, Escape clears
//! what is typed and a second Escape leaves, Enter acts on the first result
//! (each page's `connect_activate`).

use adw::prelude::*;

/// The class every search box carries.
pub(crate) const CLASS: &str = "dl-search";

/// A search box saying `placeholder` (also its accessible name).
pub(crate) fn search_entry(placeholder: &str) -> gtk::SearchEntry {
    let entry = gtk::SearchEntry::builder()
        .placeholder_text(placeholder)
        .hexpand(true)
        .build();
    entry.update_property(&[gtk::accessible::Property::Label(placeholder)]);
    dress(&entry);
    entry
}

/// Gives a search box made elsewhere (libadwaita's, a search bar's) the
/// kit's look.
pub(crate) fn dress(entry: &gtk::SearchEntry) {
    entry.add_css_class(CLASS);
}

/// The title of a search that found nothing: what was searched, in quotes.
pub(crate) fn nothing_matches(query: &str) -> String {
    format!("Nothing matches \u{201c}{}\u{201d}", query.trim())
}

/// The state shown when `entry`'s search finds nothing: a small picture,
/// [`nothing_matches`] (kept current with the box), `body`, and "Clear
/// search", which empties the box and puts the focus back in it.
pub(crate) fn no_results(entry: &gtk::SearchEntry, body: &str) -> super::banner::EmptyState {
    let state = super::banner::empty_state_illustrated(
        super::empty_scenes::EmptyKind::NoResults,
        &nothing_matches(&entry.text()),
        body,
    );
    follow(entry, &state.title, &state.root);
    state
}

/// Keeps `title` saying what `entry` searched, and puts "Clear search" at
/// the end of `root` (an empty state made elsewhere).
/// A state shared with another emptiness (a view with nothing in it) keeps
/// its own title while nothing is typed, and shows no button then.
pub(crate) fn follow(entry: &gtk::SearchEntry, title: &gtk::Label, root: &gtk::Box) {
    let clear = super::button(super::ButtonKind::Tonal, "Clear search", None);
    clear.set_halign(gtk::Align::Center);
    clear.add_css_class("dl-search-clear");
    let own = title.label();
    let searching = !entry.text().trim().is_empty();
    clear.set_visible(searching);
    if searching {
        title.set_label(&nothing_matches(&entry.text()));
    }
    let (weak, button) = (title.downgrade(), clear.downgrade());
    entry.connect_changed(move |entry| {
        let searching = !entry.text().trim().is_empty();
        if let Some(title) = weak.upgrade() {
            title.set_label(&if searching {
                nothing_matches(&entry.text())
            } else {
                own.to_string()
            });
        }
        if let Some(button) = button.upgrade() {
            button.set_visible(searching);
        }
    });
    let weak = entry.downgrade();
    clear.connect_clicked(move |_| {
        if let Some(entry) = weak.upgrade() {
            entry.set_text("");
            entry.grab_focus();
        }
    });
    root.append(&clear);
}

/// Pango markup for `text` with what `query` matched in bold on a tint of
/// the accent (bold alone shows in high contrast, where tints are dropped).
pub(crate) fn highlighted(text: &str, query: &str) -> String {
    let c = crate::application::token_color("dl_accent");
    let hex = format!(
        "#{:02x}{:02x}{:02x}",
        (c.red() * 255.0).round() as u8,
        (c.green() * 255.0).round() as u8,
        (c.blue() * 255.0).round() as u8
    );
    crate::window::palette_model::matched_runs(text, query)
        .into_iter()
        .map(|(run, on)| {
            let run = gtk::glib::markup_escape_text(&run);
            if on {
                format!("<span weight=\"bold\" bgcolor=\"{hex}\" bgalpha=\"25%\">{run}</span>")
            } else {
                run.to_string()
            }
        })
        .collect()
}

/// The first widget under `root`, in order, that is drawn and that `pick`
/// takes: what Enter in a search box acts on (the first result).
pub(crate) fn first_shown(
    root: &impl IsA<gtk::Widget>,
    pick: impl Fn(&gtk::Widget) -> bool,
) -> Option<gtk::Widget> {
    let mut stack = vec![root.as_ref().clone()];
    while let Some(widget) = stack.pop() {
        if !widget.is_visible() || !widget.is_child_visible() {
            continue;
        }
        if widget.is_mapped() && pick(&widget) {
            return Some(widget);
        }
        let mut children = Vec::new();
        let mut child = widget.first_child();
        while let Some(next) = child {
            child = next.next_sibling();
            children.push(next);
        }
        stack.extend(children.into_iter().rev());
    }
    None
}
