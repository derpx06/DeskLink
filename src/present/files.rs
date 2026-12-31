//! What a file and its transfer say in every window: the line under it, how far it is, its state, the class of a file by
//! its name, the filters, the empty page's words, and what to do about a failure. Unit-tested in `window/transfers`.

use std::path::Path;
use std::time::Instant;

use super::Status;
use crate::device_links::transfer_log::LoggedFile;
use crate::device_links::webrtc::transfer_board::{self, Outcome, TransferRow};

/// "Sending to Pixel · 4.2 MB of 40 MB".
pub(crate) fn subtitle(row: &TransferRow, device: &str) -> String {
    if row.preparing {
        return format!("Preparing to send to {device}…");
    }
    if let Some(note) = transfer_board::note(&row.id) {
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
    let lane = transfer_board::lane_of(&row.id)
        .map(|lane| format!(" · {lane}"))
        .unwrap_or_default();
    format!(
        "{direction}{lane} · {} of {}",
        size_words(row.done),
        size_words(row.total)
    )
}

/// A rate and a time left are shown only while bytes are meant to be moving: a
/// row that waits (its note says why, or its device is away) keeps no stale
/// "3 MB/s · 5 s left" from before it stopped.
pub(crate) fn shows_rate(row: &TransferRow, held: bool) -> bool {
    !row.preparing && !row.paused && !held
}

/// How far along, 0..=1; `None` while there is nothing to measure against.
pub(crate) fn fraction(row: &TransferRow) -> Option<f64> {
    if row.preparing || row.total == 0 {
        return None;
    }
    Some((row.done as f64 / row.total as f64).clamp(0.0, 1.0))
}

/// What a moving row is doing, for its pill. `held` is a note saying why it
/// waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RowState {
    /// A file being copied and hashed.
    Preparing,
    /// Bytes are meant to be moving.
    Moving,
    /// The connection dropped; it resumes by itself.
    Paused,
    /// Waiting for something else (a slot, space): the note says what.
    Waiting,
}

pub(crate) fn row_state(row: &TransferRow, held: bool) -> RowState {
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
    pub(crate) fn pill(self) -> Option<(Status, &'static str)> {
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
pub(crate) enum Class {
    Image,
    Video,
    Audio,
    Pdf,
    Document,
    Archive,
    Other,
}

/// What a file is, from its name.
pub(crate) fn class_of(name: &str) -> Class {
    match kind_of(Path::new(name)) {
        FileKind::Image => return Class::Image,
        FileKind::Video => return Class::Video,
        FileKind::Pdf => return Class::Pdf,
        FileKind::Other => {}
    }
    let extension = Path::new(name)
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
pub(crate) fn tone_class(name: &str) -> &'static str {
    match class_of(name) {
        Class::Image => "dl-ft-image",
        Class::Video => "dl-ft-video",
        Class::Pdf => "dl-ft-pdf",
        Class::Archive => "dl-ft-archive",
        Class::Audio | Class::Document | Class::Other => "dl-ft-other",
    }
}

/// The kit glyph for a file of this name.
pub(crate) fn glyph_for(name: &str) -> &'static str {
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
pub(crate) fn missing_glyph(name: &str) -> &'static str {
    match glyph_for(name) {
        "desklink-image-symbolic" => "desklink-broken-image-symbolic",
        other => other,
    }
}

/// Which files the history shows: one choice, as the chips.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Filter {
    #[default]
    All,
    Received,
    Sent,
    Images,
    Documents,
}

impl Filter {
    pub(crate) const CHIPS: [Filter; 5] = [
        Self::All,
        Self::Received,
        Self::Sent,
        Self::Images,
        Self::Documents,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Received => "Received",
            Self::Sent => "Sent",
            Self::Images => "Pictures",
            Self::Documents => "Documents",
        }
    }

    pub(crate) fn matches(self, entry: &LoggedFile) -> bool {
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
pub(crate) fn empty_words(filter: Filter, any: bool, device: &str) -> (String, String) {
    if filter == Filter::All || !any {
        (
            "No files yet".to_string(),
            // The name never breaks across lines ("Pixel" / "9").
            format!(
                "Drop a file here or send one from {}. It shows up in a second.",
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

/// What to do about a failed transfer, from its reason, in a sentence that
/// follows it: "Free up some space, then try again." Whatever the reason
/// does not name, a plain retry.
pub(crate) fn fix_for(reason: &str) -> &'static str {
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
pub(crate) fn rate_text(bytes_per_second: f64, remaining: u64) -> String {
    if bytes_per_second < 1.0 {
        return String::new();
    }
    let speed = format!("{}/s", size_words(bytes_per_second as u64));
    let seconds = (remaining as f64 / bytes_per_second).ceil() as u64;
    let left = match seconds {
        0 => return speed,
        1..=59 => format!("{seconds} s left"),
        60..=3599 => format!("{} min left", seconds.div_ceil(60)),
        _ => format!("{} h left", seconds.div_ceil(3600)),
    };
    format!("{speed} · {left}")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FileKind {
    Image,
    Video,
    Pdf,
    Other,
}

/// What kind of file `path` is, from its extension.
pub(crate) fn kind_of(path: &Path) -> FileKind {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_lowercase)
        .unwrap_or_default();
    match extension.as_str() {
        "jpg" | "jpeg" | "png" | "webp" | "gif" | "heic" | "heif" | "avif" | "bmp" | "tif"
        | "tiff" => FileKind::Image,
        "mp4" | "m4v" | "webm" | "mkv" | "mov" | "avi" | "3gp" => FileKind::Video,
        "pdf" => FileKind::Pdf,
        _ => FileKind::Other,
    }
}

// The names of the units for words put together while compiling: `concat!("over 1 ", gib!())`. As `size_words` has them.
#[cfg(windows)]
macro_rules! gib {
    () => {
        "GB"
    };
}
#[cfg(not(windows))]
macro_rules! gib {
    () => {
        "GiB"
    };
}
#[cfg(windows)]
macro_rules! mib {
    () => {
        "MB"
    };
}
#[cfg(not(windows))]
macro_rules! mib {
    () => {
        "MiB"
    };
}
#[cfg(windows)]
macro_rules! kib {
    () => {
        "KB"
    };
}
#[cfg(not(windows))]
macro_rules! kib {
    () => {
        "KiB"
    };
}
pub(crate) use {gib, kib, mib};

/// "820 KiB", "4.5 MiB", "340 MiB", "1.2 GiB": binary units, as the limits
/// (1 GiB a file, 10 GiB in all) are, one decimal below ten, so a number never
/// reads "1024 MiB". Windows writes the same units as "KB" and "MB", so there a file reads as it does in Explorer.
pub(crate) fn size_words(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} bytes");
    }
    let units = if cfg!(windows) {
        ["KB", "MB", "GB", "TB"]
    } else {
        ["KiB", "MiB", "GiB", "TiB"]
    };
    for (power, unit) in units.iter().enumerate() {
        let value = bytes as f64 / 1024f64.powi(power as i32 + 1);
        let text = if value < 9.95 {
            format!("{value:.1}")
        } else {
            format!("{value:.0}")
        };
        if value < 1023.5 || power == units.len() - 1 {
            return format!("{text} {unit}");
        }
    }
    unreachable!()
}

/// A send or receive that ended badly: kept on the page until it is tried
/// again or dismissed, so the reason is not lost with a toast.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Failure {
    pub(crate) id: String,
    pub(crate) device_id: String,
    pub(crate) name: String,
    pub(crate) incoming: bool,
    pub(crate) reason: String,
    pub(crate) retry: Option<std::path::PathBuf>,
}

/// "Pixel 9 ran out of space." as a sentence: the first letter up, a full
/// stop; "Something went wrong." when nothing was said.
pub(crate) fn reason_words(reason: &str) -> String {
    let reason = reason.trim().trim_end_matches('.');
    let mut chars = reason.chars();
    match chars.next() {
        None => "Something went wrong.".to_string(),
        Some(first) => format!("{}{}.", first.to_uppercase(), chars.as_str()),
    }
}

/// How many failures are kept to show.
const MAX_FAILURES: usize = 5;

/// The last transfers that ended badly, and how far along the board's outcomes was read.
#[derive(Debug)]
pub(crate) struct Failures {
    kept: Vec<Failure>,
    seen: u64,
}

impl Failures {
    /// Only what fails from now on; earlier outcomes have been said.
    pub(crate) fn from_now() -> Self {
        Self {
            kept: Vec::new(),
            seen: transfer_board::ended_since(u64::MAX).1,
        }
    }

    /// Reads the outcomes since last time.
    pub(crate) fn read(&mut self) {
        let (news, seen) = transfer_board::ended_since(self.seen);
        self.seen = seen;
        for done in news {
            if let Outcome::Failed(reason) = done.outcome {
                self.keep(Failure {
                    id: done.id,
                    device_id: done.device_id,
                    name: done.name,
                    incoming: done.incoming,
                    reason: reason_words(&reason),
                    retry: done.retry,
                });
            }
        }
    }

    pub(crate) fn keep(&mut self, failure: Failure) {
        self.forget(&failure.id);
        self.kept.push(failure);
        if self.kept.len() > MAX_FAILURES {
            self.kept.remove(0);
        }
    }

    /// The kept ones, oldest first.
    pub(crate) fn all(&self) -> &[Failure] {
        &self.kept
    }

    pub(crate) fn forget(&mut self, id: &str) {
        self.kept.retain(|failure| failure.id != id);
    }
}

impl Failure {
    /// "photo.jpg wasn\u{2019}t sent."
    pub(crate) fn title(&self) -> String {
        format!(
            "{} wasn\u{2019}t {}.",
            self.name,
            if self.incoming { "received" } else { "sent" }
        )
    }

    /// The reason, and what to do about it.
    pub(crate) fn detail(&self) -> String {
        format!("{} {}", self.reason, fix_for(&self.reason))
    }
}

/// How fast a transfer goes: smoothed, so that the time left does not jump at every look.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Pace {
    at: Instant,
    done: u64,
    rate: f64,
}

impl Pace {
    pub(crate) fn start(done: u64) -> Self {
        Self {
            at: Instant::now(),
            done,
            rate: 0.0,
        }
    }

    /// Bytes a second, now that `done` bytes are across. Measured over at least a second.
    pub(crate) fn look(&mut self, done: u64) -> f64 {
        self.look_at(done, Instant::now())
    }

    /// Nothing for a while is no speed at all, not one that shrinks and a time left that grows.
    fn look_at(&mut self, done: u64, now: Instant) -> f64 {
        const STILL: f64 = 5.0;
        let elapsed = now.saturating_duration_since(self.at).as_secs_f64();
        if done <= self.done {
            if elapsed >= STILL {
                (self.at, self.done, self.rate) = (now, done, 0.0);
            }
        } else if elapsed >= 1.0 {
            let fresh = (done - self.done) as f64 / elapsed;
            self.rate = if self.rate == 0.0 {
                fresh
            } else {
                self.rate * 0.7 + fresh * 0.3
            };
            (self.at, self.done) = (now, done);
        }
        self.rate
    }
}

#[cfg(test)]
mod pace_tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_transfer_that_stands_still_has_no_speed() {
        let mut pace = Pace::start(0);
        let times = [1, 3, 7, 8, 9].map(|seconds| pace.at + Duration::from_secs(seconds));
        assert_eq!(pace.look_at(1_000_000, times[0]), 1_000_000.0);
        // Still for two seconds: the last speed stands.
        assert_eq!(pace.look_at(1_000_000, times[1]), 1_000_000.0);
        assert_eq!(pace.look_at(1_000_000, times[2]), 0.0, "six seconds");
        assert_eq!(rate_text(0.0, 5), "");
        // Going again (from an earlier block): measured afresh, without the pause.
        assert_eq!(pace.look_at(3_000_000, times[3]), 2_000_000.0);
        assert_eq!(pace.look_at(5_000_000, times[4]), 2_000_000.0);
    }
}

/// Where a received file is, for a person: "Downloads", or the folder's name.
pub(crate) fn saved_in(path: &std::path::Path) -> String {
    saved_in_with(
        path,
        crate::device_links::transfer_log::downloads_dir().as_deref(),
    )
}

/// [`saved_in`] given the received-files folder. A Downloads that is a link is
/// the same folder as the one its files were put in (the real directory).
pub(crate) fn saved_in_with(path: &std::path::Path, downloads: Option<&std::path::Path>) -> String {
    let folder = path.parent();
    if let (Some(folder), Some(downloads)) = (folder, downloads) {
        let same = |a: &std::path::Path, b: &std::path::Path| {
            a == b
                || std::fs::canonicalize(a)
                    .ok()
                    .zip(std::fs::canonicalize(b).ok())
                    .is_some_and(|(a, b)| a == b)
        };
        if same(folder, downloads) {
            // The received-files folder, inside Downloads.
            return format!(
                "Downloads/{}",
                crate::device_links::transfer_log::RECEIVED_FOLDER
            );
        }
        if downloads
            .parent()
            .is_some_and(|parent| same(folder, parent))
        {
            // A file received before the folder existed: loose in Downloads.
            return "Downloads".to_string();
        }
    }
    folder
        .and_then(std::path::Path::file_name)
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "your downloads folder".to_string())
}

#[cfg(all(test, unix))]
mod saved_in_tests {
    use super::*;

    #[test]
    fn a_saved_file_says_downloads_even_when_downloads_is_a_link() {
        use std::path::Path;
        let base = std::env::temp_dir().join(format!("desklink-saved-{}", uuid::Uuid::new_v4()));
        let real = base.join("disk/files");
        std::fs::create_dir_all(real.join("DeskLink")).unwrap();
        let link = base.join("Downloads");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let received = link.join("DeskLink");
        let file = std::fs::canonicalize(&real).unwrap().join("DeskLink/a.pdf");
        assert_eq!(saved_in_with(&file, Some(&received)), "Downloads/DeskLink");
        // An older file, loose in Downloads, still says Downloads.
        let old = std::fs::canonicalize(&real).unwrap().join("old.pdf");
        assert_eq!(saved_in_with(&old, Some(&received)), "Downloads");
        assert_eq!(saved_in_with(&file, None), "DeskLink");
        assert_eq!(
            saved_in_with(Path::new("/home/u/Music/a.pdf"), Some(&received)),
            "Music"
        );
        let _ = std::fs::remove_dir_all(&base);
    }
}
