//! Small building blocks shared by the pages: labels, icon squares and
//! buttons, page links, the confirm dialog, picking and dropping files to send.
//!
//! Sibling edges: none (the parent's helpers only).

use super::*;

// ── Small building blocks shared by the pages ─────────────────────────────

/// A label with classes, left-aligned.
pub(super) fn text(label: &str, classes: &[&str]) -> gtk::Label {
    gtk::Label::builder()
        .label(label)
        .xalign(0.0)
        .use_markup(false)
        .css_classes(classes.to_vec())
        .build()
}

/// The same, ellipsized at the end. When it is cut, hovering it (or Orca's
/// description) gives the whole text.
pub(super) fn ellipsized(label: &str, classes: &[&str]) -> gtk::Label {
    let label = text(label, classes);
    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    tooltip_when_cut(&label);
    label
}

/// Hovering `label` gives its whole text when it is drawn cut short (it
/// shows nothing while it fits).
pub(super) fn tooltip_when_cut(label: &gtk::Label) {
    label.set_has_tooltip(true);
    label.connect_query_tooltip(|label, _, _, _, tooltip| {
        if label.layout().is_ellipsized() {
            tooltip.set_text(Some(&label.text()));
            true
        } else {
            false
        }
    });
}

/// The same, wrapping onto more lines instead of being cut: for what the
/// person must read in full (a status, a reason, a name that matters).
pub(super) fn wrapped(label: &str, classes: &[&str]) -> gtk::Label {
    let label = text(label, classes);
    label.set_wrap(true);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    label
}

/// Asks before `confirm`ing something that cuts the phone off.
pub(crate) fn confirm(
    parent: &impl IsA<gtk::Widget>,
    heading: &str,
    body: &str,
    action: &str,
    confirm: impl Fn() + 'static,
) {
    let dialog = crate::window::ui_kit::alert(Some(heading), Some(body));
    dialog.add_responses(&[("cancel", "_Cancel"), ("go", action)]);
    dialog.set_response_appearance("go", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    dialog.choose(parent, gio::Cancellable::NONE, move |response| {
        if response == "go" {
            confirm();
        }
    });
}

/// Where the last files sent from were picked: `~/.config/desklink/send-folder`.
fn send_folder_path() -> Option<std::path::PathBuf> {
    Some(dirs::config_dir()?.join("desklink").join("send-folder"))
}

/// A file dialog for sending, opened in the folder files were last sent from.
pub(crate) fn send_files_dialog(title: &str) -> gtk::FileDialog {
    let dialog = gtk::FileDialog::builder().title(title).modal(true).build();
    let folder = send_folder_path()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .map(std::path::PathBuf::from)
        .filter(|folder| folder.is_dir());
    if let Some(folder) = folder {
        dialog.set_initial_folder(Some(&gio::File::for_path(folder)));
    }
    dialog
}

/// Remembers the folder of the first of `files` for [`send_files_dialog`].
pub(crate) fn remember_send_folder(files: &gio::ListModel) {
    let folder = files
        .item(0)
        .and_downcast::<gio::File>()
        .and_then(|file| file.path())
        .and_then(|path| path.parent().map(std::path::Path::to_path_buf));
    if let (Some(folder), Some(path)) = (folder, send_folder_path()) {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, folder.to_string_lossy().as_bytes());
    }
}

/// Asks for files and sends each to `id`.
pub(super) fn pick_and_send_files(daemon: &DaemonHandle, id: &str, widget: &impl IsA<gtk::Widget>) {
    let Some(root) = widget.root().and_downcast::<gtk::Window>() else {
        return;
    };
    let dialog = send_files_dialog("Select files to send");
    let (daemon, id) = (daemon.clone(), id.to_string());
    dialog.open_multiple(Some(&root), gio::Cancellable::NONE, move |result| {
        let Ok(files) = result else {
            return;
        };
        remember_send_folder(&files);
        for file in files.iter::<gio::File>().flatten() {
            if let Some(path) = file.path() {
                debug_log!("[UI] Selected file to send: {:?}", path);
                daemon.send(DaemonCommand::SendFile(id.clone(), path));
            }
        }
    });
}

/// Where a drag is, for a place that takes drops itself.
pub(super) enum Drag {
    Over,
    Left,
    Dropped,
}

/// The window says "Drop to send to Pixel 9" while files are over it. Not over
/// a place that takes them itself; and the window does not hear of a drop there,
/// so its words would stay.
pub(super) fn own_drop(place: &gtk::Widget, drag: Drag) {
    let Some(window) = place.root().and_downcast::<DesklinkWindow>() else {
        return;
    };
    let (hint, whole) = (window.imp().drop_hint.get(), window.imp().split_view.get());
    match drag {
        Drag::Over => hint.set_visible(false),
        Drag::Left => hint.set_visible(whole.has_css_class("drop-over")),
        Drag::Dropped => {
            whole.remove_css_class("drop-over");
            hint.set_visible(false);
        }
    }
}

/// Lets files be dropped on `target`, sent to the device `resolve` names
/// (with the daemon), or refused with a word why when it names none. Folders
/// are refused too: only files travel. `hover(true)` while files are dragged
/// over `target` and a phone can take them, `hover(false)` when they leave
/// or drop.
pub(super) fn accept_dropped_files_hover(
    target: &impl IsA<gtk::Widget>,
    resolve: impl Fn() -> Option<(DaemonHandle, String)> + 'static,
    hover: impl Fn(bool) + 'static,
) {
    let drop = gtk::DropTarget::new(
        gtk::gdk::FileList::static_type(),
        gtk::gdk::DragAction::COPY,
    );
    let resolve = std::rc::Rc::new(resolve);
    let hover = std::rc::Rc::new(hover);
    {
        let (resolve, hover) = (resolve.clone(), hover.clone());
        drop.connect_enter(move |drop, _, _| {
            if let Some(place) = drop.widget() {
                own_drop(&place, Drag::Over);
            }
            hover(resolve().is_some());
            gtk::gdk::DragAction::COPY
        });
    }
    {
        let hover = hover.clone();
        drop.connect_leave(move |drop| {
            hover(false);
            if let Some(place) = drop.widget() {
                own_drop(&place, Drag::Left);
            }
        });
    }
    let widget = target.as_ref().downgrade();
    drop.connect_drop(move |drop, value, _, _| {
        hover(false);
        if let Some(place) = drop.widget() {
            own_drop(&place, Drag::Dropped);
        }
        let Ok(files) = value.get::<gtk::gdk::FileList>() else {
            return false;
        };
        let say = |message: &str| {
            if let Some(widget) = widget.upgrade() {
                toast_from(&widget, message);
            }
        };
        let Some((daemon, id)) = resolve() else {
            say("Files can be sent once the device is connected.");
            // Said: handled. (false would pass the drop to a target around
            // this one, which says it again.)
            return true;
        };
        let (mut folders, mut remote) = (0, 0);
        for file in files.files() {
            match file.path() {
                // A local stat only; a remote location has no path at all.
                Some(path) if std::fs::metadata(&path).is_ok_and(|meta| meta.is_dir()) => {
                    folders += 1
                }
                Some(path) => {
                    daemon.send(DaemonCommand::SendFile(id.clone(), path));
                }
                None => remote += 1,
            }
        }
        if folders > 0 {
            say("Folders can't be sent. Drop the files inside instead.");
        } else if remote > 0 {
            say("Only files stored on this computer can be sent.");
        }
        true
    });
    target.add_controller(drop);
}
