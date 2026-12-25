//! DeskLink's own keys and state, which are never sent and never copied,
//! whatever name or folder they are reached by.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use gtk::glib;

/// The folders holding DeskLink's own keys and state: never sent.
fn protected_dirs() -> Vec<PathBuf> {
    // One folder on Linux. On Windows the keys are in Roaming, and GLib means Local, where the rest is.
    let mut dirs = vec![
        crate::device_links::config::desklink_config_root(),
        glib::user_config_dir().join("desklink"),
    ];
    dirs.push(
        std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
            .unwrap_or_default()
            .join("desklink"),
    );
    dirs.push(glib::user_cache_dir().join("desklink"));
    // The symlink-resolved forms count too.
    let real: Vec<PathBuf> = dirs.iter().filter_map(|d| d.canonicalize().ok()).collect();
    dirs.extend(real);
    dirs
}

/// (device, inode) of the files inside the protected folders (a few levels,
/// a few hundred entries): a hard link elsewhere is the same file.
fn protected_ids(dirs: &[PathBuf]) -> HashSet<(u64, u64)> {
    let mut ids = HashSet::new();
    let mut folders: Vec<(PathBuf, u8)> = dirs.iter().map(|d| (d.clone(), 0)).collect();
    while let Some((dir, depth)) = folders.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            if ids.len() >= 500 {
                return ids;
            }
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                if depth < 3 {
                    folders.push((entry.path(), depth + 1));
                }
            } else if meta.is_file() {
                ids.extend(crate::sys::file_id(&entry.path()));
            }
        }
    }
    ids
}

/// Whether `path` is one of DeskLink's own files (or a hard link to one).
pub(crate) fn is_protected(path: &Path, dirs: &[PathBuf], ids: &HashSet<(u64, u64)>) -> bool {
    path.canonicalize()
        .is_ok_and(|real| dirs.iter().any(|dir| real.starts_with(dir)))
        || dirs.iter().any(|dir| path.starts_with(dir))
        // A hard link to one of our files, from anywhere.
        || crate::sys::file_id(path).is_some_and(|id| ids.contains(&id))
}

/// The folders and files of DeskLink's own state, for [`is_protected`].
pub(crate) fn protected_set() -> (Vec<PathBuf>, HashSet<(u64, u64)>) {
    let dirs = protected_dirs();
    let ids = protected_ids(&dirs);
    (dirs, ids)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_private_key_is_protected_where_it_is_kept() {
        let key = crate::device_links::config::desklink_config_root()
            .join("protocol")
            .join("privateKey.pem");
        let (dirs, ids) = super::protected_set();
        assert!(super::is_protected(&key, &dirs, &ids), "{dirs:?}");
    }
}
