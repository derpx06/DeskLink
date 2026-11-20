//! The tour's pictures: one scene per page, drawn with the shared
//! illustration style (`ui_kit::illustration`), and the window-sized ground
//! they sit on (a soft diagonal wash of the accent and a faint dot grid).
//! Scenes are decorative (hidden from assistive technology); the page's words
//! are the content. Pure geometry (sizes, canvases) is unit-tested.
//!
//! Sibling edges: none. Outside: `ui_kit::illustration`.

use std::f64::consts::PI;

use adw::prelude::*;
use gtk::cairo::{Context, Extend, LinearGradient};

use super::super::ui_kit::illustration::{
    self as ill, badge, bar, card, col, ease_out, file_card, file_row, glyph, laptop, link, mix,
    mono, mono_width, note_card, notification, phone, rr, terminal_window, Glyph, Motion, Pal,
    Rgba, Scene,
};

/// What a page shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::window) enum Kind {
    Welcome,
    Screens,
    Share,
    Terminals,
    Pair,
}

/// Every tour step's picture, by step: the glance, then the tour's pages.
pub(in crate::window) const TOUR_KINDS: [Kind; 4] =
    [Kind::Welcome, Kind::Screens, Kind::Share, Kind::Terminals];

/// The canvas each scene is drawn on, in canvas units (the stage scales it).
pub(super) const CANVAS: (f64, f64) = (480.0, 300.0);
/// The pairing page's header strip.
pub(in crate::window) const PAIR_CANVAS: (f64, f64) = (480.0, 120.0);

pub(super) fn canvas(kind: Kind) -> (f64, f64) {
    match kind {
        Kind::Pair => PAIR_CANVAS,
        _ => CANVAS,
    }
}

fn scene_of(kind: Kind) -> Scene {
    match kind {
        Kind::Welcome => welcome,
        Kind::Screens => screens,
        Kind::Share => share,
        Kind::Terminals => terminals,
        Kind::Pair => pair,
    }
}

/// The stage's height in px for a window `w` x `h` px: big beside the words
/// (it follows the window's height), shorter above them, smallest in a tight
/// window. Never more than the window has.
pub(super) fn stage_height(w: f64, h: f64) -> i32 {
    let (lo, hi, share) = if w >= 920.0 {
        (300.0, 520.0, 0.5)
    } else if w >= 480.0 {
        (230.0, 330.0, 0.34)
    } else {
        (180.0, 240.0, 0.3)
    };
    (h * share).clamp(lo, hi) as i32
}

/// The rects (x, y, w, h) a scene draws at its largest: held inside the
/// canvas by a test.
pub(super) fn extents(kind: Kind) -> &'static [Rect4] {
    match kind {
        Kind::Welcome => &[(28.0, 24.0, 424.0, 238.0)],
        Kind::Screens => &[(24.0, 36.0, 420.0, 224.0)],
        Kind::Share => &[(24.0, 36.0, 430.0, 224.0)],
        Kind::Terminals => &[(24.0, 40.0, 424.0, 220.0)],
        Kind::Pair => &[(100.0, 12.0, 280.0, 96.0)],
    }
}
type Rect4 = (f64, f64, f64, f64);

// ---- The scenes ------------------------------------------------------------------

/// One line, drawn nowhere else: the little DeskLink mark (rounded square in
/// the accent with a laptop and a phone in it).
fn mark(cr: &Context, p: &Pal, at: (f64, f64), s: f64, a: f64) {
    rr(cr, (at.0 - s / 2.0, at.1 - s / 2.0, s, s), s * 0.28);
    col(cr, p.accent, a);
    let _ = cr.fill();
    col(cr, p.on_accent, a);
    cr.set_line_width(s * 0.055);
    rr(
        cr,
        (at.0 - s * 0.3, at.1 - s * 0.2, s * 0.4, s * 0.3),
        s * 0.05,
    );
    let _ = cr.stroke();
    rr(
        cr,
        (at.0 + s * 0.04, at.1 - s * 0.06, s * 0.22, s * 0.34),
        s * 0.05,
    );
    let _ = cr.fill();
}

fn welcome(cr: &Context, p: &Pal, m: Motion) {
    let e = |i| m.enter(i);
    // The app, with a soft ring that breathes.
    ill::ring_pulse(cr, p, (240.0, 52.0), 38.0, m, e(0));
    mark(cr, p, (240.0, 52.0), 60.0, e(0));
    // The computer, and a phone's message arriving on it.
    let a = e(1);
    let d = laptop(cr, p, (36.0, 112.0, 208.0, 132.0), a);
    let a3 = e(3);
    notification(
        cr,
        p,
        (d.0 + 14.0, d.1 + 12.0 - (1.0 - a3) * 10.0),
        "Messages",
        "Running late, 10 min",
        a3,
    );
    for (i, w) in [124.0, 88.0].iter().enumerate() {
        bar(cr, p, (d.0 + 14.0, d.1 + 74.0 + 13.0 * i as f64), *w, a);
    }
    // The phone it speaks for.
    let a = e(2);
    let d = phone(cr, p, (352.0, 100.0, 92.0, 156.0), a);
    rr(cr, (d.0 + 7.0, d.1 + 14.0, d.2 - 14.0, 34.0), 9.0);
    col(cr, p.tile(), a);
    let _ = cr.fill();
    for (i, w) in [38.0, 26.0].iter().enumerate() {
        rr(cr, (d.0 + 15.0, d.1 + 23.0 + 10.0 * i as f64, *w, 4.0), 2.0);
        col(cr, p.tile_fg(), 0.6 * a);
        let _ = cr.fill();
    }
    // The link, one pulse along it, and the check that says it holds.
    link(cr, p, (262.0, 186.0), (336.0, 186.0), m, e(4));
    badge(cr, p, (299.0, 186.0), 12.0, e(5));
}

fn pointer(cr: &Context, p: &Pal, (px, py): (f64, f64), a: f64) {
    cr.new_path();
    for (i, (dx, dy)) in [
        (0.0, 0.0),
        (0.0, 17.0),
        (4.5, 13.0),
        (8.0, 20.0),
        (11.0, 18.5),
        (7.5, 12.0),
        (13.0, 11.5),
    ]
    .iter()
    .enumerate()
    {
        if i == 0 {
            cr.move_to(px + dx, py + dy);
        } else {
            cr.line_to(px + dx, py + dy);
        }
    }
    cr.close_path();
    col(cr, p.text, a);
    let _ = cr.fill_preserve();
    cr.set_line_width(1.5);
    col(cr, p.surface, a);
    let _ = cr.stroke();
}

fn screens(cr: &Context, p: &Pal, m: Motion) {
    let e = |i| m.enter(i);
    let a = e(0);
    let d = laptop(cr, p, (30.0, 46.0, 292.0, 188.0), a);
    // A window on the computer: the phone's own screen in it.
    let w = (d.0 + 16.0, d.1 + 14.0, 152.0, d.3 - 28.0);
    card(cr, p, w, 9.0, p.surface, a);
    for i in 0..3 {
        cr.new_sub_path();
        cr.arc(
            w.0 + 12.0 + 9.0 * f64::from(i),
            w.1 + 11.0,
            2.5,
            0.0,
            2.0 * PI,
        );
        col(cr, p.outline, a);
        let _ = cr.fill();
    }
    let pd = phone(cr, p, (w.0 + 40.0, w.1 + 24.0, 72.0, w.3 - 34.0), a);
    for i in 0..3 {
        rr(
            cr,
            (
                pd.0 + 6.0,
                pd.1 + 10.0 + 24.0 * f64::from(i),
                pd.2 - 12.0,
                16.0,
            ),
            6.0,
        );
        col(cr, p.tile(), a);
        let _ = cr.fill();
    }
    // The pointer, steered from the phone: a slow loop.
    let at = (
        w.0 + 118.0 + m.bob(5.0, 0.0, 18.0),
        w.1 + 70.0 + m.bob(5.0, 0.25, 14.0),
    );
    pointer(cr, p, at, a);
    // The phone, as a touchpad and keys.
    let a = e(2);
    let d = phone(cr, p, (352.0, 62.0, 92.0, 178.0), a);
    let pad = (d.0 + 8.0, d.1 + 14.0, d.2 - 16.0, 78.0);
    rr(cr, pad, 10.0);
    cr.set_dash(&[4.0, 4.0], 0.0);
    cr.set_line_width(1.5);
    col(cr, p.line(), 0.8 * a);
    let _ = cr.stroke();
    cr.set_dash(&[], 0.0);
    // A finger's dot, on the pad, following the pointer.
    cr.new_sub_path();
    cr.arc(
        pad.0 + pad.2 / 2.0 + m.bob(5.0, 0.0, 14.0),
        pad.1 + pad.3 / 2.0 + m.bob(5.0, 0.25, 10.0),
        5.0,
        0.0,
        2.0 * PI,
    );
    col(cr, p.line(), 0.5 * a);
    let _ = cr.fill();
    for i in 0..3 {
        rr(
            cr,
            (d.0 + 8.0 + 24.0 * f64::from(i), d.1 + 108.0, 20.0, 14.0),
            5.0,
        );
        col(cr, p.surface, a);
        let _ = cr.fill_preserve();
        col(cr, p.edge, a);
        cr.set_line_width(1.0);
        let _ = cr.stroke();
    }
}

fn share(cr: &Context, p: &Pal, m: Motion) {
    let e = |i| m.enter(i);
    let a = e(0);
    // The phone holds a file and a note.
    let d = phone(cr, p, (28.0, 40.0, 124.0, 218.0), a);
    file_row(
        cr,
        p,
        (d.0 + 6.0, d.1 + 12.0, d.2 - 12.0),
        "Invoice-March.pdf",
        a,
    );
    note_card(cr, p, (d.0 + 6.0, d.1 + 58.0, d.2 - 12.0), a);
    let a = e(1);
    let dl = laptop(cr, p, (250.0, 70.0, 206.0, 132.0), a);
    let zone = (dl.0 + 14.0, dl.1 + 14.0, dl.2 - 28.0, dl.3 - 28.0);
    // The story, in order: the file goes over (its ring fills), lands as a
    // row with a check; then what was copied hops back to the phone.
    let f = if m.still { 0.5 } else { m.cycle(8.0, 0.0) };
    let go = ease_out(f / 0.3);
    let hop = ease_out((f - 0.58) / 0.22);
    let fade = 1.0 - ((f - 0.93) / 0.07).clamp(0.0, 1.0);
    let row_y = zone.1 + (zone.3 - 32.0) / 2.0;
    if f > 0.3 {
        file_row(
            cr,
            p,
            (zone.0, row_y, zone.2),
            "Invoice-March.pdf",
            a * fade,
        );
        badge(cr, p, (zone.0 + zone.2 - 2.0, row_y), 9.0, a * fade);
    } else {
        rr(cr, zone, 9.0);
        cr.set_dash(&[5.0, 4.0], 0.0);
        cr.set_line_width(1.5);
        col(cr, p.line(), 0.7 * a);
        let _ = cr.stroke();
        cr.set_dash(&[], 0.0);
    }
    if f <= 0.3 && f > 0.0 {
        let at = (
            128.0 + (zone.0 + zone.2 / 2.0 - 128.0) * go,
            104.0 + (zone.1 + zone.3 / 2.0 - 104.0) * go - 52.0 * (PI * go).sin(),
        );
        file_card(cr, p, at, go, a);
    }
    if f > 0.58 && f < 0.93 {
        // A "copied" chip from the computer to the phone's note.
        let from = (zone.0 + zone.2 * 0.4, row_y + 52.0);
        let to = (d.0 + 12.0, d.1 + 120.0);
        let at = (
            from.0 + (to.0 - from.0) * hop,
            from.1 + (to.1 - from.1) * hop - 46.0 * (PI * hop).sin(),
        );
        rr(cr, (at.0, at.1, 66.0, 26.0), 13.0);
        col(cr, p.accent, 1.0);
        let _ = cr.fill();
        glyph(
            cr,
            Glyph::Clip,
            (at.0 + 15.0, at.1 + 13.0),
            16.0,
            p.on_accent,
            1.0,
        );
        rr(cr, (at.0 + 28.0, at.1 + 10.0, 28.0, 5.0), 2.5);
        col(cr, p.on_accent, 0.8);
        let _ = cr.fill();
    }
    if f >= 0.8 {
        // Pasted: a third line in the note.
        bar(cr, p, (d.0 + 18.0, d.1 + 58.0 + 49.0), 48.0, a);
    }
}

/// The lines the terminals type.
const TYPED: [&str; 4] = [
    "$ ssh build-box",
    "$ cargo build --release",
    "   Compiling desklink",
    "    Finished in 41 s",
];

fn terminals(cr: &Context, p: &Pal, m: Motion) {
    let e = |i| m.enter(i);
    let a = e(0);
    let d = laptop(cr, p, (28.0, 48.0, 286.0, 184.0), a);
    let b = terminal_window(cr, p, d, a);
    let a2 = e(2);
    let ph = phone(cr, p, (356.0, 62.0, 96.0, 172.0), a2);
    rr(cr, ph, 10.0);
    col(cr, p.term_bg, a2);
    let _ = cr.fill();
    let total: usize = TYPED.iter().map(|l| l.len()).sum();
    let shown = if m.still {
        total
    } else {
        ((m.cycle(9.0, 0.0) / 0.5).min(1.0) * total as f64) as usize
    };
    let mut left = shown;
    let mut cursor = None;
    for (i, line) in TYPED.iter().enumerate() {
        let n = left.min(line.len());
        left -= n;
        let part = &line[..n];
        let c = if line.starts_with('$') {
            p.term_prompt
        } else {
            p.term_fg
        };
        let y = b.1 + 16.0 + 22.0 * i as f64;
        mono(cr, 12.0, part, (b.0, y), c, a);
        // The same session on the phone, in a smaller size.
        let short = part.get(..part.len().min(14)).unwrap_or(part);
        mono(
            cr,
            8.0,
            short,
            (ph.0 + 7.0, ph.1 + 18.0 + 14.0 * i as f64),
            c,
            a2,
        );
        if cursor.is_none() && (n < line.len() || i == TYPED.len() - 1) {
            cursor = Some((b.0 + mono_width(cr, 12.0, part) + 2.0, y - 11.0));
        }
    }
    if let Some((x, y)) = cursor {
        if m.still || (m.t * 1.6).fract() < 0.6 {
            cr.rectangle(x, y, 7.0, 13.0);
            col(cr, p.term_fg, 0.9 * a);
            let _ = cr.fill();
        }
    }
    // ONE pulse between the two: it is the same terminal.
    link(cr, p, (326.0, 142.0), (346.0, 142.0), m, e(3));
}

fn pair(cr: &Context, p: &Pal, m: Motion) {
    let e = |i| m.enter(i);
    let a = e(0);
    let d = laptop(cr, p, (112.0, 18.0, 112.0, 70.0), a);
    bar(cr, p, (d.0 + 10.0, d.1 + 12.0), 46.0, a);
    bar(cr, p, (d.0 + 10.0, d.1 + 24.0), 32.0, a);
    phone(cr, p, (300.0, 12.0, 48.0, 90.0), e(1));
    link(cr, p, (240.0, 56.0), (286.0, 56.0), m, e(2));
    badge(cr, p, (263.0, 56.0), 10.0, e(3));
}

// ---- The ground ------------------------------------------------------------------

/// The window's ground: a soft diagonal wash of the accent from the top
/// start corner, fading out by the middle, and a faint dot grid over it. No
/// solid fill (the window's own gradient shows through); flat and
/// quiet in high contrast.
pub(super) fn ground(cr: &Context, p: &Pal, w: f64, h: f64) {
    if !p.high {
        let wash = LinearGradient::new(0.0, 0.0, w * 0.8, h * 0.9);
        wash.add_color_stop_rgba(0.0, p.accent.0, p.accent.1, p.accent.2, 0.12);
        wash.add_color_stop_rgba(0.55, p.accent.0, p.accent.1, p.accent.2, 0.03);
        wash.add_color_stop_rgba(1.0, p.accent.0, p.accent.1, p.accent.2, 0.0);
        wash.set_extend(Extend::Pad);
        let _ = cr.set_source(&wash);
        cr.rectangle(0.0, 0.0, w, h);
        let _ = cr.fill();
    }
    // Dots every 28 px, brighter toward the top, gone by two thirds down.
    let dot: Rgba = mix(p.text, p.accent, 0.4);
    let step = 28.0;
    let (cols, rows) = ((w / step) as i32 + 1, (h / step) as i32 + 1);
    for r in 0..rows {
        let fade = (1.0 - f64::from(r) * step / (h * 0.66)).clamp(0.0, 1.0);
        if fade <= 0.0 {
            break;
        }
        for c in 0..cols {
            cr.rectangle(
                f64::from(c) * step + 14.0,
                f64::from(r) * step + 14.0,
                2.0,
                2.0,
            );
        }
        col(cr, dot, 0.09 * fade);
        let _ = cr.fill();
    }
}

// ---- Widgets ---------------------------------------------------------------------

/// The picture of `kind`: hidden from assistive technology; moves only when
/// animations are on (see `ill::illustration`).
pub(in crate::window) fn picture(kind: Kind, still: bool) -> gtk::DrawingArea {
    let area = ill::illustration(canvas(kind), scene_of(kind), still, 6.0);
    area.set_hexpand(true);
    area.set_vexpand(false);
    area.set_content_height((canvas(kind).1 / 2.0) as i32);
    area
}

/// The window-sized ground, drawn once per size or style. `on_size` is told
/// the window's size (the stages follow it).
pub(super) fn backdrop(on_size: impl Fn(i32, i32) + 'static) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder()
        .hexpand(true)
        .vexpand(true)
        .can_target(false)
        .build();
    area.set_accessible_role(gtk::AccessibleRole::Presentation);
    area.update_state(&[gtk::accessible::State::Hidden(true)]);
    area.set_draw_func(|_, cr, w, h| ground(cr, &Pal::load(), f64::from(w), f64::from(h)));
    area.connect_resize(move |_, w, h| on_size(w, h));
    area
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::window::ui_kit::illustration::STILL_T;

    const KINDS: [Kind; 5] = [
        Kind::Welcome,
        Kind::Screens,
        Kind::Share,
        Kind::Terminals,
        Kind::Pair,
    ];

    #[test]
    fn every_scene_stays_inside_its_canvas() {
        for kind in KINDS {
            let (cw, ch) = canvas(kind);
            for (x, y, w, h) in extents(kind) {
                assert!(*x >= 0.0 && *y >= 0.0, "{kind:?} starts outside");
                assert!(x + w <= cw && y + h <= ch, "{kind:?} leaves {cw}x{ch}");
            }
        }
    }

    #[test]
    fn every_tour_step_has_its_own_scene() {
        for (i, a) in TOUR_KINDS.iter().enumerate() {
            for b in &TOUR_KINDS[i + 1..] {
                assert_ne!(a, b);
            }
        }
        assert_eq!(
            TOUR_KINDS.len(),
            super::super::TOUR.len() + 1,
            "the glance and each page"
        );
    }

    #[test]
    fn the_stage_follows_the_window_and_is_never_taller_than_it() {
        // Big on a big window, smaller on a small one, smallest when tight.
        assert!(stage_height(1920.0, 1056.0) > stage_height(1280.0, 800.0));
        assert!(stage_height(1280.0, 800.0) > stage_height(800.0, 600.0));
        assert!(stage_height(800.0, 600.0) > stage_height(420.0, 800.0) - 80);
        assert!(stage_height(1920.0, 1056.0) >= 500);
        for (w, h) in [
            (420.0, 560.0),
            (800.0, 600.0),
            (1280.0, 800.0),
            (1920.0, 1056.0),
        ] {
            assert!(f64::from(stage_height(w, h)) <= h * 0.6, "{w}x{h}");
        }
        // The scene scales with the stage but never leaves it.
        for (w, h) in [(300.0, 180.0), (420.0, 240.0), (640.0, 520.0)] {
            let (s, x, y) = ill::fit(CANVAS, w, h, 6.0);
            assert!(s > 0.0 && (x >= 0.0 || s <= 0.25) && (y >= 0.0 || s <= 0.25));
        }
    }

    #[test]
    fn the_scenes_draw_in_every_style_and_moment_without_error() {
        crate::test_display::run(|| {
            let style = adw::StyleManager::default();
            let was = style.color_scheme();
            for scheme in [adw::ColorScheme::ForceLight, adw::ColorScheme::ForceDark] {
                style.set_color_scheme(scheme);
                let p = Pal::load();
                for kind in KINDS {
                    for t in [0.0, 0.5, 2.0, 5.0, STILL_T] {
                        let (cw, ch) = canvas(kind);
                        let surface = gtk::cairo::ImageSurface::create(
                            gtk::cairo::Format::ARgb32,
                            cw as i32,
                            ch as i32,
                        )
                        .unwrap();
                        let cr = Context::new(&surface).unwrap();
                        scene_of(kind)(
                            &cr,
                            &p,
                            Motion {
                                t,
                                still: t == STILL_T,
                            },
                        );
                        assert!(cr.status().is_ok(), "{kind:?} at {t}");
                    }
                }
                let surface =
                    gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, 900, 600).unwrap();
                let cr = Context::new(&surface).unwrap();
                ground(&cr, &p, 900.0, 600.0);
                assert!(cr.status().is_ok());
            }
            style.set_color_scheme(was);
        });
    }

    #[test]
    fn a_picture_is_hidden_from_assistive_technology() {
        crate::test_display::run(|| {
            for kind in KINDS {
                let area = picture(kind, true);
                assert_eq!(area.accessible_role(), gtk::AccessibleRole::Presentation);
            }
            let ground = backdrop(|_, _| {});
            assert_eq!(ground.accessible_role(), gtk::AccessibleRole::Presentation);
        });
    }
}
