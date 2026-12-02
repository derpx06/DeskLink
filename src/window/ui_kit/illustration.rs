//! The shared illustration style: small Cairo helpers (rounded card, phone,
//! laptop and tablet glyphs, link pulse, chip, file card, note card,
//! notification card, terminal window, shield with lock, dotted ring, empty
//! state frame) and one widget, [`illustration`], that draws a *scene* (a
//! `fn(&Context, &Pal, Motion)` on a fixed canvas) scaled to fit.
//!
//! One restrained style: one line weight (2), flat tonal fills, corner radii
//! from the kit's scale, ONE accent. Every colour is read from the tokens for
//! the current light/dark/high-contrast style and accent (high contrast draws
//! flat outlines, no glows). Pictures are decorative: hidden from assistive
//! technology. They move only while mapped, in a focused window, with
//! animations enabled (else one still frame), at most 30 frames a second.
//!
//! Adding a scene elsewhere needs no change here: write a `fn(&Context, &Pal,
//! Motion)` on a canvas of your size and call [`illustration`].
//!
//! Sibling edges: `tokens`. No widgets of the app.

use std::cell::RefCell;
use std::f64::consts::PI;
use std::rc::Rc;

use adw::prelude::*;
use gtk::cairo::{Context, FontSlant, FontWeight};
use gtk::{gdk, glib};

pub(crate) type Rgba = (f64, f64, f64, f64);
pub(crate) type Rect = (f64, f64, f64, f64);

/// A scene: draws itself on its canvas, `Motion` says when.
pub(crate) type Scene = fn(&Context, &Pal, Motion);

// ---- Pure: geometry and motion -------------------------------------------------

/// The scale and offset that fit a `canvas` into `w` x `h` px, centred, with
/// `pad` px around: between `min` and `max`.
pub(crate) fn fit(canvas: (f64, f64), w: f64, h: f64, pad: f64) -> (f64, f64, f64) {
    let room_w = (w - 2.0 * pad).max(1.0);
    let room_h = (h - 2.0 * pad).max(1.0);
    let scale = (room_w / canvas.0).min(room_h / canvas.1).clamp(0.25, 2.0);
    (
        scale,
        (w - canvas.0 * scale) / 2.0,
        (h - canvas.1 * scale) / 2.0,
    )
}

/// Whether pictures move: the person's animations are on.
pub(crate) fn animations_enabled() -> bool {
    gtk::Settings::default().is_some_and(|s| s.is_gtk_enable_animations())
}

/// The time a still picture is drawn at: everything has arrived, a pulse is
/// part way along.
pub(crate) const STILL_T: f64 = 10.35;

pub(crate) fn ease_out(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t) * (1.0 - t) * (1.0 - t)
}

/// 0 before `index` x 60 ms, then rising to 1 over 250 ms.
pub(crate) fn enter(t: f64, index: usize) -> f64 {
    ease_out((t - 0.06 * index as f64) / 0.25)
}

/// The fraction of a loop of `period` s (use >= 2 s), shifted by `phase` (0..1).
pub(crate) fn cycle(t: f64, period: f64, phase: f64) -> f64 {
    (t / period + phase).rem_euclid(1.0)
}

/// -1..1, slowly.
pub(crate) fn bob(t: f64, period: f64, phase: f64) -> f64 {
    ((t / period + phase) * 2.0 * PI).sin()
}

/// 0 -> 1 -> 0 over a cycle.
pub(crate) fn tri(f: f64) -> f64 {
    1.0 - (2.0 * f - 1.0).abs()
}

pub(crate) fn mix(a: Rgba, b: Rgba, f: f64) -> Rgba {
    (
        a.0 + (b.0 - a.0) * f,
        a.1 + (b.1 - a.1) * f,
        a.2 + (b.2 - a.2) * f,
        a.3 + (b.3 - a.3) * f,
    )
}

/// The time, and whether the picture is a still one.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Motion {
    pub t: f64,
    pub still: bool,
}

impl Motion {
    /// How far item `index` has arrived (0..1).
    pub fn enter(self, index: usize) -> f64 {
        enter(self.t, index)
    }
    /// A slow oscillation of amplitude `amp`; zero in a still picture.
    pub fn bob(self, period: f64, phase: f64, amp: f64) -> f64 {
        if self.still {
            0.0
        } else {
            bob(self.t, period, phase) * amp
        }
    }
    pub fn cycle(self, period: f64, phase: f64) -> f64 {
        cycle(self.t, period, phase)
    }
}

// ---- Colours ---------------------------------------------------------------------

/// The tokens a picture uses, resolved for one style and accent.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Pal {
    pub high: bool,
    pub bg: Rgba,
    pub surface: Rgba,
    pub surface_2: Rgba,
    pub edge: Rgba,
    pub outline: Rgba,
    pub text: Rgba,
    pub text_dim: Rgba,
    pub accent: Rgba,
    pub on_accent: Rgba,
    pub accent_text: Rgba,
    pub container: Rgba,
    pub term_bg: Rgba,
    pub term_fg: Rgba,
    pub term_prompt: Rgba,
    /// Blue, green, amber, pink, purple, grey: fill and glyph. Only for
    /// meaning (the green of "linked"), never decoration.
    pub tints: [(Rgba, Rgba); 6],
}

pub(crate) const GREEN: usize = 1;

fn token(name: &str, dark: bool, high: bool) -> Rgba {
    super::tokens::resolve(name, dark, high)
        .and_then(|value| gdk::RGBA::parse(value).ok())
        .map_or((0.5, 0.5, 0.5, 1.0), |c| {
            (
                f64::from(c.red()),
                f64::from(c.green()),
                f64::from(c.blue()),
                f64::from(c.alpha()),
            )
        })
}

impl Pal {
    pub(crate) fn load() -> Pal {
        let style = adw::StyleManager::default();
        let (dark, high) = (style.is_dark(), style.is_high_contrast());
        let t = |name: &str| token(name, dark, high);
        let tint = |name: &str| {
            (
                t(&format!("dl_tint_{name}")),
                t(&format!("dl_tint_{name}_fg")),
            )
        };
        Pal {
            high,
            bg: t("dl_bg"),
            surface: t("dl_surface"),
            surface_2: t("dl_surface_2"),
            edge: t("dl_edge"),
            outline: t("dl_outline"),
            text: t("dl_text"),
            text_dim: t("dl_text_dim"),
            accent: t("dl_accent"),
            on_accent: t("dl_on_accent"),
            accent_text: t("dl_accent_text"),
            container: t("dl_accent_container"),
            term_bg: t("dl_terminal_bg"),
            term_fg: t("dl_terminal_fg"),
            term_prompt: t("dl_terminal_prompt"),
            // Tiles follow the accent and the theme; only green, the meaning of
            // "linked", keeps its own (the success tokens), and grey is neutral.
            tints: {
                let accent = (t("dl_accent_container"), t("dl_on_accent_container"));
                [
                    accent,
                    (t("dl_success_container"), t("dl_success_text")),
                    accent,
                    accent,
                    accent,
                    tint("grey"),
                ]
            },
        }
    }

    /// A tint's fill and glyph; in high contrast the surface and the text.
    pub(crate) fn tint(&self, index: usize) -> (Rgba, Rgba) {
        if self.high {
            (self.surface, self.text)
        } else if index == GREEN {
            // Only "linked" keeps a hue of its own: it is a meaning.
            self.tints[index]
        } else {
            // Every other tile follows the accent and the background theme.
            (self.container, self.accent_text)
        }
    }

    /// The accent as a line colour (the text colour in high contrast).
    pub(crate) fn line(&self) -> Rgba {
        if self.high {
            self.text
        } else {
            self.accent
        }
    }

    /// A tile's fill in the accent family (a flat surface in high contrast).
    pub(crate) fn tile(&self) -> Rgba {
        if self.high {
            self.surface
        } else {
            self.container
        }
    }

    /// The glyph on a [`Pal::tile`].
    pub(crate) fn tile_fg(&self) -> Rgba {
        if self.high {
            self.text
        } else {
            self.accent_text
        }
    }
}

pub(crate) fn col(cr: &Context, c: Rgba, a: f64) {
    cr.set_source_rgba(c.0, c.1, c.2, c.3 * a);
}

// ---- Cairo helpers ---------------------------------------------------------------

/// The one line weight of the style, px on the canvas.
pub(crate) const LINE: f64 = 2.0;

pub(crate) fn rr(cr: &Context, (x, y, w, h): Rect, r: f64) {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -PI / 2.0, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, PI / 2.0);
    cr.arc(x + r, y + h - r, r, PI / 2.0, PI);
    cr.arc(x + r, y + r, r, PI, 1.5 * PI);
    cr.close_path();
}

/// Fills the current path and strokes the style's outline (flat).
fn outlined(cr: &Context, p: &Pal, fill: Rgba, a: f64) {
    col(cr, fill, a);
    let _ = cr.fill_preserve();
    cr.set_line_width(if p.high { LINE + 0.5 } else { 1.0 });
    col(cr, if p.high { p.text } else { p.edge }, a);
    let _ = cr.stroke();
}

/// A rounded card: fill and hairline edge (an outline in high contrast).
pub(crate) fn card(cr: &Context, p: &Pal, rect: Rect, r: f64, fill: Rgba, a: f64) {
    rr(cr, rect, r);
    outlined(cr, p, fill, a);
}

/// A line of text-like bar (a placeholder for words), `w` wide.
pub(crate) fn bar(cr: &Context, p: &Pal, (x, y): (f64, f64), w: f64, a: f64) {
    rr(cr, (x, y, w, 6.0), 3.0);
    col(cr, if p.high { p.outline } else { p.edge }, a);
    let _ = cr.fill();
}

fn rim(cr: &Context, p: &Pal, a: f64) {
    cr.set_line_width(if p.high { LINE + 1.0 } else { LINE });
    col(cr, if p.high { p.text } else { p.outline }, a);
    let _ = cr.stroke();
}

/// A laptop whose screen is `(x, y, w, h)` (base below it); returns the
/// display's rect.
pub(crate) fn laptop(cr: &Context, p: &Pal, (x, y, w, h): Rect, a: f64) -> Rect {
    rr(cr, (x, y, w, h), 10.0);
    col(cr, p.surface, a);
    let _ = cr.fill_preserve();
    rim(cr, p, a);
    let inner = (x + 7.0, y + 7.0, w - 14.0, h - 14.0);
    rr(cr, inner, 5.0);
    col(cr, p.surface_2, a);
    let _ = cr.fill();
    rr(cr, (x - 14.0, y + h + 1.0, w + 28.0, 8.0), 4.0);
    col(cr, if p.high { p.text } else { p.outline }, a);
    let _ = cr.fill();
    inner
}

/// A phone at `(x, y, w, h)`; returns the display's rect.
pub(crate) fn phone(cr: &Context, p: &Pal, (x, y, w, h): Rect, a: f64) -> Rect {
    rr(cr, (x, y, w, h), 16.0);
    col(cr, p.surface, a);
    let _ = cr.fill_preserve();
    rim(cr, p, a);
    let inner = (x + 6.0, y + 8.0, w - 12.0, h - 16.0);
    rr(cr, inner, 10.0);
    col(cr, p.surface_2, a);
    let _ = cr.fill();
    inner
}

/// A tablet at `(x, y, w, h)`; returns the display's rect.
pub(crate) fn tablet(cr: &Context, p: &Pal, (x, y, w, h): Rect, a: f64) -> Rect {
    rr(cr, (x, y, w, h), 14.0);
    col(cr, p.surface, a);
    let _ = cr.fill_preserve();
    rim(cr, p, a);
    let inner = (x + 8.0, y + 8.0, w - 16.0, h - 16.0);
    rr(cr, inner, 7.0);
    col(cr, p.surface_2, a);
    let _ = cr.fill();
    inner
}

/// The small glyphs, drawn as strokes in the style's line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Glyph {
    Doc,
    Bell,
    Shield,
    Check,
    Lock,
    Note,
    Clip,
}

/// A glyph centred at `(cx, cy)` in a box of side `s`.
pub(crate) fn glyph(cr: &Context, g: Glyph, (cx, cy): (f64, f64), s: f64, c: Rgba, a: f64) {
    col(cr, c, a);
    cr.set_line_width((s * 0.11).max(1.2));
    cr.set_line_cap(gtk::cairo::LineCap::Round);
    cr.set_line_join(gtk::cairo::LineJoin::Round);
    let u = |dx: f64, dy: f64| (cx + dx * s, cy + dy * s);
    let line = |points: &[(f64, f64)]| {
        for (i, (dx, dy)) in points.iter().enumerate() {
            let (x, y) = u(*dx, *dy);
            if i == 0 {
                cr.move_to(x, y);
            } else {
                cr.line_to(x, y);
            }
        }
    };
    match g {
        Glyph::Doc => {
            line(&[
                (-0.26, -0.36),
                (0.08, -0.36),
                (0.28, -0.16),
                (0.28, 0.36),
                (-0.26, 0.36),
            ]);
            cr.close_path();
            line(&[(0.08, -0.36), (0.08, -0.16), (0.28, -0.16)]);
        }
        Glyph::Note => {
            rr(
                cr,
                (cx - 0.28 * s, cy - 0.36 * s, 0.56 * s, 0.72 * s),
                0.08 * s,
            );
            line(&[(-0.14, -0.14), (0.14, -0.14)]);
            line(&[(-0.14, 0.04), (0.14, 0.04)]);
            line(&[(-0.14, 0.2), (0.02, 0.2)]);
        }
        Glyph::Clip => {
            rr(
                cr,
                (cx - 0.28 * s, cy - 0.3 * s, 0.56 * s, 0.68 * s),
                0.08 * s,
            );
            let _ = cr.stroke();
            rr(
                cr,
                (cx - 0.14 * s, cy - 0.42 * s, 0.28 * s, 0.16 * s),
                0.05 * s,
            );
        }
        Glyph::Bell => {
            cr.new_sub_path();
            cr.arc(cx, cy - 0.06 * s, 0.26 * s, PI, 2.0 * PI);
            line(&[(0.28, 0.2), (-0.28, 0.2)]);
            cr.close_path();
            let _ = cr.stroke();
            cr.new_sub_path();
            cr.arc(cx, cy + 0.32 * s, 0.07 * s, 0.0, 2.0 * PI);
            let _ = cr.fill();
            return;
        }
        Glyph::Shield => {
            let (x0, y0) = u(0.0, -0.42);
            cr.move_to(x0, y0);
            for (dx, dy) in [(0.32, -0.28), (0.32, 0.02)] {
                let (x, y) = u(dx, dy);
                cr.line_to(x, y);
            }
            let (c1, c2, e) = (u(0.32, 0.24), u(0.12, 0.36), u(0.0, 0.44));
            cr.curve_to(c1.0, c1.1, c2.0, c2.1, e.0, e.1);
            let (c1, c2, e) = (u(-0.12, 0.36), u(-0.32, 0.24), u(-0.32, 0.02));
            cr.curve_to(c1.0, c1.1, c2.0, c2.1, e.0, e.1);
            line(&[(-0.32, -0.28)]);
            cr.close_path();
        }
        Glyph::Check => line(&[(-0.26, 0.0), (-0.06, 0.2), (0.28, -0.2)]),
        Glyph::Lock => {
            cr.new_sub_path();
            cr.arc(cx, cy - 0.04 * s, 0.15 * s, PI, 2.0 * PI);
            let _ = cr.stroke();
            rr(
                cr,
                (cx - 0.24 * s, cy - 0.04 * s, 0.48 * s, 0.38 * s),
                0.07 * s,
            );
            let _ = cr.fill();
            return;
        }
    }
    let _ = cr.stroke();
}

/// A circle badge with a check: "linked", "arrived".
pub(crate) fn badge(cr: &Context, p: &Pal, at: (f64, f64), r: f64, a: f64) {
    let (fill, fg) = p.tint(GREEN);
    cr.new_sub_path();
    cr.arc(at.0, at.1, r, 0.0, 2.0 * PI);
    col(cr, fill, a);
    let _ = cr.fill_preserve();
    cr.set_line_width(if p.high { LINE } else { 1.5 });
    col(cr, fg, a);
    let _ = cr.stroke();
    glyph(cr, Glyph::Check, at, r * 1.2, fg, a);
}

/// A dotted line from `a` to `b`, with ONE pulse travelling along it when
/// `m` moves (parked in the middle when still).
pub(crate) fn link(cr: &Context, p: &Pal, a: (f64, f64), b: (f64, f64), m: Motion, alpha: f64) {
    cr.set_line_cap(gtk::cairo::LineCap::Round);
    cr.set_line_width(3.0);
    cr.set_dash(&[0.1, 8.0], 0.0);
    col(cr, p.line(), 0.55 * alpha);
    cr.move_to(a.0, a.1);
    cr.line_to(b.0, b.1);
    let _ = cr.stroke();
    cr.set_dash(&[], 0.0);
    let f = if m.still { 0.5 } else { tri(m.cycle(2.6, 0.0)) };
    let (x, y) = (a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f);
    if !p.high {
        cr.new_sub_path();
        cr.arc(x, y, 11.0, 0.0, 2.0 * PI);
        col(cr, p.accent, 0.2 * alpha);
        let _ = cr.fill();
    }
    cr.new_sub_path();
    cr.arc(x, y, 5.0, 0.0, 2.0 * PI);
    col(cr, p.line(), alpha);
    let _ = cr.fill();
}

/// A dotted ring (an ellipse inscribed in `rect`) that slowly turns.
pub(crate) fn dotted_ring(cr: &Context, p: &Pal, (x, y, w, h): Rect, m: Motion, a: f64) {
    let _ = cr.save();
    cr.translate(x + w / 2.0, y + h / 2.0);
    cr.scale(w / 2.0, h / 2.0);
    cr.new_sub_path();
    cr.arc(0.0, 0.0, 1.0, 0.0, 2.0 * PI);
    let _ = cr.restore();
    cr.set_line_cap(gtk::cairo::LineCap::Round);
    cr.set_line_width(3.0);
    cr.set_dash(&[0.1, 9.0], if m.still { 0.0 } else { -m.t * 5.0 });
    col(cr, p.line(), 0.5 * a);
    let _ = cr.stroke();
    cr.set_dash(&[], 0.0);
}

/// A soft ring that grows and fades around `at` (every 3 s); a plain ring
/// when still, an outline in high contrast.
pub(crate) fn ring_pulse(cr: &Context, p: &Pal, at: (f64, f64), r: f64, m: Motion, a: f64) {
    let f = if m.still { 0.4 } else { m.cycle(3.0, 0.0) };
    cr.new_sub_path();
    cr.arc(at.0, at.1, r * (1.0 + 0.45 * f), 0.0, 2.0 * PI);
    cr.set_line_width(if p.high { LINE } else { 2.5 });
    col(
        cr,
        p.line(),
        (if p.high { 0.8 } else { 0.35 }) * (1.0 - f) * a,
    );
    let _ = cr.stroke();
}

pub(crate) fn text(cr: &Context, size: f64, bold: bool, s: &str, at: (f64, f64), c: Rgba, a: f64) {
    cr.select_font_face(
        "sans",
        FontSlant::Normal,
        if bold {
            FontWeight::Bold
        } else {
            FontWeight::Normal
        },
    );
    cr.set_font_size(size);
    col(cr, c, a);
    cr.move_to(at.0, at.1);
    let _ = cr.show_text(s);
}

pub(crate) fn mono(cr: &Context, size: f64, s: &str, at: (f64, f64), c: Rgba, a: f64) {
    cr.select_font_face("monospace", FontSlant::Normal, FontWeight::Normal);
    cr.set_font_size(size);
    col(cr, c, a);
    cr.move_to(at.0, at.1);
    let _ = cr.show_text(s);
}

/// The width a monospace `s` takes at `size`.
pub(crate) fn mono_width(cr: &Context, size: f64, s: &str) -> f64 {
    cr.select_font_face("monospace", FontSlant::Normal, FontWeight::Normal);
    cr.set_font_size(size);
    cr.text_extents(s).map_or(0.0, |x| x.x_advance())
}

/// A pill chip with a short label; returns its width.
pub(crate) fn chip(cr: &Context, p: &Pal, (x, y): (f64, f64), label: &str, a: f64) -> f64 {
    cr.select_font_face("sans", FontSlant::Normal, FontWeight::Bold);
    cr.set_font_size(11.0);
    let w = cr.text_extents(label).map_or(40.0, |e| e.x_advance()) + 24.0;
    card(cr, p, (x, y, w, 26.0), 13.0, p.surface, a);
    text(cr, 11.0, true, label, (x + 12.0, y + 17.0), p.text, a);
    w
}

/// A file row: a document tile and its name, in a card of `w` x 32.
pub(crate) fn file_row(cr: &Context, p: &Pal, (x, y, w): (f64, f64, f64), name: &str, a: f64) {
    card(cr, p, (x, y, w, 32.0), 9.0, p.surface, a);
    rr(cr, (x + 5.0, y + 5.0, 22.0, 22.0), 7.0);
    col(cr, p.tile(), a);
    let _ = cr.fill();
    glyph(cr, Glyph::Doc, (x + 16.0, y + 16.0), 15.0, p.tile_fg(), a);
    text(cr, 10.0, false, name, (x + 34.0, y + 20.0), p.text, a);
}

/// A file card with a progress arc around it (`progress` 0..1).
pub(crate) fn file_card(cr: &Context, p: &Pal, at: (f64, f64), progress: f64, a: f64) {
    let (fill, fg) = p.tint(GREEN);
    let r = 31.0;
    cr.new_sub_path();
    cr.arc(at.0, at.1, r, 0.0, 2.0 * PI);
    cr.set_line_width(4.0);
    col(cr, if p.high { p.outline } else { p.edge }, a);
    let _ = cr.stroke();
    if progress > 0.0 {
        cr.new_sub_path();
        cr.arc(
            at.0,
            at.1,
            r,
            -PI / 2.0,
            -PI / 2.0 + 2.0 * PI * progress.min(1.0),
        );
        col(cr, fg, a);
        let _ = cr.stroke();
    }
    card(cr, p, (at.0 - 20.0, at.1 - 24.0, 40.0, 48.0), 9.0, fill, a);
    glyph(cr, Glyph::Doc, at, 28.0, fg, a);
}

/// A note card: a title bar and two lines of words (`w` x 54).
pub(crate) fn note_card(cr: &Context, p: &Pal, (x, y, w): (f64, f64, f64), a: f64) {
    card(cr, p, (x, y, w, 54.0), 9.0, p.surface, a);
    rr(cr, (x + 12.0, y + 12.0, w * 0.45, 7.0), 3.5);
    col(cr, p.tile_fg(), 0.8 * a);
    let _ = cr.fill();
    bar(cr, p, (x + 12.0, y + 27.0), w * 0.7, a);
    bar(cr, p, (x + 12.0, y + 38.0), w * 0.5, a);
}

/// A notification card: an app tile, the app's name and a line (156 x 46).
pub(crate) fn notification(
    cr: &Context,
    p: &Pal,
    (x, y): (f64, f64),
    app: &str,
    line: &str,
    a: f64,
) {
    card(cr, p, (x, y, 156.0, 46.0), 9.0, p.surface, a);
    rr(cr, (x + 8.0, y + 10.0, 26.0, 26.0), 8.0);
    col(cr, p.tile(), a);
    let _ = cr.fill();
    glyph(cr, Glyph::Bell, (x + 21.0, y + 23.0), 16.0, p.tile_fg(), a);
    text(cr, 11.0, true, app, (x + 42.0, y + 20.0), p.text, a);
    text(cr, 10.0, false, line, (x + 42.0, y + 34.0), p.text_dim, a);
}

/// A terminal window (title dots and a dark body); returns the body's rect.
pub(crate) fn terminal_window(cr: &Context, p: &Pal, (x, y, w, h): Rect, a: f64) -> Rect {
    rr(cr, (x, y, w, h), 10.0);
    col(cr, p.term_bg, a);
    let _ = cr.fill_preserve();
    cr.set_line_width(if p.high { LINE } else { 1.0 });
    col(cr, if p.high { p.text } else { p.outline }, a);
    let _ = cr.stroke();
    for i in 0..3 {
        cr.new_sub_path();
        cr.arc(x + 14.0 + 11.0 * f64::from(i), y + 13.0, 3.0, 0.0, 2.0 * PI);
        col(cr, p.term_fg, 0.3 * a);
        let _ = cr.fill();
    }
    (x + 12.0, y + 26.0, w - 24.0, h - 36.0)
}

/// A shield with a lock inside, `r` the circle behind it.
pub(crate) fn shield_lock(cr: &Context, p: &Pal, at: (f64, f64), r: f64, a: f64) {
    cr.new_sub_path();
    cr.arc(at.0, at.1, r, 0.0, 2.0 * PI);
    col(cr, p.tile(), a);
    let _ = cr.fill_preserve();
    cr.set_line_width(if p.high { LINE } else { 1.0 });
    col(cr, if p.high { p.text } else { p.edge }, a);
    let _ = cr.stroke();
    glyph(cr, Glyph::Shield, at, r * 1.25, p.tile_fg(), a);
    glyph(
        cr,
        Glyph::Lock,
        (at.0, at.1 + r * 0.06),
        r * 0.62,
        p.tile_fg(),
        a,
    );
}

/// The empty-state frame: a dashed rounded rectangle (what is missing) with
/// room for a picture inside; returns the inside.
pub(crate) fn empty_frame(cr: &Context, p: &Pal, rect: Rect, a: f64) -> Rect {
    rr(cr, rect, 16.0);
    cr.set_line_width(if p.high { LINE } else { 1.5 });
    cr.set_dash(&[6.0, 6.0], 0.0);
    col(cr, if p.high { p.text } else { p.outline }, a);
    let _ = cr.stroke();
    cr.set_dash(&[], 0.0);
    (rect.0 + 12.0, rect.1 + 12.0, rect.2 - 24.0, rect.3 - 24.0)
}

// ---- The widget ----------------------------------------------------------------

struct State {
    pal: Option<(Pal, Rgba)>,
    t: f64,
    start: Option<i64>,
}

/// A decorative picture: `scene` on a `canvas` (canvas units), scaled to fit
/// the widget with `pad` px around, drawn by the style's tokens (re-read when
/// the style or accent changes). Hidden from assistive technology. It moves
/// (<= 30 frames a second) only while mapped in a focused window with
/// animations enabled and `still` false; otherwise it is drawn once at
/// [`STILL_T`] and never queues a frame by itself.
pub(crate) fn illustration(
    canvas: (f64, f64),
    scene: Scene,
    still: bool,
    pad: f64,
) -> gtk::DrawingArea {
    let still = still || !animations_enabled();
    let area = gtk::DrawingArea::builder()
        .content_width(canvas.0 as i32 / 2)
        .content_height(canvas.1 as i32 / 2)
        .hexpand(true)
        .vexpand(true)
        .can_target(false)
        .build();
    area.set_accessible_role(gtk::AccessibleRole::Presentation);
    area.update_state(&[gtk::accessible::State::Hidden(true)]);
    let state = Rc::new(RefCell::new(State {
        pal: None,
        t: if still { STILL_T } else { 0.0 },
        start: None,
    }));
    area.set_draw_func({
        let state = state.clone();
        move |area, cr, w, h| {
            let mut state = state.borrow_mut();
            // The palette is read again when the style or the accent (the
            // widget's CSS colour) changed.
            let c = area.color();
            let key = (
                f64::from(c.red()),
                f64::from(c.green()),
                f64::from(c.blue()),
                f64::from(c.alpha()),
            );
            let high = adw::StyleManager::default().is_high_contrast();
            let dark = adw::StyleManager::default().is_dark();
            let key = (key.0 + if dark { 7.0 } else { 0.0 }, key.1, key.2, key.3);
            let fresh = state
                .pal
                .as_ref()
                .is_some_and(|(p, k)| *k == key && p.high == high);
            if !fresh {
                state.pal = Some((Pal::load(), key));
            }
            let t = state.t;
            if let Some((p, _)) = state.pal.as_ref() {
                let (scale, x, y) = fit(canvas, f64::from(w), f64::from(h), pad);
                let _ = cr.save();
                cr.translate(x, y);
                cr.scale(scale, scale);
                scene(cr, p, Motion { t, still });
                let _ = cr.restore();
            }
        }
    });
    if !still {
        area.add_tick_callback(move |area, clock| {
            // Paused: not on screen, or the window has lost the focus.
            let focused = area
                .root()
                .and_downcast::<gtk::Window>()
                .is_none_or(|w| w.is_active());
            if !area.is_mapped() || !focused {
                let mut state = state.borrow_mut();
                state.start = None;
                // Never started (shown in a window that is not focused): the
                // finished picture, not an empty one waiting for its entrance.
                if state.t == 0.0 {
                    state.t = STILL_T;
                    area.queue_draw();
                }
                return glib::ControlFlow::Continue;
            }
            let now = clock.frame_time();
            let mut state = state.borrow_mut();
            // Resumes where it was: the start moves by the time it was paused.
            let resume = now - (state.t * 1e6) as i64;
            let start = *state.start.get_or_insert(resume);
            let t = (now - start) as f64 / 1e6;
            if t - state.t >= 1.0 / 30.0 {
                state.t = t;
                area.queue_draw();
            }
            glib::ControlFlow::Continue
        });
    }
    area
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_fits_its_box_centred_and_scales_down() {
        for (w, h) in [
            (120.0, 80.0),
            (340.0, 200.0),
            (640.0, 420.0),
            (1400.0, 900.0),
        ] {
            let (s, x, y) = fit((480.0, 280.0), w, h, 8.0);
            assert!((0.25..=2.0).contains(&s));
            if s > 0.25 && s < 2.0 {
                assert!(x >= 0.0 && y >= 0.0, "{w}x{h}");
                assert!(480.0 * s <= w - 16.0 + 1e-9 && 280.0 * s <= h - 16.0 + 1e-9);
            }
            // Centred.
            assert!((x - (w - 480.0 * s - x)).abs() < 1e-9);
        }
        // More room, never a smaller picture.
        assert!(
            fit((480.0, 280.0), 900.0, 600.0, 8.0).0 > fit((480.0, 280.0), 400.0, 300.0, 8.0).0
        );
    }

    #[test]
    fn motion_is_gentle_and_loops_are_slow() {
        assert_eq!(enter(0.0, 0), 0.0);
        for i in 0..8 {
            assert_eq!(enter(0.06 * i as f64 + 0.25, i), 1.0);
        }
        assert_eq!(enter(STILL_T, 9), 1.0);
        assert!(bob(1.234, 3.4, 0.2).abs() <= 1.0);
        assert!((0.0..1.0).contains(&cycle(10.0, 2.6, 0.0)));
        assert!((tri(0.5) - 1.0).abs() < 1e-9 && tri(0.0) == 0.0);
        let still = Motion {
            t: 3.0,
            still: true,
        };
        assert_eq!(still.bob(4.0, 0.1, 20.0), 0.0);
    }

    #[test]
    fn mixing_colours_is_linear() {
        let m = mix((0.0, 0.0, 0.0, 1.0), (1.0, 0.5, 0.0, 1.0), 0.5);
        assert_eq!(m, (0.5, 0.25, 0.0, 1.0));
    }

    fn demo(cr: &Context, p: &Pal, m: Motion) {
        let d = laptop(cr, p, (30.0, 40.0, 200.0, 120.0), 1.0);
        card(
            cr,
            p,
            (d.0 + 8.0, d.1 + 8.0, 60.0, 30.0),
            8.0,
            p.surface,
            1.0,
        );
        tablet(cr, p, (250.0, 60.0, 110.0, 80.0), 1.0);
        phone(cr, p, (380.0, 40.0, 70.0, 130.0), 1.0);
        link(cr, p, (240.0, 100.0), (370.0, 100.0), m, 1.0);
        badge(cr, p, (300.0, 100.0), 10.0, 1.0);
        file_card(cr, p, (100.0, 200.0), 0.6, 1.0);
        file_row(cr, p, (150.0, 190.0, 120.0), "invoice.pdf", 1.0);
        note_card(cr, p, (290.0, 190.0, 120.0), 1.0);
        notification(cr, p, (30.0, 230.0), "Messages", "Running late", 1.0);
        let _ = chip(cr, p, (200.0, 240.0), "Files", 1.0);
        let b = terminal_window(cr, p, (250.0, 230.0, 120.0, 40.0), 1.0);
        mono(cr, 10.0, "$ ls", (b.0, b.1 + 8.0), p.term_prompt, 1.0);
        shield_lock(cr, p, (420.0, 240.0), 24.0, 1.0);
        dotted_ring(cr, p, (10.0, 10.0, 460.0, 260.0), m, 1.0);
        ring_pulse(cr, p, (100.0, 100.0), 30.0, m, 1.0);
        empty_frame(cr, p, (5.0, 5.0, 470.0, 270.0), 1.0);
        for g in [
            Glyph::Doc,
            Glyph::Note,
            Glyph::Clip,
            Glyph::Bell,
            Glyph::Shield,
            Glyph::Check,
            Glyph::Lock,
        ] {
            glyph(cr, g, (50.0, 50.0), 20.0, p.text, 1.0);
        }
    }

    #[test]
    fn every_helper_draws_in_every_style_without_error() {
        crate::test_display::run(|| {
            let style = adw::StyleManager::default();
            let was = style.color_scheme();
            for scheme in [adw::ColorScheme::ForceLight, adw::ColorScheme::ForceDark] {
                style.set_color_scheme(scheme);
                let p = Pal::load();
                for still in [true, false] {
                    let surface =
                        gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, 480, 280)
                            .unwrap();
                    let cr = Context::new(&surface).unwrap();
                    demo(
                        &cr,
                        &p,
                        Motion {
                            t: if still { STILL_T } else { 0.4 },
                            still,
                        },
                    );
                    assert!(cr.status().is_ok());
                }
            }
            style.set_color_scheme(was);
        });
    }

    #[test]
    fn a_picture_is_hidden_from_assistive_technology_and_still_when_asked() {
        crate::test_display::run(|| {
            for still in [true, false] {
                let area = illustration((480.0, 280.0), demo, still, 8.0);
                assert_eq!(area.accessible_role(), gtk::AccessibleRole::Presentation);
                assert!(!area.can_target());
            }
        });
    }
}
