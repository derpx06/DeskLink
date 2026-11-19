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

const FILE: &str = "notes-local-v1.json";

/// (key, name, css tone): the six colour labels. The name is shown with the
/// colour, never the colour alone.
pub(super) const LABELS: [(&str, &str, &str); 6] = [
    ("blue", "Blue", "accent"),
    ("green", "Green", "success"),
    ("amber", "Amber", "warn"),
    ("red", "Red", "error"),
    ("orange", "Orange", "live"),
    ("grey", "Grey", "neutral"),
];

/// The tone of a colour key ("" when it is not one).
pub(super) fn tone_of(key: &str) -> Option<(&'static str, &'static str)> {
    LABELS
        .iter()
        .find(|(k, _, _)| *k == key)
        .map(|(_, name, tone)| (*name, *tone))
}

/// A tag's tone, the same each time.
pub(super) fn tag_tone(tag: &str) -> &'static str {
    let sum = tag
        .bytes()
        .fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(u32::from(b)));
    LABELS[(sum % 6) as usize].2
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Reminder {
    /// Unix seconds.
    pub(super) at: i64,
    /// The notification went out.
    #[serde(default)]
    pub(super) fired: bool,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Local {
    #[serde(default)]
    labels: BTreeMap<String, String>,
    #[serde(default)]
    reminders: BTreeMap<String, Reminder>,
    #[serde(default)]
    searches: Vec<String>,
}

impl Local {
    pub(super) fn label(&self, id: &str) -> Option<&str> {
        self.labels.get(id).map(String::as_str)
    }

    pub(super) fn set_label(&mut self, id: &str, key: Option<&str>) {
        match key.filter(|k| tone_of(k).is_some()) {
            Some(key) => {
                self.labels.insert(id.to_string(), key.to_string());
            }
            None => {
                self.labels.remove(id);
            }
        }
    }

    pub(super) fn reminder(&self, id: &str) -> Option<Reminder> {
        self.reminders.get(id).copied()
    }

    pub(super) fn set_reminder(&mut self, id: &str, at: Option<i64>) {
        match at {
            Some(at) => {
                self.reminders
                    .insert(id.to_string(), Reminder { at, fired: false });
            }
            None => {
                self.reminders.remove(id);
            }
        }
    }

    /// The notes whose reminder time has come and that were not told yet.
    pub(super) fn due(&self, now: i64) -> Vec<String> {
        self.reminders
            .iter()
            .filter(|(_, r)| r.at <= now && !r.fired)
            .map(|(id, _)| id.clone())
            .collect()
    }

    pub(super) fn mark_fired(&mut self, id: &str) {
        if let Some(r) = self.reminders.get_mut(id) {
            r.fired = true;
        }
    }

    /// Notes with a reminder, soonest first.
    pub(super) fn reminders_by_time(&self) -> Vec<(String, Reminder)> {
        let mut all: Vec<_> = self
            .reminders
            .iter()
            .map(|(id, r)| (id.clone(), *r))
            .collect();
        all.sort_by_key(|(id, r)| (r.at, id.clone()));
        all
    }

    pub(super) fn searches(&self) -> &[String] {
        &self.searches
    }

    /// Saves a search (a new one goes first; at most 20).
    pub(super) fn add_search(&mut self, query: &str) {
        let query = query.split_whitespace().collect::<Vec<_>>().join(" ");
        if query.is_empty() {
            return;
        }
        self.searches.retain(|s| !s.eq_ignore_ascii_case(&query));
        self.searches.insert(0, query);
        self.searches.truncate(20);
    }

    pub(super) fn remove_search(&mut self, query: &str) {
        self.searches.retain(|s| s != query);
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
    std::fs::read(path())
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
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
    fn labels_reminders_and_searches() {
        let mut l = Local::default();
        l.set_label("a", Some("blue"));
        l.set_label("b", Some("purple"));
        assert_eq!((l.label("a"), l.label("b")), (Some("blue"), None));
        l.set_label("a", None);
        assert_eq!(l.label("a"), None);

        l.set_reminder("a", Some(100));
        l.set_reminder("b", Some(50));
        l.set_reminder("c", Some(500));
        assert_eq!(l.due(100), vec!["a", "b"]);
        l.mark_fired("a");
        assert_eq!(l.due(100), vec!["b"]);
        assert_eq!(
            l.reminders_by_time()
                .iter()
                .map(|(id, _)| id.as_str())
                .collect::<Vec<_>>(),
            vec!["b", "a", "c"]
        );
        // A new time asks again.
        l.set_reminder("a", Some(200));
        assert_eq!(
            l.reminder("a"),
            Some(Reminder {
                at: 200,
                fired: false
            })
        );

        l.add_search("  plan   #work ");
        l.add_search("budget");
        l.add_search("PLAN #work");
        assert_eq!(l.searches(), ["PLAN #work", "budget"]);
        l.remove_search("budget");
        assert_eq!(l.searches(), ["PLAN #work"]);
        l.add_search("   ");
        assert_eq!(l.searches().len(), 1);
    }

    #[test]
    fn pruning_and_the_file_format() {
        let mut l = Local::default();
        l.set_label("a", Some("red"));
        l.set_reminder("b", Some(1));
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

    #[test]
    fn tones_are_stable() {
        assert_eq!(tone_of("amber"), Some(("Amber", "warn")));
        assert_eq!(tone_of("pink"), None);
        assert_eq!(tag_tone("work"), tag_tone("work"));
    }
}
