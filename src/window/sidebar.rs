//! The sidebar: the selected device's card, which opens the device
//! switcher, the page list with its counts, and the footer.

use std::cell::RefCell;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::glib;

use super::ui_kit::{button, icon_square, status_dot, status_pill, ButtonKind, Tone};
use super::{device_type_icon, DesklinkWindow, MAIN_PAGES, PAGES};
use crate::device_links::device::DeviceView;
use crate::link_glyph::{link_bars, presence_dot, Presentation};

/// Where the last selected device is kept: `~/.config/desklink/last-device`,
/// beside the `appearance` file. Its own file, so the pairing records are
/// never rewritten for it.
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

#[derive(Debug)]
pub(super) struct Sidebar {
    /// Each page's row and the box at its end that holds its count.
    rows: Vec<(String, gtk::ListBoxRow, gtk::Box)>,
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
    /// Rows whose tooltip the rail set (so leaving it clears only those).
    rail_tips: RefCell<Vec<String>>,
    /// Whether the header showed its title before the rail hid it (a crowded
    /// window-button layout hides it on its own).
    title_before: std::cell::Cell<Option<bool>>,
    /// The card's three link-quality bars, lit in place with the round trip.
    bars: RefCell<Option<gtk::Box>>,
    /// How far the transfer line under the card is filled (0 to 1).
    transfer: std::rc::Rc<std::cell::Cell<f64>>,
    /// The primary "Send files" button above Settings.
    send: gtk::Button,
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
}

/// Every label under `widget`, not those in a popover of it (the phone
/// switcher belongs to the card but is not part of its face: its names and
/// "Pair another phone" must stay).
fn labels_in(widget: &gtk::Widget) -> Vec<gtk::Label> {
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

impl Sidebar {
    pub(super) fn new(win: &DesklinkWindow) -> Self {
        let imp = win.imp();
        let mut rows = Vec::new();
        for (index, (name, title, icon)) in PAGES.iter().enumerate() {
            // All actions has no row: Home, the menu and Find anything open it.
            if *name == "actions" {
                continue;
            }
            let content = gtk::Box::builder().spacing(11).build();
            content.append(
                &gtk::Image::builder()
                    .icon_name(*icon)
                    .pixel_size(18)
                    .css_classes(["nav-icon"])
                    .accessible_role(gtk::AccessibleRole::Presentation)
                    .build(),
            );
            content.append(
                &gtk::Label::builder()
                    .label(*title)
                    .xalign(0.0)
                    .hexpand(true)
                    .ellipsize(gtk::pango::EllipsizeMode::End)
                    .css_classes(["nav-label"])
                    .build(),
            );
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
            rows.push((name.to_string(), row, end));
        }
        for list in [&imp.nav_list, &imp.footer_list] {
            let window = win.downgrade();
            list.connect_row_activated(move |_, row| {
                if let Some(window) = window.upgrade() {
                    window.show_page(&row.widget_name());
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

        // PHONE above Home, TOOLS above Terminals: 11 px uppercase headings.
        // Headings are not rows (no focus stop); a screen reader reads them
        // as headings in the list's order.
        {
            let window = win.downgrade();
            imp.nav_list.set_header_func(move |row, _| {
                let (shown, spoken) = match row.widget_name().as_str() {
                    "home" => ("PHONE", "Phone"),
                    "terminals" => ("TOOLS", "Tools"),
                    _ => {
                        row.set_header(gtk::Widget::NONE);
                        return;
                    }
                };
                if row.header().is_some() {
                    return;
                }
                let heading = gtk::Box::builder()
                    .css_classes(["dl-side-heading-box"])
                    .build();
                if shown == "PHONE" {
                    heading.add_css_class("first");
                }
                let label = gtk::Label::builder()
                    .label(shown)
                    .xalign(0.0)
                    .hexpand(true)
                    .css_classes(["dl-side-heading"])
                    .accessible_role(gtk::AccessibleRole::Heading)
                    .build();
                label.update_property(&[
                    gtk::accessible::Property::Label(spoken),
                    gtk::accessible::Property::Level(2),
                ]);
                // Born into a rail: no words, a hairline.
                if window
                    .upgrade()
                    .is_some_and(|window| window.imp().rail.get())
                {
                    heading.add_css_class("rail");
                    label.set_visible(false);
                }
                heading.append(&label);
                row.set_header(Some(&heading));
            });
        }
        let send = button(
            ButtonKind::Primary,
            "Send files",
            Some("desklink-upload-file-symbolic"),
        );
        send.add_css_class("dl-side-send");
        send.set_hexpand(true);
        send.set_action_name(Some("win.send-files"));
        send.update_property(&[gtk::accessible::Property::Label("Send files")]);
        imp.sidebar_foot.append(&send);

        let switcher = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["switcher-list"])
            .build();
        switcher.update_property(&[gtk::accessible::Property::Label("Paired phones")]);
        let pair = button(
            ButtonKind::Text,
            "Pair another phone",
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
            rail_tips: RefCell::default(),
            title_before: std::cell::Cell::new(None),
            bars: RefCell::default(),
            transfer,
            send,
        }
    }

    /// The sidebar as a rail (icons, counts and the phone's dot) or as the
    /// full list: every name is hidden in a rail and said in the row's
    /// tooltip instead (a row greyed for a reason keeps its own tooltip).
    pub(super) fn set_rail(&self, win: &DesklinkWindow, rail: bool) {
        let imp = win.imp();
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
        let mut tips = self.rail_tips.borrow_mut();
        for (page, row, _) in &self.rows {
            let title = PAGES
                .iter()
                .find(|(name, _, _)| name == page)
                .map_or("", |(_, title, _)| *title);
            for label in labels_in(row.upcast_ref()) {
                if label.has_css_class("nav-label") {
                    label.set_visible(!rail);
                }
            }
            // The icon and its count centred in the rail.
            // Icons in one column, the count right after: centring the group put
            // the bell left of the others when it had a count.
            if let Some(content) = row.child() {
                content.set_halign(if rail {
                    gtk::Align::Start
                } else {
                    gtk::Align::Fill
                });
                content.set_margin_start(if rail { 15 } else { 0 });
                if let Some(content) = content.downcast_ref::<gtk::Box>() {
                    content.set_spacing(if rail { 4 } else { 11 });
                }
            }
            if rail && row.tooltip_text().is_none() {
                row.set_tooltip_text(Some(title));
                tips.push(page.clone());
            } else if !rail && tips.contains(page) {
                row.set_tooltip_text(None);
            }
        }
        if !rail {
            tips.clear();
        }
        // The phone's card and the search: their words go, their glyphs stay;
        // the card's tooltip says who it is.
        for button in [
            imp.device_card.upcast_ref::<gtk::Widget>(),
            imp.sidebar_search.upcast_ref(),
            self.send.upcast_ref(),
        ] {
            for label in labels_in(button) {
                label.set_visible(!rail);
            }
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
            "Switch phone".to_string()
        };
        imp.device_card.set_tooltip_text(Some(&tip));
    }

    /// Selects page `name`'s row, and no row in the other list.
    pub(super) fn select(&self, name: &str) {
        for (page, row, _) in &self.rows {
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
        let in_list = self.rows.iter().any(|(_, row, _)| {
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
            Some("Pair a phone to send files".to_string())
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
                "{}, {}. Switch phone",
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

    /// The device card: the phone's name, and under it a status
    /// dot, the word ("Connected") and the short detail ("Wi-Fi · 9 ms").
    fn update_card(&self, win: &DesklinkWindow, device: &DeviceView) {
        let words = Presentation::of(device);
        let key = card_key(device);
        if *self.card_key.borrow() == key {
            return;
        }
        self.card_key.replace(key);
        let content = gtk::Box::builder().spacing(10).hexpand(true).build();
        // A 34 px tinted tile for the phone's glyph.
        let glyph = gtk::Box::builder()
            .hexpand(false)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .css_classes(["dl-card-glyph"])
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build();
        glyph.append(
            &gtk::Image::builder()
                .icon_name(device_type_icon(&device.device_type))
                .pixel_size(18)
                .halign(gtk::Align::Center)
                .valign(gtk::Align::Center)
                .hexpand(true)
                .vexpand(true)
                .accessible_role(gtk::AccessibleRole::Presentation)
                .build(),
        );
        content.append(&glyph);
        let lines = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(2)
            .hexpand(true)
            .valign(gtk::Align::Center)
            .build();
        lines.append(&super::ellipsized(&device.name, &["device-name"]));
        let status = gtk::Box::builder()
            .spacing(6)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build();
        status.append(&status_dot(words.status));
        let word = gtk::Label::builder()
            .label(words.card)
            .css_classes(["dl-label", "card-status"])
            // The card keeps its width whatever the state says.
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .build();
        if words.status == super::ui_kit::Status::Ok {
            word.add_css_class("ok");
        }
        status.append(&word);
        lines.append(&status);
        content.append(&lines);
        // Link quality, and the round trip in its tooltip (set in place).
        let bars = bars_glyph();
        set_bars(&bars, device);
        content.append(&bars);
        self.bars.replace(Some(bars));
        let card = &win.imp().device_card;
        card.set_child(Some(&content));
        let label = format!("{}, {}. Switch phone", device.name, words.spoken());
        card.set_tooltip_text(Some("Switch phone"));
        card.update_property(&[gtk::accessible::Property::Label(&label)]);
        self.card_label.replace(label.clone());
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
        let key = format!(
            "{}\n{shared}\n{unread}\n{}\n{bucket_asked}\n{moving}\n{}",
            sessions.len(),
            device.trusted,
            device.name
        );
        if *self.rows_key.borrow() == key {
            return;
        }
        self.rows_key.replace(key);
        for (name, row, end) in &self.rows {
            while let Some(child) = end.first_child() {
                end.remove(&child);
            }
            // A device still pairing has only its overview.
            let open = device.trusted || name == "home";
            row.set_sensitive(open);
            // Greyed, never silent: the pointer and a screen reader hear why.
            let why = (!open).then(|| format!("Opens once {} is paired", device.name));
            row.set_tooltip_text(why.as_deref());
            let title = PAGES
                .iter()
                .find(|(page, _, _)| page == name)
                .map_or("", |(_, title, _)| *title);
            let mut label = title.to_string();
            match name.as_str() {
                "terminals" if !sessions.is_empty() => {
                    if shared {
                        end.append(&presence_dot("A phone is attached"));
                        label.push_str(", a phone is attached");
                    }
                    end.append(&super::text(&sessions.len().to_string(), &["count-badge"]));
                    label.push_str(&format!(", {} open", sessions.len()));
                }
                "files" if moving > 0 => {
                    end.append(&super::text(&moving.to_string(), &["count-badge"]));
                    label.push_str(&format!(", {moving} moving"));
                    if bucket_asked {
                        label.push_str(", a question is waiting");
                    }
                }
                "files" if bucket_asked => {
                    end.append(&super::text("1", &["count-badge"]));
                    label.push_str(", a question is waiting");
                }
                "notifications" if unread > 0 => {
                    end.append(&super::text(&unread.to_string(), &["count-badge"]));
                    label.push_str(&format!(", {unread} new"));
                }
                _ => {}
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
            content.append(&icon_square(device_type_icon(&device.device_type), tone));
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

    /// The shell: PHONE and TOOLS headings over the pages, and the primary
    /// "Send files" above Settings, which does what Home's does (the
    /// `win.send-files` action) and is off, with the reason as its tooltip and
    /// its description, while no phone can take files.
    #[test]
    fn the_sidebar_has_headings_and_a_send_files_button_that_says_why_it_is_off() {
        crate::test_display::run(|| {
            let (window, _commands, _id) = window_with("paired");
            let mut heads: Vec<String> =
                super::super::named_widgets(window.imp().nav_list.upcast_ref(), "")
                    .into_iter()
                    .filter_map(|w| w.downcast::<gtk::Label>().ok())
                    .filter(|label| label.has_css_class("dl-side-heading"))
                    .map(|label| label.label().to_string())
                    .collect();
            heads.sort(); // the walk is not in list order
            assert_eq!(heads, ["PHONE", "TOOLS"]);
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
            drop(sidebar);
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
            drop(sidebar);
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
                "no ring for a phone that cannot take files"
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
