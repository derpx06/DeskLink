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

/// The empty 44 px picture tile: neutral in every theme.
fn base_tile() -> gtk::Overlay {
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
    tile
}

/// A picture of one neutral glyph (a folder, a missing file, a transfer).
pub(crate) fn glyph_tile(glyph: &str) -> gtk::Widget {
    let tile = base_tile();
    tile.add_overlay(
        &gtk::Image::builder()
            .icon_name(glyph)
            .pixel_size(20)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .css_classes(["files-glyph"])
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build(),
    );
    tile.upcast()
}

/// The picture of a file that is gone: its kind's glyph, broken for an image.
pub(crate) fn missing_thumb(name: &str) -> gtk::Widget {
    glyph_tile(crate::window::transfers::missing_glyph(name))
}

/// The picture: real preview, else the kind tile. Neutral in every theme.
pub(crate) fn file_thumb(path: &std::path::Path, name: &str, dir: bool) -> gtk::Widget {
    if dir {
        return glyph_tile("desklink-folder-symbolic");
    }
    let key = std::fs::metadata(path).ok().and_then(|m| {
        Some(crate::thumbnails::cache_key(
            path,
            m.modified().ok()?,
            m.len(),
        ))
    });
    thumb_with_key(path, name, key.as_deref())
}

/// [`file_thumb`] for a file whose cache key the thumbnail worker already
/// gave (no stat on the main thread).
pub(crate) fn thumb_with_key(path: &std::path::Path, name: &str, key: Option<&str>) -> gtk::Widget {
    let tile = base_tile();
    let kind = crate::thumbnails::kind_of(path);
    crate::window::transfers::fill_preview(&tile, key, path, name, kind);
    tile.upcast()
}

/// "`meta` · age" (`modified` in ms since the epoch; no age when 0).
pub(crate) fn detail_words(meta: &str, modified: i64) -> String {
    let age = if modified > 0 {
        crate::window::notes::modified_words(modified)
    } else {
        String::new()
    };
    if age.is_empty() {
        meta.to_string()
    } else {
        format!("{meta} · {age}")
    }
}

/// The inside of every file row: `thumb`, the name (one line, middle
/// ellipsis) and the meta line under it.
pub(crate) fn file_line(thumb: &impl IsA<gtk::Widget>, name: &str, detail: &str) -> gtk::Box {
    let line = gtk::Box::builder().spacing(12).build();
    line.append(thumb);
    let words = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(2)
        .hexpand(true)
        .valign(gtk::Align::Center)
        .build();
    words.append(
        &gtk::Label::builder()
            .label(name)
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::Middle)
            .width_chars(8)
            .tooltip_text(name)
            .css_classes(["heading"])
            .build(),
    );
    words.append(
        &gtk::Label::builder()
            .label(detail)
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .width_chars(8)
            .tooltip_text(detail)
            .css_classes(["dl-secondary", "caption"])
            .build(),
    );
    line.append(&words);
    line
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
    let detail = detail_words(meta, modified);
    let line = file_line(&file_thumb(path, name, dir), name, &detail);
    let open = gtk::Button::builder()
        .child(&line)
        .css_classes(["home-row"])
        .build();
    open.update_property(&[gtk::accessible::Property::Label(&format!(
        "{name}, {detail}"
    ))]);
    open
}
