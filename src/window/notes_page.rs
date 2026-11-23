//! The page options of a note: icon, cover, font, width and small text.
//! They are meta fields (`icon`, `cover`, `font`, `width`, `small`), so they
//! sync with the phone and never touch the note's text. A token this build
//! does not know (a later phone's) is kept as it is and shown as the default.
//!
//! Sibling edges: `notes_editor` (shows them, hosts the button).

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use serde_json::{json, Value};

use crate::device_links::notes::Note;

pub(super) const FONTS: [&str; 3] = ["default", "serif", "mono"];
pub(super) const WIDTHS: [&str; 2] = ["default", "wide"];
/// `none` is the neutral value: a cover cannot be written empty.
pub(super) const COVERS: [&str; 8] = [
    "none", "red", "orange", "yellow", "green", "blue", "purple", "grey",
];
const ICON_CODE_POINTS: usize = 8;
const TEXT_WIDTH: i32 = 720;
const WIDE_WIDTH: i32 = 1040;

/// What a note's page options come to on screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PageLook {
    pub(super) icon: String,
    /// A CSS class of the text view, or none for the default font.
    pub(super) font_class: Option<&'static str>,
    pub(super) width: i32,
    pub(super) small: bool,
    /// The token of a cover this build draws.
    pub(super) cover: Option<&'static str>,
}

fn known(list: &[&'static str], token: &str) -> Option<&'static str> {
    list.iter().copied().find(|t| *t == token)
}

pub(super) fn look_of(note: &Note) -> PageLook {
    PageLook {
        icon: note.field_str("icon").to_string(),
        font_class: match note.field_str("font") {
            "serif" => Some("note-font-serif"),
            "mono" => Some("note-font-mono"),
            _ => None,
        },
        width: if note.field_str("width") == "wide" {
            WIDE_WIDTH
        } else {
            TEXT_WIDTH
        },
        small: note.field_bool("small"),
        cover: known(&COVERS, note.field_str("cover")).filter(|c| *c != "none"),
    }
}

pub(super) struct Options {
    pub(super) button: gtk::MenuButton,
    icon: gtk::Entry,
    font: gtk::DropDown,
    width: gtk::DropDown,
    cover: gtk::DropDown,
    small: gtk::Switch,
    /// Setting the controls from a note, not the person choosing.
    syncing: Cell<bool>,
}

fn drop_down(label: &str, items: &[&str]) -> (gtk::Box, gtk::DropDown) {
    let names: Vec<String> = items
        .iter()
        .map(|t| {
            let mut c = t.chars();
            c.next()
                .map(|f| f.to_uppercase().chain(c).collect())
                .unwrap_or_default()
        })
        .collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let drop = gtk::DropDown::from_strings(&refs);
    drop.set_hexpand(true);
    drop.update_property(&[gtk::accessible::Property::Label(label)]);
    let row = gtk::Box::builder().spacing(12).build();
    row.append(
        &gtk::Label::builder()
            .label(label)
            .xalign(0.0)
            .width_chars(8)
            .build(),
    );
    row.append(&drop);
    (row, drop)
}

impl Options {
    pub(super) fn new() -> Rc<Self> {
        let button = gtk::MenuButton::builder()
            .icon_name("desklink-edit-note-symbolic")
            .tooltip_text("Page options")
            .valign(gtk::Align::Center)
            .css_classes(["dl-icon-btn"])
            .build();
        button.update_property(&[gtk::accessible::Property::Label("Page options")]);
        let icon = gtk::Entry::builder()
            .placeholder_text("Emoji")
            .max_length(ICON_CODE_POINTS as i32)
            .hexpand(true)
            .build();
        icon.update_property(&[gtk::accessible::Property::Label("Page icon")]);
        let (font_row, font) = drop_down("Font", &FONTS);
        let (width_row, width) = drop_down("Width", &WIDTHS);
        let (cover_row, cover) = drop_down("Cover", &COVERS);
        let small = gtk::Switch::builder().valign(gtk::Align::Center).build();
        small.update_property(&[gtk::accessible::Property::Label("Small text")]);
        let small_row = gtk::Box::builder().spacing(12).build();
        small_row.append(
            &gtk::Label::builder()
                .label("Small text")
                .xalign(0.0)
                .hexpand(true)
                .build(),
        );
        small_row.append(&small);
        let icon_row = gtk::Box::builder().spacing(12).build();
        icon_row.append(
            &gtk::Label::builder()
                .label("Icon")
                .xalign(0.0)
                .width_chars(8)
                .build(),
        );
        icon_row.append(&icon);
        let list = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(10)
            .margin_top(10)
            .margin_bottom(10)
            .margin_start(12)
            .margin_end(12)
            .width_request(280)
            .build();
        for row in [&icon_row, &cover_row, &font_row, &width_row, &small_row] {
            list.append(row);
        }
        let popover = gtk::Popover::new();
        popover.set_child(Some(&list));
        button.set_popover(Some(&popover));
        Rc::new(Self {
            button,
            icon,
            font,
            width,
            cover,
            small,
            syncing: Cell::new(false),
        })
    }

    /// Shows what `note` has.
    pub(super) fn show(&self, note: Option<&Note>) {
        self.syncing.set(true);
        let at =
            |list: &[&str], token: &str| list.iter().position(|t| *t == token).unwrap_or(0) as u32;
        let (icon, font, width, cover, small) = note.map_or(("", "", "", "", false), |n| {
            (
                n.field_str("icon"),
                n.field_str("font"),
                n.field_str("width"),
                n.field_str("cover"),
                n.field_bool("small"),
            )
        });
        if self.icon.text() != icon {
            self.icon.set_text(icon);
        }
        self.font.set_selected(at(&FONTS, font));
        self.width.set_selected(at(&WIDTHS, width));
        self.cover.set_selected(at(&COVERS, cover));
        self.small.set_active(small);
        self.button
            .set_sensitive(note.is_some_and(|n| !n.is_trashed()));
        self.syncing.set(false);
    }

    /// `write(field, value)` runs when the person changes an option.
    pub(super) fn connect(self: &Rc<Self>, write: impl Fn(&str, Value) + 'static) {
        let write = Rc::new(write);
        let me = Rc::downgrade(self);
        let w = write.clone();
        self.icon.connect_changed(move |entry| {
            if me.upgrade().is_some_and(|o| o.syncing.get()) {
                return;
            }
            let icon: String = entry.text().chars().take(ICON_CODE_POINTS).collect();
            w("icon", json!(icon));
        });
        for (drop, field, list) in [
            (&self.font, "font", &FONTS[..]),
            (&self.width, "width", &WIDTHS[..]),
            (&self.cover, "cover", &COVERS[..]),
        ] {
            let (me, w) = (Rc::downgrade(self), write.clone());
            drop.connect_selected_notify(move |drop| {
                if me.upgrade().is_some_and(|o| o.syncing.get()) {
                    return;
                }
                if let Some(token) = list.get(drop.selected() as usize) {
                    w(field, json!(token));
                }
            });
        }
        let (me, w) = (Rc::downgrade(self), write);
        self.small.connect_active_notify(move |switch| {
            if me.upgrade().is_some_and(|o| o.syncing.get()) {
                return;
            }
            w("small", json!(switch.is_active()));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_links::notes::set_field_in_test as set;

    #[test]
    fn page_options_map_to_what_is_drawn_and_unknown_tokens_fall_back() {
        let mut note = Note::default();
        assert_eq!(
            look_of(&note),
            PageLook {
                icon: String::new(),
                font_class: None,
                width: TEXT_WIDTH,
                small: false,
                cover: None
            }
        );
        set(&mut note, "icon", json!("🔥"));
        set(&mut note, "font", json!("serif"));
        set(&mut note, "width", json!("wide"));
        set(&mut note, "small", json!(true));
        set(&mut note, "cover", json!("blue"));
        let look = look_of(&note);
        assert_eq!(
            (
                look.icon.as_str(),
                look.font_class,
                look.width,
                look.small,
                look.cover
            ),
            (
                "🔥",
                Some("note-font-serif"),
                WIDE_WIDTH,
                true,
                Some("blue")
            )
        );
        // A later phone's tokens: kept in the meta, shown as the default.
        set(&mut note, "font", json!("handwriting"));
        set(&mut note, "cover", json!("sunset"));
        let look = look_of(&note);
        assert_eq!((look.font_class, look.cover), (None, None));
        assert_eq!(note.field_str("cover"), "sunset", "never rewritten");
    }
}
