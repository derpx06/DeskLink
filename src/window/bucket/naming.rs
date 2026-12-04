//! Naming a folder (or renaming an item) where it is, in the list or grid,
//! instead of in a dialog: the entry sits right after the folder icon, Enter
//! keeps the name, Esc drops it. Edit-then-create: "New folder" draws a
//! placeholder row or tile and nothing exists on disk until Enter, so Esc has
//! nothing to undo, and the folder is made by the worker's `new_folder` (the
//! one path, which also keeps the name unique).
//!
//! The state (`Edit`) lives here, not in the widgets: the page is drawn again
//! whenever the sync moves, and the entry comes back with what was typed.

use super::*;

/// The leaf the placeholder item carries; no real name can (control char).
const PLACEHOLDER: &str = "\u{1}new";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Target {
    /// A new folder in this Bucket folder ("" the top).
    Create(String),
    /// This item (its full path on disk).
    Rename(PathBuf),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Edit {
    pub(super) target: Target,
    pub(super) text: String,
    pub(super) error: Option<String>,
    /// The text was selected when the entry first showed; not again.
    pub(super) selected: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Decision {
    Commit(String),
    Stay(String),
}

/// What Enter does with `typed`. `siblings` are the names beside it, `own`
/// the item's current name when renaming.
pub(super) fn decide(
    creating: bool,
    typed: &str,
    siblings: &[String],
    own: Option<&str>,
) -> Decision {
    let taken = |name: &str| {
        let folded = folders::fold_name(name);
        siblings
            .iter()
            .any(|other| Some(other.as_str()) != own && folders::fold_name(other) == folded)
    };
    let name = typed.trim();
    if name.is_empty() {
        if !creating {
            return Decision::Stay("Type a name".into());
        }
        let first = "New folder".to_string();
        return Decision::Commit(
            std::iter::once(first)
                .chain((2..).map(|n| format!("New folder {n}")))
                .find(|name| !taken(name))
                .unwrap_or_default(),
        );
    }
    if !folders::name_ok(name) || name.starts_with('.') {
        return Decision::Stay(
            "That name cannot be used. Leave out / \\ : and dots at the ends.".into(),
        );
    }
    if Some(name) == own {
        return Decision::Commit(name.to_string());
    }
    if taken(name) {
        return Decision::Stay(if creating {
            "A folder with this name already exists".into()
        } else {
            "Something with that name is already there".into()
        });
    }
    Decision::Commit(name.to_string())
}

thread_local! {
    static EDIT: std::cell::RefCell<Option<Edit>> = const { std::cell::RefCell::new(None) };
    /// The open Bucket's folder on disk, for F2.
    static ROOT: std::cell::RefCell<PathBuf> = std::cell::RefCell::new(PathBuf::new());
}

pub(super) fn set_root(root: &Path) {
    ROOT.with(|cell| *cell.borrow_mut() = root.to_path_buf());
}

pub(super) fn root() -> PathBuf {
    ROOT.with(|cell| cell.borrow().clone())
}

pub(super) fn current_edit() -> Option<Edit> {
    EDIT.with(|edit| edit.borrow().clone())
}

fn start(target: Target, text: &str) {
    EDIT.with(|edit| {
        *edit.borrow_mut() = Some(Edit {
            target,
            text: text.to_string(),
            error: None,
            selected: false,
        });
    });
    redraw();
}

/// "New folder" here.
pub(super) fn begin_create() {
    if current_depth() < folders::MAX_BUCKET_DEPTH {
        start(Target::Create(current()), "New folder");
    }
}

/// F2 or "Rename" on the item at `path`.
pub(super) fn begin_rename(path: &Path) {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    start(Target::Rename(path.to_path_buf()), name);
}

pub(super) fn cancel() {
    if EDIT.with(|edit| edit.borrow_mut().take()).is_some() {
        redraw();
    }
}

/// Whether a placeholder for a new folder shows in `here`.
pub(super) fn creating_in(here: &str) -> bool {
    matches!(current_edit(), Some(Edit { target: Target::Create(parent), .. }) if parent == here)
}

/// The item the placeholder row or tile is drawn from.
pub(super) fn placeholder(here: &str) -> Item {
    Item {
        dir: true,
        path: if here.is_empty() {
            PLACEHOLDER.to_string()
        } else {
            format!("{here}/{PLACEHOLDER}")
        },
        size: 0,
        mtime: 0,
        from: Side::Desk,
        state: ItemState::Synced,
    }
}

/// The widget that replaces `item`'s row (`list`) or tile while it is being
/// named, or `None` when it is not.
pub(super) fn inline(item: &Item, level: &Level, list: bool) -> Option<gtk::Overlay> {
    let edit = current_edit()?;
    let creating = match &edit.target {
        Target::Create(parent) => {
            if item.path != placeholder(parent).path {
                return None;
            }
            true
        }
        Target::Rename(path) => {
            if *path != level.root.join(&item.path) {
                return None;
            }
            false
        }
    };
    let field = name_field(&edit, creating, item, level);
    let content = if list {
        let row = gtk::Box::builder()
            .spacing(12)
            .css_classes(["files-li", "bucket-naming"])
            .build();
        row.append(&gtk::Box::builder().width_request(18).build());
        row.append(&tint_icon(
            &item.path,
            item.dir,
            28,
            if item.dir {
                "blue"
            } else {
                tint_for(&item.path, false)
            },
        ));
        row.append(&field);
        row
    } else {
        let card = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .width_request(168)
            .css_classes(["bucket-naming"])
            .build();
        let preview = crate::window::transfers::card_tile();
        preview.remove_css_class("files-thumb-clip");
        preview.add_css_class("bucket-tile-preview");
        preview.add_css_class(if item.dir {
            "dl-tint-blue"
        } else {
            "dl-tint-grey"
        });
        if let Some(base) = preview.child() {
            base.set_size_request(-1, 112);
            base.set_hexpand(true);
        }
        preview.add_overlay(
            &gtk::Image::builder()
                .icon_name(if item.dir {
                    "desklink-folder-symbolic"
                } else {
                    crate::window::transfers::glyph_for(&item.path)
                })
                .pixel_size(36)
                .halign(gtk::Align::Center)
                .valign(gtk::Align::Center)
                .accessible_role(gtk::AccessibleRole::Presentation)
                .build(),
        );
        card.append(&preview);
        card.append(&field);
        card
    };
    Some(
        gtk::Overlay::builder()
            .child(&content)
            .css_classes(["files-item"])
            .build(),
    )
}

/// The entry, and under it the plain-words error when there is one.
fn name_field(edit: &Edit, creating: bool, item: &Item, level: &Level) -> gtk::Box {
    let field = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(4)
        .hexpand(true)
        .valign(gtk::Align::Center)
        .build();
    let entry = gtk::Entry::builder()
        .text(&edit.text)
        .hexpand(true)
        .css_classes(["bucket-name-entry"])
        .build();
    entry.update_property(&[gtk::accessible::Property::Label(if creating {
        "Name the new folder"
    } else {
        "New name"
    })]);
    field.append(&entry);
    if let Some(error) = &edit.error {
        let label = text(error, &["dl-error-text", "caption"]);
        label.set_wrap(true);
        label.set_xalign(0.0);
        label.set_accessible_role(gtk::AccessibleRole::Alert);
        field.append(&label);
        entry.add_css_class("error");
    }
    let first = !edit.selected;
    entry.connect_map(move |entry| {
        let entry = entry.clone();
        glib::idle_add_local_once(move || {
            entry.grab_focus();
            if first {
                entry.select_region(0, -1);
            } else {
                entry.set_position(-1);
            }
        });
    });
    if first {
        EDIT.with(|edit| {
            if let Some(edit) = edit.borrow_mut().as_mut() {
                edit.selected = true;
            }
        });
    }
    entry.connect_changed(|entry| {
        EDIT.with(|edit| {
            if let Some(edit) = edit.borrow_mut().as_mut() {
                edit.text = entry.text().to_string();
            }
        });
    });
    let here = folders::parent_of(&item.path);
    let siblings: Vec<String> = level
        .view
        .items
        .iter()
        .filter(|other| folders::parent_of(&other.path) == here)
        .map(|other| leaf(&other.path).to_string())
        .collect();
    let own = (!creating).then(|| leaf(&item.path).to_string());
    let device = level.device.id.clone();
    entry.connect_activate(move |entry| {
        confirm(&device, entry.text().as_str(), &siblings, own.as_deref());
    });
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(|_, key, _, _| {
        if key == gdk::Key::Escape {
            cancel();
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    entry.add_controller(keys);
    field
}

fn confirm(device: &str, typed: &str, siblings: &[String], own: Option<&str>) {
    let Some(edit) = current_edit() else {
        return;
    };
    let creating = matches!(edit.target, Target::Create(_));
    let mut decision = decide(creating, typed, siblings, own);
    if let Decision::Commit(name) = &decision {
        match &edit.target {
            Target::Create(parent) => {
                crate::window::folder_queued(folders::new_folder(device, parent, name));
            }
            Target::Rename(path) => {
                if let Err(error) = rename_to(path, name) {
                    decision = Decision::Stay(error);
                }
            }
        }
    }
    match decision {
        Decision::Commit(_) => {
            EDIT.with(|edit| edit.borrow_mut().take());
        }
        Decision::Stay(error) => EDIT.with(|edit| {
            if let Some(edit) = edit.borrow_mut().as_mut() {
                edit.text = typed.to_string();
                edit.error = Some(error);
            }
        }),
    }
    redraw();
}

#[cfg(debug_assertions)]
pub(super) fn debug(what: &str) {
    match what {
        "rename" | "rename-error" => begin_rename(&root().join("Sunset at the pier.jpg")),
        _ => begin_create(),
    }
    if what.ends_with("-error") {
        EDIT.with(|edit| {
            if let Some(edit) = edit.borrow_mut().as_mut() {
                edit.selected = true;
                edit.text = "Trips".into();
                edit.error = Some(if what == "new-error" {
                    "A folder with this name already exists".into()
                } else {
                    "Something with that name is already there".into()
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn creating_keeps_a_good_name() {
        assert_eq!(
            decide(true, "  Trips ", &names(&["Docs"]), None),
            Decision::Commit("Trips".into())
        );
    }

    #[test]
    fn an_empty_name_falls_back_to_new_folder_and_counts_up() {
        assert_eq!(
            decide(true, "", &[], None),
            Decision::Commit("New folder".into())
        );
        assert_eq!(
            decide(true, "  ", &names(&["New folder"]), None),
            Decision::Commit("New folder 2".into())
        );
        assert_eq!(
            decide(true, "", &names(&["New folder", "new folder 2"]), None),
            Decision::Commit("New folder 3".into())
        );
    }

    #[test]
    fn a_duplicate_stays_with_a_plain_sentence() {
        assert_eq!(
            decide(true, "docs", &names(&["Docs"]), None),
            Decision::Stay("A folder with this name already exists".into())
        );
        assert_eq!(
            decide(false, "b.txt", &names(&["a.txt", "b.txt"]), Some("a.txt")),
            Decision::Stay("Something with that name is already there".into())
        );
    }

    #[test]
    fn invalid_names_stay() {
        for bad in ["a/b", "a:b", ".hidden", "name."] {
            assert_eq!(
                decide(true, bad, &[], None),
                Decision::Stay(
                    "That name cannot be used. Leave out / \\ : and dots at the ends.".into()
                ),
                "{bad}"
            );
        }
    }

    #[test]
    fn renaming_to_nothing_stays_and_to_itself_is_kept() {
        assert_eq!(
            decide(false, "", &names(&["a.txt"]), Some("a.txt")),
            Decision::Stay("Type a name".into())
        );
        assert_eq!(
            decide(false, "a.txt", &names(&["a.txt"]), Some("a.txt")),
            Decision::Commit("a.txt".into())
        );
    }

    #[test]
    fn cancel_and_start_move_the_state() {
        EDIT.with(|edit| edit.borrow_mut().take());
        assert!(!creating_in(""));
        EDIT.with(|edit| {
            *edit.borrow_mut() = Some(Edit {
                target: Target::Create(String::new()),
                text: "New folder".into(),
                error: None,
                selected: false,
            });
        });
        assert!(creating_in("") && !creating_in("Trips"));
        EDIT.with(|edit| edit.borrow_mut().take());
        assert!(current_edit().is_none());
    }
}
