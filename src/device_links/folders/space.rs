//! How much the Bucket may hold: the user's limit (kept in a small file, 10 GiB
//! until chosen) and whether one more file fits it and the disk. A file that
//! does not fit is held, not failed: it waits and goes on by itself once there
//! is room (space freed, the limit raised), with no button to press.
//!
//! Sibling edges: none (pure apart from `free_on` and the limit file).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;

/// The limit until the user chooses one.
pub(crate) const DEFAULT_LIMIT: u64 = 10 << 30;
/// The disk keeps at least this much free; the Bucket never fills it.
pub(crate) const DISK_MARGIN: u64 = 256 << 20;
/// The limits offered on the page, in GiB.
pub(crate) const LIMIT_CHOICES_GIB: [u64; 6] = [1, 5, 10, 25, 50, 100];
/// A held pair looks at the room again this often.
pub(super) const RECHECK: std::time::Duration = std::time::Duration::from_secs(10);

const FILE: &str = "bucket-limit";
/// 0 = not read yet.
static LIMIT: AtomicU64 = AtomicU64::new(0);
static DIR: OnceLock<PathBuf> = OnceLock::new();

/// Why the Bucket is not taking more.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Held {
    /// The Bucket has reached the limit.
    Limit,
    /// This computer's disk is nearly full.
    Disk,
}

/// What each phone's Bucket is held for, for the window (set by the worker).
static HELD: std::sync::Mutex<Option<std::collections::HashMap<String, Held>>> =
    std::sync::Mutex::new(None);

/// Records (or clears) why `device`'s Bucket is held.
pub(super) fn set_held(device: &str, why: Option<Held>) {
    if let Ok(mut held) = HELD.lock() {
        let held = held.get_or_insert_with(Default::default);
        match why {
            Some(why) => held.insert(device.to_string(), why),
            None => held.remove(device),
        };
    }
}

/// Why `device`'s Bucket is not taking more, if it is not.
pub(crate) fn held(device: &str) -> Option<Held> {
    HELD.lock().ok()?.as_ref()?.get(device).copied()
}

/// Whether held pairs should look at the room again now (every [`RECHECK`]).
pub(super) fn recheck_due() -> bool {
    static LAST: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
    let Ok(mut last) = LAST.lock() else {
        return false;
    };
    if last.is_some_and(|at| at.elapsed() < RECHECK) {
        return false;
    }
    *last = Some(std::time::Instant::now());
    true
}

/// Reads the saved limit; called once when the worker starts.
pub(super) fn load(dir: &Path) {
    let _ = DIR.set(dir.to_path_buf());
    let saved = std::fs::read_to_string(dir.join(FILE))
        .ok()
        .and_then(|text| text.trim().parse::<u64>().ok())
        .filter(|bytes| *bytes >= 1 << 30);
    LIMIT.store(saved.unwrap_or(DEFAULT_LIMIT), Ordering::Relaxed);
}

/// The limit in bytes.
pub(crate) fn limit() -> u64 {
    match LIMIT.load(Ordering::Relaxed) {
        0 => DEFAULT_LIMIT,
        bytes => bytes,
    }
}

/// Keeps a new limit (at least 1 GiB). Held files go on at the next look.
pub(crate) fn set_limit(bytes: u64) {
    let bytes = bytes.max(1 << 30);
    LIMIT.store(bytes, Ordering::Relaxed);
    if let Some(dir) = DIR.get() {
        let _ = std::fs::write(dir.join(FILE), bytes.to_string());
    }
}

/// From here the Bucket shows a warning: four fifths of `limit`.
pub(crate) fn warn_at(limit: u64) -> u64 {
    limit / 5 * 4
}

/// "10 GiB".
pub(crate) fn limit_words(limit: u64) -> String {
    format!("{} GiB", limit >> 30)
}

/// Whether `size` more bytes fit: `None` if so, else why not. `used` is what
/// the Bucket holds, `free` what the disk has (unknown is not a refusal).
pub(crate) fn refusal(limit: u64, used: u64, free: Option<u64>, size: u64) -> Option<Held> {
    if used.saturating_add(size) > limit {
        Some(Held::Limit)
    } else if free.is_some_and(|free| free < size.saturating_add(DISK_MARGIN)) {
        Some(Held::Disk)
    } else {
        None
    }
}

/// Free bytes on the disk holding `path`.
pub(crate) fn free_on(path: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: `path` is a valid C string and `stat` a valid out pointer.
    (unsafe { libc::statvfs(path.as_ptr(), &mut stat) } == 0)
        .then(|| (stat.f_bavail as u64).saturating_mul(stat.f_frsize as u64))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_over_the_limit_is_held_by_the_limit() {
        assert_eq!(refusal(10 << 30, 9 << 30, None, 2 << 30), Some(Held::Limit));
        assert_eq!(refusal(10 << 30, 9 << 30, None, 1 << 30), None);
    }

    #[test]
    fn a_nearly_full_disk_holds_what_the_limit_allows() {
        let free = Some(DISK_MARGIN + 99);
        assert_eq!(refusal(10 << 30, 0, free, 100), Some(Held::Disk));
        assert_eq!(refusal(10 << 30, 0, free, 99), None);
        assert_eq!(refusal(10 << 30, 0, None, 100), None, "unknown is not no");
    }

    #[test]
    fn the_warning_starts_at_four_fifths() {
        assert_eq!(warn_at(10 << 30), 8 << 30);
        assert_eq!(limit_words(25 << 30), "25 GiB");
    }

    #[test]
    fn a_held_pair_is_remembered_until_it_is_cleared() {
        set_held("space-test-phone", Some(Held::Disk));
        assert_eq!(held("space-test-phone"), Some(Held::Disk));
        set_held("space-test-phone", None);
        assert_eq!(held("space-test-phone"), None);
    }

    #[test]
    fn a_raised_limit_lets_the_same_file_in() {
        assert_eq!(refusal(1 << 30, 1 << 30, None, 1), Some(Held::Limit));
        assert_eq!(refusal(5 << 30, 1 << 30, None, 1), None);
        assert_eq!(limit_words(LIMIT_CHOICES_GIB[1] << 30), "5 GiB");
    }

    #[test]
    fn the_disk_can_be_asked_for_free_space() {
        assert!(free_on(Path::new("/")).is_some());
    }
}
