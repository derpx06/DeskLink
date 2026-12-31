//! The Files page's data: what moves now and what failed (part of the state), and what came and went (`files`, a call of
//! its own because it looks at every file: ask it away from the window's thread).

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

use serde_json::{json, Value};

use crate::device_links::daemon::{DaemonCommand, DaemonHandle};
use crate::device_links::transfer_log::{self, LoggedFile};
use crate::device_links::webrtc::transfer_board;
use crate::present::files::*;
use crate::present::{when, Status};

/// The newest that a page lists.
const LISTED: usize = 200;

const FILTERS: [(&str, Filter); 5] = [
    ("all", Filter::All),
    ("received", Filter::Received),
    ("sent", Filter::Sent),
    ("pictures", Filter::Images),
    ("documents", Filter::Documents),
];

struct Moving {
    paces: HashMap<String, Pace>,
    failures: Failures,
}

fn moving() -> MutexGuard<'static, Moving> {
    static NOW: OnceLock<Mutex<Moving>> = OnceLock::new();
    NOW.get_or_init(|| {
        Mutex::new(Moving {
            paces: HashMap::new(),
            failures: Failures::from_now(),
        })
    })
    .lock()
    .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The transfers moving now, each with its words under `shown`.
pub(crate) fn transfers(daemon: &DaemonHandle) -> Vec<Value> {
    let rows = daemon.transfer_rows();
    let names: HashMap<String, String> = daemon
        .devices()
        .into_iter()
        .map(|device| (device.id, device.name))
        .collect();
    let paces = &mut moving().paces;
    paces.retain(|id, _| rows.iter().any(|row| row.id == *id));
    rows.iter()
        .map(|row| {
            let rate = paces
                .entry(row.id.clone())
                .or_insert_with(|| Pace::start(row.done))
                .look(row.done);
            let held = transfer_board::note(&row.id).is_some();
            let pill = row_state(row, held).pill();
            let mut value = json!(row);
            value["shown"] = json!({
                "line": subtitle(row, names.get(&row.device_id).map_or("your device", String::as_str)),
                "part": fraction(row),
                "pace": if shows_rate(row, held) { rate_text(rate, row.total.saturating_sub(row.done)) } else { String::new() },
                "state": pill.map(|(_, word)| word),
                "attention": pill.is_some_and(|(status, _)| status == Status::Warn),
                "kind": kind(&row.name),
            });
            value
        })
        .collect()
}

/// What failed since the engine started, newest first.
pub(crate) fn failures() -> Vec<Value> {
    let mut now = moving();
    now.failures.read();
    now.failures
        .all()
        .iter()
        .rev()
        .map(|failure| {
            json!({
                "id": failure.id,
                "device_id": failure.device_id,
                "title": failure.title(),
                "detail": failure.detail(),
                "again": failure.retry.is_some() && !failure.device_id.is_empty(),
            })
        })
        .collect()
}

/// A failure is dismissed, or (`again`) its file sent once more.
pub(crate) fn settle(daemon: &DaemonHandle, id: &str, again: bool) {
    let failures = &mut moving().failures;
    if again {
        if let Some((device, path)) = failures
            .all()
            .iter()
            .find(|failure| failure.id == id)
            .and_then(|failure| Some((failure.device_id.clone(), failure.retry.clone()?)))
        {
            daemon.send(DaemonCommand::SendFile(device, path));
        }
    }
    failures.forget(id);
}

/// "image", "video", "audio", "pdf", "document", "archive" or "other".
fn kind(name: &str) -> String {
    format!("{:?}", class_of(name)).to_lowercase()
}

/// Another text when the history is another one.
pub(crate) fn mark() -> String {
    let all = transfer_log::recent();
    format!("{}-{}", all.len(), all.first().map_or(0, |file| file.ts))
}

/// What came from and went to `device`, newest first, under one of [`FILTERS`].
pub(crate) fn history(device: &str, name: &str, filter: &str) -> Value {
    let filter = FILTERS
        .iter()
        .find(|(id, _)| *id == filter)
        .map_or(Filter::All, |(_, filter)| *filter);
    let all: Vec<LoggedFile> = transfer_log::recent()
        .into_iter()
        .filter(|file| file.device_id == device)
        .collect();
    let any = !all.is_empty();
    let (empty_title, empty_words) = empty_words(filter, any, name);
    json!({
        "any": any,
        "filters": FILTERS.map(|(id, filter)| json!({ "id": id, "label": filter.label() })),
        "empty": { "title": empty_title, "words": empty_words },
        "files": all.iter().filter(|file| filter.matches(file)).take(LISTED).map(shown).collect::<Vec<_>>(),
    })
}

fn shown(file: &LoggedFile) -> Value {
    json!({
        "ts": file.ts,
        "name": file.name,
        "path": file.path,
        "incoming": file.incoming,
        "here": file.path.is_file(),
        "size": size_words(file.size),
        "when": when::since(file.ts),
        "kind": kind(&file.name),
        "extension": file.path.extension().map(|extension| extension.to_string_lossy().to_uppercase()),
    })
}

/// Takes a file off the list; the file itself stays.
pub(crate) fn unlist(device: &str, ts: u64, path: &str) {
    if let Some(file) = transfer_log::recent().iter().find(|file| {
        file.device_id == device && file.ts == ts && file.path == std::path::Path::new(path)
    }) {
        transfer_log::remove(file);
    }
}
