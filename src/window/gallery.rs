//! "From your device" (W12): the latest photos and screenshots a phone sent on
//! its own, the last region of the Files page. Each has Copy, Open, Save and Remove.

use std::path::{Path, PathBuf};

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use super::ui_kit;
use super::{toast_from, DesklinkWindow};
use crate::device_links::device::DeviceView;
use crate::device_links::gallery::{self, Item, STRIP_ITEMS};

const THUMB_W: i32 = 160;
const THUMB_H: i32 = 120;

/// The strip for `device`, or `None` while photos are off for it or nothing is
/// kept.
pub(super) fn strip(device: &DeviceView) -> Option<gtk::Box> {
    // Debug builds, for screenshots: the pictures in this folder, whatever
    // the device and the setting.
    #[cfg(debug_assertions)]
    if let Some(dir) = std::env::var_os("DESKLINK_FAKE_GALLERY") {
        let items: Vec<Item> = gallery::list_in(Path::new(&dir), "")
            .into_iter()
            .take(STRIP_ITEMS)
            .collect();
        return build(
            device,
            true,
            &items,
            crate::device_links::transfer_log::downloads_dir(),
        );
    }
    let on = crate::device_links::config::app_settings().accepts_gallery_from(&device.id);
    let items: Vec<Item> = gallery::list(&device.id)
        .into_iter()
        .take(STRIP_ITEMS)
        .collect();
    build(
        device,
        on,
        &items,
        crate::device_links::transfer_log::downloads_dir(),
    )
}

fn build(
    device: &DeviceView,
    on: bool,
    items: &[Item],
    downloads: Option<PathBuf>,
) -> Option<gtk::Box> {
    if items.is_empty() {
        return None;
    }
    if !on {
        return Some(kept_region(device));
    }
    // A region like the others: its head, then the strip, no card around.
    let card = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .build();
    let head = gtk::Box::builder()
        .spacing(8)
        .css_classes(["home-region-head"])
        .build();
    let heading = ui_kit::section_header("From your device");
    heading.set_wrap(false);
    heading.set_valign(gtk::Align::Center);
    head.append(&heading);
    let note = super::ellipsized("New photos and screenshots", &["dl-secondary"]);
    note.set_valign(gtk::Align::Center);
    note.set_tooltip_text(Some(&format!("Sent by {}", device.name)));
    head.append(&note);
    card.append(&head);
    let row = gtk::Box::builder().spacing(12).build();
    for item in items {
        let tile = tile(item, downloads.clone());
        // Four or more fill the column to its edge, like the lists above.
        if items.len() >= 4 {
            tile.set_hexpand(true);
        }
        row.append(&tile);
    }
    row.set_homogeneous(items.len() >= 4);
    card.append(
        &gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Automatic)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .child(&row)
            .build(),
    );
    Some(card)
}

/// With Accept photos off the strip is gone, but what was kept stays on disk
/// for days: one line says so and Remove all deletes it (after a question).
fn kept_region(device: &DeviceView) -> gtk::Box {
    let region = gtk::Box::builder().spacing(8).build();
    let note = super::ellipsized(
        &format!("Pictures kept from {} (Accept photos is off)", device.name),
        &["dl-secondary"],
    );
    note.set_hexpand(true);
    region.append(&note);
    let button = gtk::Button::with_label("Remove all");
    let id = device.id.clone();
    button.connect_clicked(move |button| {
        let id = id.clone();
        ask_remove(
            button,
            "Remove all kept pictures?",
            "They are deleted from this computer.",
            move || gallery::forget(&id),
        );
    });
    region.append(&button);
    region
}

/// Asks before deleting; `then` runs on "Remove".
fn ask_remove(button: &gtk::Button, heading: &str, body: &str, then: impl Fn() + 'static) {
    let dialog = ui_kit::alert(Some(heading), Some(body));
    dialog.add_response("cancel", "_Cancel");
    dialog.add_response("remove", "_Remove");
    dialog.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    let window = button.root().and_downcast::<DesklinkWindow>();
    let refresh = window.clone();
    dialog.connect_response(Some("remove"), move |_, _| {
        then();
        if let Some(window) = &refresh {
            window.refresh_soon();
        }
    });
    dialog.present(window.as_ref());
}

fn tile(item: &Item, downloads: Option<PathBuf>) -> gtk::Box {
    let tile = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(6)
        .width_request(THUMB_W)
        .css_classes(["files-gallery-tile"])
        .build();
    let picture = gtk::Picture::builder()
        .width_request(THUMB_W)
        .height_request(THUMB_H)
        .content_fit(gtk::ContentFit::Cover)
        .css_classes(["file-preview"])
        .build();
    picture.set_accessible_role(gtk::AccessibleRole::Img);
    picture.update_property(&[gtk::accessible::Property::Label(&item.name)]);
    load_thumbnail(&picture, item.path.clone());
    tile.append(&picture);
    let name = super::ellipsized(&item.name, &["dl-secondary"]);
    name.set_max_width_chars(20);
    tile.append(&name);
    let buttons = gtk::Box::builder().spacing(2).build();
    let make = |icon: &str, label: &str, run: Box<dyn Fn(&gtk::Button)>| {
        let button = ui_kit::icon_button(icon, label);
        button.update_property(&[gtk::accessible::Property::Label(&format!(
            "{label} {}",
            item.name
        ))]);
        button.connect_clicked(move |button| run(button));
        buttons.append(&button);
    };
    let path = item.path.clone();
    make(
        "desklink-content-copy-symbolic",
        "Copy",
        Box::new({
            let path = path.clone();
            move |button| copy_image(button, &path)
        }),
    );
    make(
        "desklink-open-in-new-symbolic",
        "Open",
        Box::new({
            let path = path.clone();
            move |button| open_image(button, &path)
        }),
    );
    make(
        "desklink-download-symbolic",
        "Save",
        Box::new({
            let (path, name) = (path.clone(), item.name.clone());
            move |button| match downloads.as_deref().map(|dir| save_to(dir, &path, &name)) {
                Some(Ok(saved)) => toast_from(
                    button,
                    &format!(
                        "Saved as {}",
                        saved.file_name().unwrap_or_default().to_string_lossy()
                    ),
                ),
                Some(Err(error)) => toast_from(
                    button,
                    &format!("Could not save it{}", super::because(&error.to_string())),
                ),
                None => toast_from(button, "There is no Downloads folder"),
            }
        }),
    );
    make(
        "desklink-delete-symbolic",
        "Remove",
        Box::new(move |button| {
            let path = path.clone();
            ask_remove(
                button,
                "Remove this picture?",
                "It is deleted from this computer.",
                // The page redraws on the new generation.
                move || {
                    gallery::remove(&path);
                },
            );
        }),
    );
    tile.append(&buttons);
    tile
}

/// What a decode hands back to the main thread.
struct Decoded {
    width: i32,
    height: i32,
    stride: usize,
    alpha: bool,
    bytes: glib::Bytes,
}

/// Decodes `path` (scaled to fit `fit`, or whole), unless its header claims
/// more than the clipboard bound of pixels. Runs on a worker thread.
fn decode_bounded(path: &Path, fit: Option<(i32, i32)>) -> Option<Decoded> {
    // A thumbnail is decoded scaled, so it may come from a bigger picture than
    // a whole copy (a 50 MP camera photo is stored and must show).
    let bound = if fit.is_some() {
        crate::image_limits::MAX_DECODE_PIXELS
    } else {
        crate::image_limits::MAX_CLIPBOARD_PIXELS
    };
    if !crate::image_limits::file_within_bounds(path, bound) {
        return None;
    }
    let pixbuf = match fit {
        Some((w, h)) => gtk::gdk_pixbuf::Pixbuf::from_file_at_scale(path, w, h, true),
        None => gtk::gdk_pixbuf::Pixbuf::from_file(path),
    }
    .ok()?;
    Some(Decoded {
        width: pixbuf.width(),
        height: pixbuf.height(),
        stride: pixbuf.rowstride() as usize,
        alpha: pixbuf.has_alpha(),
        bytes: pixbuf.read_pixel_bytes(),
    })
}

impl Decoded {
    fn texture(&self) -> gdk::MemoryTexture {
        let format = if self.alpha {
            gdk::MemoryFormat::R8g8b8a8
        } else {
            gdk::MemoryFormat::R8g8b8
        };
        gdk::MemoryTexture::new(self.width, self.height, format, &self.bytes, self.stride)
    }
}

/// How many thumbnails decode at once: a phone can send twenty a minute, and
/// each decode is a transient allocation.
const MAX_DECODING: usize = 2;

thread_local! {
    static WAITING: std::cell::RefCell<std::collections::VecDeque<(glib::WeakRef<gtk::Picture>, PathBuf)>> =
        const { std::cell::RefCell::new(std::collections::VecDeque::new()) };
    static DECODING: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Queues a thumbnail: read and scaled off the main thread, two at a time
/// (a picture gdk-pixbuf cannot read, or one claiming too many pixels, stays
/// blank).
fn load_thumbnail(picture: &gtk::Picture, path: PathBuf) {
    WAITING.with(|waiting| waiting.borrow_mut().push_back((picture.downgrade(), path)));
    pump_thumbnails();
}

fn pump_thumbnails() {
    while DECODING.with(std::cell::Cell::get) < MAX_DECODING {
        let Some((weak, path)) = WAITING.with(|waiting| waiting.borrow_mut().pop_front()) else {
            return;
        };
        // A tile that has gone is not decoded.
        if weak.upgrade().is_none() {
            continue;
        }
        DECODING.with(|n| n.set(n.get() + 1));
        glib::spawn_future_local(async move {
            let decoded = gio::spawn_blocking(move || {
                decode_bounded(&path, Some((THUMB_W * 2, THUMB_H * 2)))
            })
            .await;
            DECODING.with(|n| n.set(n.get().saturating_sub(1)));
            if let Some(picture) = weak.upgrade() {
                match decoded {
                    Ok(Some(decoded)) => picture.set_paintable(Some(&decoded.texture())),
                    // Not readable here (HEIC without its loader, or too large):
                    // a picture icon, with the file name under it, not a blank tile.
                    _ => {
                        let icon = gtk::IconTheme::for_display(&picture.display()).lookup_icon(
                            "image-x-generic-symbolic",
                            &[],
                            64,
                            picture.scale_factor(),
                            gtk::TextDirection::None,
                            gtk::IconLookupFlags::empty(),
                        );
                        picture.set_content_fit(gtk::ContentFit::ScaleDown);
                        picture.set_paintable(Some(&icon));
                    }
                }
            }
            pump_thumbnails();
        });
    }
}

/// The picture to the clipboard: decoded off the main thread and bounded (an
/// image that claims more than the clipboard bound is not decoded).
pub(super) fn copy_image(widget: &impl IsA<gtk::Widget>, path: &Path) {
    let (widget, path) = (widget.clone().upcast::<gtk::Widget>(), path.to_path_buf());
    glib::spawn_future_local(async move {
        let decoded = gio::spawn_blocking(move || decode_bounded(&path, None)).await;
        match decoded {
            Ok(Some(decoded)) => {
                widget.clipboard().set_texture(&decoded.texture());
                toast_from(&widget, "Copied");
            }
            _ => toast_from(
                &widget,
                "Could not copy it: it is too big or not a picture DeskLink can read. Use Open or Save instead",
            ),
        }
    });
}

fn open_image(widget: &impl IsA<gtk::Widget>, path: &Path) {
    let window = widget.root().and_downcast::<gtk::Window>();
    gtk::FileLauncher::new(Some(&gio::File::for_path(path))).launch(
        window.as_ref(),
        gio::Cancellable::NONE,
        crate::window::launched(window.clone(), "the picture"),
    );
}

/// `name`, or `name (2)`, `name (3)`... in `dir`.
fn free_name(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => (stem, format!(".{ext}")),
        _ => (name, String::new()),
    };
    (2..)
        .map(|n| dir.join(format!("{stem} ({n}){ext}")))
        .find(|path| !path.exists())
        .unwrap_or(first)
}

/// A copy into the Downloads folder; never overwrites.
fn save_to(dir: &Path, from: &Path, name: &str) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    // `create_new`: a name taken between the check and the copy is never
    // overwritten; the next free one is tried.
    for _ in 0..16 {
        let target = free_name(dir, name);
        let mut out = match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
        {
            Ok(out) => out,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.to_string()),
        };
        let copied =
            std::fs::File::open(from).and_then(|mut input| std::io::copy(&mut input, &mut out));
        if let Err(error) = copied {
            let _ = std::fs::remove_file(&target);
            return Err(error.to_string());
        }
        return Ok(target);
    }
    Err("no free name".to_string())
}

impl DesklinkWindow {
    /// A toast for each image that arrived since the last look.
    pub(super) fn show_gallery_arrivals(&self, devices: &[DeviceView]) {
        for arrived in gallery::take_arrived() {
            let phone = devices
                .iter()
                .find(|device| device.id == arrived.device_id)
                .map_or("your device", |device| device.name.as_str());
            self.notify_if_unseen(
                "desklink-gallery-arrived",
                &format!("Photo or screenshot from {phone}"),
                "It is on the Files page, ready to copy or save.",
            );
            let toast = adw::Toast::new(&format!("Photo or screenshot from {phone}"));
            toast.set_use_markup(false);
            toast.set_timeout(8);
            toast.set_button_label(Some("Copy"));
            let (window, path) = (self.downgrade(), arrived.path);
            toast.connect_button_clicked(move |_| {
                if let Some(window) = window.upgrade() {
                    copy_image(&window, &path);
                }
            });
            self.queue_toast(&toast);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("desklink-gallery-ui-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Copy and thumbnails never decode what claims more than the bound: a
    /// 60,000 x 60,000 header is refused unread, a small picture is decoded.
    /// (Needs a display for the pixbuf loaders.)
    #[test]
    fn a_decompression_bomb_is_not_decoded_for_copy_or_thumbnail() {
        crate::test_display::run(|| {
            let d = dir();
            let bomb = d.join("bomb.png");
            std::fs::write(&bomb, crate::image_limits::test_bomb_png()).unwrap();
            assert!(decode_bounded(&bomb, None).is_none(), "copy");
            assert!(
                decode_bounded(&bomb, Some((320, 240))).is_none(),
                "thumbnail"
            );
            let small = d.join("small.png");
            let pixbuf =
                gtk::gdk_pixbuf::Pixbuf::new(gtk::gdk_pixbuf::Colorspace::Rgb, false, 8, 3, 2)
                    .unwrap();
            std::fs::write(&small, pixbuf.save_to_bufferv("png", &[]).unwrap()).unwrap();
            let whole = decode_bounded(&small, None).expect("a small picture");
            assert_eq!((whole.width, whole.height), (3, 2));
            assert!(decode_bounded(&small, Some((320, 240))).is_some());
        });
    }

    /// At most two thumbnails decode at once, however many tiles are waiting.
    #[test]
    fn thumbnails_decode_two_at_a_time() {
        crate::test_display::run(|| {
            let d = dir();
            let path = d.join("t.png");
            let pixbuf =
                gtk::gdk_pixbuf::Pixbuf::new(gtk::gdk_pixbuf::Colorspace::Rgb, false, 8, 3, 2)
                    .unwrap();
            std::fs::write(&path, pixbuf.save_to_bufferv("png", &[]).unwrap()).unwrap();
            // Other tests share this queue on this thread: let theirs finish.
            let context = glib::MainContext::default();
            for _ in 0..500 {
                while context.iteration(false) {}
                if DECODING.with(std::cell::Cell::get) == 0
                    && WAITING.with(|w| w.borrow().is_empty())
                {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            let pictures: Vec<gtk::Picture> = (0..12).map(|_| gtk::Picture::new()).collect();
            for picture in &pictures {
                load_thumbnail(picture, path.clone());
            }
            assert_eq!(DECODING.with(std::cell::Cell::get), MAX_DECODING);
            assert_eq!(WAITING.with(|w| w.borrow().len()), 12 - MAX_DECODING);
            for _ in 0..200 {
                while context.iteration(false) {}
                if pictures.iter().all(|p| p.paintable().is_some()) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            assert!(
                pictures.iter().all(|p| p.paintable().is_some()),
                "all painted"
            );
            assert_eq!(DECODING.with(std::cell::Cell::get), 0);
        });
    }

    #[test]
    fn saving_never_overwrites_and_keeps_the_extension() {
        let (from, downloads) = (dir(), dir());
        let image = from.join("x");
        std::fs::write(&image, b"png").unwrap();
        let first = save_to(&downloads, &image, "shot.png").unwrap();
        let second = save_to(&downloads, &image, "shot.png").unwrap();
        let third = save_to(&downloads, &image, "shot.png").unwrap();
        let names: Vec<_> = [first, second, third]
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["shot.png", "shot (2).png", "shot (3).png"]);
        assert_eq!(free_name(&downloads, "noext").file_name().unwrap(), "noext");
    }

    fn all_buttons(widget: &gtk::Widget, found: &mut Vec<gtk::Button>) {
        if let Some(button) = widget.downcast_ref::<gtk::Button>() {
            found.push(button.clone());
        }
        let mut child = widget.first_child();
        while let Some(next) = child {
            all_buttons(&next, found);
            child = next.next_sibling();
        }
    }

    /// The strip shows at most twelve tiles, only while photos are on and
    /// something is kept; Save puts a copy in Downloads and Remove deletes the
    /// kept file. (Needs a display.)
    #[test]
    fn the_strip_shows_the_latest_twelve_and_save_and_remove_work() {
        crate::test_display::run(|| {
            let info = crate::device_links::device_info::DeviceInfo::local(
                "gallery-ui-phone".into(),
                "Pixel".into(),
            );
            let device = DeviceView::from_info(&info, "10.0.0.2".into(), true);
            let (src, downloads) = (dir(), dir());
            let root = gallery::root().unwrap();
            for n in 0..14u64 {
                let part = src.join(format!("p{n}"));
                std::fs::write(&part, b"\x89PNG\r\n\x1a\nxxxx").unwrap();
                gallery::store_in(&root, &device.id, &format!("s{n}.png"), &part, 1000 + n)
                    .unwrap();
            }
            let items: Vec<Item> = gallery::list_in(&root, &device.id)
                .into_iter()
                .take(STRIP_ITEMS)
                .collect();
            assert_eq!(items.len(), 12);
            assert_eq!(items[0].name, "s13.png", "newest first");
            // Off with pictures kept: only "Remove all" is shown.
            let kept = build(&device, false, &items, None).expect("kept region");
            let mut kept_buttons = Vec::new();
            all_buttons(kept.upcast_ref(), &mut kept_buttons);
            assert_eq!(kept_buttons.len(), 1);
            assert_eq!(kept_buttons[0].label().as_deref(), Some("Remove all"));
            assert!(
                build(&device, false, &[], None).is_none(),
                "off, nothing kept"
            );
            assert!(build(&device, true, &[], None).is_none(), "nothing kept");
            let card = build(&device, true, &items, Some(downloads.clone())).unwrap();
            let mut buttons = Vec::new();
            all_buttons(card.upcast_ref(), &mut buttons);
            assert_eq!(buttons.len(), 12 * 4, "Copy, Open, Save, Remove each");
            let label_of = |b: &gtk::Button| b.tooltip_text().unwrap().to_string();
            let save = buttons.iter().find(|b| label_of(b) == "Save").unwrap();
            save.emit_clicked();
            assert!(downloads.join("s13.png").exists(), "a copy in Downloads");
            // The Remove button asks first (a dialog); what it runs on "Remove":
            assert!(buttons.iter().any(|b| label_of(b) == "Remove"));
            gallery::remove(&items[0].path);
            assert!(!items[0].path.exists(), "the kept file is gone");
            assert_eq!(gallery::list_in(&root, &device.id).len(), 13);
            gallery::forget(&device.id);
        });
    }
}
