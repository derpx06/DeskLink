//! The Notifications page: the phone's notifications, grouped by app (the
//! app with the newest first), as flat rows: the app's icon, the title and
//! app, the words, the time. Reply and Dismiss show on hover and on keyboard
//! focus (with their keys, R and E) and are always in the row's "..." menu,
//! which is also the way to them on a touch screen; a click on the row opens
//! it (all the words, the reply entry, the phone's own actions). A filter
//! (All, Can reply: the ones with Reply, which is how DeskLink knows a
//! message, Other) and Clear all in the header bar, which clears what the
//! filter shows. An app with one notification shown has no heading: its row
//! already names the app. Delete or Backspace (or E) on a focused row
//! dismisses it, Enter (or R) opens its reply, Space opens and closes it.
//!
//! Cards are kept by notification id and only added, removed or reordered
//! as notifications come and go, so a reply being typed survives the
//! once-a-second refresh.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use super::ui_kit::{self, ButtonKind, Tone};
use super::{clipboard, text, toast_from, DesklinkWindow};
use crate::device_links::daemon::{DaemonCommand, DaemonHandle};
use crate::device_links::device::{DeviceNotification, DeviceView};

#[derive(Debug)]
struct Card {
    id: String,
    /// What the card was drawn from.
    key: String,
    widget: gtk::Box,
    /// "When", brought up to date at each refresh ("2 min ago").
    when: gtk::Label,
    entry: gtk::Entry,
    revealer: gtk::Revealer,
    /// What a reply is sent under now. The phone mints a new id each time it
    /// posts or updates a notification, so a card kept while a reply is being
    /// typed must follow it: an old id is "No such notification" there.
    reply_id: Rc<RefCell<Option<String>>>,
    /// Whether Reply, Dismiss and the actions work (the phone is reachable).
    ready: Rc<Cell<bool>>,
    /// What `ready` switches off.
    gated: Vec<gtk::Widget>,
}

/// Which notifications the page shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Filter {
    #[default]
    All,
    /// The ones that take a reply (a chat, often an email too).
    CanReply,
    Other,
}

impl Filter {
    const CHIPS: [(Filter, &'static str); 3] = [
        (Filter::All, "All"),
        (Filter::CanReply, "Can reply"),
        (Filter::Other, "Other"),
    ];

    fn shows(self, notification: &DeviceNotification) -> bool {
        let message = notification.request_reply_id.is_some();
        match self {
            Self::All => true,
            Self::CanReply => message,
            Self::Other => !message,
        }
    }
}

/// The name an app's heading says ("Other app" when the phone sent none).
fn app_label(app: &str) -> &str {
    if app.trim().is_empty() {
        "Other app"
    } else {
        app
    }
}

/// What `filter` shows, by app, in the order of each app's newest (the list
/// comes newest first), the app's own in their order: (app, ids).
pub(super) fn by_app(
    notifications: &[DeviceNotification],
    filter: Filter,
) -> Vec<(String, Vec<String>)> {
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    for notification in notifications.iter().filter(|n| filter.shows(n)) {
        let app = app_label(&notification.app_name);
        match groups.iter_mut().find(|(name, _)| name == app) {
            Some((_, ids)) => ids.push(notification.id.clone()),
            None => groups.push((app.to_string(), vec![notification.id.clone()])),
        }
    }
    groups
}

thread_local! {
    /// The reply just sent (when, its field, its words): put back if an error follows at once.
    static SENT_REPLY: std::cell::RefCell<Option<(std::time::Instant, glib::WeakRef<gtk::Entry>, String)>> =
        const { std::cell::RefCell::new(None) };
}

/// A failure came back: the reply sent a moment ago may be the cause, so its words return to the
/// field (when it is still empty) instead of being lost.
pub(super) fn restore_unsent_reply() {
    let Some((at, field, message)) = SENT_REPLY.with(|sent| sent.take()) else {
        return;
    };
    if at.elapsed() < std::time::Duration::from_secs(6) {
        if let Some(entry) = field.upgrade().filter(|entry| entry.text().is_empty()) {
            entry.set_text(&message);
        }
    }
}

/// What Clear all dismisses with `filter` on: what it shows, if the phone
/// lets it be cleared.
pub(super) fn to_clear(notifications: &[DeviceNotification], filter: Filter) -> Vec<String> {
    notifications
        .iter()
        .filter(|n| n.is_clearable && filter.shows(n))
        .map(|n| n.id.clone())
        .collect()
}

#[derive(Debug)]
pub(super) struct Page {
    pub(super) root: gtk::Widget,
    list: gtk::Box,
    filter: Rc<Cell<Filter>>,
    /// One heading per app in the list: "WhatsApp · 2".
    headings: RefCell<HashMap<String, GroupHead>>,
    count: gtk::Label,
    /// The filter and the count: only with something to filter.
    bar: gtk::Box,
    /// Why replies and dismissing are off (the phone is away), or nothing.
    offline: ui_kit::banner::Banner,
    clear: gtk::Button,
    /// "Do Not Disturb: off": the desk's banners, shown when the desktop has the setting.
    dnd: gtk::ToggleButton,
    empty: clipboard::EmptyState,
    hidden: clipboard::EmptyState,
    cards: RefCell<Vec<Card>>,
    /// The device the cards belong to.
    device: RefCell<String>,
    /// A reply asked for from the overview, opened once its card exists.
    pending_reply: RefCell<Option<String>>,
}

impl Page {
    pub(super) fn new(win: &DesklinkWindow) -> Self {
        let count = super::ellipsized("", &["dl-secondary"]);
        // A tonal pill at the end of the title, as the canvas has it.
        let clear = ui_kit::button(ButtonKind::Tonal, "Clear all", None);
        clear.set_tooltip_text(Some(
            "Dismiss the notifications shown here, here and on the device",
        ));
        // "FROM REALME 14 5G · 5 NEW", in mono, at the start of the line.
        count.set_valign(gtk::Align::Center);
        count.set_xalign(0.0);
        count.set_css_classes(&["dl-micro"]);
        let dnd = gtk::ToggleButton::builder()
            .css_classes(["dl-btn", "dl-btn-tonal", "dl-dnd"])
            .build();
        dnd.set_visible(false);
        // The filter, one choice, scrolling sideways when it does not fit.
        let filter = Rc::new(Cell::new(Filter::All));
        let chips = gtk::Box::builder()
            .spacing(8)
            .accessible_role(gtk::AccessibleRole::Group)
            .build();
        chips.set_widget_name("notification-filter");
        chips.update_property(&[gtk::accessible::Property::Label("Show")]);
        let mut first: Option<gtk::ToggleButton> = None;
        for (choice, words) in Filter::CHIPS {
            let chip = ui_kit::chip(words, None, choice == Filter::All);
            match &first {
                Some(first) => chip.set_group(Some(first)),
                None => first = Some(chip.clone()),
            }
            let (filter, window) = (filter.clone(), win.downgrade());
            chip.connect_toggled(move |chip| {
                if chip.is_active() && filter.replace(choice) != choice {
                    if let Some(window) = window.upgrade() {
                        window.refresh_soon();
                    }
                }
            });
            chips.append(&chip);
        }
        let filters = gtk::ScrolledWindow::builder()
            .child(&chips)
            .hscrollbar_policy(gtk::PolicyType::Automatic)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .propagate_natural_width(true)
            .hexpand(false)
            .build();
        // The chips, and how many show of how many, at the end.
        let bar = gtk::Box::builder().spacing(12).margin_start(4).build();
        count.set_hexpand(true);
        count.set_ellipsize(gtk::pango::EllipsizeMode::End);
        bar.append(&count);
        bar.append(&filters);
        filters.set_hexpand(false);
        // The chips go under the count when the window is compact.
        bar.set_widget_name("responsive");
        let offline = ui_kit::banner::banner(
            ui_kit::banner::BannerKind::Info,
            "desklink-link-off-symbolic",
            "",
            None,
        );
        offline.root.add_css_class("slim");
        offline.root.set_visible(false);

        let list = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .css_classes(["dl-note-list-flat"])
            .build();
        let empty = clipboard::empty_state(
            ui_kit::empty_scenes::EmptyKind::NotificationsQuiet,
            "All quiet",
            "New notifications land here. You can reply without picking up the device.",
        );
        let hidden = clipboard::empty_state(
            ui_kit::empty_scenes::EmptyKind::NotificationsOff,
            "Notifications are off",
            "Turn them on to read and reply to the device's messages here.",
        );
        let show = ui_kit::button(ButtonKind::Primary, "Turn on", None);
        show.set_halign(gtk::Align::Center);
        hidden.root.append(&show);

        let page = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(12)
            .margin_top(8)
            .margin_bottom(28)
            .margin_start(8)
            .margin_end(8)
            .css_classes(["dl-notes-page"])
            .build();
        page.append(&bar);
        page.append(&offline.root);
        page.append(&list);
        page.append(&empty.root);
        page.append(&hidden.root);
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&{
                let clamp = adw::Clamp::builder().child(&page).build();
                ui_kit::page_frame::apply(&clamp, ui_kit::page_frame::PageKind::List);
                clamp
            })
            .build();

        let (window, shown) = (win.downgrade(), filter.clone());
        clear.connect_clicked(move |button| {
            let Some(window) = window.upgrade() else {
                return;
            };
            let (Some(daemon), Some(id)) = (window.daemon(), window.selected_id()) else {
                toast_from(button, "Select a device first");
                return;
            };
            let Some(device) = window
                .known_devices(&daemon)
                .into_iter()
                .find(|device| device.id == id)
            else {
                toast_from(button, "Select a device first");
                return;
            };
            // What the filter shows, not the ones it hides.
            let ids = to_clear(&device.notifications, shown.get());
            if ids.is_empty() {
                toast_from(button, "Nothing to clear");
                return;
            }
            // They are dismissed on the phone too and cannot come back: past
            // a few, ask first, and say how many went and from where.
            let (count, name, device_id) = (ids.len(), device.name.clone(), device.id.clone());
            let clear_now = {
                let window = window.downgrade();
                move || {
                    for id in &ids {
                        daemon.send(DaemonCommand::DismissNotification(
                            device_id.clone(),
                            id.clone(),
                        ));
                    }
                    if let Some(window) = window.upgrade() {
                        window.show_feature_toast(&cleared_words(count, &name));
                    }
                }
            };
            if count > CLEAR_WITHOUT_ASKING {
                super::confirm(
                    button,
                    &format!("Clear {count} notifications?"),
                    "They are dismissed on the device too, and cannot be brought back.",
                    "Clear",
                    clear_now,
                );
            } else {
                clear_now();
            }
        });
        let window = win.downgrade();
        show.connect_clicked(move |_| {
            let Some(window) = window.upgrade() else {
                return;
            };
            if let (Some(daemon), Some(id)) = (window.daemon(), window.selected_id()) {
                daemon.send(DaemonCommand::SetShowNotifications(id, true));
                window.refresh_soon();
            }
        });

        // Do not disturb is the desktop's banner switch: flipping it writes
        // that setting (the sharing with the phone follows by itself).
        dnd.connect_toggled(|button| {
            use crate::device_links::dnd::{desk_state, set_quiet};
            let quiet = button.is_active();
            if desk_state() == Some(quiet) {
                return;
            }
            set_quiet(quiet);
            button.set_label(if desk_state() == Some(true) {
                "Do Not Disturb: on"
            } else {
                "Do Not Disturb: off"
            });
            // The desktop refused (the person is told why): the button shows
            // what is so, not what was asked.
            if desk_state() == Some(!quiet) {
                button.set_active(!quiet);
            }
        });
        Self {
            root: scroll.upcast(),
            list,
            filter,
            headings: RefCell::default(),
            count,
            bar,
            offline,
            clear,
            dnd,
            empty,
            hidden,
            cards: RefCell::default(),
            device: RefCell::default(),
            pending_reply: RefCell::default(),
        }
    }

    /// Puts Clear all (or Clear these) and the Do not disturb switch at the end of the title.
    pub(super) fn install_actions(&self, win: &DesklinkWindow) {
        win.set_title_actions(&[self.clear.clone().upcast(), self.dnd.clone().upcast()]);
    }

    /// Debug builds: the `index`th card has the keyboard focus (screenshots).
    #[cfg(debug_assertions)]
    pub(super) fn focus_card(&self, index: usize) {
        if let Some(card) = self.cards.borrow().get(index) {
            card.widget.grab_focus();
        }
    }

    /// Debug builds: the `index`th row's "..." menu opens (screenshots).
    #[cfg(debug_assertions)]
    pub(super) fn open_menu(&self, index: usize) {
        if let Some(card) = self.cards.borrow().get(index) {
            let mut stack = vec![card.widget.clone().upcast::<gtk::Widget>()];
            while let Some(widget) = stack.pop() {
                if let Some(menu) = widget.downcast_ref::<gtk::MenuButton>() {
                    menu.popup();
                    return;
                }
                let mut child = widget.first_child();
                while let Some(next) = child {
                    child = next.next_sibling();
                    stack.push(next);
                }
            }
        }
    }

    /// Opens notification `id`'s reply entry, now or once its card exists.
    pub(super) fn open_reply(&self, id: &str) {
        self.pending_reply.replace(Some(id.to_string()));
        self.open_pending();
    }

    fn open_pending(&self) {
        let Some(id) = self.pending_reply.borrow().clone() else {
            return;
        };
        if let Some(card) = self.cards.borrow().iter().find(|card| card.id == id) {
            card.revealer.set_reveal_child(true);
            card.entry.grab_focus();
            self.pending_reply.replace(None);
        }
    }

    pub(super) fn update(&self, win: &DesklinkWindow, daemon: &DaemonHandle, device: &DeviceView) {
        if *self.device.borrow() != device.id {
            self.device.replace(device.id.clone());
            for card in self.cards.borrow_mut().drain(..) {
                self.list.remove(&card.widget);
            }
            for (_, heading) in self.headings.borrow_mut().drain() {
                self.list.remove(&heading.root);
            }
        }
        let shown = crate::device_links::config::app_settings().shows_notifications(&device.id);
        self.hidden.root.set_visible(!shown);
        self.list.set_visible(shown);
        // The filter and Clear all are for a list with something in it.
        let listed = shown && !device.notifications.is_empty();
        self.bar.set_visible(listed);
        self.clear.set_visible(listed);
        self.offline.root.set_visible(false);
        self.hidden
            .title
            .set_label(&format!("Notifications from {} are off", device.name));
        if !shown {
            self.empty.root.set_visible(false);
            self.count
                .set_label(&hidden_words(device.notifications.len()).to_uppercase());
            self.clear.set_sensitive(false);
            return;
        }
        let notifications = &device.notifications;
        let mut count = match notifications.len() {
            0 => "None".to_string(),
            count => format!("{count} new"),
        };
        if let Some(seen) = super::last_seen_words(device) {
            count.push_str(&format!(" · {seen}"));
        }
        let from = format!("From {} · ", device.name);
        // The list says why it is greyed, and when it comes back.
        let reason = super::unavailable_reason(device);
        self.offline
            .root
            .set_visible(reason.is_some() && !notifications.is_empty());
        if let Some(reason) = &reason {
            self.offline.set_text(
                reason,
                Some(&format!(
                    "Reply and Dismiss work again once {} is back.",
                    device.name
                )),
            );
        }
        let filter = self.filter.get();
        let shown_here = notifications.iter().filter(|n| filter.shows(n)).count();
        if filter != Filter::All && !notifications.is_empty() {
            // "2 of 4 new": what the filter shows, of all of them.
            count = count.replacen(
                &format!("{} new", notifications.len()),
                &format!("{shown_here} of {} new", notifications.len()),
                1,
            );
        }
        self.count
            .set_label(&format!("{from}{count}").to_uppercase());
        // Do not disturb, as the desktop has it (nothing where it has none).
        let quiet = crate::device_links::dnd::desk_state();
        self.dnd.set_visible(quiet.is_some());
        if let Some(quiet) = quiet {
            self.dnd.set_active(quiet);
            self.dnd.set_label(if quiet {
                "Do Not Disturb: on"
            } else {
                "Do Not Disturb: off"
            });
        }
        // Nothing at all, or nothing the filter lets through: the empty state
        // says which. With no access on the phone the words are the fix.
        let filtered_out = !notifications.is_empty() && shown_here == 0;
        self.empty
            .root
            .set_visible(notifications.is_empty() || filtered_out);
        let no_access = !filtered_out && device.notification_access == Some(false);
        self.empty.title.set_label(&match (filtered_out, filter) {
            (true, Filter::CanReply) => "Nothing to reply to".to_string(),
            (true, _) => "Nothing else".to_string(),
            (false, _) if no_access => {
                format!("Turn on notification access in DeskLink on {}", device.name)
            }
            (false, _) => "All quiet".to_string(),
        });
        self.empty.body.set_label(&if filtered_out {
            "Choose All to see every notification.".to_string()
        } else if no_access {
            format!(
                "Until you do, {}'s notifications can't show up here.",
                device.name
            )
        } else {
            empty_line(
                &device.name,
                device.feature_transport_ready,
                device.notification_access,
            )
        });
        // Off on the phone: Ask on phone, the one button that turns it on
        // (a request there; the person allows it).
        let step = notifications
            .is_empty()
            .then(|| {
                super::requirements::phone_step(
                    &super::requirements::PhoneFacts::from_device(device),
                    "notifications",
                )
            })
            .flatten();
        self.empty.set_step(step.as_ref());
        // Dismiss, reply and actions go to the phone: none while the link
        // is down (the list is what it last reported).
        let ready = device.feature_transport_ready;
        self.clear
            .set_sensitive(ready && !to_clear(notifications, filter).is_empty());
        set_clear_words(&self.clear, filter);

        let mut cards = self.cards.borrow_mut();
        cards.retain(|card| {
            let keep = notifications.iter().any(|n| n.id == card.id);
            if !keep {
                self.list.remove(&card.widget);
            }
            keep
        });
        let mut previous: Option<gtk::Box> = None;
        let mut built = false;
        let now = glib::DateTime::now_local().ok();
        for notification in notifications {
            let key = serde_json::to_string(notification).unwrap_or_default();
            let position = cards.iter().position(|card| card.id == notification.id);
            let typing = |card: &Card| !card.entry.text().is_empty();
            match position {
                Some(index) if cards[index].key == key || typing(&cards[index]) => {
                    // Kept as it is, but a reply goes out under the id the phone has now.
                    cards[index]
                        .reply_id
                        .replace(notification.request_reply_id.clone());
                }
                Some(index) => {
                    let fresh = build_card(daemon, &device.id, notification, key);
                    built = true;
                    // Focus on the old card (or a button in it) moves to the new one.
                    let had_focus = gtk::prelude::RootExt::focus(win).is_some_and(|focus| {
                        focus == *cards[index].widget.upcast_ref::<gtk::Widget>()
                            || focus.is_ancestor(&cards[index].widget)
                    });
                    // A reply opened and not begun stays open, under the new words. (The focus
                    // is on the text inside the entry, never on the entry itself in GTK 4.)
                    let replying = gtk::prelude::RootExt::focus(win)
                        .is_some_and(|focus| focus.is_ancestor(&cards[index].entry));
                    self.list
                        .insert_child_after(&fresh.widget, Some(&cards[index].widget));
                    self.list.remove(&cards[index].widget);
                    if replying && notification.request_reply_id.is_some() {
                        fresh.revealer.set_transition_duration(0);
                        fresh.revealer.set_reveal_child(true);
                        fresh.revealer.set_transition_duration(180);
                        fresh.entry.grab_focus();
                    } else if had_focus {
                        fresh.widget.grab_focus();
                    }
                    cards[index] = fresh;
                }
                None => {
                    let fresh = build_card(daemon, &device.id, notification, key);
                    built = true;
                    self.list.append(&fresh.widget);
                    cards.push(fresh);
                }
            }
            let index = cards
                .iter()
                .position(|card| card.id == notification.id)
                .unwrap_or_default();
            self.list
                .reorder_child_after(&cards[index].widget, previous.as_ref());
            // "2 min ago" moves on.
            let when = when_words(notification.time, &now).unwrap_or_default();
            if cards[index].when.label() != when {
                cards[index].when.set_label(&when);
            }
            previous = Some(cards[index].widget.clone());
        }
        self.group(&cards, notifications, daemon, &device.id);
        for card in cards.iter() {
            card.set_ready(ready);
        }
        drop(cards);
        if built {
            // A new card is laid out for the page's width (buttons under the words when narrow).
            win.apply_layout();
        }
        // A reply asked for a notification that has since gone: forget it.
        let gone = self
            .pending_reply
            .borrow()
            .as_ref()
            .is_some_and(|id| notifications.iter().all(|n| &n.id != id));
        if gone {
            self.pending_reply.replace(None);
        }
        self.open_pending();
    }
}

impl Page {
    /// Shows what the filter lets through, the apps in the order of their
    /// newest, each app's heading (with how many show) before its cards when
    /// more than one shows. Cards are moved, never rebuilt: a reply being
    /// typed stays.
    fn group(
        &self,
        cards: &[Card],
        notifications: &[DeviceNotification],
        daemon: &DaemonHandle,
        device_id: &str,
    ) {
        let filter = self.filter.get();
        // Every app with its shown ids; built once a refresh (no search per id).
        let groups = by_app(notifications, filter);
        let by_id: HashMap<&str, &Card> =
            cards.iter().map(|card| (card.id.as_str(), card)).collect();
        let shown: std::collections::HashSet<&str> = groups
            .iter()
            .flat_map(|(_, ids)| ids.iter().map(String::as_str))
            .collect();
        for card in cards {
            card.widget.set_visible(shown.contains(card.id.as_str()));
        }
        let mut headings = self.headings.borrow_mut();
        // An app with one notification shown has no heading: its card says
        // the app already. The others keep theirs, counting what shows.
        headings.retain(|app, heading| {
            let keep = groups
                .iter()
                .any(|(name, ids)| name == app && ids.len() > 1);
            if !keep {
                self.list.remove(&heading.root);
            }
            keep
        });
        let mut previous: Option<gtk::Widget> = None;
        for (app, ids) in &groups {
            if ids.len() > 1 {
                let first = notifications.iter().find(|n| n.id == ids[0]);
                let heading = headings.entry(app.clone()).or_insert_with(|| {
                    let heading = GroupHead::new(app, first, daemon, device_id);
                    self.list.append(&heading.root);
                    heading
                });
                heading.set(ids, notifications);
                self.list
                    .reorder_child_after(&heading.root, previous.as_ref());
                previous = Some(heading.root.clone().upcast());
            }
            for id in ids {
                if let Some(card) = by_id.get(id.as_str()) {
                    self.list
                        .reorder_child_after(&card.widget, previous.as_ref());
                    previous = Some(card.widget.clone().upcast());
                }
            }
        }
    }
}

/// One app's header row: its icon, name, a count pill and (with the pointer
/// or focus on the row) a Clear for just these.
#[derive(Debug)]
struct GroupHead {
    root: gtk::Box,
    count: gtk::Label,
    clear: gtk::Button,
    ids: Rc<RefCell<Vec<String>>>,
}

/// "Clear WhatsApp": what the per-app button is called.
fn group_clear_words(app: &str) -> String {
    format!("Clear {app}")
}

impl GroupHead {
    fn new(
        app: &str,
        first: Option<&DeviceNotification>,
        daemon: &DaemonHandle,
        device_id: &str,
    ) -> Self {
        let root = gtk::Box::builder()
            .spacing(8)
            .css_classes(["dl-group-head"])
            .accessible_role(gtk::AccessibleRole::Group)
            .build();
        root.update_property(&[gtk::accessible::Property::Label(app)]);
        let icon: gtk::Widget = match first.and_then(app_texture) {
            Some(texture) => gtk::Image::builder()
                .paintable(&texture)
                .pixel_size(18)
                .css_classes(["dl-app-icon"])
                .accessible_role(gtk::AccessibleRole::Presentation)
                .build()
                .upcast(),
            None => ui_kit::icon(look(app).0, 16).upcast(),
        };
        icon.set_valign(gtk::Align::Center);
        root.append(&icon);
        let name = super::ellipsized(app, &["dl-group-name"]);
        name.set_accessible_role(gtk::AccessibleRole::Heading);
        root.append(&name);
        let count = gtk::Label::builder()
            .valign(gtk::Align::Center)
            .css_classes(["dl-group-count", "numeric"])
            .build();
        root.append(&count);
        let spacer = gtk::Box::builder().hexpand(true).build();
        root.append(&spacer);
        let clear = ui_kit::button(ButtonKind::Text, "Clear", None);
        clear.add_css_class("dl-group-clear");
        let words = group_clear_words(app);
        clear.set_tooltip_text(Some(&words));
        clear.update_property(&[gtk::accessible::Property::Label(&words)]);
        let ids: Rc<RefCell<Vec<String>>> = Rc::default();
        {
            let (daemon, device_id, ids) = (daemon.clone(), device_id.to_string(), Rc::clone(&ids));
            clear.connect_clicked(move |button| {
                for id in ids.borrow().iter() {
                    daemon.send(DaemonCommand::DismissNotification(
                        device_id.clone(),
                        id.clone(),
                    ));
                }
                toast_from(button, "Notifications cleared");
            });
        }
        root.append(&clear);
        Self {
            root,
            count,
            clear,
            ids,
        }
    }

    /// The ids shown for the app now; only the ones the phone lets go are
    /// cleared (none: no button).
    fn set(&self, shown: &[String], all: &[DeviceNotification]) {
        self.count.set_label(&shown.len().to_string());
        let clearable: Vec<String> = shown
            .iter()
            .filter(|id| all.iter().any(|n| &n.id == *id && n.is_clearable))
            .cloned()
            .collect();
        self.clear.set_visible(!clearable.is_empty());
        self.ids.replace(clearable);
    }
}

/// Whether the phone hid the notification's words (Android's own line for a
/// private notification).
fn is_hidden_content(text: &str) -> bool {
    text.trim().to_lowercase().contains("content hidden")
}

/// What the empty list says: an empty list with the phone connected may also
/// mean the phone never got notification access (J11), which nothing else
/// shows.
fn empty_line(phone: &str, connected: bool, access: Option<bool>) -> String {
    if access == Some(false) {
        format!("Turn on notification access in DeskLink on {phone}.")
    } else if connected {
        format!(
            "{phone}'s notifications show up here. Nothing yet? Allow notification access in \
             DeskLink on {phone}."
        )
    } else {
        format!("{phone}'s notifications land here once it is back.")
    }
}

/// A glyph for the notifying app, from its name.
pub(crate) fn app_icon(app: &str) -> &'static str {
    let app = app.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| app.contains(word));
    if has(&["mail", "outlook", "proton"]) {
        "mail-unread-symbolic"
    } else if has(&["calendar", "meet"]) {
        "x-office-calendar-symbolic"
    } else if has(&["phone", "dialer", "call"]) {
        "call-start-symbolic"
    } else if has(&[
        "signal", "message", "whatsapp", "telegram", "chat", "slack", "discord", "sms",
    ]) {
        "user-available-symbolic"
    } else {
        "preferences-system-notifications-symbolic"
    }
}

/// How an app looks in the list: the kit's glyph for its kind of app and a
/// tint of its own (the same every time), so apps of one kind (two chats)
/// still tell apart at a glance.
fn look(app: &str) -> (&'static str, Tone) {
    let lower = app.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| lower.contains(word));
    let glyph = if has(&["market", "store"]) {
        "desklink-store-symbolic"
    } else if has(&["whatsapp", "signal", "telegram", "chat", "slack", "discord"]) {
        "desklink-chat-symbolic"
    } else {
        match app_icon(app) {
            "mail-unread-symbolic" => "desklink-mail-symbolic",
            "x-office-calendar-symbolic" => "desklink-schedule-symbolic",
            "call-start-symbolic" => "desklink-call-symbolic",
            "user-available-symbolic" => "desklink-chat-symbolic",
            _ => "desklink-notifications-symbolic",
        }
    };
    const TINTS: [Tone; 4] = [Tone::Accent, Tone::Success, Tone::Warn, Tone::Live];
    let hash = lower.bytes().fold(0usize, |sum, byte| {
        sum.wrapping_mul(31).wrapping_add(byte as usize)
    });
    (glyph, TINTS[hash % TINTS.len()])
}

/// The heading as two plain strings: the title (else the app), and the dim
/// part ("WhatsApp · 2 min ago"), for a row narrow enough to put them on
/// two lines instead of squeezing them together.
pub(super) fn heading_parts(
    notification: &DeviceNotification,
    now: &Option<glib::DateTime>,
) -> (String, String) {
    let mut dim: Vec<String> = Vec::new();
    let title = if notification.title.is_empty() {
        &notification.app_name
    } else {
        dim.push(notification.app_name.clone());
        &notification.title
    };
    if let Some(when) = when_words(notification.time, now) {
        dim.push(when);
    }
    (one_paragraph(title).to_string(), dim.join(" · "))
}

/// "2 min ago" for the phone's post time (ms); nothing when it sent none.
fn when_words(time_ms: i64, now: &Option<glib::DateTime>) -> Option<String> {
    let now = now.as_ref()?;
    if time_ms <= 0 {
        return None;
    }
    let when = glib::DateTime::from_unix_local(time_ms / 1000).ok()?;
    Some(crate::present::when::time_label(now, &when))
}

/// What the notification says.
pub(super) fn body(notification: &DeviceNotification) -> &str {
    if notification.text.is_empty() {
        &notification.ticker
    } else {
        &notification.text
    }
}

/// The lines a notification's words get on a row before "…" (a click on
/// the row shows them all).
pub(super) const ROW_LINES: i32 = 2;

/// One paragraph: blank lines dropped and every run of spaces and line
/// breaks one space. Pango caps lines per paragraph, so a message of ten
/// short paragraphs was never cut (the owner's 15-line WhatsApp card).
pub(crate) fn one_paragraph(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A label of the notification's words as one paragraph, cut at `lines`;
/// hovering it, or the card's accessible label, gives the whole text.
pub(super) fn body_label(notification: &DeviceNotification, lines: i32) -> gtk::Label {
    let said = text(&one_paragraph(body(notification)), &["dl-secondary"]);
    said.set_wrap(true);
    said.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    said.set_lines(lines);
    said.set_ellipsize(gtk::pango::EllipsizeMode::End);
    super::tooltip_when_cut(&said);
    said
}

/// The icon the phone sent for the notification's app, decoded.
pub(super) fn app_texture(notification: &DeviceNotification) -> Option<gtk::gdk::Texture> {
    notification
        .app_icon
        .as_deref()
        .and_then(crate::device_links::app_icons::png)
        .and_then(|png| {
            crate::image_limits::decode(&png, Some("png"), crate::image_limits::MAX_ART_PIXELS)
        })
        .map(|pixbuf| gtk::gdk::Texture::for_pixbuf(&pixbuf))
}

/// The app's square: the phone's icon for the app when it sent one, else
/// the kit's glyph for its kind of app.
pub(super) fn app_square(notification: &DeviceNotification) -> gtk::Widget {
    let texture = app_texture(notification);
    let square: gtk::Widget = match texture {
        Some(texture) => gtk::Image::builder()
            .paintable(&texture)
            .pixel_size(40)
            .css_classes(["dl-app-icon"])
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build()
            .upcast(),
        // The canvas's initial on a colour of its own, the same every time.
        None => {
            let who = if notification.app_name.trim().is_empty() {
                &notification.title
            } else {
                &notification.app_name
            };
            let tile = gtk::Label::builder()
                .label(
                    who.chars()
                        .find(|c| c.is_alphanumeric())
                        .map(|c| c.to_uppercase().to_string())
                        .unwrap_or_default(),
                )
                .width_request(38)
                .height_request(38)
                .halign(gtk::Align::Start)
                .css_classes([
                    "dl-app-tile".to_string(),
                    format!("home-av-{}", super::overview::avatar::palette_slot(who)),
                ])
                .accessible_role(gtk::AccessibleRole::Presentation)
                .build();
            tile.upcast()
        }
    };
    square.set_valign(gtk::Align::Start);
    square
}

/// What a key does on a focused row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowKey {
    Dismiss,
    Reply,
    Toggle,
}

/// The row's keys: Delete, Backspace or E dismiss (a notification the phone
/// lets go), Enter or R reply (one that takes a reply), Space opens or folds
/// the row. Nothing with Ctrl or Alt held.
fn row_key(
    key: gtk::gdk::Key,
    state: gtk::gdk::ModifierType,
    clearable: bool,
    replies: bool,
) -> Option<RowKey> {
    use gtk::gdk::{Key, ModifierType};
    if state.intersects(ModifierType::CONTROL_MASK | ModifierType::ALT_MASK) {
        return None;
    }
    match key {
        Key::Delete | Key::BackSpace | Key::e | Key::E if clearable => Some(RowKey::Dismiss),
        Key::Return | Key::KP_Enter | Key::r | Key::R if replies => Some(RowKey::Reply),
        Key::space => Some(RowKey::Toggle),
        _ => None,
    }
}

/// Whether a row shows Reply and Dismiss (with their keys) where its time
/// is: while the pointer is over it, focus is in it or its menu is open,
/// never when the window is narrow (the "..." menu and a tap serve there).
fn keys_shown(has_keys: bool, narrow: bool, hover: bool, focus: bool, menu_open: bool) -> bool {
    has_keys && !narrow && (hover || focus || menu_open)
}

/// "Clear all" (or "Clear these" while a filter is on) on the header's
/// button: its words, which are the last child of its face.
fn set_clear_words(clear: &gtk::Button, filter: Filter) {
    clear.set_tooltip_text(Some("Dismisses them on the device too"));
    clear.set_label(if filter == Filter::All {
        "Clear all"
    } else {
        "Clear these"
    });
}

/// Clear all asks first above this many.
const CLEAR_WITHOUT_ASKING: usize = 5;

/// "Cleared 12 on Pixel 9".
fn cleared_words(count: usize, device: &str) -> String {
    format!("Cleared {count} on {device}")
}

/// What the page's count says while the phone's notifications are off here.
fn hidden_words(waiting: usize) -> String {
    match waiting {
        0 => "Hidden on this computer".to_string(),
        n => format!("{n} hidden on this computer"),
    }
}

impl Card {
    /// Reply, Dismiss and the phone's own actions go to the phone: off while
    /// the link is down, and the row still opens to be read.
    fn set_ready(&self, ready: bool) {
        self.ready.set(ready);
        for widget in &self.gated {
            widget.set_sensitive(ready);
        }
    }
}

/// A text button with its key beside the words: "Reply  R". It names itself
/// "Reply" for a screen reader, with the key as its shortcut.
fn key_button(label: &str, key: &str, tooltip: &str) -> gtk::Button {
    let face = gtk::Box::builder().spacing(8).build();
    face.append(&gtk::Label::new(Some(label)));
    face.append(
        &gtk::Label::builder()
            .label(key.to_uppercase())
            .css_classes(["dl-kbd"])
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build(),
    );
    let button = gtk::Button::builder()
        .child(&face)
        .css_classes(["dl-btn", "dl-btn-text", "dl-note-key"])
        .tooltip_text(tooltip)
        .build();
    button.update_property(&[
        gtk::accessible::Property::Label(label),
        gtk::accessible::Property::KeyShortcuts(key),
    ]);
    button
}

/// One line of a row's "..." menu: the words and, dim at the end, its key.
fn menu_item(label: &str, key: Option<&str>) -> gtk::Button {
    let face = gtk::Box::builder().spacing(24).build();
    face.append(
        &gtk::Label::builder()
            .label(label)
            .xalign(0.0)
            .hexpand(true)
            .build(),
    );
    if let Some(key) = key {
        face.append(
            &gtk::Label::builder()
                .label(key.to_uppercase())
                .css_classes(["dl-kbd"])
                .accessible_role(gtk::AccessibleRole::Presentation)
                .build(),
        );
    }
    let item = gtk::Button::builder()
        .child(&face)
        .css_classes(["flat", "dl-menu-item"])
        .build();
    item.update_property(&[gtk::accessible::Property::Label(label)]);
    item
}

fn build_card(
    daemon: &DaemonHandle,
    device_id: &str,
    notification: &DeviceNotification,
    key: String,
) -> Card {
    let card = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["dl-note-row"])
        .build();
    card.set_focusable(true);
    let ready = Rc::new(Cell::new(true));
    let who = if notification.title.is_empty() {
        &notification.app_name
    } else {
        &notification.title
    };
    // Left: the app's square, then a column with who and which app, and the
    // words (two lines). Right: when, or Reply and Dismiss in its place
    // (hover, focus), and the "..." menu, always there.
    let column = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(2)
        .hexpand(true)
        .build();
    // Wraps: on a narrow card the app's name goes under who it is from,
    // where side by side both were cut to a few letters.
    let line = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .max_children_per_line(2)
        .column_spacing(8)
        .halign(gtk::Align::Start)
        .css_classes(["dl-note-heading"])
        .build();
    let title = super::ellipsized(who, &["heading"]);
    title.set_xalign(0.0);
    super::overview::add_wrapped(&line, &title);
    if !notification.title.is_empty() && !notification.app_name.is_empty() {
        let app = super::ellipsized(&notification.app_name, &["dl-secondary"]);
        app.set_xalign(0.0);
        super::overview::add_wrapped(&line, &app);
    }
    column.append(&line);
    let said = body_label(notification, ROW_LINES);
    if is_hidden_content(body(notification)) {
        said.add_css_class("dl-note-hidden");
        let line = gtk::Box::builder().spacing(6).build();
        let lock = ui_kit::icon("desklink-lock-symbolic", 14);
        lock.add_css_class("dl-note-hidden");
        lock.set_valign(gtk::Align::Center);
        line.append(&lock);
        line.append(&said);
        column.append(&line);
    } else {
        column.append(&said);
    }
    let left = gtk::Box::builder().spacing(12).hexpand(true).build();
    left.append(&app_square(notification));
    left.append(&column);
    // The card reads as one thing: who, what the notification says.
    card.update_property(&[gtk::accessible::Property::Label(&format!(
        "{who}, {}: {}",
        notification.app_name,
        body(notification)
    ))]);

    // What the row has below the words when opened: the reply entry and the
    // phone's own actions.
    let revealer = gtk::Revealer::builder()
        .transition_type(gtk::RevealerTransitionType::SlideDown)
        .build();
    let below = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .margin_start(50)
        .margin_top(8)
        .build();
    let mut gated: Vec<gtk::Widget> = Vec::new();
    // Words: a click on the row (not on its buttons) or Space shows all of
    // them and the part below, and folds them again.
    let full = body(notification).trim().to_string();
    let short = said.label().to_string();
    let reply_id = Rc::new(RefCell::new(notification.request_reply_id.clone()));
    let entry = gtk::Entry::builder()
        .placeholder_text(format!("Reply to {who}"))
        .hexpand(true)
        // A narrow card shrinks the field, not the page.
        .width_chars(8)
        .css_classes(["flat"])
        .build();
    entry.update_property(&[gtk::accessible::Property::Label(&format!("Reply to {who}"))]);

    for action in notification.actions.iter().take(2) {
        let button = ui_kit::button(ButtonKind::Tonal, action, None);
        let (daemon, device_id, key, action) = (
            daemon.clone(),
            device_id.to_string(),
            notification.id.clone(),
            action.clone(),
        );
        button.connect_clicked(move |_| {
            daemon.send(DaemonCommand::TriggerNotificationAction(
                device_id.clone(),
                key.clone(),
                action.clone(),
            ));
        });
        below_actions(&below).append(&button);
    }
    let replies = notification.request_reply_id.is_some();
    if replies {
        let bar = gtk::Box::builder()
            .spacing(8)
            .css_classes(["dl-reply-bar"])
            .build();
        bar.append(&entry);
        // The words ("Send"): tonal while the field is empty, the one filled
        // button of the page once there is something to send.
        let send = gtk::Button::builder()
            .label("Send")
            .tooltip_text("Send reply")
            .valign(gtk::Align::Center)
            .css_classes(["dl-btn", "dl-btn-tonal", "dl-reply-send"])
            .build();
        send.update_property(&[gtk::accessible::Property::Label("Send reply")]);
        entry.connect_changed({
            let send = send.downgrade();
            move |entry| {
                if let Some(send) = send.upgrade() {
                    let typed = !entry.text().trim().is_empty();
                    send.set_css_classes(if typed {
                        &["dl-btn", "dl-btn-primary", "dl-reply-send"]
                    } else {
                        &["dl-btn", "dl-btn-tonal", "dl-reply-send"]
                    });
                }
            }
        });
        let send_reply = {
            let (daemon, device_id, reply_id) =
                (daemon.clone(), device_id.to_string(), Rc::clone(&reply_id));
            let (field, shown) = (entry.downgrade(), revealer.downgrade());
            move || {
                let Some(entry) = field.upgrade() else {
                    return;
                };
                let message = entry.text().trim().to_string();
                if message.is_empty() {
                    return;
                }
                // The notification can have lost its reply since: say so, keep the text.
                let Some(reply_id) = reply_id.borrow().clone() else {
                    toast_from(&entry, "This notification can't be replied to any more");
                    return;
                };
                SENT_REPLY.with(|sent| {
                    sent.replace(Some((
                        std::time::Instant::now(),
                        entry.downgrade(),
                        message.clone(),
                    )))
                });
                daemon.send(DaemonCommand::ReplyNotification(
                    device_id.clone(),
                    reply_id,
                    message,
                ));
                entry.set_text("");
                // The field stays (the canvas keeps it on the card).
                let _ = shown.upgrade();
                toast_from(&entry, "Sending your reply");
            }
        };
        entry.connect_activate({
            let send_reply = send_reply.clone();
            move |_| send_reply()
        });
        send.connect_clicked(move |_| send_reply());
        // The field, Send and Dismiss on one line, under the words.
        // (`responsive`: the buttons go under the field when the page is compact.)
        let line = gtk::Box::builder().spacing(8).build();
        line.set_widget_name("responsive");
        let buttons = gtk::Box::builder()
            .spacing(8)
            .halign(gtk::Align::End)
            .build();
        bar.set_hexpand(true);
        line.append(&bar);
        line.append(&buttons);
        buttons.append(&send);
        if notification.is_clearable {
            let dismiss = ui_kit::button(ButtonKind::Tonal, "Dismiss", None);
            dismiss.set_tooltip_text(Some("Dismiss (E)"));
            dismiss.add_css_class("dl-reply-send");
            let (daemon, device_id, id) = (
                daemon.clone(),
                device_id.to_string(),
                notification.id.clone(),
            );
            dismiss.connect_clicked(move |_| {
                daemon.send(DaemonCommand::DismissNotification(
                    device_id.clone(),
                    id.clone(),
                ));
            });
            buttons.append(&dismiss);
        }
        below.prepend(&line);
    }
    let has_below = below.first_child().is_some();
    if has_below {
        revealer.set_child(Some(&below));
        gated.push(below.clone().upcast());
        // A card that takes a reply shows its field and buttons at once; a
        // row opened by a click slides them in.
        revealer.set_transition_duration(0);
        revealer.set_reveal_child(replies);
        revealer.set_transition_duration(180);
    }
    let toggle = {
        let (said, revealer) = (said.downgrade(), revealer.downgrade());
        move || {
            if let Some(said) = said.upgrade() {
                let open = said.lines() == ROW_LINES;
                said.set_label(if open { &full } else { &short });
                said.set_lines(if open { -1 } else { ROW_LINES });
                said.set_ellipsize(if open {
                    gtk::pango::EllipsizeMode::None
                } else {
                    gtk::pango::EllipsizeMode::End
                });
                if let Some(revealer) = revealer.upgrade() {
                    revealer.set_reveal_child(replies || (open && has_below));
                }
            }
        }
    };
    let click = gtk::GestureClick::new();
    click.connect_released({
        let toggle = toggle.clone();
        move |_, _, _, _| toggle()
    });
    left.add_controller(click);

    // Reply: opens the entry under the words (or closes it).
    let reply: Rc<dyn Fn()> = {
        let (shown, field, ready) = (revealer.downgrade(), entry.downgrade(), Rc::clone(&ready));
        Rc::new(move || {
            if let (true, Some(revealer), Some(entry)) =
                (ready.get(), shown.upgrade(), field.upgrade())
            {
                // The field is always there on a card that takes a reply.
                revealer.set_reveal_child(true);
                entry.grab_focus();
            }
        })
    };
    // Dismiss: as often as asked (a notification the phone kept can be
    // dismissed again; the daemon drops a repeat).
    let dismiss: Rc<dyn Fn()> = {
        let (daemon, device_id, id) = (
            daemon.clone(),
            device_id.to_string(),
            notification.id.clone(),
        );
        let ready = Rc::clone(&ready);
        Rc::new(move || {
            if ready.get() {
                daemon.send(DaemonCommand::DismissNotification(
                    device_id.clone(),
                    id.clone(),
                ));
            }
        })
    };
    let clearable = notification.is_clearable;

    // Reply and Dismiss, with their keys, where the time is while the
    // pointer or the focus is on the row.
    let strip = gtk::Box::builder()
        .spacing(4)
        .halign(gtk::Align::End)
        .valign(gtk::Align::Center)
        .build();
    if replies {
        let button = key_button("Reply", "r", "Reply (R)");
        let reply = Rc::clone(&reply);
        button.connect_clicked(move |_| reply());
        strip.append(&button);
    }
    if clearable {
        let button = key_button("Dismiss", "e", "Dismiss (E)");
        let dismiss = Rc::clone(&dismiss);
        button.connect_clicked(move |_| dismiss());
        strip.append(&button);
    }
    let when = gtk::Label::builder()
        .halign(gtk::Align::End)
        .valign(gtk::Align::Center)
        .css_classes(["dl-secondary", "dl-when"])
        .build();
    let end = gtk::Stack::builder()
        .valign(gtk::Align::Center)
        .transition_type(gtk::StackTransitionType::None)
        .build();
    end.set_widget_name("note-end");
    end.add_named(&when, Some("time"));
    let has_strip = strip.first_child().is_some();
    if has_strip {
        end.add_named(&strip, Some("keys"));
        gated.push(strip.clone().upcast());
    }
    end.set_hhomogeneous(true);

    // The "..." menu: always shown, the way to the same things by touch.
    let menu = gtk::MenuButton::builder()
        .icon_name("desklink-more-horiz-symbolic")
        .tooltip_text("More actions")
        .valign(gtk::Align::Center)
        .css_classes(["dl-icon-btn", "dl-note-more"])
        .build();
    menu.update_property(&[gtk::accessible::Property::Label(&format!(
        "More actions for {who}"
    ))]);
    let popover = gtk::Popover::new();
    let items = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .build();
    {
        let add = |item: gtk::Button, run: Rc<dyn Fn()>| {
            let popover = popover.downgrade();
            item.connect_clicked(move |_| {
                if let Some(popover) = popover.upgrade() {
                    popover.popdown();
                }
                run();
            });
            items.append(&item);
        };
        if replies {
            add(menu_item("Reply", Some("r")), Rc::clone(&reply));
        }
        for action in notification.actions.iter().take(2) {
            let (daemon, device_id, id, action) = (
                daemon.clone(),
                device_id.to_string(),
                notification.id.clone(),
                action.clone(),
            );
            let item = menu_item(&action, None);
            add(
                item,
                Rc::new(move || {
                    daemon.send(DaemonCommand::TriggerNotificationAction(
                        device_id.clone(),
                        id.clone(),
                        action.clone(),
                    ));
                }),
            );
        }
        if clearable {
            add(menu_item("Dismiss", Some("e")), Rc::clone(&dismiss));
        }
        // Always one: opening the row, for a notification that has nothing else.
        let open = Rc::new({
            let toggle = toggle.clone();
            move || toggle()
        });
        add(menu_item("Show all", Some("space")), open);
    }
    // Beside the button, toward the page (the button is at the row's end).
    popover.set_position(
        if gtk::Widget::default_direction() == gtk::TextDirection::Rtl {
            gtk::PositionType::Right
        } else {
            gtk::PositionType::Left
        },
    );
    popover.set_child(Some(&items));
    menu.set_popover(Some(&popover));
    // Everything but the last line ("Show all": reading works offline).
    let mut item = items.first_child();
    while let Some(widget) = item {
        item = widget.next_sibling();
        if item.is_some() {
            gated.push(widget);
        }
    }

    let top = gtk::Box::builder().spacing(8).build();
    top.append(&left);
    top.append(&end);
    top.append(&menu);

    // Which of when and the keys shows: the keys while the pointer is over
    // the row, focus is in it or the menu is open; never in a narrow window
    // (the menu and a tap are the way there).
    let hover = Rc::new(Cell::new(false));
    let focus_in = Rc::new(Cell::new(false));
    let sync: Rc<dyn Fn()> = {
        let (end, card, menu) = (end.downgrade(), card.downgrade(), menu.downgrade());
        let (hover, focus_in) = (Rc::clone(&hover), Rc::clone(&focus_in));
        Rc::new(move || {
            let (Some(end), Some(card), Some(menu)) =
                (end.upgrade(), card.upgrade(), menu.upgrade())
            else {
                return;
            };
            let narrow = card.root().is_some_and(|root| root.has_css_class("narrow"));
            let open = menu.popover().is_some_and(|popover| popover.is_visible());
            let keys = keys_shown(has_strip, narrow, hover.get(), focus_in.get(), open);
            end.set_visible_child_name(if keys { "keys" } else { "time" });
        })
    };
    let motion = gtk::EventControllerMotion::new();
    motion.connect_enter({
        let (hover, sync) = (Rc::clone(&hover), Rc::clone(&sync));
        move |_, _, _| {
            hover.set(true);
            sync();
        }
    });
    motion.connect_leave({
        let (hover, sync) = (Rc::clone(&hover), Rc::clone(&sync));
        move |_| {
            hover.set(false);
            sync();
        }
    });
    card.add_controller(motion);
    let focus = gtk::EventControllerFocus::new();
    focus.connect_contains_focus_notify({
        let (focus_in, sync) = (Rc::clone(&focus_in), Rc::clone(&sync));
        move |focus| {
            focus_in.set(focus.contains_focus());
            sync();
        }
    });
    card.add_controller(focus);
    popover.connect_visible_notify({
        let sync = Rc::clone(&sync);
        move |_| sync()
    });

    // Keyboard: on the row itself (not while typing a reply), Delete,
    // Backspace or E dismisses it, Enter or R opens the reply and Space
    // shows all the words.
    let keys = gtk::EventControllerKey::new();
    {
        let card_weak = card.downgrade();
        let (reply, dismiss) = (Rc::clone(&reply), Rc::clone(&dismiss));
        keys.connect_key_pressed(move |_, key, _, state| {
            if !card_weak.upgrade().is_some_and(|card| card.is_focus()) {
                return glib::Propagation::Proceed;
            }
            match row_key(key, state, clearable, replies) {
                Some(RowKey::Dismiss) => dismiss(),
                Some(RowKey::Reply) => reply(),
                Some(RowKey::Toggle) => toggle(),
                None => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        });
    }
    card.add_controller(keys);
    card.append(&top);
    card.append(&revealer);
    Card {
        id: notification.id.clone(),
        key,
        widget: card,
        when,
        entry,
        revealer,
        reply_id,
        ready,
        gated,
    }
}

/// The row of the phone's own actions ("Mark as read") under the reply
/// entry: made on first use, the last child of `below`.
fn below_actions(below: &gtk::Box) -> gtk::FlowBox {
    if let Some(row) = below
        .last_child()
        .and_downcast::<gtk::FlowBox>()
        .filter(|row| row.has_css_class("dl-note-actions"))
    {
        return row;
    }
    // The device's own actions wrap onto a second line on a narrow page.
    let row = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .column_spacing(8)
        .row_spacing(8)
        .homogeneous(false)
        .halign(gtk::Align::Start)
        .css_classes(["dl-note-actions"])
        .build();
    below.append(&row);
    row
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_list_with_the_phone_connected_points_at_notification_access() {
        assert!(
            empty_line("Pixel", true, None).contains("notification access in DeskLink on Pixel")
        );
        assert!(!empty_line("Pixel", false, None).contains("access"));
        // The phone said so: it is the answer, connected or not.
        assert!(empty_line("Pixel", true, Some(false)).starts_with("Turn on notification access"));
        assert!(!empty_line("Pixel", true, Some(true)).starts_with("Turn on"));
    }

    /// Every widget under `root`, depth first.
    fn descendants(root: &gtk::Widget) -> Vec<gtk::Widget> {
        let mut found = vec![root.clone()];
        let mut child = root.first_child();
        while let Some(next) = child {
            found.extend(descendants(&next));
            child = next.next_sibling();
        }
        found
    }

    /// A long title is cut at the row's edge (the whole of it is the tooltip
    /// and the row's accessible name) rather than pushing the time and the
    /// menu away, the end slot is the one `apply_layout` sizes (`note-end`),
    /// and each icon-only button has a name. (Needs a display.)
    #[test]
    fn a_row_cuts_a_long_title_and_names_its_buttons() {
        crate::test_display::run(|| {
            let (daemon, _commands) = DaemonHandle::detached();
            let notification = DeviceNotification {
                id: "1".into(),
                app_name: "Signal".into(),
                title: "A rather long title that has to go somewhere on a narrow page".into(),
                text: "Are you deploying today?".into(),
                ticker: String::new(),
                is_clearable: true,
                request_reply_id: Some("r1".into()),
                actions: vec!["Snooze".into()],
                silent: false,
                time: 0,
                app_icon: None,
            };
            let card = build_card(&daemon, "phone", &notification, "k".into());
            let widgets = descendants(card.widget.upcast_ref());
            let title = widgets
                .iter()
                .filter_map(|w| w.downcast_ref::<gtk::Label>())
                .find(|label| label.label().contains("A rather long title"))
                .expect("the title");
            assert_eq!(title.ellipsize(), gtk::pango::EllipsizeMode::End);
            assert!(title.has_tooltip(), "the whole title when it is cut");
            assert!(widgets.iter().any(|w| w.widget_name() == "note-end"));
            for button in widgets
                .iter()
                .filter_map(|w| w.downcast_ref::<gtk::Button>())
                // The menu button's own face is named on the menu button.
                .filter(|b| !b.parent().is_some_and(|p| p.is::<gtk::MenuButton>()))
            {
                assert!(
                    button.label().is_some()
                        || button.tooltip_text().is_some()
                        || button.child().is_some_and(|c| !descendants(&c)
                            .iter()
                            .filter_map(|w| w.downcast_ref::<gtk::Label>())
                            .all(|l| l.label().is_empty())),
                    "a button with a name"
                );
            }
            let mut names: Vec<String> = widgets
                .iter()
                .filter_map(|w| w.downcast_ref::<gtk::Button>())
                .filter_map(|b| b.tooltip_text())
                .map(|name| name.to_string())
                .collect();
            names.sort();
            // Dismiss is also on the card itself, beside the reply field.
            assert_eq!(
                names,
                ["Dismiss (E)", "Dismiss (E)", "Reply (R)", "Send reply"]
            );
            let menu = widgets
                .iter()
                .find_map(|w| w.downcast_ref::<gtk::MenuButton>())
                .expect("the ... menu");
            assert_eq!(menu.tooltip_text().as_deref(), Some("More actions"));
        });
    }

    /// A WhatsApp-like message of many short paragraphs is one paragraph on
    /// the card: Pango caps lines per paragraph, so ten paragraphs of one line
    /// each were never cut.
    #[test]
    fn a_multi_paragraph_message_becomes_one_paragraph() {
        let said = "⏳ Just a few hours left!\n\nChoose from our 4 prompts:\n\
                    ♦ The Feeling of Home 🏡\n♦ The Last Train\r\n\n\n  Happy   writing! ✍️\n";
        assert_eq!(
            one_paragraph(said),
            "⏳ Just a few hours left! Choose from our 4 prompts: ♦ The Feeling of Home 🏡 \
             ♦ The Last Train Happy writing! ✍️"
        );
        assert_eq!(one_paragraph("  \n\t "), "");
        assert_eq!(one_paragraph("one"), "one");
    }

    fn whatsapp() -> DeviceNotification {
        DeviceNotification {
            id: "4".into(),
            app_name: "WhatsApp".into(),
            title: "Writers' Circle".into(),
            text: "Line one\n\nLine two\nLine three\n\nLine four\nLine five".into(),
            ticker: String::new(),
            is_clearable: true,
            request_reply_id: Some("r4".into()),
            actions: vec!["Mark as read".into(), "Mute".into()],
            silent: false,
            time: 0,
            app_icon: None,
        }
    }

    /// What the header's Clear button says.
    fn clear_words(button: &gtk::Button) -> String {
        button
            .label()
            .map(|label| label.to_string())
            .unwrap_or_default()
    }

    /// The labels of the buttons under `root`, in tree order.
    fn button_words(root: &gtk::Widget) -> Vec<String> {
        descendants(root)
            .iter()
            .filter(|w| w.is::<gtk::Button>())
            .map(|button| {
                descendants(button)
                    .iter()
                    .filter_map(|w| w.downcast_ref::<gtk::Label>())
                    .map(|l| l.label().to_string())
                    .next()
                    .unwrap_or_default()
            })
            .collect()
    }

    /// The words are one paragraph capped at two lines (the whole text in the
    /// row's accessible label and shown by "Show all", a click or Space);
    /// Reply and Dismiss are in the end slot beside the time, the phone's
    /// own actions and the reply entry are under the words once the row
    /// opens, and the "..." menu lists every one of them with the keys.
    /// (Needs a display.)
    #[test]
    fn the_row_caps_its_words_and_opens_to_show_them_all() {
        crate::test_display::run(|| {
            let (daemon, _commands) = DaemonHandle::detached();
            let card = build_card(&daemon, "phone", &whatsapp(), "k".into());
            let widgets = descendants(card.widget.upcast_ref());
            let said = widgets
                .iter()
                .filter_map(|w| w.downcast_ref::<gtk::Label>())
                .find(|label| label.label().starts_with("Line one"))
                .expect("the words");
            assert_eq!(
                said.label(),
                "Line one Line two Line three Line four Line five"
            );
            assert_eq!((said.lines(), ROW_LINES), (2, 2));
            assert_eq!(said.ellipsize(), gtk::pango::EllipsizeMode::End);
            assert!(said.wraps());
            assert!(
                card.revealer.reveals_child(),
                "a card that takes a reply shows its field at once"
            );

            // The end slot: the time, or Reply and Dismiss with their keys.
            let end = widgets
                .iter()
                .find(|w| w.widget_name() == "note-end")
                .and_then(|w| w.downcast_ref::<gtk::Stack>())
                .expect("the end slot");
            assert!(end.is_hhomogeneous(), "room kept for the keys");
            assert_eq!(end.visible_child_name().as_deref(), Some("time"));
            let keys = end.child_by_name("keys").expect("Reply and Dismiss");
            assert_eq!(button_words(&keys), ["Reply", "Dismiss"]);
            let kbds: Vec<String> = descendants(&keys)
                .iter()
                .filter_map(|w| w.downcast_ref::<gtk::Label>())
                .filter(|l| l.has_css_class("dl-kbd"))
                .map(|l| l.label().to_string())
                .collect();
            assert_eq!(kbds, ["R", "E"]);

            // The phone's own actions are under the words, in the part that opens.
            let actions = widgets
                .iter()
                .find(|w| w.has_css_class("dl-note-actions"))
                .expect("the device's actions");
            assert_eq!(button_words(actions), ["Mark as read", "Mute"]);
            assert!(actions.is_ancestor(&card.revealer));
            assert!(card.entry.is_ancestor(&card.revealer));

            // The menu: the same things and Show all, each with its key.
            let menu = widgets
                .iter()
                .find_map(|w| w.downcast_ref::<gtk::MenuButton>())
                .expect("the menu");
            let items = menu.popover().and_then(|p| p.child()).expect("its lines");
            assert_eq!(
                button_words(&items),
                ["Reply", "Mark as read", "Mute", "Dismiss", "Show all"]
            );

            // "Show all" opens the row: all the words, then the entry and the actions.
            let show_all = descendants(&items)
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Button>().ok())
                .last()
                .unwrap();
            show_all.emit_clicked();
            assert_eq!(said.lines(), -1);
            assert!(said.label().starts_with("Line one\n\nLine two"));
            assert!(card.revealer.reveals_child());
            show_all.emit_clicked();
            assert_eq!(said.lines(), 2, "and folds again");
            // The reply field stays: it is part of the card.
            assert!(card.revealer.reveals_child());
        });
    }

    /// A row with nothing to do beside it has no Reply and Dismiss, no
    /// part to open, and a menu that only shows all of it. (Needs a display.)
    #[test]
    fn a_row_without_buttons_has_only_show_all() {
        crate::test_display::run(|| {
            let (daemon, _commands) = DaemonHandle::detached();
            let mut plain = whatsapp();
            plain.actions.clear();
            plain.request_reply_id = None;
            plain.is_clearable = false;
            let card = build_card(&daemon, "phone", &plain, "k".into());
            let widgets = descendants(card.widget.upcast_ref());
            let end = widgets
                .iter()
                .find(|w| w.widget_name() == "note-end")
                .and_then(|w| w.downcast_ref::<gtk::Stack>())
                .unwrap();
            assert!(end.child_by_name("keys").is_none());
            assert!(card.revealer.child().is_none());
            assert!(!widgets.iter().any(|w| w.has_css_class("dl-note-actions")));
            let menu = widgets
                .iter()
                .find_map(|w| w.downcast_ref::<gtk::MenuButton>())
                .unwrap();
            let items = menu.popover().and_then(|p| p.child()).unwrap();
            assert_eq!(button_words(&items), ["Show all"]);
        });
    }

    /// Reply and Dismiss show where the time is while the pointer is over the
    /// row, and the time comes back when it leaves. (Needs a display.)
    #[test]
    fn the_pointer_over_a_row_shows_its_keys() {
        crate::test_display::run(|| {
            let (daemon, _commands) = DaemonHandle::detached();
            let card = build_card(&daemon, "phone", &whatsapp(), "k".into());
            let end = descendants(card.widget.upcast_ref())
                .into_iter()
                .find(|w| w.widget_name() == "note-end")
                .and_then(|w| w.downcast::<gtk::Stack>().ok())
                .unwrap();
            let motion = card
                .widget
                .observe_controllers()
                .into_iter()
                .filter_map(|c| c.ok())
                .find_map(|c| c.downcast::<gtk::EventControllerMotion>().ok())
                .expect("a motion controller");
            assert_eq!(end.visible_child_name().as_deref(), Some("time"));
            motion.emit_by_name::<()>("enter", &[&10.0f64, &10.0f64]);
            assert_eq!(end.visible_child_name().as_deref(), Some("keys"));
            motion.emit_by_name::<()>("leave", &[]);
            assert_eq!(end.visible_child_name().as_deref(), Some("time"));
        });
    }

    /// Dismiss can be asked again (a phone that kept the notification does
    /// not leave the row dead). (Needs a display.)
    #[test]
    fn dismiss_works_again_when_the_phone_kept_the_notification() {
        crate::test_display::run(|| {
            let (daemon, commands) = DaemonHandle::detached();
            let card = build_card(&daemon, "phone", &whatsapp(), "k".into());
            let dismiss = descendants(card.widget.upcast_ref())
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Button>().ok())
                .find(|b| b.tooltip_text().as_deref() == Some("Dismiss (E)"))
                .unwrap();
            dismiss.emit_clicked();
            dismiss.emit_clicked();
            let mut sent = 0;
            while let Ok(DaemonCommand::DismissNotification(_, id)) = commands.try_recv() {
                assert_eq!(id, "4");
                sent += 1;
            }
            assert_eq!(sent, 2);
        });
    }

    /// Letters and Backspace typed in the reply entry (or on a button) are
    /// text, not commands: only the row itself has the keys. (Needs a display.)
    #[test]
    fn keys_typed_in_the_reply_entry_do_not_dismiss_or_reply() {
        use gtk::gdk::{Key, ModifierType};
        crate::test_display::run(|| {
            let (daemon, commands) = DaemonHandle::detached();
            let card = build_card(&daemon, "phone", &whatsapp(), "k".into());
            let window = gtk::Window::new();
            window.set_child(Some(&card.widget));
            window.present();
            let controller = card
                .widget
                .observe_controllers()
                .into_iter()
                .filter_map(|c| c.ok())
                .find_map(|c| c.downcast::<gtk::EventControllerKey>().ok())
                .expect("the row's key controller");
            let press = |key: Key| {
                controller
                    .emit_by_name::<bool>("key-pressed", &[&key, &0u32, &ModifierType::empty()])
            };
            // On the row: E dismisses.
            card.widget.grab_focus();
            assert!(card.widget.is_focus());
            assert!(press(Key::e));
            assert!(matches!(
                commands.try_recv(),
                Ok(DaemonCommand::DismissNotification(..))
            ));
            // In the entry: nothing is handled, nothing is sent.
            card.revealer.set_reveal_child(true);
            card.entry.grab_focus();
            assert!(!card.widget.is_focus());
            for key in [
                Key::BackSpace,
                Key::Delete,
                Key::e,
                Key::E,
                Key::r,
                Key::R,
                Key::Return,
            ] {
                assert!(!press(key), "{key:?} is the entry's");
            }
            assert!(commands.try_recv().is_err());
            window.destroy();
        });
    }

    /// The keys, literally: E, Delete and Backspace dismiss, R and Enter
    /// reply, Space opens; each only where the row can do it, and never with
    /// Ctrl or Alt held.
    #[test]
    fn a_focused_row_takes_its_keys() {
        use gtk::gdk::{Key, ModifierType as Mod};
        let none = Mod::empty();
        for key in [Key::e, Key::E, Key::Delete, Key::BackSpace] {
            assert_eq!(row_key(key, none, true, true), Some(RowKey::Dismiss));
            assert_eq!(row_key(key, none, false, true), None, "not clearable");
        }
        for key in [Key::r, Key::R, Key::Return, Key::KP_Enter] {
            assert_eq!(row_key(key, none, true, true), Some(RowKey::Reply));
            assert_eq!(row_key(key, none, true, false), None, "no reply to send");
        }
        assert_eq!(
            row_key(Key::space, none, false, false),
            Some(RowKey::Toggle)
        );
        assert_eq!(row_key(Key::x, none, true, true), None);
        assert_eq!(row_key(Key::e, Mod::CONTROL_MASK, true, true), None);
        assert_eq!(row_key(Key::r, Mod::ALT_MASK, true, true), None);
    }

    /// The keys take the time's place for the pointer, focus or an open menu
    /// (each alone is enough), not without Reply or Dismiss and not on a
    /// narrow window.
    #[test]
    fn the_keys_replace_the_time_when_they_can() {
        assert!(!keys_shown(true, false, false, false, false));
        assert!(keys_shown(true, false, true, false, false));
        assert!(keys_shown(true, false, false, true, false));
        assert!(keys_shown(true, false, false, false, true));
        assert!(
            !keys_shown(false, false, true, true, true),
            "nothing to show"
        );
        assert!(
            !keys_shown(true, true, true, true, true),
            "narrow: the menu"
        );
    }

    /// An app keeps its look: a glyph for its kind and a tint of its own, so
    /// two chat apps still tell apart.
    #[test]
    fn each_app_has_a_glyph_for_its_kind_and_a_tint_of_its_own() {
        assert_eq!(look("WhatsApp").0, "desklink-chat-symbolic");
        assert_eq!(look("Signal").0, "desklink-chat-symbolic");
        assert_eq!(look("Gmail").0, "desklink-mail-symbolic");
        assert_eq!(look("App Market").0, "desklink-store-symbolic");
        assert_eq!(look("Phone").0, "desklink-call-symbolic");
        assert_eq!(look("Google Calendar").0, "desklink-schedule-symbolic");
        assert_eq!(look("Toaster").0, "desklink-notifications-symbolic");
        assert_ne!(look("WhatsApp").1, look("Signal").1);
        assert_eq!(look("WhatsApp"), look("whatsapp"), "the same every time");
    }

    #[test]
    fn private_notifications_and_group_buttons_have_plain_words() {
        assert!(is_hidden_content("Sensitive notification content hidden"));
        assert!(!is_hidden_content("Dear all, warm greetings"));
        assert_eq!(group_clear_words("WhatsApp"), "Clear WhatsApp");
    }

    #[test]
    fn the_count_says_how_many_are_hidden_here() {
        assert_eq!(hidden_words(0), "Hidden on this computer");
        assert_eq!(hidden_words(3), "3 hidden on this computer");
    }

    /// The phone away: the list says why, in words, and Reply, Dismiss and
    /// the phone's own actions are off while reading (the menu's Show all)
    /// still works; with it back they work again. (Needs a display.)
    #[test]
    fn the_phone_away_turns_replies_off_with_the_reason() {
        crate::test_display::run(|| {
            let resources = crate::load_resources().expect("the bundled resources");
            gtk::gio::resources_register(&resources);
            let app = adw::Application::builder()
                .application_id("derx06.desklink.com.test")
                .build();
            let window = super::super::DesklinkWindow::new(&app);
            let (daemon, commands) = DaemonHandle::detached();
            window.set_daemon(daemon.clone());
            let mut device = super::super::debug_fake_device("unreachable", "Pixel 9");
            device.notifications = vec![one("1", "Signal", true)];
            let page = Page::new(&window);
            page.update(&window, &daemon, &device);
            assert!(page.offline.root.is_visible());
            assert_eq!(page.offline.title.label(), "Pixel 9 is offline");
            assert_eq!(
                page.offline.detail.label(),
                "Reply and Dismiss work again once Pixel 9 is back."
            );
            assert!(page.offline.root.has_css_class("dl-banner"));
            let cards = page.cards.borrow();
            let card = &cards[0];
            assert!(!card.ready.get());
            assert!(card.gated.iter().all(|w| !w.is_sensitive()));
            // A click that gets through does nothing.
            let dismiss = descendants(card.widget.upcast_ref())
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Button>().ok())
                .find(|b| b.tooltip_text().as_deref() == Some("Dismiss (E)"))
                .unwrap();
            dismiss.emit_clicked();
            assert!(commands.try_recv().is_err(), "nothing is sent");
            drop(cards);
            // Back: the line goes, the row works.
            let back = super::super::debug_fake_device("paired", "Pixel 9");
            let mut back = back;
            back.id = device.id.clone();
            back.notifications = device.notifications.clone();
            page.update(&window, &daemon, &back);
            assert!(!page.offline.root.is_visible());
            let cards = page.cards.borrow();
            assert!(cards[0].ready.get());
            let dismiss = descendants(cards[0].widget.upcast_ref())
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Button>().ok())
                .find(|b| b.tooltip_text().as_deref() == Some("Dismiss (E)"))
                .unwrap();
            dismiss.emit_clicked();
            match commands.try_recv() {
                Ok(DaemonCommand::DismissNotification(device, id)) => {
                    assert_eq!(id, "1");
                    assert!(!device.is_empty());
                }
                other => panic!("expected the dismissal, got {other:?}"),
            }
        });
    }

    /// Reply opened and nothing typed yet, and the chat gets another message:
    /// its words show and the reply is still there to type in. The focus once
    /// moved to the row, where the first "e" of the answer dismissed the
    /// notification. (Needs a display.)
    #[test]
    fn a_new_message_does_not_take_an_opened_reply_away() {
        crate::test_display::run(|| {
            let resources = crate::load_resources().expect("the bundled resources");
            gtk::gio::resources_register(&resources);
            let app = adw::Application::builder()
                .application_id("derx06.desklink.com.test")
                .build();
            let window = super::super::DesklinkWindow::new(&app);
            let (daemon, _commands) = DaemonHandle::detached();
            window.set_daemon(daemon.clone());
            let mut device = super::super::debug_fake_device("paired", "Pixel 9");
            device.notifications = vec![whatsapp()];
            let page = Page::new(&window);
            page.update(&window, &daemon, &device);
            window.set_content(Some(&page.root));
            window.present();
            {
                let cards = page.cards.borrow();
                cards[0].revealer.set_reveal_child(true);
                assert!(cards[0].entry.grab_focus());
            }
            device.notifications[0].text = "And one more thing".into();
            page.update(&window, &daemon, &device);
            {
                let cards = page.cards.borrow();
                assert!(cards[0].key.contains("And one more thing"), "shown");
                assert!(cards[0].revealer.reveals_child());
                let focus = gtk::prelude::RootExt::focus(&window).expect("a focus");
                assert!(focus.is_ancestor(&cards[0].entry), "{focus:?}");
            }
            window.destroy();
        });
    }

    /// Nothing at all says "All quiet"; with no access on the
    /// phone the title is the fix; the filter and Clear all are for a list
    /// with something in it. (Needs a display.)
    #[test]
    fn the_empty_page_says_what_to_do() {
        crate::test_display::run(|| {
            let resources = crate::load_resources().expect("the bundled resources");
            gtk::gio::resources_register(&resources);
            let app = adw::Application::builder()
                .application_id("derx06.desklink.com.test")
                .build();
            let window = super::super::DesklinkWindow::new(&app);
            let (daemon, _commands) = DaemonHandle::detached();
            window.set_daemon(daemon.clone());
            let mut device = super::super::debug_fake_device("paired", "Pixel 9");
            device.notifications.clear();
            let page = Page::new(&window);
            page.update(&window, &daemon, &device);
            assert!(page.empty.root.is_visible());
            assert_eq!(page.empty.title.label(), "All quiet");
            assert!(!page.bar.is_visible() && !page.clear.is_visible());
            device.notification_access = Some(false);
            page.update(&window, &daemon, &device);
            assert_eq!(
                page.empty.title.label(),
                "Turn on notification access in DeskLink on Pixel 9"
            );
            device.notifications = vec![one("1", "Signal", true)];
            page.update(&window, &daemon, &device);
            assert!(!page.empty.root.is_visible());
            assert!(page.bar.is_visible() && page.clear.is_visible());
        });
    }

    #[test]
    fn the_heading_says_the_app_and_when() {
        let mut note = whatsapp();
        let now = glib::DateTime::from_local(2026, 11, 16, 12, 0, 0.0).ok();
        note.time = now.as_ref().unwrap().add_minutes(-2).unwrap().to_unix() * 1000;
        assert_eq!(
            heading_parts(&note, &now),
            (
                "Writers' Circle".to_string(),
                "WhatsApp · 2 min ago".to_string()
            )
        );
        note.time = 0;
        note.title.clear();
        assert_eq!(
            heading_parts(&note, &now),
            ("WhatsApp".to_string(), String::new())
        );
    }

    #[test]
    fn each_kind_of_app_has_a_glyph() {
        assert_eq!(app_icon("Signal"), "user-available-symbolic");
        assert_eq!(app_icon("Gmail"), "mail-unread-symbolic");
        assert_eq!(app_icon("Google Calendar"), "x-office-calendar-symbolic");
        assert_eq!(
            app_icon("Toaster"),
            "preferences-system-notifications-symbolic"
        );
    }

    /// A card kept while a reply is typed sends it under the id the phone has
    /// now, not the one it had when the card was built. (Needs a display.)
    #[test]
    fn a_reply_is_sent_under_the_newest_reply_id() {
        crate::test_display::run(|| {
            let (daemon, commands) = DaemonHandle::detached();
            let notification = DeviceNotification {
                id: "1".into(),
                app_name: "Signal".into(),
                title: "Mara".into(),
                text: "Are you deploying today?".into(),
                ticker: String::new(),
                is_clearable: true,
                request_reply_id: Some("r1".into()),
                actions: vec![],
                silent: false,
                time: 0,
                app_icon: None,
            };
            let card = build_card(&daemon, "phone", &notification, "k".into());
            card.entry.set_text("yes, at five");
            // The phone updated the notification: a new id.
            card.reply_id.replace(Some("r2".into()));
            card.entry.emit_activate();
            match commands.try_recv() {
                Ok(DaemonCommand::ReplyNotification(device, id, message)) => {
                    assert_eq!((device.as_str(), id.as_str()), ("phone", "r2"));
                    assert_eq!(message, "yes, at five");
                }
                other => panic!("expected the reply, got {other:?}"),
            }
            // No reply id any more: nothing is sent and the text stays.
            card.entry.set_text("late");
            card.reply_id.replace(None);
            card.entry.emit_activate();
            assert!(commands.try_recv().is_err());
            assert_eq!(card.entry.text(), "late");
        });
    }

    fn one(id: &str, app: &str, reply: bool) -> DeviceNotification {
        DeviceNotification {
            id: id.into(),
            app_name: app.into(),
            title: format!("Title {id}"),
            request_reply_id: reply.then(|| format!("r{id}")),
            actions: Vec::new(),
            ..whatsapp()
        }
    }

    /// Grouped by app, the app with the newest first, each app's own in the
    /// order they came (newest first); the filter decides what is grouped,
    /// and Clear all clears only that. An app with no name is "Other app".
    #[test]
    fn notifications_group_by_app_newest_app_first() {
        let mut list = vec![
            one("1", "Signal", true),
            one("2", "GitHub", false),
            one("3", "Signal", true),
            one("4", "Calendar", false),
            one("5", "", false),
        ];
        list[3].is_clearable = false;
        let groups = by_app(&list, Filter::All);
        let names: Vec<&str> = groups.iter().map(|(app, _)| app.as_str()).collect();
        assert_eq!(names, ["Signal", "GitHub", "Calendar", "Other app"]);
        assert_eq!(groups[0].1, ["1", "3"]);
        let replies = by_app(&list, Filter::CanReply);
        assert_eq!(
            replies,
            [("Signal".to_string(), vec!["1".to_string(), "3".to_string()])]
        );
        assert!(Filter::Other.shows(&list[1]) && !Filter::Other.shows(&list[0]));
        assert!(list.iter().all(|n| Filter::All.shows(n)));
        assert_eq!(
            to_clear(&list, Filter::CanReply),
            ["1", "3"],
            "not the hidden ones"
        );
        assert_eq!(
            to_clear(&list, Filter::Other),
            ["2", "5"],
            "not one the device keeps"
        );
        assert_eq!(to_clear(&list, Filter::All), ["1", "2", "3", "5"]);
    }

    /// On the page: a heading before an app's cards when it has more than one
    /// shown ("Signal · 2"), none over a lone card (it names its app); the
    /// filter hides the rest and the counts follow it; filtering to nothing
    /// shows the empty state saying so. (Needs a display.)
    #[test]
    fn the_page_shows_app_headings_and_filters() {
        crate::test_display::run(|| {
            let resources = crate::load_resources().expect("the bundled resources");
            gtk::gio::resources_register(&resources);
            let app = adw::Application::builder()
                .application_id("derx06.desklink.com.test")
                .build();
            let window = super::super::DesklinkWindow::new(&app);
            let (daemon, _commands) = DaemonHandle::detached();
            window.set_daemon(daemon.clone());
            let mut device = super::super::debug_fake_device("paired", "Pixel 9");
            device.notifications = vec![
                one("1", "Signal", true),
                one("2", "GitHub", false),
                one("3", "Signal", true),
                one("6", "Signal", false),
            ];
            let page = Page::new(&window);
            let order = |page: &Page| {
                let mut out = Vec::new();
                let mut child = page.list.first_child();
                while let Some(widget) = child {
                    if widget.is_visible() {
                        // A header row: its name and count pill.
                        out.push(if widget.has_css_class("dl-group-head") {
                            let labels: Vec<String> = descendants(&widget)
                                .into_iter()
                                .filter(|w| {
                                    w.has_css_class("dl-group-name")
                                        || w.has_css_class("dl-group-count")
                                })
                                .filter_map(|w| w.downcast::<gtk::Label>().ok())
                                .map(|l| l.label().to_string())
                                .collect();
                            labels.join(" · ")
                        } else {
                            "card".to_string()
                        });
                    }
                    child = widget.next_sibling();
                }
                out
            };
            page.update(&window, &daemon, &device);
            assert_eq!(order(&page), ["Signal · 3", "card", "card", "card", "card"]);
            assert_eq!(page.count.label(), "FROM PIXEL 9 · 4 NEW");
            page.filter.set(Filter::CanReply);
            page.update(&window, &daemon, &device);
            assert_eq!(
                order(&page),
                ["Signal · 2", "card", "card"],
                "counts what shows"
            );
            assert_eq!(page.count.label(), "FROM PIXEL 9 · 2 OF 4 NEW");
            assert_eq!(clear_words(&page.clear), "Clear these");
            page.filter.set(Filter::Other);
            page.update(&window, &daemon, &device);
            assert_eq!(order(&page), ["card", "card"], "lone cards, no headings");
            // Nothing can be replied to: the empty state says so.
            device
                .notifications
                .retain(|n| n.request_reply_id.is_none());
            page.filter.set(Filter::CanReply);
            page.update(&window, &daemon, &device);
            assert!(order(&page).is_empty());
            assert!(page.empty.root.is_visible());
            assert_eq!(page.empty.title.label(), "Nothing to reply to");
            page.filter.set(Filter::All);
            page.update(&window, &daemon, &device);
            assert!(!page.empty.root.is_visible());
            assert_eq!(clear_words(&page.clear), "Clear all");
        });
    }
}
