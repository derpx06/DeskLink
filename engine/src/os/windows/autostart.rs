//! Starting at sign-in: the person's own `Run` key, which Task Manager and Settings list under Startup apps.

use std::path::Path;

use super::registry;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Where Task Manager and Settings keep their own switch.
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const NAME: &str = "DeskLink";

pub fn set(enabled: bool) -> Result<(), String> {
    // Set here, it is on: a leftover "off" in Task Manager would win.
    let _ = registry::remove_user_value(APPROVED, NAME);
    if !enabled {
        return registry::remove_user_value(RUN, NAME);
    }
    write(&std::env::current_exe().map_err(|error| error.to_string())?)
}

fn write(program: &Path) -> Result<(), String> {
    registry::set_user_text(
        RUN,
        NAME,
        &format!("\"{}\" --background", program.display()),
    )
}

/// For the uninstaller. "Off" in Task Manager stays on record: DeskLink installed again is off as well.
pub(super) fn remove() -> Result<(), String> {
    if !switched_off(registry::user_bytes(APPROVED, NAME).as_deref()) {
        let _ = registry::remove_user_value(APPROVED, NAME);
    }
    registry::remove_user_value(RUN, NAME)
}

/// For the installer: the uninstaller took the entry of somebody who kept their settings, and DeskLink would read that as
/// turned off by them. `program` is what the entry starts; this one is only the installer's helper.
pub(super) fn restore(program: &Path) -> Result<(), String> {
    // Read here, not by `Config::load`: that makes a new identity when there is none, and the app is to do that.
    let config = crate::device_links::config::desklink_config_root().join("protocol/config.json");
    let entry = registry::user_text(RUN, NAME);
    let record = registry::user_bytes(APPROVED, NAME);
    match std::fs::read(config) {
        Ok(config) if lost(&config, entry.as_deref(), record.as_deref()) => write(program),
        _ => Ok(()),
    }
}

/// Whether the entry is gone though the saved setting is on and nobody switched it off in Task Manager.
fn lost(config: &[u8], entry: Option<&str>, record: Option<&[u8]>) -> bool {
    entry.is_none()
        && !switched_off(record)
        && serde_json::from_slice::<serde_json::Value>(config)
            .is_ok_and(|config| config["settings"]["start_at_login"] == true)
}

/// Task Manager's record starts with an odd byte when the person switched the app off there.
fn switched_off(record: Option<&[u8]>) -> bool {
    record
        .and_then(|bytes| bytes.first())
        .is_some_and(|first| first & 1 == 1)
}

pub fn turned_off_elsewhere() -> bool {
    registry::user_text(RUN, NAME).is_none()
        || switched_off(registry::user_bytes(APPROVED, NAME).as_deref())
}

/// The program a `Run` command starts.
fn program_of(command: &str) -> Option<&str> {
    command.strip_prefix('"')?.split('"').next()
}

/// At start, with the setting on: writes the entry again when it points at a program that is gone (installed elsewhere).
pub fn repair_stale_entry() {
    let gone = registry::user_text(RUN, NAME).is_some_and(|command| {
        program_of(&command).is_some_and(|path| !std::path::Path::new(path).exists())
    });
    if !gone || switched_off(registry::user_bytes(APPROVED, NAME).as_deref()) {
        return;
    }
    if let Err(error) = set(true) {
        eprintln!("[DeskLink] The sign-in entry could not be repaired: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_managers_switch_and_the_command_are_read() {
        assert!(!switched_off(None));
        assert!(!switched_off(Some(&[2, 0, 0, 0])));
        assert!(switched_off(Some(&[3, 0, 0, 0])));
        assert_eq!(
            program_of(r#""C:\Desk Link\a.exe" --background"#),
            Some(r"C:\Desk Link\a.exe")
        );
    }

    #[test]
    fn the_entry_comes_back_only_for_somebody_who_had_it_on() {
        let on = br#"{"settings":{"start_at_login":true}}"#;
        assert!(lost(on, None, None));
        assert!(!lost(on, Some("\"a.exe\" --background"), None));
        assert!(!lost(on, None, Some(&[3, 0, 0, 0])));
        assert!(!lost(
            br#"{"settings":{"start_at_login":false}}"#,
            None,
            None
        ));
        // Not decided yet: the app's first start does that.
        assert!(!lost(br#"{"settings":{}}"#, None, None));
        assert!(!lost(b"damaged", None, None));
    }
}
