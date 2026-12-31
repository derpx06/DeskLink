//! File operations under a pair's root: safe target paths, hashing, mtimes,
//! the case folding of names, putting a received file in place, the trash,
//! Bucket folders and GTK bookmarks.
//!
//! Sibling edges: `model`. Outside: `file_protocol::validate_relpath`, gio.

use super::*;

pub(super) fn sha256_of(path: &Path) -> Option<String> {
    let mut file = fs::File::open(path).ok()?;
    let mut hasher = openssl::sha::Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let count = file.read(&mut buffer).ok()?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    Some(
        hasher
            .finish()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect(),
    )
}

/// A name of the Bucket as this system's disk holds it. Windows refuses letters a phone allows (`What?.txt`).
pub(super) fn on_disk(name: &str) -> std::borrow::Cow<'_, str> {
    #[cfg(windows)]
    return crate::core::file_protocol::to_windows_segment(name).into();
    #[cfg(not(windows))]
    name.into()
}

/// The Bucket's name of what this system's disk calls `name`.
pub(super) fn from_disk(name: &str) -> String {
    #[cfg(windows)]
    return crate::core::file_protocol::from_windows_segment(name);
    #[cfg(not(windows))]
    name.into()
}

/// Where `relpath` of the Bucket is, nothing checked.
pub(super) fn place(root: &Path, relpath: &str) -> PathBuf {
    let mut path = root.to_path_buf();
    path.extend(relpath.split('/').map(|name| on_disk(name).into_owned()));
    path
}

/// `root`/`relpath`, creating the directories on the way; refuses any that
/// is not a real directory (a symlink could lead outside the root).
pub(super) fn target_path(root: &Path, relpath: &str) -> Result<PathBuf, String> {
    validate_relpath(relpath)?;
    let mut path = root.to_path_buf();
    let segments: Vec<&str> = relpath.split('/').collect();
    for segment in &segments[..segments.len() - 1] {
        path.push(&*on_disk(segment));
        match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.is_dir() => {}
            Ok(_) => return Err("A folder on the way is not a folder".into()),
            Err(_) => fs::create_dir(&path).map_err(|_| "Could not create a folder".to_string())?,
        }
    }
    path.push(&*on_disk(segments[segments.len() - 1]));
    if fs::symlink_metadata(&path).is_ok_and(|metadata| !metadata.is_file()) {
        return Err("Something that is not a file is in the way".into());
    }
    Ok(path)
}

/// [`target_path`] for reading, deleting and moving away: the same checks,
/// but nothing is created (a path whose folders are missing is just absent).
pub(super) fn read_path(root: &Path, relpath: &str) -> Result<PathBuf, String> {
    validate_relpath(relpath)?;
    let mut path = root.to_path_buf();
    let segments: Vec<&str> = relpath.split('/').collect();
    for segment in &segments[..segments.len() - 1] {
        path.push(&*on_disk(segment));
        match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.is_dir() => {}
            Ok(_) => return Err("A folder on the way is not a folder".into()),
            Err(_) => {}
        }
    }
    path.push(&*on_disk(segments[segments.len() - 1]));
    if fs::symlink_metadata(&path).is_ok_and(|metadata| !metadata.is_file()) {
        return Err("Something that is not a file is in the way".into());
    }
    Ok(path)
}

/// `root`/`relpath` as a folder, made with every folder on the way.
pub(super) fn make_dir(root: &Path, relpath: &str) -> Result<PathBuf, String> {
    if relpath.is_empty() {
        return Ok(root.to_path_buf());
    }
    validate_relpath(relpath)?;
    let mut path = root.to_path_buf();
    for segment in relpath.split('/') {
        path.push(&*on_disk(segment));
        match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.is_dir() => {}
            Ok(_) => return Err("Something that is not a folder is in the way".into()),
            Err(_) => fs::create_dir(&path).map_err(|_| "Could not create a folder".to_string())?,
        }
    }
    Ok(path)
}

/// Whether the local file still matches what the manifest says (absent
/// when the manifest has no live entry).
pub(super) fn unchanged(path: &Path, entry: Option<&Entry>) -> bool {
    match (
        fs::symlink_metadata(path),
        entry.filter(|entry| !entry.deleted),
    ) {
        (Err(_), None) => true,
        (Ok(metadata), Some(entry)) if entry.dir => metadata.is_dir(),
        (Ok(metadata), Some(entry)) => {
            metadata.is_file() && metadata.len() == entry.size && mtime_ms(&metadata) == entry.mtime
        }
        _ => false,
    }
}

const BUCKET_DIR: &str = "DeskLink Bucket";
/// The name a Bucket folder waits under while its parent is made (resumed from the journal after a crash).
pub(super) const BUCKET_DIR_HOLD: &str = "DeskLink Bucket.moving-";

/// The one folder every phone's Bucket lives in (a folder per phone inside it).
pub(super) fn bucket_parent(home: &Path) -> PathBuf {
    home.join(BUCKET_DIR)
}

/// A phone's name as a folder name: no separators or control characters, at most 40 characters.
pub(super) fn folder_name(phone: &str) -> String {
    let phone: String = phone
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | '\0') || c.is_control() {
                ' '
            } else {
                c
            }
        })
        .take(40)
        .collect();
    let phone = phone.trim();
    // "." and ".." are not names: the folder would be (or hold) the parent.
    if phone.is_empty() || phone.chars().all(|c| c == '.') {
        "phone"
    } else {
        phone
    }
    .to_string()
}

/// `name`, `name 2`, `name 3` … the first not in `used`.
pub(super) fn numbered(name: &str, used: &HashSet<String>) -> String {
    (1..1000)
        .map(|n| {
            if n == 1 {
                name.to_string()
            } else {
                format!("{name} {n}")
            }
        })
        .find(|candidate| !used.contains(candidate))
        .unwrap_or_else(|| format!("{name} {}", uuid::Uuid::new_v4().simple()))
}

/// Where a phone's Bucket goes: `~/DeskLink Bucket/<phone>`, one folder per
/// phone inside the one DeskLink folder (the parent itself syncs nothing).
/// While a Bucket still sits in the old place (the parent itself, or a
/// sibling) a new phone gets an old-style sibling, so it never lands inside
/// another phone's synced folder; the move to the new layout comes when the
/// phones link.
pub(super) fn bucket_root(home: &Path, phone: &str, taken: &[PathBuf]) -> PathBuf {
    let parent = bucket_parent(home);
    let free = |path: &Path| {
        !taken
            .iter()
            .any(|root| root.starts_with(path) || path.starts_with(root))
    };
    let name = folder_name(phone);
    if !taken.iter().any(|root| parent.starts_with(root)) {
        let used: HashSet<String> = (1..1000)
            .map(|n| {
                if n == 1 {
                    name.clone()
                } else {
                    format!("{name} {n}")
                }
            })
            .filter(|candidate| !free(&parent.join(candidate)))
            .collect();
        return parent.join(numbered(&name, &used));
    }
    (1..100)
        .map(|number| match number {
            1 => home.join(format!("{BUCKET_DIR} ({name})")),
            n => home.join(format!("{BUCKET_DIR} ({name} {n})")),
        })
        .find(|path| free(path))
        .unwrap_or_else(|| home.join(format!("{BUCKET_DIR} {}", uuid::Uuid::new_v4().simple())))
}

/// A Bucket root of the old layout: a folder of its own in `home`, named
/// "DeskLink Bucket" or "DeskLink Bucket (<phone>)".
pub(super) fn is_legacy_root(home: &Path, root: &Path) -> bool {
    root.parent() == Some(home)
        && root
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name == BUCKET_DIR || name.starts_with("DeskLink Bucket "))
}

/// The phone an old sibling folder was made for: "DeskLink Bucket (Pixel 9)" gives "Pixel 9".
pub(super) fn legacy_phone(root: &Path) -> Option<String> {
    let name = root.file_name()?.to_str()?;
    Some(
        name.strip_prefix("DeskLink Bucket (")?
            .strip_suffix(')')?
            .to_string(),
    )
}

/// The folder name for a phone's Bucket: its name, unique among `used`.
pub(super) fn phone_folder(phone: &str, used: &HashSet<String>) -> String {
    numbered(&folder_name(phone), used)
}

/// Renames in order, each remembered in `journal` first, so a crash resumes
/// them (a folder is only ever whole at its old place or its new one, never
/// half-filled). A step whose source is gone was done already; a step whose
/// target exists is refused. `false` when it did not all happen.
pub(super) fn run_moves(journal: &Path, moves: Vec<(PathBuf, PathBuf)>) -> bool {
    let write = |rest: &[(PathBuf, PathBuf)]| {
        if rest.is_empty() {
            let _ = fs::remove_file(journal);
        } else {
            let _ = fs::write(journal, serde_json::to_vec(rest).unwrap_or_default());
        }
    };
    let mut rest = moves;
    write(&rest);
    while let Some((from, to)) = rest.first().cloned() {
        if from.exists() {
            if to.exists() {
                let _ = fs::remove_file(journal);
                return false;
            }
            if let Some(parent) = to.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if fs::rename(&from, &to).is_err() {
                return false;
            }
        }
        rest.remove(0);
        write(&rest);
    }
    true
}

/// Finishes the renames a crash left in `journal`.
pub(super) fn resume_moves(journal: &Path) {
    if let Some(moves) = fs::read(journal)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Vec<(PathBuf, PathBuf)>>(&bytes).ok())
    {
        run_moves(journal, moves);
    }
}

/// `name` in `dir`, or `name (2)`, `name (3)` … before the extension when
/// it is taken.
pub(super) fn unique_in(dir: &Path, name: &str) -> PathBuf {
    unique_among(dir, name, &HashSet::new())
}

/// [`unique_in`], also avoiding names in `taken` (picked, not yet written).
pub(super) fn unique_among(dir: &Path, name: &str, taken: &HashSet<PathBuf>) -> PathBuf {
    // The phone's file system may not tell "Photo.jpg" from "photo.jpg"
    // (and neither does a case-folding one here): the same rule as the case
    // clashes of a sync, so a name that differs only by case is taken.
    let lower = |path: &Path| fold_name(&path.to_string_lossy());
    let existing: HashSet<String> = fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| lower(&entry.path()))
                .collect()
        })
        .unwrap_or_default();
    let taken_lower: HashSet<String> = taken.iter().map(|path| lower(path)).collect();
    let free = |path: &Path| {
        fs::symlink_metadata(path).is_err()
            && !taken.contains(path)
            && !existing.contains(&lower(path))
            && !taken_lower.contains(&lower(path))
    };
    let first = dir.join(name);
    if free(&first) {
        return first;
    }
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() && extension.len() <= 16 => {
            (stem.to_string(), format!(".{extension}"))
        }
        _ => (name.to_string(), String::new()),
    };
    (2..10_000)
        .map(|number| dir.join(format!("{stem} ({number}){extension}")))
        .find(|path| free(path))
        .unwrap_or_else(|| {
            dir.join(format!(
                "{stem} {}{extension}",
                uuid::Uuid::new_v4().simple()
            ))
        })
}

/// The user's home, where Buckets go (tests: a scratch folder).
pub(super) fn home() -> PathBuf {
    #[cfg(test)]
    {
        TEST_HOME
            .with(|home| home.borrow().clone())
            .unwrap_or_else(std::env::temp_dir)
    }
    #[cfg(not(test))]
    {
        gtk::glib::home_dir()
    }
}

#[cfg(test)]
thread_local! {
    pub(super) static TEST_HOME: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// GTK's bookmarks file (Files' sidebar on any GTK file manager).
fn bookmarks_file() -> Option<PathBuf> {
    #[cfg(test)]
    {
        TEST_BOOKMARKS.with(|path| path.borrow().clone())
    }
    #[cfg(not(test))]
    {
        Some(
            gtk::glib::user_config_dir()
                .join("gtk-3.0")
                .join("bookmarks"),
        )
    }
}

#[cfg(test)]
thread_local! {
    pub(super) static TEST_BOOKMARKS: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// Adds (or removes) `folder` from the Files sidebar. Best effort; written
/// atomically, other lines untouched.
pub(super) fn bookmark(folder: &Path, add: bool) {
    let Some(file) = bookmarks_file() else {
        return;
    };
    let uri = gtk::prelude::FileExt::uri(&gtk::gio::File::for_path(folder)).to_string();
    let label = folder
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("DeskLink Bucket");
    let old = fs::read_to_string(&file).unwrap_or_default();
    let ours = |line: &str| line == uri || line.starts_with(&format!("{uri} "));
    let mut lines: Vec<String> = old
        .lines()
        .filter(|line| !ours(line))
        .map(str::to_string)
        .collect();
    if add {
        lines.push(format!("{uri} {label}"));
    }
    let mut new = lines.join("\n");
    if !new.is_empty() {
        new.push('\n');
    }
    if new == old {
        return;
    }
    if let Some(dir) = file.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let temporary = file.with_extension("desklink-tmp");
    if fs::write(&temporary, new).is_ok() && fs::rename(&temporary, &file).is_err() {
        let _ = fs::remove_file(&temporary);
    }
}

/// Moves `from` into place at `to` atomically: a rename, or a copy to a
/// temporary name beside it and a rename.
pub(super) fn put_in_place(from: &Path, to: &Path, mtime: i64) -> Result<(), String> {
    let temporary = to.with_file_name(format!(".desklink-{}.tmp", uuid::Uuid::new_v4().simple()));
    if fs::rename(from, &temporary).is_err() {
        fs::copy(from, &temporary).map_err(|_| "Could not write the file".to_string())?;
        let _ = fs::remove_file(from);
    }
    let file = fs::OpenOptions::new()
        .write(true)
        .open(&temporary)
        .map_err(|_| "Could not write the file".to_string())?;
    let _ = file.sync_all();
    drop(file);
    // As any received file: marked as come from elsewhere on Windows, readable
    // like the person's own new files elsewhere (it was written owner-only).
    crate::sys::make_shared(&temporary);
    // A file the person made private stays private when its content changes.
    #[cfg(unix)]
    if let Ok(old) = fs::metadata(to) {
        let _ = fs::set_permissions(&temporary, old.permissions());
    }
    crate::sys::replace_file(&temporary, to).map_err(|_| {
        let _ = fs::remove_file(&temporary);
        "Could not put the file in place".to_string()
    })?;
    // The source's mtime only now: while the temporary carried that old time,
    // a concurrent scan's stale-temporary sweep (age > 1 h) could delete it.
    let time = UNIX_EPOCH + Duration::from_millis(mtime.max(0) as u64);
    if let Ok(file) = fs::OpenOptions::new().write(true).open(to) {
        let _ = file.set_modified(time);
    }
    Ok(())
}

/// Removes a local file: to the trash when the desktop has one.
/// Moves a local file to the trash; false when the desktop has none for it.
/// A file is never deleted for good because a peer said so.
pub(super) fn trash(path: &Path) -> bool {
    #[cfg(test)]
    {
        if TEST_TRASH_FAILS.with(std::cell::Cell::get) {
            return false;
        }
        TEST_TRASHED.with(|count| count.set(count.get() + 1));
        if path.is_dir() {
            fs::remove_dir_all(path).is_ok()
        } else {
            fs::remove_file(path).is_ok()
        }
    }
    #[cfg(not(test))]
    {
        let file = gtk::gio::File::for_path(path);
        gtk::prelude::FileExt::trash(&file, gtk::gio::Cancellable::NONE).is_ok()
    }
}

#[cfg(test)]
thread_local! {
    /// Tests: a desktop without a trash (this test's thread only).
    pub(super) static TEST_TRASH_FAILS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Tests: how many items were sent to the trash (this thread).
    pub(super) static TEST_TRASHED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(super) fn mtime_ms(metadata: &fs::Metadata) -> i64 {
    metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

/// The case folding both apps use to decide that two names are "the same
/// name" ("W3 — case clashes (folding)" in stageD-protocol.md): per code
/// point, the SIMPLE lowercase mapping only, taken when it yields exactly one
/// character and otherwise left as it is; no locale, no final-sigma context
/// (which `str::to_lowercase` applies), no normalisation. So `Σ` is `σ`
/// everywhere (never `ς`), `İ` and `ß` stay, `𐐀` becomes `𐐨`, and `é` typed
/// as `e` + U+0301 is another name than the precomposed one.
pub(crate) fn fold_name(name: &str) -> String {
    name.chars()
        .map(|c| {
            let mut lower = c.to_lowercase();
            match (lower.next(), lower.next()) {
                (Some(single), None) => single,
                _ => c,
            }
        })
        .collect()
}
