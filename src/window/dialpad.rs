//! The dial pad: a number field, the 12 keys, contact suggestions and the
//! numbers dialled from here lately. Call hands the number to the one
//! confirmation every dial goes through (emergency refusal, premium
//! warning, digits only), so nothing here places a call.

use std::rc::Rc;

use adw::prelude::*;

use super::ui_kit::{self, ButtonKind};
use super::DesklinkWindow;
use crate::device_links::contacts::Contact;

/// The longest number the field takes (`calls::dial_number` allows 24 digits).
const MAX_CHARS: usize = 32;
const KEYS: [&str; 12] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "*", "0", "#"];

/// `text` after pressing `key`: `*` and `#` are never added (the phone
/// would run them as codes), a `+` only first.
pub(crate) fn press(text: &str, key: &str) -> String {
    let allowed = match key {
        "+" => text.is_empty(),
        _ => key.len() == 1 && key.chars().all(|c| c.is_ascii_digit()),
    };
    if !allowed || text.chars().count() >= MAX_CHARS {
        return text.to_string();
    }
    format!("{text}{key}")
}

/// Contacts whose name or number holds `query`: up to `limit` (name, number).
pub(crate) fn suggestions(
    contacts: &[Contact],
    query: &str,
    limit: usize,
) -> Vec<(String, String)> {
    let query = query.trim().to_lowercase();
    let digits: String = query.chars().filter(char::is_ascii_digit).collect();
    if query.is_empty() {
        return Vec::new();
    }
    contacts
        .iter()
        .filter_map(|contact| {
            let by_name = contact.name.to_lowercase().contains(&query);
            contact
                .phones
                .iter()
                .find(|phone| {
                    by_name
                        || (!digits.is_empty()
                            && phone
                                .number
                                .chars()
                                .filter(char::is_ascii_digit)
                                .collect::<String>()
                                .contains(&digits))
                })
                .map(|phone| (contact.name.clone(), phone.number.clone()))
        })
        .take(limit)
        .collect()
}

/// The pad's widgets, for the dialog and for tests.
#[cfg_attr(not(test), allow(dead_code))] // keys and call are read by the tests
pub(crate) struct Pad {
    pub(crate) root: gtk::Box,
    pub(crate) entry: gtk::Entry,
    pub(crate) keys: Vec<gtk::Button>,
    pub(crate) call: gtk::Button,
}

/// A flat row that is one button: an icon, a line (and a smaller one), `accessible`
/// as its name for a screen reader.
fn list_button(icon: &str, title: &str, detail: Option<&str>, accessible: &str) -> gtk::Button {
    let line = gtk::Box::builder().spacing(12).build();
    line.append(
        &gtk::Image::builder()
            .icon_name(icon)
            .css_classes(["dl-term-glyph"])
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build(),
    );
    let words = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .hexpand(true)
        .valign(gtk::Align::Center)
        .build();
    let title = gtk::Label::builder()
        .label(title)
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .build();
    words.append(&title);
    if let Some(detail) = detail {
        words.append(
            &gtk::Label::builder()
                .label(crate::bidi::ltr_run(detail))
                .xalign(0.0)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .css_classes(["dl-number"])
                .build(),
        );
    }
    line.append(&words);
    let button = gtk::Button::builder()
        .child(&line)
        .css_classes(["dl-list-button"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(accessible)]);
    button
}

/// Builds the pad. `on_call` gets the typed number when Call (or Enter) is
/// used; it is not called for an empty field.
pub(crate) fn pad(
    contacts: Vec<Contact>,
    recents: Vec<String>,
    on_call: impl Fn(String) + 'static,
    on_clear: impl Fn() + 'static,
    on_close: impl Fn() + 'static,
) -> Pad {
    let root = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(12)
        .margin_end(12)
        .build();
    let entry = gtk::Entry::builder()
        .placeholder_text("Number or name")
        .input_purpose(gtk::InputPurpose::Phone)
        .css_classes(["dl-dial-entry"])
        .max_length(MAX_CHARS as i32)
        .build();
    entry.update_property(&[gtk::accessible::Property::Label("Number or contact name")]);
    // A cross inside the field wipes what was typed; it shows only with text.
    entry.set_secondary_icon_name(Some("desklink-close-symbolic"));
    entry.set_secondary_icon_tooltip_text(Some("Clear the number"));
    entry.set_secondary_icon_activatable(true);
    entry.set_secondary_icon_sensitive(false);
    entry.connect_icon_press(|entry, _| entry.set_text(""));
    // A cross beside it closes the pad.
    let close = ui_kit::icon_button("desklink-close-symbolic", "Close the dial pad");
    close.connect_clicked(move |_| on_close());
    entry.set_hexpand(true);
    let top = gtk::Box::builder().spacing(8).build();
    top.append(&entry);
    top.append(&close);
    root.append(&top);

    let suggested = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(4)
        .build();
    root.append(&suggested);

    let on_call = Rc::new(on_call);
    let grid = gtk::Grid::builder()
        .row_spacing(8)
        .column_spacing(8)
        .halign(gtk::Align::Center)
        .build();
    let mut keys = Vec::new();
    for (index, key) in KEYS.iter().enumerate() {
        let button = gtk::Button::builder()
            .label(*key)
            .width_request(72)
            .height_request(52)
            .css_classes(["dl-key"])
            .build();
        button.set_widget_name(&format!("key-{key}"));
        if matches!(*key, "*" | "#") {
            // Refused everywhere: shown for the familiar shape, never pressed.
            button.set_sensitive(false);
            button.set_tooltip_text(Some("Codes cannot be dialled from the computer"));
        } else {
            let entry = entry.clone();
            button.connect_clicked(move |_| {
                let text = press(&entry.text(), key);
                entry.set_text(&text);
                entry.set_position(-1);
            });
        }
        grid.attach(&button, (index % 3) as i32, (index / 3) as i32, 1, 1);
        keys.push(button);
    }
    root.append(&grid);

    let call = ui_kit::button(ButtonKind::Primary, "Call", Some("desklink-call-symbolic"));
    call.set_halign(gtk::Align::Center);
    call.set_sensitive(false);
    call.update_property(&[gtk::accessible::Property::Label(
        "Call this number on the phone",
    )]);
    root.append(&call);

    let fire = {
        // Weak: the entry's own `activate` handler holds this, and a strong
        // reference would keep the entry (and the dialog's widgets) alive.
        let (entry, on_call) = (entry.downgrade(), on_call.clone());
        move || {
            let Some(entry) = entry.upgrade() else { return };
            let text = entry.text().to_string();
            if !text.trim().is_empty() {
                on_call(text)
            }
        }
    };
    {
        let fire = fire.clone();
        call.connect_clicked(move |_| fire());
    }
    entry.connect_activate(move |_| fire());

    // Suggestions follow what is typed; the Call button waits for text.
    {
        let (call, suggested, entry2) = (call.clone(), suggested.clone(), entry.downgrade());
        entry.connect_changed(move |entry| {
            let text = entry.text();
            call.set_sensitive(!text.trim().is_empty());
            entry.set_secondary_icon_sensitive(!text.is_empty());
            while let Some(child) = suggested.first_child() {
                suggested.remove(&child);
            }
            for (name, number) in suggestions(&contacts, &text, 4) {
                let row = list_button(
                    "desklink-person-symbolic",
                    &name,
                    Some(&number),
                    &format!("{name}, {number}"),
                );
                let entry = entry2.clone();
                row.connect_clicked(move |_| {
                    if let Some(entry) = entry.upgrade() {
                        entry.set_text(&number);
                        entry.set_position(-1);
                    }
                });
                suggested.append(&row);
            }
        });
    }

    if !recents.is_empty() {
        // Recent: the numbers dialled from here, each a row that calls it
        // again, and one way to forget them all.
        let head = gtk::Box::builder().spacing(8).build();
        head.append(
            &gtk::Label::builder()
                .label("Recent")
                .xalign(0.0)
                .hexpand(true)
                .valign(gtk::Align::Center)
                .css_classes(["dl-section"])
                .accessible_role(gtk::AccessibleRole::Heading)
                .build(),
        );
        let clear = ui_kit::button(ButtonKind::Text, "Clear recent", None);
        clear.connect_clicked(move |_| on_clear());
        head.append(&clear);
        root.append(&head);
        let list = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .build();
        list.update_property(&[gtk::accessible::Property::Label("Recent numbers")]);
        for number in recents {
            let row = list_button(
                "desklink-schedule-symbolic",
                &crate::bidi::ltr_run(&number),
                None,
                &format!("Call back {number}"),
            );
            row.set_widget_name(&format!("recent:{number}"));
            row.set_tooltip_text(Some(&format!("Call back {number}")));
            let on_call = on_call.clone();
            row.connect_clicked(move |_| on_call(number.clone()));
            list.append(&row);
        }
        root.append(&list);
    }
    Pad {
        root,
        entry,
        keys,
        call,
    }
}

/// The phone a number dialled from `selected`'s pad goes to. One out of that
/// phone's contacts or recents goes to it alone (`confirm_dial` says so if it
/// cannot call); one typed by hand may go to `able`, a phone that can.
fn dial_with(
    number: &str,
    selected: Option<&str>,
    contacts: &[Contact],
    recents: &[String],
    able: Option<String>,
) -> Option<String> {
    let digits = |text: &str| {
        text.chars()
            .filter(char::is_ascii_digit)
            .collect::<String>()
    };
    let typed = digits(number);
    let theirs = contacts
        .iter()
        .flat_map(|contact| &contact.phones)
        .map(|phone| &phone.number)
        .chain(recents)
        .any(|known| digits(known) == typed);
    selected.filter(|_| theirs).map(str::to_string).or(able)
}

/// Opens the dial pad over `win` for the selected phone's contacts.
pub(super) fn show(win: &DesklinkWindow) {
    let selected = win.selected_id();
    let contacts = selected
        .as_deref()
        .map(crate::device_links::contacts::list_for_search)
        .unwrap_or_default();
    let recents = selected
        .as_deref()
        .map(crate::device_links::dial_recents::load)
        .unwrap_or_default();
    let dialog = adw::Dialog::builder()
        .title("Dial")
        .content_width(340)
        .build();
    let (weak_dialog, weak_win) = (dialog.downgrade(), win.downgrade());
    let (clear_dialog,) = (dialog.downgrade(),);
    let close_dialog = dialog.downgrade();
    let (theirs, their_recents, phone) = (contacts.clone(), recents.clone(), selected.clone());
    let pad = pad(
        contacts,
        recents,
        move |number| {
            if let Some(dialog) = weak_dialog.upgrade() {
                dialog.close();
            }
            if let Some(win) = weak_win.upgrade() {
                let caller = dial_with(
                    &number,
                    phone.as_deref(),
                    &theirs,
                    &their_recents,
                    super::calls::selected_caller(&win),
                );
                super::confirm_dial(&win, &number, caller.as_deref());
            }
        },
        move || {
            if let Some(id) = &selected {
                crate::device_links::dial_recents::clear(id);
            }
            if let Some(dialog) = clear_dialog.upgrade() {
                dialog.close();
            }
        },
        move || {
            if let Some(dialog) = close_dialog.upgrade() {
                dialog.close();
            }
        },
    );
    dialog.set_child(Some(&pad.root));
    dialog.set_focus(Some(&pad.entry));
    dialog.present(Some(win));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_links::contacts::Phone;
    use std::cell::RefCell;

    fn contact(name: &str, number: &str) -> Contact {
        Contact {
            uid: name.into(),
            name: name.into(),
            phones: vec![Phone {
                kind: String::new(),
                number: number.into(),
            }],
            emails: vec![],
            org: None,
            note: None,
            photo: None,
        }
    }

    #[test]
    fn keys_add_digits_and_never_codes() {
        assert_eq!(press("12", "3"), "123");
        assert_eq!(press("12", "*"), "12");
        assert_eq!(press("12", "#"), "12");
        assert_eq!(press("", "+"), "+");
        assert_eq!(press("1", "+"), "1");
        assert_eq!(press(&"1".repeat(MAX_CHARS), "2").len(), MAX_CHARS);
    }

    /// One phone's contacts and recents never go out through another.
    #[test]
    fn a_number_from_one_phone_is_not_dialled_through_another() {
        let book = [contact("Alice", "+1 555 0100")];
        let recents = ["555-0199".to_string()];
        let b = || Some("b".to_string());
        // `a` is selected and cannot call; `b` can.
        for number in ["+15550100", "5550199"] {
            assert_eq!(
                dial_with(number, Some("a"), &book, &recents, b()).as_deref(),
                Some("a"),
                "{number}"
            );
        }
        assert_eq!(dial_with("12345", Some("a"), &book, &recents, b()), b());
    }

    #[test]
    fn suggestions_match_names_and_digits() {
        let book = [
            contact("Alice Ng", "+1 555 0100"),
            contact("Bob", "555-0199"),
        ];
        assert_eq!(
            suggestions(&book, "ali", 4),
            [("Alice Ng".into(), "+1 555 0100".into())]
        );
        assert_eq!(suggestions(&book, "0199", 4).len(), 1);
        assert_eq!(suggestions(&book, "555", 1).len(), 1);
        assert!(suggestions(&book, "", 4).is_empty());
        assert!(suggestions(&book, "zed", 4).is_empty());
    }

    #[test]
    fn the_pad_types_calls_and_keeps_codes_out() {
        crate::test_display::run(|| {
            let called = Rc::new(RefCell::new(Vec::<String>::new()));
            let seen = called.clone();
            let pad = pad(
                vec![contact("Alice", "555 0100")],
                vec!["5550123".into()],
                move |n| seen.borrow_mut().push(n),
                || {},
                || {},
            );
            assert_eq!(pad.keys.len(), 12);
            assert!(!pad.call.is_sensitive(), "nothing typed");
            for key in &pad.keys {
                if key.is_sensitive() {
                    key.emit_clicked();
                }
            }
            let typed = pad.entry.text().to_string();
            assert_eq!(typed, "1234567890", "digits only");
            let by_label = |label: &str| {
                pad.keys
                    .iter()
                    .find(|k| k.label().as_deref() == Some(label))
                    .unwrap()
                    .clone()
            };
            assert!(!by_label("*").is_sensitive() && !by_label("#").is_sensitive());
            assert!(pad.call.is_sensitive());
            pad.call.emit_clicked();
            assert_eq!(called.borrow().as_slice(), ["1234567890"]);
            // A recent number calls back through the same path.
            let recent = super::super::named_widgets(pad.root.upcast_ref(), "recent:");
            assert_eq!(recent.len(), 1, "one recent number, one row");
            assert_eq!(recent[0].widget_name(), "recent:5550123");
            recent[0]
                .downcast_ref::<gtk::Button>()
                .expect("a row is one button")
                .emit_clicked();
            assert_eq!(called.borrow().last().map(String::as_str), Some("5550123"));
        });
    }
}
