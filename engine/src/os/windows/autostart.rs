//! Starting at sign-in: the person's own `Run` key, which Task Manager and Settings list under Startup apps.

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
    let program = std::env::current_exe().map_err(|error| error.to_string())?;
    registry::set_user_text(
        RUN,
        NAME,
        &format!("\"{}\" --background", program.display()),
    )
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
}
