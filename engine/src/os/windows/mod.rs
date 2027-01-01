//! Windows' side of the engine. Each file answers for one thing, under the name the engine already uses for it.

pub(crate) mod autostart;
pub(crate) mod checks;
pub(crate) mod control;
pub(crate) mod desk_clipboard;
pub(crate) mod desk_notes;
pub(crate) mod desk_players;
pub(crate) mod desk_screen;
pub(crate) mod desk_sound;
pub(crate) mod desktop_env;
pub(crate) mod dnd_desktop;
pub(crate) mod elevated;
pub(crate) mod explorer;
pub(crate) mod firewall;
mod input;
pub(crate) mod jump_list;
pub(crate) mod notices_off;
pub(crate) mod platform;
mod power;
mod registry;
mod ring;
pub(crate) mod screens;
pub(crate) mod send_to;
pub(crate) mod setup;
pub(crate) mod terminal;
pub(crate) mod text_focus;
pub(crate) mod wifi;

pub(crate) use platform::{NO_CALLS, NO_EXTEND};

/// Which system this is, for a report of a problem.
pub(crate) fn system_words() -> String {
    format!(
        "Windows, build {} ({})",
        checks::build(),
        std::env::consts::ARCH
    )
}

/// Points GStreamer at its parts beside the app (windows/gstreamer.py puts them there), and at nobody else's: another
/// one on this computer may be of another version. Without them, as in a developer's build, it looks where it is set up.
pub(crate) fn use_own_parts() {
    let Some(app) = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.to_path_buf()))
        .filter(|app| app.join("gstreamer").is_dir())
    else {
        return;
    };
    std::env::set_var("GST_PLUGIN_SYSTEM_PATH_1_0", app.join("gstreamer"));
    std::env::remove_var("GST_PLUGIN_PATH_1_0");
    std::env::remove_var("GST_PLUGIN_PATH");
    std::env::set_var("GIO_EXTRA_MODULES", app.join("gio"));
    if let Some(cache) = dirs::cache_dir() {
        // What the parts can do is looked up once and kept here.
        std::env::set_var(
            "GST_REGISTRY_1_0",
            cache.join("DeskLink").join("gstreamer.bin"),
        );
    }
}

/// The registry and other Win32 calls take NUL-terminated UTF-16.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Windows lets only the system itself press these: with full control the helper does.
fn ctrl_alt_del() -> Result<(), String> {
    Err("Only full control can press Ctrl+Alt+Del here. On this computer, open DeskLink's settings and turn on Full control for this device.".into())
}

/// A failed Win32 call in the system's own words, for the log.
fn last_error(what: &str) -> String {
    format!("{what}: {}", std::io::Error::last_os_error())
}
