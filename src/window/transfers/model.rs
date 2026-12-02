//! What a transfer card says, with no widgets (glib only for dates): the
//! subtitle, the fraction, the row state, the file class and glyph, the
//! filters, empty-page words, day groups and the rate text. Unit-tested.
//!
//! Sibling edges: none.

use super::*;

/// "Sending to Pixel · 4.2 MB of 40 MB".
pub(super) fn subtitle(row: &TransferRow, device: &str) -> String {
    if row.preparing {
        return format!("Preparing to send to {device}…");
    }
    if let Some(note) = crate::device_links::webrtc::transfer_board::note(&row.id) {
        return note;
    }
    if row.paused {
        return format!("Paused — resumes when {device} reconnects");
    }
    let direction = if row.incoming {
        format!("Receiving from {device}")
    } else {
        format!("Sending to {device}")
    };
    // The lane comes right after the direction: the line wraps on the card,
    // and it used to be the tail that an ellipsis cut off.
    let lane = crate::device_links::webrtc::transfer_board::lane_of(&row.id)
        .map(|lane| format!(" · {lane}"))
        .unwrap_or_default();
    format!(
        "{direction}{lane} · {} of {}",
        crate::bucket_progress::size_words(row.done),
        crate::bucket_progress::size_words(row.total)
    )
}

/// A rate and a time left are shown only while bytes are meant to be moving: a
/// row that waits (its note says why, or its device is away) keeps no stale
/// "3 MB/s · 5 s left" from before it stopped.
pub(super) fn shows_rate(row: &TransferRow, held: bool) -> bool {
    !row.preparing && !row.paused && !held
}

/// How far along, 0..=1; `None` while there is nothing to measure against.
pub(in crate::window) fn fraction(row: &TransferRow) -> Option<f64> {
    if row.preparing || row.total == 0 {
        return None;
    }
    Some((row.done as f64 / row.total as f64).clamp(0.0, 1.0))
}

/// What a moving row is doing, for its pill. `held` is a note saying why it
/// waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RowState {
    /// A file being copied and hashed.
    Preparing,
    /// Bytes are meant to be moving.
    Moving,
    /// The connection dropped; it resumes by itself.
    Paused,
    /// Waiting for something else (a slot, space): the note says what.
    Waiting,
}

pub(super) fn row_state(row: &TransferRow, held: bool) -> RowState {
    if row.preparing {
        RowState::Preparing
    } else if row.paused {
        RowState::Paused
    } else if held {
        RowState::Waiting
    } else {
        RowState::Moving
    }
}

impl RowState {
    /// The pill's state and word; a moving row has none (its percent says it).
    pub(super) fn pill(self) -> Option<(Status, &'static str)> {
        match self {
            Self::Moving => None,
            Self::Preparing => Some((Status::Idle, "Preparing")),
            Self::Paused => Some((Status::Idle, "Paused")),
            Self::Waiting => Some((Status::Warn, "Waiting")),
        }
    }
}

/// The kinds of file the chips tell apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    Image,
    Video,
    Audio,
    Pdf,
    Document,
    Archive,
    Other,
}

/// What a file is, from its name.
fn class_of(name: &str) -> Class {
    use crate::thumbnails::{kind_of, FileKind};
    match kind_of(std::path::Path::new(name)) {
        FileKind::Image => return Class::Image,
        FileKind::Video => return Class::Video,
        FileKind::Pdf => return Class::Pdf,
        FileKind::Other => {}
    }
    let extension = std::path::Path::new(name)
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_lowercase)
        .unwrap_or_default();
    match extension.as_str() {
        "zip" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "zst" | "7z" | "rar" => Class::Archive,
        "doc" | "docx" | "odt" | "rtf" | "txt" | "md" | "xls" | "xlsx" | "ods" | "csv" | "ppt"
        | "pptx" | "odp" | "epub" => Class::Document,
        "mp3" | "flac" | "ogg" | "opus" | "wav" | "m4a" | "aac" => Class::Audio,
        _ => Class::Other,
    }
}

/// The picture's tone on a card with no preview (`dl-ft-*` in files-ui.css).
pub(in crate::window) fn tone_class(name: &str) -> &'static str {
    match class_of(name) {
        Class::Image => "dl-ft-image",
        Class::Video => "dl-ft-video",
        Class::Pdf => "dl-ft-pdf",
        Class::Archive => "dl-ft-archive",
        Class::Audio | Class::Document | Class::Other => "dl-ft-other",
    }
}

/// The kit glyph for a file of this name.
pub(in crate::window) fn glyph_for(name: &str) -> &'static str {
    match class_of(name) {
        Class::Image => "desklink-image-symbolic",
        Class::Video => "desklink-movie-symbolic",
        Class::Audio => "desklink-music-note-symbolic",
        Class::Pdf => "desklink-picture-as-pdf-symbolic",
        Class::Archive => "desklink-folder-zip-symbolic",
        Class::Document | Class::Other => "desklink-description-symbolic",
    }
}

/// The glyph of a file that is gone: a broken picture for an image, else
/// the file's own kind (a PDF showed a broken picture).
pub(in crate::window) fn missing_glyph(name: &str) -> &'static str {
    match glyph_for(name) {
        "desklink-image-symbolic" => "desklink-broken-image-symbolic",
        other => other,
    }
}

/// Which files the history shows: one choice, as the chips.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::window) enum Filter {
    #[default]
    All,
    Received,
    Sent,
    Images,
    Documents,
}

impl Filter {
    pub(super) const CHIPS: [Filter; 5] = [
        Self::All,
        Self::Received,
        Self::Sent,
        Self::Images,
        Self::Documents,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Received => "Received",
            Self::Sent => "Sent",
            Self::Images => "Pictures",
            Self::Documents => "Documents",
        }
    }

    pub(super) fn matches(self, entry: &LoggedFile) -> bool {
        match self {
            Self::All => true,
            Self::Received => entry.incoming,
            Self::Sent => !entry.incoming,
            Self::Images => class_of(&entry.name) == Class::Image,
            // A PDF is a document.
            Self::Documents => matches!(class_of(&entry.name), Class::Document | Class::Pdf),
        }
    }
}

/// The empty state's title and words: nothing at all yet, or nothing under
/// this chip. It teaches the two ways in: drop files anywhere in the window,
/// or press Ctrl+V (which puts them in the Bucket once that is on).
pub(super) fn empty_words(filter: Filter, any: bool, device: &str) -> (String, String) {
    if filter == Filter::All || !any {
        (
            "No files yet".to_string(),
            format!(
                "Files you send to {} or get from it show up here for 30 days. Drop files \
                 anywhere in this window to send them, or press Ctrl+V.",
                // The name never breaks across lines ("Pixel" / "9").
                device.replace(' ', "\u{a0}")
            ),
        )
    } else {
        let none = match filter {
            Filter::Received => "No received files",
            Filter::Sent => "No sent files",
            Filter::Images => "No pictures",
            Filter::Documents => "No documents",
            Filter::All => "No files yet",
        };
        (
            none.to_string(),
            "Nothing matches this filter in the last 30 days. Choose All to see everything."
                .to_string(),
        )
    }
}

/// When a file came or went, for a row of the list: "12 min ago" for the
/// last hours, else the clock time today, or the day and the time ("Yesterday
/// 18:32", "Friday 09:10", "1 October 14:05").
pub(in crate::window) fn when_words(now: &glib::DateTime, when: &glib::DateTime) -> String {
    let near = crate::window::history::time_label(now, when);
    if now.difference(when).as_seconds() < 4 * 3600 {
        return near;
    }
    let day = crate::window::history::day_label(now, when);
    if day == "Today" {
        near
    } else {
        format!("{day} {near}")
    }
}

/// [`when_words`] for a card, which has no room for a clock time past today:
/// "12 min ago", "Yesterday", "Friday".
pub(in crate::window) fn when_short(now: &glib::DateTime, when: &glib::DateTime) -> String {
    if now.difference(when).as_seconds() < 4 * 3600 {
        return crate::window::history::time_label(now, when);
    }
    match crate::window::history::day_label(now, when) {
        day if day == "Today" => crate::window::history::time_label(now, when),
        day => day,
    }
}

/// What to do about a failed transfer, from its reason, in a sentence that
/// follows it: "Free up some space, then try again." Whatever the reason
/// does not name, a plain retry.
pub(super) fn fix_for(reason: &str) -> &'static str {
    let reason = reason.to_lowercase();
    if reason.contains("space") || reason.contains("full") {
        "Free up some space, then try again."
    } else if ["connection", "lost", "reach", "away", "network"]
        .iter()
        .any(|word| reason.contains(word))
    {
        "Check that both are on and close by, then try again."
    } else if reason.contains("changed") || reason.contains("moved") || reason.contains("gone") {
        "Check the file is still there, then try again."
    } else {
        "Try again."
    }
}

/// "3.1 MB/s · 12 s left"; empty until there is a rate to speak of.
pub(super) fn rate_text(bytes_per_second: f64, remaining: u64) -> String {
    if bytes_per_second < 1.0 {
        return String::new();
    }
    let speed = format!(
        "{}/s",
        crate::bucket_progress::size_words(bytes_per_second as u64)
    );
    let seconds = (remaining as f64 / bytes_per_second).ceil() as u64;
    let left = match seconds {
        0 => return speed,
        1..=59 => format!("{seconds} s left"),
        60..=3599 => format!("{} min left", seconds.div_ceil(60)),
        _ => format!("{} h left", seconds.div_ceil(3600)),
    };
    format!("{speed} · {left}")
}
