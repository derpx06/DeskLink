//! The scenes behind the illustrated empty, offline and error states (see
//! `banner::empty_state_illustrated`). One canvas of 240 x 160, drawn with the
//! shared illustration helpers: one line weight, flat tonal fills, ONE focal
//! object per scene, a dashed outline for what is missing. Scenes that show a
//! direction (a file travelling to the phone, a link) mirror in RTL.
//!
//! Sibling edges: `illustration`. No widgets of the app.

use std::f64::consts::PI;

use gtk::cairo::{Context, LineCap};

use super::illustration::{
    card, col, dotted_ring, ease_out, glyph, laptop, mono, phone, ring_pulse, rr, shield_lock, tri,
    Glyph, Motion, Pal, Rgba, Scene, LINE,
};

pub(crate) const CANVAS: (f64, f64) = (240.0, 160.0);

/// What an empty, offline or error state shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EmptyKind {
    Files,
    Bucket,
    Notes,
    NoResults,
    NotificationsQuiet,
    NotificationsOff,
    NotificationsLocked,
    Terminals,
    TerminalsLocked,
    Contacts,
    ContactsLocked,
    Clipboard,
    NoPhone,
    Searching,
    Offline,
    CantReach,
    TransferFailed,
    UpdateFailed,
    FileMissing,
    Activity,
}

impl EmptyKind {
    pub(crate) const ALL: [EmptyKind; 20] = [
        Self::Files,
        Self::Bucket,
        Self::Notes,
        Self::NoResults,
        Self::NotificationsQuiet,
        Self::NotificationsOff,
        Self::NotificationsLocked,
        Self::Terminals,
        Self::TerminalsLocked,
        Self::Contacts,
        Self::ContactsLocked,
        Self::Clipboard,
        Self::NoPhone,
        Self::Searching,
        Self::Offline,
        Self::CantReach,
        Self::TransferFailed,
        Self::UpdateFailed,
        Self::FileMissing,
        Self::Activity,
    ];

    pub(crate) fn scene(self) -> Scene {
        match self {
            Self::Files => files,
            Self::Bucket => bucket,
            Self::Notes => notes,
            Self::NoResults => no_results,
            Self::NotificationsQuiet => bell_quiet,
            Self::NotificationsOff => bell_off,
            Self::NotificationsLocked => locked,
            Self::Terminals => terminals,
            Self::TerminalsLocked => terminals_locked,
            Self::Contacts => contacts,
            Self::ContactsLocked => contacts_locked,
            Self::Clipboard => clipboard,
            Self::NoPhone => no_phone,
            Self::Searching => searching,
            Self::Offline => offline,
            Self::CantReach => cant_reach,
            Self::TransferFailed => transfer_failed,
            Self::UpdateFailed => update_failed,
            Self::FileMissing => file_missing,
            Self::Activity => activity,
        }
    }

    /// The glyph of the page empty states that are a tile, not a picture
    /// (the board's six cards): the accent's own tint, so the theme and the
    /// chosen accent colour it.
    pub(crate) fn tile_icon(self) -> Option<&'static str> {
        Some(match self {
            Self::Files | Self::Bucket => "desklink-description-symbolic",
            Self::Notes => "desklink-edit-note-symbolic",
            Self::NotificationsQuiet | Self::NotificationsOff => "desklink-notifications-symbolic",
            Self::Terminals => "desklink-terminal-symbolic",
            Self::Contacts => "desklink-person-symbolic",
            Self::Clipboard => "desklink-content-paste-symbolic",
            _ => return None,
        })
    }

    /// Search results go in lists; the rest are whole pages.
    pub(crate) fn default_compact(self) -> bool {
        matches!(self, Self::NoResults | Self::NotificationsQuiet)
    }
}

// ---- Pieces ----------------------------------------------------------------------

/// Mirrors the picture in a right-to-left locale (for scenes with a direction).
fn flip(cr: &Context) {
    if gtk::Widget::default_direction() == gtk::TextDirection::Rtl {
        cr.translate(CANVAS.0, 0.0);
        cr.scale(-1.0, 1.0);
    }
}

fn ink(p: &Pal) -> Rgba {
    if p.high {
        p.text
    } else {
        p.outline
    }
}

/// A soft round ground behind the focal object (flat, none in high contrast).
fn ground(cr: &Context, p: &Pal, a: f64) {
    if p.high {
        return;
    }
    cr.new_sub_path();
    cr.arc(120.0, 80.0, 66.0, 0.0, 2.0 * PI);
    col(cr, p.tile(), 0.5 * a);
    let _ = cr.fill();
}

/// A dashed outline: what is missing.
fn dashed(cr: &Context, p: &Pal, rect: (f64, f64, f64, f64), r: f64, a: f64) {
    rr(cr, rect, r);
    cr.set_line_width(if p.high { LINE + 0.5 } else { LINE });
    cr.set_dash(&[5.0, 6.0], 0.0);
    cr.set_line_cap(LineCap::Round);
    col(cr, ink(p), a);
    let _ = cr.stroke();
    cr.set_dash(&[], 0.0);
}

fn dashed_line(cr: &Context, p: &Pal, from: (f64, f64), to: (f64, f64), a: f64) {
    cr.move_to(from.0, from.1);
    cr.line_to(to.0, to.1);
    cr.set_line_width(LINE);
    cr.set_dash(&[0.1, 7.0], 0.0);
    cr.set_line_cap(LineCap::Round);
    col(cr, ink(p), a);
    let _ = cr.stroke();
    cr.set_dash(&[], 0.0);
}

fn disc(cr: &Context, p: &Pal, at: (f64, f64), r: f64, fill: Rgba, a: f64) {
    cr.new_sub_path();
    cr.arc(at.0, at.1, r, 0.0, 2.0 * PI);
    col(cr, fill, a);
    let _ = cr.fill_preserve();
    cr.set_line_width(if p.high { LINE } else { 1.0 });
    col(cr, if p.high { p.text } else { p.edge }, a);
    let _ = cr.stroke();
}

/// The error mark: a round badge with an exclamation point. The pink of an
/// error carries meaning (like the green of "linked").
fn alert(cr: &Context, p: &Pal, at: (f64, f64), r: f64, a: f64) {
    let (fill, fg) = p.tint(3);
    disc(cr, p, at, r, fill, a);
    col(cr, fg, a);
    cr.set_line_width((r * 0.18).max(1.6));
    cr.set_line_cap(LineCap::Round);
    cr.move_to(at.0, at.1 - r * 0.5);
    cr.line_to(at.0, at.1 + r * 0.08);
    let _ = cr.stroke();
    cr.new_sub_path();
    cr.arc(at.0, at.1 + r * 0.45, r * 0.12, 0.0, 2.0 * PI);
    let _ = cr.fill();
}

/// A blinking flag: on for the first part of each second, always when still.
fn blink(m: Motion) -> bool {
    m.still || m.cycle(1.1, 0.0) < 0.62
}

fn cap(cr: &Context) {
    cr.set_line_cap(LineCap::Round);
    cr.set_line_join(gtk::cairo::LineJoin::Round);
}

// ---- Scenes ----------------------------------------------------------------------

fn files(cr: &Context, p: &Pal, m: Motion) {
    flip(cr);
    let d = phone(cr, p, (156.0, 28.0, 66.0, 112.0), m.enter(0));
    dashed(
        cr,
        p,
        (d.0 + 8.0, d.1 + d.3 - 36.0, d.2 - 16.0, 24.0),
        8.0,
        0.8,
    );
    let f = if m.still {
        0.62
    } else {
        ease_out(tri(m.cycle(3.4, 0.0)))
    };
    let x = 56.0 + 50.0 * f;
    for i in 1..=3 {
        cr.new_sub_path();
        cr.arc(x - 30.0 - 9.0 * i as f64, 84.0, 2.4, 0.0, 2.0 * PI);
        col(cr, p.line(), (0.6 - 0.15 * i as f64) * m.enter(1));
        let _ = cr.fill();
    }
    let a = m.enter(1);
    card(cr, p, (x - 22.0, 58.0, 44.0, 54.0), 10.0, p.tile(), a);
    glyph(cr, Glyph::Doc, (x, 85.0), 30.0, p.tile_fg(), a);
}

fn bucket(cr: &Context, p: &Pal, m: Motion) {
    ground(cr, p, 1.0);
    dashed(cr, p, (88.0, 18.0, 64.0, 58.0), 12.0, m.enter(1));
    let dy = m.bob(2.4, 0.0, 3.0);
    let a = m.enter(2);
    card(cr, p, (104.0, 32.0 + dy, 32.0, 38.0), 8.0, p.tile(), a);
    glyph(cr, Glyph::Doc, (120.0, 51.0 + dy), 20.0, p.tile_fg(), a);
    let a = m.enter(0);
    card(cr, p, (76.0, 90.0, 88.0, 50.0), 10.0, p.surface, a);
    card(cr, p, (70.0, 80.0, 100.0, 16.0), 8.0, p.surface_2, a);
}

fn notes(cr: &Context, p: &Pal, m: Motion) {
    ground(cr, p, 1.0);
    let a = m.enter(0);
    card(cr, p, (66.0, 28.0, 108.0, 100.0), 14.0, p.surface, a);
    if blink(m) {
        rr(cr, (84.0, 46.0, 3.0, 20.0), 1.5);
        col(cr, p.line(), 1.0);
        let _ = cr.fill();
    }
    dashed_line(cr, p, (84.0, 88.0), (150.0, 88.0), 0.7 * a);
    dashed_line(cr, p, (84.0, 106.0), (130.0, 106.0), 0.7 * a);
    let _ = cr.save();
    cr.translate(154.0, 112.0 + m.bob(2.2, 0.0, 1.5));
    cr.rotate(0.8);
    rr(cr, (-6.0, -34.0, 12.0, 36.0), 4.0);
    col(cr, p.tile(), m.enter(1));
    let _ = cr.fill_preserve();
    cr.set_line_width(if p.high { LINE } else { 1.0 });
    col(cr, if p.high { p.text } else { p.edge }, m.enter(1));
    let _ = cr.stroke();
    cr.move_to(-6.0, 4.0);
    cr.line_to(6.0, 4.0);
    cr.line_to(0.0, 17.0);
    cr.close_path();
    col(cr, p.line(), m.enter(1));
    let _ = cr.fill();
    let _ = cr.restore();
}

fn no_results(cr: &Context, p: &Pal, m: Motion) {
    ground(cr, p, 1.0);
    dashed(cr, p, (70.0, 32.0, 84.0, 78.0), 12.0, 0.9);
    dashed_line(cr, p, (86.0, 58.0), (130.0, 58.0), 0.7);
    dashed_line(cr, p, (86.0, 76.0), (118.0, 76.0), 0.7);
    let _ = cr.save();
    cr.translate(0.0, m.bob(2.6, 0.0, 2.0));
    disc(cr, p, (136.0, 94.0), 24.0, p.surface, m.enter(1));
    cr.new_sub_path();
    cr.arc(136.0, 94.0, 24.0, 0.0, 2.0 * PI);
    cr.set_line_width(4.0);
    col(cr, p.line(), m.enter(1));
    let _ = cr.stroke();
    cap(cr);
    cr.move_to(153.0, 111.0);
    cr.line_to(170.0, 128.0);
    cr.set_line_width(7.0);
    let _ = cr.stroke();
    let _ = cr.restore();
}

/// A bell: a dome that flares at the lip, a rim line and a clapper.
fn bell(cr: &Context, (cx, cy): (f64, f64), c: Rgba, a: f64) {
    cap(cr);
    col(cr, c, a);
    cr.set_line_width(4.0);
    cr.move_to(cx - 24.0, cy + 14.0);
    cr.curve_to(
        cx - 16.0,
        cy + 8.0,
        cx - 16.0,
        cy - 4.0,
        cx - 14.0,
        cy - 12.0,
    );
    cr.curve_to(
        cx - 12.0,
        cy - 22.0,
        cx + 12.0,
        cy - 22.0,
        cx + 14.0,
        cy - 12.0,
    );
    cr.curve_to(
        cx + 16.0,
        cy - 4.0,
        cx + 16.0,
        cy + 8.0,
        cx + 24.0,
        cy + 14.0,
    );
    cr.close_path();
    let _ = cr.stroke();
    cr.new_sub_path();
    cr.arc(cx, cy + 23.0, 4.5, 0.0, 2.0 * PI);
    let _ = cr.fill();
    cr.move_to(cx, cy - 20.0);
    cr.line_to(cx, cy - 26.0);
    let _ = cr.stroke();
}

fn bell_quiet(cr: &Context, p: &Pal, m: Motion) {
    ground(cr, p, 1.0);
    disc(cr, p, (120.0, 80.0), 46.0, p.tile(), m.enter(0));
    bell(cr, (120.0, 80.0), p.tile_fg(), m.enter(1));
    ring_pulse(cr, p, (120.0, 80.0), 50.0, m, 1.0);
}

fn bell_off(cr: &Context, p: &Pal, m: Motion) {
    ground(cr, p, 1.0);
    let a = m.enter(0);
    disc(cr, p, (120.0, 80.0), 46.0, p.surface_2, a);
    bell(cr, (120.0, 80.0), p.text_dim, a);
    cap(cr);
    for (c, w) in [(p.surface_2, 9.0), (p.text_dim, 4.0)] {
        col(cr, c, m.enter(1));
        cr.set_line_width(w);
        cr.move_to(94.0, 54.0);
        cr.line_to(146.0, 106.0);
        let _ = cr.stroke();
    }
}

fn locked(cr: &Context, p: &Pal, m: Motion) {
    ground(cr, p, 1.0);
    dotted_ring(cr, p, (56.0, 16.0, 128.0, 128.0), m, m.enter(0));
    shield_lock(cr, p, (120.0, 80.0), 46.0, m.enter(1));
}

fn terminal_body(cr: &Context, p: &Pal, a: f64) -> (f64, f64, f64, f64) {
    let b = super::illustration::terminal_window(cr, p, (40.0, 32.0, 160.0, 96.0), a);
    mono(cr, 15.0, "$", (b.0 + 4.0, b.1 + 18.0), p.term_prompt, a);
    b
}

fn terminals(cr: &Context, p: &Pal, m: Motion) {
    ground(cr, p, 1.0);
    let a = m.enter(0);
    let b = terminal_body(cr, p, a);
    if blink(m) {
        rr(cr, (b.0 + 20.0, b.1 + 6.0, 8.0, 15.0), 1.5);
        col(cr, p.term_fg, 0.85 * a);
        let _ = cr.fill();
    }
}

fn terminals_locked(cr: &Context, p: &Pal, m: Motion) {
    ground(cr, p, 1.0);
    terminal_body(cr, p, m.enter(0));
    let a = m.enter(1);
    disc(cr, p, (180.0, 118.0), 24.0, p.surface, a);
    glyph(cr, Glyph::Lock, (180.0, 118.0), 26.0, p.tile_fg(), a);
}

fn contacts(cr: &Context, p: &Pal, m: Motion) {
    ground(cr, p, 1.0);
    card(
        cr,
        p,
        (62.0, 28.0, 116.0, 104.0),
        14.0,
        p.surface,
        m.enter(0),
    );
    let a = m.enter(1);
    cr.new_sub_path();
    cr.arc(120.0, 62.0, 14.0, 0.0, 2.0 * PI);
    cr.set_line_width(LINE);
    cr.set_dash(&[5.0, 6.0], 0.0);
    cap(cr);
    col(cr, ink(p), a);
    let _ = cr.stroke();
    cr.new_sub_path();
    cr.arc(120.0, 116.0, 30.0, PI, 2.0 * PI);
    let _ = cr.stroke();
    cr.set_dash(&[], 0.0);
}

fn contacts_locked(cr: &Context, p: &Pal, m: Motion) {
    ground(cr, p, 1.0);
    let a = m.enter(0);
    card(cr, p, (62.0, 28.0, 116.0, 104.0), 14.0, p.surface, a);
    for i in 0..2 {
        let y = 44.0 + 32.0 * (i as f64);
        disc(cr, p, (86.0, y + 10.0), 12.0, p.tile(), a);
        super::illustration::bar(cr, p, (106.0, y + 2.0), 54.0, a);
        super::illustration::bar(cr, p, (106.0, y + 14.0), 36.0, a);
    }
    let b = m.enter(1);
    disc(cr, p, (172.0, 124.0), 22.0, p.surface, b);
    glyph(cr, Glyph::Lock, (172.0, 124.0), 24.0, p.tile_fg(), b);
}

fn clipboard(cr: &Context, p: &Pal, m: Motion) {
    ground(cr, p, 1.0);
    let a = m.enter(0);
    card(cr, p, (80.0, 34.0, 80.0, 100.0), 12.0, p.surface, a);
    card(cr, p, (104.0, 26.0, 32.0, 18.0), 8.0, p.tile(), a);
    dashed_line(cr, p, (96.0, 70.0), (144.0, 70.0), 0.8 * m.enter(1));
    dashed_line(cr, p, (96.0, 88.0), (144.0, 88.0), 0.8 * m.enter(1));
    dashed_line(cr, p, (96.0, 106.0), (122.0, 106.0), 0.8 * m.enter(1));
}

fn pair(cr: &Context, p: &Pal, m: Motion, dim: f64) -> (f64, f64, f64, f64) {
    laptop(cr, p, (14.0, 52.0, 84.0, 56.0), m.enter(0));
    (176.0, 42.0, 48.0 + dim * 0.0, 84.0)
}

fn no_phone(cr: &Context, p: &Pal, m: Motion) {
    flip(cr);
    pair(cr, p, m, 0.0);
    for i in 0..5 {
        let f = if m.still {
            0.0
        } else {
            m.cycle(2.4, -(i as f64) * 0.12)
        };
        let a = (0.85 - 0.16 * (i as f64)).max(0.15) * (0.7 + 0.3 * tri(f));
        cr.new_sub_path();
        cr.arc(112.0 + 12.0 * (i as f64), 80.0, 2.4, 0.0, 2.0 * PI);
        col(cr, p.line(), a * m.enter(1));
        let _ = cr.fill();
    }
    dashed(cr, p, (176.0, 38.0, 48.0, 84.0), 14.0, m.enter(2));
}

fn searching(cr: &Context, p: &Pal, m: Motion) {
    ground(cr, p, 1.0);
    laptop(cr, p, (70.0, 46.0, 100.0, 66.0), m.enter(0));
    dotted_ring(cr, p, (36.0, 14.0, 168.0, 132.0), m, m.enter(1));
}

fn broken_link(cr: &Context, p: &Pal, m: Motion) {
    for (from, n) in [(108.0, 4), (152.0, 3)] {
        for i in 0..n {
            cr.new_sub_path();
            cr.arc(from + 8.0 * (i as f64), 80.0, 2.4, 0.0, 2.0 * PI);
            col(cr, p.line(), 0.8 * m.enter(1));
            let _ = cr.fill();
        }
    }
    ring_pulse(cr, p, (140.0, 80.0), 8.0, m, m.enter(1));
}

fn offline(cr: &Context, p: &Pal, m: Motion) {
    flip(cr);
    pair(cr, p, m, 0.0);
    phone(cr, p, (176.0, 42.0, 48.0, 84.0), m.enter(2));
    broken_link(cr, p, m);
}

fn cant_reach(cr: &Context, p: &Pal, m: Motion) {
    flip(cr);
    pair(cr, p, m, 0.0);
    phone(cr, p, (176.0, 42.0, 48.0, 84.0), 0.55 * m.enter(2));
    broken_link(cr, p, m);
    alert(cr, p, (218.0, 46.0), 11.0, m.enter(3));
}

fn transfer_failed(cr: &Context, p: &Pal, m: Motion) {
    ground(cr, p, 1.0);
    let a = m.enter(0);
    card(cr, p, (88.0, 38.0, 64.0, 82.0), 12.0, p.tile(), a);
    glyph(cr, Glyph::Doc, (120.0, 79.0), 36.0, p.tile_fg(), a);
    alert(cr, p, (150.0, 42.0), 16.0, m.enter(1));
}

fn update_failed(cr: &Context, p: &Pal, m: Motion) {
    ground(cr, p, 1.0);
    disc(cr, p, (120.0, 80.0), 44.0, p.tile(), m.enter(0));
    let a = m.enter(1);
    cap(cr);
    col(cr, p.tile_fg(), a);
    cr.set_line_width(4.0);
    cr.new_sub_path();
    cr.arc(120.0, 80.0, 22.0, -2.5, 0.7);
    let _ = cr.stroke();
    let e: f64 = 0.7;
    let (px, py) = (120.0 + 22.0 * e.cos(), 80.0 + 22.0 * e.sin());
    let (dx, dy) = (-e.sin(), e.cos());
    for s in [-1.0, 1.0] {
        cr.move_to(px, py);
        cr.line_to(px - dx * 9.0 - dy * 7.0 * s, py - dy * 9.0 + dx * 7.0 * s);
        let _ = cr.stroke();
    }
    alert(cr, p, (152.0, 48.0), 15.0, m.enter(2));
}

fn file_missing(cr: &Context, p: &Pal, m: Motion) {
    ground(cr, p, 1.0);
    let a = m.enter(0);
    dashed(cr, p, (88.0, 32.0, 64.0, 84.0), 10.0, a);
    dashed_line(cr, p, (100.0, 66.0), (140.0, 66.0), 0.8 * a);
    dashed_line(cr, p, (100.0, 82.0), (140.0, 82.0), 0.8 * a);
    dashed_line(cr, p, (100.0, 98.0), (124.0, 98.0), 0.8 * a);
}

fn activity(cr: &Context, p: &Pal, m: Motion) {
    ground(cr, p, 1.0);
    for i in 0..3 {
        let a = m.enter(i);
        let y = 38.0 + 32.0 * (i as f64);
        dashed(
            cr,
            p,
            (64.0, y, 112.0, 24.0),
            9.0,
            a * (1.0 - 0.2 * (i as f64)),
        );
        cr.new_sub_path();
        cr.arc(78.0, y + 12.0, 3.0, 0.0, 2.0 * PI);
        col(cr, p.line(), a);
        let _ = cr.fill();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gtk::cairo::{Content, RecordingSurface};

    /// Every scene stays inside its canvas, still and moving, at several times.
    #[test]
    fn no_scene_overflows_its_canvas() {
        crate::test_display::run(|| {
            let style = adw::StyleManager::default();
            let was = style.color_scheme();
            for scheme in [adw::ColorScheme::ForceLight, adw::ColorScheme::ForceDark] {
                style.set_color_scheme(scheme);
                let p = Pal::load();
                for kind in EmptyKind::ALL {
                    for (t, still) in [
                        (super::super::illustration::STILL_T, true),
                        (0.3, false),
                        (1.7, false),
                        (2.9, false),
                    ] {
                        let surface = RecordingSurface::create(Content::ColorAlpha, None).unwrap();
                        let cr = Context::new(&surface).unwrap();
                        (kind.scene())(&cr, &p, Motion { t, still });
                        let (x, y, w, h) = surface.ink_extents();
                        let eps = 0.5;
                        assert!(
                            x >= -eps
                                && y >= -eps
                                && x + w <= CANVAS.0 + eps
                                && y + h <= CANVAS.1 + eps,
                            "{kind:?} at {t}: {x},{y} {w}x{h}"
                        );
                        assert!(w > 20.0 && h > 20.0, "{kind:?} draws something");
                    }
                }
            }
            style.set_color_scheme(was);
        });
    }
}
