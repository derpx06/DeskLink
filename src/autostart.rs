//! Starting DeskLink at login, so a phone can reach this computer after a
//! reboot without anyone opening the app first.
//!
//! A native install writes an XDG autostart entry that starts the background
//! service (no window). A Flatpak cannot write there; it asks the Background
//! portal, which records the autostart entry on the app's behalf.

use std::path::PathBuf;

use gtk::gio;
use gtk::glib;
use gtk::glib::variant::ToVariant;

const APP_ID: &str = "derx06.desklink.com";

/// A store path dies with the next garbage collection or update, and desktops then skip the entry
/// while the switch still reads on.
const NIX_STORE_NOTICE: &str =
    "DeskLink is running from the Nix store, whose path changes on every update. \
Install it with environment.systemPackages or home-manager, then turn this on again.";

fn in_flatpak() -> bool {
    std::path::Path::new("/.flatpak-info").exists()
}

fn entry_path() -> Option<PathBuf> {
    Some(
        dirs::config_dir()?
            .join("autostart")
            .join(format!("{APP_ID}.desktop")),
    )
}

/// The autostart entry for a native install. `executable` is an absolute
/// path: a bare name would be searched on the login manager's `PATH`, which
/// often lacks `~/.local/bin`, and systemd's autostart generator drops an
/// entry whose `TryExec` it cannot find.
pub(crate) fn entry(executable: &str) -> String {
    // An absolute `Exec` path is always quoted: whitespace, quotes, `%`, `$`,
    // `&`, `;`, parentheses... in a folder name all break GLib's parsing. `TryExec` makes every desktop skip the entry once the
    // program is gone, so an uninstall leaves no broken autostart behind; it
    // is written only for a path that cannot be misread as a name to search.
    let exec = if executable.starts_with('/') {
        crate::send_to::desktop_exec_quoted(std::path::Path::new(executable))
    } else {
        executable.to_string()
    };
    let try_exec = if executable.starts_with('/') {
        format!("TryExec={executable}\n")
    } else {
        String::new()
    };
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=DeskLink\n\
         Comment=Keep this computer reachable from your phone\n\
         {try_exec}\
         Exec={exec} --gapplication-service\n\
         Icon={APP_ID}\n\
         X-GNOME-Autostart-enabled=true\n\
         NoDisplay=true\n"
    )
}

/// The absolute path to start at login: the installed `desklink` on `PATH`
/// when there is one (it survives an upgrade that moves this binary), else
/// the running binary.
fn executable(path_var: Option<std::ffi::OsString>, current: Option<PathBuf>) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    path_var
        .iter()
        .flat_map(std::env::split_paths)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join("desklink"))
        .find(|candidate| {
            candidate
                .metadata()
                .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        })
        .or(current.map(live_path))
        .filter(|path| path.is_absolute())
}

/// After an update replaced the binary while it ran, Linux names it
/// ".../desklink (deleted)"; the new file at the same path is the one to start.
fn live_path(path: PathBuf) -> PathBuf {
    path.to_str()
        .and_then(|text| text.strip_suffix(" (deleted)"))
        .map_or(path.clone(), PathBuf::from)
}

/// The file that started this DeskLink: an AppImage's own file, not the
/// binary inside its mount (`/tmp/.mount_*`), which is gone by the next login.
fn this_program(appimage: Option<PathBuf>, current: Option<PathBuf>) -> Option<PathBuf> {
    appimage.filter(|path| path.is_absolute()).or(current)
}

/// Turns starting at login on or off.
pub fn set(enabled: bool) -> Result<(), String> {
    if in_flatpak() {
        return request_background(enabled);
    }
    let path = entry_path().ok_or("No configuration directory")?;
    if !enabled {
        return match std::fs::remove_file(&path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.to_string()),
            _ => Ok(()),
        };
    }
    let running = this_program(
        std::env::var_os("APPIMAGE").map(PathBuf::from),
        std::env::current_exe().ok(),
    );
    let executable = executable(std::env::var_os("PATH"), running)
        .ok_or("DeskLink could not find its own program to start at login")?
        .to_string_lossy()
        .into_owned();
    if executable.starts_with("/nix/store/") {
        return Err(NIX_STORE_NOTICE.to_string());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    }
    std::fs::write(&path, entry(&executable)).map_err(|error| error.to_string())
}

/// Whether an autostart entry's text still starts the program: present, and
/// not switched off the way desktops' own Autostart settings do it
/// (`Hidden=true`, `X-GNOME-Autostart-enabled=false`).
fn starts(text: Option<&str>) -> bool {
    text.is_some_and(|text| {
        !text.lines().map(str::trim).any(|line| {
            line.eq_ignore_ascii_case("Hidden=true")
                || line.eq_ignore_ascii_case("X-GNOME-Autostart-enabled=false")
        })
    })
}

/// A native install whose entry was removed or switched off outside DeskLink
/// (the desktop's Autostart settings, a restored or copied home): the
/// setting must follow it, or the switch reads on while nothing starts.
/// Unknown in a Flatpak (the portal keeps the entry), so never there.
pub fn turned_off_elsewhere() -> bool {
    !in_flatpak()
        && entry_path().is_some_and(|path| !starts(std::fs::read_to_string(path).ok().as_deref()))
}

/// An entry whose `TryExec` program is gone: desktops skip it while the switch
/// reads on. One a person edited to a program that exists is left alone.
fn try_exec_missing(text: &str) -> bool {
    text.lines()
        .find_map(|line| line.trim().strip_prefix("TryExec="))
        .is_some_and(|path| path.starts_with('/') && !std::path::Path::new(path).exists())
}

/// At start, with the setting on: write the entry again from the running
/// program when the one on disk points at a binary that is gone (a dev build,
/// an AppImage or `~/.local/bin` copy later replaced by a package).
pub fn repair_stale_entry() {
    if in_flatpak() {
        return;
    }
    let stale = entry_path()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .is_some_and(|text| starts(Some(&text)) && try_exec_missing(&text));
    if stale {
        if let Err(error) = set(true) {
            eprintln!("[Autostart] Could not repair the entry: {error}");
        }
    }
}

/// `org.freedesktop.portal.Background.RequestBackground`. Fire and forget:
/// the portal may show its own dialog, and its answer arrives later as a
/// signal nobody needs here. A portal that is missing is an error.
fn request_background(enabled: bool) -> Result<(), String> {
    let bus = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>)
        .map_err(|error| error.to_string())?;
    let options = glib::VariantDict::new(None);
    options.insert_value(
        "reason",
        &"Keep this computer reachable from your device".to_variant(),
    );
    options.insert_value("autostart", &enabled.to_variant());
    options.insert_value(
        "commandline",
        &vec!["desklink", "--gapplication-service"].to_variant(),
    );
    options.insert_value("dbus-activatable", &false.to_variant());
    // Waits for the portal's reply (not for the person's answer to its dialog): this runs on the
    // daemon's thread, and a missing portal must undo the setting, not read as done.
    bus.call_sync(
        Some("org.freedesktop.portal.Desktop"),
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.Background",
        "RequestBackground",
        Some(&("", options.end()).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        5000,
        None::<&gio::Cancellable>,
    )
    .map(|_| ())
    .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    #[test]
    fn an_entry_removed_or_switched_off_by_the_desktop_does_not_start() {
        let ours = super::entry("/usr/bin/desklink");
        assert!(super::starts(Some(&ours)));
        assert!(!super::starts(None));
        assert!(!super::starts(Some(&format!("{ours}Hidden=true\n"))));
        assert!(!super::starts(Some(&ours.replace(
            "X-GNOME-Autostart-enabled=true",
            "X-GNOME-Autostart-enabled=false"
        ))));
    }

    #[test]
    fn an_entry_for_a_program_that_is_gone_is_stale() {
        assert!(super::try_exec_missing(&super::entry(
            "/nonexistent/desklink"
        )));
        assert!(!super::try_exec_missing(&super::entry("/bin/sh")));
        assert!(!super::try_exec_missing(&super::entry("desklink")));
    }

    #[test]
    fn the_entry_starts_the_background_service_without_a_window() {
        let entry = super::entry("/usr/bin/desklink");
        assert!(entry.contains("Exec=\"/usr/bin/desklink\" --gapplication-service\n"));
        assert!(entry.contains("TryExec=/usr/bin/desklink\n"));
        assert!(entry.contains("NoDisplay=true"));
    }

    #[test]
    fn the_entry_skips_itself_once_uninstalled_and_quotes_odd_paths() {
        let spaced = super::entry("/tmp/My Apps/desklink");
        assert!(spaced.contains("TryExec=/tmp/My Apps/desklink\n"));
        assert!(spaced.contains("Exec=\"/tmp/My Apps/desklink\" --gapplication-service\n"));
    }

    #[test]
    fn a_path_with_shell_or_field_characters_is_quoted() {
        let odd = super::entry("/home/o'neil/100%/a&b;(c)/desklink");
        assert!(
            odd.contains("Exec=\"/home/o'neil/100%%/a&b;(c)/desklink\" --gapplication-service\n")
        );
    }

    #[test]
    fn a_replaced_binary_is_started_by_its_path_not_its_deleted_name() {
        assert_eq!(
            super::executable(None, Some(PathBuf::from("/opt/d/desklink (deleted)"))),
            Some(PathBuf::from("/opt/d/desklink"))
        );
    }

    #[test]
    fn a_name_that_is_not_a_path_gets_no_tryexec() {
        // A bare name would be looked up on the login manager's PATH.
        let bare = super::entry("desklink");
        assert!(!bare.contains("TryExec"));
        assert!(bare.contains("Exec=desklink --gapplication-service\n"));
    }

    #[test]
    fn the_program_is_an_absolute_path_found_on_path_or_the_running_binary() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("desklink-autostart-{}", std::process::id()));
        let bin = dir.join(".local").join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let installed = bin.join("desklink");
        std::fs::write(&installed, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&installed, std::fs::Permissions::from_mode(0o755)).unwrap();
        let path =
            std::env::join_paths([std::path::Path::new("relative/bin"), bin.as_path()]).unwrap();
        let running = PathBuf::from("/opt/desklink/desklink");
        // On PATH: that one, absolute (a relative PATH entry is ignored).
        assert_eq!(
            super::executable(Some(path), Some(running.clone())),
            Some(installed)
        );
        // Not on PATH: the running binary.
        assert_eq!(
            super::executable(Some("/nonexistent".into()), Some(running.clone())),
            Some(running)
        );
        // Neither, or only a relative path: nothing, never a bare name.
        assert_eq!(super::executable(None, None), None);
        // An AppImage starts its own file at login, not its mount's binary.
        assert_eq!(
            super::this_program(
                Some(PathBuf::from("/home/u/DeskLink.AppImage")),
                Some(PathBuf::from("/tmp/.mount_x/usr/bin/desklink")),
            ),
            Some(PathBuf::from("/home/u/DeskLink.AppImage"))
        );
        assert_eq!(
            super::this_program(None, Some(PathBuf::from("/opt/desklink/desklink"))),
            Some(PathBuf::from("/opt/desklink/desklink"))
        );
        assert_eq!(
            super::executable(None, Some(PathBuf::from("desklink"))),
            None
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
