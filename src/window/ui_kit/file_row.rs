//! The one file row and file picture (spec: `docs/DESIGN-TOKENS.md`, "Files").
//!
//! A rounded 44 px picture on the left (the file's real preview from the
//! thumbnail worker: an image, a PDF's first page, a video frame; else a
//! quiet kind tile with one small neutral glyph; the folder glyph for a
//! folder), the name on one line (middle ellipsis), and a quiet meta line
//! "source · size · age". Hover and hairline dividers come from the
//! `.home-rows` list CSS.

use gtk::prelude::*;

/// Side of the picture, px.
pub(crate) const THUMB: i32 = 44;

/// The picture: real preview, else the kind tile. Neutral in every theme.
pub(crate) fn file_thumb(path: &std::path::Path, name: &str, dir: bool) -> gtk::Widget {
    let tile = crate::window::transfers::card_tile();
    // Named so the Files page's small-tile rules apply (small glyph, no badge).
    tile.set_widget_name("files-thumb");
    if let Some(base) = tile.child() {
        base.set_size_request(THUMB, THUMB);
        base.set_hexpand(false);
    }
    tile.set_halign(gtk::Align::Center);
    tile.set_valign(gtk::Align::Center);
    tile.add_css_class("home-row-thumb");
    if dir {
        tile.add_overlay(
            &gtk::Image::builder()
                .icon_name("desklink-folder-symbolic")
                .pixel_size(20)
                .halign(gtk::Align::Center)
                .valign(gtk::Align::Center)
                .css_classes(["files-glyph"])
                .accessible_role(gtk::AccessibleRole::Presentation)
                .build(),
        );
        return tile.upcast();
    }
    let kind = crate::thumbnails::kind_of(path);
    let key = std::fs::metadata(path).ok().and_then(|m| {
        Some(crate::thumbnails::cache_key(
            path,
            m.modified().ok()?,
            m.len(),
        ))
    });
    crate::window::transfers::fill_preview(&tile, key.as_deref(), path, name, kind);
    tile.upcast()
}

/// A clickable row: picture, name, "`meta` · age" (`modified` in ms since the
/// epoch; no age when 0). Put it in a box with the `home-rows` class.
pub(crate) fn file_row(
    path: &std::path::Path,
    name: &str,
    dir: bool,
    meta: &str,
    modified: i64,
) -> gtk::Button {
    let line = gtk::Box::builder().spacing(12).build();
    line.append(&file_thumb(path, name, dir));
    let words = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(2)
        .hexpand(true)
        .valign(gtk::Align::Center)
        .build();
    let title = gtk::Label::builder()
        .label(name)
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::Middle)
        .width_chars(8)
        .tooltip_text(name)
        .css_classes(["heading"])
        .build();
    words.append(&title);
    let age = if modified > 0 {
        crate::present::notes::modified_words(modified)
    } else {
        String::new()
    };
    let detail = if age.is_empty() {
        meta.to_string()
    } else {
        format!("{meta} · {age}")
    };
    let sub = gtk::Label::builder()
        .label(&detail)
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .width_chars(8)
        .tooltip_text(&detail)
        .css_classes(["dl-secondary", "caption"])
        .build();
    words.append(&sub);
    line.append(&words);
    let open = gtk::Button::builder()
        .child(&line)
        .css_classes(["home-row"])
        .build();
    open.update_property(&[gtk::accessible::Property::Label(&format!(
        "{name}, {detail}"
    ))]);
    open
}
