//! The parts that need Windows.

#[path = "../../../engine/src/os/windows/input.rs"]
mod input;
#[path = "../../../engine/src/os/windows/screens.rs"]
mod screens;

mod desktops;
mod helper;
mod lid;
mod service;
mod setup;
mod store;

use crate::pipe;

/// The folder below Program Files, the service and the key of the registry are all found by these names.
const NAME: &str = "DeskLink Control";
const SERVICE: &str = "DeskLinkControl";

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// A failed Win32 call in the system's own words.
fn last_error(what: &str) -> String {
    format!("{what}: {}", std::io::Error::last_os_error())
}

/// The one shortcut Windows takes from nobody but a service: the helper asks ours.
fn ctrl_alt_del() -> Result<(), String> {
    helper::ask_for_keys()
}

/// One line in the log beside the program, which only an administrator can write; what people type is never in it.
fn log(line: &str) {
    use std::io::Write;
    let Some(file) = std::env::current_exe()
        .ok()
        .map(|exe| exe.with_file_name("control.log"))
    else {
        return;
    };
    // Small for ever: the old one is kept once.
    if std::fs::metadata(&file).is_ok_and(|about| about.len() > 256 * 1024) {
        let _ = std::fs::rename(&file, file.with_extension("old.log"));
    }
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)
    {
        let _ = writeln!(file, "{seconds} [{}] {line}", std::process::id());
    }
}

pub(crate) fn main() -> i32 {
    let mut words = std::env::args().skip(1);
    let word = words.next().unwrap_or_default();
    let rest: Vec<String> = words.collect();
    match (word.as_str(), rest.as_slice()) {
        ("service", []) => service::run(),
        ("helper", [stop, keys]) => helper::run(stop, keys),
        ("on", [device, name, certificate]) => setup::on(device, name, certificate),
        ("off", []) => setup::off(),
        _ => 2,
    }
}
