//! Numbers dialled from DeskLink itself (not the phone's call log, which
//! DeskLink never reads): the last few per phone, newest first, kept on this
//! computer and clearable.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const KEEP: usize = 8;

/// `numbers` with `number` first and any earlier copy (same digits) gone.
pub(crate) fn pushed(mut numbers: Vec<String>, number: &str) -> Vec<String> {
    let digits = |text: &str| {
        text.chars()
            .filter(char::is_ascii_digit)
            .collect::<String>()
    };
    let key = digits(number);
    numbers.retain(|old| digits(old) != key);
    numbers.insert(0, number.to_string());
    numbers.truncate(KEEP);
    numbers
}

fn path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("desklink")
        .join("dial_recents.json")
}

/// Numbers by phone id. A list saved before they were kept per phone does
/// not parse, so it is shown for none.
type ByPhone = BTreeMap<String, Vec<String>>;

fn read(path: &Path) -> ByPhone {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn load_from(path: &Path, device: &str) -> Vec<String> {
    read(path)
        .remove(device)
        .unwrap_or_default()
        .into_iter()
        .filter(|n| crate::device_links::calls::dial_number(n).is_some())
        .take(KEEP)
        .collect()
}

fn save_to(path: &Path, device: &str, numbers: Vec<String>) {
    let mut all = read(path);
    if numbers.is_empty() {
        all.remove(device);
    } else {
        all.insert(device.to_string(), numbers);
    }
    if all.is_empty() {
        let _ = std::fs::remove_file(path);
    } else if let Some(dir) = path.parent() {
        // Dialled numbers: private and atomic, like every other store.
        let _ = crate::device_links::private_fs::create_dir_all(dir);
        let _ = serde_json::to_string(&all)
            .map(|text| crate::device_links::config::write_private(path, text.as_bytes()));
    }
}

pub(crate) fn load(device: &str) -> Vec<String> {
    load_from(&path(), device)
}

/// Remembers a number the person asked phone `device` to dial.
pub(crate) fn add(device: &str, number: &str) {
    save_to(&path(), device, pushed(load(device), number));
}

pub(crate) fn clear(device: &str) {
    save_to(&path(), device, Vec::new());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_first_without_repeats_and_bounded() {
        let mut list = Vec::new();
        for n in ["111", "222", "1 1 1"] {
            list = pushed(list, n);
        }
        assert_eq!(list, ["1 1 1", "222"]);
        for i in 0..20 {
            list = pushed(list, &format!("55500{i}"));
        }
        assert_eq!(list.len(), KEEP);
        assert_eq!(list[0], "5550019");
    }

    #[test]
    fn it_survives_a_round_trip_and_clearing() {
        let dir = std::env::temp_dir().join(format!("dl-recents-{}", std::process::id()));
        let file = dir.join("r.json");
        save_to(
            &file,
            "a",
            vec!["+15551234567".to_string(), "bogus*#".to_string()],
        );
        assert_eq!(load_from(&file, "a"), ["+15551234567"]);
        // Another phone sees none of it, and clearing its own leaves a's.
        assert!(load_from(&file, "b").is_empty());
        save_to(&file, "b", Vec::new());
        assert_eq!(load_from(&file, "a"), ["+15551234567"]);
        save_to(&file, "a", Vec::new());
        assert!(load_from(&file, "a").is_empty());
        // The old list for all phones is shown to none.
        let _ = std::fs::create_dir_all(&dir);
        std::fs::write(&file, r#"["+15551234567"]"#).unwrap();
        assert!(load_from(&file, "a").is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }
}
