//! The Preferences page, for the selected phone and this computer: Access,
//! Connection, Appearance and Desktop integration, and Unpair. With no phone paired yet the
//! computer-wide part is offered as a dialog instead.
//!
//! Layout: this file holds the live switches, the pages and their navigation,
//! the shared row helpers (icons, markup) and what the rest of the window uses;
//! `groups` builds a page's groups from `computer_rows` and `phone_rows`, and
//! `search` lists every row's words for finding a setting. No cycles.

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gio, glib};

use super::ui_kit::{self, ButtonKind, Tone};
use super::DesklinkWindow;
use crate::device_links::config::AppSettings;
use crate::device_links::daemon::{DaemonCommand, DaemonHandle};
use crate::device_links::device::DeviceView;
use crate::device_links::relay_link::RELAY_ENABLED;
use crate::present::settings;

mod appearance;
mod computer_rows;
mod groups;
mod phone_rows;
mod search;
mod your_devices;
use appearance::tabs;
pub(in crate::window) use appearance::{accent_row, appearance_row, live_preview};
use computer_rows::*;
use groups::*;
pub(crate) use phone_rows::ask_remove;
use phone_rows::*;
use search::*;

// What the rest of the window uses (everything else stays inside).
/// Repaints the style cards and swatches (the debug `accent` verb).
#[cfg(debug_assertions)]
pub(in crate::window) use appearance::{choose_accent, choose_system_look, choose_theme};
pub(crate) use groups::show_dialog;
pub(super) use phone_rows::approve_remote_control;
#[cfg(test)]
pub(super) use settings::{fits, SYNONYMS};
pub(super) use settings::{GROUPS, ROWS};

/// A switch that follows a setting a phone can also change, and the setting's
/// key. Synced in place each refresh: rebuilding the page would move focus.
type LiveSwitch = (glib::WeakRef<adw::SwitchRow>, &'static str);

thread_local! {
    static LIVE: std::cell::RefCell<Vec<LiveSwitch>> = const { std::cell::RefCell::new(Vec::new()) };
}

thread_local! {
    /// Set while [`sync_live`] moves a switch to what a phone set: the move
    /// is not the person's click and must not be sent back.
    static SYNCING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A followed switch's handler: runs for a click, not for [`sync_live`].
fn toggled(row: &adw::SwitchRow, handler: impl Fn(&adw::SwitchRow) + 'static) {
    row.connect_active_notify(move |row| {
        if !SYNCING.with(|syncing| syncing.get()) {
            handler(row);
        }
    });
}

fn follow(row: &adw::SwitchRow, key: &'static str) {
    LIVE.with(|live| live.borrow_mut().push((row.downgrade(), key)));
}

/// A row that is not a switch, with its words from `present::settings`.
fn said_row(key: &str, phone: &str) -> adw::ActionRow {
    let said = settings::said(key, phone);
    let row = adw::ActionRow::builder()
        .title(esc(&said.title))
        .subtitle(esc(&said.line))
        .build();
    with_icon(&row, said.icon);
    row
}

/// A [`said_row`] that leads somewhere when it is pressed.
fn link_row(key: &str) -> adw::ActionRow {
    let row = said_row(key, "");
    row.set_activatable(true);
    row.add_suffix(
        &gtk::Image::builder()
            .icon_name("desklink-chevron-right-symbolic")
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build(),
    );
    row
}

/// The setting `key` of `present::settings`, as a switch that follows it.
fn switch_row(
    daemon: &DaemonHandle,
    settings: &AppSettings,
    device: Option<&DeviceView>,
    key: &'static str,
) -> adw::SwitchRow {
    let shown = settings::switch(key, settings, device).expect("a key of present::settings");
    let row = adw::SwitchRow::builder()
        .title(esc(&shown.title))
        .subtitle(esc(&shown.line))
        .subtitle_lines(0)
        .active(shown.on)
        .sensitive(!shown.blocked)
        .build();
    with_icon(&row, shown.icon);
    row.update_property(&[gtk::accessible::Property::Description(&shown.line)]);
    let (daemon, id) = (
        daemon.clone(),
        device.map(|device| device.id.clone()).unwrap_or_default(),
    );
    toggled(&row, move |row| {
        if let Some(command) = settings::command(key, &id, row.is_active()) {
            daemon.send(command);
        }
    });
    follow(&row, key);
    row
}

/// Shows changes made from a phone (or anywhere) on the open switches.
fn sync_live(device_id: &str) {
    let app = crate::device_links::config::app_settings();
    LIVE.with(|live| {
        live.borrow_mut().retain(|(row, key)| {
            let Some(row) = row.upgrade() else {
                return false;
            };
            let value = settings::is_on(key, &app, device_id);
            if row.is_active() != value {
                SYNCING.with(|syncing| syncing.set(true));
                row.set_active(value);
                SYNCING.with(|syncing| syncing.set(false));
            }
            true
        })
    });
}

pub(in crate::window) use your_devices::offers_failed;

pub(super) fn update(win: &DesklinkWindow, daemon: &DaemonHandle, device: &DeviceView) {
    sync_live(&device.id);
    let approving = win.imp().approving.borrow().contains(&device.id);
    if !win.page_changed("settings", page_key(daemon, device, approving)) {
        return;
    }
    let settings = crate::device_links::config::app_settings();
    let glide_status = crate::device_links::glide::status();
    LIVE.with(|live| live.borrow_mut().clear());
    // The page scrolls in a scroller of its own, beside the side list: the
    // list stays where it is while the page moves (the window's own scroller
    // has nothing to scroll then: the split is exactly its height).
    let kept = INNER.with(|slot| slot.borrow().upgrade().map(|s| s.vadjustment().value()));
    let inner = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(false)
        .vexpand(true)
        .hexpand(true)
        .build();
    let view = build_view(
        Some(inner.vadjustment()),
        daemon,
        &settings,
        device,
        &glide_status,
        approving,
    );
    // On a big window the pages are listed beside the open one
    // (`apply_layout` shows the list); the page keeps its 720 px measure.
    inner.set_child(Some(
        &adw::Clamp::builder()
            .maximum_size(super::ui_kit::page_frame::SETTINGS_CONTENT)
            .tightening_threshold(super::ui_kit::page_frame::SETTINGS_CONTENT)
            .hexpand(true)
            .child(&view.root)
            .build(),
    ));
    INNER.with(|slot| slot.replace(inner.downgrade()));
    if let Some(value) = kept {
        // After the page is laid out, or the offset would be clamped.
        let adjustment = inner.vadjustment();
        adjustment.set_value(value);
        glib::idle_add_local_once(move || adjustment.set_value(value));
    }
    // The 24 px between the list and the page is the divider's grab zone
    // with 8 px either side.
    let split = gtk::Box::builder().spacing(8).vexpand(true).build();
    let side = side_list(&view.root);
    // The list and the page together, centred: not the list at the far
    // left and the page in the middle of what is left.
    let clamp = adw::Clamp::builder()
        .maximum_size(super::ui_kit::page_frame::settings_group_width(260))
        .tightening_threshold(super::ui_kit::page_frame::settings_group_width(260))
        .vexpand(true)
        .child(&split)
        .build();
    let handle = {
        let (box_width, weak_side, clamp) =
            (split.downgrade(), side.downgrade(), clamp.downgrade());
        super::ui_kit::split::inline(
            &super::ui_kit::split::SETTINGS,
            &side,
            move || box_width.upgrade().map_or(0, |b| b.width()),
            move |width| {
                if let (Some(side), Some(clamp)) = (weak_side.upgrade(), clamp.upgrade()) {
                    side.set_width_request(width);
                    let group = super::ui_kit::page_frame::settings_group_width(width);
                    clamp.set_maximum_size(group);
                    clamp.set_tightening_threshold(group);
                }
            },
        )
    };
    split.append(&side);
    split.append(&handle);
    split.append(&inner);
    win.replace_body("settings", &clamp);
}

/// What the rows show that their switches cannot show by themselves: when it
/// changes, the page (or the dialog) is drawn again.
fn page_key(daemon: &DaemonHandle, device: &DeviceView, approving: bool) -> String {
    let approved = crate::device_links::config::remote_desktop_token(&device.id).is_some();
    // Only what the switches cannot show by themselves: a switch the user
    // just flipped already says so, and redrawing would move focus.
    let settings = crate::device_links::config::app_settings();
    // Glide's availability and problem; its switch and edge update in place.
    let glide_status = crate::device_links::glide::status();
    let needs = super::requirements::missing(&super::requirements::Facts::now(Some(device)));
    serde_json::to_string(&(
        super::requirements::key(&needs),
        format!(
            "{:?}{:?}{}{}{:?}{}{}",
            glide_status.availability,
            glide_status.problem,
            glide_status.asking,
            glide_status.can_ask_again,
            glide_status.ready,
            crate::device_links::glide::phone_needs_service(&device.id),
            device.feature_transport_ready
        ),
        // The phone's "allowed" report changes the glide row's words.
        crate::device_links::glide::phone_allows(&device.id),
        crate::device_links::glide::phone_locked(&device.id),
        // Every feature only the phone can turn on, and its ask.
        format!(
            "{:?}{:?}",
            crate::device_links::glide::phone_ask(&device.id),
            super::requirements::PhoneFacts::from_device(device).steps
        ),
        &device.id,
        &device.name,
        approving,
        approved,
        device.terminal_access,
        // The overview's lines ride with the top bar's.
        (
            top_bar_key(),
            (0..5)
                .map(|index| settings::section_status(index, &settings, device, &glide_status))
                .collect::<Vec<_>>(),
            connection_line(device),
        ),
        settings.forward_notifications,
        &settings.forward_apps,
        crate::device_links::desk_notifications::seen_apps(),
        (
            settings.desk_mic_to_phone,
            settings.session_password.is_some(),
        ),
        // The per-device choices and the "Your devices" lines (no round
        // trip: it changes with every reading).
        (
            &settings.peer_prefs,
            your_devices::signature(daemon),
            crate::device_links::folders::bucket_on(&device.id),
        ),
    ))
    .unwrap_or_default()
}

/// Hides an `AdwPreferencesGroup`'s heading box (title and description),
/// the first child of its content box.
fn hide_group_header(group: &adw::PreferencesGroup) {
    if let Some(header) = group.first_child().and_then(|inner| inner.first_child()) {
        header.set_visible(false);
    }
}

/// The phone and how it is reached, as the top of the overview says it.
fn connection_line(device: &DeviceView) -> String {
    use crate::device_links::device::DeviceStatus;
    if super::unavailable_reason(device).is_none() {
        "Connected".to_string()
    } else if device.status == DeviceStatus::Paired && device.quiet {
        "Checking connection…".to_string()
    } else if device.status == DeviceStatus::Paired {
        "Connecting…".to_string()
    } else {
        "Offline".to_string()
    }
}

/// The overview's top: the phone these settings are for, whether it is
/// reachable, and what is left to set up.
fn overview_header(device: &DeviceView, to_set_up: usize) -> gtk::Box {
    let header = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(2)
        .build();
    header.append(&super::wrapped(&device.name, &["dl-card-title"]));
    let mut line = connection_line(device);
    if to_set_up > 0 {
        line.push_str(&format!(" · {to_set_up} to set up"));
    }
    header.append(&super::wrapped(&line, &["dl-secondary"]));
    header.append(&super::wrapped(
        "Changes apply right away.",
        &["dl-secondary"],
    ));
    header
}

/// A section's card on the overview: a one-row list (glyph, name, a line of
/// status, a chevron); activating it opens the section.
fn overview_card(icon: &str, title: &str, status: &str) -> (gtk::ListBox, adw::ActionRow) {
    let row = ui_kit::list_row(icon, Tone::Neutral, title, Some(status));
    row.set_activatable(true);
    row.add_suffix(
        &gtk::Image::builder()
            .icon_name("desklink-chevron-right-symbolic")
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build(),
    );
    (ui_kit::row_group(std::slice::from_ref(&row)), row)
}

/// The pages of Settings as a side list, for a big window: choosing one
/// opens it beside the list (Back still leads to the full list). Follows the
/// page open in `nav`.
fn side_list(nav: &adw::NavigationView) -> gtk::Widget {
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::Single)
        .css_classes(["navigation-sidebar", "dl-settings-nav"])
        .build();
    list.update_property(&[gtk::accessible::Property::Label("Settings pages")]);
    // The row for the full list (Setup, quick switches, search results) comes
    // first, so some row is always the one open.
    let mut entries = vec![("list".to_string(), "desklink-settings-symbolic", "Overview")];
    entries.extend(
        PAGES
            .iter()
            .map(|(index, icon, _)| (tag(*index), *icon, GROUPS[*index])),
    );
    for (name, icon, title) in entries {
        let line = gtk::Box::builder().spacing(12).build();
        line.append(
            &gtk::Image::builder()
                .icon_name(icon)
                .accessible_role(gtk::AccessibleRole::Presentation)
                .build(),
        );
        line.append(
            &gtk::Label::builder()
                .label(title)
                .xalign(0.0)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .css_classes(["nav-label"])
                .build(),
        );
        let row = gtk::ListBoxRow::builder().child(&line).build();
        row.set_widget_name(&name);
        row.update_property(&[gtk::accessible::Property::Label(title)]);
        list.append(&row);
    }
    // The page open is the row marked, and the row marked is the page open:
    // arrowing to a row opens it (as the main sidebar does), and a page opened
    // another way marks its row without opening anything again.
    let syncing = std::rc::Rc::new(std::cell::Cell::new(false));
    {
        let (nav, syncing) = (nav.downgrade(), syncing.clone());
        list.connect_row_selected(move |_, row| {
            let (Some(nav), Some(row)) = (nav.upgrade(), row) else {
                return;
            };
            if syncing.get() {
                return;
            }
            let wanted = row.widget_name();
            let shown = nav.visible_page().and_then(|page| page.tag());
            if shown.as_deref() != Some(wanted.as_str()) {
                if wanted == "list" {
                    nav.replace_with_tags(&["list"]);
                } else {
                    nav.replace_with_tags(&["list", wanted.as_str()]);
                }
            }
        });
    }
    let select = {
        let (list, syncing) = (list.downgrade(), syncing.clone());
        move |nav: &adw::NavigationView| {
            let (Some(list), Some(tag)) = (
                list.upgrade(),
                nav.visible_page().and_then(|page| page.tag()),
            ) else {
                return;
            };
            let mut child = list.first_child();
            while let Some(row) = child {
                if row.widget_name() == tag {
                    if let Some(row) = row.downcast_ref::<gtk::ListBoxRow>() {
                        syncing.set(true);
                        list.select_row(Some(row));
                        syncing.set(false);
                    }
                }
                child = row.next_sibling();
            }
        }
    };
    select(nav);
    nav.connect_visible_page_notify(select);
    // Search from any page: it opens the full list and types into its search.
    let search = ui_kit::search::search_entry("Search settings");
    super::find::register(&search);
    {
        let nav = nav.downgrade();
        search.connect_search_changed(move |entry| {
            let (Some(nav), text) = (nav.upgrade(), entry.text()) else {
                return;
            };
            if text.trim().is_empty() {
                return;
            }
            if nav.visible_page().and_then(|page| page.tag()).as_deref() != Some("list") {
                nav.replace_with_tags(&["list"]);
            }
            if let Some(main) = SEARCH.with(|slot| slot.borrow().upgrade()) {
                main.set_text(&text);
            }
            entry.set_text("");
        });
    }
    let side = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .width_request(260)
        .valign(gtk::Align::Start)
        .margin_top(8)
        .margin_start(32)
        .visible(false)
        .build();
    side.set_widget_name("settings-side");
    side.append(&search);
    side.append(&list);
    side.upcast()
}

/// The six sections of Settings, in order: the index into [`GROUPS`], the
/// glyph and the one line the list shows under the title.
const PAGES: [(usize, &str, &str); 6] = [
    (
        0,
        "desklink-device-desktop-symbolic",
        "Stay awake, start at login, style, tray icon",
    ),
    (
        1,
        "desklink-share-symbolic",
        "Notifications, clipboard, calls, sound, files",
    ),
    (2, "desklink-mouse-symbolic", "Glide and remote control"),
    (
        3,
        "desklink-lock-symbolic",
        "Password, terminals, unlock, unpair",
    ),
    (4, "desklink-refresh-symbolic", "Check for updates, channel"),
    (
        5,
        "desklink-tune-symbolic",
        if RELAY_ENABLED {
            "Away from home, history, checks"
        } else {
            "History, checks, crash reports, about"
        },
    ),
];

thread_local! {
    /// The subpage open (an index into [`GROUPS`]) and the view it is in:
    /// a rebuild (a setting changed) puts the person back on the same page.
    static OPEN: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    /// What was typed in the search box, kept across rebuilds.
    static QUERY: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
    /// Where each page (`None` is the list) was scrolled to.
    static SCROLLS: std::cell::RefCell<std::collections::HashMap<Option<usize>, f64>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
    static NAV: std::cell::RefCell<glib::WeakRef<adw::NavigationView>> =
        std::cell::RefCell::new(glib::WeakRef::new());
    static SEARCH: std::cell::RefCell<glib::WeakRef<gtk::SearchEntry>> =
        std::cell::RefCell::new(glib::WeakRef::new());
    /// The scroller of the open page (the side list does not scroll with it).
    static INNER: std::cell::RefCell<glib::WeakRef<gtk::ScrolledWindow>> =
        std::cell::RefCell::new(glib::WeakRef::new());
}

/// A sub-group's box, by (section, part).
type PartHome = ((usize, usize), glib::WeakRef<gtk::Box>);

/// A tab's button, by (section, part).
type TabButton = ((usize, usize), glib::WeakRef<gtk::ToggleButton>);

thread_local! {
    /// The part chosen in each section of several, by section.
    static TAB: std::cell::RefCell<std::collections::HashMap<usize, usize>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
    /// The tab buttons by (section, part), for a deep link.
    static TABS: std::cell::RefCell<Vec<TabButton>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

thread_local! {
    /// The part (a sub-group's place in its section) a deep link asked for:
    /// scrolled to once the page is laid out.
    static PART: std::cell::Cell<Option<(usize, usize)>> = const { std::cell::Cell::new(None) };
    /// Each sub-group's box by (section, part), for scrolling to it.
    static HOMES: std::cell::RefCell<Vec<PartHome>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// The parts of a section that has several, in the order they are built.
pub(in crate::window) fn parts_of(section: usize) -> Vec<&'static str> {
    settings::PARTS[section]
        .iter()
        .map(|part| part.title)
        .filter(|title| !title.is_empty())
        .collect()
}

/// A link to `section` ([`GROUPS`]) or, with `part` one of its
/// [`parts_of`], to that part: the one number `Target::Settings` and
/// [`show_group`] carry. A part nobody built is the section itself.
pub(in crate::window) fn deep(section: usize, part: &str) -> usize {
    match parts_of(section).iter().position(|p| *p == part) {
        Some(part) => section | ((part + 1) << 8),
        None => {
            debug_assert!(false, "no part {part} in section {section}");
            section
        }
    }
}

/// The section of a link made by [`deep`] (or a plain section index).
pub(in crate::window) fn section_of(link: usize) -> usize {
    link & 0xff
}

fn part_of(link: usize) -> Option<usize> {
    (link >> 8).checked_sub(1)
}

/// Scrolls the part asked for to the top of the window's scroller, once the
/// page is laid out (and again after a rebuild put it back).
fn scroll_to_part() {
    let Some((section, part)) = PART.with(|slot| slot.get()) else {
        return;
    };
    glib::timeout_add_local_once(std::time::Duration::from_millis(200), move || {
        PART.with(|slot| slot.set(None));
        // The part's tab first: a part that is not shown cannot be scrolled to.
        let tab = TABS.with(|tabs| {
            tabs.borrow()
                .iter()
                .rev()
                .find(|(key, tab)| *key == (section, part) && tab.upgrade().is_some())
                .and_then(|(_, tab)| tab.upgrade())
        });
        if let Some(tab) = tab {
            tab.set_active(true);
        }
        let home = HOMES.with(|homes| {
            homes
                .borrow()
                .iter()
                .find(|(key, _)| *key == (section, part))
                .and_then(|(_, home)| home.upgrade())
        });
        if let Some(home) = home {
            scroll_into_view(&home);
        }
    });
}

/// Puts `target` at the top of the scroller it is in (a little below, so
/// its heading is whole).
pub(in crate::window) fn scroll_into_view(target: &gtk::Box) {
    let Some(scroller) = target
        .ancestor(gtk::ScrolledWindow::static_type())
        .and_downcast::<gtk::ScrolledWindow>()
    else {
        return;
    };
    let Some(content) = scroller
        .child()
        .and_downcast::<gtk::Viewport>()
        .and_then(|viewport| viewport.child())
    else {
        return;
    };
    if let Some(point) = target.compute_point(&content, &gtk::graphene::Point::new(0.0, 0.0)) {
        scroller.vadjustment().set_value(f64::from(point.y()) - 8.0);
    }
}

fn tag(index: usize) -> String {
    format!("page-{index}")
}

/// Whether subpage `index` is already pushed (showing, or on its way).
fn shows(nav: &adw::NavigationView, index: usize) -> bool {
    let stack = nav.navigation_stack();
    (0..stack.n_items()).any(|i| {
        stack
            .item(i)
            .and_downcast::<adw::NavigationPage>()
            .and_then(|page| page.tag())
            .is_some_and(|shown| shown == tag(index))
    })
}

/// The Settings page: a list of destinations that push a subpage each.
struct View {
    root: adw::NavigationView,
    /// The subpages, by group index (the tests read their rows).
    #[cfg_attr(not(test), allow(dead_code))]
    pages: Vec<adw::NavigationPage>,
}

fn build_view(
    scroll: Option<gtk::Adjustment>,
    daemon: &DaemonHandle,
    settings: &AppSettings,
    device: &DeviceView,
    glide_status: &crate::device_links::glide::Status,
    approving: bool,
) -> View {
    let sections = groups(daemon, settings, device, glide_status, approving);
    // Every group, flat, with the section it is on: the search moves each
    // between its page and the results.
    let groups: Vec<adw::PreferencesGroup> = sections.iter().flatten().cloned().collect();
    let section_of: Vec<usize> = sections
        .iter()
        .enumerate()
        .flat_map(|(index, parts)| std::iter::repeat_n(index, parts.len()))
        .collect();
    // A result's heading (markup, to set back while searching: libadwaita
    // 1.5 (Ubuntu 24.04) hands back the shown text, which set as markup drew
    // no heading for "&"): the section, and the part of it for a section of
    // several ("Sharing · Calls").
    let titles: Vec<String> = groups
        .iter()
        .zip(&section_of)
        .map(|(group, section)| {
            let part = plain(&group.title());
            let shown = if sections[*section].len() > 1 {
                format!("{} · {part}", GROUPS[*section])
            } else {
                part
            };
            glib::markup_escape_text(&shown).to_string()
        })
        .collect();
    // On its page a part keeps its own small heading; a section of one has
    // the page's title instead.
    let own_titles: Vec<String> = groups
        .iter()
        .zip(&section_of)
        .map(|(group, section)| {
            if sections[*section].len() > 1 {
                glib::markup_escape_text(&plain(&group.title())).to_string()
            } else {
                String::new()
            }
        })
        .collect();
    let nav = adw::NavigationView::builder()
        .animate_transitions(true)
        .build();
    let searchables = searchable(&groups);
    // What is still missing, the same list as Home's card: at the top of
    // This device while something is.
    let needs = super::requirements::missing(&super::requirements::Facts::now(Some(device)));

    // Subpages: a way back, the title, the phone it is for, then the groups.
    let mut pages = Vec::new();
    let mut homes = Vec::new();
    let mut registry = Vec::new();
    for (index, parts) in sections.iter().enumerate() {
        let content = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(12)
            .margin_top(8)
            .margin_bottom(28)
            .css_classes(["page-margins"])
            .build();
        let back = ui_kit::button(
            ButtonKind::Text,
            "Settings",
            Some("desklink-arrow-back-symbolic"),
        );
        back.set_halign(gtk::Align::Start);
        back.set_tooltip_text(Some("Back to Settings (Esc)"));
        // Hidden on a big window: the side list is the way to the others.
        back.set_widget_name("settings-back");
        {
            let nav = nav.downgrade();
            back.connect_clicked(move |_| {
                if let Some(nav) = nav.upgrade() {
                    nav.pop();
                }
            });
        }
        content.append(&back);
        let title = crate::window::ui_kit::serif_title(GROUPS[index], "dl-page-title");
        content.append(&title);
        // Rows about the one phone are told apart from the computer's own.
        let whose = match index {
            1 | 2 => format!("For {}", device.name),
            // The password row is the computer's, the rest the phone's.
            3 => format!("For this computer and {}", device.name),
            _ => "For this computer".to_string(),
        };
        content.append(&super::wrapped(&whose, &["dl-page-sub"]));
        if index == 0 && !needs.is_empty() {
            // One line: how many steps are pending, and a button that opens
            // the same rows Home has (they are not all about this device,
            // so they do not push the page's own rows down until asked).
            let setup = gtk::Box::builder()
                .orientation(gtk::Orientation::Vertical)
                .spacing(8)
                .build();
            setup.set_widget_name("settings-setup");
            let line = gtk::Box::builder().spacing(12).build();
            line.append(
                &gtk::Image::builder()
                    .icon_name("desklink-info-symbolic")
                    .accessible_role(gtk::AccessibleRole::Presentation)
                    .build(),
            );
            let count = needs.len();
            let words = super::wrapped(&format!("{count} to set up"), &["dl-need-title"]);
            words.set_hexpand(true);
            line.append(&words);
            let toggle = ui_kit::button(ButtonKind::Tonal, "Show steps", None);
            toggle.set_valign(gtk::Align::Center);
            line.append(&toggle);
            setup.append(&line);
            let steps = gtk::Box::builder()
                .orientation(gtk::Orientation::Vertical)
                .spacing(8)
                .visible(false)
                .build();
            steps.append(&super::requirements::rows(&needs));
            if needs.iter().any(|need| need.allow.is_some()) {
                let all = ui_kit::button(ButtonKind::Tonal, "Allow all on this computer", None);
                all.set_halign(gtk::Align::Start);
                let (daemon, needs) = (daemon.clone(), needs.clone());
                all.connect_clicked(move |button| {
                    super::requirements::allow_all(button, &daemon, &needs)
                });
                steps.append(&all);
            }
            setup.append(&steps);
            toggle.connect_clicked({
                let steps = steps.downgrade();
                move |button| {
                    if let Some(steps) = steps.upgrade() {
                        let show = !steps.is_visible();
                        steps.set_visible(show);
                        button.set_label(if show { "Hide steps" } else { "Show steps" });
                    }
                }
            });
            content.append(&setup);
        }
        // A section of several parts shows one at a time under underlined
        // tabs; the tab chosen is kept across a rebuild.
        let shown = std::rc::Rc::new(std::cell::RefCell::new(Vec::<gtk::Box>::new()));
        let chosen = TAB.with(|slot| slot.borrow().get(&index).copied().unwrap_or(0));
        let chosen = chosen.min(parts.len() - 1);
        if parts.len() > 1 {
            let homes = shown.clone();
            let (bar, buttons) = tabs(&parts_of(index), chosen, move |part| {
                TAB.with(|slot| slot.borrow_mut().insert(index, part));
                for (at, home) in homes.borrow().iter().enumerate() {
                    home.set_visible(at == part);
                }
            });
            TABS.with(|slot| {
                let mut slot = slot.borrow_mut();
                slot.retain(|(_, tab)| tab.upgrade().is_some());
                slot.extend(
                    buttons
                        .iter()
                        .enumerate()
                        .map(|(part, tab)| ((index, part), tab.downgrade())),
                );
            });
            content.append(&bar);
        }
        // One box per group: the search takes a group out and puts it back.
        let first = section_of.iter().position(|s| *s == index).unwrap_or(0);
        for (part, group) in parts.iter().enumerate() {
            let home = gtk::Box::builder()
                .orientation(gtk::Orientation::Vertical)
                .visible(parts.len() == 1 || part == chosen)
                .build();
            shown.borrow_mut().push(home.clone());
            group.set_title(&own_titles[first + part]);
            group.add_css_class("dl-settings-group");
            if parts.len() > 1 {
                // The tab is the heading: the group's own title and line
                // (still set, for search and screen readers) are not drawn.
                hide_group_header(group);
            }
            home.append(group);
            content.append(&home);
            registry.push(((index, part), home.downgrade()));
            homes.push(home);
        }
        let keys = gtk::EventControllerKey::new();
        {
            let nav = nav.downgrade();
            keys.connect_key_pressed(move |_, key, _, _| {
                if key == gtk::gdk::Key::Escape {
                    if let Some(nav) = nav.upgrade() {
                        return if nav.pop() {
                            glib::Propagation::Stop
                        } else {
                            glib::Propagation::Proceed
                        };
                    }
                }
                glib::Propagation::Proceed
            });
        }
        content.add_controller(keys);
        let page = adw::NavigationPage::builder()
            .title(GROUPS[index])
            .tag(tag(index))
            .child(&content)
            .build();
        nav.add(&page);
        pages.push(page);
    }

    // The list: who this is for, then a card for each section with a line of
    // what it is set to now (the side list on a big window is only names).
    let list = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(16)
        .build();
    list.append(&overview_header(device, needs.len()));
    let cards = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .homogeneous(true)
        .min_children_per_line(1)
        .max_children_per_line(3)
        .column_spacing(12)
        .row_spacing(12)
        .css_classes(["dl-overview-cards"])
        .build();
    super::ui_kit::grid::follow_width(&cards, 260, 3);
    cards.set_widget_name("settings-overview-cards");
    for (index, icon, summary) in PAGES {
        let status = if index == 5 {
            summary.to_string()
        } else {
            settings::section_status(index, settings, device, glide_status)
        };
        let status = if index == 0 && !needs.is_empty() {
            format!("{} to set up · {status}", needs.len())
        } else {
            status
        };
        let (card, row) = overview_card(icon, GROUPS[index], &status);
        let nav = nav.downgrade();
        row.connect_activated(move |_| {
            // A second activation while the push animates (a double
            // click) would push it again: Adwaita-CRITICAL, not a page.
            if let Some(nav) = nav.upgrade().filter(|nav| !shows(nav, index)) {
                nav.push_by_tag(&tag(index));
            }
        });
        cards.append(&card);
        if let Some(child) = cards.last_child() {
            child.set_focusable(false);
        }
    }
    list.append(&cards);
    // Help: the Get started guide (also in the main menu and Find anything).
    let guide = ui_kit::list_row(
        "desklink-info-symbolic",
        Tone::Neutral,
        "Get started",
        Some("What DeskLink can do, and how to start each one"),
    );
    guide.set_widget_name("settings-guide");
    guide.set_activatable(true);
    guide.add_suffix(
        &gtk::Image::builder()
            .icon_name("desklink-chevron-right-symbolic")
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build(),
    );
    guide.connect_activated(|row| {
        row.activate_action("win.guide", None).ok();
    });
    let help = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .build();
    help.append(&ui_kit::section_header("Help"));
    // The first-run tour, to see again.
    let tour = ui_kit::list_row(
        "desklink-info-symbolic",
        Tone::Neutral,
        "Welcome tour",
        Some("The short tour of what DeskLink does, and how to look and start"),
    );
    tour.set_widget_name("settings-tour");
    tour.set_activatable(true);
    tour.add_suffix(
        &gtk::Image::builder()
            .icon_name("desklink-chevron-right-symbolic")
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build(),
    );
    tour.connect_activated(|row| {
        row.activate_action("win.welcome-tour", None).ok();
    });
    help.append(&ui_kit::row_group(&[guide, tour]));
    list.append(&help);

    // Search: the matching rows themselves, under their group's name.
    let results = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(16)
        .build();
    // Made with the search box below: it says what was searched.
    let nothing_slot = gtk::Box::builder().build();
    results.append(&nothing_slot);
    let stack = gtk::Stack::builder()
        .vhomogeneous(false)
        .transition_type(gtk::StackTransitionType::Crossfade)
        .build();
    stack.add_named(&list, Some("list"));
    stack.add_named(&results, Some("results"));
    let search = ui_kit::search::search_entry("Search settings");
    super::find::register(&search);
    let nothing = ui_kit::search::no_results(&search, SEARCH_HINT).root;
    nothing.set_visible(false);
    nothing_slot.append(&nothing);
    {
        // Enter: the first setting found takes the focus, so Space or a
        // click is the change (Enter alone never changes a setting).
        let results = results.clone();
        search.connect_activate(move |_| {
            if let Some(row) =
                ui_kit::search::first_shown(&results, |widget| widget.is::<adw::PreferencesRow>())
            {
                row.grab_focus();
            }
        });
    }
    {
        let (groups, results, stack, nothing) = (
            groups.clone(),
            results.clone(),
            stack.clone(),
            nothing.clone(),
        );
        let apply = std::rc::Rc::new(move |search: &gtk::SearchEntry| {
            let query = search.text();
            QUERY.with(|slot| slot.replace(query.to_string()));
            let searching = !query.trim().is_empty();
            for (index, group) in groups.iter().enumerate() {
                let target = if searching { &results } else { &homes[index] };
                if group.parent().as_ref() != Some(target.upcast_ref()) {
                    if let Some(old) = group.parent().and_downcast::<gtk::Box>() {
                        old.remove(group);
                    }
                    target.append(group);
                    group.set_title(if searching {
                        &titles[index]
                    } else {
                        &own_titles[index]
                    });
                }
            }
            let any = filter_groups(&searchables, &query);
            nothing.set_visible(searching && !any);
            stack.set_visible_child_name(if searching { "results" } else { "list" });
        });
        search.connect_search_changed({
            let apply = apply.clone();
            move |search| (*apply)(search)
        });
        // A rebuild (a setting changed) keeps what was typed.
        let kept = QUERY.with(|slot| slot.borrow().clone());
        if !kept.is_empty() {
            search.set_text(&kept);
            (*apply)(&search);
        }
    }
    let root_content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(16)
        .margin_top(8)
        .margin_bottom(28)
        .css_classes(["page-margins"])
        .build();
    // The side list has its own search, so a wide window shows one.
    // (In a box of its own: the entry's own name is how Ctrl+F finds it.)
    let search_slot = gtk::Box::builder().build();
    search_slot.set_widget_name("settings-overview-search");
    search.set_hexpand(true);
    search_slot.append(&search);
    root_content.append(&crate::window::ui_kit::serif_title(
        "Your settings",
        "dl-page-title",
    ));
    root_content.append(&search_slot);
    root_content.append(&stack);
    let root_page = adw::NavigationPage::builder()
        .title("Settings")
        .tag("list")
        .child(&root_content)
        .build();
    HOMES.with(|slot| slot.replace(registry));
    // The first page added is the one the view starts on, and a page that is
    // already in the stack cannot be pushed: so the stack is set to the list
    // alone (before, "Connection", added first, sat under it and could not
    // be opened).
    nav.add(&root_page);
    nav.replace(std::slice::from_ref(&root_page));

    // Go back to the subpage that was open before a rebuild, then remember
    // the one open from now on, and where each page was scrolled to: the
    // window's one scroller must not carry the list's offset into a subpage.
    let open = OPEN
        .with(|slot| slot.get())
        .filter(|index| *index < pages.len());
    OPEN.with(|slot| slot.set(open));
    if let Some(index) = open {
        nav.set_animate_transitions(false);
        nav.push_by_tag(&tag(index));
        nav.set_animate_transitions(true);
    }
    // A section opened while a search is typed (the side list's rows, a
    // push) would show its group still in the results box, or hidden for
    // matching nothing: only the title and "For this computer". Opening a
    // section ends the search, whichever way it was opened.
    nav.connect_visible_page_notify(|nav| {
        let on_section = nav
            .visible_page()
            .and_then(|page| page.tag())
            .is_some_and(|tag| tag.starts_with("page-"));
        if on_section {
            if let Some(search) = SEARCH.with(|slot| slot.borrow().upgrade()) {
                if !search.text().is_empty() {
                    search.set_text("");
                    search.emit_by_name::<()>("search-changed", &[]);
                }
            }
        }
    });
    nav.connect_visible_page_notify(move |nav| {
        let now: Option<usize> = nav.visible_page().and_then(|page| {
            page.tag()
                .and_then(|tag| tag.strip_prefix("page-").and_then(|n| n.parse().ok()))
        });
        let before = OPEN.with(|slot| slot.replace(now));
        if before == now {
            return;
        }
        let Some(scroll) = scroll.clone() else {
            return;
        };
        SCROLLS.with(|slot| {
            let mut slot = slot.borrow_mut();
            slot.insert(before, scroll.value());
            let offset = slot.get(&now).copied().unwrap_or(0.0);
            // After the page is laid out, or the offset would be clamped.
            glib::timeout_add_local_once(std::time::Duration::from_millis(60), move || {
                scroll.set_value(offset)
            });
        });
    });
    NAV.with(|slot| slot.replace(nav.downgrade()));
    SEARCH.with(|slot| slot.replace(search.downgrade()));
    scroll_to_part();
    View { root: nav, pages }
}

/// Opens Privacy and security (from "Terminal access is off for <phone>"): the
/// next time Settings shows, or now when it is built.
pub(super) fn show_privacy() {
    show_group(3);
}

/// The subpages "Find anything" lists: those a phone has, or the computer-wide
/// ones that exist with none (the settings dialog).
pub(super) fn subpages(paired: bool) -> Vec<super::palette_model::SettingsPage> {
    PAGES
        .iter()
        .filter(|(index, _, _)| paired || [0, 3, 4, 5].contains(index))
        .map(
            |(index, icon, summary)| super::palette_model::SettingsPage {
                index: *index,
                title: GROUPS[*index],
                summary,
                icon,
            },
        )
        .collect()
}

/// Opens subpage `index` (an index into [`GROUPS`]) the next time Settings
/// shows, or now when it is built.
pub(super) fn show_group(link: usize) {
    let index = section_of(link);
    PART.with(|slot| slot.set(part_of(link).map(|part| (index, part))));
    if let Some(part) = part_of(link) {
        // The tab at once, so the part is the one shown whenever the page is.
        TAB.with(|slot| slot.borrow_mut().insert(index, part));
        let tab = TABS.with(|tabs| {
            tabs.borrow()
                .iter()
                .rev()
                .find(|(key, tab)| *key == (index, part) && tab.upgrade().is_some())
                .and_then(|(_, tab)| tab.upgrade())
        });
        if let Some(tab) = tab {
            tab.set_active(true);
        }
    }
    QUERY.with(|slot| slot.borrow_mut().clear());
    OPEN.with(|slot| slot.set(Some(index)));
    if let Some(search) = SEARCH.with(|slot| slot.borrow().upgrade()) {
        if !search.text().is_empty() {
            search.set_text("");
            search.emit_by_name::<()>("search-changed", &[]);
        }
    }
    if let Some(nav) = NAV.with(|slot| slot.borrow().upgrade()) {
        nav.set_animate_transitions(false);
        nav.pop_to_tag("list");
        nav.push_by_tag(&tag(index));
        nav.set_animate_transitions(true);
        scroll_to_part();
    }
}

/// Debug e2e: `dialog password|flatpak|unpair` over `anchor`.
#[cfg(debug_assertions)]
pub(super) fn debug_dialog(anchor: &impl IsA<gtk::Widget>, name: &str) {
    match name {
        "password" => computer_rows::ask_for_password(anchor, |_| {}),
        "password-mismatch" => computer_rows::debug_password(anchor, "hunter22", "hunter2"),
        "password-ok" => computer_rows::debug_password(anchor, "hunter22", "hunter22"),
        "flatpak" => computer_rows::flatpak_commands_dialog(anchor),
        "unpair" => phone_rows::ask_unpair(anchor, "Pixel 9", || {}),
        // The Appearance rows alone, in a tall dialog (shots of the whole group).
        "appearance" => {
            let page = adw::PreferencesPage::new();
            let group = adw::PreferencesGroup::builder()
                .title("Appearance")
                .description("How DeskLink looks on this computer")
                .build();
            group.add(&appearance::appearance_row());
            group.add(&appearance::accent_row());
            for row in appearance::look_rows() {
                group.add(&row);
            }
            page.add(&group);
            let dialog = adw::Dialog::builder()
                .child(&page)
                .content_width(640)
                .content_height(900)
                .build();
            dialog.present(Some(anchor));
        }
        _ => {}
    }
}

/// Debug e2e: `settings-page list|N|search`, to walk the pages in a screenshot.
#[cfg(debug_assertions)]
pub(super) fn debug_open(id: &str, arg: &str) {
    let Some(nav) = NAV.with(|slot| slot.borrow().upgrade()) else {
        return;
    };
    match id {
        "list" => {
            nav.pop_to_tag("list");
        }
        // "scroll Y": the open page scrolled to Y pixels (shots of a long page).
        "scroll" => {
            let mut stack = vec![nav.clone().upcast::<gtk::Widget>()];
            while let Some(widget) = stack.pop() {
                if let Some(scroll) = widget
                    .downcast_ref::<gtk::ScrolledWindow>()
                    .filter(|scroll| scroll.is_mapped())
                {
                    scroll.vadjustment().set_value(arg.parse().unwrap_or(0.0));
                }
                let mut child = widget.first_child();
                while let Some(next) = child {
                    child = next.next_sibling();
                    stack.push(next);
                }
            }
        }
        "search" => {
            nav.pop_to_tag("list");
            if let Some(search) = SEARCH.with(|slot| slot.borrow().upgrade()) {
                search.set_text(&arg.replace('_', " "));
            }
        }
        // "N" opens a section, "N.P" its part P (a link, as a deep link does).
        number => {
            if let Some((section, part)) = number.split_once('.') {
                if let (Ok(section), Ok(part)) = (section.parse::<usize>(), part.parse::<usize>()) {
                    show_group(section | ((part + 1) << 8));
                }
            } else if let Ok(index) = number.parse::<usize>() {
                nav.push_by_tag(&tag(index));
            }
        }
    }
}

/// Text for a row, group or description that reads markup: escaped, so a
/// device named `Pixel & <9>` reads as typed.
fn esc(text: impl AsRef<str>) -> glib::GString {
    glib::markup_escape_text(text.as_ref())
}

/// The kit's glyph (and tone) for the GNOME icon name a row asks for.
fn material(icon: &str) -> (&str, Tone) {
    match icon {
        "preferences-system-notifications-symbolic" => {
            ("desklink-notifications-symbolic", Tone::Neutral)
        }
        "audio-input-microphone-symbolic" => ("desklink-mic-symbolic", Tone::Neutral),
        "avatar-default-symbolic" => ("desklink-person-symbolic", Tone::Neutral),
        "media-playback-pause-symbolic" => ("desklink-pause-symbolic", Tone::Neutral),
        "edit-paste-symbolic" => ("desklink-content-paste-symbolic", Tone::Neutral),
        "folder-symbolic" => ("desklink-folder-symbolic", Tone::Neutral),
        "folder-download-symbolic" => ("desklink-download-symbolic", Tone::Neutral),
        "document-open-recent-symbolic" => ("desklink-history-symbolic", Tone::Neutral),
        "preferences-system-symbolic" => ("desklink-settings-symbolic", Tone::Neutral),
        "text-x-generic-symbolic" => ("desklink-description-symbolic", Tone::Neutral),
        "weather-clear-night-symbolic" => ("desklink-coffee-symbolic", Tone::Neutral),
        "changes-allow-symbolic" => ("desklink-lock-open-symbolic", Tone::Neutral),
        "image-x-generic-symbolic" => ("desklink-image-symbolic", Tone::Neutral),
        "notifications-disabled-symbolic" => ("desklink-volume-mute-symbolic", Tone::Neutral),
        "system-lock-screen-symbolic" => ("desklink-lock-symbolic", Tone::Neutral),
        "alarm-symbolic" => ("desklink-notifications-active-symbolic", Tone::Neutral),
        "system-shutdown-symbolic" => ("desklink-restart-alt-symbolic", Tone::Neutral),
        "phone-symbolic" => ("desklink-device-phone-symbolic", Tone::Neutral),
        "view-app-grid-symbolic" => ("desklink-tune-symbolic", Tone::Neutral),
        "preferences-desktop-appearance-symbolic" => ("desklink-palette-symbolic", Tone::Neutral),
        "utilities-terminal-symbolic" => ("desklink-terminal-symbolic", Tone::Neutral),
        "auth-fingerprint-symbolic" => ("desklink-fingerprint-symbolic", Tone::Neutral),
        "input-mouse-symbolic" => ("desklink-mouse-symbolic", Tone::Neutral),
        "dialog-warning-symbolic" => ("desklink-warning-symbolic", Tone::Warn),
        other => (other, Tone::Neutral),
    }
}

/// A row's prefix: the kit's 40 px icon square for a stock icon name (see
/// [`material`] for the mapping).
pub(in crate::window) fn with_icon(row: &impl IsA<adw::ActionRow>, icon: &str) {
    let (name, tone) = material(icon);
    row.add_prefix(&ui_kit::icon_square(name, tone));
}

/// What opens or closes one folded group.
type Fold = std::rc::Rc<dyn Fn(bool)>;

#[cfg(test)]
mod tests;

/// Every folded group of the dialog: its page, its title, and what opens it.
/// Shared with the search, which outlives a redraw of the pages.
type Folds = std::rc::Rc<std::cell::RefCell<Vec<(usize, String, Fold)>>>;

/// The Settings dialog on show, kept in step by [`refresh_dialog`].
struct OpenDialog {
    dialog: glib::WeakRef<adw::PreferencesDialog>,
    device: String,
    key: String,
    narrow: bool,
    pages: Vec<adw::PreferencesPage>,
    folds: Folds,
}

thread_local! {
    static DIALOG: std::cell::RefCell<Option<OpenDialog>> = const { std::cell::RefCell::new(None) };
}

/// Settings as a searchable `AdwPreferencesDialog` (libadwaita 1.5, the
/// build floor): one page per section, the same groups and rows the inline
/// page is built from ([`groups`]), so every setting is in both.
/// `narrow`: the six tabs share a phone-sized window, so the two long names
/// are their first word ("Privacy") instead of being cut ("Privacy a\u{2026}").
fn build_dialog(
    daemon: &DaemonHandle,
    device: &DeviceView,
    narrow: bool,
    approving: bool,
) -> (adw::PreferencesDialog, Vec<adw::PreferencesPage>, Folds) {
    let dialog = adw::PreferencesDialog::builder()
        .title("Settings")
        .search_enabled(true)
        .content_width(800)
        .content_height(640)
        .css_classes(["dl-prefs-dialog"])
        .build();
    let folds = Folds::default();
    let pages = dialog_pages(daemon, device, narrow, approving, &folds);
    for page in &pages {
        dialog.add(page);
    }
    (dialog, pages, folds)
}

/// The dialog's pages, with what opens their folded groups put in `folds`.
fn dialog_pages(
    daemon: &DaemonHandle,
    device: &DeviceView,
    narrow: bool,
    approving: bool,
    folds: &Folds,
) -> Vec<adw::PreferencesPage> {
    let settings = crate::device_links::config::app_settings();
    let glide_status = crate::device_links::glide::status();
    let sections = groups(daemon, &settings, device, &glide_status, approving);
    let mut pages = Vec::new();
    for (index, parts) in sections.iter().enumerate() {
        if parts.is_empty() {
            continue;
        }
        let icon = PAGES
            .iter()
            .find(|page| page.0 == index)
            .map_or("desklink-settings-symbolic", |page| page.1);
        let page = adw::PreferencesPage::builder()
            .title(if narrow {
                short_title(index)
            } else {
                GROUPS[index]
            })
            .name(tag(index))
            .icon_name(icon)
            .build();
        for (at, group) in parts.iter().enumerate() {
            group.add_css_class("dl-settings-group");
            page.add(group);
            // The first group of a page is open, the rest fold: the page
            // is a few things to look at, and the rest is a press away.
            if at > 0 {
                if let Some(open) = fold(group) {
                    folds
                        .borrow_mut()
                        .push((index, plain(&group.title()), open));
                }
            }
        }
        pages.push(page);
    }
    pages
}

/// The groups of `page` whose rows are out now, by title.
fn unfolded(page: &adw::PreferencesPage) -> Vec<String> {
    super::named_widgets(page.upcast_ref(), "")
        .into_iter()
        .filter(|widget| widget.has_css_class("dl-fold") && widget.has_css_class("open"))
        .filter_map(|button| {
            button
                .ancestor(adw::PreferencesGroup::static_type())
                .and_downcast::<adw::PreferencesGroup>()
        })
        .map(|group| plain(&group.title()))
        .collect()
}

fn scroller(page: &adw::PreferencesPage) -> Option<gtk::ScrolledWindow> {
    super::named_widgets(page.upcast_ref(), "")
        .into_iter()
        .find_map(|widget| widget.downcast::<gtk::ScrolledWindow>().ok())
}

/// Keeps an open Settings dialog true: the switches follow a change made
/// elsewhere, and its pages are drawn again when what they say changed, on
/// the same page, at the same place, with the same groups open.
pub(super) fn refresh_dialog(win: &DesklinkWindow, daemon: &DaemonHandle, device: &DeviceView) {
    DIALOG.with(|slot| {
        let mut slot = slot.borrow_mut();
        let Some(open) = slot.as_mut() else {
            return;
        };
        let Some(dialog) = open
            .dialog
            .upgrade()
            .filter(|dialog| dialog.root().is_some())
        else {
            *slot = None;
            return;
        };
        if open.device != device.id {
            return;
        }
        sync_live(&device.id);
        let approving = win.imp().approving.borrow().contains(&device.id);
        let key = page_key(daemon, device, approving);
        // Never under someone who is typing, has a menu open or is answering a
        // question asked from a row: the next tick after that draws it.
        let focus = gtk::prelude::RootExt::focus(win);
        let busy = focus.as_ref().is_some_and(|focus| {
            focus.is::<gtk::Text>() || focus.ancestor(gtk::Popover::static_type()).is_some()
        }) || (win.visible_dialog())
            .is_some_and(|top| top != *dialog.upcast_ref::<adw::Dialog>());
        if key == open.key || busy {
            return;
        }
        open.key = key;
        let shown = dialog.visible_page_name();
        let old = open.pages.iter().find(|page| page.name() == shown);
        let place = old
            .and_then(scroller)
            .map(|scroller| scroller.vadjustment().value());
        let focused = old
            .zip(focus)
            .and_then(|(page, focus)| super::widget_path(page.upcast_ref(), &focus));
        let out: Vec<(Option<glib::GString>, Vec<String>)> = (open.pages.iter())
            .map(|page| (page.name(), unfolded(page)))
            .collect();
        for page in open.pages.drain(..) {
            dialog.remove(&page);
        }
        open.folds.borrow_mut().clear();
        open.pages = dialog_pages(daemon, device, open.narrow, approving, &open.folds);
        for page in &open.pages {
            dialog.add(page);
        }
        for (index, title, unfold) in open.folds.borrow().iter() {
            let name = tag(*index);
            if out
                .iter()
                .any(|(page, titles)| page.as_deref() == Some(&name) && titles.contains(title))
            {
                unfold(true);
            }
        }
        if let Some(shown) = shown {
            dialog.set_visible_page_name(&shown);
            let page = open
                .pages
                .iter()
                .find(|page| page.name().as_ref() == Some(&shown));
            if let (Some(page), Some(path)) = (page.cloned(), focused) {
                glib::idle_add_local_once(move || {
                    if let Some(widget) = super::widget_at(page.upcast_ref(), &path) {
                        widget.grab_focus();
                    }
                });
            }
            if let (Some(place), Some(scroller)) = (place, page.and_then(scroller)) {
                // After it is laid out, or the place would be clamped.
                glib::timeout_add_local_once(std::time::Duration::from_millis(250), move || {
                    scroller.vadjustment().set_value(place);
                });
            }
        }
    });
}

/// Opens the dialog where a link pointed: its page, with the part unfolded
/// and in view.
fn go_to(dialog: &adw::PreferencesDialog, pages: &[adw::PreferencesPage], folds: &Folds) {
    let part = PART.with(|slot| slot.take());
    let Some(index) = OPEN.with(|slot| slot.take()) else {
        return;
    };
    dialog.set_visible_page_name(&tag(index));
    let Some(part) = part.and_then(|(section, part)| parts_of(section).get(part).copied()) else {
        return;
    };
    for (section, title, unfold) in folds.borrow().iter() {
        if *section == index && *title == part {
            unfold(true);
        }
    }
    let name = tag(index);
    let group = (pages.iter())
        .find(|page| page.name().as_deref() == Some(&name))
        .and_then(|page| {
            super::named_widgets(page.upcast_ref(), "")
                .into_iter()
                .filter_map(|widget| widget.downcast::<adw::PreferencesGroup>().ok())
                .find(|group| plain(&group.title()) == part)
        });
    if let Some(group) = group {
        // Once laid out, taking the focus also scrolls it into view.
        glib::timeout_add_local_once(std::time::Duration::from_millis(300), move || {
            group.child_focus(gtk::DirectionType::TabForward);
        });
    }
}

/// A section's name on a tab too narrow for all of it: its first word.
fn short_title(index: usize) -> &'static str {
    GROUPS[index].split(" and ").next().unwrap_or(GROUPS[index])
}

/// What a search for a setting that finds nothing suggests.
const SEARCH_HINT: &str = "Try another word, or a part of a setting's name.";

/// libadwaita's own search box, as every other search box in the app: the
/// kit's pill, "Search settings", and searching opens every folded group, so
/// a result is never behind a closed one. Enter is libadwaita's: the first
/// result. The entry exists once the dialog is presented.
fn open_all_on_search(dialog: &adw::PreferencesDialog, folds: &Folds) {
    for widget in super::named_widgets(dialog.upcast_ref(), "") {
        if let Some(entry) = widget.downcast_ref::<gtk::SearchEntry>() {
            ui_kit::search::dress(entry);
            entry.set_placeholder_text(Some("Search settings"));
            entry.update_property(&[gtk::accessible::Property::Label("Search settings")]);
            let folds = folds.clone();
            entry.connect_search_changed(move |entry| {
                if !entry.text().is_empty() {
                    folds.borrow().iter().for_each(|(_, _, open)| open(true));
                }
            });
        }
    }
}

/// The stock "No Results Found" says what was searched, in the palette's
/// words, with "Clear search". The dialog builds that page when it is
/// presented, so this runs after `present`.
fn say_nothing_matches(dialog: &adw::PreferencesDialog) {
    let widgets = super::named_widgets(dialog.upcast_ref(), "");
    let Some(entry) = widgets
        .iter()
        .find_map(|widget| widget.downcast_ref::<gtk::SearchEntry>().cloned())
    else {
        return;
    };
    for widget in &widgets {
        if let Some(empty) = widget.downcast_ref::<adw::StatusPage>() {
            empty.set_icon_name(Some("desklink-search-symbolic"));
            empty.set_description(Some(SEARCH_HINT));
            empty.add_css_class("compact");
            let clear = ui_kit::button(ui_kit::ButtonKind::Tonal, "Clear search", None);
            clear.set_halign(gtk::Align::Center);
            let weak = entry.downgrade();
            clear.connect_clicked(move |_| {
                if let Some(entry) = weak.upgrade() {
                    entry.set_text("");
                    entry.grab_focus();
                }
            });
            // libadwaita searches only what a row says; an everyday word for
            // it ("dark mode") offers the setting by its own name.
            let meant = ui_kit::button(ui_kit::ButtonKind::Primary, "", None);
            meant.set_halign(gtk::Align::Center);
            let weak = entry.downgrade();
            meant.connect_clicked(move |button| {
                if let (Some(entry), Some(name)) = (weak.upgrade(), button.tooltip_text()) {
                    entry.set_text(&name);
                }
            });
            let choices = gtk::Box::new(gtk::Orientation::Vertical, 12);
            choices.append(&meant);
            choices.append(&clear);
            empty.set_child(Some(&choices));
            let page = empty.downgrade();
            let title = move |entry: &gtk::SearchEntry| {
                if let Some(page) = page.upgrade() {
                    page.set_title(&ui_kit::search::nothing_matches(&entry.text()));
                }
                let name = settings::meant(&entry.text());
                meant.set_visible(name.is_some());
                if let Some(name) = name {
                    meant.set_label(&format!("Show {name}"));
                    meant.set_tooltip_text(Some(name));
                }
            };
            title(&entry);
            entry.connect_search_changed(title);
        }
    }
}

pub(in crate::window) fn present_dialog(
    parent: &impl IsA<gtk::Widget>,
    daemon: &DaemonHandle,
    device: &DeviceView,
) {
    // Asked for while it is open: the same one, at the place asked for.
    let before = DIALOG.with(|slot| slot.take());
    if let Some((open, dialog)) = before
        .and_then(|open| open.dialog.upgrade().map(|dialog| (open, dialog)))
        .filter(|(_, dialog)| dialog.root().is_some())
    {
        if open.device == device.id {
            go_to(&dialog, &open.pages, &open.folds);
            DIALOG.with(|slot| slot.replace(Some(open)));
            return;
        }
        dialog.force_close();
    }
    let narrow = parent
        .root()
        .and_downcast::<DesklinkWindow>()
        .is_some_and(|window| window.imp().narrow.get());
    let approving = parent
        .root()
        .and_downcast::<DesklinkWindow>()
        .is_some_and(|window| window.imp().approving.borrow().contains(&device.id));
    let (dialog, pages, folds) = build_dialog(daemon, device, narrow, approving);
    dialog.present(Some(parent));
    say_nothing_matches(&dialog);
    open_all_on_search(&dialog, &folds);
    go_to(&dialog, &pages, &folds);
    let open = OpenDialog {
        dialog: dialog.downgrade(),
        device: device.id.clone(),
        key: page_key(daemon, device, approving),
        narrow,
        pages,
        folds,
    };
    DIALOG.with(|slot| slot.replace(Some(open)));
}
