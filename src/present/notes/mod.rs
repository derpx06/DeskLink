//! What the Notes page of every window goes by: the views, the previews, the words. The Markdown rules are in [`md`],
//! reminders in [`reminder`], what stays on this computer in [`local`].

use gtk::glib;

use crate::device_links::notes::{self, Note};

pub(crate) mod att;
pub(crate) mod local;
mod marks;
pub(crate) mod md;
pub(crate) mod reminder;

/// Which notes the page shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum View {
    All,
    Pinned,
    Recent,
    Tasks,
    Reminders,
    Archive,
    Trash,
}

/// "Recent": changed within a week.
pub(crate) const RECENT_MS: i64 = 7 * 24 * 3600 * 1000;

impl View {
    pub(crate) const ALL: [View; 7] = [
        View::All,
        View::Pinned,
        View::Recent,
        View::Tasks,
        View::Reminders,
        View::Archive,
        View::Trash,
    ];

    /// Whether `note` (a trashed one only in [`View::Trash`], whose list is
    /// the trash) belongs to this view at `now` (ms).
    pub(crate) fn includes(self, note: &Note, now: i64) -> bool {
        match self {
            Self::Trash => true,
            Self::Archive => note.is_archived(),
            Self::All | Self::Tasks | Self::Reminders => !note.is_archived(),
            Self::Pinned => note.pinned && !note.is_archived(),
            Self::Recent => !note.is_archived() && now - note.modified < RECENT_MS,
        }
    }

    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::All => "All notes",
            Self::Pinned => "Pinned",
            Self::Reminders => "Reminders",
            Self::Tasks => "To-dos",
            Self::Recent => "Recent",
            Self::Archive => "Archive",
            Self::Trash => "Trash",
        }
    }

    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Pinned => "pinned",
            Self::Reminders => "reminders",
            Self::Tasks => "tasks",
            Self::Recent => "recent",
            Self::Archive => "archive",
            Self::Trash => "trash",
        }
    }

    pub(crate) fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|view| view.key() == key)
    }

    /// Lists of tasks or reminders, not of notes.
    pub(crate) fn is_items(self) -> bool {
        matches!(self, Self::Tasks | Self::Reminders)
    }

    /// What an empty list says: (title, words).
    pub(crate) fn empty(self) -> (&'static str, &'static str) {
        match self {
            Self::Pinned => (
                "Nothing pinned",
                "Pin a note from its card or header to keep it first.",
            ),
            Self::Reminders => (
                "No reminders",
                "Use the bell in a note to be reminded on this computer.",
            ),
            Self::Tasks => ("No to-dos", "Checklist items in a note appear here."),
            Self::Recent => ("Nothing recent", "Notes changed this week appear here."),
            Self::Archive => (
                "Nothing archived",
                "Archive a note from its menu to tuck it away. It stays in search.",
            ),
            Self::Trash => (
                "The trash is empty",
                "Deleted notes stay here for 30 days, then go for good.",
            ),
            _ => (
                "No notes",
                "Write one with New note. Deleted ones are in the trash.",
            ),
        }
    }
}

/// A note is read for tasks only up to this size.
pub(crate) const INDEX_LIMIT: usize = 400_000;

/// marks and its bold, italic and code marks left out.
pub(crate) fn plain_words(line: &str) -> String {
    // An attachment's line is its name, not the reference's text.
    match notes::parse_ref(line) {
        Some(reference) => reference.name,
        None => md::plain_line(line),
    }
}

fn body_lines(note: &Note) -> impl Iterator<Item = &str> {
    let label = note.label();
    note.body
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .filter(move |line| line.trim_start_matches(['#', ' ']) != label)
}

/// A note's first line other than its title, as plain words ("" when it has none).
pub(crate) fn preview_of(note: &Note) -> String {
    body_lines(note).next().map(plain_words).unwrap_or_default()
}

/// The first words of a note's text, for its card: up to 3 lines' worth.
pub(crate) fn card_preview(note: &Note) -> String {
    let mut out = String::new();
    for line in body_lines(note).take(6) {
        let words = plain_words(line);
        if words.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&words);
        if out.chars().count() > 240 {
            break;
        }
    }
    out.chars().take(240).collect()
}

pub(crate) fn modified_words(modified: i64) -> String {
    let now = glib::DateTime::now_local().ok();
    glib::DateTime::from_unix_local(modified / 1000)
        .ok()
        .zip(now.as_ref())
        .map(|(when, now)| crate::present::when::time_label(now, &when))
        .unwrap_or_default()
}

pub(crate) fn now_secs() -> i64 {
    glib::real_time() / 1_000_000
}

/// A grid card's preview: up to 8 lines of the note read from its Markdown
/// (`md::card_lines`), a long line cut at 160 characters, 600 in all. The flag
/// says more was left out (the card fades its last line).
pub(crate) fn grid_preview(note: &Note) -> (String, bool) {
    let lines = md::card_lines(&note.body, &note.label());
    let mut out = String::new();
    let mut more = false;
    for (n, line) in lines.iter().enumerate() {
        if n >= 8 || out.chars().count() > 600 {
            more = true;
            break;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        let cut: String = line.chars().take(160).collect();
        more |= cut.len() < line.len();
        out.push_str(&cut);
    }
    (out.chars().take(600).collect(), more)
}

/// A reminder to tell now.
pub(crate) struct Due {
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) body: String,
}

/// The reminders that are due, marked as told. A locked or blocked vault is left alone, not read as "note gone".
pub(crate) fn take_due() -> Vec<Due> {
    if !notes::complete() {
        return Vec::new();
    }
    let (now, tz, clock12) = (
        now_secs(),
        glib::TimeZone::local(),
        crate::desktop_env::clock_12h(),
    );
    let due: Vec<(String, i64)> = local::read(|l| {
        l.reminders_by_time(now)
            .into_iter()
            .filter_map(|(id, r)| reminder::due(&r, &tz, now).map(|fire| (id, fire)))
            .collect()
    });
    if due.is_empty() {
        return Vec::new();
    }
    let all = notes::every_note();
    due.into_iter()
        .filter_map(|(id, fire)| {
            let note = all.iter().find(|(_, note)| note.id == id).map(|(_, n)| n);
            // In the trash it stays quiet, and is kept for a restore.
            if note.is_some_and(|note| note.is_trashed()) {
                return None;
            }
            let (Some(note), Some(r)) = (note, local::read(|l| l.reminder(&id))) else {
                local::change(|l| l.set_reminder(&id, None));
                return None;
            };
            let (title, body) =
                reminder::notification(&r, &note.label(), now, &tz, clock12, &card_preview(note));
            local::change(|l| l.with_reminder(&id, |r| reminder::mark_told(r, fire)));
            Some(Due { id, title, body })
        })
        .collect()
}

/// A note as one text: the title, a blank line, the words (either may be
/// missing).
pub(crate) fn note_text(title: &str, body: &str) -> String {
    let (title, body) = (title.trim(), body.trim());
    match (title.is_empty(), body.is_empty()) {
        (false, false) => format!("{title}\n\n{body}"),
        (false, true) => title.to_string(),
        _ => body.to_string(),
    }
}

/// Where a saved note stands.
/// The editor's "saved" line: synced only when a device is connected to receive it.
pub(crate) fn saved_words(ready_devices: usize) -> &'static str {
    if ready_devices > 0 {
        "Saved \u{b7} synced with your device"
    } else {
        "Saved \u{b7} syncs when your device connects"
    }
}
