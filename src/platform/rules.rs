//! The system check's rules: what each feature needs, by desktop family, and
//! [`evaluate`], a pure function of a [`Probe`] (the facts) to the rows.
//! Tests fake any desktop through it.
//!
//! Sibling edges: none (the parent's types and bus names).

use super::*;

// ---- the desktop families --------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Family {
    Gnome,
    Kde,
    Cosmic,
    /// sway, Hyprland, river, labwc, Wayfire, niri: wlroots-style compositors.
    Wlroots,
    /// Xfce, MATE, Cinnamon, Budgie, LXQt, Pantheon, Unity: GTK/Qt desktops
    /// with their own session manager.
    Classic,
    /// i3, openbox, bspwm, dwm and the like: nothing sets a desktop name and
    /// nothing runs XDG autostart.
    BareWm,
}

/// What starts DeskLink at login on a desktop with no switch for it: the line,
/// and the file it goes in. A startup script gets `&`: `exec` would end it there.
fn startup_line(current_desktop: &str) -> (&'static str, &'static str) {
    let desktop = current_desktop.to_ascii_lowercase();
    let is = |name: &str| desktop.split(':').any(|part| part.trim() == name);
    if is("hyprland") {
        (
            "exec-once = desklink --gapplication-service",
            "Hyprland config",
        )
    } else if is("niri") {
        (
            "spawn-at-startup \"desklink\" \"--gapplication-service\"",
            "niri config",
        )
    } else if is("sway") || is("miracle") || is("i3") {
        (
            "exec desklink --gapplication-service",
            "window manager's config",
        )
    } else if is("wayfire") {
        (
            "desklink = desklink --gapplication-service",
            "Wayfire config, under [autostart]",
        )
    } else {
        ("desklink --gapplication-service &", "startup script")
    }
}

/// The desktop family from `XDG_CURRENT_DESKTOP` (colon-separated, any case:
/// `ubuntu:GNOME`, `X-Cinnamon`, `KDE`, `sway`, `COSMIC`, empty under i3).
pub(super) fn family(current_desktop: &str) -> Family {
    let names: Vec<String> = current_desktop
        .split(':')
        .map(|name| name.trim().to_ascii_lowercase())
        .filter(|name| !name.is_empty())
        .collect();
    let has = |wanted: &[&str]| names.iter().any(|name| wanted.contains(&name.as_str()));
    // Budgie and GNOME Flashback list `GNOME` too (`Budgie:GNOME`) but have
    // their own panel, tray and lock screen, and no GNOME Shell.
    if has(&["budgie", "gnome-flashback"]) {
        Family::Classic
    } else if has(&["gnome", "gnome-classic"]) {
        Family::Gnome
    } else if has(&["kde"]) {
        Family::Kde
    } else if has(&["cosmic"]) {
        Family::Cosmic
    } else if has(&[
        "sway", "hyprland", "river", "labwc", "wayfire", "niri", "wlroots", "miracle",
    ]) {
        Family::Wlroots
    } else if has(&[
        "xfce",
        "mate",
        "x-cinnamon",
        "cinnamon",
        "budgie",
        "lxqt",
        "lxde",
        "pantheon",
        "unity",
        "deepin",
        "ukui",
        "enlightenment",
    ]) {
        Family::Classic
    } else {
        Family::BareWm
    }
}

/// Whether GNOME Shell is the desktop: its extensions, search providers and
/// top bar exist nowhere else (not on Budgie or GNOME Flashback, which also
/// list `GNOME`).
pub fn is_gnome_shell(current_desktop: &str) -> bool {
    family(current_desktop) == Family::Gnome
}

/// sway, Hyprland, labwc, niri, river, Wayfire: a compositor, not a desktop.
pub fn is_wlroots(current_desktop: &str) -> bool {
    family(current_desktop) == Family::Wlroots
}

/// Whether this is an X11 session, the one rule for the probe and for the
/// share itself (`x11_desktop::wanted`). `XDG_SESSION_TYPE` decides when it
/// says x11 or wayland; where it is unset or `tty` (startx from a console
/// login, a bare window manager) a `DISPLAY` without a `WAYLAND_DISPLAY` is
/// X11.
pub fn x11_session(session_type: Option<&str>, wayland_display: bool, x11_display: bool) -> bool {
    match session_type.map(str::to_ascii_lowercase).as_deref() {
        Some("x11") => true,
        Some("wayland") => false,
        _ => x11_display && !wayland_display,
    }
}

/// A short name for the desktop for the first row.
pub(super) fn desktop_name(current_desktop: &str) -> String {
    let name = current_desktop
        .split(':')
        // `LXQt:labwc:wlroots`: the last one is a kind, not a name.
        .rfind(|part| !matches!(part.trim(), "" | "wlroots"))
        .unwrap_or("");
    if name.is_empty() {
        "an unnamed desktop or window manager".to_string()
    } else {
        name.trim().to_string()
    }
}

/// The portal backend this desktop family needs, by package name.
fn portal_backend(family: Family) -> &'static str {
    match family {
        Family::Gnome => "xdg-desktop-portal-gnome",
        Family::Kde => "xdg-desktop-portal-kde",
        Family::Cosmic => "xdg-desktop-portal-cosmic",
        Family::Wlroots => "xdg-desktop-portal-wlr (or xdg-desktop-portal-hyprland on Hyprland)",
        Family::Classic | Family::BareWm => "xdg-desktop-portal-gtk",
    }
}

/// The same package on every family of distribution, so the System check can print the
/// one command (Hyprland's own backend is named in the sentence above it).
fn portal_packages(family: Family) -> Packages {
    match family {
        Family::Gnome => Packages::same("xdg-desktop-portal-gnome"),
        Family::Kde => Packages::same("xdg-desktop-portal-kde"),
        // Alpine has no COSMIC portal.
        Family::Cosmic => Packages::same_except_alpine("xdg-desktop-portal-cosmic"),
        Family::Wlroots => Packages::same("xdg-desktop-portal-wlr"),
        Family::Classic | Family::BareWm => Packages::same("xdg-desktop-portal-gtk"),
    }
}

// ---- the judgement ----------------------------------------------------------

fn check(
    id: &'static str,
    title: &'static str,
    level: Level,
    detail: impl Into<String>,
    install: Option<Packages>,
) -> Check {
    Check {
        id,
        title,
        level,
        detail: detail.into(),
        install,
        tech: String::new(),
    }
}

pub(super) const GST_BAD: Packages = Packages {
    debian: "gstreamer1.0-plugins-bad gstreamer1.0-nice",
    fedora: "gstreamer1-plugins-bad-free libnice-gstreamer1",
    arch: "gst-plugins-bad libnice",
    opensuse: "gstreamer-plugins-bad gstreamer-libnice",
    alpine: "gst-plugins-bad libnice-gstreamer",
};
const GST_BASE: Packages = Packages {
    debian: "gstreamer1.0-plugins-base",
    fedora: "gstreamer1-plugins-base",
    arch: "gst-plugins-base",
    opensuse: "gstreamer-plugins-base",
    alpine: "gst-plugins-base",
};
const GST_GOOD: Packages = Packages {
    debian: "gstreamer1.0-plugins-good gstreamer1.0-x",
    fedora: "gstreamer1-plugins-good",
    arch: "gst-plugins-good",
    opensuse: "gstreamer-plugins-good",
    alpine: "gst-plugins-good",
};
const GST_VIDEO: Packages = Packages {
    debian: "gstreamer1.0-plugins-good gstreamer1.0-libav",
    fedora: "gstreamer1-plugins-good gstreamer1-plugin-libav",
    arch: "gst-plugins-good gst-libav",
    opensuse: "gstreamer-plugins-good gstreamer-plugins-libav",
    alpine: "gst-plugins-good gst-libav",
};
const GST_PULSE: Packages = Packages {
    debian: "gstreamer1.0-pulseaudio",
    fedora: "gstreamer1-plugins-good",
    arch: "gst-plugins-good",
    opensuse: "gstreamer-plugins-good",
    alpine: "gst-plugins-good",
};
const GST_PIPEWIRE: Packages = Packages {
    debian: "gstreamer1.0-pipewire",
    fedora: "pipewire-gstreamer",
    arch: "gst-plugin-pipewire",
    opensuse: "gstreamer-plugin-pipewire",
    alpine: "gst-plugin-pipewire",
};
const PIPEWIRE: Packages = Packages {
    debian: "pipewire pipewire-pulse wireplumber",
    fedora: "pipewire pipewire-pulseaudio wireplumber",
    arch: "pipewire pipewire-pulse wireplumber",
    opensuse: "pipewire pipewire-pulseaudio wireplumber",
    alpine: "pipewire pipewire-pulse wireplumber",
};
// GNOME's extension: Alpine does not package it.
const APPINDICATOR: Packages = Packages::same_except_alpine("gnome-shell-extension-appindicator");
const NOTIFIER: Packages = Packages::same("dunst");

/// Judges `probe`: one row per feature that depends on the system, in the
/// order they are listed.
pub fn evaluate(probe: &Probe) -> Vec<Check> {
    let family = family(&probe.desktop);
    let has = |name: &str| probe.elements.contains(name);
    let any = |names: &[&str]| names.iter().any(|name| has(name));
    let wayland = probe.wayland_display
        && probe
            .session_type
            .as_deref()
            .is_none_or(|kind| !kind.eq_ignore_ascii_case("x11"));
    let portal = probe.session_names.contains(PORTAL);
    let has_portal = |name: &str| portal && probe.portals.contains(name);
    let mut rows = Vec::new();

    // The session.
    let session = if wayland {
        "Wayland"
    } else if probe.x11_display {
        "X11"
    } else {
        "no display"
    };
    let packaging = if probe.flatpak {
        ", as a Flatpak"
    } else if probe.snap {
        ", as a Snap"
    } else if probe.appimage {
        ", as an AppImage"
    } else {
        ""
    };
    rows.push(
        check(
            "session",
            "Desktop session",
            if wayland || probe.x11_display {
                Level::Ok
            } else {
                Level::Missing
            },
            format!("{} on {session}{packaging}.", desktop_name(&probe.desktop)),
            None,
        )
        .tech(probe.toolkit.clone()),
    );

    // The bus.
    rows.push(if probe.session_bus {
        check("bus", "Desktop session services", Level::Ok, "Found.", None)
    } else {
        check(
            "bus",
            "Desktop session services",
            Level::Missing,
            "DeskLink was started outside your desktop session, so the tray, notifications, \
             screen sharing and locking cannot work. Start it from your desktop's app menu.",
            None,
        )
        .tech("No D-Bus session bus; outside a session, run `dbus-run-session desklink`.")
    });

    // The link itself.
    let missing: Vec<&str> = crate::device_links::webrtc::REQUIRED_ELEMENTS
        .iter()
        .copied()
        .filter(|name| !has(name))
        .collect();
    rows.push(if missing.is_empty() {
        check(
            "link",
            "Device link",
            Level::Ok,
            "Everything DeskLink needs to talk to devices is installed.",
            None,
        )
    } else {
        check(
            "link",
            "Device link",
            Level::Missing,
            "Devices cannot connect: parts DeskLink needs to talk to them are not installed.",
            Some(GST_BAD),
        )
        .tech(format!(
            "GStreamer WebRTC elements missing: {}.",
            missing.join(", ")
        ))
    });

    // Finding the phone: another IPv4 listener on the discovery port takes
    // unicast beacons (the kernel gives each to one socket only).
    rows.push(if probe.discovery_sharers.is_empty() {
        check(
            "discovery",
            "Finding your device",
            Level::Ok,
            "Only DeskLink listens for devices on this computer.",
            None,
        )
    } else {
        let names = and_list(&probe.discovery_sharers);
        // "Another program" is a placeholder for one we cannot see: "Turn Another
        // program off" reads as a product name.
        let off = names.replace("Another program", "the other program");
        let (listen, it) = if probe.discovery_sharers.len() == 1 {
            ("listens", "it")
        } else {
            ("listen", "them")
        };
        check(
            "discovery",
            "Finding your device",
            Level::Limited,
            format!(
                "{names} also {listen} for devices here and can take the messages meant for DeskLink, \
                 so reconnecting can take minutes. Turn {off} off (quit {it} and stop {it} starting \
                 at login, or uninstall {it}), then restart DeskLink."
            ),
            None,
        )
        .tech(format!(
            "Another IPv4 UDP socket is bound to port {DISCOVERY_PORT} (SO_REUSEADDR): each \
             unicast beacon reaches only one of them."
        ))
    });

    // The tray.
    rows.push(if probe.tray_host {
        check(
            "tray",
            "System tray",
            Level::Ok,
            "DeskLink keeps running in the tray when its window is closed.",
            None,
        )
    } else {
        let (detail, install) = match family {
            Family::Gnome => (
                "GNOME shows no tray icon without the AppIndicator extension. DeskLink keeps running \
                 when its window is closed; open it from Activities.",
                Some(APPINDICATOR),
            ),
            _ => (
                "DeskLink keeps running when its window is closed; open it again from the \
                 launcher or by running `desklink` again.",
                None,
            ),
        };
        // The desktop's own step to get a tray (`desktop_env`).
        let detail = match family {
            Family::Gnome => detail.to_string(),
            _ => format!(
                "{} {detail}",
                crate::desktop_env::detect(&probe.desktop).tray_setup()
            ),
        };
        check("tray", "System tray", Level::Limited, detail, install)
            .tech("No StatusNotifierItem host registered with org.kde.StatusNotifierWatcher.")
    });

    // Notifications.
    rows.push(
        if probe.session_names.contains(NOTIFICATIONS) || has_portal("Notification") {
            check(
                "notifications",
                "Notifications",
                Level::Ok,
                "A notification service is running.",
                None,
            )
        } else {
            check(
                "notifications",
                "Notifications",
                Level::Limited,
                "Nothing on this desktop shows notifications, so your device's cannot appear here. \
                 Install a notification app (dunst, mako, swaync, or your desktop's own).",
                Some(NOTIFIER),
            )
            .tech("No org.freedesktop.Notifications server and no Notification portal.")
        },
    );

    // The clipboard is read through X11 (XWayland on Wayland): Wayland lets
    // only the focused window read it, and DeskLink is usually in the
    // background (`daemon/clipboard.rs`).
    // A wobbly-windows extension: the compositor hands screen capture nothing for a window while it
    // is dragged, so the shared picture loses it until it is let go (found on GNOME 51).
    if !probe.capture_hiding_extensions.is_empty() {
        rows.push(
            check(
                "capture-effects",
                "Wobbly windows",
                Level::Limited,
                "A window you drag disappears from a shared screen until you let go. Turn the \
                 wobbly-windows extension off while sharing (Extensions app).",
                None,
            )
            .tech(format!(
                "Enabled: {}. GNOME screen capture does not see a window the extension deforms.",
                probe.capture_hiding_extensions.join(", ")
            )),
        );
    }
    // Outside GNOME, `wl-paste` reads the copies and their password hints through the compositor's
    // data-control protocol, so Xwayland is not needed.
    let wayland_reader = wayland && !probe.wl_clipboard_missing && !matches!(family, Family::Gnome);
    rows.push(if probe.x11_display || !wayland || wayland_reader {
        // Wayland apps' copies (Plasma, sway, Hyprland, COSMIC) are read with `wl-paste`; GNOME's
        // Xwayland bridge needs nothing more.
        if wayland && probe.wl_clipboard_missing && !matches!(family, Family::Gnome) {
            check(
                "clipboard",
                "Shared clipboard",
                Level::Limited,
                "Copies made in Wayland apps do not reach the device until wl-clipboard is \
                 installed; the device's copies still arrive.",
                Some(Packages::same("wl-clipboard")),
            )
            .tech("No wl-paste on PATH: only the X11 selection (Xwayland apps) is read here.")
        } else if wayland && probe.wl_watch_refused && probe.flatpak && !matches!(family, Family::Gnome) {
            // The Flatpak bundles wl-clipboard; sway and others keep data-control from sandboxed apps.
            check(
                "clipboard",
                "Shared clipboard",
                Level::Limited,
                "Copies made in Wayland apps may not reach the device: this desktop keeps the \
                 clipboard from sandboxed apps like the Flatpak. Install DeskLink's native package \
                 for it; the device's copies still arrive.",
                None,
            )
            .tech("Flatpak: `wl-paste --watch` exits at once (no data-control offered to the sandbox).")
        } else if wayland && probe.wl_watch_refused && !matches!(family, Family::Gnome) {
            check(
                "clipboard",
                "Shared clipboard",
                Level::Limited,
                "Copies made in Wayland apps may not reach the device: the installed wl-clipboard \
                 cannot watch the clipboard on this desktop. A newer wl-clipboard can; the \
                 device's copies still arrive.",
                None,
            )
            .tech("`wl-paste --watch` exits at once: the compositor offers no protocol it speaks.")
        } else {
            check(
                "clipboard",
                "Shared clipboard",
                Level::Ok,
                "What you copy here can reach the device.",
                None,
            )
        }
    } else {
        check(
            "clipboard",
            "Shared clipboard",
            Level::Limited,
            if matches!(family, Family::Gnome) {
                "This session runs without X11 support (Xwayland), so what you copy here does not \
                 reach the phone; the phone's copies still arrive. Turn Xwayland on in your \
                 compositor's settings and log in again."
            } else {
                "This session runs without X11 support (Xwayland) and has no wl-clipboard, so \
                 what you copy here does not reach the phone; the phone's copies still arrive. \
                 Install wl-clipboard (or turn Xwayland on; on niri, run xwayland-satellite)."
            },
            (!matches!(family, Family::Gnome)).then(|| Packages::same("wl-clipboard")),
        )
        .tech("No DISPLAY: the clipboard watch and password-manager hints need X11 or Xwayland.")
    });

    // Sharing and controlling this computer.
    // Desktop to phone video is VP8 (an H.264 encoder is only an experiment).
    let encoder = has("vp8enc");
    let portal_complete = has_portal("ScreenCast") && has_portal("RemoteDesktop");
    // KWin on X11 cannot cast to a portal (its backend answers and then refuses the session), so
    // Plasma on X11 shares through the X11 path whatever the portal says.
    let x11_direct = !wayland
        && x11_session(
            probe.session_type.as_deref(),
            probe.wayland_display,
            probe.x11_display,
        )
        && (matches!(family, Family::Kde) || !portal_complete);
    rows.push(if !probe.session_bus && !x11_direct {
        check(
            "share",
            "Share this screen and let the device control it",
            Level::Missing,
            "Needs DeskLink to run inside your desktop session (see above).",
            None,
        )
    } else if x11_direct {
        // Without a portal DeskLink captures and types through X11 itself.
        if has("ximagesrc") && encoder {
            check(
                "share",
                "Share this screen and let the device control it",
                Level::Ok,
                "DeskLink shares this screen itself, as this desktop has no screen sharing \
                 of its own. You approve each phone at this computer.",
                None,
            )
            .tech("X11 directly: ximagesrc and XTest (no ScreenCast/RemoteDesktop portal).")
        } else if probe.flatpak {
            check(
                "share",
                "Share this screen and let the device control it",
                Level::Missing,
                "This desktop has no screen sharing of its own, and this copy of the DeskLink \
                 Flatpak is too old to share the screen without it. Update it with \
                 \"flatpak update derx06.desklink.com\".",
                None,
            )
            .tech("No ScreenCast portal on X11, and this Flatpak build lacks ximagesrc.")
        } else {
            check(
                "share",
                "Share this screen and let the device control it",
                Level::Missing,
                "Parts DeskLink needs to share this screen are not installed.",
                Some(GST_GOOD),
            )
            .tech("Needs GStreamer ximagesrc and vp8enc (gst-plugins-good).")
        }
    } else if !has_portal("ScreenCast") {
        // Only Wayland gets here. Xfce, LXQt, MATE and the like run on wlroots compositors
        // there (labwc, wayfire), and the GTK portal they use on X11 has no ScreenCast.
        let family = match family {
            Family::Classic | Family::BareWm => Family::Wlroots,
            other => other,
        };
        check(
            "share",
            "Share this screen and let the device control it",
            Level::Missing,
            format!(
                "This desktop's screen sharing service is not installed or not running. \
                 Install {}, then log out and back in.",
                portal_backend(family)
            ),
            Some(portal_packages(family)),
        )
        .tech("No xdg-desktop-portal ScreenCast interface answered.")
    } else if !any(&["pipewiresrc"]) {
        check(
            "share",
            "Share this screen and let the device control it",
            Level::Missing,
            "A part DeskLink needs to share this screen is not installed.",
            Some(GST_PIPEWIRE),
        )
        .tech("Needs GStreamer pipewiresrc (the PipeWire plugin).")
    } else if !encoder {
        check(
            "share",
            "Share this screen and let the device control it",
            Level::Missing,
            "The video part DeskLink sends this screen with is not installed.",
            Some(GST_GOOD),
        )
        .tech("Needs GStreamer vp8enc (gst-plugins-good).")
    } else if !has_portal("RemoteDesktop") && probe.wlr_input {
        // wlroots: the portal shows the screen, the compositor's virtual
        // pointer and keyboard control it, after approval at this desk.
        check(
            "share",
            "Share this screen and let the device control it",
            Level::Ok,
            "Your desktop's own screen sharing shows this screen, and DeskLink controls it \
             itself. You approve each phone at this computer (device page → Remote Control → \
             Approve…).",
            None,
        )
        .tech("ScreenCast portal for the picture; zwlr_virtual_pointer_v1 and zwp_virtual_keyboard_v1 for input.")
    } else if !has_portal("RemoteDesktop") && probe.flatpak && family == Family::Wlroots {
        // sway (and others with security-context-v1) keep the virtual pointer and
        // keyboard from sandboxed apps: the native package has them.
        check(
            "share",
            "Share this screen and let the device control it",
            Level::Limited,
            format!(
                "{SHARE_THROUGH_DESKTOP} The device can watch this screen but not control it from \
                 the Flatpak: this desktop keeps the controls DeskLink needs from sandboxed apps. \
                 Install DeskLink's native package to control it from the device."
            ),
            None,
        )
        .tech("Flatpak: no zwlr_virtual_pointer_v1 / zwp_virtual_keyboard_v1 offered to the sandbox.")
    } else if !has_portal("RemoteDesktop") {
        // wlroots portals (xdg-desktop-portal-wlr, -hyprland): the phone
        // watches, view only.
        check(
            "share",
            "Share this screen and let the device control it",
            Level::Limited,
            format!(
                "{SHARE_THROUGH_DESKTOP} The device can watch this screen but not control it: \
                 this desktop lets apps show its screen, not control it. GNOME and KDE Plasma \
                 can."
            ),
            None,
        )
        .tech("The portal has ScreenCast but no RemoteDesktop interface: view only.")
    } else {
        check(
            "share",
            "Share this screen and let the device control it",
            Level::Ok,
            format!("{SHARE_THROUGH_DESKTOP} You approve each session at this computer."),
            None,
        )
        .tech("xdg-desktop-portal ScreenCast and RemoteDesktop, PipeWire video.")
    });

    // The phone's screen shown here.
    rows.push(
        if any(&["vp8dec", "avdec_h264", "openh264dec", "vah264dec"]) {
            check(
                "view",
                "Phone screen on this computer",
                Level::Ok,
                "The device's screen can be shown here.",
                None,
            )
        } else {
            check(
                "view",
                "Phone screen on this computer",
                Level::Missing,
                "The device's screen cannot be shown: the video parts it needs are not installed.",
                Some(GST_VIDEO),
            )
            .tech("No GStreamer VP8 or H.264 decoder (vp8dec, avdec_h264, openh264dec, vah264dec).")
        },
    );

    // Sound.
    rows.push(
        if probe.pulse_server && !(has("pulsesink") && has("pulsesrc")) {
            check(
                "sound",
                "Sound with the device",
                Level::Missing,
                "A sound part DeskLink needs is not installed.",
                Some(GST_PULSE),
            )
            .tech("PulseAudio serves the sound: needs GStreamer pulsesrc and pulsesink.")
        } else if !probe.pulse_server && !any(&["pipewiresink", "pipewiresrc"]) {
            check(
                "sound",
                "Sound with the device",
                Level::Missing,
                "A sound part DeskLink needs is not installed.",
                Some(GST_PIPEWIRE),
            )
            .tech("Needs GStreamer pipewiresrc and pipewiresink.")
        } else if !has("opusenc") || !has("opusdec") {
            check(
                "sound",
                "Sound with the device",
                Level::Missing,
                "The sound part DeskLink uses is not installed.",
                Some(GST_BASE),
            )
            .tech("Needs GStreamer opusenc and opusdec (gst-plugins-base).")
        } else if probe.pulse_server {
            check(
                "sound",
                "Sound with the device",
                Level::Ok,
                "The sound system is ready.",
                None,
            )
            .tech("PulseAudio.")
        } else if !probe.pipewire_socket && probe.flatpak {
            check(
                "sound",
                "Sound with the device",
                Level::Missing,
                "This Flatpak is not allowed to use the sound system. Allow it with \
             `flatpak override --user --filesystem=xdg-run/pipewire-0 derx06.desklink.com` and \
             restart DeskLink.",
                None,
            )
            .tech("No $XDG_RUNTIME_DIR/pipewire-0 in the sandbox.")
        } else if !probe.pipewire_socket {
            let pulse = if probe.pulse_socket {
                "This computer's sound system is the older PulseAudio. "
            } else {
                "No sound server is running. "
            };
            check(
                "sound",
                "Sound with the device",
                Level::Missing,
                format!("{pulse}Sound with the device needs PipeWire (other apps keep working)."),
                Some(PIPEWIRE),
            )
            .tech("No $XDG_RUNTIME_DIR/pipewire-0 socket.")
        } else {
            check(
                "sound",
                "Sound with the device",
                Level::Ok,
                "The sound system is ready.",
                None,
            )
        },
    );

    let stale = crate::device_links::portal_health::stale_words_for(crate::desktop_env::detect(
        &probe.desktop,
    ));
    // A second display.
    rows.push(
        if wayland && probe.screencast_stale {
            check(
                "extend",
                "Device as a second display (Extend)",
                Level::Missing,
                stale,
                None,
            )
            .tech("The portal frontend reports no virtual source while the desktop's backend has one.")
        } else if wayland
            && has_portal("ScreenCast")
            && probe.screencast_sources.is_some_and(|s| s & 4 != 0)
            // Hyprland's VIRTUAL source shares a workspace, not a new monitor,
            // and only Mutter scales the new monitor (GNOME; on KDE it stays at scale 1).
            // GNOME and KDE only.
            && matches!(family, Family::Gnome | Family::Kde)
        {
            check(
                "extend",
                "Device as a second display (Extend)",
                Level::Ok,
                "This desktop can add a second screen for the device.",
                None,
            )
        } else if wayland && probe.wlr_extend {
            check(
                "extend",
                "Device as a second display (Extend)",
                Level::Ok,
                "This desktop adds a second screen for the device itself. It asks nobody, \
                 so approve each device at this computer first (device page → Remote Control \
                 → Approve…).",
                None,
            )
            .tech("swaymsg create_output / hyprctl output create headless; wlr-screencopy; virtual pointer and keyboard.")
        } else if !wayland && probe.x11_extend {
            check(
                "extend",
                "Device as a second display (Extend)",
                Level::Ok,
                "DeskLink shows the device's screen on an unused video output (an empty HDMI \
                 or DisplayPort). It asks nobody, so approve each device at this computer first (device page → Remote Control \
                 → Approve…).",
                None,
            )
            .tech("RandR: a spare output and free CRTC switched on right of the screen; ximagesrc area; XTest.")
        } else {
            check(
                "extend",
                "Device as a second display (Extend)",
                Level::Missing,
                if wayland && family == Family::Kde {
                    "This version of KDE Plasma's screen sharing cannot add a second screen. \
                     A newer xdg-desktop-portal-kde can."
                } else if wayland && family == Family::Gnome {
                    "This version of GNOME's screen sharing cannot add a second screen. A newer \
                     xdg-desktop-portal-gnome can."
                } else if wayland {
                    "This desktop cannot add a second screen for DeskLink. GNOME, KDE Plasma, \
                     sway and Hyprland can."
                } else if family == Family::Gnome {
                    "GNOME adds the second screen only in its Wayland session. Log out, choose \
                     \"GNOME on Wayland\" with the gear on the login screen, and log in again."
                } else {
                    "On X11 the second screen needs an unused video output (an empty HDMI or \
                     DisplayPort) that this graphics card can switch on. None was found."
                },
                None,
            )
            .tech("Needs the ScreenCast portal's virtual source (AvailableSourceTypes bit 4) on Mutter or KWin.")
        },
    );

    // Glide.
    rows.push(if wayland && probe.input_capture_stale {
        check(
            "glide",
            "Move the pointer to the device (Glide)",
            Level::Missing,
            stale,
            None,
        )
        .tech("The portal frontend reports no input capture while the desktop's backend has it.")
    } else if wayland
        && has_portal("InputCapture")
        && probe.input_capture.is_some_and(|c| c & 3 == 3)
    {
        check(
            "glide",
            "Move the pointer to the device (Glide)",
            Level::Ok,
            "This desktop can hand the mouse and keyboard to the device.",
            None,
        )
    } else if wayland && probe.wlr_glide {
        // wlroots: a strip on the edge, the pointer locked to it.
        check(
            "glide",
            "Move the pointer to the device (Glide)",
            Level::Ok,
            "This desktop can hand the mouse and keyboard to the device.",
            None,
        )
        .tech("Layer shell edge strip, pointer lock (or an invisible cover without one), relative pointer.")
    } else if !wayland
        && x11_session(
            probe.session_type.as_deref(),
            probe.wayland_display,
            probe.x11_display,
        )
    {
        // No portal on X11: DeskLink captures through XInput2 itself.
        check(
            "glide",
            "Move the pointer to the device (Glide)",
            Level::Ok,
            "DeskLink hands the mouse and keyboard to the device itself. It waits while \
             another program holds the pointer, such as an open menu or a game.",
            None,
        )
        .tech("X11 directly: XInput 2.2 raw motion, pointer and keyboard grabs, XFixes cursor hiding.")
    } else {
        check(
            "glide",
            "Move the pointer to the device (Glide)",
            Level::Missing,
            "This desktop cannot hand the mouse and keyboard to another device. GNOME 45 \
                 or later and KDE Plasma 6.1 or later can, in a Wayland session.",
            None,
        )
        .tech("Needs the InputCapture portal with keyboard and pointer (SupportedCapabilities 3).")
    });

    // Lock, unlock, resume.
    rows.push(if probe.system_names.contains(LOGIND) {
        check(
            "lock",
            "Lock and unlock from the device",
            Level::Ok,
            "Your system's session service is running.",
            None,
        )
    } else {
        check(
            "lock",
            "Lock and unlock from the device",
            Level::Limited,
            "Your system has no session service (logind or elogind). Locking works through the \
             screen saver; unlocking with the phone does not.",
            None,
        )
        .tech("org.freedesktop.login1 is not on the system bus.")
    });

    // Unlocking with the phone: only where the lock screen is known to obey
    // logind's Unlock signal. Others may ignore it, so it is not promised.
    rows.push(match family {
        Family::Gnome | Family::Kde => check(
            "unlock",
            "Unlock with the device",
            Level::Ok,
            "This desktop's lock screen accepts unlocking from the device.",
            None,
        ),
        _ => check(
            "unlock",
            "Unlock with the device",
            Level::Limited,
            if matches!(family, Family::Wlroots | Family::BareWm) {
                "Works with swaylock and hyprlock. Other lock screens cannot be unlocked from \
                 the device."
            } else {
                "This lock screen may ignore an unlock request, in which case the device will \
                 say the computer stayed locked."
            },
            None,
        ),
    });

    // Start at login.
    rows.push(match family {
        // LXQt on labwc is a full session: it starts what is in autostart.
        Family::BareWm | Family::Wlroots
            if !probe.desktop.to_ascii_lowercase().contains("lxqt") =>
        {
            check(
                "autostart",
                "Start at login",
                Level::Limited,
                format!(
                    "Add `{}` to your {}.",
                    startup_line(&probe.desktop).0,
                    startup_line(&probe.desktop).1
                ),
                None,
            )
        }
        _ => check(
            "autostart",
            "Start at login",
            Level::Ok,
            "DeskLink can start when you log in.",
            None,
        ),
    });

    // Terminals.
    rows.push(if probe.flatpak || !probe.terminals.is_empty() {
        check(
            "terminal",
            "Shared terminal windows here",
            Level::Ok,
            if probe.flatpak {
                "Opened on the host when needed."
            } else {
                "A terminal program was found."
            },
            None,
        )
    } else {
        check(
            "terminal",
            "Shared terminal windows here",
            Level::Limited,
            "No terminal program was found, so shared terminals open only on the device. Install \
             one, or set $TERMINAL.",
            None,
        )
    });

    // Where settings live.
    rows.push(if probe.config_writable {
        check(
            "storage",
            "Saving settings and pairings",
            Level::Ok,
            "The configuration folder is writable.",
            None,
        )
    } else {
        check(
            "storage",
            "Saving settings and pairings",
            Level::Missing,
            "DeskLink cannot write to its configuration folder (a read-only or full home \
             directory?), so pairings and settings will not be kept.",
            None,
        )
    });
    if !probe.runtime_dir {
        rows.push(
            check(
                "runtime",
                "Runtime folder",
                Level::Limited,
                "This session has no private folder for running apps, so shared terminals and \
             media art are off. A normal login sets one up.",
                None,
            )
            .tech("XDG_RUNTIME_DIR is not set."),
        );
    }
    rows
}

/// Every package set this file offers, by name, for the test that checks Alpine's names.
#[cfg(test)]
pub(super) fn alpine_sets() -> Vec<(&'static str, Packages)> {
    let mut sets = vec![
        ("GST_BAD", GST_BAD),
        ("GST_BASE", GST_BASE),
        ("GST_GOOD", GST_GOOD),
        ("GST_VIDEO", GST_VIDEO),
        ("GST_PIPEWIRE", GST_PIPEWIRE),
        ("GST_PULSE", GST_PULSE),
        ("PIPEWIRE", PIPEWIRE),
        ("APPINDICATOR", APPINDICATOR),
        ("NOTIFIER", NOTIFIER),
        ("wl-clipboard", Packages::same("wl-clipboard")),
    ];
    for (name, family) in [
        ("portal gnome", Family::Gnome),
        ("portal kde", Family::Kde),
        ("portal cosmic", Family::Cosmic),
        ("portal wlroots", Family::Wlroots),
        ("portal gtk", Family::Classic),
    ] {
        sets.push((name, portal_packages(family)));
    }
    sets
}
