//! What this computer can do, found out once at start-up and explained in
//! plain words: Settings -> Advanced -> System check lists it, and rows that
//! cannot work here say why instead of failing quietly.
//!
//! DeskLink runs on any Linux desktop, so nothing here assumes GNOME. Each
//! feature goes through a freedesktop standard (StatusNotifierItem,
//! org.freedesktop.Notifications, xdg-desktop-portal, logind, XDG autostart);
//! GNOME and KDE extras are bonuses. [`evaluate`] is a pure function of a
//! [`Probe`] (the facts), so tests fake any desktop; [`Probe::real`] reads the
//! facts from this system and is the only part that touches it.
//!
//! Layout: this file holds the types ([`Check`], [`Probe`], packages), the
//! well-known bus names, the report store and the API the app calls; `rules`
//! is the pure [`evaluate`], `probe` reads the facts. No cycles.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

#[cfg(target_os = "linux")]
use gtk::gio;
#[cfg(target_os = "linux")]
use gtk::glib::{self, prelude::*};

/// Ends a remote-control approval that is waiting for the desktop's dialog.
#[cfg(target_os = "linux")]
pub(crate) fn cancel_preauthorize() {
    linux::cancel_preauthorize();
}

/// Looks at this computer now (slow: buses and GStreamer's registry).
#[cfg(target_os = "linux")]
fn look() -> Vec<Check> {
    evaluate(&Probe::real())
}

#[cfg(not(target_os = "linux"))]
use crate::os::{checks::look, platform::adapters};
#[cfg(target_os = "linux")]
use linux::platform as adapters;

#[cfg(test)]
pub(crate) mod fake;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
mod probe;
#[cfg(target_os = "linux")]
mod rules;
mod services;
#[cfg(all(test, target_os = "linux"))]
mod services_tests;
#[cfg(all(test, target_os = "linux"))]
use probe::*;
#[cfg(all(test, target_os = "linux"))]
use rules::*;

// The crate-facing surface (everything else stays inside).
#[cfg(target_os = "linux")]
pub(crate) use rules::{evaluate, is_gnome_shell, is_wlroots, x11_session};
pub use services::*;

/// How well a feature works here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Ok,
    /// Works, with something missing that the detail names.
    Limited,
    /// Does not work here; the detail says why and what to install.
    Missing,
}

/// The package that provides something, by distribution family.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Packages {
    pub debian: &'static str,
    pub fedora: &'static str,
    pub arch: &'static str,
    pub opensuse: &'static str,
    /// Alpine's package names; empty where Alpine does not package it (no command is offered).
    pub alpine: &'static str,
}

impl Packages {
    const fn same(name: &'static str) -> Self {
        Self {
            debian: name,
            fedora: name,
            arch: name,
            opensuse: name,
            alpine: name,
        }
    }

    /// The same name everywhere but Alpine, which does not package it.
    const fn same_except_alpine(name: &'static str) -> Self {
        Self {
            alpine: "",
            ..Self::same(name)
        }
    }

    /// One line per family, for the dialog and the docs.
    pub fn lines(&self) -> String {
        let mut lines = format!(
            "Debian/Ubuntu: {}\nFedora: {}\nArch: {}\nopenSUSE: {}",
            self.debian, self.fedora, self.arch, self.opensuse
        );
        if !self.alpine.is_empty() {
            lines.push_str(&format!("\nAlpine: {}", self.alpine));
        }
        lines
    }
}

/// The distribution family, for the install command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Distro {
    Debian,
    Fedora,
    Arch,
    Suse,
    Alpine,
    Nix,
}

/// The family named by `/etc/os-release` text (`ID` first, then `ID_LIKE`).
pub fn distro_from_os_release(text: &str) -> Option<Distro> {
    let value = |key: &str| -> Vec<String> {
        text.lines()
            .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
            .map(|v| {
                v.trim_matches(|c| c == '"' || c == '\'')
                    .split_whitespace()
                    .map(str::to_ascii_lowercase)
                    .collect()
            })
            .unwrap_or_default()
    };
    value("ID")
        .into_iter()
        .chain(value("ID_LIKE"))
        .find_map(|id| {
            Some(match id.as_str() {
                "debian" | "ubuntu" | "linuxmint" | "pop" | "zorin" | "raspbian" | "neon"
                | "elementary" | "kali" => Distro::Debian,
                "fedora" | "rhel" | "centos" | "rocky" | "almalinux" | "nobara" => Distro::Fedora,
                "arch" | "manjaro" | "endeavouros" | "cachyos" | "garuda" | "arco" => Distro::Arch,
                "opensuse" | "opensuse-leap" | "opensuse-tumbleweed" | "suse" | "sles" => {
                    Distro::Suse
                }
                "alpine" | "postmarketos" => Distro::Alpine,
                "nixos" => Distro::Nix,
                _ => return None,
            })
        })
}

/// What lets the sound system take a phone's calls over Bluetooth (PipeWire's
/// BlueZ part and the session manager that turns it on).
pub const BLUETOOTH_CALLS: Packages = Packages {
    debian: "libspa-0.2-bluetooth wireplumber",
    fedora: "pipewire wireplumber",
    arch: "pipewire-audio wireplumber",
    opensuse: "pipewire-spa-plugins-0_2 wireplumber",
    alpine: "pipewire-spa-bluez wireplumber",
};

/// This computer's family, from `/etc/os-release` (or `/usr/lib/os-release`).
/// Read once: Home asks on the GTK thread every tick, and it does not change
/// while DeskLink runs.
pub fn distro() -> Option<Distro> {
    static DISTRO: std::sync::OnceLock<Option<Distro>> = std::sync::OnceLock::new();
    *DISTRO.get_or_init(|| {
        ["/etc/os-release", "/usr/lib/os-release"]
            .iter()
            .find_map(|path| std::fs::read_to_string(path).ok())
            .and_then(|text| distro_from_os_release(&text))
    })
}

impl Packages {
    /// What to type to install them on `distro`; `None` where there is no command to run (NixOS,
    /// a family not known): "Copy command" must never copy prose.
    pub fn command(&self, distro: Option<Distro>) -> Option<String> {
        match distro? {
            Distro::Debian => Some(format!("sudo apt install {}", self.debian)),
            Distro::Fedora => Some(format!("sudo dnf install {}", self.fedora)),
            Distro::Arch => Some(format!("sudo pacman -S {}", self.arch)),
            Distro::Suse => Some(format!("sudo zypper install {}", self.opensuse)),
            // Alpine's stock install has `doas` (setup-user), not sudo; an empty name is a package
            // Alpine does not have, and nothing is offered rather than a name that does not exist.
            Distro::Alpine => {
                (!self.alpine.is_empty()).then(|| format!("doas apk add {}", self.alpine))
            }
            Distro::Nix => None,
        }
    }

    /// Words for the person where there is no command: the NixOS hint, or every family's list.
    pub fn advice(&self, distro: Option<Distro>) -> String {
        match distro {
            // Nothing is installed imperatively on NixOS.
            Some(Distro::Nix) => "add the GStreamer plugins to your NixOS configuration \
                                  (the DeskLink flake wraps them in already)"
                .to_string(),
            _ => self.command(distro).unwrap_or_else(|| self.lines()),
        }
    }
}

/// One row of the system check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    /// What `reason` looks a row up by.
    pub id: &'static str,
    pub title: &'static str,
    pub level: Level,
    /// Plain words for the person.
    pub detail: String,
    pub install: Option<Packages>,
    /// The technical names behind it (components, services, variables), for
    /// the copied report, `desklink --check` and the log only; empty if none.
    pub tech: String,
}

impl Check {
    fn tech(mut self, tech: impl Into<String>) -> Self {
        self.tech = tech.into();
        self
    }
}

/// The start of the share row's words when the desktop's own screen sharing
/// (the portal) is used; onboarding tells that case apart by it.
pub const SHARE_THROUGH_DESKTOP: &str = "Through your desktop's own screen sharing.";

/// The facts [`evaluate`] judges. `Default` is an empty machine.
#[cfg(target_os = "linux")]
#[derive(Debug, Clone, Default)]
pub struct Probe {
    /// `XDG_CURRENT_DESKTOP`, colon-separated and possibly empty (a bare
    /// window manager sets none).
    pub desktop: String,
    /// `XDG_SESSION_TYPE`.
    pub session_type: Option<String>,
    pub wayland_display: bool,
    pub x11_display: bool,
    pub runtime_dir: bool,
    pub flatpak: bool,
    pub snap: bool,
    pub appimage: bool,
    pub session_bus: bool,
    pub system_bus: bool,
    /// Names owned or activatable on the session bus.
    pub session_names: BTreeSet<String>,
    /// Names owned or activatable on the system bus.
    pub system_names: BTreeSet<String>,
    /// A StatusNotifier host is registered with the watcher.
    pub tray_host: bool,
    /// Portal interfaces that answered (`ScreenCast`, `RemoteDesktop`, ...).
    pub portals: BTreeSet<String>,
    /// ScreenCast `AvailableSourceTypes` (bit 4 is a virtual monitor).
    pub screencast_sources: Option<u32>,
    /// InputCapture `SupportedCapabilities` (3 is keyboard and pointer).
    pub input_capture: Option<u32>,
    /// The portal frontend lacks the virtual source while the desktop's own
    /// backend has it (it started incompletely).
    pub screencast_stale: bool,
    /// The same for input capture.
    pub input_capture_stale: bool,
    /// GStreamer elements found, from the list [`WATCHED_ELEMENTS`].
    pub elements: BTreeSet<String>,
    pub pipewire_socket: bool,
    pub pulse_socket: bool,
    /// PulseAudio itself serves the sound (not PipeWire in its place).
    pub pulse_server: bool,
    /// Known terminal programs found on `PATH`.
    pub terminals: BTreeSet<String>,
    pub config_writable: bool,
    pub toolkit: String,
    /// Other programs listening for phones on DeskLink's IPv4 discovery port
    /// ([`discovery_sharers`]).
    pub discovery_sharers: Vec<String>,
    /// `wl-paste` is not on `PATH`. Only ever true on a real machine that was asked; an empty
    /// machine does not claim it, so the facts of a test stay unchanged.
    pub wl_clipboard_missing: bool,
    /// `wl-paste --watch` exits at once here (a compositor that dropped the protocol this
    /// wl-clipboard speaks, such as Plasma 6.6). Only asked on a Wayland session, as above.
    pub wl_watch_refused: bool,
    /// Enabled GNOME Shell extensions that deform a window while it moves (wobbly windows). The
    /// compositor's screen capture does not see a deformed window, so a shared screen loses it
    /// for the whole drag (GNOME Shell issue 7116). Empty on any machine that was not asked.
    pub capture_hiding_extensions: Vec<String>,
    /// The compositor offers a virtual pointer and keyboard (wlroots), so a
    /// portal without RemoteDesktop can still be controlled. Only asked on a
    /// Wayland session.
    pub wlr_input: bool,
    /// The compositor can capture the pointer itself (wlroots layer shell and
    /// pointer lock), for Glide without an InputCapture portal.
    pub wlr_glide: bool,
    /// sway or Hyprland can add a screen through their own command and
    /// DeskLink can type into it (`wlr_extend`).
    pub wlr_extend: bool,
    /// The X server has a spare output and room to grow (`x11_extend`).
    pub x11_extend: bool,
}

/// The report as plain text (the `--check` output and Copy Report), with the
/// install command for `distro`.
pub fn as_text(rows: &[Check], distro: Option<Distro>) -> String {
    let mut text = format!("DeskLink {}\n", crate::config::VERSION);
    for row in rows {
        let mark = match row.level {
            Level::Ok => "ok     ",
            Level::Limited => "limited",
            Level::Missing => "missing",
        };
        text.push_str(&format!("[{mark}] {}: {}\n", row.title, row.detail));
        if !row.tech.is_empty() {
            text.push_str(&format!("           ({})\n", row.tech));
        }
        if let Some(packages) = row.install.filter(|_| row.level != Level::Ok) {
            for line in packages.advice(distro).lines() {
                text.push_str(&format!("           {line}\n"));
            }
        }
    }
    text
}

/// `desklink --check`: probes without opening a window, prints the report and
/// returns the exit status (1 when the phone link itself cannot work).
pub fn run_check_cli() -> i32 {
    let rows = look();
    use std::io::Write;
    // A closed pipe (`desklink --check | head`) is not a crash.
    let _ = std::io::stdout().write_all(as_text(&rows, distro()).as_bytes());
    i32::from(
        rows.iter()
            .any(|row| row.id == "link" && row.level == Level::Missing),
    )
}

/// The check with `id`, if the system has been probed.
fn find(id: &str) -> Option<Check> {
    report()?.iter().find(|check| check.id == id).cloned()
}

/// Why `id` cannot work here, in plain words, or `None` when it works (or the
/// probe has not finished: nothing is hidden on a guess).
pub fn reason(id: &str) -> Option<String> {
    find(id)
        .filter(|check| check.level == Level::Missing)
        .map(|check| check.detail)
}

/// Whether `id` works here; `true` until the probe has said otherwise.
pub fn works(id: &str) -> bool {
    find(id).is_none_or(|check| check.level == Level::Ok)
}

/// Any note worth showing beside a feature that works with a limit.
pub fn note(id: &str) -> Option<String> {
    find(id)
        .filter(|check| check.level != Level::Ok)
        .map(|check| check.detail)
}

// ---- the real system --------------------------------------------------------

static REPORT: RwLock<Option<Arc<Vec<Check>>>> = RwLock::new(None);
/// Counts finished probes, so a dialog can tell its own refresh is done.
static GENERATION: AtomicU64 = AtomicU64::new(0);
static PROBING: AtomicBool = AtomicBool::new(false);

/// The latest probe; `None` until the first has finished.
pub fn report() -> Option<Arc<Vec<Check>>> {
    REPORT.read().ok()?.clone()
}

/// Whether the row is about a part of the desktop that started wrongly and only a restart of it mends.
pub(crate) fn is_stale(row: &Check) -> bool {
    #[cfg(target_os = "linux")]
    return crate::device_links::portal_health::is_stale_words(&row.detail);
    #[cfg(not(target_os = "linux"))]
    return {
        let _ = row;
        false
    };
}

/// How many probes have finished.
pub fn generation() -> u64 {
    GENERATION.load(Ordering::Acquire)
}

fn store(rows: Vec<Check>) {
    if let Ok(mut report) = REPORT.write() {
        *report = Some(Arc::new(rows));
    }
    GENERATION.fetch_add(1, Ordering::AcqRel);
}

/// Debug builds only (the screenshot harness): a machine missing what the
/// phone link needs, so the standing-problem banner shows.
#[cfg(all(debug_assertions, target_os = "linux"))]
pub fn fake_missing_link() {
    store(evaluate(&Probe {
        config_writable: true,
        ..Probe::default()
    }));
}

/// Replaces the report (tests fake a machine this way). Hold
/// [`TEST_REPORT`] while it is set, and call [`clear_report_for_tests`] after.
#[cfg(test)]
pub fn set_report_for_tests(rows: Vec<Check>) {
    store(rows);
}

#[cfg(test)]
pub fn clear_report_for_tests() {
    if let Ok(mut report) = REPORT.write() {
        *report = None;
    }
}

/// Serialises the tests that fake the report.
#[cfg(test)]
pub static TEST_REPORT: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Probes again on a background thread; one at a time (a second request while
/// one runs is answered by that one). The probe talks to D-Bus and GStreamer's
/// plugin registry, which can take seconds on a first run.
pub fn refresh() {
    spawn_probe(false, std::time::Duration::ZERO);
}

/// The first probe at start-up, and another about five seconds later: on
/// sessions without systemd, PipeWire, the tray host and the portal may
/// still be starting when DeskLink is.
pub fn start() {
    spawn_probe(true, std::time::Duration::ZERO);
    spawn_probe(false, std::time::Duration::from_secs(5));
}

fn spawn_probe(log: bool, after: std::time::Duration) {
    let _ = std::thread::Builder::new()
        .name("desklink-platform".into())
        .spawn(move || {
            std::thread::sleep(after);
            if PROBING.swap(true, Ordering::AcqRel) {
                return;
            }
            let rows = look();
            if log {
                for row in rows.iter().filter(|row| row.level == Level::Missing) {
                    eprintln!("[DeskLink] {}: {} {}", row.title, row.detail, row.tech);
                }
            }
            let stale = rows.iter().any(is_stale);
            store(rows);
            PROBING.store(false, Ordering::Release);
            crate::device_links::daemon::state::wake_ui();
            // A stale portal is looked at again until it is fixed.
            if stale {
                spawn_probe(false, std::time::Duration::from_secs(30));
            }
        });
}

/// The row ids whose loss is shown as a banner that stays until the person
/// dismisses it (everything else is a Settings note): nothing connects, or
/// nothing can be saved.
const STICKY: [&str; 3] = ["link", "storage", "discovery"];

/// The standing problem to keep in front of the person, if any: its row id
/// its plain words, and the install command for this distribution apart (the
/// banner's "Copy command"), never in the words.
pub fn sticky_notice() -> Option<(&'static str, String, Option<String>)> {
    sticky_from(&report()?, distro())
}

fn sticky_from(
    rows: &[Check],
    distro: Option<Distro>,
) -> Option<(&'static str, String, Option<String>)> {
    STICKY.iter().find_map(|id| {
        let row = rows
            .iter()
            // Another program taking the phone's messages is only a limit,
            // but one the person would never find: it is shown too.
            .find(|row| {
                row.id == *id
                    && (row.level == Level::Missing
                        || (row.id == "discovery" && row.level == Level::Limited))
            })?;
        let command = row.install.and_then(|packages| packages.command(distro));
        Some((*id, row.detail.clone(), command))
    })
}

/// "A", "A and B", "A, B and C".
fn and_list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

#[cfg(target_os = "linux")]
const NOTIFICATIONS: &str = "org.freedesktop.Notifications";

#[cfg(target_os = "linux")]
const WATCHER: &str = "org.kde.StatusNotifierWatcher";

#[cfg(target_os = "linux")]
const PORTAL: &str = "org.freedesktop.portal.Desktop";

#[cfg(target_os = "linux")]
pub(super) const LOGIND: &str = "org.freedesktop.login1";

/// DeskLink's UDP discovery port, also KDE Connect's and GSConnect's.
const DISCOVERY_PORT: u16 = crate::device_links::daemon::network::UDP_PORT;

#[cfg(all(test, target_os = "linux"))]
mod tests;
