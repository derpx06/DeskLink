//! Home's Notes card: the newest notes from the Notes page (a click opens
//! that note in the editor) and one New note button, which opens a new, empty
//! note in the editor. Notes are written there, never in a field on Home.
//!
//! Notes are desk data: the card reads them with the phone away too.

use super::cards::{empty_note, page_button, widget_card, Head};
use super::*;
use crate::device_links::notes;

/// How many notes the card lists.
const SHOWN: usize = 3;

/// "No notes yet", "1 note", "5 notes".
pub(super) fn notes_words(count: usize) -> String {
    match count {
        0 => "No notes yet".to_string(),
        1 => "1 note".to_string(),
        n => format!("{n} notes"),
    }
}

pub(super) fn notes_card(win: &DesklinkWindow, device: &DeviceView) -> gtk::Box {
    let all = notes::notes();
    let body = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .build();
    if all.is_empty() {
        body.append(&empty_note(
            "No notes yet. Start one and it shows here.",
        ));
    }
    for note in all.iter().take(SHOWN) {
        // Two lines, always: the title on its whole width, then the first
        // words (the age alone when there are none) and the age at the end.
        let line = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(2)
            .build();
        let title = ellipsized(&note.label(), &["heading"]);
        title.set_xalign(0.0);
        title.set_tooltip_text(Some(&note.label()));
        line.append(&title);
        let preview = crate::window::notes::preview_of(note);
        let age = crate::window::notes::modified_words(note.modified);
        let second = gtk::Box::builder().spacing(12).build();
        // No words: the age takes the line itself, at its start.
        let detail = ellipsized(
            if preview.is_empty() { &age } else { &preview },
            &["dl-secondary", "caption"],
        );
        detail.set_xalign(0.0);
        detail.set_hexpand(true);
        second.append(&detail);
        if !preview.is_empty() {
            second.append(&text(&age, &["dl-secondary", "caption", "numeric"]));
        }
        line.append(&second);
        let open = gtk::Button::builder()
            .child(&line)
            .css_classes(["home-note"])
            .build();
        open.update_property(&[gtk::accessible::Property::Label(&format!(
            "Open the note {}",
            note.label()
        ))]);
        let (window, id) = (win.downgrade(), note.id.clone());
        open.connect_clicked(move |_| {
            if let Some(window) = window.upgrade() {
                window.open_note(&id);
            }
        });
        body.append(&open);
    }
    // One control: New note. It opens the Notes page in a new, empty note
    // with the title field focused (`DesklinkWindow::new_note`).
    let new = button(ButtonKind::Tonal, "New note", Some("desklink-add-symbolic"));
    new.set_halign(gtk::Align::Start);
    new.set_valign(if all.is_empty() {
        gtk::Align::Start
    } else {
        gtk::Align::End
    });
    new.set_vexpand(!all.is_empty());
    new.set_widget_name("home-new-note");
    let window = win.downgrade();
    new.connect_clicked(move |_| {
        if let Some(window) = window.upgrade() {
            window.new_note();
        }
    });
    body.append(&new);
    if phone_away(device) {
        body.append(&wrapped(
            &format!("Notes sync with {} when it is back.", device.name),
            &["dl-secondary"],
        ));
    }
    let card = widget_card(
        Head {
            icon: "desklink-edit-note-symbolic",
            tone: "amber",
            title: "Notes",
            count: None,
            subtitle: &if all.is_empty() {
                String::new()
            } else {
                notes_words(all.len())
            },
            end: Some(page_button("All notes", "notes").upcast_ref()),
            stale: false,
        },
        &body,
    );
    card.set_widget_name("home-notes");
    card.add_css_class("home-card-notes");
    card
}
