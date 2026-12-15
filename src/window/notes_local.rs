//! What the Notes page keeps on this computer only: a colour label per note,
//! a reminder per note and the saved searches. One small private file
//! (`notes-local-v1.json` in DeskLink's config folder); never synced, never on
//! the wire, never part of a note.
//!
//! Sibling edges: none.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

pub(super) use super::notes_reminder::Reminder;

const FILE: &str = "notes-local-v1.json";

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Local {
    /// Colour labels of earlier versions: no longer shown or set, kept in the
    /// file so nothing is lost.
    #[serde(default)]
    labels: BTreeMap<String, String>,
    #[serde(default)]
    reminders: BTreeMap<String, Reminder>,
    /// The list beside the editor instead of the grid (the grid is the default).
    #[serde(default, skip_serializing_if = "is_false")]
    list_view: bool,
    /// Saved searches: no longer shown, kept so they are not lost.
    #[serde(default)]
    #[allow(dead_code)]
    searches: Vec<String>,
}

fn is_false(value: &bool) -> bool {
    !*value
}

impl Local {
    pub(super) fn list_view(&self) -> bool {
        self.list_view
    }

    pub(super) fn set_list_view(&mut self, on: bool) {
        self.list_view = on;
    }

    pub(super) fn reminder(&self, id: &str) -> Option<Reminder> {
        self.reminders.get(id).cloned()
    }

    pub(super) fn set_reminder(&mut self, id: &str, reminder: Option<Reminder>) {
        match reminder {
            Some(reminder) => {
                self.reminders.insert(id.to_string(), reminder);
            }
            None => {
                self.reminders.remove(id);
            }
        }
    }

    /// The notes with a reminder, soonest event first (a one-off's own time,
    /// a repeat's next).
    pub(super) fn reminders_by_time(&self, now: i64) -> Vec<(String, Reminder)> {
        let tz = gtk::glib::TimeZone::local();
        let mut all: Vec<_> = self
            .reminders
            .iter()
            .map(|(id, r)| (id.clone(), r.clone()))
            .collect();
        all.sort_by_key(|(id, r)| (super::notes_reminder::shown_event(r, &tz, now), id.clone()));
        all
    }

    /// Updates reminder `id` in place.
    pub(super) fn with_reminder(&mut self, id: &str, f: impl FnOnce(&mut Reminder)) {
        if let Some(r) = self.reminders.get_mut(id) {
            f(r);
        }
    }

    /// Forgets what belongs to notes that are gone; whether anything changed.
    pub(super) fn prune(&mut self, exists: impl Fn(&str) -> bool) -> bool {
        let before = (self.labels.len(), self.reminders.len());
        self.labels.retain(|id, _| exists(id));
        self.reminders.retain(|id, _| exists(id));
        before != (self.labels.len(), self.reminders.len())
    }
}

fn path() -> PathBuf {
    gtk::glib::user_config_dir().join("desklink").join(FILE)
}

fn load() -> Local {
    let Ok(bytes) = std::fs::read(path()) else {
        return Local::default();
    };
    serde_json::from_slice(&bytes).unwrap_or_else(|error| {
        // A damaged file is kept aside, never silently replaced by the next save: the labels and reminders in it are
        // the person's, and the copy can be read or repaired by hand.
        let ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        let aside = path().with_extension(format!("corrupt-{ms}"));
        eprintln!(
            "[UI] The notes labels file could not be read ({error}); kept as {}",
            aside.display()
        );
        let _ = std::fs::rename(path(), aside);
        Local::default()
    })
}

fn save(local: &Local) {
    let path = path();
    if let Some(dir) = path.parent() {
        let _ = crate::device_links::private_fs::create_dir_all(dir);
    }
    let tmp = path.with_extension("json.tmp");
    if let Ok(bytes) = serde_json::to_vec(local) {
        if crate::device_links::private_fs::write(&tmp, &bytes).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

thread_local! {
    static LOCAL: RefCell<Option<Local>> = const { RefCell::new(None) };
}

/// Reads the local data (loaded on first use).
pub(super) fn read<T>(f: impl FnOnce(&Local) -> T) -> T {
    LOCAL.with(|cell| f(cell.borrow_mut().get_or_insert_with(load)))
}

/// Changes the local data and writes it to disk.
pub(super) fn change<T>(f: impl FnOnce(&mut Local) -> T) -> T {
    LOCAL.with(|cell| {
        let mut slot = cell.borrow_mut();
        let local = slot.get_or_insert_with(load);
        let out = f(local);
        save(local);
        out
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reminders() {
        let mut l = Local::default();
        l.set_reminder("a", Some(Reminder::new(100)));
        l.set_reminder("b", Some(Reminder::new(50)));
        l.set_reminder("c", Some(Reminder::new(500)));
        assert_eq!(
            l.reminders_by_time(0)
                .iter()
                .map(|(id, _)| id.as_str())
                .collect::<Vec<_>>(),
            vec!["b", "a", "c"]
        );
        l.with_reminder("a", |r| r.notified = 100);
        assert_eq!(l.reminder("a").map(|r| r.notified), Some(100));
        l.set_reminder("a", None);
        assert_eq!(l.reminder("a"), None);
    }

    #[test]
    fn pruning_and_the_file_format() {
        // An old file with a colour label still loads, is kept, and is pruned.
        let mut l: Local = serde_json::from_str(r#"{"labels":{"a":"red"}}"#).unwrap();
        l.set_reminder("b", Some(Reminder::new(1)));
        assert!(l.prune(|id| id == "a"));
        assert_eq!(l.reminder("b"), None);
        assert!(!l.prune(|id| id == "a"));
        let json = serde_json::to_string(&l).unwrap();
        assert_eq!(
            json,
            r#"{"labels":{"a":"red"},"reminders":{},"searches":[]}"#
        );
        assert_eq!(
            serde_json::from_str::<Local>("{}").unwrap(),
            Local::default()
        );
    }
}
