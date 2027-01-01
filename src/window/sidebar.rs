//! The sidebar: the selected device's card, which opens the device
//! switcher, the page list with its counts, and the footer.

use std::cell::RefCell;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::glib;

use super::ui_kit::{button, status_dot, status_pill, ButtonKind, Tone};
use super::{DesklinkWindow, MAIN_PAGES, PAGES};
use crate::device_links::device::DeviceView;
use crate::present::{
    about::{INVITE, REPO, STAR},
    link_bars, Presentation,
};
use crate::window::ui_kit::presence_dot;

/// Where the last selected device is kept: `~/.config/desklink/last-device`,
/// beside the `appearance` file. Its own file, so the pairing records are
/// never rewritten for it.
/// The name of the sidebar's one row that is not a page: it opens GitHub.
const STAR_ROW: &str = "star";

fn last_device_path() -> Option<std::path::PathBuf> {
    Some(dirs::config_dir()?.join("desklink").join("last-device"))
}

pub(super) fn load_last_device() -> Option<String> {
    let text = std::fs::read_to_string(last_device_path()?).ok()?;
    let id = text.trim();
    (!id.is_empty()).then(|| id.to_string())
}

pub(super) fn save_last_device(device_id: &str) {
    let Some(path) = last_device_path() else {
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(error) = std::fs::write(&path, device_id) {
        eprintln!("[UI] Could not remember the selected device: {error}");
    }
}

/// The sidebar's words and thresholds as pure functions (no GTK), so they are
/// tested without a display.
pub(super) mod words {
    use crate::device_links::device::DeviceView;
    use crate::present::Presentation;

    /// The sidebar is a rail at or below this width in sp (`window.ui`).
    #[cfg(test)] // pinned against window.ui's breakpoints; the live layout is AdwBreakpoint's
    pub(in crate::window) const RAIL_AT_SP: f64 = 1000.0;
    /// ... and folds away behind the header's menu button at or below this.
    #[cfg(test)] // pinned against window.ui's breakpoints; the live layout is AdwBreakpoint's
    pub(in crate::window) const COLLAPSE_AT_SP: f64 = 860.0;

    #[cfg(test)]
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(in crate::window) enum Layout {
        Full,
        Rail,
        Collapsed,
    }

    /// The layout for a window `width_px` wide at `text_scale` (1.0 normal):
    /// breakpoints are in sp, which grow with the text size, so large text
    /// reaches the rail at a wider window and the labels keep their room.
    #[cfg(test)] // pinned against window.ui's breakpoints; the live layout is AdwBreakpoint's
    pub(in crate::window) fn layout(width_px: f64, text_scale: f64) -> Layout {
        let sp = width_px / text_scale.max(0.5);
        if sp <= COLLAPSE_AT_SP {
            Layout::Collapsed
        } else if sp <= RAIL_AT_SP {
            Layout::Rail
        } else {
            Layout::Full
        }
    }

    /// The card's second line: "Connected \u{b7} Wi-Fi", "Connecting\u{2026}",
    /// "Can't reach" (its "last seen" is the tooltip's). The round trip is
    /// left to the bars' tooltip.
    pub(in crate::window) fn card_status(device: &DeviceView) -> String {
        let words = Presentation::steady(device);
        let route = words.short.split(" \u{b7} ").next().unwrap_or("");
        match words.status {
            crate::window::ui_kit::Status::Ok if !route.is_empty() => {
                format!("{} \u{b7} {route}", words.word)
            }
            // Away: the words alone (the card is narrow); "last seen" is the
            // tooltip's and the screen reader's.
            _ => words.word.to_string(),
        }
    }

    /// The battery chip: percent and whether it is charging; nothing while
    /// the phone has not reported, or while its link is down (a stale value).
    pub(in crate::window) fn battery(device: &DeviceView) -> Option<(i64, bool)> {
        let battery = device.battery_status.as_ref()?;
        (device.trusted && device.feature_transport_ready && battery.current_charge >= 0)
            .then(|| (battery.current_charge.clamp(0, 100), battery.is_charging))
    }

    /// What a page row's end shows.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(in crate::window) enum Badge {
        Count(usize),
        /// Something waits, with no number to give.
        Dot,
    }

    /// "7", "99+".
    pub(in crate::window) fn badge_text(count: usize) -> String {
        if count > 99 {
            "99+".to_string()
        } else {
            count.to_string()
        }
    }

    /// A row's name for a screen reader: "Notifications, 25 unread".
    pub(in crate::window) fn row_name(title: &str, page: &str, badge: Option<Badge>) -> String {
        match (page, badge) {
            (_, None) => title.to_string(),
            ("notifications", Some(Badge::Count(n))) => format!("{title}, {n} unread"),
            ("terminals", Some(Badge::Count(n))) => format!("{title}, {n} open"),
            ("files", Some(Badge::Count(n))) => format!("{title}, {n} moving"),
            (_, Some(Badge::Count(n))) => format!("{title}, {n}"),
            // The Settings dot names what is missing itself (`update_rows`).
            ("settings", Some(Badge::Dot)) => title.to_string(),
            (_, Some(Badge::Dot)) => format!("{title}, a question is waiting"),
        }
    }

    /// "Ctrl+4" for `<control>4`.
    pub(in crate::window) fn shortcut_label(accel: &str) -> String {
        accel.replace("<control>", "Ctrl+")
    }

    /// A row's tooltip: its name and key.
    pub(in crate::window) fn row_tip(title: &str, accel: Option<&str>) -> String {
        match accel {
            Some(accel) => format!("{title} ({})", shortcut_label(accel)),
            None => title.to_string(),
        }
    }

    /// What is moving now, for the status above the buttons.
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub(in crate::window) struct Moving {
        pub sending: usize,
        pub receiving: usize,
        pub syncing: usize,
        /// Everything moving is waiting for the phone.
        pub paused: bool,
        /// 0 to 1 over what is moving, when known.
        pub fraction: Option<f64>,
    }

    /// "Sending 2 files", "Syncing 3 files", "Waiting for Pixel 9", and the
    /// percent when known; `None` when nothing moves.
    pub(in crate::window) fn mini_status(
        moving: &Moving,
        phone: &str,
    ) -> Option<(String, Option<u8>)> {
        let all = moving.sending + moving.receiving + moving.syncing;
        if all == 0 {
            return None;
        }
        let files = |n: usize| {
            if n == 1 {
                "1 file".to_string()
            } else {
                format!("{n} files")
            }
        };
        let text = if moving.paused {
            format!("Waiting for {phone}")
        } else if moving.sending == all {
            format!("Sending {}", files(all))
        } else if moving.receiving == all {
            format!("Receiving {}", files(all))
        } else if moving.syncing == all {
            format!("Syncing {}", files(all))
        } else {
            format!("Moving {}", files(all))
        };
        let percent = moving
            .fraction
            .filter(|_| !moving.paused)
            .map(|f| (f.clamp(0.0, 1.0) * 100.0).floor() as u8);
        Some((text, percent))
    }
}

#[derive(Debug)]
pub(super) struct Sidebar {
    /// Each page's row and the box at its end that holds its count.
    rows: Vec<(String, gtk::ListBoxRow, gtk::Box, gtk::Overlay)>,
    /// What each part was drawn from, to redraw only on change.
    card_key: RefCell<String>,
    rows_key: RefCell<String>,
    switcher_key: RefCell<String>,
    switcher: gtk::ListBox,
    /// The words that move with the round trip, set in place: the card's
    /// detail, and each switcher row's (device id, row, detail).
    switcher_details: RefCell<Vec<(String, gtk::ListBoxRow, gtk::Label)>>,
    /// What the rail was last applied for (rail, card, rows): the tree is
    /// walked only when it changes.
    rail_key: RefCell<String>,
    /// The phone card's words for a screen reader, which the rail also uses
    /// as its tooltip.
    card_label: RefCell<String>,
    /// Whether the header showed its title before the rail hid it (a crowded
    /// window-button layout hides it on its own).
    title_before: std::cell::Cell<Option<bool>>,
    /// Whether the last rail state was a rail.
    last_rail: std::cell::Cell<Option<bool>>,
    /// The card's lines, link bars and rail ring (shown or hidden by `set_rail`).
    card_parts: RefCell<Option<(gtk::Widget, gtk::Widget, gtk::Widget)>>,
    /// The card's three link-quality bars, lit in place with the round trip.
    bars: RefCell<Option<gtk::Box>>,
    /// How far the transfer line under the card is filled (0 to 1).
    transfer: std::rc::Rc<std::cell::Cell<f64>>,
    /// The primary "Send files" button above Settings.
    send: gtk::Button,
    /// The transfers mini-status above it: shown while files move or the
    /// Bucket syncs (a revealer, 180 ms; instant with animations off).
    status: gtk::Button,
    status_reveal: gtk::Revealer,
    status_text: gtk::Label,
    status_percent: gtk::Label,
    status_ring: gtk::DrawingArea,
    status_fraction: std::rc::Rc<std::cell::Cell<f64>>,
}

/// Three bars, 6, 9 and 12 px high (`.dl-bars`), the first `level` lit.
fn bars_glyph() -> gtk::Box {
    let bars = gtk::Box::builder()
        .spacing(2)
        .valign(gtk::Align::Center)
        .css_classes(["dl-bars"])
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    for _ in 0..3 {
        bars.append(&gtk::Box::builder().valign(gtk::Align::End).build());
    }
    bars
}

/// Lights the first `level` bars; dim while the link is not up.
fn set_bars(bars: &gtk::Box, device: &DeviceView) {
    let level = link_bars(device);
    let mut child = bars.first_child();
    let mut at = 0;
    while let Some(bar) = child {
        if at < level {
            bar.add_css_class("on");
        } else {
            bar.remove_css_class("on");
        }
        at += 1;
        child = bar.next_sibling();
    }
    let words = Presentation::of(device);
    bars.set_tooltip_text(Some(&words.short));
    if words.status == super::ui_kit::Status::Ok {
        bars.remove_css_class("idle");
    } else {
        bars.add_css_class("idle");
    }
}

/// What the device card is drawn from: not the round trip.
fn card_key(device: &DeviceView) -> String {
    format!("{}\n{:?}", device.name, Presentation::steady(device))
}

/// What the switcher is drawn from: not the round trips.
/// What the drawn art depends on besides the device: the accent and look.
pub(in crate::window) fn look_key() -> String {
    format!(
        "{}{:?}{:?}",
        super::ui_kit::accent::choice(),
        super::ui_kit::accent::custom_hex(),
        super::ui_kit::tokens::look()
    )
}

fn switcher_key(devices: &[DeviceView], selected: &DeviceView) -> String {
    devices
        .iter()
        .map(|device| {
            format!(
                "{}|{}|{}|{:?}",
                device.id,
                device.name,
                device.device_type,
                Presentation::steady(device)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
        + &selected.id
        + &look_key()
}

/// What a switcher row says to a screen reader.
fn row_label(device: &DeviceView, words: &Presentation, current: bool) -> String {
    format!(
        "{}, {}{}",
        device.name,
        words.spoken(),
        if current { ", selected" } else { "" }
    )
}

/// The sidebar's own header bar (the app name, the main menu, window buttons
/// at the start) is only there when it has a job: the sidebar is the whole
/// window (collapsed, `dl-collapsed` on the window), or window buttons or the
/// window icon sit at its start. Otherwise the phone card is the top of the
/// sidebar, as in the design. The window carries `dl-collapsed` for the panel
/// to go edge to edge.
pub(super) fn sync_header(win: &DesklinkWindow) {
    let imp = win.imp();
    let collapsed = imp.split_view.is_collapsed();
    let layout = gtk::Settings::default()
        .and_then(|settings| settings.gtk_decoration_layout())
        .unwrap_or_default();
    let shown = collapsed || super::crowded_start(&layout);
    imp.sidebar_header.set_visible(shown);
    imp.device_card.set_margin_top(if shown { 4 } else { 16 });
    if collapsed {
        win.add_css_class("dl-collapsed");
    } else {
        win.remove_css_class("dl-collapsed");
    }
    sync_beside(win);
}

/// `dl-beside` on the window while the full sidebar stands beside the page:
/// a message is then centred on the page, not on the window (ui-kit.css).
fn sync_beside(win: &DesklinkWindow) {
    if win.imp().rail.get() || win.imp().split_view.is_collapsed() {
        win.remove_css_class("dl-beside");
    } else {
        win.add_css_class("dl-beside");
    }
}

/// Every label under `widget`, not those in a popover of it (the phone
/// switcher belongs to the card but is not part of its face: its names and
/// "Pair another device" must stay).
pub(super) fn labels_in(widget: &gtk::Widget) -> Vec<gtk::Label> {
    let mut out = Vec::new();
    let mut stack = vec![widget.clone()];
    while let Some(next) = stack.pop() {
        if next.is::<gtk::Popover>() {
            continue;
        }
        if let Some(label) = next.downcast_ref::<gtk::Label>() {
            out.push(label.clone());
        }
        let mut child = next.first_child();
        while let Some(c) = child {
            child = c.next_sibling();
            stack.push(c);
        }
    }
    out
}

/// Puts a row's count box on its icon's corner (rail) or at its end.
fn place_count(content: &gtk::Box, glyph: &gtk::Overlay, end: &gtk::Box, rail: bool) {
    let on_icon = end
        .parent()
        .is_some_and(|parent| parent == *glyph.upcast_ref::<gtk::Widget>());
    if rail == on_icon {
        return;
    }
    if on_icon {
        glyph.remove_overlay(end);
    } else {
        content.remove(end);
    }
    if rail {
        end.set_halign(gtk::Align::End);
        end.set_valign(gtk::Align::Start);
        // The overlay is wider than the icon, so the count sits beside its
        // corner with no negative margin.
        glyph.set_width_request(32);
        glyph.set_height_request(26);
        glyph.add_overlay(end);
    } else {
        end.set_halign(gtk::Align::Fill);
        end.set_valign(gtk::Align::Center);
        glyph.set_width_request(-1);
        glyph.set_height_request(-1);
        content.append(end);
    }
}

impl Sidebar {
    pub(super) fn new(win: &DesklinkWindow) -> Self {
        let imp = win.imp();
        let mut rows = Vec::new();
        // Under Settings, last of all: seen, never in the way.
        let star = [(STAR_ROW, STAR, "desklink-star-symbolic")];
        for (index, (name, title, icon)) in PAGES.iter().chain(&star).enumerate() {
            // All actions has no row: Home, the menu and Find anything open it.
            if *name == "actions" {
                continue;
            }
            let content = gtk::Box::builder().spacing(11).build();
            // The icon in an overlay: in the rail the count sits on its corner.
            let glyph = gtk::Overlay::builder()
                .child(
                    &gtk::Image::builder()
                        .icon_name(*icon)
                        .pixel_size(20)
                        .css_classes(["nav-icon"])
                        .accessible_role(gtk::AccessibleRole::Presentation)
                        .build(),
                )
                .build();
            content.append(&glyph);
            let words = |text: &str, classes: &[&str]| {
                gtk::Label::builder()
                    .label(text)
                    .xalign(0.0)
                    .hexpand(true)
                    .ellipsize(gtk::pango::EllipsizeMode::End)
                    .css_classes(classes.to_vec())
                    .build()
            };
            if *name == STAR_ROW {
                let two = gtk::Box::builder()
                    .orientation(gtk::Orientation::Vertical)
                    .valign(gtk::Align::Center)
                    .build();
                two.append(&words(title, &["nav-label"]));
                two.append(&words(INVITE, &["nav-label", "nav-sub"]));
                content.append(&two);
            } else {
                content.append(&words(title, &["nav-label"]));
            }
            let end = gtk::Box::builder()
                .spacing(8)
                .valign(gtk::Align::Center)
                .build();
            content.append(&end);
            let row = gtk::ListBoxRow::builder().child(&content).build();
            row.set_widget_name(name);
            row.update_property(&[gtk::accessible::Property::Label(title)]);
            if index < MAIN_PAGES {
                imp.nav_list.append(&row);
            } else {
                imp.footer_list.append(&row);
            }
            rows.push((name.to_string(), row, end, glyph));
        }
        for list in [&imp.nav_list, &imp.footer_list] {
            let window = win.downgrade();
            list.connect_row_activated(move |_, row| {
                if let Some(window) = window.upgrade() {
                    if row.widget_name() == STAR_ROW {
                        let told = window.downgrade();
                        crate::about::visit(&window, REPO, move |words| {
                            if let Some(window) = told.upgrade() {
                                window.show_feature_toast(words);
                            }
                        });
                    } else {
                        window.show_page(&row.widget_name());
                    }
                    // Settings opens a dialog and leaves the page as it was:
                    // the list's own selection must go back to that page.
                    let page = window.imp().page.borrow().clone();
                    if let Some(sidebar) = window.imp().sidebar.borrow().as_ref() {
                        sidebar.select(&page);
                    }
                }
            });
        }
        // A letter typed on the page lists or the search field starts "Find
        // anything" with it.
        for widget in [
            imp.nav_list.upcast_ref::<gtk::Widget>(),
            imp.footer_list.upcast_ref(),
            imp.sidebar_search.upcast_ref(),
        ] {
            let keys = gtk::EventControllerKey::new();
            let window = win.downgrade();
            keys.connect_key_pressed(move |_, key, _, state| {
                let letter = key.to_unicode().filter(|c| c.is_alphanumeric());
                let plain = !state.intersects(
                    gtk::gdk::ModifierType::CONTROL_MASK
                        | gtk::gdk::ModifierType::ALT_MASK
                        | gtk::gdk::ModifierType::SUPER_MASK,
                );
                match (letter, window.upgrade()) {
                    (Some(letter), Some(window)) if plain && !super::palette::is_open() => {
                        super::palette::toggle(&window, &letter.to_string());
                        glib::Propagation::Stop
                    }
                    _ => glib::Propagation::Proceed,
                }
            });
            widget.add_controller(keys);
        }

        // Tonal: a page's one filled button is its own (`DESKTOP-SPEC`).
        let send = button(
            ButtonKind::Tonal,
            "Send files",
            Some("desklink-upload-file-symbolic"),
        );
        send.add_css_class("dl-side-send");
        send.set_hexpand(true);
        send.set_action_name(Some("win.send-files"));
        send.update_property(&[gtk::accessible::Property::Label("Send files")]);
        // The mini-status sits above the button in the same column.
        let status_fraction = std::rc::Rc::new(std::cell::Cell::new(0.0f64));
        let status_ring = gtk::DrawingArea::builder()
            .content_width(22)
            .content_height(22)
            .valign(gtk::Align::Center)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build();
        {
            let fraction = status_fraction.clone();
            status_ring.set_draw_func(move |_, cr, width, height| {
                let (cx, cy) = (f64::from(width) / 2.0, f64::from(height) / 2.0);
                let radius = cx.min(cy) - 2.0;
                let colour = |name: &str| {
                    let c = crate::application::token_color(name);
                    (
                        f64::from(c.red()),
                        f64::from(c.green()),
                        f64::from(c.blue()),
                        f64::from(c.alpha()),
                    )
                };
                cr.set_line_width(2.5);
                let (r, g, b, a) = colour("dl_hairline_strong");
                cr.set_source_rgba(r, g, b, a);
                cr.arc(cx, cy, radius, 0.0, std::f64::consts::TAU);
                let _ = cr.stroke();
                let (r, g, b, a) = colour("dl_accent");
                cr.set_source_rgba(r, g, b, a);
                let start = -std::f64::consts::FRAC_PI_2;
                cr.arc(
                    cx,
                    cy,
                    radius,
                    start,
                    start + fraction.get() * std::f64::consts::TAU,
                );
                let _ = cr.stroke();
            });
        }
        let status_text = gtk::Label::builder()
            .xalign(0.0)
            .hexpand(true)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes(["dl-side-status-text"])
            .build();
        let status_percent = gtk::Label::builder()
            .css_classes(["dl-side-status-percent", "numeric"])
            .build();
        let status_row = gtk::Box::builder().spacing(10).build();
        status_row.append(&status_ring);
        status_row.append(&status_text);
        status_row.append(&status_percent);
        let status = gtk::Button::builder()
            .child(&status_row)
            .css_classes(["flat", "dl-side-status"])
            .build();
        {
            let window = win.downgrade();
            status.connect_clicked(move |_| {
                if let Some(window) = window.upgrade() {
                    window.show_page("files");
                }
            });
        }
        let status_reveal = gtk::Revealer::builder()
            .transition_type(gtk::RevealerTransitionType::SlideUp)
            .transition_duration(180)
            .child(&status)
            .build();
        imp.sidebar_foot.set_orientation(gtk::Orientation::Vertical);
        imp.sidebar_foot.set_spacing(6);
        imp.sidebar_foot.append(&status_reveal);
        imp.sidebar_foot.append(&send);

        let switcher = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["switcher-list"])
            .build();
        switcher.update_property(&[gtk::accessible::Property::Label("Paired devices")]);
        let pair = button(
            ButtonKind::Text,
            "Pair another device",
            Some("desklink-add-symbolic"),
        );
        pair.set_action_name(Some("win.pair-new"));
        pair.set_halign(gtk::Align::Start);
        let content = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(4)
            .width_request(280)
            .build();
        content.append(&switcher);
        content.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        content.append(&pair);
        let popover = gtk::Popover::builder()
            .child(&content)
            .has_arrow(false)
            .css_classes(["device-switcher"])
            .build();
        {
            let popover = popover.downgrade();
            pair.connect_clicked(move |_| {
                if let Some(popover) = popover.upgrade() {
                    popover.popdown();
                }
            });
        }
        {
            let window = win.downgrade();
            let popover = popover.downgrade();
            switcher.connect_row_activated(move |_, row| {
                if let Some(popover) = popover.upgrade() {
                    popover.popdown();
                }
                if let Some(window) = window.upgrade() {
                    window.select_device(&row.widget_name());
                }
            });
        }
        imp.device_card.set_popover(Some(&popover));
        // The 2 px line under the card: the accent, filled to the fraction.
        let transfer = std::rc::Rc::new(std::cell::Cell::new(0.0f64));
        {
            let transfer = transfer.clone();
            imp.sidebar_transfer
                .set_draw_func(move |_, cr, width, height| {
                    let accent = crate::application::token_color("dl_accent");
                    cr.set_source_rgba(
                        f64::from(accent.red()),
                        f64::from(accent.green()),
                        f64::from(accent.blue()),
                        f64::from(accent.alpha()),
                    );
                    cr.rectangle(
                        0.0,
                        0.0,
                        f64::from(width) * transfer.get(),
                        f64::from(height),
                    );
                    let _ = cr.fill();
                });
        }

        Self {
            rows,
            card_key: RefCell::default(),
            rows_key: RefCell::default(),
            switcher_key: RefCell::default(),
            switcher,
            switcher_details: RefCell::default(),
            rail_key: RefCell::default(),
            card_label: RefCell::default(),
            title_before: std::cell::Cell::new(None),
            bars: RefCell::default(),
            card_parts: RefCell::default(),
            last_rail: std::cell::Cell::new(None),
            transfer,
            send,
            status,
            status_reveal,
            status_text,
            status_percent,
            status_ring,
            status_fraction,
        }
    }

    /// The sidebar as a rail (icons, counts and the phone's dot) or as the
    /// full list: every name is hidden in a rail and said in the row's
    /// tooltip instead (a row greyed for a reason keeps its own tooltip).
    pub(super) fn set_rail(&self, win: &DesklinkWindow, rail: bool) {
        let imp = win.imp();
        sync_beside(win);
        // Leaving the rail the names fade in (below), so none shows cut
        // while the column is still growing.
        let leaving = self.last_rail.replace(Some(rail)) == Some(true) && !rail;
        let key = format!(
            "{rail}|{}|{}",
            self.card_key.borrow(),
            self.rows_key.borrow()
        );
        if *self.rail_key.borrow() == key {
            return;
        }
        self.rail_key.replace(key);
        for widget in [
            imp.nav_list.upcast_ref::<gtk::Widget>(),
            imp.footer_list.upcast_ref(),
        ] {
            if rail {
                widget.add_css_class("rail");
            } else {
                widget.remove_css_class("rail");
            }
        }
        // The header: its title and the two buttons that would keep the
        // sidebar wider than the rail (the phone card pairs, the search field
        // below finds).
        if rail {
            if self.title_before.get().is_none() {
                self.title_before
                    .set(Some(imp.sidebar_header.shows_title()));
            }
            imp.sidebar_header.set_show_title(false);
        } else if let Some(before) = self.title_before.take() {
            imp.sidebar_header.set_show_title(before);
        }
        // The group headings: their words go, a hairline divides the groups.
        for heading in super::named_widgets(imp.nav_list.upcast_ref(), "") {
            if heading.has_css_class("dl-side-heading-box") {
                if rail {
                    heading.add_css_class("rail");
                } else {
                    heading.remove_css_class("rail");
                }
                for label in labels_in(&heading) {
                    label.set_visible(!rail);
                }
            }
        }
        for button in super::named_widgets(imp.sidebar_header.upcast_ref(), "rail-hide") {
            button.set_visible(!rail);
        }
        for (_, row, end, glyph) in &self.rows {
            for label in labels_in(row.upcast_ref()) {
                if label.has_css_class("nav-label") || label.has_css_class("nav-key") {
                    label.set_visible(!rail);
                }
            }
            // Icons in one column; the count sits on the icon's corner in a
            // rail and after the name in the full list.
            if let Some(content) = row.child().and_downcast::<gtk::Box>() {
                content.set_halign(if rail {
                    gtk::Align::Center
                } else {
                    gtk::Align::Fill
                });
                content.set_spacing(if rail { 0 } else { 12 });
                place_count(&content, glyph, end, rail);
            }
        }
        // The phone's card and the search: their words go, their glyphs stay;
        // the card's tooltip says who it is.
        for button in [
            imp.sidebar_search.upcast_ref::<gtk::Widget>(),
            self.send.upcast_ref(),
            self.status.upcast_ref(),
        ] {
            for label in labels_in(button) {
                label.set_visible(!rail);
            }
            if rail {
                button.add_css_class("rail");
            } else {
                button.remove_css_class("rail");
            }
        }
        // The card: in a rail only the tile shows, ringed with the battery.
        if let Some((lines, bars, ring)) = self.card_parts.borrow().as_ref() {
            lines.set_visible(!rail);
            bars.set_visible(!rail);
            ring.set_visible(rail);
        }
        if rail {
            imp.device_card.add_css_class("rail");
        } else {
            imp.device_card.remove_css_class("rail");
        }
        // The key caps of the search row go with its words.
        for keys in super::named_widgets(imp.sidebar_search.upcast_ref(), "") {
            if keys.has_css_class("dl-palette-keys") {
                keys.set_visible(!rail);
            }
        }
        let tip = if rail {
            self.card_label.borrow().clone()
        } else {
            "Switch device".to_string()
        };
        imp.device_card.set_tooltip_text(Some(&tip));
        // Names coming back after a rail: from transparent to opaque in
        // 180 ms (`.dl-fade-in` and its transition; instant with animations
        // off), so the widening column never shows a name cut.
        if leaving {
            let mut labels = Vec::new();
            for widget in [
                imp.nav_list.upcast_ref::<gtk::Widget>(),
                imp.footer_list.upcast_ref(),
                imp.device_card.upcast_ref(),
                imp.sidebar_search.upcast_ref(),
                self.send.upcast_ref(),
                self.status.upcast_ref(),
            ] {
                labels.extend(labels_in(widget));
            }
            for label in &labels {
                label.add_css_class("dl-fade-in");
            }
            glib::idle_add_local_once(move || {
                for label in &labels {
                    label.remove_css_class("dl-fade-in");
                }
            });
        }
    }

    /// Selects page `name`'s row, and no row in the other list.
    pub(super) fn select(&self, name: &str) {
        for (page, row, _, _) in &self.rows {
            let Some(list) = row.parent().and_downcast::<gtk::ListBox>() else {
                continue;
            };
            if page == name {
                if list.selected_row().as_ref() != Some(row) {
                    list.select_row(Some(row));
                }
            } else if list.selected_row().as_ref() == Some(row) {
                list.unselect_row(row);
            }
        }
    }

    pub(super) fn update(&self, win: &DesklinkWindow, devices: &[DeviceView], device: &DeviceView) {
        let page = win.imp().page.borrow().clone();
        // Not while the keyboard is in the list: arrowing to a row selects it,
        // and a refresh must not pull the selection back under the user.
        let focus = gtk::prelude::RootExt::focus(win);
        let in_list = self.rows.iter().any(|(_, row, _, _)| {
            row.parent().is_some_and(|list| {
                focus
                    .as_ref()
                    .is_some_and(|focus| *focus == list || focus.is_ancestor(&list))
            })
        });
        if !in_list {
            self.select(&page);
        }
        self.update_card(win, device);
        self.update_send(device);
        // Home's one filled button is this one (canvas); on every other page
        // the page's own is, and this one is tonal.
        let home = page == "home";
        self.send.set_css_classes(if home {
            ButtonKind::Primary.classes()
        } else {
            ButtonKind::Tonal.classes()
        });
        self.send.add_css_class("dl-side-send");
        if win.imp().rail.get() {
            self.send.add_css_class("rail");
        }
        // Files moving to or from this phone now, for the Files row's count.
        // A row with no device id (a debug build's fake transfer) counts for
        // every phone, as on Home's Files card.
        let rows: Vec<_> = win.daemon().map_or_else(Vec::new, |daemon| {
            super::transfers::rows(&daemon)
                .into_iter()
                .filter(|row| super::transfers::row_belongs(row, &device.id))
                .collect()
        });
        self.update_transfer(win, rows.first());
        self.update_status(device, &rows);
        self.update_rows(device, rows.len());
        // The redrawn card and rows keep the rail's look.
        self.set_rail(win, win.imp().rail.get());
        self.update_switcher(devices, device);
        self.update_live_text(win, devices, device);
    }

    /// "Send files" does what Home's does (the `win.send-files` action, which
    /// is also Ctrl+O). With no phone that can take files it is disabled, and
    /// the reason is its tooltip and its description for a screen reader.
    fn update_send(&self, device: &DeviceView) {
        let reason = if !device.trusted {
            Some("Connect a device to send files".to_string())
        } else if !super::can_send_feature(
            device,
            crate::device_links::packet::PACKET_TYPE_SHARE_REQUEST,
        ) {
            Some(format!("{} cannot receive files", device.name))
        } else {
            super::unavailable_reason(device)
        };
        self.send.set_sensitive(reason.is_none());
        match &reason {
            Some(reason) => {
                self.send.set_tooltip_text(Some(reason));
                self.send
                    .update_property(&[gtk::accessible::Property::Description(&format!(
                        "Unavailable. {reason}"
                    ))]);
            }
            None => {
                self.send
                    .set_tooltip_text(Some(&format!("Send files to {} (Ctrl+O)", device.name)));
                self.send
                    .reset_property(gtk::AccessibleProperty::Description);
            }
        }
    }

    /// The round trip in the card and the switcher, in place: nothing is
    /// rebuilt for it, so an open switcher keeps its focus and its clicks.
    fn update_live_text(&self, win: &DesklinkWindow, devices: &[DeviceView], device: &DeviceView) {
        let words = Presentation::of(device);
        win.imp()
            .device_card
            .update_property(&[gtk::accessible::Property::Label(&format!(
                "{}, {}. Switch device",
                device.name,
                words.spoken()
            ))]);
        if let Some(bars) = self.bars.borrow().as_ref() {
            set_bars(bars, device);
        }
        for (id, row, label) in self.switcher_details.borrow().iter() {
            let Some(known) = devices.iter().find(|known| &known.id == id) else {
                continue;
            };
            let words = Presentation::of(known);
            if label.text() != words.short {
                label.set_text(&words.short);
            }
            row.update_property(&[gtk::accessible::Property::Label(&row_label(
                known,
                &words,
                known.id == device.id,
            ))]);
        }
    }

    /// The device card: a tinted tile for the phone's glyph, its name,
    /// under it a status dot and the state in words
    /// ("Connected \u{b7} Wi-Fi"); the battery ends the name's line. In a rail
    /// only the tile shows, ringed with the battery.
    fn update_card(&self, win: &DesklinkWindow, device: &DeviceView) {
        let words = Presentation::of(device);
        let seen = super::last_seen_words(device);
        let key = format!(
            "{}\n{:?}\n{seen:?}\n{}",
            card_key(device),
            words::battery(device),
            look_key()
        );
        if *self.card_key.borrow() == key {
            return;
        }
        self.card_key.replace(key);
        let content = gtk::Box::builder().spacing(8).hexpand(true).build();
        // A 34 px tinted tile for the phone's glyph; away, it is dimmed.
        let glyph = gtk::Box::builder()
            .hexpand(false)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .css_classes(["dl-card-glyph"])
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build();
        if words.status == super::ui_kit::Status::Err {
            glyph.add_css_class("off");
        }
        glyph.append(&{
            let art = super::ui_kit::device_art::device_art(&device.device_type, 24);
            art.set_halign(gtk::Align::Center);
            art.set_valign(gtk::Align::Center);
            art.set_hexpand(true);
            art.set_vexpand(true);
            art
        });
        // The rail's battery ring around the tile.
        let battery = words::battery(device);
        let ring = gtk::DrawingArea::builder()
            .content_width(42)
            .content_height(42)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .can_target(false)
            .visible(false)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build();
        if let Some((percent, _)) = battery {
            ring.set_draw_func(move |_, cr, width, height| {
                let (cx, cy) = (f64::from(width) / 2.0, f64::from(height) / 2.0);
                let radius = cx.min(cy) - 1.5;
                cr.set_line_width(2.5);
                let track = crate::application::token_color("dl_hairline_strong");
                cr.set_source_rgba(
                    f64::from(track.red()),
                    f64::from(track.green()),
                    f64::from(track.blue()),
                    f64::from(track.alpha()),
                );
                cr.arc(cx, cy, radius, 0.0, std::f64::consts::TAU);
                let _ = cr.stroke();
                let mint = crate::application::token_color("dl_success");
                cr.set_source_rgba(
                    f64::from(mint.red()),
                    f64::from(mint.green()),
                    f64::from(mint.blue()),
                    f64::from(mint.alpha()),
                );
                let start = -std::f64::consts::FRAC_PI_2;
                cr.arc(
                    cx,
                    cy,
                    radius,
                    start,
                    start + (percent as f64 / 100.0) * std::f64::consts::TAU,
                );
                let _ = cr.stroke();
            });
        }
        let tile = gtk::Overlay::builder().child(&glyph).build();
        tile.add_overlay(&ring);
        content.append(&tile);
        let lines = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(2)
            .hexpand(true)
            .valign(gtk::Align::Center)
            .build();
        let name_line = gtk::Box::builder().spacing(6).build();
        let name = super::ellipsized(&device.name, &["device-name"]);
        name.set_hexpand(true);
        name.set_tooltip_text(Some(&device.name));
        name_line.append(&name);
        // The battery ends the name line: under the state it made a third
        // line, and beside the state it cut "Connected \u{b7} Wi-Fi".
        // The chevron ends the name line, so the state under it has the
        // card's whole width.
        let chevron = gtk::Image::builder()
            .icon_name("desklink-expand-more-symbolic")
            .pixel_size(14)
            .css_classes(["dl-card-chevron"])
            .valign(gtk::Align::Center)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build();
        if let Some((percent, charging)) = battery {
            let chip = gtk::Box::builder()
                .spacing(2)
                .valign(gtk::Align::Center)
                .css_classes(["dl-batt"])
                .accessible_role(gtk::AccessibleRole::Presentation)
                .build();
            if percent <= 15 && !charging {
                chip.add_css_class("low");
            }
            if charging {
                let bolt = gtk::DrawingArea::builder()
                    .content_width(7)
                    .content_height(10)
                    .valign(gtk::Align::Center)
                    .build();
                bolt.set_draw_func(|area, cr, w, h| {
                    let c = area.color();
                    cr.set_source_rgba(
                        f64::from(c.red()),
                        f64::from(c.green()),
                        f64::from(c.blue()),
                        f64::from(c.alpha()),
                    );
                    let (w, h) = (f64::from(w), f64::from(h));
                    cr.move_to(w * 0.62, 0.0);
                    cr.line_to(0.0, h * 0.58);
                    cr.line_to(w * 0.46, h * 0.58);
                    cr.line_to(w * 0.38, h);
                    cr.line_to(w, h * 0.40);
                    cr.line_to(w * 0.54, h * 0.40);
                    cr.close_path();
                    let _ = cr.fill();
                });
                chip.append(&bolt);
            }
            chip.append(&gtk::Label::new(Some(&format!("{percent}%"))));
            chip.set_tooltip_text(Some(&if charging {
                format!("Battery {percent}%, charging")
            } else {
                format!("Battery {percent}%")
            }));
            name_line.append(&chip);
        }
        name_line.append(&chevron);
        lines.append(&name_line);
        let status = gtk::Box::builder()
            .spacing(6)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build();
        status.append(&status_dot(words.status));
        let word = gtk::Label::builder()
            .label(words::card_status(device))
            .xalign(0.0)
            .hexpand(true)
            .css_classes(["dl-label", "card-status"])
            // The card keeps its width whatever the state says.
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .build();
        if words.status == super::ui_kit::Status::Ok {
            word.add_css_class("ok");
        }
        if let Some(seen) = &seen {
            word.set_tooltip_text(Some(&format!("{}, {seen}", words.word)));
        }
        status.append(&word);
        lines.append(&status);
        content.append(&lines);
        // Link quality, and the round trip in its tooltip (set in place).
        let bars = bars_glyph();
        set_bars(&bars, device);
        // The link bars stay as the card's tooltip carrier but are not drawn.
        self.bars.replace(Some(bars.clone()));
        self.card_parts
            .replace(Some((lines.upcast(), chevron.upcast(), ring.upcast())));
        let card = &win.imp().device_card;
        card.set_child(Some(&content));
        let label = format!("{}, {}. Switch device", device.name, words.spoken());
        card.set_tooltip_text(Some("Switch device"));
        card.update_property(&[gtk::accessible::Property::Label(&label)]);
        self.card_label.replace(label);
    }

    /// The mini-status: what moves to or from this phone, and the Bucket's
    /// sync; hidden (the revealer closes) when nothing does.
    fn update_status(
        &self,
        device: &DeviceView,
        rows: &[crate::device_links::webrtc::transfer_board::TransferRow],
    ) {
        let sync = device
            .trusted
            .then(|| crate::bucket_progress::summary(&device.id))
            .flatten();
        let (mut done, mut total) = (0u64, 0u64);
        for row in rows.iter().filter(|row| !row.preparing) {
            done += row.done;
            total += row.total;
        }
        if let Some(sync) = &sync {
            done += sync.done;
            total += sync.total;
        }
        let moving = words::Moving {
            sending: rows.iter().filter(|row| !row.incoming).count(),
            receiving: rows.iter().filter(|row| row.incoming).count(),
            syncing: sync.as_ref().map_or(0, |sync| sync.files),
            paused: rows.iter().all(|row| row.paused)
                && sync.as_ref().is_none_or(|sync| sync.paused),
            fraction: (total > 0).then_some(done as f64 / total as f64),
        };
        let shown = words::mini_status(&moving, &device.name);
        if let Some((text, percent)) = &shown {
            self.status_text.set_text(text);
            self.status_percent
                .set_text(&percent.map_or(String::new(), |p| format!("{p}%")));
            self.status_percent.set_visible(percent.is_some());
            self.status_fraction
                .set(moving.fraction.map_or(0.25, |f| f.clamp(0.02, 1.0)));
            self.status_ring.queue_draw();
            let spoken = match percent {
                Some(p) => format!("{text}, {p}%. Open Files"),
                None => format!("{text}. Open Files"),
            };
            self.status
                .update_property(&[gtk::accessible::Property::Label(&spoken)]);
            self.status.set_tooltip_text(Some(&spoken));
        }
        self.status_reveal.set_reveal_child(shown.is_some());
    }

    /// The 2 px line under the card: lit while a file moves to or from the
    /// phone, filled to its progress (it pulses while that is unknown).
    fn update_transfer(
        &self,
        win: &DesklinkWindow,
        row: Option<&crate::device_links::webrtc::transfer_board::TransferRow>,
    ) {
        let line = &win.imp().sidebar_transfer;
        line.set_opacity(if row.is_some() { 1.0 } else { 0.0 });
        if let Some(row) = row {
            // Unknown progress (a file still being prepared) shows a sliver.
            self.transfer
                .set(super::transfers::fraction(row).unwrap_or(0.05));
            line.queue_draw();
        }
    }

    /// The counts at the end of the page rows.
    fn update_rows(&self, device: &DeviceView, moving: usize) {
        let sessions = crate::terminal_previews::sessions();
        let shared = sessions.iter().any(|info| {
            !crate::device_links::webrtc::terminal_bridge::attached_devices(&info.id).is_empty()
        });
        let shown = crate::device_links::config::app_settings().shows_notifications(&device.id);
        // No badge for a stale list (the link is down).
        let unread = if shown && device.feature_transport_ready {
            device.notifications.len()
        } else {
            0
        };
        // The phone asked for a Bucket that is not on yet.
        let bucket_asked = device.trusted && super::bucket::asked(&device.id);
        // What is still off (a permission, an access): the Settings row says
        // what, in the tooltip and to a screen reader, not just that something is.
        let needs = if device.trusted {
            super::requirements::missing(&super::requirements::Facts::now(Some(device)))
        } else {
            Vec::new()
        };
        let key = format!(
            "{}\n{shared}\n{unread}\n{}\n{bucket_asked}\n{moving}\n{}\n{}",
            sessions.len(),
            device.trusted,
            device.name,
            super::requirements::key(&needs)
        );
        if *self.rows_key.borrow() == key {
            return;
        }
        self.rows_key.replace(key);
        for (name, row, end, _) in &self.rows {
            // The count it showed, so only one that changed gives a beat.
            let before = end
                .first_child()
                .and_downcast::<gtk::Label>()
                .filter(|label| label.has_css_class("count-badge"))
                .map(|label| label.label());
            while let Some(child) = end.first_child() {
                end.remove(&child);
            }
            // A device still pairing has only its overview.
            let open = device.trusted || name == "home" || name == STAR_ROW;
            row.set_sensitive(open);
            let title = PAGES
                .iter()
                .find(|(page, _, _)| page == name)
                .map_or(STAR, |(_, title, _)| *title);
            // Greyed, never silent: the pointer and a screen reader hear why.
            let why = (!open).then(|| format!("Opens once {} is paired", device.name));
            let accel = match name.as_str() {
                "settings" => Some("Ctrl+,"),
                page => super::PAGE_ACCELS
                    .iter()
                    .find(|(known, _)| *known == page)
                    .map(|(_, accel)| *accel),
            };
            row.set_tooltip_text(Some(&why.clone().unwrap_or_else(|| {
                if name == STAR_ROW {
                    format!("{STAR}: see the code, star it or help build it")
                } else {
                    words::row_tip(title, accel)
                }
            })));
            let badge = match name.as_str() {
                "terminals" if !sessions.is_empty() => Some(words::Badge::Count(sessions.len())),
                "files" if moving > 0 => Some(words::Badge::Count(moving)),
                "files" if bucket_asked => Some(words::Badge::Dot),
                "notifications" if unread > 0 => Some(words::Badge::Count(unread)),
                "settings" if !needs.is_empty() => Some(words::Badge::Dot),
                _ => None,
            };
            // The dot's words: the first thing missing, and how many more.
            let missing = (name == "settings" && !needs.is_empty()).then(|| {
                let more = needs.len() - 1;
                match more {
                    0 => needs[0].title.clone(),
                    n => format!("{} (and {n} more)", needs[0].title),
                }
            });
            if let Some(missing) = &missing {
                row.set_tooltip_text(Some(&format!("{missing}. Open Settings to fix it")));
            }
            if name == "terminals" && shared && !sessions.is_empty() {
                end.append(&presence_dot("A device is attached"));
            }
            match badge {
                Some(words::Badge::Count(n)) => {
                    let count = super::text(&words::badge_text(n), &["count-badge"]);
                    count.set_xalign(0.5);
                    if before.is_some_and(|before| before != count.label()) {
                        count.add_css_class("dl-beat");
                    }
                    end.append(&count);
                }
                Some(words::Badge::Dot) => {
                    end.append(
                        &gtk::Box::builder()
                            .css_classes(["dl-quiet-dot"])
                            .accessible_role(gtk::AccessibleRole::Presentation)
                            .build(),
                    );
                }
                // Canvas: a mono key hint at the row's end, hidden on the open
                // page (CSS) and in a rail.
                None => {
                    if let Some(accel) = accel.filter(|_| open) {
                        let key = words::shortcut_label(accel).replace('+', " ");
                        let key = super::text(&key, &["nav-key", "dl-mono"]);
                        key.set_accessible_role(gtk::AccessibleRole::Presentation);
                        end.append(&key);
                    }
                }
            }
            let mut label = words::row_name(title, name, badge);
            if name == "terminals" && shared && !sessions.is_empty() {
                label.push_str(", a device is attached");
            }
            if name == "files" && moving > 0 && bucket_asked {
                label.push_str(", a question is waiting");
            }
            if let Some(missing) = &missing {
                label.push_str(&format!(", {missing}"));
            }
            if let Some(why) = &why {
                label.push_str(&format!(", {why}"));
            }
            row.update_property(&[gtk::accessible::Property::Label(&label)]);
        }
    }

    /// The switcher's rows: each paired phone, its status pill and detail.
    fn update_switcher(&self, devices: &[DeviceView], selected: &DeviceView) {
        let key = switcher_key(devices, selected);
        if *self.switcher_key.borrow() == key {
            return;
        }
        self.switcher_key.replace(key);
        self.switcher.remove_all();
        let mut details = Vec::new();
        for device in devices {
            let words = Presentation::of(device);
            let content = gtk::Box::builder()
                .spacing(12)
                .margin_top(6)
                .margin_bottom(6)
                .margin_start(6)
                .margin_end(6)
                .build();
            let current = device.id == selected.id;
            let tone = if current { Tone::Accent } else { Tone::Neutral };
            // The device's own art (phone, tablet, laptop, desktop or TV) in
            // a tinted tile, the current one in the accent's.
            let tile = gtk::CenterBox::builder()
                .halign(gtk::Align::Center)
                .valign(gtk::Align::Center)
                .css_classes(["dl-switcher-art"])
                .center_widget(&super::ui_kit::device_art::device_art(
                    &device.device_type,
                    32,
                ))
                .build();
            if tone == Tone::Accent {
                tile.add_css_class("current");
            }
            content.append(&tile);
            let lines = gtk::Box::builder()
                .orientation(gtk::Orientation::Vertical)
                .spacing(4)
                .hexpand(true)
                .valign(gtk::Align::Center)
                .build();
            let name = super::ellipsized(&device.name, &["heading"]);
            name.set_max_width_chars(28);
            lines.append(&name);
            let status = gtk::Box::builder().spacing(8).build();
            status.append(&status_pill(words.status, words.word));
            let detail = super::ellipsized(&words.short, &["dl-caption"]);
            status.append(&detail);
            lines.append(&status);
            content.append(&lines);
            if current {
                content.append(
                    &gtk::Image::builder()
                        .icon_name("desklink-check-symbolic")
                        .pixel_size(20)
                        .css_classes(["accent"])
                        .accessible_role(gtk::AccessibleRole::Presentation)
                        .build(),
                );
            }
            let row = gtk::ListBoxRow::builder().child(&content).build();
            if device.trusted {
                content.append(&row_menu(&row, device, &self.switcher));
            }
            row.set_widget_name(&device.id);
            if current {
                row.add_css_class("current");
            }
            row.update_property(&[gtk::accessible::Property::Label(&row_label(
                device, &words, current,
            ))]);
            self.switcher.append(&row);
            details.push((device.id.clone(), row, detail));
        }
        self.switcher_details.replace(details);
    }
}

/// A switcher row's "⋮" menu: "Remove…" (asks once, then unpairs or forgets
/// it). Also opened by a right click or a long press on the row, and by the
/// Menu key or Shift+F10 while the row has the focus.
fn row_menu(row: &gtk::ListBoxRow, device: &DeviceView, list: &gtk::ListBox) -> gtk::MenuButton {
    let label = format!("More for {}", device.name);
    let more = gtk::MenuButton::builder()
        .icon_name("desklink-more-vert-symbolic")
        .tooltip_text(&label)
        .valign(gtk::Align::Center)
        .css_classes(["flat", "dl-icon-btn"])
        .build();
    more.update_property(&[gtk::accessible::Property::Label(&label)]);
    let popover = gtk::Popover::new();
    let remove = gtk::Button::builder()
        .label(format!("Remove {}\u{2026}", device.name))
        .css_classes(["flat", "dl-menu-item", "error"])
        .build();
    popover.set_child(Some(&remove));
    more.set_popover(Some(&popover));
    {
        let (device, list, popover) = (device.clone(), list.downgrade(), popover.clone());
        remove.connect_clicked(move |button| {
            popover.popdown();
            let Some(window) = button.root().and_downcast::<DesklinkWindow>() else {
                return;
            };
            // The switcher's own popover closes too: the question is the window's.
            if let Some(outer) = list
                .upgrade()
                .and_then(|list| list.ancestor(gtk::Popover::static_type()))
                .and_downcast::<gtk::Popover>()
            {
                outer.popdown();
            }
            match window.daemon() {
                Some(daemon) => super::prefs::ask_remove(&window, &daemon, &device),
                None => window.show_feature_toast("DeskLink is not ready yet. Try again"),
            }
        });
    }
    let open = {
        let more = more.downgrade();
        move || {
            if let Some(more) = more.upgrade() {
                more.popup();
            }
        }
    };
    let click = gtk::GestureClick::builder().button(3).build();
    {
        let open = open.clone();
        click.connect_pressed(move |gesture, _, _, _| {
            gesture.set_state(gtk::EventSequenceState::Claimed);
            open();
        });
    }
    row.add_controller(click);
    let long = gtk::GestureLongPress::new();
    {
        let open = open.clone();
        long.connect_pressed(move |gesture, _, _| {
            gesture.set_state(gtk::EventSequenceState::Claimed);
            open();
        });
    }
    row.add_controller(long);
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(move |_, key, _, state| {
        let menu_key = key == gtk::gdk::Key::Menu
            || (key == gtk::gdk::Key::F10 && state.contains(gtk::gdk::ModifierType::SHIFT_MASK));
        if menu_key {
            open();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    row.add_controller(keys);
    more
}

/// "Drop to send to Pixel 9": files dragged anywhere over the window are
/// sent to the selected phone once it is connected. A target below (the Files
/// page, the Bucket card) takes its own drops first.
pub(super) fn install_window_drop(win: &DesklinkWindow) {
    let imp = win.imp();
    let target = |window: &glib::WeakRef<DesklinkWindow>| {
        let window = window.upgrade()?;
        let daemon = window.daemon()?;
        let id = window.selected_id()?;
        let device = window
            .known_devices(&daemon)
            .into_iter()
            .find(|known| known.id == id && known.trusted && known.feature_transport_ready)?;
        Some((window, daemon, device))
    };
    // The phone's card takes a drop too: an accent ring while files are over
    // it, and they go to that phone (it is the selected one).
    let card_weak = win.downgrade();
    super::accept_dropped_files_hover(
        &imp.device_card.get(),
        move || target(&card_weak).map(|(_, daemon, device)| (daemon, device.id)),
        {
            let card = imp.device_card.get().downgrade();
            move |over| {
                if let Some(card) = card.upgrade() {
                    if over {
                        card.add_css_class("drop-target");
                    } else {
                        card.remove_css_class("drop-target");
                    }
                }
            }
        },
    );
    let weak = win.downgrade();
    let hover_weak = win.downgrade();
    super::accept_dropped_files_hover(
        &imp.split_view.get(),
        move || target(&weak).map(|(_, daemon, device)| (daemon, device.id)),
        move |over| {
            let Some(window) = hover_weak.upgrade() else {
                return;
            };
            let imp = window.imp();
            if over {
                let name = window
                    .selected_id()
                    .and_then(|id| {
                        let daemon = window.daemon()?;
                        window
                            .known_devices(&daemon)
                            .into_iter()
                            .find(|device| device.id == id)
                            .map(|device| device.name)
                    })
                    .unwrap_or_default();
                imp.drop_hint.set_label(&drop_words(&name));
                imp.split_view.add_css_class("drop-over");
            } else {
                imp.split_view.remove_css_class("drop-over");
            }
            imp.drop_hint.set_visible(over);
        },
    );
}

/// The words over a window files are dragged across.
pub(super) fn drop_words(name: &str) -> String {
    if name.is_empty() {
        "Drop to send".to_string()
    } else {
        format!("Drop to send to {name}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_links::device::DeviceStatus;
    use crate::device_links::device_info::DeviceInfo;

    fn phone() -> DeviceView {
        let info = DeviceInfo::local("p".into(), "Pixel 9".into());
        let mut device = DeviceView::from_info(&info, "10.0.0.2".into(), true);
        device.status = DeviceStatus::Paired;
        device.feature_transport_ready = true;
        device.connection_path = Some("lan".into());
        device.rtt_ms = Some(9);
        device
    }

    /// The card never grows for "Checking connection…": its card word is no
    /// wider than "Connected", measured as drawn (the sidebar jumped by ten
    /// pixels before).
    #[test]
    fn the_card_word_for_checking_is_not_wider_than_connected() {
        use crate::device_links::device::DeviceStatus;
        crate::test_display::run(|| {
            let width = |text: &str| {
                gtk::Label::new(Some(text))
                    .create_pango_layout(Some(text))
                    .pixel_size()
                    .0
            };
            let mut phone = phone();
            phone.status = DeviceStatus::Paired;
            phone.feature_transport_ready = true;
            let connected = Presentation::of(&phone);
            phone.quiet = true;
            let checking = Presentation::of(&phone);
            assert_eq!(connected.card, "Connected");
            assert_ne!(checking.word, connected.word);
            assert!(
                width(checking.card) <= width(connected.card),
                "{} px against {} px",
                width(checking.card),
                width(connected.card)
            );
        });
    }

    /// A heartbeat changes the round trip every few seconds: the card and
    /// the switcher are not rebuilt for it (a rebuild drops a click and the
    /// focus), but they are for a change of words.
    #[test]
    fn the_card_and_the_switcher_are_not_redrawn_for_the_round_trip() {
        let mut device = phone();
        let (card, switcher) = (
            card_key(&device),
            switcher_key(std::slice::from_ref(&device), &device),
        );
        device.rtt_ms = Some(87);
        assert_eq!(card_key(&device), card);
        assert_eq!(
            switcher_key(std::slice::from_ref(&device), &device),
            switcher
        );
        device.rtt_ms = None;
        assert_eq!(card_key(&device), card);

        device.feature_transport_ready = false;
        assert_ne!(card_key(&device), card, "Connecting is news");
        device.feature_transport_ready = true;
        device.name = "Pixel 10".into();
        assert_ne!(card_key(&device), card);
        assert_ne!(
            switcher_key(std::slice::from_ref(&device), &device),
            switcher
        );
    }

    /// The round trip is in the words a screen reader gets, and in the label
    /// that is set in place.
    #[test]
    fn the_round_trip_is_in_the_live_words() {
        let mut device = phone();
        assert_eq!(Presentation::of(&device).short, "Wi-Fi · 9 ms");
        device.rtt_ms = Some(41);
        assert_eq!(
            row_label(&device, &Presentation::of(&device), true),
            "Pixel 9, Connected over Wi-Fi · 41 ms, selected"
        );
    }

    /// The card's status line: state by wording, the route when connected,
    /// "last seen" when away, nothing invented otherwise.
    #[test]
    fn the_card_status_line_follows_the_state() {
        let mut device = phone();
        assert_eq!(words::card_status(&device), "Connected \u{b7} Wi-Fi");
        device.rtt_ms = None;
        assert_eq!(words::card_status(&device), "Connected \u{b7} Wi-Fi");
        device.feature_transport_ready = false;
        assert_eq!(words::card_status(&device), "Connecting\u{2026}");
        device.status = DeviceStatus::Unreachable;
        assert_eq!(words::card_status(&device), "Can't reach");
    }

    /// The battery chip is for a live phone that reported; a stale value
    /// (link down) or no report shows nothing.
    #[test]
    fn the_battery_chip_needs_a_live_report() {
        use crate::device_links::device::BatteryStatus;
        let mut device = phone();
        assert_eq!(words::battery(&device), None, "never reported");
        device.battery_status = Some(BatteryStatus {
            current_charge: 87,
            is_charging: true,
            battery_quantity: None,
            threshold_event: None,
            charge_time_remaining: None,
        });
        assert_eq!(words::battery(&device), Some((87, true)));
        device.feature_transport_ready = false;
        assert_eq!(words::battery(&device), None, "stale while away");
    }

    /// Badge text and a screen reader's names for the rows.
    #[test]
    fn badges_say_their_count_to_a_screen_reader() {
        use words::Badge::{Count, Dot};
        assert_eq!(words::badge_text(7), "7");
        assert_eq!(words::badge_text(100), "99+");
        assert_eq!(
            words::row_name("Notifications", "notifications", Some(Count(25))),
            "Notifications, 25 unread"
        );
        assert_eq!(
            words::row_name("Terminals", "terminals", Some(Count(2))),
            "Terminals, 2 open"
        );
        assert_eq!(
            words::row_name("Files", "files", Some(Dot)),
            "Files, a question is waiting"
        );
        assert_eq!(words::row_name("Home", "home", None), "Home");
        assert_eq!(
            words::row_tip("Files", Some("<control>2")),
            "Files (Ctrl+2)"
        );
    }

    /// The three layouts by width, and large text reaching the rail later
    /// in pixels (the breakpoints are in sp). The constants are the ones in
    /// `window.ui`.
    #[test]
    fn the_layout_follows_width_and_text_size() {
        use words::{layout, Layout};
        assert_eq!(layout(1280.0, 1.0), Layout::Full);
        assert_eq!(layout(1000.0, 1.0), Layout::Rail);
        assert_eq!(layout(900.0, 1.0), Layout::Rail);
        assert_eq!(layout(860.0, 1.0), Layout::Collapsed);
        // 1280 px is 985 sp at 1.3 (a rail) and 853 sp at 1.5 (folded away).
        assert_eq!(layout(1280.0, 1.3), Layout::Rail, "large text: rail sooner");
        assert_eq!(layout(1280.0, 1.5), Layout::Collapsed);
        assert_eq!(layout(1280.0, 2.0), Layout::Collapsed);
        let ui = include_str!("../window.ui");
        assert!(ui.contains(&format!("max-width: {}sp", words::RAIL_AT_SP)));
        assert!(ui.contains(&format!("max-width: {}sp", words::COLLAPSE_AT_SP)));
    }

    /// The mini-status words: what moves, and who is waited for.
    #[test]
    fn the_mini_status_says_what_moves() {
        use words::{mini_status, Moving};
        let m = Moving::default();
        assert_eq!(mini_status(&m, "Pixel 9"), None, "nothing moves");
        let m = Moving {
            sending: 2,
            fraction: Some(0.426),
            ..m
        };
        assert_eq!(
            mini_status(&m, "Pixel 9"),
            Some(("Sending 2 files".into(), Some(42)))
        );
        let m = Moving {
            sending: 1,
            ..Moving::default()
        };
        assert_eq!(
            mini_status(&m, "Pixel 9"),
            Some(("Sending 1 file".into(), None))
        );
        let m = Moving {
            receiving: 3,
            ..Moving::default()
        };
        assert_eq!(mini_status(&m, "P").unwrap().0, "Receiving 3 files");
        let m = Moving {
            syncing: 12,
            ..Moving::default()
        };
        assert_eq!(mini_status(&m, "P").unwrap().0, "Syncing 12 files");
        let m = Moving {
            sending: 1,
            syncing: 2,
            ..Moving::default()
        };
        assert_eq!(mini_status(&m, "P").unwrap().0, "Moving 3 files");
        let m = Moving {
            sending: 1,
            paused: true,
            fraction: Some(0.5),
            ..Moving::default()
        };
        assert_eq!(
            mini_status(&m, "Pixel 9"),
            Some(("Waiting for Pixel 9".into(), None))
        );
    }

    /// The mini-status is closed with nothing moving and opens, with its
    /// words and a name for a screen reader, while a file does; Settings and
    /// the pages carry their shortcut in the tooltip.
    #[test]
    fn the_mini_status_opens_while_a_file_moves() {
        use crate::device_links::webrtc::transfer_board::TransferRow;
        crate::test_display::run(|| {
            let (window, _commands, id) = window_with("paired");
            let sidebar = window.imp().sidebar.borrow();
            let sidebar = sidebar.as_ref().expect("the sidebar");
            assert!(!sidebar.status_reveal.reveals_child());
            let row = TransferRow {
                id: "t1".into(),
                device_id: id,
                name: "a.pdf".into(),
                incoming: false,
                done: 50,
                total: 100,
                preparing: false,
                paused: false,
            };
            sidebar.update_status(&phone(), std::slice::from_ref(&row));
            assert!(sidebar.status_reveal.reveals_child());
            assert_eq!(sidebar.status_text.text(), "Sending 1 file");
            assert_eq!(sidebar.status_percent.text(), "50%");
            sidebar.update_status(&phone(), &[]);
            assert!(!sidebar.status_reveal.reveals_child());
            let (last, star, _, _) = sidebar.rows.last().unwrap();
            assert_eq!(last, STAR_ROW, "under Settings, last");
            assert!(star.is_sensitive());
            assert!(star.tooltip_text().unwrap().contains(STAR));
            for (page, row, _, _) in &sidebar.rows {
                let tip = row.tooltip_text().expect("every row has a tooltip");
                assert!(
                    tip.starts_with(match page.as_str() {
                        "home" => "Home (Ctrl+1)",
                        // Settings says what is missing when something is (0915701).
                        _ => "",
                    }),
                    "{page}: {tip}"
                );
            }
            window.close();
        });
    }

    /// Keyboard: Tab goes card, search, pages, Send files, Settings (the
    /// tree order is the focus order), and the arrow keys move the focus from
    /// row to row (Enter then opens it through `row-activated`).
    #[test]
    fn the_arrow_keys_move_between_rows_in_a_logical_focus_order() {
        crate::test_display::run(|| {
            let (window, _commands, _id) = window_with("paired");
            let imp = window.imp();
            let order = |widget: &gtk::Widget| {
                let mut at = 0;
                let mut node = widget.parent().and_then(|p| p.first_child());
                // the index among its parent's children, climbing to the shared column
                while let Some(n) = node {
                    if n == *widget {
                        break;
                    }
                    at += 1;
                    node = n.next_sibling();
                }
                at
            };
            let column = imp.device_card.parent().expect("the column");
            let index_in_column = |widget: &gtk::Widget| {
                let mut w = widget.clone();
                while w.parent().as_ref() != Some(&column) {
                    w = w.parent().expect("inside the column");
                }
                order(&w)
            };
            let spots = [
                index_in_column(imp.device_card.upcast_ref()),
                index_in_column(imp.sidebar_search.upcast_ref()),
                index_in_column(imp.nav_list.upcast_ref()),
                index_in_column(imp.sidebar_foot.upcast_ref()),
                index_in_column(imp.footer_list.upcast_ref()),
            ];
            assert!(spots.windows(2).all(|w| w[0] < w[1]), "{spots:?}");
            let first = imp.nav_list.row_at_index(0).expect("Home");
            first.grab_focus();
            imp.nav_list.emit_by_name::<()>(
                "move-cursor",
                &[&gtk::MovementStep::DisplayLines, &1i32, &false, &false],
            );
            let focus = gtk::prelude::RootExt::focus(&window).expect("a focus");
            assert_eq!(focus.widget_name(), "files", "Down goes to the next page");
            window.close();
        });
    }

    /// A window with `state`'s fake phone selected, drawn, and the commands
    /// it sends.
    fn window_with(
        state: &str,
    ) -> (
        DesklinkWindow,
        std::sync::mpsc::Receiver<crate::device_links::daemon::DaemonCommand>,
        String,
    ) {
        let resources = crate::load_resources().expect("the bundled resources");
        gtk::gio::resources_register(&resources);
        let app = adw::Application::builder()
            .application_id("derx06.desklink.com.test")
            .build();
        let window = DesklinkWindow::new(&app);
        let (daemon, commands) = crate::device_links::daemon::DaemonHandle::detached();
        window.set_daemon(daemon);
        let phone = super::super::debug_fake_device(state, "Pixel 9");
        let id = phone.id.clone();
        window.imp().fake_devices.borrow_mut().push(phone);
        window.select_device(&id);
        window.present();
        for _ in 0..40 {
            while glib::MainContext::default().iteration(false) {}
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        window.refresh_devices();
        (window, commands, id)
    }

    /// The shell: the pages with no group headings, and the primary
    /// "Send files" above Settings, which does what Home's does (the
    /// `win.send-files` action) and is off, with the reason as its tooltip and
    /// its description, while no phone can take files.
    #[test]
    fn the_sidebar_has_headings_and_a_send_files_button_that_says_why_it_is_off() {
        crate::test_display::run(|| {
            let (window, _commands, _id) = window_with("paired");
            let heads = super::super::named_widgets(window.imp().nav_list.upcast_ref(), "")
                .into_iter()
                .filter(|w| w.has_css_class("dl-side-heading"))
                .count();
            assert_eq!(heads, 0, "the canvas has no DEVICE or TOOLS headings");
            let sidebar = window.imp().sidebar.borrow();
            let sidebar = sidebar.as_ref().expect("the sidebar");
            assert_eq!(
                sidebar.send.action_name().as_deref(),
                Some("win.send-files")
            );
            assert!(sidebar.send.is_sensitive(), "a reachable phone takes files");
            assert!(sidebar
                .send
                .tooltip_text()
                .is_some_and(|t| t.contains("Ctrl+O")));
            window.close();
        });
    }

    /// With the phone offline "Send files" is off and says why.
    #[test]
    fn the_sidebar_send_files_is_off_with_its_reason_when_the_phone_is_offline() {
        crate::test_display::run(|| {
            let (window, _commands, _id) = window_with("unreachable");
            let sidebar = window.imp().sidebar.borrow();
            let sidebar = sidebar.as_ref().expect("the sidebar");
            assert!(!sidebar.send.is_sensitive(), "no phone to send to");
            let why = sidebar.send.tooltip_text().expect("the reason");
            assert!(why.contains("offline"), "{why}");
            window.close();
        });
    }

    /// Collapsed (<= 860sp) the page panel goes edge to edge (`dl-collapsed`
    /// drops its margin and radius) and the sidebar's own header is back (it
    /// carries the main menu); wide, the phone card is the sidebar's top.
    #[test]
    fn the_panel_goes_edge_to_edge_when_the_sidebar_collapses() {
        crate::test_display::run(|| {
            let (window, _commands, _id) = window_with("paired");
            window.set_default_size(1280, 700);
            window.present();
            for _ in 0..60 {
                while glib::MainContext::default().iteration(false) {}
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert!(!window.has_css_class("dl-collapsed"));
            assert!(
                !window.imp().sidebar_header.is_visible(),
                "the card is the top"
            );
            window.set_default_size(700, 700);
            window.present();
            for _ in 0..60 {
                while glib::MainContext::default().iteration(false) {}
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert!(window.has_css_class("dl-collapsed"));
            assert!(
                window.imp().sidebar_header.is_visible(),
                "the menu lives there"
            );
            window.close();
        });
    }

    /// Letting the window go narrow after a page is shown must give the
    /// header its way back to the pages (it was only set on a page change, so a
    /// resize left a small window with no back button and no way to the list).
    #[test]
    fn a_window_made_small_gets_its_way_back_to_the_pages() {
        crate::test_display::run(|| {
            let (window, _commands, _id) = window_with("paired");
            let settle = || {
                for _ in 0..60 {
                    while glib::MainContext::default().iteration(false) {}
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
            };
            window.set_default_size(1280, 700);
            window.present();
            settle();
            assert!(window.show_page("files"));
            assert!(
                !window.imp().content_pages.is_visible(),
                "wide: the list is beside it"
            );
            window.set_default_size(700, 700);
            window.present();
            settle();
            assert!(window.imp().split_view.is_collapsed());
            assert!(
                window.imp().content_pages.is_visible(),
                "small: a way to the pages"
            );
            assert!(window.imp().content_menu.is_visible());
            assert!(window.step_out(), "Escape / Alt+Left leave the page");
            assert!(!window.imp().split_view.shows_content(), "to the list");
            assert!(!window.step_out(), "nothing further out");
            assert!(window.show_page("files"));
            window.imp().content_pages.emit_clicked();
            assert!(
                !window.imp().split_view.shows_content(),
                "the button opens the list"
            );
            assert!(window.imp().sidebar_menu.is_visible());
            window.set_default_size(1280, 700);
            window.present();
            settle();
            assert!(
                !window.imp().content_pages.is_visible(),
                "wide again: no toggle"
            );
            window.close();
        });
    }

    /// The breakpoints: a rail from 860 to 1000sp (only the last matching one
    /// applies), collapsed under 860sp, narrow
    /// under 480sp; Show pages only while collapsed.
    #[test]
    fn the_layout_breakpoints_hold_at_their_widths() {
        crate::test_display::run(|| {
            let (window, _commands, _id) = window_with("paired");
            let settle = || {
                for _ in 0..60 {
                    while glib::MainContext::default().iteration(false) {}
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
            };
            for (width, rail, collapsed, narrow) in [
                (1200, false, false, false),
                (940, true, false, false),
                (700, false, true, false),
                (400, false, true, true),
                (1200, false, false, false),
            ] {
                window.set_default_size(width, 700);
                window.present();
                settle();
                let imp = window.imp();
                assert_eq!(imp.rail.get(), rail, "rail at {width}");
                assert_eq!(
                    imp.split_view.is_collapsed(),
                    collapsed,
                    "collapsed at {width}"
                );
                assert_eq!(imp.narrow.get(), narrow, "narrow at {width}");
                assert_eq!(
                    imp.content_pages.is_visible(),
                    collapsed,
                    "toggle at {width}"
                );
            }
            window.close();
        });
    }

    /// The transfer line under the card: always allocated (the page list
    /// never moves), lit and filled while a file moves, dark again after.
    #[test]
    fn the_transfer_line_is_lit_while_a_file_moves() {
        use crate::device_links::webrtc::transfer_board::TransferRow;
        crate::test_display::run(|| {
            let (window, _commands, id) = window_with("paired");
            let line = window.imp().sidebar_transfer.get();
            assert!(line.is_visible(), "allocated either way");
            assert_eq!(line.opacity(), 0.0, "dark with nothing moving");
            let row = TransferRow {
                id: "t1".into(),
                device_id: id,
                name: "a.pdf".into(),
                incoming: false,
                done: 50,
                total: 100,
                preparing: false,
                paused: false,
            };
            let sidebar = window.imp().sidebar.borrow();
            let sidebar = sidebar.as_ref().expect("the sidebar");
            sidebar.update_transfer(&window, Some(&row));
            assert_eq!(line.opacity(), 1.0);
            assert!((sidebar.transfer.get() - 0.5).abs() < 1e-9);
            sidebar.update_transfer(&window, None);
            assert_eq!(line.opacity(), 0.0);
            window.close();
        });
    }

    /// Dragging files over the phone's card rings it (only while a phone can
    /// take them), and dropping sends them to the selected phone: one
    /// `SendFile` per file, none for a folder, nothing for a phone that is
    /// away.
    #[test]
    fn files_dropped_on_the_card_go_to_that_phone_and_the_ring_follows_the_drag() {
        use crate::device_links::daemon::DaemonCommand;
        use gtk::gio::prelude::*;
        crate::test_display::run(|| {
            let drop_target = |window: &DesklinkWindow| {
                window
                    .imp()
                    .device_card
                    .observe_controllers()
                    .into_iter()
                    .filter_map(|c| c.ok())
                    .find_map(|c| c.downcast::<gtk::DropTarget>().ok())
                    .expect("the card takes drops")
            };
            let dir =
                std::env::temp_dir().join(format!("desklink-card-drop-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let file = dir.join("a.txt");
            std::fs::write(&file, "x").unwrap();
            let folder = dir.join("sub");
            std::fs::create_dir_all(&folder).unwrap();
            let list = |paths: &[&std::path::Path]| {
                let files: Vec<gtk::gio::File> =
                    paths.iter().map(gtk::gio::File::for_path).collect();
                glib::value::BoxedValue(gtk::gdk::FileList::from_array(&files).to_value())
            };
            let enter = |target: &gtk::DropTarget| {
                target.emit_by_name::<gtk::gdk::DragAction>("enter", &[&1.0f64, &1.0f64])
            };

            let (window, commands, id) = window_with("paired");
            let target = drop_target(&window);
            let card = window.imp().device_card.get();
            enter(&target);
            assert!(card.has_css_class("drop-target"), "the ring while over it");
            target.emit_by_name::<()>("leave", &[]);
            assert!(!card.has_css_class("drop-target"), "gone when it leaves");
            let value = list(&[&file, &folder]);
            assert!(target.emit_by_name::<bool>("drop", &[&value, &1.0f64, &1.0f64]));
            let sent: Vec<_> = commands
                .try_iter()
                .filter(|c| matches!(c, DaemonCommand::SendFile(..)))
                .collect();
            assert_eq!(sent.len(), 1, "the file, not the folder: {sent:?}");
            assert!(
                matches!(&sent[0], DaemonCommand::SendFile(to, path) if *to == id && *path == file),
                "{sent:?}"
            );
            window.close();

            let (window, commands, _) = window_with("unreachable");
            let target = drop_target(&window);
            enter(&target);
            assert!(
                !window.imp().device_card.has_css_class("drop-target"),
                "no ring for a device that cannot take files"
            );
            let value = list(&[&file]);
            // Said (a toast) and handled: it does not fall through to the
            // window's own drop target, which would say it twice.
            assert!(target.emit_by_name::<bool>("drop", &[&value, &1.0f64, &1.0f64]));
            assert_eq!(
                commands
                    .try_iter()
                    .filter(|c| matches!(c, DaemonCommand::SendFile(..)))
                    .count(),
                0,
                "nothing sent"
            );
            window.close();
            let _ = std::fs::remove_dir_all(&dir);
        });
    }
}
