//! The Now playing card's colour and life: a wash of the cover's own colour
//! behind the card, the timeline in it, and four sound bars that move while
//! it plays (still when paused, and when the person turned animations off).
//!
//! Sibling edges: `media` (the card that calls these), `player` (the window).

use adw::prelude::*;
use gtk::glib;

use crate::device_links::media_art::PhoneArt;

/// The cover's colour, as `(r, g, b)`, or `None` for a grey or empty cover.
/// Vivid pixels count for more than dull ones, so a pink sunset on a dark
/// photograph gives pink, not the mean grey-brown of the whole picture.
pub(super) fn dominant(cover: &PhoneArt) -> Option<(u8, u8, u8)> {
    let (w, h) = (cover.width.max(0) as usize, cover.height.max(0) as usize);
    let bytes = cover.pixels.as_ref();
    let step = if cover.has_alpha { 4 } else { 3 };
    if w == 0 || h == 0 || cover.stride < w * step {
        return None;
    }
    let jump = (w.max(h) / 32).max(1);
    let (mut r, mut g, mut b, mut total) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for y in (0..h).step_by(jump) {
        for x in (0..w).step_by(jump) {
            let at = y * cover.stride + x * step;
            let Some(px) = bytes.get(at..at + 3) else {
                continue;
            };
            let (pr, pg, pb) = (f64::from(px[0]), f64::from(px[1]), f64::from(px[2]));
            let (hi, lo) = (pr.max(pg).max(pb), pr.min(pg).min(pb));
            let saturation = if hi > 0.0 { (hi - lo) / hi } else { 0.0 };
            let weight = saturation * saturation * (0.2 + hi / 255.0);
            r += pr * weight;
            g += pg * weight;
            b += pb * weight;
            total += weight;
        }
    }
    // Nearly no colour in it at all: leave the card as it is.
    if total < 0.5 {
        return None;
    }
    Some(((r / total) as u8, (g / total) as u8, (b / total) as u8))
}

/// `colour` made readable on this theme: lifted toward white on a dark one,
/// pulled toward black on a light one, so the timeline and bars never vanish.
pub(super) fn for_theme(colour: (u8, u8, u8), dark: bool) -> (u8, u8, u8) {
    let luma = |c: (u8, u8, u8)| {
        (0.2126 * f64::from(c.0) + 0.7152 * f64::from(c.1) + 0.0722 * f64::from(c.2)) / 255.0
    };
    let blend = |c: (u8, u8, u8), to: f64, by: f64| {
        let mix = |v: u8| (f64::from(v) + (to - f64::from(v)) * by).round() as u8;
        (mix(c.0), mix(c.1), mix(c.2))
    };
    let mut out = colour;
    for _ in 0..8 {
        let l = luma(out);
        if dark && l < 0.55 {
            out = blend(out, 255.0, 0.18);
        } else if !dark && l > 0.45 {
            out = blend(out, 0.0, 0.18);
        } else {
            break;
        }
    }
    out
}

/// The card's stylesheet for a cover colour: a wash from the left, the
/// timeline and the bars in it.
pub(super) fn css(colour: (u8, u8, u8)) -> String {
    let (r, g, b) = colour;
    format!(
        ".home-np {{ background-image: linear-gradient(100deg, rgba({r},{g},{b},0.34), rgba({r},{g},{b},0.08) 62%, rgba({r},{g},{b},0)); }}\n\
         .home-np scale.home-seek highlight {{ background-color: rgb({r},{g},{b}); }}\n\
         .home-np scale.home-seek trough {{ background-color: rgba({r},{g},{b},0.3); }}\n\
         .home-eq {{ color: rgb({r},{g},{b}); }}\n"
    )
}

/// Puts `css` on `card` alone: the provider goes with the card.
#[allow(deprecated)]
pub(super) fn tint(card: &impl IsA<gtk::Widget>, css: &str) {
    let provider = gtk::CssProvider::new();
    provider.load_from_string(css);
    card.style_context()
        .add_provider(&provider, gtk::STYLE_PROVIDER_PRIORITY_USER);
}

/// How tall each of the four bars is at `t` seconds: 0.25 to 1.0, each bar
/// on its own beat.
fn bar_height(bar: usize, t: f64, playing: bool) -> f64 {
    const REST: [f64; 4] = [0.35, 0.6, 0.45, 0.3];
    if !playing {
        return REST[bar];
    }
    const SPEED: [f64; 4] = [5.1, 7.3, 6.2, 8.4];
    const SHIFT: [f64; 4] = [0.0, 1.7, 3.1, 4.6];
    0.25 + 0.75 * (t * SPEED[bar] + SHIFT[bar]).sin().abs()
}

/// Four sound bars in the card's colour. They move while `playing`, unless
/// animations are off (then they stand still, as when paused).
pub(super) fn equaliser(playing: bool) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder()
        .content_width(20)
        .content_height(16)
        .valign(gtk::Align::Center)
        .css_classes(["home-eq"])
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    let animate = playing
        && gtk::Settings::default().is_some_and(|settings| settings.is_gtk_enable_animations());
    area.set_draw_func(move |area, cr, width, height| {
        let colour = area.color();
        cr.set_source_rgba(
            f64::from(colour.red()),
            f64::from(colour.green()),
            f64::from(colour.blue()),
            f64::from(colour.alpha()),
        );
        cr.set_line_cap(gtk::cairo::LineCap::Round);
        cr.set_line_width(3.0);
        let t = if animate {
            area.frame_clock()
                .map_or(0.0, |clock| clock.frame_time() as f64 / 1_000_000.0)
        } else {
            0.0
        };
        let (w, h) = (f64::from(width), f64::from(height));
        for bar in 0..4 {
            let x = 2.0 + bar as f64 * (w - 4.0) / 3.0;
            let tall = (h - 3.0) * bar_height(bar, t, animate);
            cr.move_to(x, h - 1.5);
            cr.line_to(x, h - 1.5 - tall);
            let _ = cr.stroke();
        }
    });
    if animate {
        area.add_tick_callback(|area, _| {
            area.queue_draw();
            glib::ControlFlow::Continue
        });
    }
    area
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cover(pixels: Vec<u8>, w: i32, h: i32) -> PhoneArt {
        PhoneArt {
            id: "t".into(),
            width: w,
            height: h,
            has_alpha: false,
            stride: (w * 3) as usize,
            pixels: glib::Bytes::from_owned(pixels),
            file: None,
        }
    }

    #[test]
    fn a_pink_cover_with_a_dark_ground_gives_pink() {
        // 3/4 near-black, 1/4 vivid pink.
        let mut px = Vec::new();
        for i in 0..64 {
            px.extend(if i % 4 == 0 {
                [235, 60, 150]
            } else {
                [12, 10, 14]
            });
        }
        let (r, g, b) = dominant(&cover(px, 8, 8)).expect("a colour");
        assert!(r > 200 && g < 100 && b > 110, "{r},{g},{b}");
    }

    #[test]
    fn a_grey_cover_leaves_the_card_alone() {
        assert_eq!(dominant(&cover(vec![120; 8 * 8 * 3], 8, 8)), None);
        assert_eq!(dominant(&cover(vec![], 0, 0)), None);
    }

    #[test]
    fn the_colour_is_readable_on_both_themes() {
        let luma = |c: (u8, u8, u8)| {
            0.2126 * f64::from(c.0) + 0.7152 * f64::from(c.1) + 0.0722 * f64::from(c.2)
        };
        assert!(luma(for_theme((30, 20, 90), true)) >= 0.55 * 255.0 - 1.0);
        assert!(luma(for_theme((250, 240, 120), false)) <= 0.45 * 255.0 + 1.0);
    }

    #[test]
    fn the_bars_rest_still_and_move_within_their_range() {
        assert_eq!(bar_height(1, 3.0, false), bar_height(1, 9.0, false));
        for step in 0..200 {
            for bar in 0..4 {
                let h = bar_height(bar, f64::from(step) * 0.05, true);
                assert!((0.25..=1.0).contains(&h), "{h}");
            }
        }
    }
}
