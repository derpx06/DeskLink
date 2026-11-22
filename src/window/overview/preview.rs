//! The device card's preview: the phone (or tablet) drawn with Cairo, its
//! screen an abstract live state (battery, link, music), never the phone's
//! real screen (that needs the Phone screen feature and consent).
//!
//! Motion: frame-clock ticks only while the widget is mapped and the window
//! is active, only while something moves (a link coming up, charging, music,
//! a level change), and none at all when animations are off (a still
//! drawing). Transitions last 250 ms; the loops are 2 s or slower.
//!
//! Sibling edges: none (pure helpers first, drawing after).

use super::*;
use crate::application::token_color;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// What the preview is shaped like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shape {
    Phone,
    Tablet,
}

/// The device type the app knows ("phone", "tablet", "tv", ...) as a shape:
/// a tablet is its own, everything else is drawn as a phone.
pub(super) fn shape_of(device_type: &str) -> Shape {
    if device_type.eq_ignore_ascii_case("tablet") {
        Shape::Tablet
    } else {
        Shape::Phone
    }
}

impl Shape {
    /// The drawing area's size in px: (width, height).
    pub(super) fn area(self) -> (i32, i32) {
        match self {
            Shape::Phone => (96, 164),
            Shape::Tablet => (152, 164),
        }
    }

    /// The body's size in px: (width, height).
    fn body(self) -> (f64, f64) {
        match self {
            Shape::Phone => (80.0, 152.0),
            Shape::Tablet => (144.0, 108.0),
        }
    }
}

/// Whether to move at all: the system's animation switch.
pub(super) fn motion_allowed(animations_enabled: bool) -> bool {
    animations_enabled
}

fn animations_on() -> bool {
    motion_allowed(gtk::Settings::default().is_some_and(|s| s.is_gtk_enable_animations()))
}

/// How the preview shows the link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Link {
    Up,
    Connecting,
    Down,
}

impl Link {
    pub(super) fn of(device: &DeviceView) -> Self {
        match LinkState::of(device) {
            LinkState::Direct | LinkState::Relay | LinkState::Checking => Link::Up,
            LinkState::Connecting => Link::Connecting,
            LinkState::Offline => Link::Down,
        }
    }
}

/// Every transition, in milliseconds.
pub(super) const TRANSITION_MS: i64 = 250;
/// The one-shot ring when the link comes up.
const PULSE_MS: i64 = 700;
/// The slowest-moving ambient loops (charging glow, bolt) and the music bars.
const LOOP_S: f64 = 2.4;

/// The drawing is repainted at most this often (microseconds, 15 per second):
/// its ring and bars are slow, and every repaint presents the whole window.
/// While charging or playing it used to repaint on every frame (60 a second)
/// for as long as the phone charged.
const FRAME_US: i64 = 66_000;

/// Whether a repaint is due at `now` (frame-clock microseconds) when the last
/// one was at `last` (`None`: none yet).
pub(super) fn frame_due(last: Option<i64>, now: i64) -> bool {
    last.is_none_or(|last| now - last >= FRAME_US || now < last)
}

/// Whether the frame clock is needed now.
pub(super) fn needs_ticks(
    link: Link,
    charging: bool,
    playing: bool,
    since_ms: i64,
    easing_ms: i64,
) -> bool {
    match link {
        Link::Connecting => true,
        Link::Up => charging || playing || since_ms < PULSE_MS || easing_ms < TRANSITION_MS,
        Link::Down => since_ms < TRANSITION_MS || easing_ms < TRANSITION_MS,
    }
}

pub(super) fn ease_out(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t) * (1.0 - t) * (1.0 - t)
}

/// The battery level shown `ms` after it changed from `from` to `to`.
pub(super) fn level_now(from: f64, to: f64, ms: i64) -> f64 {
    from + (to - from) * ease_out(ms as f64 / TRANSITION_MS as f64)
}

/// The music bars' heights (0..1) at `t` seconds: slow, offset sines; low
/// and still while paused.
pub(super) fn eq_heights(t: f64, playing: bool) -> [f64; 4] {
    if !playing {
        return [0.2; 4];
    }
    let mut out = [0.0; 4];
    for (i, bar) in out.iter_mut().enumerate() {
        let period = LOOP_S + 0.35 * i as f64;
        let phase = i as f64 * 1.7;
        *bar = 0.55 + 0.4 * (std::f64::consts::TAU * t / period + phase).sin();
    }
    out
}

// What survives a rebuild of Home (it is redrawn on every change): the level
// last shown and the link state with when it began, so the preview neither
// starts again from empty nor repeats the one-shot ring.
thread_local! {
    static KEPT: RefCell<HashMap<String, (f64, Link, i64)>> = RefCell::new(HashMap::new());
}

struct Anim {
    shape: Shape,
    tint: &'static str, // the accent blue: one accent, not a hue per device
    from: f64,
    to: f64,
    level_t0: i64,
    link: Link,
    link_t0: i64,
    now: i64,
    charging: bool,
    playing: bool,
    motion: bool,
    dark: bool,
    colours: Option<[gtk::gdk::RGBA; 6]>,
    /// Lit link bars when the link is up (`dynamic::link_bars`).
    bars: usize,
    scale: f64,
    /// Up to two notification cards for the screen (`dynamic::screen_cards`).
    cards: Vec<(String, String)>,
}

impl Anim {
    fn since_ms(&self) -> i64 {
        (self.now - self.link_t0) / 1000
    }
    fn easing_ms(&self) -> i64 {
        (self.now - self.level_t0) / 1000
    }
    fn level(&self) -> f64 {
        if self.motion {
            level_now(self.from, self.to, self.easing_ms())
        } else {
            self.to
        }
    }
    fn busy(&self) -> bool {
        self.motion
            && needs_ticks(
                self.link,
                self.charging,
                self.playing,
                self.since_ms(),
                self.easing_ms(),
            )
    }
}

/// The preview for `device`, `playing`: whether music is playing.
pub(super) fn preview(
    device: &DeviceView,
    playing: bool,
    scale: f64,
    cards: Vec<(String, String)>,
) -> gtk::DrawingArea {
    let shape = shape_of(&device.device_type);
    let (w, h) = shape.area();
    // The hero draws it larger (the same drawing, scaled).
    let (w, h) = ((f64::from(w) * scale) as i32, (f64::from(h) * scale) as i32);
    let area = gtk::DrawingArea::builder()
        .content_width(w)
        .content_height(h)
        .valign(gtk::Align::Center)
        .halign(gtk::Align::Center)
        .css_classes(["dl-device-preview"])
        .accessible_role(gtk::AccessibleRole::Img)
        .build();
    let link = Link::of(device);
    let live = device.feature_transport_ready;
    let battery = device
        .battery_status
        .as_ref()
        .filter(|b| b.current_charge >= 0);
    let target = battery.map_or(0.0, |b| b.current_charge.clamp(0, 100) as f64 / 100.0);
    let charging = live && battery.is_some_and(|b| b.is_charging);
    let now = gtk::glib::monotonic_time();
    let kept = KEPT.with(|k| k.borrow().get(&device.id).copied());
    let (from, link_t0) = match kept {
        Some((level, was, since)) => (level, if was == link { since } else { now }),
        // A first look: the level rises into place and the ring shows once.
        None => (0.0, now),
    };
    let anim = Rc::new(RefCell::new(Anim {
        shape,
        tint: "blue",
        from,
        to: target,
        level_t0: now,
        link,
        link_t0,
        now,
        charging,
        playing: playing && link == Link::Up,
        motion: animations_on(),
        dark: false,
        colours: None,
        bars: super::dynamic::link_bars(
            link == Link::Up,
            matches!(LinkState::of(device), LinkState::Relay),
            device.rtt_ms.map(i64::from),
        ),
        scale,
        cards,
    }));
    let label = format!(
        "{} {}",
        device_type_label(&device.device_type),
        match link {
            Link::Up => "connected",
            Link::Connecting => "connecting",
            Link::Down => "not reachable",
        }
    );
    area.update_property(&[gtk::accessible::Property::Label(&label)]);
    let id = device.id.clone();
    {
        let anim = anim.clone();
        area.set_draw_func(move |_, cr, width, height| {
            let mut a = anim.borrow_mut();
            let dark = adw::StyleManager::default().is_dark();
            if a.colours.is_none() || a.dark != dark {
                a.dark = dark;
                let c = |n: &str| token_color(n);
                a.colours = Some([
                    c(&format!("dl_tint_{}_fg", a.tint)),
                    c("dl_success"),
                    c("dl_error"),
                    c(&format!("dl_tint_{}", a.tint)),
                    c("dl_text"),
                    c("dl_warn"),
                ]);
            }
            let k = a.scale;
            cr.scale(k, k);
            draw(cr, f64::from(width) / k, f64::from(height) / k, &a);
            let shown = a.level();
            KEPT.with(|k| {
                let mut k = k.borrow_mut();
                match k.get_mut(&id) {
                    Some(slot) => *slot = (shown, a.link, a.link_t0),
                    None => {
                        k.insert(id.clone(), (shown, a.link, a.link_t0));
                    }
                }
            });
        });
    }
    if anim.borrow().motion {
        wire_ticks(&area, &anim);
    }
    area
}

fn wire_ticks(area: &gtk::DrawingArea, anim: &Rc<RefCell<Anim>>) {
    let id: Rc<RefCell<Option<gtk::TickCallbackId>>> = Rc::new(RefCell::new(None));
    let start = {
        let (anim, id) = (anim.clone(), id.clone());
        move |area: &gtk::DrawingArea| {
            if id.borrow().is_some() || !anim.borrow().busy() {
                return;
            }
            let (anim, slot) = (anim.clone(), id.clone());
            let last: std::cell::Cell<Option<i64>> = std::cell::Cell::new(None);
            let tick = area.add_tick_callback(move |area, clock| {
                // A window that is not in front keeps its last picture.
                let active = area
                    .root()
                    .and_downcast::<gtk::Window>()
                    .is_none_or(|w| w.is_active() || ANIMATE_UNFOCUSED);
                if !active {
                    // No frame clock kept running for a picture that does not
                    // move: the window's `is-active` starts it again.
                    slot.borrow_mut().take();
                    return gtk::glib::ControlFlow::Break;
                }
                let now = clock.frame_time();
                if !frame_due(last.get(), now) {
                    return gtk::glib::ControlFlow::Continue;
                }
                last.set(Some(now));
                anim.borrow_mut().now = now;
                area.queue_draw();
                if anim.borrow().busy() {
                    gtk::glib::ControlFlow::Continue
                } else {
                    slot.borrow_mut().take();
                    gtk::glib::ControlFlow::Break
                }
            });
            *id.borrow_mut() = Some(tick);
        }
    };
    // The window coming to the front (after it was behind) starts it again.
    let watching: Rc<RefCell<Option<(gtk::Window, gtk::glib::SignalHandlerId)>>> =
        Rc::new(RefCell::new(None));
    {
        let (start, watching) = (start.clone(), watching.clone());
        area.connect_map(move |area| {
            // Time moved on while it was away: its ring is not replayed.
            start(area);
            if let Some(window) = area.root().and_downcast::<gtk::Window>() {
                let (weak, start) = (area.downgrade(), start.clone());
                let handler = window.connect_is_active_notify(move |window| {
                    if let (true, Some(area)) = (window.is_active(), weak.upgrade()) {
                        start(&area);
                    }
                });
                *watching.borrow_mut() = Some((window, handler));
            }
        });
    }
    area.connect_unmap(move |_| {
        if let Some((window, handler)) = watching.borrow_mut().take() {
            window.disconnect(handler);
        }
        if let Some(tick) = id.borrow_mut().take() {
            tick.remove();
        }
    });
    // Mapped already when built into a shown page.
    if area.is_mapped() {
        start(area);
    }
}

/// Under a bare X server there is no window manager to focus a window; the
/// screenshot rig sets this to see the frames.
const ANIMATE_UNFOCUSED: bool = cfg!(debug_assertions);

fn rounded(cr: &gtk::cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w / 2.0).min(h / 2.0);
    let q = std::f64::consts::FRAC_PI_2;
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -q, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, q);
    cr.arc(x + r, y + h - r, r, q, 2.0 * q);
    cr.arc(x + r, y + r, r, 2.0 * q, 3.0 * q);
    cr.close_path();
}

fn rgba(cr: &gtk::cairo::Context, c: &gtk::gdk::RGBA, alpha: f64) {
    cr.set_source_rgba(
        f64::from(c.red()),
        f64::from(c.green()),
        f64::from(c.blue()),
        f64::from(c.alpha()) * alpha,
    );
}

fn draw(cr: &gtk::cairo::Context, width: f64, height: f64, a: &Anim) {
    let Some([tint, mint, error, _wash, _text, warn]) = a.colours else {
        return;
    };
    let dim = if a.link == Link::Down { 0.5 } else { 1.0 };
    let t = a.now as f64 / 1e6;
    let (bw, bh) = a.shape.body();
    let (bx, by) = ((width - bw) / 2.0, (height - bh) / 2.0);
    let radius = if a.shape == Shape::Phone { 17.0 } else { 14.0 };
    // A soft shadow: a few faint, growing rounded rectangles.
    for i in 0..2 {
        let grow = f64::from(i) * 1.6;
        rounded(
            cr,
            bx - grow,
            by + 3.0 - grow / 2.0,
            bw + grow * 2.0,
            bh + grow * 2.0,
            radius + grow,
        );
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.07 * dim);
        let _ = cr.fill();
    }
    // The body: dark glass with a hairline of light on its edge.
    rounded(cr, bx, by, bw, bh, radius);
    cr.set_source_rgba(0.075, 0.08, 0.095, 1.0);
    let _ = cr.fill_preserve();
    cr.set_line_width(1.0);
    cr.set_source_rgba(1.0, 1.0, 1.0, 0.22 * dim);
    let _ = cr.stroke();
    // A side key.
    let (kx, ky, kw, kh) = match a.shape {
        Shape::Phone => (bx + bw, by + 38.0, 2.0, 22.0),
        Shape::Tablet => (bx + 30.0, by - 2.0, 22.0, 2.0),
    };
    cr.rectangle(
        kx - if a.shape == Shape::Phone { 0.5 } else { 0.0 },
        ky,
        kw,
        kh,
    );
    cr.set_source_rgba(1.0, 1.0, 1.0, 0.18 * dim);
    let _ = cr.fill();
    // The screen.
    let bezel = if a.shape == Shape::Phone { 5.0 } else { 7.0 };
    let (sx, sy, sw, sh) = (bx + bezel, by + bezel, bw - bezel * 2.0, bh - bezel * 2.0);
    let sr = radius - bezel + 1.0;
    cr.save().ok();
    rounded(cr, sx, sy, sw, sh, sr);
    cr.clip();
    cr.set_source_rgba(0.05, 0.055, 0.07, 1.0);
    let _ = cr.paint();
    let wash = gtk::cairo::LinearGradient::new(sx, sy, sx + sw * 0.4, sy + sh);
    let top = if a.link == Link::Down { 0.10 } else { 0.50 };
    wash.add_color_stop_rgba(
        0.0,
        f64::from(tint.red()),
        f64::from(tint.green()),
        f64::from(tint.blue()),
        top,
    );
    wash.add_color_stop_rgba(
        1.0,
        f64::from(tint.red()),
        f64::from(tint.green()),
        f64::from(tint.blue()),
        0.04,
    );
    let _ = cr.set_source(&wash);
    let _ = cr.paint();
    if a.link == Link::Down {
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.25);
        let _ = cr.paint();
    }
    let cx = sx + sw / 2.0;
    // Link bars, top left; they light one after another when the link
    // comes up, sweep while connecting, and go dark when it is gone.
    let since = a.since_ms();
    let lit = match a.link {
        Link::Up => {
            if a.motion {
                ((since / 80) as usize).min(a.bars)
            } else {
                a.bars
            }
        }
        Link::Connecting => {
            if a.motion {
                ((t * 3.0) as usize) % 4
            } else {
                1
            }
        }
        Link::Down => 0,
    };
    for i in 0..3usize {
        let h = 4.0 + 3.0 * i as f64;
        let x = sx + 10.0 + i as f64 * 5.0;
        rgba(cr, &mint, if i < lit { 0.95 } else { 0.25 });
        if a.link != Link::Up {
            cr.set_source_rgba(1.0, 1.0, 1.0, if i < lit { 0.8 } else { 0.22 });
        }
        rounded(cr, x, sy + 18.0 - h, 3.0, h, 1.0);
        let _ = cr.fill();
    }
    // The camera: a punched hole.
    let (camx, camy) = match a.shape {
        Shape::Phone => (cx, sy + 9.0),
        Shape::Tablet => (sx + 4.0, sy + sh / 2.0),
    };
    if a.shape == Shape::Phone {
        cr.arc(camx, camy, 2.6, 0.0, std::f64::consts::TAU);
        cr.set_source_rgba(0.0, 0.0, 0.0, 1.0);
        let _ = cr.fill();
    }
    // The battery, a vertical cell filling from the bottom.
    let unit = sw.min(sh * 0.62);
    let cw = (unit * 0.36).clamp(22.0, 38.0);
    let ch = cw * 1.85;
    let (bcx, bcy) = (cx, sy + sh * 0.46);
    let (cl, ct) = (bcx - cw / 2.0, bcy - ch / 2.0);
    let level = a.level();
    // Green from 40 %, amber from 15, red under 15 (`dynamic::battery_step`);
    // a charging phone stays green.
    let fill_colour = match super::dynamic::battery_step((level * 100.0).round() as i64) {
        _ if a.charging => mint,
        super::dynamic::BatteryStep::Good => mint,
        super::dynamic::BatteryStep::Low => warn,
        super::dynamic::BatteryStep::Critical => error,
    };
    if a.link == Link::Connecting {
        // A spinner while the link is set up.
        let turn = t * std::f64::consts::TAU / 1.2;
        cr.set_line_width(3.0);
        cr.set_line_cap(gtk::cairo::LineCap::Round);
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.85);
        cr.arc(bcx, bcy, 13.0, turn, turn + 4.2);
        let _ = cr.stroke();
    } else {
        if a.charging {
            // A gentle breathing glow around the cell.
            let breath = 0.5 + 0.5 * (std::f64::consts::TAU * t / LOOP_S).sin();
            let glow = if a.motion { 0.08 + 0.12 * breath } else { 0.12 };
            for i in 1..=3 {
                let g = f64::from(i) * 2.5;
                rounded(cr, cl - g, ct - g, cw + g * 2.0, ch + g * 2.0, 7.0 + g);
                rgba(cr, &mint, glow / f64::from(i + 1));
                let _ = cr.fill();
            }
        }
        // Outline, nub and fill.
        rounded(cr, cl, ct, cw, ch, 7.0);
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.35);
        let _ = cr.fill_preserve();
        cr.set_line_width(2.0);
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.75 * dim);
        let _ = cr.stroke();
        rounded(cr, bcx - cw * 0.2, ct - 4.0, cw * 0.4, 4.0, 1.5);
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.75 * dim);
        let _ = cr.fill();
        let inner = ch - 7.0;
        let fh = (inner * level).max(if level > 0.0 { 3.0 } else { 0.0 });
        if fh > 0.0 {
            cr.save().ok();
            rounded(cr, cl + 3.5, ct + 3.5, cw - 7.0, inner, 4.0);
            cr.clip();
            rounded(cr, cl + 3.5, ct + 3.5 + inner - fh, cw - 7.0, fh, 3.0);
            rgba(cr, &fill_colour, 0.95 * dim);
            let _ = cr.fill();
            cr.restore().ok();
        }
        if a.charging {
            // A bolt, pulsing slowly.
            let pulse = if a.motion {
                0.65 + 0.35 * (std::f64::consts::TAU * t / LOOP_S).sin().abs()
            } else {
                1.0
            };
            let u = cw / 22.0;
            cr.move_to(bcx + 2.0 * u, bcy - 8.0 * u);
            cr.line_to(bcx - 5.0 * u, bcy + 1.5 * u);
            cr.line_to(bcx - 0.5 * u, bcy + 1.5 * u);
            cr.line_to(bcx - 2.0 * u, bcy + 8.0 * u);
            cr.line_to(bcx + 5.0 * u, bcy - 2.0 * u);
            cr.line_to(bcx + 0.5 * u, bcy - 2.0 * u);
            cr.close_path();
            cr.set_source_rgba(1.0, 1.0, 1.0, pulse);
            let _ = cr.fill();
        }
    }
    // The ring, once, when the link comes up.
    if a.link == Link::Up && a.motion && since < PULSE_MS {
        let p = since as f64 / PULSE_MS as f64;
        cr.set_line_width(2.0);
        rgba(cr, &mint, 0.55 * (1.0 - p));
        cr.arc(
            bcx,
            bcy,
            ch * 0.5 + 4.0 + p * 22.0,
            0.0,
            std::f64::consts::TAU,
        );
        let _ = cr.stroke();
    }
    // Music: four bars under the cell.
    if a.playing {
        let hs = eq_heights(if a.motion { t } else { 0.0 }, true);
        let baseline = sy + sh * 0.80;
        for (i, k) in hs.iter().enumerate() {
            let hh = 3.0 + 12.0 * k;
            rgba(cr, &tint, 0.95);
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.85);
            rounded(cr, cx - 11.0 + i as f64 * 6.0, baseline - hh, 3.0, hh, 1.5);
            let _ = cr.fill();
        }
    }
    // Up to two notification cards under the cell (the app and the first
    // words; only when `dynamic::screen_cards` allowed them).
    if sh > 100.0 && a.shape == Shape::Phone {
        cr.select_font_face(
            "Sans",
            gtk::cairo::FontSlant::Normal,
            gtk::cairo::FontWeight::Bold,
        );
        for (i, (app, words)) in a.cards.iter().enumerate() {
            let y = sy + sh * 0.835 + i as f64 * 10.5;
            rounded(cr, sx + 6.0, y, sw - 12.0, 9.0, 3.0);
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.16 * dim);
            let _ = cr.fill();
            cr.set_font_size(3.6);
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.95 * dim);
            cr.move_to(sx + 9.0, y + 3.8);
            let _ = cr.show_text(app);
            cr.select_font_face(
                "Sans",
                gtk::cairo::FontSlant::Normal,
                gtk::cairo::FontWeight::Normal,
            );
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.8 * dim);
            cr.move_to(sx + 9.0, y + 7.6);
            let _ = cr.show_text(words);
            cr.select_font_face(
                "Sans",
                gtk::cairo::FontSlant::Normal,
                gtk::cairo::FontWeight::Bold,
            );
        }
    }
    // The home bar.
    rounded(cr, cx - 14.0, sy + sh - 7.0, 28.0, 3.0, 1.5);
    cr.set_source_rgba(1.0, 1.0, 1.0, 0.35);
    let _ = cr.fill();
    cr.restore().ok();
}
