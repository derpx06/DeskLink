//! The rows of files received or sent: icon or thumbnail, name, who and
//! when, size, and the one action; the row for a file that is gone.
//!
//! Previews are thumbnails delivered by the thumbnail worker (a 40 px tile at
//! the start of a row; a typed glyph when the file has none), shared with
//! the Bucket's list.
//!
//! Sibling edges: `model` (file classes, `when_words`). Outside: `thumbnails`,
//! `transfer_log`.

use super::*;

/// "2.4 MB · 12 min ago".
pub(in crate::window) fn size_and_time(entry: &LoggedFile) -> String {
    format!(
        "{} · {}",
        crate::bucket_progress::size_words(entry.size),
        when(entry)
    )
}

/// "2.4 MB · Yesterday": a card's caption, without a clock time.
fn size_and_day(entry: &LoggedFile) -> String {
    let day = glib::DateTime::from_unix_local(entry.ts as i64)
        .ok()
        .zip(glib::DateTime::now_local().ok())
        .map(|(when, now)| when_short(&now, &when))
        .unwrap_or_default();
    format!("{} · {day}", crate::bucket_progress::size_words(entry.size))
}

fn when(entry: &LoggedFile) -> String {
    glib::DateTime::from_unix_local(entry.ts as i64)
        .ok()
        .zip(glib::DateTime::now_local().ok())
        .map(|(when, now)| when_words(&now, &when))
        .unwrap_or_default()
}

/// "From Pixel 9 · 12:40" or "To Pixel 9 · Yesterday 18:32".
pub(super) fn row_line(entry: &LoggedFile, device: &str) -> String {
    format!(
        "{} {device} · {}",
        if entry.incoming { "From" } else { "To" },
        when(entry)
    )
}

/// A card's picture: full width, 104 px high, rounded. Named apart from
/// [`thumb_tile`] so a video's play badge and length show on it.
pub(in crate::window) fn card_tile() -> gtk::Overlay {
    let base = gtk::Box::builder()
        .height_request(104)
        .hexpand(true)
        .css_classes(["files-thumb"])
        .build();
    let overlay = gtk::Overlay::builder()
        .child(&base)
        .overflow(gtk::Overflow::Hidden)
        .css_classes(["files-thumb-clip"])
        .build();
    overlay.set_widget_name("files-thumb-card");
    overlay
}

/// What names a [`thumb_tile`].
const TILE: &str = "files-thumb";

fn small_glyph(glyph: &str) -> gtk::Image {
    gtk::Image::builder()
        .icon_name(glyph)
        .pixel_size(20)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .css_classes(["files-glyph"])
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build()
}

/// The typed stand-in for a picture that is not there (yet): the small
/// glyph in a row's tile, the big one with its extension elsewhere.
fn placeholder(overlay: &gtk::Overlay, name: &str) -> gtk::Widget {
    if overlay.widget_name() == TILE {
        small_glyph(glyph_for(name)).upcast()
    } else {
        type_icon(name).upcast()
    }
}

/// A typed glyph for a file with no picture: a PDF, a document.
pub(in crate::window) fn type_icon(name: &str) -> gtk::Box {
    let icon = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(6)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .build();
    icon.append(
        &gtk::Image::builder()
            .icon_name(glyph_for(name))
            .pixel_size(40)
            .css_classes(["files-glyph"])
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build(),
    );
    let extension = std::path::Path::new(name)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("file")
        .to_uppercase();
    icon.append(&text(&extension, &["dl-caption", "type-label"]));
    icon
}

/// A card waiting for its thumbnail.
type Waiter = (
    glib::WeakRef<gtk::Overlay>,
    glib::WeakRef<gtk::Box>,
    String,
    FileKind,
);

thread_local! {
    /// Thumbnails made this run, by cache key: a page redraw shows them at
    /// once instead of loading them again. Pruned to the listed files.
    pub(super) static SHOWN: RefCell<HashMap<String, (gtk::gdk::Texture, Option<Duration>)>> =
        RefCell::default();
    /// Keys with no preview to be had: the typed icon, without asking again.
    static FAILED: RefCell<HashSet<String>> = RefCell::default();
    /// Cards waiting, by key. A key here has been asked for once already, so
    /// a redraw while it is being made never queues it twice.
    static WAITING: RefCell<HashMap<String, Vec<Waiter>>> = RefCell::default();
    pub(super) static WINDOW: RefCell<glib::WeakRef<DesklinkWindow>> = RefCell::default();
}

/// Lets go of every decoded preview (a window nobody is looking at does not
/// keep pictures; the next look decodes the few it shows, from the disk
/// cache).
pub(in crate::window) fn forget_pictures() {
    SHOWN.with(|shown| shown.borrow_mut().clear());
}

/// The thumbnail worker's replies, on the main thread.
pub(super) fn deliver(reply: crate::thumbnails::Reply) {
    use crate::thumbnails::Reply;
    match reply {
        Reply::Presence { generation, files } => {
            if let Some(window) = WINDOW.with(|window| window.borrow().upgrade()) {
                if let Some(page) = window.imp().transfers.borrow().as_ref() {
                    page.draw(generation, &files);
                }
            }
        }
        Reply::Thumbnail {
            key,
            texture,
            duration,
        } => {
            SHOWN.with(|shown| {
                shown
                    .borrow_mut()
                    .insert(key.clone(), (texture.clone(), duration))
            });
            for (overlay, shimmer, _, kind) in waiters(&key) {
                if let Some(shimmer) = shimmer.upgrade() {
                    overlay.remove_overlay(&shimmer);
                }
                show_thumbnail(&overlay, &texture, duration, kind);
            }
        }
        Reply::Failed { key } => {
            FAILED.with(|failed| failed.borrow_mut().insert(key.clone()));
            for (overlay, shimmer, name, _) in waiters(&key) {
                if let Some(shimmer) = shimmer.upgrade() {
                    overlay.remove_overlay(&shimmer);
                }
                overlay.add_overlay(&placeholder(&overlay, &name));
            }
        }
    }
}

/// The cards still on screen that waited for `key`.
fn waiters(key: &str) -> Vec<(gtk::Overlay, glib::WeakRef<gtk::Box>, String, FileKind)> {
    WAITING
        .with(|waiting| waiting.borrow_mut().remove(key))
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(overlay, shimmer, name, kind)| {
            Some((overlay.upgrade()?, shimmer, name, kind))
        })
        .collect()
}

/// Shows a thumbnail in `overlay`: a shimmer now, the picture once the
/// worker has made it (or a typed icon if it cannot be).
pub(in crate::window) fn fill_preview(
    overlay: &gtk::Overlay,
    key: Option<&str>,
    path: &std::path::Path,
    name: &str,
    kind: FileKind,
) {
    let Some(key) =
        key.filter(|_| matches!(kind, FileKind::Image | FileKind::Video | FileKind::Pdf))
    else {
        overlay.add_overlay(&placeholder(overlay, name));
        return;
    };
    if let Some((texture, duration)) = SHOWN.with(|shown| shown.borrow().get(key).cloned()) {
        show_thumbnail(overlay, &texture, duration, kind);
        return;
    }
    if FAILED.with(|failed| failed.borrow().contains(key)) {
        overlay.add_overlay(&placeholder(overlay, name));
        return;
    }
    let shimmer = gtk::Box::builder()
        .hexpand(true)
        .vexpand(true)
        .css_classes(["skeleton", "dl-skeleton"])
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    overlay.add_overlay(&shimmer);
    let first = WAITING.with(|waiting| {
        let mut waiting = waiting.borrow_mut();
        let entry = waiting.entry(key.to_string()).or_default();
        entry.push((
            overlay.downgrade(),
            shimmer.downgrade(),
            name.to_string(),
            kind,
        ));
        entry.len() == 1
    });
    if first {
        crate::thumbnails::request(key, path, kind);
    }
}

/// The picture, and for a video a play badge and its length.
fn show_thumbnail(
    overlay: &gtk::Overlay,
    texture: &gtk::gdk::Texture,
    duration: Option<Duration>,
    kind: FileKind,
) {
    let picture = gtk::Picture::builder()
        .paintable(texture)
        .content_fit(gtk::ContentFit::Cover)
        .can_shrink(true)
        .hexpand(true)
        .vexpand(true)
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    overlay.add_overlay(&picture);
    // A row's small tile has no room for a play badge or a length.
    if kind != FileKind::Video || overlay.widget_name() == TILE {
        return;
    }
    let badge = gtk::Box::builder()
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .css_classes(["play-badge"])
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    badge.append(&gtk::Image::from_icon_name("desklink-play-arrow-symbolic"));
    overlay.add_overlay(&badge);
    if let Some(duration) = duration {
        let length = text(&clock(duration), &["duration-chip", "numeric"]);
        length.set_halign(gtk::Align::End);
        length.set_valign(gtk::Align::End);
        overlay.add_overlay(&length);
    }
}

/// "1:05", or "1:02:05" past the hour.
pub(super) fn clock(duration: Duration) -> String {
    let seconds = duration.as_secs();
    match seconds / 3600 {
        0 => format!("{}:{:02}", seconds / 60, seconds % 60),
        hours => format!("{hours}:{:02}:{:02}", (seconds / 60) % 60, seconds % 60),
    }
}

/// Whether `widget` is a menu button whose menu is showing (it stays shown).
fn menu_open(widget: &gtk::Widget) -> bool {
    widget
        .downcast_ref::<gtk::MenuButton>()
        .and_then(|button| button.popover())
        .is_some_and(|popover| popover.is_visible())
}

/// Makes `widget` (laid over `overlay`) show only while the pointer is over
/// the row or focus is inside the widget: still reachable with Tab when
/// hidden, and shown when it gets there.
pub(in crate::window) fn reveal_on_hover(overlay: &gtk::Overlay, widget: &impl IsA<gtk::Widget>) {
    let widget = widget.as_ref();
    widget.set_opacity(0.0);
    let motion = gtk::EventControllerMotion::new();
    {
        let widget = widget.downgrade();
        motion.connect_enter(move |_, _, _| {
            if let Some(widget) = widget.upgrade() {
                widget.set_opacity(1.0);
            }
        });
    }
    {
        let widget = widget.downgrade();
        motion.connect_leave(move |_| {
            if let Some(widget) = widget.upgrade() {
                if !widget.has_focus() && !widget.is_focus() && !menu_open(&widget) {
                    widget.set_opacity(0.0);
                }
            }
        });
    }
    overlay.add_controller(motion);
    let focus = gtk::EventControllerFocus::new();
    {
        let widget = widget.downgrade();
        focus.connect_enter(move |_| {
            if let Some(widget) = widget.upgrade() {
                widget.set_opacity(1.0);
            }
        });
    }
    {
        let widget = widget.downgrade();
        focus.connect_leave(move |_| {
            if let Some(widget) = widget.upgrade() {
                if !menu_open(&widget) {
                    widget.set_opacity(0.0);
                }
            }
        });
    }
    widget.add_controller(focus);
}

/// A trailing action of a row that shows on hover or keyboard focus (the
/// row stays one click to open): "Show in folder", "Send again".
pub(in crate::window) fn hover_action(
    overlay: &gtk::Overlay,
    label: &str,
    tooltip: &str,
    accessible: &str,
    end_margin: i32,
    run: impl Fn(&gtk::Button) + 'static,
) -> gtk::Button {
    let action = ui_kit::button(ButtonKind::Text, label, None);
    action.set_halign(gtk::Align::End);
    action.set_valign(gtk::Align::Start);
    action.set_margin_top(14);
    action.set_margin_end(end_margin);
    // Over the row's own background, so text under it never shows through.
    action.add_css_class("files-hover-action");
    action.set_tooltip_text(Some(tooltip));
    action.update_property(&[gtk::accessible::Property::Label(accessible)]);
    action.connect_clicked(move |button| run(button));
    overlay.add_overlay(&action);
    reveal_on_hover(overlay, &action);
    action
}

/// The size column of a row: 72 px, tabular figures, ending at the row's edge.
pub(in crate::window) fn size_cell(text_: &str) -> gtk::Label {
    let cell = text(text_, &["dl-secondary", "numeric", "files-size"]);
    cell.set_xalign(1.0);
    cell.set_valign(gtk::Align::Center);
    cell
}

/// A file still where it was: a flat row of 52 px, the whole of it a button
/// that opens the file in the viewer, with Show in folder (received) or Send
/// again (sent) on hover or focus.
pub(super) fn file_row(
    win: &DesklinkWindow,
    entry: &LoggedFile,
    key: Option<&str>,
    device: &str,
    viewable: &Rc<Vec<LoggedFile>>,
    list: bool,
) -> gtk::Overlay {
    let kind = crate::thumbnails::kind_of(&entry.path);
    // A card (the picture over the words) or, in the list, a row (a small
    // picture beside them).
    let content = gtk::Box::builder()
        .orientation(if list {
            gtk::Orientation::Horizontal
        } else {
            gtk::Orientation::Vertical
        })
        .spacing(if list { 14 } else { 0 })
        .build();
    let tile = card_tile();
    if list {
        if let Some(base) = tile.child() {
            base.set_size_request(56, 56);
            base.set_hexpand(false);
        }
        tile.set_valign(gtk::Align::Center);
    } else if let Some(base) = tile.child() {
        // 4:3 over the 232 px card.
        base.set_height_request(174);
    }
    tile.add_css_class(tone_class(&entry.name));
    fill_preview(&tile, key, &entry.path, &entry.name, kind);
    // The extension, in mono, on the picture's corner.
    let extension = std::path::Path::new(&entry.name)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("file")
        .to_uppercase();
    if list {
        content.append(&tile);
    } else {
        // Over the picture, which arrives later and is laid over `tile`'s own
        // overlays.
        let badge = text(&extension, &["dl-ext-badge"]);
        badge.set_halign(gtk::Align::Start);
        badge.set_valign(gtk::Align::End);
        let top = gtk::Overlay::builder().child(&tile).build();
        top.add_overlay(&badge);
        content.append(&top);
    }
    let words = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(2)
        .valign(gtk::Align::Center)
        .hexpand(list)
        .css_classes(["dl-file-words"])
        .build();
    let name = ellipsized(&entry.name, &["files-name"]);
    name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    let sub = ellipsized(
        &if list {
            size_and_time(entry)
        } else {
            size_and_day(entry)
        }
        .to_uppercase(),
        &["dl-micro"],
    );
    if !list {
        // The card is a fixed width (`grid::follow_fixed`): the words take it.
        name.set_max_width_chars(1);
        sub.set_max_width_chars(1);
    }
    words.append(&name);
    // "3.1 MB · 12 MIN AGO", in mono; who it was with is in the tooltip.
    words.append(&sub);
    content.append(&words);
    let button = gtk::Button::builder()
        .child(&content)
        .css_classes(["files-cardbtn", "dl-file-card"])
        .tooltip_text(format!(
            "{} ({} {device})",
            entry.name,
            if entry.incoming { "from" } else { "to" }
        ))
        .build();
    let verb = if entry.incoming { "received" } else { "sent" };
    let place = if entry.incoming {
        format!(", saved in {}", crate::window::saved_in(&entry.path))
    } else {
        String::new()
    };
    button.update_property(&[gtk::accessible::Property::Label(&format!(
        "{}, {}, {verb} {}{place}",
        entry.name,
        crate::bucket_progress::size_words(entry.size),
        when(entry)
    ))]);
    let index = viewable
        .iter()
        .position(|file| file == entry)
        .unwrap_or_default();
    let (window, viewable) = (win.downgrade(), Rc::clone(viewable));
    let device = device.to_string();
    button.connect_clicked({
        let device = device.clone();
        move |_| {
            if let Some(window) = window.upgrade() {
                crate::window::viewer::show(&window, &viewable, index, &device);
            }
        }
    });
    let overlay = gtk::Overlay::builder()
        .child(&button)
        .css_classes(["files-item"])
        .build();
    let path = entry.path.clone();
    if entry.incoming {
        hover_action(
            &overlay,
            "Show in folder",
            "Show this file in its folder",
            &format!("Show {} in its folder", entry.name),
            14,
            move |button| {
                gtk::FileLauncher::new(Some(&gio::File::for_path(&path))).open_containing_folder(
                    button.root().and_downcast_ref::<gtk::Window>(),
                    gio::Cancellable::NONE,
                    crate::window::launched(
                        button.root().and_downcast::<gtk::Window>(),
                        "the folder",
                    ),
                );
            },
        );
    } else {
        let (window, device_id) = (win.downgrade(), entry.device_id.clone());
        hover_action(
            &overlay,
            "Send again",
            "Send this file again",
            &format!("Send {} again", entry.name),
            14,
            move |button| {
                let Some(daemon) = window.upgrade().and_then(|window| window.daemon()) else {
                    return;
                };
                daemon.send(DaemonCommand::SendFile(device_id.clone(), path.clone()));
                crate::window::toast_from(button, "Sending it again");
            },
        );
    }
    overlay
}

/// A file that has been moved or deleted since: said so, and Remove from
/// List; nothing to open.
pub(super) fn missing_row(win: &DesklinkWindow, entry: &LoggedFile, device: &str) -> gtk::Box {
    let row = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(10)
        .css_classes(["files-cardbtn", "files-item", "missing"])
        .build();
    let tile = card_tile();
    tile.add_overlay(&small_glyph(missing_glyph(&entry.name)));
    row.append(&tile);
    let name = ellipsized(&entry.name, &["files-name"]);
    name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    row.append(&name);
    row.append(&crate::window::wrapped(
        "File moved or deleted",
        &["dl-secondary"],
    ));
    row.append(&ellipsized(&row_line(entry, device), &["dl-secondary"]));
    let remove = ui_kit::button(ButtonKind::Tonal, "Remove from list", None);
    remove.set_halign(gtk::Align::Start);
    remove.update_property(&[gtk::accessible::Property::Label(&format!(
        "Remove {} from the list",
        entry.name
    ))]);
    let (window, gone) = (win.downgrade(), entry.clone());
    remove.connect_clicked(move |_| {
        crate::device_links::transfer_log::remove(&gone);
        if let Some(window) = window.upgrade() {
            if let Some(page) = window.imp().transfers.borrow().as_ref() {
                page.invalidate();
            }
            window.refresh_soon();
        }
    });
    row.append(&remove);
    row.update_property(&[gtk::accessible::Property::Label(&format!(
        "{}, moved or deleted",
        entry.name
    ))]);
    row
}
