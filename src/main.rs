/* main.rs
 *
 * Copyright 2026 manas
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU General Public License as published by
 * the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 *
 * This program is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 * GNU General Public License for more details.
 *
 * You should have received a copy of the GNU General Public License
 * along with this program.  If not, see <https://www.gnu.org/licenses/>.
 *
 * SPDX-License-Identifier: GPL-3.0-or-later
 */

/// Diagnostics: always in debug builds, and in release builds only with
/// `DESKLINK_DEBUG=1`. Errors a user should see stay `eprintln!`.
macro_rules! debug_log {
    ($($arg:tt)*) => {
        if $crate::debug_logging() {
            eprintln!($($arg)*);
        }
    };
}

pub(crate) fn debug_logging() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        cfg!(debug_assertions) || std::env::var("DESKLINK_DEBUG").as_deref() == Ok("1")
    })
}

/// Startup timing, for `DESKLINK_DEBUG=1`: each stage with the milliseconds
/// since the process started (read from the kernel, so it includes the
/// dynamic linking and everything before `main`).
pub(crate) fn startup(stage: &str) {
    if !debug_logging() {
        return;
    }
    // The process start is when the shell that ran it was forked, so the
    // figure to read is the one since `main`.
    static MAIN: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    let now = since_process_start_ms();
    let main = *MAIN.get_or_init(|| now);
    eprintln!(
        "[Startup] {:>5.0} ms since main ({:>6.0} ms since the process was forked)  {stage}",
        now - main,
        now
    );
}

fn since_process_start_ms() -> f64 {
    let ticks = unsafe { libc::sysconf(libc::_SC_CLK_TCK) } as f64;
    let started = std::fs::read_to_string("/proc/self/stat")
        .ok()
        // The command name may hold spaces and brackets: count from its end.
        .and_then(|stat| {
            let after = stat.rsplit_once(')')?.1.to_string();
            after.split_whitespace().nth(19)?.parse::<f64>().ok()
        });
    let up = std::fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|up| up.split_whitespace().next()?.parse::<f64>().ok());
    match (started, up) {
        (Some(started), Some(up)) if ticks > 0.0 => ((up - started / ticks) * 1000.0).max(0.0),
        _ => 0.0,
    }
}

mod about;
mod application;
mod autostart;
mod bidi;
mod bluetooth_calls;
mod bucket_progress;
mod config;
mod crash;
// The core crate (`core/`): protocol, pairing, permissions, notes and folder models.
pub(crate) use desklink_core as core;
mod dbus_names;
mod desk_menu;
mod desktop_env;
mod device_links;
mod dnd_desktop;
mod image_limits;
mod kde;
mod notice_text;
mod pdf;
mod peer_words;
mod phone_mpris;
mod platform;
mod present;
mod protocol;
#[cfg(test)]
mod readiness_guards;
mod reasons;
mod remote_control;
mod search_provider;
mod send_to;
#[cfg(test)]
mod shared_fixtures;
mod shell_dbus;
mod signals;
mod sys;
mod wifi;
#[cfg(test)]
pub(crate) use desklink_core::source_scan;
mod terminal_previews;
mod terminal_spans;
#[cfg(test)]
mod test_display;
#[cfg(test)]
mod test_env;
#[cfg(test)]
mod test_privileges;
mod theme_hint;
mod thumbnails;
mod ticker;
mod tray;
mod update;
mod viewer;
mod window;

use self::application::DesklinkApplication;
use self::window::DesklinkWindow;
pub(crate) use crash::guard;

use config::{GETTEXT_PACKAGE, LOCALEDIR};
use gettextrs::{bind_textdomain_codeset, bindtextdomain, textdomain};
use gtk::prelude::*;
use gtk::{gio, glib};

fn main() -> glib::ExitCode {
    // `desklink --attach-terminal <id>`: the client a desk terminal window
    // runs to show a shared session. No GTK, no second app instance.
    // Lossy: a file name that is not valid text must reach `--send-files` to
    // be refused out loud, not abort the program.
    let args: Vec<String> = std::env::args_os()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    // `desklink --terminal-host [--foreground]`: the detached process that
    // owns the terminal sessions (survives DeskLink quitting).
    if args.get(1).is_some_and(|arg| arg == "--terminal-host") {
        let status =
            device_links::pty::hostd::run(args.get(2).is_some_and(|a| a == "--foreground"));
        return glib::ExitCode::from(status.clamp(0, 255));
    }
    if let Some((id, embedded)) = device_links::pty::desk::attach_args(&args) {
        let status = device_links::pty::desk::run_client(id, embedded);
        return glib::ExitCode::from(status.clamp(0, 255));
    }
    // `desklink --check`: what works on this computer, without a window.
    if args.len() == 2 && args[1] == "--check" {
        return glib::ExitCode::from(platform::run_check_cli());
    }
    // `desklink --status-json`: each phone's state and battery as JSON, for a panel widget or bar.
    if args.len() == 2 && args[1] == "--status-json" {
        return shell_dbus::glance::run_cli();
    }
    // `desklink --send-files [--to <phone>] <files…>`: Files' "Send to"
    // scripts and Open With entry. Hands the files to the running app.
    if args.get(1).is_some_and(|arg| arg == "--send-files") {
        return send_to::run_cli(&args[2..]);
    }
    // `desklink --remove-integration`: removes every file-manager entry
    // DeskLink wrote under the user's directories (for a package's hook).
    if args.len() == 2 && args[1] == "--remove-integration" {
        return send_to::run_remove_cli();
    }
    // `desklink --bucket [--to <phone>] <files…>`: into the Bucket (F8b).
    if args.get(1).is_some_and(|arg| arg == "--bucket") {
        return send_to::run_bucket_cli(&args[2..]);
    }
    // `desklink --insert <photo|photo-file|scan|text|qr>` (`text` only for a phone that can read it) and `desklink --sound
    // <verb>`: what the Insert and Sound buttons do, for a script or a
    // terminal. Handed to the running app like `--send-files`.
    if args.get(1).is_some_and(|arg| arg == "--insert") {
        return send_to::run_insert_cli(&args[2..]);
    }
    if args.get(1).is_some_and(|arg| arg == "--sound") {
        return send_to::run_sound_cli(&args[2..]);
    }
    // `desklink --dial <number>`, or a `tel:` link from a launcher that does
    // not use D-Bus activation: the running DeskLink asks, then the phone
    // calls. Handled here, so a second instance never starts.
    if args.len() == 3 && args[1] == "--dial" {
        return send_to::run_dial_cli(&args[2]);
    }
    if args.len() == 2
        && args[1]
            .get(..4)
            .is_some_and(|scheme| scheme.eq_ignore_ascii_case("tel:"))
    {
        return send_to::run_dial_cli(&args[1]);
    }

    // `desklink --version`, and `--help` (GApplication's) below: answered
    // without a display, from a console or over SSH.
    if args.len() == 2 && args[1] == "--version" {
        println!("DeskLink {}", config::VERSION);
        return glib::ExitCode::SUCCESS;
    }

    startup("main");
    crash::install_crash_reporter();

    // No display to draw on: say so, rather than GTK's one warning line. Not
    // when DeskLink already runs (a launch then only forwards to it), and
    // never before the plain command-line modes above have had their turn.
    if let Some(problem) = no_display(
        env_set("DISPLAY"),
        env_set("WAYLAND_DISPLAY"),
        std::env::var_os("XDG_RUNTIME_DIR")
            .is_some_and(|dir| std::path::Path::new(&dir).join("wayland-0").exists()),
    )
    .filter(|_| !asks_for_help(&args) && !instance_running())
    {
        eprintln!("DeskLink: {problem}");
        return glib::ExitCode::FAILURE;
    }

    // Set up gettext translations. A missing translation is not a reason not
    // to start: the text stays in English.
    if let Err(error) = bindtextdomain(GETTEXT_PACKAGE, LOCALEDIR)
        .and_then(|_| bind_textdomain_codeset(GETTEXT_PACKAGE, "UTF-8"))
        .and_then(|_| textdomain(GETTEXT_PACKAGE))
    {
        eprintln!("[DeskLink] Translations are off: {error}");
    }

    // The name notification servers (Plasma, Xfce, MATE, Cinnamon, dunst)
    // print over every notification and screen readers announce; without it
    // GLib falls back to the program name, "desklink".
    glib::set_application_name("DeskLink");

    // Load resources
    let resources = load_resources().expect("Could not load resources");
    gio::resources_register(&resources);
    startup("resources loaded");

    // Create a new GtkApplication. The application manages our main loop,
    // application windows, integration with the window manager/compositor, and
    // desktop features such as file opening and single-instance applications.
    // HANDLES_OPEN: `tel:` links arrive as `open` (see `application/`).
    let app = DesklinkApplication::new("derx06.desklink.com", &gio::ApplicationFlags::HANDLES_OPEN);

    // Run the application. This function will block until the application
    // exits. Upon return, we have our exit code to return to the shell. (This
    // is the code you see when you do `echo $?` after running a command in a
    // terminal.
    startup("application created; running");
    app.run()
}

/// `-h`, `--help`, `--help-all`, `--help-gapplication`: GApplication prints
/// its help and exits before any window, so no display is needed.
fn asks_for_help(args: &[String]) -> bool {
    args.iter()
        .skip(1)
        .any(|arg| arg == "-h" || arg.starts_with("--help"))
}

fn env_set(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|value| !value.is_empty())
}

/// Whether another DeskLink owns the application name on the session bus.
/// Asked only when a bus is already reachable, so it starts nothing.
fn instance_running() -> bool {
    let runtime_bus = std::env::var_os("XDG_RUNTIME_DIR")
        .is_some_and(|dir| std::path::Path::new(&dir).join("bus").exists());
    if !env_set("DBUS_SESSION_BUS_ADDRESS") && !runtime_bus {
        return false;
    }
    gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)
        .ok()
        .and_then(|bus| {
            bus.call_sync(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
                "NameHasOwner",
                Some(&("derx06.desklink.com",).to_variant()),
                None,
                gio::DBusCallFlags::NONE,
                500,
                gio::Cancellable::NONE,
            )
            .ok()
        })
        .and_then(|reply| reply.child_value(0).get::<bool>())
        .unwrap_or(false)
}

/// Why DeskLink cannot start without a display (`None` when it can try):
/// neither `DISPLAY` nor `WAYLAND_DISPLAY` is set and there is no default
/// Wayland socket (`wayland-0`, which libwayland uses when the variable is
/// unset).
fn no_display(x11: bool, wayland: bool, default_wayland_socket: bool) -> Option<&'static str> {
    (!x11 && !wayland && !default_wayland_socket).then_some(
        "there is no graphical session to show a window in (DISPLAY and WAYLAND_DISPLAY \
         are not set). Start it from your desktop, or under a virtual display \
         (xvfb-run desklink).",
    )
}

fn load_resources() -> Result<gio::Resource, glib::Error> {
    let bytes = glib::Bytes::from_static(include_bytes!(concat!(
        env!("OUT_DIR"),
        "/desklink.gresource"
    )));
    gio::Resource::from_data(&bytes)
}

#[cfg(test)]
mod display_tests {
    #[test]
    fn a_missing_display_is_explained_and_any_display_is_tried() {
        assert!(
            super::no_display(false, false, false).is_some_and(|words| words.contains("xvfb-run"))
        );
        assert!(super::no_display(true, false, false).is_none());
        assert!(super::no_display(false, true, false).is_none());
        assert!(super::no_display(false, false, true).is_none());
        let args = |list: &[&str]| list.iter().map(|arg| arg.to_string()).collect::<Vec<_>>();
        assert!(super::asks_for_help(&args(&["desklink", "--help"])));
        assert!(super::asks_for_help(&args(&["desklink", "--help-all"])));
        assert!(super::asks_for_help(&args(&["desklink", "-h"])));
        assert!(!super::asks_for_help(&args(&["desklink"])));
        assert!(
            !super::asks_for_help(&args(&["--help"])),
            "the program's own name"
        );
    }
}
