//! Windows' side of the engine. Each file answers for one thing, under the name the engine already uses for it.

pub(crate) mod autostart;
pub(crate) mod checks;
pub(crate) mod desk_clipboard;
pub(crate) mod desk_notes;
pub(crate) mod desk_players;
pub(crate) mod desk_screen;
pub(crate) mod desk_sound;
pub(crate) mod desktop_env;
pub(crate) mod dnd_desktop;
mod input;
pub(crate) mod platform;
mod power;
mod registry;
pub(crate) mod terminal;
pub(crate) mod text_focus;
pub(crate) mod wifi;

/// The registry and other Win32 calls take NUL-terminated UTF-16.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// A failed Win32 call in the system's own words, for the log.
fn last_error(what: &str) -> String {
    format!("{what}: {}", std::io::Error::last_os_error())
}
