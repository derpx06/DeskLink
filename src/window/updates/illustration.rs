//! The popup's picture: a laptop and a phone, an arrow badge pointing up and
//! the new version number. Drawn on the spot from the style's own colours, so it
//! follows light, dark and high contrast (high contrast draws outlines in the
//! text colour, no tints) and needs no image file. Decorative.
//!
//! Sibling edges: none. Outside: `application::token_color`.

use gtk::prelude::*;

use crate::application::token_color;

const WIDTH: f64 = 300.0;
const HEIGHT: f64 = 148.0;

fn colour(cr: &gtk::cairo::Context, name: &str, alpha: f64) {
    let c = token_color(name);
    cr.set_source_rgba(
        f64::from(c.red()),
        f64::from(c.green()),
        f64::from(c.blue()),
        f64::from(c.alpha()) * alpha,
    );
}

fn rounded(cr: &gtk::cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let pi = std::f64::consts::PI;
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -pi / 2.0, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, pi / 2.0);
    cr.arc(x + r, y + h - r, r, pi / 2.0, pi);
    cr.arc(x + r, y + r, r, pi, 3.0 * pi / 2.0);
    cr.close_path();
}

/// A banner as wide as it is given: a deep fade of the accent (the warning
/// colour for a required update), rings, the laptop and phone, and the new
/// version in the display face. High contrast draws outlines only.
pub(super) fn illustration(warning: bool, version: &str) -> gtk::Overlay {
    let area = gtk::DrawingArea::builder()
        .content_width(WIDTH as i32)
        .content_height(HEIGHT as i32)
        .hexpand(true)
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    area.set_draw_func(move |_, cr, width, height| {
        let high = adw::StyleManager::default().is_high_contrast();
        let (w, h) = (f64::from(width), f64::from(height));
        let main = if warning { "dl_warn" } else { "dl_accent" };
        rounded(cr, 0.0, 0.0, w, h, 22.0);
        cr.clip();
        if !high {
            let c = token_color(main);
            // Powers of the channels keep a pale accent blue (or amber) as it
            // darkens, where plain scaling turns it grey.
            let shade = |power: i32, k: f64| {
                (
                    f64::from(c.red()).powi(power) * k,
                    f64::from(c.green()).powi(power) * k,
                    f64::from(c.blue()).powi(power) * k,
                )
            };
            let fade = gtk::cairo::LinearGradient::new(0.0, 0.0, w, h);
            let (r, g, b) = shade(2, 0.82);
            fade.add_color_stop_rgb(0.0, r, g, b);
            let (r, g, b) = shade(3, 0.34);
            fade.add_color_stop_rgb(1.0, r, g, b);
            let _ = cr.set_source(&fade);
            let _ = cr.paint();
        }
        let ink = |cr: &gtk::cairo::Context, alpha: f64| {
            if high {
                colour(cr, "dl_text", 1.0);
            } else {
                cr.set_source_rgba(1.0, 1.0, 1.0, alpha);
            }
        };
        // The drawing keeps to the right edge, whatever the width.
        cr.translate(w - WIDTH, (h - HEIGHT) / 2.0);
        cr.set_line_cap(gtk::cairo::LineCap::Round);
        if !high {
            cr.set_line_width(1.0);
            for (radius, alpha) in [(52.0, 0.16), (86.0, 0.10), (122.0, 0.06)] {
                ink(cr, alpha);
                cr.arc(208.0, 74.0, radius, 0.0, std::f64::consts::TAU);
                let _ = cr.stroke();
            }
        }
        cr.set_line_width(2.0);
        // The laptop: a screen and a base.
        ink(cr, 0.12);
        rounded(cr, 122.0, 46.0, 86.0, 54.0, 7.0);
        if !high {
            let _ = cr.fill_preserve();
        }
        ink(cr, 0.95);
        let _ = cr.stroke();
        rounded(cr, 110.0, 104.0, 110.0, 6.0, 3.0);
        let _ = cr.fill();
        // The phone.
        ink(cr, 0.12);
        rounded(cr, 240.0, 34.0, 40.0, 76.0, 10.0);
        if !high {
            let _ = cr.fill_preserve();
        }
        ink(cr, 0.95);
        let _ = cr.stroke();
        cr.arc(260.0, 100.0, 2.2, 0.0, std::f64::consts::TAU);
        let _ = cr.fill();
        // The badge: a filled circle with an up arrow.
        ink(cr, 1.0);
        cr.arc(224.0, 46.0, 17.0, 0.0, std::f64::consts::TAU);
        let _ = cr.fill();
        if high {
            colour(cr, "dl_surface", 1.0);
        } else {
            colour(cr, main, 1.0);
        }
        cr.set_line_width(3.2);
        cr.move_to(224.0, 54.0);
        cr.line_to(224.0, 39.0);
        cr.move_to(217.0, 45.0);
        cr.line_to(224.0, 38.0);
        cr.line_to(231.0, 45.0);
        let _ = cr.stroke();
    });
    let number = gtk::Label::builder()
        .label(version)
        .halign(gtk::Align::Start)
        .valign(gtk::Align::End)
        .margin_start(22)
        .margin_bottom(10)
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    number.add_css_class("dl-update-version");
    if !adw::StyleManager::default().is_high_contrast() {
        number.add_css_class("dl-on-art");
    }
    let banner = gtk::Overlay::builder().child(&area).build();
    banner.add_overlay(&number);
    banner
}
