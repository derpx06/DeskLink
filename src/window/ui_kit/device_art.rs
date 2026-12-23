//! Device art (`DESKTOP-SPEC` 13.7): phone, tablet, laptop, desktop and TV in
//! three layers (a flat fill, one accent line, one ink detail) drawn from the
//! tokens at the size asked for. GTK recolours symbolic icons by their fills
//! only, so these are rendered from SVG text with the colours substituted and
//! re-rendered when the style changes or the widget is shown again.

use adw::prelude::*;
use gtk::gdk;

use super::tokens;

/// (fill, line, ink) path data in a 120 x 120 box, from the canvas.
fn paths(kind: &str) -> (&'static str, &'static str, &'static str) {
    match kind.to_lowercase().as_str() {
        "tablet" => (
            "M20 22h80a6 6 0 0 1 6 6v64a6 6 0 0 1-6 6H20a6 6 0 0 1-6-6V28a6 6 0 0 1 6-6z",
            "M20 22h80a6 6 0 0 1 6 6v64a6 6 0 0 1-6 6H20a6 6 0 0 1-6-6V28a6 6 0 0 1 6-6z M60 28h.01",
            "M52 92h16",
        ),
        "laptop" => (
            "M24 28h72a4 4 0 0 1 4 4v46H20V32a4 4 0 0 1 4-4z",
            "M24 28h72a4 4 0 0 1 4 4v46H20V32a4 4 0 0 1 4-4z M10 90h100l-6 6H16z",
            "M52 84h16",
        ),
        "desktop" | "computer" => (
            "M18 20h84a4 4 0 0 1 4 4v52a4 4 0 0 1-4 4H18a4 4 0 0 1-4-4V24a4 4 0 0 1 4-4z",
            "M18 20h84a4 4 0 0 1 4 4v52a4 4 0 0 1-4 4H18a4 4 0 0 1-4-4V24a4 4 0 0 1 4-4z M60 80v14 M42 100h36",
            "M54 88h12",
        ),
        "tv" | "television" => (
            "M12 22h96a4 4 0 0 1 4 4v52a4 4 0 0 1-4 4H12a4 4 0 0 1-4-4V26a4 4 0 0 1 4-4z",
            "M12 22h96a4 4 0 0 1 4 4v52a4 4 0 0 1-4 4H12a4 4 0 0 1-4-4V26a4 4 0 0 1 4-4z M40 98h40 M60 82v16",
            "M52 90h16",
        ),
        _ => (
            "M38 12h44a6 6 0 0 1 6 6v84a6 6 0 0 1-6 6H38a6 6 0 0 1-6-6V18a6 6 0 0 1 6-6z",
            "M38 12h44a6 6 0 0 1 6 6v84a6 6 0 0 1-6 6H38a6 6 0 0 1-6-6V18a6 6 0 0 1 6-6z M54 19h12",
            "M52 98h16",
        ),
    }
}

/// The stroke that keeps about 2 px of line at every size (canvas: 2.4 at
/// 150, 3 at 40, 4 at 24, 6 at 16).
fn stroke(px: i32) -> f64 {
    match px {
        100.. => 2.4,
        32..=99 => 3.0,
        20..=31 => 4.0,
        _ => 6.0,
    }
}

/// The SVG text of a device in the given colours.
pub(crate) fn svg(kind: &str, px: i32, fill: &str, line: &str, ink: &str) -> String {
    let (f, l, i) = paths(kind);
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{px}\" height=\"{px}\" viewBox=\"0 0 120 120\" \
         fill=\"none\" stroke=\"{line}\" stroke-width=\"{}\" stroke-linecap=\"round\" stroke-linejoin=\"round\">\
         <path d=\"{f}\" fill=\"{fill}\" stroke=\"none\"/><path d=\"{l}\"/><path d=\"{i}\" stroke=\"{ink}\"/></svg>",
        stroke(px)
    )
}

/// The outline alone, dashed and grey: a device that is not here (the
/// Offline board). No fill and no ink detail.
pub(crate) fn svg_away(kind: &str, px: i32, line: &str) -> String {
    let (_, l, _) = paths(kind);
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{px}\" height=\"{px}\" viewBox=\"0 0 120 120\" \
         fill=\"none\" stroke=\"{line}\" stroke-width=\"2.4\" stroke-linecap=\"round\" stroke-linejoin=\"round\" \
         stroke-dasharray=\"3 7\"><path d=\"{l}\"/></svg>"
    )
}

fn render(kind: &str, px: i32, away: bool) -> Option<gdk::Texture> {
    let manager = adw::StyleManager::default();
    let (dark, high) = (manager.is_dark(), manager.is_high_contrast());
    let colour = |name| tokens::value(name, dark, high).filter(|v| v.starts_with('#'));
    let text = if away {
        svg_away(kind, px * 2, colour("dl_outline")?)
    } else {
        svg(
            kind,
            px * 2,
            colour("dl_accent_container")?,
            colour("dl_accent_text")?,
            colour("dl_text")?,
        )
    };
    let stream =
        gtk::gio::MemoryInputStream::from_bytes(&gtk::glib::Bytes::from_owned(text.into_bytes()));
    let pixbuf = gtk::gdk_pixbuf::Pixbuf::from_stream(&stream, gtk::gio::Cancellable::NONE).ok()?;
    Some(gdk::Texture::for_pixbuf(&pixbuf))
}

/// A device's art at `px` square, decorative. `kind` is the device type the
/// peer reports ("phone", "tablet", "laptop", "desktop", "tv"); anything
/// else is the phone.
pub(crate) fn device_art(kind: &str, px: i32) -> gtk::Image {
    drawn(kind, px, false)
}

/// [`device_art`] for a device that cannot be reached: dashed and grey.
pub(crate) fn device_art_away(kind: &str, px: i32) -> gtk::Image {
    drawn(kind, px, true)
}

fn drawn(kind: &str, px: i32, away: bool) -> gtk::Image {
    let image = gtk::Image::builder()
        .pixel_size(px)
        .accessible_role(gtk::AccessibleRole::Presentation)
        .css_classes(["dl-device-art"])
        .build();
    let kind = kind.to_string();
    let draw = {
        let kind = kind.clone();
        move |image: &gtk::Image| {
            match render(&kind, px, away) {
                Some(texture) => image.set_paintable(Some(&texture)),
                // No SVG loader on this system: the plain icon, not a blank.
                None => image.set_icon_name(Some(crate::window::words::device_type_icon(&kind))),
            }
        }
    };
    draw(&image);
    image.connect_map(draw.clone());
    let weak = image.downgrade();
    let manager = adw::StyleManager::default();
    let id = manager.connect_dark_notify(move |_| {
        if let Some(image) = weak.upgrade() {
            draw(&image);
        }
    });
    // The manager is global: the handler goes with the image.
    let id = std::cell::Cell::new(Some(id));
    image.connect_destroy(move |_| {
        if let Some(id) = id.take() {
            manager.disconnect(id);
        }
    });
    image
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_is_three_layers_and_valid_svg_text() {
        for kind in ["phone", "tablet", "laptop", "desktop", "tv", "whatever"] {
            let text = svg(kind, 40, "#e4e6fa", "#3b47d1", "#1c1a17");
            assert_eq!(text.matches("<path").count(), 3, "{kind}");
            assert!(text.contains("stroke-width=\"3\""), "{kind}");
        }
        let away = svg_away("phone", 70, "#8c867d");
        assert!(away.contains("stroke-dasharray") && away.matches("<path").count() == 1);
        assert_eq!(stroke(150), 2.4);
        assert_eq!(stroke(16), 6.0);
    }
}
