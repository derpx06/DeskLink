//! The Appearance rows of This device: the style chooser (three thumbnail
//! cards, System, Light and Dark, drawn from the palette), the accent
//! colour (round swatches, a live Preview) and the underlined tabs the
//! parts of a section share. Cards and swatches are radio buttons: arrows
//! move and choose, Space chooses.
//!
//! Sibling edges: `mod.rs` (`with_icon`, `group`), `ui_kit::{accent, tokens}`.

use std::cell::RefCell;

use adw::prelude::*;
use gtk::glib;

use crate::application::appearance_scheme;
use crate::window::ui_kit::{self, accent, tokens, ButtonKind};
use accent::{load_appearance, save_appearance};

/// A swatch's id and its button.
type Pick = (&'static str, glib::WeakRef<gtk::CheckButton>);

thread_local! {
    /// The accent swatches' buttons, by id (the debug verb chooses one).
    static PICKS: RefCell<Vec<Pick>> = const { RefCell::new(Vec::new()) };
    /// The colour picker is open, or the Custom radio is being set by code:
    /// neither opens it (again).
    static PICKER_BUSY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// What repaints when the style or the accent changes.
    static DRAWN: RefCell<Vec<glib::WeakRef<gtk::DrawingArea>>> = const { RefCell::new(Vec::new()) };
    /// The "high contrast ignores this" notes.
    static NOTES: RefCell<Vec<glib::WeakRef<gtk::Label>>> = const { RefCell::new(Vec::new()) };
    /// The Theme cards (Mango, System look), the debug verb chooses one.
    static THEME_CARDS: RefCell<Vec<glib::WeakRef<gtk::CheckButton>>> = const { RefCell::new(Vec::new()) };
}

/// Turns "Match the system look" as a click does (the debug `systemlook` verb).
#[cfg(debug_assertions)]
pub(in crate::window) fn choose_system_look(on: bool) {
    choose_theme(if on { "system" } else { "neutral" });
}

/// Chooses a theme as a click on its card does (the debug `theme` verb).
#[cfg_attr(not(debug_assertions), allow(dead_code))]
pub(in crate::window) fn choose_theme(id: &str) {
    let Some(theme) = tokens::Theme::from_id(id) else {
        return;
    };
    let at = tokens::Theme::ALL
        .iter()
        .position(|t| *t == theme)
        .unwrap_or(0);
    let card = THEME_CARDS.with(|cards| cards.borrow().get(at).and_then(glib::WeakRef::upgrade));
    match card {
        Some(card) => card.set_active(true),
        None => {
            tokens::set_theme(theme);
            accent::save_theme(theme);
            crate::application::reload_styles();
            redraw_all();
        }
    }
}

/// Repaints the cards and swatches and shows the high-contrast notes
/// where they apply. Also run when the system style changes.
pub(in crate::window) fn redraw_all() {
    DRAWN.with(|list| {
        list.borrow_mut().retain(|area| match area.upgrade() {
            Some(area) => {
                area.queue_draw();
                true
            }
            None => false,
        })
    });
    let contrast = adw::StyleManager::default().is_high_contrast();
    NOTES.with(|list| {
        list.borrow_mut().retain(|note| match note.upgrade() {
            Some(note) => {
                note.set_visible(contrast);
                true
            }
            None => false,
        })
    });
}

/// Chooses a swatch as a click does (the debug `accent` verb).
#[cfg(debug_assertions)]
pub(in crate::window) fn choose_accent(id: &str) {
    let button = PICKS.with(|picks| {
        picks
            .borrow()
            .iter()
            .rev()
            .find(|(own, button)| *own == id && button.upgrade().is_some())
            .and_then(|(_, button)| button.upgrade())
    });
    // "custom:#rrggbb" picks that colour as the picker's OK does.
    if let Some(hex) = id.strip_prefix("custom:") {
        apply_custom(hex);
        return;
    }
    match button {
        Some(button) => button.set_active(true),
        None => {
            accent::set_choice(id);
            crate::application::reload_styles();
            redraw_all();
        }
    }
}

/// A colour picked for "Custom colour": kept, chosen, painted at once.
fn apply_custom(hex: &str) {
    if !accent::set_custom(hex) {
        return;
    }
    accent::save_custom(&accent::custom_hex().unwrap_or_default());
    accent::set_choice(accent::CUSTOM);
    accent::save(accent::CUSTOM);
    let button = PICKS.with(|picks| {
        picks
            .borrow()
            .iter()
            .rev()
            .find(|(own, b)| *own == accent::CUSTOM && b.upgrade().is_some())
            .and_then(|(_, b)| b.upgrade())
    });
    if let Some(button) = button.filter(|b| !b.is_active()) {
        let busy = PICKER_BUSY.with(|busy| busy.replace(true));
        button.set_active(true);
        PICKER_BUSY.with(|flag| flag.set(busy));
    }
    crate::application::reload_styles();
    redraw_all();
}

fn follow_style() {
    thread_local!(static ONCE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
    if ONCE.with(|once| once.replace(true)) {
        return;
    }
    let manager = adw::StyleManager::default();
    manager.connect_dark_notify(|_| redraw_all());
    manager.connect_high_contrast_notify(|_| redraw_all());
}

fn track(area: &gtk::DrawingArea) {
    DRAWN.with(|list| list.borrow_mut().push(area.downgrade()));
}

/// A token as colour components in one style (opaque grey when unknown).
fn colour(name: &str, dark: bool) -> gtk::gdk::RGBA {
    colour_in(tokens::theme(), name, dark)
}

/// [`colour`] in a theme: the system look (`matched`) or Mango.
fn colour_in(theme: tokens::Theme, name: &str, dark: bool) -> gtk::gdk::RGBA {
    let choice = accent::choice();
    let value = tokens::value_th(theme, &choice, name, dark, false);
    // The shell's tints are `mix(#base, @dl_accent, amount)`: worked out here
    // over the accent in force, so a Tinted preview carries the tint it will have.
    let mixed = value
        .and_then(|value| value.strip_prefix("mix(")?.strip_suffix(')'))
        .and_then(|inner| {
            let mut parts = inner.split(',').map(str::trim);
            let (base, amount) = (parts.next()?, parts.nth(1)?);
            let accent_hex = tokens::value_th(theme, &choice, "dl_accent", dark, false)?;
            Some(accent::to_hex(accent::mix(
                accent::parse_hex(base),
                accent::parse_hex(accent_hex),
                amount.parse().ok()?,
            )))
        });
    let parsed = match &mixed {
        Some(hex) => gtk::gdk::RGBA::parse(hex.as_str()).ok(),
        None => value.and_then(|value| gtk::gdk::RGBA::parse(value).ok()),
    };
    let mut colour = parsed.unwrap_or(gtk::gdk::RGBA::new(0.5, 0.5, 0.5, 1.0));
    // A tinted theme's cards carry a breath of the accent too.
    if theme == tokens::Theme::Classic && matches!(name, "dl_surface" | "dl_surface_2") {
        if let Some(hex) = tokens::value_th(theme, &choice, "dl_accent", dark, false) {
            let amount = if name == "dl_surface" { 0.03 } else { 0.045 };
            let base = [colour.red(), colour.green(), colour.blue()].map(f64::from);
            let tinted = accent::mix(base, accent::parse_hex(hex), amount);
            if let Ok(c) = gtk::gdk::RGBA::parse(accent::to_hex(tinted).as_str()) {
                colour = c;
            }
        }
    }
    colour
}

fn paint(cr: &gtk::cairo::Context, colour: &gtk::gdk::RGBA) {
    cr.set_source_rgba(
        f64::from(colour.red()),
        f64::from(colour.green()),
        f64::from(colour.blue()),
        f64::from(colour.alpha()),
    );
}

fn rounded(cr: &gtk::cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    use std::f64::consts::{FRAC_PI_2, PI};
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -FRAC_PI_2, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, FRAC_PI_2);
    cr.arc(x + r, y + h - r, r, FRAC_PI_2, PI);
    cr.arc(x + r, y + r, r, PI, 3.0 * FRAC_PI_2);
    cr.close_path();
}

fn fill_round(cr: &gtk::cairo::Context, rect: (f64, f64, f64, f64), r: f64, c: &gtk::gdk::RGBA) {
    rounded(cr, rect.0, rect.1, rect.2, rect.3, r);
    paint(cr, c);
    let _ = cr.fill();
}

const CARD: (i32, i32) = (80, 60);

/// A miniature window (sidebar and a page with a card and a button) in one
/// style's palette and the accent in force.
fn mini_window(cr: &gtk::cairo::Context, (w, h): (f64, f64), dark: bool) {
    mini_window_in(cr, (w, h), dark, tokens::theme());
}

/// [`mini_window`] in a theme, with its wash behind the panel.
fn mini_window_in(cr: &gtk::cairo::Context, (w, h): (f64, f64), dark: bool, theme: tokens::Theme) {
    let matched = theme == tokens::Theme::System;
    let colour = |name: &str, dark: bool| colour_in(theme, name, dark);
    let accent = colour("dl_accent", dark);
    fill_round(cr, (0.0, 0.0, w, h), 0.0, &colour("dl_bg", dark));
    if !matched {
        // The wash, from the theme's lighter corner to its deepest.
        let wash = gtk::cairo::LinearGradient::new(0.0, 0.0, w, h);
        for (at, name) in [(0.0, "dl_window_tint"), (1.0, "dl_window_tint_2")] {
            let c = colour(name, dark);
            wash.add_color_stop_rgb(
                at,
                f64::from(c.red()),
                f64::from(c.green()),
                f64::from(c.blue()),
            );
        }
        let _ = cr.set_source(&wash);
        let _ = cr.paint();
    }
    let (pad, gap) = (7.0, 5.0);
    let side = ((w - 2.0 * pad - gap) * 0.3).round();
    let (top, tall) = (pad, h - 2.0 * pad);
    fill_round(cr, (pad, top, side, tall), 7.0, &colour("dl_sidebar", dark));
    let page_x = pad + side + gap;
    let page_w = w - pad - page_x;
    fill_round(
        cr,
        (page_x, top, page_w, tall),
        7.0,
        &colour(if matched { "dl_surface" } else { "dl_panel" }, dark),
    );
    let mut dim = colour("dl_text_dim", dark);
    dim.set_alpha(0.35);
    // The sidebar's rows, one of them selected.
    fill_round(cr, (pad + 6.0, top + 9.0, side - 12.0, 7.0), 3.5, &accent);
    for row in 0..3 {
        let y = top + 23.0 + f64::from(row) * 11.0;
        fill_round(
            cr,
            (pad + 6.0, y, side - 12.0 - f64::from(row) * 4.0, 5.0),
            2.5,
            &dim,
        );
    }
    // The page: a title, a line of text and a filled button.
    fill_round(
        cr,
        (page_x + 10.0, top + 10.0, page_w * 0.45, 7.0),
        3.5,
        &colour("dl_text", dark),
    );
    fill_round(
        cr,
        (page_x + 10.0, top + 25.0, page_w * 0.7, 5.0),
        2.5,
        &dim,
    );
    fill_round(
        cr,
        (page_x + 10.0, top + 35.0, page_w * 0.55, 5.0),
        2.5,
        &dim,
    );
    fill_round(
        cr,
        (page_x + 10.0, top + tall - 24.0, 34.0, 14.0),
        7.0,
        &accent,
    );
}

/// A large live picture of the app in the theme, style and accent in force
/// (the "Choose your look" step): it repaints when any of them changes.
pub(in crate::window) fn live_preview() -> gtk::DrawingArea {
    follow_style();
    let area = gtk::DrawingArea::builder()
        .hexpand(true)
        .accessible_role(gtk::AccessibleRole::Presentation)
        .can_target(false)
        .build();
    area.update_state(&[gtk::accessible::State::Hidden(true)]);
    area.set_draw_func(|_, cr, w, h| {
        let dark = adw::StyleManager::default().is_dark();
        // The thumbnail's own proportions, scaled up and centred, with its
        // corners rounded.
        // Laid out at the size the thumbnails are drawn at (the miniature's
        // rows are in px: at 80 x 60 they were slivers once scaled up).
        let (cw, ch) = (f64::from(CARD.0) * 2.0, f64::from(CARD.1) * 2.0);
        let k = (f64::from(w) / cw).min(f64::from(h) / ch);
        let (pw, ph) = (cw * k, ch * k);
        cr.translate((f64::from(w) - pw) / 2.0, (f64::from(h) - ph) / 2.0);
        rounded(cr, 0.0, 0.0, pw, ph, 10.0 * k);
        cr.clip();
        cr.scale(k, k);
        mini_window(cr, (cw, ch), dark);
    });
    track(&area);
    area
}

/// The three cards: id, caption and how each is drawn.
const STYLES: [(&str, &str); 3] = [("system", "System"), ("light", "Light"), ("dark", "Dark")];

fn draw_style(area: &gtk::DrawingArea, cr: &gtk::cairo::Context, w: i32, h: i32, id: &str) {
    let size = (f64::from(w), f64::from(h));
    match id {
        "light" => mini_window(cr, size, false),
        "dark" => mini_window(cr, size, true),
        _ => {
            // The left half in the light palette, the right in the dark one
            // (mirrored in a right-to-left language, as the page is).
            let rtl = area.direction() == gtk::TextDirection::Rtl;
            let (light, dark) = if rtl {
                (size.0 / 2.0, 0.0)
            } else {
                (0.0, size.0 / 2.0)
            };
            let _ = cr.save();
            cr.rectangle(light, 0.0, size.0 / 2.0, size.1);
            cr.clip();
            mini_window(cr, size, false);
            let _ = cr.restore();
            cr.rectangle(dark, 0.0, size.0 / 2.0, size.1);
            cr.clip();
            mini_window(cr, size, true);
        }
    }
}

/// The heading of an appearance row: bold title, muted description, and
/// optionally a control at the end (the Preview button).
fn heading(title: &str, words: &str, end: Option<&gtk::Widget>) -> gtk::Box {
    let line = gtk::Box::builder().spacing(12).build();
    let text = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(2)
        .hexpand(true)
        .valign(gtk::Align::Center)
        .build();
    text.append(
        &gtk::Label::builder()
            .label(title)
            .xalign(0.0)
            .wrap(true)
            .css_classes(["dl-set-title"])
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build(),
    );
    text.append(
        &gtk::Label::builder()
            .label(words)
            .xalign(0.0)
            .wrap(true)
            .css_classes(["dl-set-desc"])
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build(),
    );
    line.append(&text);
    if let Some(end) = end {
        line.append(end);
    }
    line
}

/// A row of the Appearance group that holds its own controls: the title is
/// what the contract and the search list; nothing is drawn from it.
fn card_row(title: &str, content: &gtk::Box) -> adw::PreferencesRow {
    content.set_margin_top(14);
    content.set_margin_bottom(16);
    content.set_margin_start(16);
    content.set_margin_end(16);
    adw::PreferencesRow::builder()
        .title(title)
        .activatable(false)
        .focusable(false)
        .child(content)
        .build()
}

/// A row of choices that wraps in a narrow window; its children take no
/// focus of their own (the choices do).
fn flow(column_spacing: u32) -> gtk::FlowBox {
    gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .homogeneous(false)
        .column_spacing(column_spacing)
        .row_spacing(6)
        .max_children_per_line(12)
        // Filled, never Start: a FlowBox that is only as wide as it asks is measured for one line and
        // drawn on several by GTK 4.14 (Ubuntu 24.04), so the rows below it were covered. The choices
        // still sit at the start of the line.
        .hexpand(true)
        .halign(gtk::Align::Fill)
        .css_classes(["dl-choices"])
        .build()
}

/// Equal cards in one line of `per_line` (fewer when the window is narrower
/// than they can be): the same width, the same height, a 12 px gap.
fn uniform_grid(per_line: u32) -> gtk::FlowBox {
    let grid = flow(12);
    grid.set_homogeneous(true);
    grid.set_row_spacing(12);
    grid.set_max_children_per_line(per_line);
    grid.set_min_children_per_line(per_line.min(2));
    grid
}

fn add_choice(flow: &gtk::FlowBox, choice: &impl IsA<gtk::Widget>) {
    flow.append(choice);
    if let Some(child) = flow.last_child() {
        child.set_focusable(false);
    }
}

/// Left and Right (mirrored in right-to-left) move to the neighbour and
/// choose it, as a radio group or a tab list does.
pub(super) fn arrows_choose(container: &impl IsA<gtk::Widget>) {
    let container = container.as_ref();
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = container.downgrade();
    keys.connect_key_pressed(move |_, key, _, _| {
        let Some(container) = weak.upgrade() else {
            return glib::Propagation::Proceed;
        };
        let rtl = container.direction() == gtk::TextDirection::Rtl;
        let step: isize = match key {
            gtk::gdk::Key::Left | gtk::gdk::Key::KP_Left => {
                if rtl {
                    1
                } else {
                    -1
                }
            }
            gtk::gdk::Key::Right | gtk::gdk::Key::KP_Right => {
                if rtl {
                    -1
                } else {
                    1
                }
            }
            _ => return glib::Propagation::Proceed,
        };
        let mut kids = Vec::new();
        let mut child = container.first_child();
        while let Some(next) = child {
            child = next.next_sibling();
            // A wrapping row keeps each choice in a FlowBoxChild.
            match next.downcast_ref::<gtk::FlowBoxChild>() {
                Some(holder) => kids.extend(holder.child()),
                None => kids.push(next),
            }
        }
        let Some(at) = kids.iter().position(|kid| kid.is_focus()) else {
            return glib::Propagation::Proceed;
        };
        let to = (at as isize + step).clamp(0, kids.len() as isize - 1) as usize;
        let target = &kids[to];
        if let Some(button) = target.downcast_ref::<gtk::CheckButton>() {
            button.set_active(true);
        } else if let Some(button) = target.downcast_ref::<gtk::ToggleButton>() {
            button.set_active(true);
        }
        target.grab_focus();
        glib::Propagation::Stop
    });
    container.add_controller(keys);
}

/// "Style": System, Light and Dark as thumbnail cards. The choice applies
/// at once, through `adw::StyleManager`, and is kept as before.
pub(in crate::window) fn appearance_row() -> adw::PreferencesRow {
    follow_style();
    let current = load_appearance();
    let cards = uniform_grid(3);
    cards.set_margin_top(12);
    cards.update_property(&[gtk::accessible::Property::Label("Style")]);
    let mut first: Option<gtk::CheckButton> = None;
    for (id, name) in STYLES {
        let area = gtk::DrawingArea::builder()
            .content_width(CARD.0)
            .content_height(CARD.1)
            .hexpand(true)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build();
        area.set_draw_func(move |area, cr, w, h| draw_style(area, cr, w, h, id));
        track(&area);
        let face = gtk::Box::builder()
            .overflow(gtk::Overflow::Hidden)
            .css_classes(["dl-theme-thumb"])
            .build();
        face.append(&area);
        let badge = gtk::Box::builder()
            .halign(gtk::Align::End)
            .valign(gtk::Align::End)
            .margin_end(6)
            .margin_bottom(6)
            .css_classes(["dl-badge"])
            .build();
        badge.append(&ui_kit::icon("desklink-check-symbolic", 14));
        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(&face));
        overlay.add_overlay(&badge);
        let column = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .build();
        column.append(&overlay);
        column.append(
            &gtk::Label::builder()
                .label(name)
                .css_classes(["dl-theme-caption"])
                .halign(gtk::Align::Center)
                .accessible_role(gtk::AccessibleRole::Presentation)
                .build(),
        );
        let card = gtk::CheckButton::builder()
            .css_classes(["dl-theme-card"])
            .child(&column)
            .active(id == current)
            .build();
        card.update_property(&[gtk::accessible::Property::Label(name)]);
        match &first {
            Some(first) => card.set_group(Some(first)),
            None => first = Some(card.clone()),
        }
        card.connect_toggled(move |card| {
            if card.is_active() && load_appearance() != id {
                save_appearance(id);
                adw::StyleManager::default().set_color_scheme(appearance_scheme(id));
            }
        });
        add_choice(&cards, &card);
    }
    arrows_choose(&cards);
    let body = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .build();
    body.append(&heading(
        "Style",
        "Follow your system, or choose light or dark",
        None,
    ));
    body.append(&cards);
    card_row("Style", &body)
}

/// A swatch's disc and its mark in a style: the button colour and the text
/// colour on it. "System" has none (it is a split disc).
fn swatch_colours(id: &str, dark: bool) -> Option<(gtk::gdk::RGBA, gtk::gdk::RGBA)> {
    let set = accent::tokens(id, dark)?;
    let parse = |hex: &str| gtk::gdk::RGBA::parse(hex).unwrap_or(gtk::gdk::RGBA::BLACK);
    Some((parse(&set[0]), parse(&set[1])))
}

const DISC: f64 = 36.0;
const RING: f64 = 3.0;

fn draw_swatch(cr: &gtk::cairo::Context, (w, h): (i32, i32), id: &str, selected: bool, rtl: bool) {
    use std::f64::consts::TAU;
    let dark = adw::StyleManager::default().is_dark();
    let (cx, cy) = (f64::from(w) / 2.0, f64::from(h) / 2.0);
    let r = DISC / 2.0;
    let custom = id == accent::CUSTOM;
    if custom {
        // The colour wheel, always (never a fixed colour): a chosen colour is
        // the dot in its middle.
        for step in 0..72 {
            let (a0, a1) = (
                f64::from(step) * TAU / 72.0,
                f64::from(step + 1) * TAU / 72.0 + 0.02,
            );
            let [red, green, blue] = accent::from_oklch(0.74, 0.13, f64::from(step) * 5.0);
            cr.set_source_rgb(red, green, blue);
            cr.move_to(cx, cy);
            cr.arc(cx, cy, r, a0, a1);
            cr.close_path();
            let _ = cr.fill();
        }
        let dot = accent::custom_hex()
            .and_then(|hex| gtk::gdk::RGBA::parse(hex.as_str()).ok())
            .unwrap_or(gtk::gdk::RGBA::WHITE);
        cr.arc(cx, cy, 8.0, 0.0, TAU);
        paint(cr, &dot);
        let _ = cr.fill_preserve();
        cr.set_line_width(2.0);
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.95);
        let _ = cr.stroke();
        if selected {
            cr.set_line_width(2.0);
            cr.arc(cx, cy, r + 3.0, 0.0, TAU);
            paint(cr, &colour("dl_text", dark));
            let _ = cr.stroke();
        }
        return;
    }
    let mark;
    match swatch_colours(id, dark) {
        Some((disc, on)) => {
            paint(cr, &disc);
            cr.arc(cx, cy, r, 0.0, TAU);
            let _ = cr.fill();
            mark = on;
            if custom {
                // A pick near the ground colour needs an edge.
                cr.arc(cx, cy, r - 0.5, 0.0, TAU);
                paint(cr, &colour("dl_hairline_strong", dark));
                cr.set_line_width(1.0);
                let _ = cr.stroke();
                if !selected {
                    // The picker mark: a small ring at the lower edge.
                    paint(cr, &mark);
                    cr.set_line_width(1.6);
                    cr.arc(cx, cy, 4.5, 0.0, TAU);
                    let _ = cr.stroke();
                }
            }
            if selected {
                cr.set_line_width(2.0);
                cr.arc(cx, cy, r + 3.0, 0.0, TAU);
                paint(cr, &disc);
                let _ = cr.stroke();
            }
        }
        None => {
            // System ("follow the system"): half a light disc, half a dark
            // one, a small dot of the system's own accent between them.
            let (left, right) = if rtl { (true, false) } else { (false, true) };
            for (dark_half, side) in [(false, left), (true, right)] {
                cr.new_path();
                let (from, to) = if side {
                    (-TAU / 4.0, TAU / 4.0)
                } else {
                    (TAU / 4.0, 3.0 * TAU / 4.0)
                };
                cr.arc(cx, cy, r, from, to);
                cr.close_path();
                paint(
                    cr,
                    &colour(if dark_half { "dl_bg" } else { "dl_surface" }, dark_half),
                );
                let _ = cr.fill();
            }
            // The half-dark side is the style's own dark ground; the light
            // half needs an edge to read on a light card.
            cr.arc(cx, cy, r - 0.5, 0.0, TAU);
            paint(cr, &colour("dl_hairline_strong", dark));
            cr.set_line_width(1.0);
            let _ = cr.stroke();
            if !selected {
                let dot = tokens::value_in(true, "system", "dl_accent", dark, false)
                    .and_then(|v| gtk::gdk::RGBA::parse(v).ok())
                    .unwrap_or(gtk::gdk::RGBA::BLUE);
                paint(cr, &dot);
                cr.arc(cx, cy, 5.0, 0.0, TAU);
                let _ = cr.fill();
            }
            mark = gtk::gdk::RGBA::WHITE;
            if selected {
                cr.set_line_width(2.0);
                cr.arc(cx, cy, r + 3.0, 0.0, TAU);
                paint(cr, &colour("dl_text", dark));
                let _ = cr.stroke();
            }
        }
    }
    if selected {
        // The check: two strokes in the colour for text on the swatch.
        if id == "system" {
            // White on a wheel needs an edge to read on yellow.
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.35);
            cr.set_line_width(4.0);
            cr.move_to(cx - 6.0, cy + 0.5);
            cr.line_to(cx - 1.5, cy + 5.0);
            cr.line_to(cx + 6.5, cy - 4.5);
            cr.set_line_cap(gtk::cairo::LineCap::Round);
            cr.set_line_join(gtk::cairo::LineJoin::Round);
            let _ = cr.stroke();
        }
        paint(cr, &mark);
        cr.set_line_width(2.2);
        cr.set_line_cap(gtk::cairo::LineCap::Round);
        cr.set_line_join(gtk::cairo::LineJoin::Round);
        cr.move_to(cx - 6.0, cy + 0.5);
        cr.line_to(cx - 1.5, cy + 5.0);
        cr.line_to(cx + 6.5, cy - 4.5);
        let _ = cr.stroke();
    }
}

/// "Theme": Neutral (the default), Mango or the system look, two thumbnail cards.
/// The system look is the plain neutral surfaces and the system's own accent
/// (the swatches show disabled while it is on); the choice is the local
/// `appearance-match-system` preference, as the switch it replaced.
fn theme_row(swatches: &gtk::FlowBox, following: &gtk::Label) -> gtk::Box {
    let body = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .build();
    let line = heading(
        "Theme",
        "Paper and graphite, Midnight, Tinted by your accent, or your system's own",
        None,
    );
    line.add_css_class("dl-match-row");
    line.set_margin_top(16);
    body.append(&line);
    let cards = uniform_grid(4);
    cards.set_margin_top(12);
    cards.update_property(&[gtk::accessible::Property::Label("Theme")]);
    let mut first: Option<gtk::CheckButton> = None;
    THEME_CARDS.with(|list| list.borrow_mut().clear());
    for theme in tokens::Theme::ALL {
        let matched = theme == tokens::Theme::System;
        let area = gtk::DrawingArea::builder()
            .content_width(CARD.0)
            .content_height(CARD.1)
            .hexpand(true)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build();
        area.set_draw_func(move |_, cr, w, h| {
            let dark = adw::StyleManager::default().is_dark();
            mini_window_in(cr, (f64::from(w), f64::from(h)), dark, theme);
        });
        track(&area);
        let face = gtk::Box::builder()
            .overflow(gtk::Overflow::Hidden)
            .css_classes(["dl-theme-thumb"])
            .build();
        face.append(&area);
        let badge = gtk::Box::builder()
            .halign(gtk::Align::End)
            .valign(gtk::Align::End)
            .margin_end(6)
            .margin_bottom(6)
            .css_classes(["dl-badge"])
            .build();
        badge.append(&ui_kit::icon("desklink-check-symbolic", 14));
        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(&face));
        overlay.add_overlay(&badge);
        let column = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .build();
        column.append(&overlay);
        column.append(
            &gtk::Label::builder()
                // The canvas's short names; the full one is the accessible name.
                .label(match theme.name() {
                    "Paper and graphite" => "Paper",
                    "System look" => "System",
                    name => name,
                })
                .css_classes(["dl-theme-caption"])
                .halign(gtk::Align::Center)
                .accessible_role(gtk::AccessibleRole::Presentation)
                .build(),
        );
        let card = gtk::CheckButton::builder()
            .css_classes(["dl-theme-card"])
            .child(&column)
            .active(theme == tokens::theme())
            .build();
        card.update_property(&[gtk::accessible::Property::Label(theme.name())]);
        match &first {
            Some(first) => card.set_group(Some(first)),
            None => first = Some(card.clone()),
        }
        card.connect_toggled({
            let (swatches, following) = (swatches.downgrade(), following.downgrade());
            move |card| {
                if !card.is_active() || theme == tokens::theme() {
                    return;
                }
                tokens::set_theme(theme);
                accent::save_theme(theme);
                if let Some(swatches) = swatches.upgrade() {
                    swatches.set_sensitive(!matched);
                    swatches.set_opacity(if matched { 0.4 } else { 1.0 });
                }
                if let Some(following) = following.upgrade() {
                    following.set_visible(matched);
                }
                crate::application::reload_styles();
                redraw_all();
            }
        });
        THEME_CARDS.with(|list| list.borrow_mut().push(card.downgrade()));
        add_choice(&cards, &card);
    }
    arrows_choose(&cards);
    body.append(&cards);
    body
}

/// Opens the colour picker (`gtk::ColorDialog`: the wheel, the palette and a
/// hex field) with the current colour; OK applies it, Cancel puts the swatch
/// that was in force back.
fn open_picker(button: &gtk::CheckButton) {
    if PICKER_BUSY.with(|busy| busy.replace(true)) {
        return;
    }
    let before = shown_choice();
    let initial = accent::custom_hex()
        .and_then(|hex| gtk::gdk::RGBA::parse(hex).ok())
        .unwrap_or(gtk::gdk::RGBA::new(0.13, 0.56, 0.64, 1.0));
    let window = button.root().and_downcast::<gtk::Window>();
    let dialog = gtk::ColorDialog::builder()
        .title("Custom colour")
        .modal(true)
        .with_alpha(false)
        .build();
    let weak = button.downgrade();
    dialog.choose_rgba(
        window.as_ref(),
        Some(&initial),
        gtk::gio::Cancellable::NONE,
        move |result| {
            PICKER_BUSY.with(|busy| busy.set(false));
            match result {
                Ok(rgba) => apply_custom(&accent::to_hex([
                    f64::from(rgba.red()),
                    f64::from(rgba.green()),
                    f64::from(rgba.blue()),
                ])),
                Err(_) => {
                    // Cancelled: the radio goes back to what was in force.
                    let back = PICKS.with(|picks| {
                        picks
                            .borrow()
                            .iter()
                            .rev()
                            .find(|(own, b)| *own == before && b.upgrade().is_some())
                            .and_then(|(_, b)| b.upgrade())
                    });
                    if let Some(back) = back {
                        back.set_active(true);
                    } else if let Some(own) = weak.upgrade() {
                        own.queue_draw();
                    }
                }
            }
        },
    );
}

/// The swatch in force. "System" is the Match-system-look switch's job; the
/// default pick is Ultramarine.
fn shown_choice() -> String {
    match accent::choice().as_str() {
        "system" => "ultramarine".to_string(),
        other => other.to_string(),
    }
}

/// "Accent colour": the swatches, a note for high contrast and a Preview.
pub(in crate::window) fn accent_row() -> adw::PreferencesRow {
    follow_style();
    let current = shown_choice();
    let current = current.as_str();
    let body = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .build();
    body.append(&heading(
        "Accent colour",
        "Used for buttons, selection and links",
        None,
    ));
    // One tight wrapping row: 36 px discs, a 12 px gap (a 3 px ring each side).
    // Filled like every other choice row (see `flow`): a Start-aligned FlowBox is measured for one
    // line and drawn on two by GTK 4.14 (Ubuntu 24.04, found by the full suite in its container),
    // and the discs sat on the row below. The discs still start the line.
    let swatches = flow(2);
    swatches.set_margin_top(8);
    swatches.update_property(&[gtk::accessible::Property::Label("Accent colour")]);
    let mut first: Option<gtk::CheckButton> = None;
    for swatch in accent::SWATCHES.iter().filter(|s| s.id != "system") {
        let id = swatch.id;
        let area = gtk::DrawingArea::builder()
            .content_width((DISC + 2.0 * RING) as i32)
            .content_height((DISC + 2.0 * RING) as i32)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build();
        track(&area);
        let button = gtk::CheckButton::builder()
            .css_classes(["dl-swatch"])
            .child(&area)
            .active(id == current)
            .tooltip_text(swatch.name)
            .build();
        button.set_halign(gtk::Align::Start);
        button.update_property(&[gtk::accessible::Property::Label(swatch.name)]);
        {
            let button = button.downgrade();
            area.set_draw_func(move |area, cr, w, h| {
                let selected = button.upgrade().is_some_and(|button| button.is_active());
                let rtl = area.direction() == gtk::TextDirection::Rtl;
                draw_swatch(cr, (w, h), id, selected, rtl);
            });
        }
        match &first {
            Some(first) => button.set_group(Some(first)),
            None => first = Some(button.clone()),
        }
        button.connect_toggled({
            let area = area.downgrade();
            move |button| {
                if let Some(area) = area.upgrade() {
                    area.queue_draw();
                }
                if button.is_active() && accent::choice() != id {
                    accent::set_choice(id);
                    accent::save(id);
                    crate::application::reload_styles();
                    redraw_all();
                }
            }
        });
        PICKS.with(|picks| picks.borrow_mut().push((id, button.downgrade())));
        add_choice(&swatches, &button);
    }
    {
        let id = accent::CUSTOM;
        let name = "Custom colour";
        let area = gtk::DrawingArea::builder()
            .content_width((DISC + 2.0 * RING) as i32)
            .content_height((DISC + 2.0 * RING) as i32)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build();
        track(&area);
        let button = gtk::CheckButton::builder()
            .css_classes(["dl-swatch"])
            .child(&area)
            .active(id == current)
            .tooltip_text(name)
            .build();
        button.update_property(&[gtk::accessible::Property::Label(name)]);
        {
            let button = button.downgrade();
            area.set_draw_func(move |area, cr, w, h| {
                let selected = button.upgrade().is_some_and(|button| button.is_active());
                let rtl = area.direction() == gtk::TextDirection::Rtl;
                draw_swatch(cr, (w, h), id, selected, rtl);
            });
        }
        if let Some(first) = &first {
            button.set_group(Some(first));
        }
        button.connect_toggled({
            let area = area.downgrade();
            move |button| {
                if let Some(area) = area.upgrade() {
                    area.queue_draw();
                }
                if button.is_active() {
                    open_picker(button);
                }
            }
        });
        // Re-clicking the active swatch (a click or Space) opens it again.
        button.connect_activate(|button| {
            if button.is_active() {
                open_picker(button);
            }
        });
        let click = gtk::GestureClick::new();
        click.connect_released({
            let button = button.downgrade();
            move |_, _, _, _| {
                if let Some(button) = button.upgrade().filter(|b| b.is_active()) {
                    open_picker(&button);
                }
            }
        });
        button.add_controller(click);
        PICKS.with(|picks| picks.borrow_mut().push((id, button.downgrade())));
        add_choice(&swatches, &button);
    }
    arrows_choose(&swatches);
    body.append(&swatches);
    let matched = tokens::match_system();
    swatches.set_sensitive(!matched);
    swatches.set_opacity(if matched { 0.4 } else { 1.0 });
    let following = gtk::Label::builder()
        .label("Following your system")
        .xalign(0.0)
        .margin_top(4)
        .css_classes(["dl-set-desc"])
        .visible(matched)
        .build();
    body.append(&following);
    let note = gtk::Label::builder()
        .label("High contrast is on, so accent colours and the system look are not applied. Your choices are kept.")
        .xalign(0.0)
        .wrap(true)
        .margin_top(4)
        .css_classes(["dl-set-desc"])
        .visible(adw::StyleManager::default().is_high_contrast())
        .build();
    NOTES.with(|list| list.borrow_mut().push(note.downgrade()));
    body.append(&note);
    body.append(&theme_row(&swatches, &following));
    // The sample is what the accent does to the controls, in the accent in
    // force right now (the styles carry it: nothing here is coloured by hand).
    let sample = gtk::Box::builder()
        .spacing(12)
        .css_classes(["dl-accent-sample"])
        .build();
    let words = heading(
        "Preview",
        "Buttons, switches and chips in your accent",
        None,
    );
    let controls = flow(14);
    controls.set_valign(gtk::Align::Center);
    controls.set_halign(gtk::Align::End);
    // A sample, not an action: nothing happens when it is pressed, and it
    // is not a second filled button to choose (the tour has Next).
    let sample_button = ui_kit::button(ButtonKind::Primary, "Button", None);
    sample_button.set_can_target(false);
    sample_button.set_focusable(false);
    add_choice(&controls, &sample_button);
    let switch = gtk::Switch::builder()
        .active(true)
        .valign(gtk::Align::Center)
        .build();
    switch.update_property(&[gtk::accessible::Property::Label("Sample switch")]);
    add_choice(&controls, &switch);
    add_choice(&controls, &ui_kit::chip("Chip", None, true));
    let link = gtk::Label::builder()
        .use_markup(true)
        .label("<a href=\"https://example.invalid/\">Link</a>")
        .valign(gtk::Align::Center)
        .build();
    link.connect_activate_link(|_, _| glib::Propagation::Stop);
    add_choice(&controls, &link);
    let bar = ui_kit::progress(0.6);
    bar.set_width_request(96);
    add_choice(&controls, &bar);
    // Wraps under the words in a narrow window.
    let wrap = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .max_children_per_line(2)
        .column_spacing(16)
        .row_spacing(10)
        .homogeneous(false)
        .build();
    wrap.append(&words);
    wrap.append(&controls);
    for at in 0..2 {
        if let Some(child) = wrap.child_at_index(at) {
            child.set_focusable(false);
        }
    }
    sample.append(&wrap);
    body.append(&sample);
    card_row("Accent colour", &body)
}

/// Underlined tabs for the parts of a section: one is chosen, `on_change`
/// gets its index. A tab list for screen readers; arrows move and choose.
pub(super) fn tabs(
    labels: &[&str],
    selected: usize,
    on_change: impl Fn(usize) + 'static,
) -> (gtk::Box, Vec<gtk::ToggleButton>) {
    let row = gtk::Box::builder()
        .spacing(22)
        .css_classes(["dl-tabs"])
        .accessible_role(gtk::AccessibleRole::TabList)
        .build();
    let on_change = std::rc::Rc::new(on_change);
    let mut buttons: Vec<gtk::ToggleButton> = Vec::new();
    for (index, label) in labels.iter().enumerate() {
        let tab = gtk::ToggleButton::builder()
            .label(*label)
            .css_classes(["dl-tab"])
            .accessible_role(gtk::AccessibleRole::Tab)
            .build();
        if let Some(first) = buttons.first() {
            tab.set_group(Some(first));
        }
        tab.set_active(index == selected);
        tab.update_state(&[gtk::accessible::State::Selected(Some(index == selected))]);
        let on_change = on_change.clone();
        tab.connect_toggled(move |tab| {
            tab.update_state(&[gtk::accessible::State::Selected(Some(tab.is_active()))]);
            if tab.is_active() {
                on_change(index);
            }
        });
        row.append(&tab);
        buttons.push(tab);
    }
    arrows_choose(&row);
    (row, buttons)
}

/// "Serif titles" and "Compact density" (the canvas's Appearance): two
/// plain switches in the group, like every other row of it.
pub(in crate::window) fn look_rows() -> [adw::SwitchRow; 2] {
    let serif = adw::SwitchRow::builder()
        .title("Serif titles")
        .subtitle("Big names and headings")
        .active(accent::load_flag("serif", true))
        .build();
    serif.connect_active_notify(|row| {
        accent::save_flag("serif", row.is_active());
        if let Some(window) = row.root() {
            ui_kit::apply_look_flags(&window);
        }
    });
    let density = adw::SwitchRow::builder()
        .title("Compact density")
        .subtitle("Tighter rows for small windows")
        .active(accent::load_compact())
        .build();
    density.connect_active_notify(|row| {
        accent::save_compact(row.is_active());
        crate::application::reload_styles();
    });
    [serif, density]
}
