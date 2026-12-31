//! The Clipboard history tab of Notes & Clipboard: the last 20 items shared,
//! each with Copy and Pin as Snippet; and the Snippets tab's list. The
//! history is held in memory only and never lists an item a password manager
//! marked as a secret. The sharing switch is in the Clipboard tab's head
//! (`notes_clipboard`).
//!
//! Also the few widgets the pages of redesign wave C share: the stylesheet
//! (`wave-c.css`, loaded with the others, see `application::STYLESHEETS`) and the empty state.

use std::rc::Rc;

use adw::prelude::*;

use super::overview::preview_line;
use super::toast_from;
use super::ui_kit::{self, Tone};

/// An empty state (`UI-REDESIGN.md` 2.8.15): a 72 px circle with a glyph, a
/// title, up to three lines; the caller appends at most one filled button.
#[derive(Debug, Clone)]
pub(super) struct EmptyState {
    pub(super) root: gtk::Box,
    pub(super) title: gtk::Label,
    pub(super) body: gtk::Label,
    /// The one button that takes the step the words name (Ask on device…);
    /// hidden while there is none ([`EmptyState::set_step`]).
    pub(super) action: gtk::Button,
    step: std::rc::Rc<std::cell::RefCell<Option<super::requirements::Need>>>,
}

impl EmptyState {
    /// Shows `need`'s words and its fix as the one button, or (`None`) no
    /// button and the words as they are.
    pub(super) fn set_step(&self, need: Option<&super::requirements::Need>) {
        let label = need.and_then(|need| need.fix.label());
        self.action.set_visible(label.is_some());
        if let Some(label) = label {
            self.action.set_label(label);
        }
        if let Some(need) = need {
            self.body
                .set_label(&format!("{}. {}", need.title, need.detail));
        }
        self.step.replace(need.cloned());
    }
}

pub(super) fn empty_state(
    kind: ui_kit::empty_scenes::EmptyKind,
    title: &str,
    body: &str,
) -> EmptyState {
    let kit = ui_kit::banner::empty_state_illustrated(kind, title, body);
    let (root, title, body) = (kit.root, kit.title, kit.body);
    root.set_margin_top(32);
    root.set_margin_bottom(32);
    root.set_margin_start(16);
    root.set_margin_end(16);
    let action = super::ui_kit::button(super::ui_kit::ButtonKind::Tonal, "Ask on device", None);
    action.set_halign(gtk::Align::Center);
    action.set_visible(false);
    let step = std::rc::Rc::new(std::cell::RefCell::new(None::<super::requirements::Need>));
    let shown = std::rc::Rc::clone(&step);
    action.connect_clicked(move |button| {
        let need = shown.borrow().clone();
        if let Some(need) = need {
            super::requirements::run(button, &need);
        }
    });
    root.append(&action);
    EmptyState {
        root,
        title,
        body,
        action,
        step,
    }
}

/// What the history tab was drawn from: it is redrawn only when this changes.
/// `step` is what the phone still has to allow (its title), if anything.
pub(super) fn history_key(on: bool, step: Option<&super::requirements::Need>) -> String {
    serde_json::to_string(&(
        on,
        step.map(|need| (&need.title, need.fix.label())),
        crate::device_links::daemon::clipboard::password_detection(),
        crate::device_links::daemon::clipboard::clipboard_unchecked(),
        crate::device_links::daemon::clipboard::history()
            .iter()
            .map(|item| (item.text.clone(), item.from.clone(), item.at))
            .collect::<Vec<_>>(),
    ))
    .unwrap_or_default()
}

/// "From Pixel 9 · 2 min ago": a history row's second line.
fn history_subtitle(from: &str, at: u64, now: &gtk::glib::DateTime) -> String {
    let when = gtk::glib::DateTime::from_unix_local(at as i64)
        .map(|when| crate::present::when::time_label(now, &when))
        .unwrap_or_default();
    format!("From {from} · {when}")
}

const AT_PREFIX: &str = "clip-at:";

/// Brings the "2 min ago" of the history rows under `root` up to date, in
/// place: the list is rebuilt only when what was copied changes, not each
/// minute.
pub(super) fn refresh_times(root: &gtk::Widget) {
    let Ok(now) = gtk::glib::DateTime::now_local() else {
        return;
    };
    let mut stack = vec![root.clone()];
    while let Some(widget) = stack.pop() {
        if let (Some(row), Some(rest)) = (
            widget.downcast_ref::<adw::ActionRow>(),
            widget.widget_name().strip_prefix(AT_PREFIX),
        ) {
            if let Some((at, from)) = rest.split_once(':') {
                let words = history_subtitle(from, at.parse().unwrap_or(0), &now);
                let words = gtk::glib::markup_escape_text(&words);
                if row.subtitle().as_deref() != Some(words.as_str()) {
                    row.set_subtitle(&words);
                }
            }
        }
        let mut child = widget.first_child();
        while let Some(next) = child {
            child = next.next_sibling();
            stack.push(next);
        }
    }
}

/// The line under the sharing switch: what is shared and what is not.
pub(super) fn sharing_note() -> &'static str {
    match crate::device_links::daemon::clipboard::password_detection() {
        Some(true) => "Copy on the device, paste on the computer, and back. Passwords are never shared.",
        Some(false) => {
            "Copy on the device, paste on the computer, and back. Password detection isn't available in \
             this session, so copied passwords are shared too."
        }
        None => "Copy on the device, paste on the computer, and back.",
    }
}

/// A list of kit rows with a name for screen readers.
fn group(label: &str, rows: &[adw::ActionRow]) -> gtk::ListBox {
    let list = ui_kit::row_group(rows);
    // Flat rows with a hairline between, not a card.
    list.add_css_class("dl-flat");
    list.update_property(&[gtk::accessible::Property::Label(label)]);
    list
}

/// A row that copies `value` when activated, and says so.
fn copy_on_activate(row: &adw::ActionRow, value: String) {
    row.set_activatable(true);
    row.add_css_class("dl-activatable");
    row.connect_activated(move |row| {
        row.clipboard().set_text(&value);
        toast_from(row, "Copied");
    });
}

/// The whole text as a tooltip, capped, for a row that shows a cut preview.
fn full_text_tip(row: &adw::ActionRow, text: &str) {
    let tip: String = text.chars().take(400).collect();
    row.set_tooltip_text(Some(&tip));
}

/// The clipboard history: a quiet line about what could not be checked, then
/// the list (the sharing switch and its words are above it, in the tab).
/// Empty it teaches: sharing off has "Turn on sharing" (`turn_on`); on, it
/// carries "Ask on device" while the phone has yet to allow it (`step`).
pub(super) fn history_box(
    on: bool,
    step: Option<&super::requirements::Need>,
    turn_on: Rc<dyn Fn()>,
) -> gtk::Box {
    history_rows(
        crate::device_links::daemon::clipboard::history(),
        on,
        step,
        turn_on,
    )
}

/// [`history_box`] for these `items` (newest first).
pub(super) fn history_rows(
    items: Vec<crate::device_links::daemon::clipboard::ClipboardItem>,
    on: bool,
    step: Option<&super::requirements::Need>,
    turn_on: Rc<dyn Fn()>,
) -> gtk::Box {
    let rows = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .build();
    if crate::device_links::daemon::clipboard::clipboard_unchecked() {
        let quiet = gtk::Label::builder()
            .label("Clipboard not shared: could not check it.")
            .xalign(0.0)
            .wrap(true)
            .css_classes(["dl-secondary"])
            .build();
        rows.append(&quiet);
    }
    if items.is_empty() {
        let empty = if on {
            let empty = empty_state(
                ui_kit::empty_scenes::EmptyKind::Clipboard,
                "Nothing copied yet",
                "Text you copy here or on the device appears here, ready to copy again.",
            );
            empty.set_step(step);
            empty
        } else {
            let empty = empty_state(
                ui_kit::empty_scenes::EmptyKind::Clipboard,
                "Clipboard sharing is off",
                "Turn it on to copy on one device and paste on the other. Nothing is shared until you do.",
            );
            let turn = ui_kit::button(ui_kit::ButtonKind::Primary, "Turn on sharing", None);
            turn.set_halign(gtk::Align::Center);
            turn.connect_clicked(move |_| turn_on());
            empty.root.append(&turn);
            empty
        };
        rows.append(&empty.root);
        return rows;
    }
    let now = gtk::glib::DateTime::now_local().ok();
    let mut list_rows = Vec::new();
    for item in items {
        let from = item
            .from
            .clone()
            .unwrap_or_else(|| "this computer".to_string());
        let preview = preview_line(&item.text);
        let row = ui_kit::list_row(
            if item.from.is_some() {
                "desklink-device-phone-symbolic"
            } else {
                "desklink-device-desktop-symbolic"
            },
            Tone::Neutral,
            &preview,
            now.as_ref()
                .map(|now| history_subtitle(&from, item.at, now))
                .as_deref(),
        );
        row.set_widget_name(&format!("{AT_PREFIX}{}:{from}", item.at));
        row.set_title_lines(2);
        row.add_css_class("dl-mono-row");
        full_text_tip(&row, &item.text);
        copy_on_activate(&row, item.text.clone());

        // F6: keep it as a snippet, here and on the phone.
        let pin = ui_kit::icon_button("desklink-keep-symbolic", "Pin as a snippet");
        pin.update_property(&[gtk::accessible::Property::Label(&format!(
            "Pin {preview} as a snippet"
        ))]);
        let value = item.text.clone();
        pin.connect_clicked(
            move |button| match crate::device_links::notes::add_snippet(&value) {
                Ok(()) => toast_from(button, "Pinned to snippets"),
                Err(error) => toast_from(button, &error),
            },
        );
        let copy = ui_kit::icon_button("desklink-content-copy-symbolic", "Copy");
        copy.update_property(&[gtk::accessible::Property::Label(&format!("Copy {preview}"))]);
        let value = item.text.clone();
        copy.connect_clicked(move |button| {
            button.clipboard().set_text(&value);
            toast_from(button, "Copied");
        });
        for button in [&pin, &copy] {
            button.set_valign(gtk::Align::Center);
        }
        row.add_suffix(&pin);
        row.add_suffix(&copy);
        list_rows.push(row);
    }
    rows.append(&group("Clipboard history", &list_rows));
    rows
}

/// Fills (or fills again) `holder` with the snippets. The field at the top is
/// made once and stays: a sync that lands while someone types in it redraws the
/// list only.
pub(super) fn fill_snippets(holder: &gtk::Box) {
    let adding = holder.first_child().unwrap_or_else(|| {
        holder.set_spacing(12);
        let adding = add_snippet_row();
        holder.append(&adding);
        adding.upcast()
    });
    while let Some(old) = adding.next_sibling() {
        holder.remove(&old);
    }
    holder.append(&snippets_list());
}

fn add_snippet_row() -> gtk::Box {
    // Typed in, with or without a phone: a field and Add, on the page.
    let add = gtk::Entry::builder()
        .placeholder_text("Add a snippet")
        .hexpand(true)
        .build();
    add.set_widget_name("snippet-entry");
    add.update_property(&[gtk::accessible::Property::Label("Add a snippet")]);
    let submit = ui_kit::button(ui_kit::ButtonKind::Tonal, "Add", None);
    let save = {
        let entry = add.downgrade();
        move || {
            let Some(entry) = entry.upgrade() else {
                return;
            };
            if entry.text().trim().is_empty() {
                toast_from(&entry, "Type the text to keep first");
                entry.grab_focus();
                return;
            }
            match crate::device_links::notes::add_snippet(&entry.text()) {
                Ok(()) => {
                    entry.set_text("");
                    toast_from(&entry, "Snippet added");
                }
                Err(error) => toast_from(&entry, &error),
            }
        }
    };
    add.connect_activate({
        let save = save.clone();
        move |_| save()
    });
    submit.connect_clicked(move |_| save());
    let adding = gtk::Box::builder().spacing(8).margin_bottom(4).build();
    adding.append(&add);
    adding.append(&submit);
    adding
}

/// Snippets (F6): texts kept to paste again, synced with the phone. Copy on
/// click; remove with the bin.
fn snippets_list() -> gtk::Widget {
    let snippets = crate::device_links::notes::snippets();
    if snippets.is_empty() {
        let empty = empty_state(
            ui_kit::empty_scenes::EmptyKind::Clipboard,
            "Keep the text you paste often",
            "An address, a sign-off, a meeting link. Add it above, or pin it from the \
             clipboard history, and it is here and on your phone.",
        );
        return empty.root.upcast();
    }
    let mut list_rows = Vec::new();
    for snippet in snippets {
        let label = snippet.label();
        let row = ui_kit::list_row("desklink-keep-symbolic", Tone::Accent, &label, None);
        row.set_title_lines(2);
        row.add_css_class("dl-mono-row");
        full_text_tip(&row, &snippet.text);
        copy_on_activate(&row, snippet.text.clone());

        let copy = ui_kit::icon_button("desklink-content-copy-symbolic", "Copy");
        copy.update_property(&[gtk::accessible::Property::Label(&format!("Copy {label}"))]);
        let value = snippet.text.clone();
        copy.connect_clicked(move |button| {
            button.clipboard().set_text(&value);
            toast_from(button, "Copied");
        });
        let remove = ui_kit::icon_button("desklink-delete-symbolic", "Remove snippet");
        remove.update_property(&[gtk::accessible::Property::Label(&format!(
            "Remove snippet {label}"
        ))]);
        let id = snippet.id.clone();
        remove.connect_clicked(move |button| {
            if crate::device_links::notes::delete_snippet(&id) {
                toast_from(button, "Snippet removed");
            } else {
                toast_from(button, "Could not remove the snippet");
            }
        });
        for button in [&copy, &remove] {
            button.set_valign(gtk::Align::Center);
        }
        row.add_suffix(&copy);
        row.add_suffix(&remove);
        list_rows.push(row);
    }
    group("Snippets", &list_rows).upcast()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sync that lands while a snippet is typed redraws the list, not the
    /// field. (Needs a display.)
    #[test]
    fn a_half_typed_snippet_survives_a_redraw() {
        crate::test_display::run(|| {
            let resources = crate::load_resources().expect("the bundled resources");
            gtk::gio::resources_register(&resources);
            let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
            fill_snippets(&holder);
            let entry = || {
                super::super::named_widgets(holder.upcast_ref(), "snippet-entry")
                    .into_iter()
                    .find_map(|w| w.downcast::<gtk::Entry>().ok())
                    .expect("the field")
            };
            entry().set_text("half a sen");
            let list = holder.last_child();
            fill_snippets(&holder);
            assert_eq!(entry().text(), "half a sen");
            assert_ne!(holder.last_child(), list, "the list is drawn again");
            assert_eq!(holder.observe_children().n_items(), 2);
        });
    }

    /// "2 h ago" moves on without the list being rebuilt. (Needs a display.)
    #[test]
    fn the_times_of_the_history_rows_are_refreshed_in_place() {
        crate::test_display::run(|| {
            let now = gtk::glib::DateTime::now_local().unwrap();
            let at = now.to_unix() as u64;
            let row = ui_kit::list_row(
                "desklink-device-phone-symbolic",
                Tone::Neutral,
                "git push",
                Some(&history_subtitle("Pixel 9", at - 3 * 3600, &now)),
            );
            row.set_widget_name(&format!("{AT_PREFIX}{}:Pixel 9", at - 3 * 3600));
            let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
            holder.append(&row);
            assert_eq!(row.subtitle().unwrap(), "From Pixel 9 · 3 h ago");
            // Later: the row's own time says so, nothing else changed.
            row.set_widget_name(&format!("{AT_PREFIX}{}:Pixel 9", at - 20));
            refresh_times(holder.upcast_ref());
            assert_eq!(row.subtitle().unwrap(), "From Pixel 9 · Just now");
        });
    }
}
