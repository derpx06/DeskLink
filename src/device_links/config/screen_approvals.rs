//! Phones whose screen approval is kept across restarts (off unless turned on for that phone),
//! with the desktop portal's latest single-use token (empty until the next approval).
//! One file readable by this user only; an entry goes with the pairing.
//!
//! Sibling edges: `files` (where and how it is written).

use super::files::{config_dir, write_private};
use std::collections::BTreeMap;
use std::sync::Mutex;

static FILE: Mutex<()> = Mutex::new(());

fn read() -> BTreeMap<String, String> {
    // Unreadable or damaged reads as empty: the desktop then asks again.
    std::fs::read(config_dir().join("screen-approvals.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn update(change: impl FnOnce(&mut BTreeMap<String, String>)) {
    let _one = FILE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let before = read();
    let mut after = before.clone();
    change(&mut after);
    if after == before {
        return;
    }
    let written = serde_json::to_vec(&after)
        .map_err(|error| error.to_string())
        .and_then(|bytes| {
            std::fs::create_dir_all(config_dir()).map_err(|error| error.to_string())?;
            write_private(&config_dir().join("screen-approvals.json"), &bytes)
        });
    if let Err(error) = written {
        eprintln!("[DeskLink] Could not save the screen approval; it will be asked again: {error}");
    }
}

/// May this phone's approval outlive DeskLink?
pub(crate) fn keeps_screen_approval(device_id: &str) -> bool {
    read().contains_key(device_id)
}

/// Turns it on (nothing approved yet) or off (and forgets what was approved).
pub(crate) fn set_keeps_screen_approval(device_id: &str, keep: bool) {
    update(|all| {
        if keep {
            all.entry(device_id.to_string()).or_default();
        } else {
            all.remove(device_id);
        }
    });
}

pub(super) fn saved_token(device_id: &str) -> Option<String> {
    read().remove(device_id).filter(|token| !token.is_empty())
}

/// Keeps the latest token, only for a phone that was opted in.
pub(super) fn save_token(device_id: &str, token: Option<&str>) {
    update(|all| {
        if let Some(saved) = all.get_mut(device_id) {
            *saved = token.unwrap_or_default().to_string();
        }
    });
}
