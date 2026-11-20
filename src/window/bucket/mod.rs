//! The Bucket (F8b): one shared space per phone. Any file put in it —
//! dropped, pasted, sent from Files, saved into the folder — shows up on the
//! phone too. On the Files page it is a card with its state and the newest
//! items, with Open; open, it is a file manager (`manager`): search, Add
//! files and New folder, Sort by, grid or list, "Recently used" tiles and
//! "All files" as a table with a checkbox column, a breadcrumb, and a bulk
//! bar (Move, Copy, Remove) while rows are chosen.
//!
//! Layout: this file builds the region and the open Bucket (update, the
//! offer and waiting states, rubber-band selection, the Home card); `arrange`
//! the pure order and filter, `browse` where the page is and what is
//! selected, `live` the progress that updates in place, `manager` the search,
//! toolbar and results, `toolbar` the breadcrumb, header actions, summary,
//! banners and bulk bar, `tiles` the rows and tiles, and `adding` choosing,
//! dropping and pasting. No cycles between the parts.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gdk, gio, glib};

use super::ui_kit::{self, ButtonKind, Status};
use super::{ellipsized, icon_square, text, toast_from, DesklinkWindow};
use crate::device_links::device::DeviceView;
use crate::device_links::folders::{self, Item, ItemState, PairView, Phase, Side, BUCKET_ID};
use crate::device_links::transfer_log::LoggedFile;

mod adding;
mod arrange;
mod browse;
mod live;
mod manager;
mod naming;
mod tiles;
mod toolbar;
use adding::*;
use arrange::*;
use browse::*;
use live::*;
use manager::*;
use naming::*;
use tiles::*;
use toolbar::*;

// What the rest of the window uses (everything else stays inside).
pub(super) use browse::{browsing, keep_selection_title};
#[cfg(debug_assertions)]
pub(super) use browse::{debug_open, debug_select};
#[cfg(debug_assertions)]
pub(super) use manager::debug_view;
pub(super) use toolbar::install_actions;

/// This phone's Bucket, if it is on (or being turned on).
pub(super) fn bucket_of(device: &str) -> Option<PairView> {
    folders::pairs()
        .into_iter()
        .find(|view| view.pair.device == device && view.pair.id == BUCKET_ID && view.pair.bucket)
}

pub(super) fn update(win: &DesklinkWindow, device: &DeviceView) {
    install_paste(win);
    BROWSE.with(|browse| {
        let mut browse = browse.borrow_mut();
        if browse.device != device.id {
            *browse = Browse {
                device: device.id.clone(),
                ..Browse::default()
            };
        }
    });
    // An open Bucket that is gone (turned off, or the phone's offer is back
    // to a question) is the overview again.
    let view = bucket_of(&device.id).filter(|view| view.phase != Phase::Offered);
    if view.is_none() && browsing() {
        BROWSE.with(|browse| {
            let mut browse = browse.borrow_mut();
            browse.open = false;
            browse.selecting = false;
            browse.selected.clear();
        });
    }
    let open = browsing();
    // The history and what moves are the overview's; the open Bucket has
    // the page to itself.
    if let Some(transfers) = win.imp().transfers.borrow().as_ref() {
        transfers.sections.set_visible(!open);
    }
    let photos = crate::device_links::config::app_settings().accepts_gallery_from(&device.id);
    let key = format!(
        "{}\n{}\n{:?}\n{}\n{}\n{}\n{open}",
        current(),
        folders::generation(),
        (photos, crate::device_links::gallery::generation()),
        device.id,
        device.name,
        device.feature_transport_ready,
    );
    if !win.page_changed("bucket", key) {
        return;
    }
    let page = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(if open { 12 } else { 28 })
        .build();
    let offer = folders::offers()
        .into_iter()
        .find(|offer| offer.device == device.id && offer.bucket);
    match (&view, open) {
        (Some(view), true) => fill(win, &page, view, device),
        (Some(view), false) => {
            page.append(&overview_region(win, view, device));
            // W12: the phone's own screenshots and photos.
            if let Some(strip) = super::gallery::strip(device) {
                page.append(&strip);
            }
        }
        (None, _) => {
            match bucket_of(&device.id) {
                // Turned on here; the phone has to pick its side.
                Some(view) => {
                    let region = region("Bucket");
                    region.append(&waiting_card(&view, device));
                    accept_drops(&region, &device.id, Some(""));
                    page.append(&region);
                }
                None => page.append(&off_card(device, offer.is_some())),
            }
            if let Some(strip) = super::gallery::strip(device) {
                page.append(&strip);
            }
        }
    }
    win.replace_body("bucket", &page);
}

/// A region of the Files page with its head: "Bucket".
fn region(title: &str) -> gtk::Box {
    let region = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .build();
    let head = gtk::Box::builder()
        .css_classes(["home-region-head"])
        .build();
    let heading = ui_kit::section_header(title);
    heading.set_wrap(false);
    heading.set_valign(gtk::Align::Center);
    head.append(&heading);
    region.append(&head);
    region
}

/// The Bucket, first on the Files page: a card with its state and size, Open
/// (adding is the page header's Send files, or inside the Bucket), and a strip of the newest items'
/// pictures. A drop on it goes in the Bucket (a drop anywhere else on the
/// page goes to the phone). Each picture opens the Bucket, where every item
/// has its menu, keys and selection.
fn overview_region(win: &DesklinkWindow, view: &PairView, device: &DeviceView) -> gtk::Box {
    let region = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(14)
        .css_classes(["files-bucket", "home-panel", "wash-blue"])
        .build();
    // Stacked (the words, then the buttons) when the page is narrow.
    let head = gtk::Box::builder().spacing(14).build();
    head.set_widget_name("responsive");
    let tile = gtk::Box::builder()
        .valign(gtk::Align::Center)
        .halign(gtk::Align::Start)
        .hexpand(false)
        .width_request(44)
        .height_request(44)
        .css_classes(["dl-tint-square", "dl-tint-blue"])
        .build();
    tile.append(
        &gtk::Image::builder()
            .icon_name("desklink-folder-symbolic")
            .hexpand(true)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build(),
    );
    head.append(&tile);
    let words = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(2)
        .hexpand(true)
        .valign(gtk::Align::Center)
        .build();
    let title = ui_kit::section_header("Bucket");
    title.add_css_class("files-bucket-title");
    words.append(&title);
    words.append(&summary(view, device));
    head.append(&words);
    let open = ui_kit::button(ButtonKind::Outline, "Open", None);
    open.set_valign(gtk::Align::Center);
    open.set_tooltip_text(Some(&shown_path(&view.pair.root)));
    open.update_property(&[gtk::accessible::Property::Label("Open the Bucket")]);
    let weak = win.downgrade();
    open.connect_clicked(move |_| {
        if let Some(win) = weak.upgrade() {
            set_open(&win, true);
        }
    });
    head.append(&open);
    // An empty Bucket has the same two actions below, in full: not twice.
    if !view.items.is_empty() {
        head.append(&add_split(&device.id));
    }
    region.append(&head);
    if let Some(banner) = problem_banner(view) {
        region.append(&banner);
    }
    let mut level: Vec<Item> = view
        .items
        .iter()
        .filter(|item| folders::parent_of(&item.path).is_empty())
        .cloned()
        .collect();
    level.sort_by_key(|item| std::cmp::Reverse(item.mtime));
    if level.is_empty() {
        region.append(&empty_card_actions(&device.id));
    } else {
        let strip = gtk::Box::builder()
            .spacing(12)
            .css_classes(["files-strip"])
            .build();
        for item in level.iter().take(OVERVIEW_ITEMS) {
            strip.append(&preview_tile(win, view, item));
        }
        let scroll = gtk::ScrolledWindow::builder()
            .child(&strip)
            .hscrollbar_policy(gtk::PolicyType::Automatic)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            // A scrollbar that stays visible is the cue that more is beside.
            .overlay_scrolling(false)
            .build();
        region.append(&scroll);
        if level.len() > OVERVIEW_ITEMS {
            let more = text(
                &format!("{} more in the Bucket.", level.len() - OVERVIEW_ITEMS),
                &["dl-secondary"],
            );
            more.set_xalign(0.0);
            region.append(&more);
        }
    }
    accept_drops(&region, &device.id, Some(""));
    region
}

/// The empty Bucket card: the two ways in, and the drop.
fn empty_card_actions(device: &str) -> gtk::Box {
    let row = gtk::Box::builder()
        .spacing(8)
        .css_classes(["bucket-empty-actions"])
        .build();
    row.set_widget_name("responsive");
    let files = ui_kit::button(
        ButtonKind::Primary,
        "Add files",
        Some("desklink-add-symbolic"),
    );
    files.set_tooltip_text(Some(ADD_FILES_TIP));
    let folder = ui_kit::button(
        ButtonKind::Tonal,
        "Add folder",
        Some("desklink-folder-symbolic"),
    );
    folder.set_tooltip_text(Some(ADD_FOLDER_TIP));
    let id = device.to_string();
    files.connect_clicked(move |button| choose(button, &id));
    let id = device.to_string();
    folder.connect_clicked(move |button| choose_folder(button, &id));
    let or = text("or drop them here", &["dl-secondary"]);
    or.set_valign(gtk::Align::Center);
    for widget in [
        files.upcast_ref::<gtk::Widget>(),
        folder.upcast_ref(),
        or.upcast_ref(),
    ] {
        row.append(widget);
    }
    row
}

/// One item of the strip: its picture (or a typed tile), its name under it;
/// a click opens the Bucket.
fn preview_tile(win: &DesklinkWindow, view: &PairView, item: &Item) -> gtk::Button {
    let path = view.pair.root.join(&item.path);
    let tile = crate::window::transfers::square_tile(88);
    if item.dir {
        crate::window::transfers::fill_preview(
            &tile,
            None,
            &path,
            "folder",
            crate::thumbnails::FileKind::Other,
        );
    } else {
        let kind = crate::thumbnails::kind_of(&path);
        let key = std::fs::metadata(&path).ok().and_then(|metadata| {
            Some(crate::thumbnails::cache_key(
                &path,
                metadata.modified().ok()?,
                metadata.len(),
            ))
        });
        crate::window::transfers::fill_preview(&tile, key.as_deref(), &path, &item.path, kind);
    }
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(6)
        .build();
    content.append(&tile);
    let name = ellipsized(&item.path, &["caption"]);
    name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    name.set_max_width_chars(11);
    name.set_xalign(0.0);
    content.append(&name);
    let button = gtk::Button::builder()
        .child(&content)
        .css_classes(["files-strip-item"])
        .tooltip_text(&item.path)
        .build();
    button.update_property(&[gtk::accessible::Property::Label(&format!(
        "{}, in the Bucket. Open the Bucket",
        item.path
    ))]);
    let weak = win.downgrade();
    button.connect_clicked(move |_| {
        if let Some(win) = weak.upgrade() {
            set_open(&win, true);
        }
    });
    button
}

/// Items of the Bucket the Files page lists before Open.
const OVERVIEW_ITEMS: usize = 8;

/// Whether `device_id`'s phone has asked for a Bucket that is not on yet: the
/// question "Turn on the Bucket?" waits for an answer.
pub(super) fn asked(device_id: &str) -> bool {
    bucket_of(device_id).is_none()
        && folders::offers()
            .iter()
            .any(|offer| offer.device == device_id && offer.bucket)
}

/// "A folder that is the same on this computer and Pixel 9": the Bucket's
/// one line (`UI-REDESIGN.md` 5.2).
fn one_liner(device: &str) -> String {
    format!("A folder that is the same on this computer and {device}.")
}

/// Before the Bucket is on: what it is, one button. A flat panel, the
/// buttons at its end (under the words on a narrow window).
fn off_card(device: &DeviceView, asked: bool) -> gtk::Box {
    let card = gtk::Box::builder()
        .spacing(16)
        .css_classes(["files-offer"])
        .build();
    card.set_widget_name("responsive");
    let lead = gtk::Box::builder().spacing(14).hexpand(true).build();
    let glyph = ui_kit::icon("desklink-directory-sync-symbolic", 24);
    glyph.add_css_class("files-glyph");
    glyph.set_valign(gtk::Align::Start);
    lead.append(&glyph);
    let words = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(2)
        .hexpand(true)
        .valign(gtk::Align::Center)
        .build();
    let title = super::wrapped(
        if asked {
            "Turn on the Bucket?"
        } else {
            "Bucket"
        },
        &["files-bucket-title"],
    );
    title.set_accessible_role(gtk::AccessibleRole::Heading);
    words.append(&title);
    words.append(&super::wrapped(
        &if asked {
            format!(
                "{} asked for a Bucket with this computer: put anything in it, here or there, \
                 and it shows up on both. Remove it from one and it goes from both.",
                device.name
            )
        } else {
            one_liner(&device.name)
        },
        &["dl-secondary"],
    ));
    words.append(&super::wrapped(
        "It is \u{201c}DeskLink Bucket\u{201d} in your Home folder and the Files sidebar.",
        &["dl-caption"],
    ));
    let dropped = folders::dropped_pairs();
    if dropped > 0 {
        words.append(&super::wrapped(
            &format!(
                "The Bucket replaces folder pairs. {} you set up before stopped syncing; \
                 their files are still where they were.",
                if dropped == 1 {
                    "The folder pair".to_string()
                } else {
                    format!("The {dropped} folder pairs")
                }
            ),
            &["dl-secondary"],
        ));
    }
    lead.append(&words);
    card.append(&lead);
    let buttons = gtk::Box::builder()
        .spacing(8)
        .halign(gtk::Align::End)
        .valign(gtk::Align::Center)
        .build();
    if asked {
        let later = ui_kit::button(ButtonKind::Text, "Not now", None);
        let id = device.id.clone();
        later.connect_clicked(move |_| folders::decline(&id, BUCKET_ID));
        buttons.append(&later);
    }
    let on = ui_kit::button(
        ButtonKind::Primary,
        "Turn on the Bucket",
        Some("desklink-directory-sync-symbolic"),
    );
    let id = device.id.clone();
    on.connect_clicked(move |_| folders::turn_on_bucket(&id));
    buttons.append(&on);
    card.append(&buttons);
    card
}

/// Turned on here; the phone has to pick its side.
fn waiting_card(view: &PairView, device: &DeviceView) -> gtk::Box {
    let notice = ui_kit::banner::banner(
        ui_kit::banner::BannerKind::Info,
        "desklink-directory-sync-symbolic",
        &format!("Waiting for {}", device.name),
        Some(
            "Open DeskLink on the phone and choose where its Bucket goes. You can add things \
             here already.",
        ),
    );
    notice.root.add_css_class("files-notice");
    let cancel = ui_kit::button(ButtonKind::Text, "Cancel", None);
    let (id, pair) = (view.pair.device.clone(), view.pair.id.clone());
    cancel.connect_clicked(move |_| folders::remove(&id, &pair));
    notice.add_action(&cancel);
    notice.root
}

/// "Last synced 2 min ago".
fn synced_words(at: Option<i64>) -> Option<String> {
    let at = glib::DateTime::from_unix_local(at? / 1000).ok()?;
    let now = glib::DateTime::now_local().ok()?;
    let minutes = now.difference(&at).as_minutes();
    Some(match minutes {
        ..=0 => "Last synced just now".to_string(),
        1 => "Last synced 1 min ago".to_string(),
        2..=59 => format!("Last synced {minutes} min ago"),
        _ => format!(
            "Last synced {}",
            super::history::time_label(&now, &at).to_lowercase()
        ),
    })
}

fn fill(win: &DesklinkWindow, page: &gtk::Box, view: &PairView, device: &DeviceView) {
    // A folder that is gone (removed on the phone): back to the top.
    let here = current();
    if !here.is_empty() && !view.items.iter().any(|item| item.dir && item.path == here) {
        BROWSE.with(|browse| browse.borrow_mut().current.clear());
    }
    let here = current();
    // What Select All reaches is set when the results are drawn.
    BROWSE.with(|browse| browse.borrow_mut().show_level(std::iter::empty()));
    page.append(&breadcrumb(win));
    page.append(&summary(view, device));
    if let Some(banner) = problem_banner(view) {
        page.append(&banner);
    }
    if view.items.is_empty() && here.is_empty() {
        // Nothing yet: how to put things in, and the one button.
        let tools = gtk::Box::builder().spacing(8).build();
        tools.append(&add_button_primary(&device.id));
        page.append(&tools);
        page.append(&empty_zone(device));
    } else {
        let bar = selection_bar(win, view, device);
        manager::body(win, page, view, device, bar);
    }
    if !view.skipped.is_empty() {
        page.append(&not_synced(&view.skipped));
    }
    accept_drops(page, &device.id, None);
    rubber_band(page);
    install_keys(page);
    header_actions(win, view, device);
    refresh_selection();
}

/// Dragging over empty space selects what the rectangle touches.
fn rubber_band(page: &gtk::Box) {
    let drag = gtk::GestureDrag::new();
    let active = Rc::new(std::cell::Cell::new(false));
    {
        let (active, page) = (Rc::clone(&active), page.clone());
        drag.connect_drag_begin(move |_, x, y| {
            // Only from empty space: a tile or a button has its own click.
            let mut hit = page.pick(x, y, gtk::PickFlags::DEFAULT);
            let mut on_item = false;
            while let Some(widget) = hit {
                if widget.is::<gtk::Button>()
                    || widget.is::<gtk::MenuButton>()
                    || widget.is::<gtk::ToggleButton>()
                    || widget.is::<gtk::Entry>()
                {
                    on_item = true;
                    break;
                }
                hit = widget.parent();
            }
            active.set(!on_item);
        });
    }
    {
        let (active, page) = (Rc::clone(&active), page.clone());
        drag.connect_drag_update(move |gesture, dx, dy| {
            if !active.get() || (dx.abs() < 6.0 && dy.abs() < 6.0) {
                return;
            }
            let Some((x, y)) = gesture.start_point() else {
                return;
            };
            let band = gtk::graphene::Rect::new(
                x.min(x + dx) as f32,
                y.min(y + dy) as f32,
                dx.abs() as f32,
                dy.abs() as f32,
            );
            let ctrl = gesture
                .current_event_state()
                .contains(gdk::ModifierType::CONTROL_MASK);
            let hits: Vec<String> = BROWSE.with(|browse| {
                browse
                    .borrow()
                    .tiles
                    .iter()
                    .filter(|tile| {
                        tile.button
                            .upgrade()
                            .and_then(|button| button.compute_bounds(&page))
                            .is_some_and(|bounds| bounds.intersection(&band).is_some())
                    })
                    .map(|tile| tile.path.clone())
                    .collect()
            });
            BROWSE.with(|browse| {
                let mut browse = browse.borrow_mut();
                browse.selecting = true;
                if !ctrl {
                    browse.selected.clear();
                }
                browse.selected.extend(hits);
            });
            refresh_selection();
        });
    }
    page.add_controller(drag);
}

/// The Overview's Bucket card: the last 3 items and a drop target.
pub(super) fn overview_card(device: &DeviceView) -> gtk::Box {
    let view = bucket_of(&device.id).filter(|view| view.phase != Phase::Offered);
    let card = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(10)
        .css_classes(["dl-card", "feature-card"])
        .build();
    let head = gtk::Box::builder().spacing(14).build();
    head.append(&icon_square("folder-symbolic", 36, "feature-icon"));
    let words = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(2)
        .hexpand(true)
        .valign(gtk::Align::Center)
        .build();
    words.append(&ellipsized("Files", &["card-title"]));
    let subtitle = match &view {
        Some(view) => format!(
            "{} · {}",
            match view.files {
                1 => "1 item".to_string(),
                count => format!("{count} items"),
            },
            crate::bucket_progress::size_words(view.bytes)
        ),
        None if asked(&device.id) => format!("{} asked for a Bucket. Turn it on?", device.name),
        None => format!("Off · share anything with {}", device.name),
    };
    let line = ellipsized(&subtitle, &["card-subtitle", "numeric"]);
    words.append(&line);
    head.append(&words);
    let bar = thin_bar("Bucket sync progress");
    bar.set_visible(false);
    watch(Live::Summary {
        device: device.id.clone(),
        idle: subtitle,
        idle_now: None,
        line: line.downgrade(),
        bar: bar.downgrade(),
        speed: None,
    });
    // The phone asked: the question is answered right here.
    let asking = view.is_none() && asked(&device.id);
    if asking {
        let later = ui_kit::button(ButtonKind::Text, "Not now", None);
        later.set_valign(gtk::Align::Center);
        let id = device.id.clone();
        later.connect_clicked(move |_| folders::decline(&id, BUCKET_ID));
        head.append(&later);
        let on = ui_kit::button(ButtonKind::Primary, "Turn on", None);
        on.set_valign(gtk::Align::Center);
        let id = device.id.clone();
        on.connect_clicked(move |_| folders::turn_on_bucket(&id));
        head.append(&on);
    } else {
        head.append(&super::page_link(
            if view.is_some() { "Open" } else { "Set up" },
            "files",
        ));
    }
    card.append(&head);
    card.append(&bar);
    let Some(view) = view else {
        return card;
    };
    let mut recent: Vec<&Item> = view
        .items
        .iter()
        .filter(|item| !item.path.contains('/'))
        .collect();
    recent.sort_by_key(|item| std::cmp::Reverse(item.mtime));
    let list = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(6)
        .css_classes(["bucket-recent"])
        .build();
    if recent.is_empty() {
        let hint = text(
            "Drop files here to put them in the Bucket",
            &["caption", "text-dim"],
        );
        hint.set_halign(gtk::Align::Center);
        hint.set_margin_top(10);
        hint.set_margin_bottom(10);
        list.append(&hint);
    }
    for item in recent.into_iter().take(3) {
        let row = gtk::Box::builder().spacing(10).build();
        let kind = gio::content_type_guess(Some(&item.path), &[]).0;
        let tint = tint_for(&item.path, item.dir);
        let tile = gtk::Box::builder()
            .valign(gtk::Align::Center)
            .css_classes(["home-file-tile".to_string(), format!("dl-tint-{tint}")])
            .build();
        tile.append(
            &gtk::Image::builder()
                .gicon(&gio::content_type_get_symbolic_icon(&kind))
                .hexpand(true)
                .accessible_role(gtk::AccessibleRole::Presentation)
                .build(),
        );
        row.append(&tile);
        let name = ellipsized(&item.path, &[]);
        name.set_hexpand(true);
        row.append(&name);
        row.append(&ellipsized(
            &from_words(item, device),
            &["caption", "text-faint"],
        ));
        list.append(&row);
    }
    card.append(&list);
    accept_drops(&card, &device.id, Some(""));
    card
}

/// One recent Bucket item as Home's shelf shows it.
pub(crate) struct RecentFile {
    pub name: String,
    pub subtitle: String,
    pub dir: bool,
    pub path: std::path::PathBuf,
}

/// The newest `count` top-level items of `device`'s Bucket (none when it is
/// off), each with its name, "From ... · size" words and where it is.
pub(super) fn recent_files(device: &DeviceView, count: usize) -> Option<Vec<RecentFile>> {
    let view = bucket_of(&device.id).filter(|view| view.phase != Phase::Offered)?;
    let mut recent: Vec<&Item> = view
        .items
        .iter()
        .filter(|item| !item.path.contains('/'))
        .collect();
    recent.sort_by_key(|item| std::cmp::Reverse(item.mtime));
    Some(
        recent
            .into_iter()
            .take(count)
            .map(|item| {
                let from = tiles::from_words(item, device);
                RecentFile {
                    name: item.path.clone(),
                    subtitle: if item.dir {
                        format!("Folder · {from}")
                    } else {
                        format!("{from} · {}", crate::bucket_progress::size_words(item.size))
                    },
                    dir: item.dir,
                    path: view.pair.root.join(&item.path),
                }
            })
            .collect(),
    )
}

fn menu_item(label: &str) -> gtk::Button {
    let button = ui_kit::button(ButtonKind::Text, label, None);
    if let Some(label) = button.child().and_downcast::<gtk::Label>() {
        label.set_xalign(0.0);
    }
    button
}

/// A menu item that removes or turns something off: the error colours.
fn mark_danger(button: &gtk::Button) {
    button.remove_css_class("dl-btn-text");
    button.add_css_class("dl-btn-danger");
}

/// Debug e2e: starts a naming (see `naming`), for shots.
#[cfg(debug_assertions)]
pub(super) fn debug_name(what: &str) {
    naming::debug(what);
}

/// Debug e2e: `dialog rename|move|remove` over `anchor`, with made-up names.
#[cfg(debug_assertions)]
pub(super) fn debug_dialog(anchor: &impl IsA<gtk::Widget>, name: &str) {
    match name {
        "rename" => tiles::rename(anchor, Path::new("/tmp/Trip photos.zip")),
        "move" => toolbar::debug_move(anchor),
        "remove" => crate::window::confirm(
            anchor,
            &toolbar::remove_heading(3),
            "They go to the trash here and on Pixel 9.",
            "Remove",
            || {},
        ),
        _ => {}
    }
}

#[cfg(test)]
mod tests;
