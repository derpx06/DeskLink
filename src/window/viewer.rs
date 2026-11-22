//! The viewer for transferred files, inside DeskLink: an image to fit or at
//! full size (Ctrl+scroll or pinch to zoom), a video playing with its
//! controls, a PDF's pages (`pdf_view`), anything else with Open With… and
//! Show in Folder. Left and
//! Right page through the files; Escape closes.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gdk, gio, glib};

use super::ui_kit::{self, ButtonKind};
use super::DesklinkWindow;
use crate::device_links::transfer_log::LoggedFile;
use crate::thumbnails::{kind_of, FileKind};

/// What the viewer shows and how.
struct State {
    items: Vec<LoggedFile>,
    index: usize,
    device: String,
    /// `None` fits the image to the window; otherwise its scale.
    zoom: Option<f64>,
    /// The image shown, once loaded.
    texture: Option<gdk::Texture>,
    picture: Option<gtk::Picture>,
    /// The video playing, for Space and for stopping it.
    stream: Option<gtk::MediaStream>,
    /// The PDF shown, for zooming it.
    pdf: Option<Rc<super::pdf_view::PdfView>>,
}

struct Viewer {
    dialog: adw::Dialog,
    /// The header's title: the shared file row (picture, name, meta).
    title: gtk::Box,
    area: gtk::Box,
    zoom: gtk::Button,
    previous: gtk::Button,
    next: gtk::Button,
    toasts: adw::ToastOverlay,
    state: RefCell<State>,
    /// Bumped by every page turn: a decode for an earlier page is dropped.
    shown: Rc<std::cell::Cell<u64>>,
}

thread_local! {
    /// The viewer on screen. Its widgets' handlers hold it weakly.
    static OPEN: RefCell<Option<Rc<Viewer>>> = const { RefCell::new(None) };
}

/// Opens `items[index]` over `win`.
pub(super) fn show(win: &DesklinkWindow, items: &[LoggedFile], index: usize, device: &str) {
    if items.is_empty() || win.visible_dialog().is_some() {
        return;
    }
    let width = (f64::from(win.width()) * 0.86) as i32;
    let height = (f64::from(win.height()) * 0.86) as i32;
    let dialog = adw::Dialog::builder()
        .content_width(width.max(360))
        .content_height(height.max(320))
        .build();
    let title = gtk::Box::builder().hexpand(true).build();
    let header = adw::HeaderBar::builder().title_widget(&title).build();

    // An icon: the header must fit a phone-width window.
    let open_with = header_button("desklink-open-in-new-symbolic", "Open with…");
    let zoom = header_button("zoom-original-symbolic", "Actual size");
    let copy = header_button("desklink-content-copy-symbolic", "Copy");
    let folder = header_button("desklink-folder-symbolic", "Show in folder");
    let remove = header_button("list-remove-symbolic", "Remove from list");
    header.pack_start(&open_with);
    header.pack_end(&remove);
    header.pack_end(&folder);
    header.pack_end(&copy);
    header.pack_end(&zoom);

    let area = gtk::Box::builder()
        .hexpand(true)
        .vexpand(true)
        .css_classes(["viewer-area"])
        .build();
    let previous = side_button("go-previous-symbolic", "Previous file", gtk::Align::Start);
    let next = side_button("go-next-symbolic", "Next file", gtk::Align::End);
    let stage = gtk::Overlay::builder().child(&area).build();
    stage.add_overlay(&previous);
    stage.add_overlay(&next);
    let toasts = adw::ToastOverlay::new();
    toasts.set_child(Some(&stage));
    let toolbar = adw::ToolbarView::new();
    toolbar.add_css_class("viewer-shell");
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&toasts));
    dialog.set_child(Some(&toolbar));

    let viewer = Rc::new(Viewer {
        dialog: dialog.clone(),
        title,
        area,
        zoom: zoom.clone(),
        previous: previous.clone(),
        next: next.clone(),
        toasts,
        shown: Rc::default(),
        state: RefCell::new(State {
            items: items.to_vec(),
            index: index.min(items.len() - 1),
            device: device.to_string(),
            zoom: None,
            texture: None,
            picture: None,
            stream: None,
            pdf: None,
        }),
    });

    let weak = Rc::downgrade(&viewer);
    let with = move |action: fn(&Rc<Viewer>)| {
        let weak = weak.clone();
        move |_: &gtk::Button| {
            if let Some(viewer) = weak.upgrade() {
                action(&viewer);
            }
        }
    };
    previous.connect_clicked(with(|viewer| viewer.step(-1)));
    next.connect_clicked(with(|viewer| viewer.step(1)));
    zoom.connect_clicked(with(|viewer| viewer.toggle_zoom()));
    copy.connect_clicked(with(|viewer| viewer.copy()));
    folder.connect_clicked(with(|viewer| viewer.launch(true)));
    open_with.connect_clicked(with(|viewer| viewer.launch(false)));
    {
        let window = win.downgrade();
        let weak = Rc::downgrade(&viewer);
        remove.connect_clicked(move |_| {
            if let (Some(viewer), Some(window)) = (weak.upgrade(), window.upgrade()) {
                viewer.remove(&window);
            }
        });
    }

    // Left/Right page; Space plays and pauses a video. Escape is the
    // dialog's own. In the bubble phase, and never while a button or a
    // slider (the video's seek bar) has focus: those keys are theirs.
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Bubble);
    let weak = Rc::downgrade(&viewer);
    keys.connect_key_pressed(move |_, key, _, _| {
        let Some(viewer) = weak.upgrade() else {
            return glib::Propagation::Proceed;
        };
        let focus = viewer.dialog.root().and_then(|root| root.focus());
        if focus.is_some_and(|focus| focus.is::<gtk::Button>() || focus.is::<gtk::Range>()) {
            return glib::Propagation::Proceed;
        }
        match key {
            gdk::Key::Left => viewer.step(-1),
            gdk::Key::Right => viewer.step(1),
            gdk::Key::space => {
                let stream = viewer.state.borrow().stream.clone();
                match stream {
                    Some(stream) => stream.set_playing(!stream.is_playing()),
                    None => return glib::Propagation::Proceed,
                }
            }
            _ => return glib::Propagation::Proceed,
        }
        glib::Propagation::Stop
    });
    dialog.add_controller(keys);

    // Ctrl+scroll and pinch zoom an image.
    let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    scroll.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = Rc::downgrade(&viewer);
    scroll.connect_scroll(move |controller, _, dy| {
        let ctrl = controller
            .current_event_state()
            .contains(gdk::ModifierType::CONTROL_MASK);
        let pdf = weak
            .upgrade()
            .and_then(|viewer| viewer.state.borrow().pdf.clone());
        match weak.upgrade() {
            Some(_) if ctrl && pdf.is_some() => {
                if let Some(pdf) = pdf {
                    pdf.zoom_by(1.15_f64.powf(-dy));
                }
                glib::Propagation::Stop
            }
            Some(viewer) if ctrl => {
                let scale = viewer.scale();
                viewer.set_zoom(Some(scale * 1.15_f64.powf(-dy)));
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        }
    });
    viewer.area.add_controller(scroll);
    let pinch = gtk::GestureZoom::new();
    let base = Rc::new(std::cell::Cell::new(1.0));
    let (weak, start) = (Rc::downgrade(&viewer), Rc::clone(&base));
    pinch.connect_begin(move |_, _| {
        if let Some(viewer) = weak.upgrade() {
            let pdf = viewer.state.borrow().pdf.clone();
            start.set(pdf.map_or_else(|| viewer.scale(), |pdf| pdf.zoom()));
        }
    });
    let weak = Rc::downgrade(&viewer);
    pinch.connect_scale_changed(move |_, scale| {
        if let Some(viewer) = weak.upgrade() {
            let pdf = viewer.state.borrow().pdf.clone();
            match pdf {
                Some(pdf) => pdf.set_zoom(base.get() * scale),
                None => viewer.set_zoom(Some(base.get() * scale)),
            }
        }
    });
    viewer.area.add_controller(pinch);

    // The viewer lives while its dialog is open; a video stops with it.
    OPEN.with(|open| open.replace(Some(Rc::clone(&viewer))));
    dialog.connect_closed(|_| {
        if let Some(viewer) = OPEN.with(|open| open.take()) {
            if let Some(stream) = viewer.state.borrow_mut().stream.take() {
                stream.set_playing(false);
            }
        }
    });
    viewer.render();
    dialog.present(Some(win));
}

fn header_button(icon: &str, label: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .icon_name(icon)
        .tooltip_text(label)
        .build();
    button.update_property(&[gtk::accessible::Property::Label(label)]);
    button
}

fn side_button(icon: &str, label: &str, side: gtk::Align) -> gtk::Button {
    let button = gtk::Button::builder()
        .icon_name(icon)
        .tooltip_text(label)
        .halign(side)
        .valign(gtk::Align::Center)
        .margin_start(12)
        .margin_end(12)
        .css_classes(["circular", "viewer-step"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(label)]);
    button
}

/// "2.4 MB · 12 min ago · from Pixel 9", and "· 2 of 7" while there are
/// others to page to.
fn subtitle_words(file: &LoggedFile, way: &str, index: usize, count: usize) -> String {
    let base = format!("{} · {way}", super::transfers::size_and_time(file));
    if count > 1 {
        format!("{base} · {} of {count}", index + 1)
    } else {
        base
    }
}

impl Viewer {
    fn current(&self) -> Option<LoggedFile> {
        let state = self.state.borrow();
        state.items.get(state.index).cloned()
    }

    fn step(&self, by: isize) {
        let (index, count) = {
            let state = self.state.borrow();
            (state.index as isize + by, state.items.len() as isize)
        };
        if index < 0 || index >= count {
            return;
        }
        self.state.borrow_mut().index = index as usize;
        self.render();
    }

    /// Shows the current file.
    fn render(&self) {
        let Some(file) = self.current() else {
            self.dialog.close();
            return;
        };
        self.shown.set(self.shown.get() + 1);
        {
            let mut state = self.state.borrow_mut();
            if let Some(stream) = state.stream.take() {
                stream.set_playing(false);
            }
            state.zoom = None;
            state.texture = None;
            state.picture = None;
            state.pdf = None;
        }
        let (index, count, device) = {
            let state = self.state.borrow();
            (state.index, state.items.len(), state.device.clone())
        };
        let way = if file.incoming {
            format!("from {device}")
        } else {
            format!("sent to {device}")
        };
        while let Some(child) = self.title.first_child() {
            self.title.remove(&child);
        }
        let thumb = super::ui_kit::file_row::file_thumb(&file.path, &file.name, false);
        // The header bar is 47 px: the picture is the row's, drawn smaller.
        if let Some(base) = thumb.downcast_ref::<gtk::Overlay>().and_then(|o| o.child()) {
            base.set_size_request(32, 32);
        }
        self.title.append(&super::ui_kit::file_row::file_line(
            &thumb,
            &file.name,
            &subtitle_words(&file, &way, index, count),
        ));
        self.dialog.set_title(&file.name);
        self.previous.set_visible(index > 0);
        self.next.set_visible(index + 1 < count);
        while let Some(child) = self.area.first_child() {
            self.area.remove(&child);
        }
        let kind = kind_of(&file.path);
        self.zoom.set_visible(kind == FileKind::Image);
        self.update_zoom_button();
        match kind {
            FileKind::Image => self.show_image(&file),
            FileKind::Video => self.show_video(&file),
            FileKind::Pdf => {
                let pdf = super::pdf_view::open(&file.path);
                self.area.append(&pdf.root);
                self.state.borrow_mut().pdf = Some(pdf);
            }
            _ => self.show_other(&file),
        }
    }

    fn show_image(&self, file: &LoggedFile) {
        let picture = gtk::Picture::builder()
            .content_fit(gtk::ContentFit::Contain)
            .can_shrink(true)
            .hexpand(true)
            .vexpand(true)
            .alternative_text(&file.name)
            .build();
        let spinner = gtk::Spinner::builder()
            .spinning(true)
            .width_request(32)
            .height_request(32)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .build();
        let stage = gtk::Overlay::builder().child(&picture).build();
        stage.add_overlay(&spinner);
        let scroller = gtk::ScrolledWindow::builder()
            .hexpand(true)
            .vexpand(true)
            .child(&stage)
            .build();
        self.area.append(&scroller);
        self.state.borrow_mut().picture = Some(picture.clone());
        // Decoded on a worker: a large photo must not stall the window. Held
        // back a moment, so paging quickly decodes only where it stops.
        let (path, picture, spinner, area) = (
            file.path.clone(),
            picture.downgrade(),
            spinner.downgrade(),
            self.area.downgrade(),
        );
        let (shown, page) = (Rc::clone(&self.shown), self.shown.get());
        glib::spawn_future_local(async move {
            glib::timeout_future(std::time::Duration::from_millis(150)).await;
            if shown.get() != page {
                return;
            }
            let loaded = gio::spawn_blocking(move || load_bounded(&path)).await;
            if shown.get() != page {
                return;
            }
            if let Some(spinner) = spinner.upgrade() {
                spinner.set_visible(false);
            }
            match (loaded, picture.upgrade()) {
                (Ok(Ok(texture)), Some(picture)) => picture.set_paintable(Some(&texture)),
                (_, Some(_)) => {
                    if let Some(area) = area.upgrade() {
                        while let Some(child) = area.first_child() {
                            area.remove(&child);
                        }
                        let page = super::ui_kit::banner::empty_state(
                            "desklink-broken-image-symbolic",
                            "Can't open this image",
                            "It may be damaged, or in a format this computer can't show. Try Open with….",
                        );
                        page.root.set_hexpand(true);
                        page.root.set_valign(gtk::Align::Center);
                        area.append(&page.root);
                    }
                }
                _ => {}
            }
        });
    }

    fn show_video(&self, file: &LoggedFile) {
        let video = gtk::Video::builder()
            .file(&gio::File::for_path(&file.path))
            .autoplay(true)
            .hexpand(true)
            .vexpand(true)
            .css_classes(["viewer-video"])
            .build();
        video.update_property(&[gtk::accessible::Property::Label(&file.name)]);
        if let Some(stream) = video.media_stream() {
            stream.set_muted(false);
            self.state.borrow_mut().stream = Some(stream);
        }
        self.area.append(&video);
        video.grab_focus();
    }

    /// No picture: what it is, and the ways to open it.
    fn show_other(&self, file: &LoggedFile) {
        let page = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(14)
            .hexpand(true)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .build();
        let (content_type, _) = gio::content_type_guess(Some(&file.name), &[]);
        let glyph = gtk::CenterBox::builder()
            .halign(gtk::Align::Center)
            .css_classes(["viewer-other-glyph"])
            .center_widget(
                &gtk::Image::builder()
                    .icon_name(super::transfers::glyph_for(&file.name))
                    .pixel_size(48)
                    .accessible_role(gtk::AccessibleRole::Presentation)
                    .build(),
            )
            .build();
        page.append(&glyph);
        page.append(
            &gtk::Label::builder()
                .label(&file.name)
                .wrap(true)
                .justify(gtk::Justification::Center)
                .css_classes(["viewer-other-title"])
                .build(),
        );
        page.append(
            &gtk::Label::builder()
                .label(gio::content_type_get_description(&content_type))
                .css_classes(["dl-secondary"])
                .build(),
        );
        let buttons = gtk::FlowBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .homogeneous(false)
            .max_children_per_line(2)
            .column_spacing(8)
            .row_spacing(8)
            .halign(gtk::Align::Center)
            .margin_top(8)
            .build();
        let open = ui_kit::button(ButtonKind::Primary, "Open with…", None);
        let folder = ui_kit::button(ButtonKind::Outline, "Show in folder", None);
        let path = file.path.clone();
        open.connect_clicked(move |button| launch(button, &path, false));
        let path = file.path.clone();
        folder.connect_clicked(move |button| launch(button, &path, true));
        super::transfers::add_card(&buttons, &open);
        super::transfers::add_card(&buttons, &folder);
        page.append(&buttons);
        self.area.append(&page);
    }

    /// The image's scale now: its zoom, or what fitting it gives.
    fn scale(&self) -> f64 {
        let state = self.state.borrow();
        if let Some(zoom) = state.zoom {
            return zoom;
        }
        match (
            &state.picture,
            state.picture.as_ref().and_then(|p| p.paintable()),
        ) {
            (Some(picture), Some(paintable)) if paintable.intrinsic_width() > 0 => {
                let width = f64::from(picture.width()) / f64::from(paintable.intrinsic_width());
                let height = f64::from(picture.height()) / f64::from(paintable.intrinsic_height());
                width.min(height).max(0.05)
            }
            _ => 1.0,
        }
    }

    fn toggle_zoom(&self) {
        let fitted = self.state.borrow().zoom.is_none();
        self.set_zoom(fitted.then_some(1.0));
    }

    /// `None` fits the image; otherwise shows it at that scale, scrolling.
    fn set_zoom(&self, zoom: Option<f64>) {
        let zoom = zoom.map(|zoom| zoom.clamp(0.05, 8.0));
        let picture = {
            let mut state = self.state.borrow_mut();
            state.zoom = zoom;
            state.picture.clone()
        };
        if let Some(picture) = picture {
            match (zoom, picture.paintable()) {
                (Some(zoom), Some(paintable)) => picture.set_size_request(
                    (f64::from(paintable.intrinsic_width()) * zoom) as i32,
                    (f64::from(paintable.intrinsic_height()) * zoom) as i32,
                ),
                _ => picture.set_size_request(-1, -1),
            }
        }
        self.update_zoom_button();
    }

    fn update_zoom_button(&self) {
        let fitted = self.state.borrow().zoom.is_none();
        let (icon, label) = if fitted {
            ("zoom-original-symbolic", "Actual size")
        } else {
            ("zoom-fit-best-symbolic", "Fit to window")
        };
        self.zoom.set_icon_name(icon);
        self.zoom.set_tooltip_text(Some(label));
        self.zoom
            .update_property(&[gtk::accessible::Property::Label(label)]);
    }

    /// The image itself if it is one, else the file, to paste elsewhere.
    fn copy(&self) {
        let Some(file) = self.current() else {
            return;
        };
        let clipboard = self.dialog.clipboard();
        let texture = self
            .state
            .borrow()
            .picture
            .as_ref()
            .and_then(|picture| picture.paintable())
            .and_downcast::<gdk::Texture>();
        match texture {
            Some(texture) => clipboard.set_texture(&texture),
            None => {
                let files = gdk::FileList::from_array(&[gio::File::for_path(&file.path)]);
                clipboard
                    .set_content(Some(&gdk::ContentProvider::for_value(&files.to_value())))
                    .ok();
            }
        }
        self.toast("Copied");
    }

    fn launch(&self, in_folder: bool) {
        if let Some(file) = self.current() {
            launch(&self.dialog, &file.path, in_folder);
        }
    }

    /// Takes the file off the list (the file itself stays).
    fn remove(&self, window: &DesklinkWindow) {
        let Some(file) = self.current() else {
            return;
        };
        crate::device_links::transfer_log::remove(&file);
        {
            let mut state = self.state.borrow_mut();
            let index = state.index;
            state.items.remove(index);
            state.index = index.min(state.items.len().saturating_sub(1));
        }
        if let Some(page) = window.imp().transfers.borrow().as_ref() {
            page.invalidate();
        }
        window.refresh_soon();
        self.render();
    }

    fn toast(&self, message: &str) {
        let toast = adw::Toast::new(message);
        toast.set_use_markup(false);
        toast.set_timeout(2);
        self.toasts.add_toast(toast);
    }
}

/// Another app for `path` (asking which), or its folder.
fn launch(widget: &impl IsA<gtk::Widget>, path: &std::path::Path, in_folder: bool) {
    let launcher = gtk::FileLauncher::new(Some(&gio::File::for_path(path)));
    let window = widget.root().and_downcast::<gtk::Window>();
    let done = |result: Result<(), glib::Error>| {
        if let Err(error) = result {
            eprintln!("[UI] Could not open the file: {error}");
        }
    };
    if in_folder {
        launcher.open_containing_folder(window.as_ref(), gio::Cancellable::NONE, done);
    } else {
        launcher.set_always_ask(true);
        launcher.launch(window.as_ref(), gio::Cancellable::NONE, done);
    }
}

/// The most pixels an image is shown at: a huge one (a 30,000 px scan,
/// or a decompression bomb) is decoded scaled down instead of in full.
const MAX_VIEW_PIXELS: u64 = 64_000_000;
/// The longest side it is scaled to then.
const MAX_VIEW_SIDE: i32 = 8192;

/// `path` as a texture, never decoding more than [`MAX_VIEW_PIXELS`].
fn load_bounded(path: &std::path::Path) -> Result<gdk::Texture, glib::Error> {
    let huge = gtk::gdk_pixbuf::Pixbuf::file_info(path).is_some_and(|(_, width, height)| {
        u64::from(width.unsigned_abs()) * u64::from(height.unsigned_abs()) > MAX_VIEW_PIXELS
    });
    if huge {
        let pixbuf =
            gtk::gdk_pixbuf::Pixbuf::from_file_at_scale(path, MAX_VIEW_SIDE, MAX_VIEW_SIDE, true)?;
        #[allow(deprecated)]
        return Ok(gdk::Texture::for_pixbuf(&pixbuf));
    }
    gdk::Texture::from_filename(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file() -> LoggedFile {
        LoggedFile {
            ts: 0,
            device_id: "phone".into(),
            device_name: "Pixel".into(),
            name: "a.png".into(),
            path: std::path::PathBuf::from("/tmp/a.png"),
            size: 2048,
            incoming: true,
        }
    }

    #[test]
    fn the_title_says_where_you_are_among_the_files() {
        let alone = subtitle_words(&file(), "from Pixel", 0, 1);
        assert!(alone.ends_with("from Pixel"), "{alone}");
        let third = subtitle_words(&file(), "from Pixel", 2, 7);
        assert!(third.ends_with("· 3 of 7"), "{third}");
    }
}
