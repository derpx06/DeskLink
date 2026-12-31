//! macOS' side of the engine. Each file answers for one thing, under the name the engine already uses for it.
//! macOS 14 is the oldest one DeskLink runs on (docs/MACOS.md).

pub(crate) mod autostart;
mod capture;
pub(crate) mod checks;
pub(crate) mod desk_clipboard;
pub(crate) mod desk_notes;
pub(crate) mod desk_players;
pub(crate) mod desk_screen;
pub(crate) mod desk_sound;
pub(crate) mod desktop_env;
pub(crate) mod dnd_desktop;
pub(crate) mod input;
pub(crate) mod layout;
pub(crate) mod permissions;
pub(crate) mod platform;
mod power;
mod ring;
pub(crate) mod screens;
pub(crate) mod secrets;
pub(crate) mod terminal;
pub(crate) mod text_focus;
pub(crate) mod wifi;

pub(crate) use platform::{NO_CALLS, NO_EXTEND};

/// Which system this is, for a report of a problem.
pub(crate) fn system_words() -> String {
    format!("macOS {} ({})", checks::version(), std::env::consts::ARCH)
}

/// Points GStreamer at its parts in the app (macos/bundle.py puts them there), and at nobody else's: another one on
/// this computer may be of another version. Without them, as in a developer's build, it looks where it is set up.
pub(crate) fn use_own_parts() {
    // Contents/MacOS/DeskLink -> Contents/PlugIns
    let Some(parts) = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.canonicalize().ok()?.parent()?.parent()?.join("PlugIns")))
        .filter(|parts| parts.join("gstreamer").is_dir())
    else {
        return;
    };
    std::env::set_var("GST_PLUGIN_SYSTEM_PATH_1_0", parts.join("gstreamer"));
    std::env::remove_var("GST_PLUGIN_PATH_1_0");
    std::env::remove_var("GST_PLUGIN_PATH");
    std::env::set_var("GIO_EXTRA_MODULES", parts.join("gio"));
    // The parts are looked at by this process itself: the program GStreamer has for it is not in the app.
    std::env::set_var("GST_REGISTRY_FORK", "no");
    if let Some(cache) = dirs::cache_dir() {
        // What the parts can do is looked up once and kept here.
        let cache = cache.join("desklink");
        let _ = std::fs::create_dir_all(&cache);
        std::env::set_var("GST_REGISTRY_1_0", cache.join("gstreamer.bin"));
    }
}

/// Says `message` to the person at this computer.
fn notice(message: impl Into<String>) {
    let message = message.into();
    eprintln!("[DeskLink] {message}");
    crate::device_links::webrtc::capture::notify(
        crate::device_links::daemon::handle::DaemonEvent::DeskNotice { message },
    );
}
