//! Test-only: the readiness rules of the desk code, kept as source scans so a
//! later Windows or macOS app can reuse the pure modules.
//!
//! * (a) the pure-logic modules ([`PURE`]) import no UI toolkit, GStreamer,
//!   D-Bus, portals, logind or Linux paths;
//! * (b) only `window/`, `application/`, `main.rs` and the listed GTK glue
//!   import GTK/libadwaita/gdk; `gtk::glib`/`gtk::gio` (GLib re-exports) are
//!   not UI and do not count;
//! * (c) nothing outside `peer_words`/`icons` branches on a peer's
//!   `device_type` string (caps decide).
//!
//! (b) and (c) use allowlists that may only shrink: an entry whose violation
//! is gone fails the test until the entry is deleted. Each entry says why.
//!
//! May depend on: `source_scan`, std.

use crate::source_scan::{is_test_file, production};
use std::path::{Path, PathBuf};

/// The pure-logic modules: files or directories relative to `src/`.
const PURE: &[&str] = &[
    "core/packet.rs",
    "core/media.rs",
    "core/wire.rs",
    "core/sync.rs",
    "core/caps.rs",
    "core/permissions/model.rs",
    "core/permissions/effective.rs",
    "core/remote_message.rs",
    "core/file_protocol.rs",
    "core/folders_model.rs",
    "core/notes/model.rs",
    "core/notes/merge.rs",
    "core/notes/wire.rs",
    "core/notes/meta.rs",
    "core/notes/mod.rs",
    "core/limits.rs",
    "core/introductions/mod.rs",
    "core/pairing_qr.rs",
    "core/terminal_protocol.rs",
];

/// (a) violations of the pure modules: (file, token, why). Only shrinks.
/// Empty: every pure module is free of UI and OS code.
const PURE_ALLOW: &[(&str, &str, &str)] = &[];

/// (b) GTK outside `window/`: (path or directory prefix, why). Only shrinks.
/// Permanent UI glue first, then imaging helpers and leaks to remove.
const GTK_ALLOW: &[(&str, &str)] = &[
    // UI glue that is not under window/ but is GTK by nature.
    ("remote_control.rs", "the remote-screen window (GTK)"),
    ("about.rs", "the About dialog"),
    ("link_glyph.rs", "a GTK widget"),
    ("theme_hint.rs", "reads libadwaita's colour scheme"),
    ("desk_menu.rs", "menu entries that take a gtk::Window"),
    ("bidi.rs", "asks GTK for the default text direction"),
    ("test_display.rs", "test display setup"),
    ("signals.rs", "quits the gtk::Application on a signal"),
    ("send_to.rs", "app actions on the gtk::Application"),
    ("search_provider.rs", "app export on the gtk::Application"),
    ("kde.rs", "app export on the gtk::Application"),
    ("phone_mpris.rs", "exports through the gtk::Application"),
    (
        "shell_dbus/",
        "window and application calls of the top-bar interface",
    ),
    // Imaging through gdk-pixbuf, gdk textures or cairo: move behind an image adapter.
    ("thumbnails.rs", "gdk textures and pixbuf decode"),
    ("image_limits.rs", "gdk-pixbuf header check"),
    ("pdf.rs", "cairo rendering"),
    ("bucket_progress.rs", "glib traits through gtk::prelude"),
    ("device_links/media_art.rs", "gdk-pixbuf scaling"),
    (
        "device_links/daemon/clipboard.rs",
        "pixbuf encode of clipboard images",
    ),
    (
        "device_links/daemon/desk_clipboard.rs",
        "the Linux clipboard under Wayland is GTK's",
    ),
    ("device_links/special_keys.rs", "GDK's names for keys"),
    (
        "device_links/desk_players.rs",
        "glib traits through gtk::prelude",
    ),
    (
        "device_links/folders/worker.rs",
        "glib traits through gtk::prelude",
    ),
    (
        "device_links/folders/disk.rs",
        "glib traits through gtk::prelude",
    ),
    // Leaks into the engine: to be replaced by the OS-service traits.
    (
        "device_links/glide/",
        "gdk::Key and the gdk display in the key translation",
    ),
    (
        "device_links/webrtc/virtual_display.rs",
        "gdk display geometry",
    ),
    (
        "device_links/webrtc/screen/inbound.rs",
        "gdk::Paintable handed to the window",
    ),
    (
        "platform/probe.rs",
        "ffi version probe for the System check",
    ),
];

/// (c) `device_type` string branches outside the words module: (file, why).
const DEVICE_TYPE_ALLOW: &[(&str, &str)] = &[
    (
        "device_links/caps.rs",
        "is_phone_like: the derived-caps fallback for old peers",
    ),
    (
        "device_links/config/mod.rs",
        "replacement rule: a same-kind laptop or desktop re-pair",
    ),
    ("desk_menu.rs", "menu glyph choice"),
    ("peer_words.rs", "the words module"),
];

/// (d) OS services reached without the `Platform` trait object: (text, files
/// that still call it directly). A file that moves to the trait object leaves
/// the list; the Linux adapter (`platform/linux.rs`) is the one allowed caller
/// and is not scanned, and neither is the file that defines the called
/// function (its own internal use). Only shrinks. Empty: every desk service
/// is reached through `Platform::current()` or the daemon's handle.
const DIRECT_OS_CALLS: &[(&str, &[&str])] = &[
    ("logind::", &[]),
    ("bluetooth_calls::", &[]),
    ("mpris::pause_playing", &[]),
    ("mpris::play(", &[]),
    ("set_clipboard_text_from_remote", &[]),
    ("image_from_phone", &[]),
    ("clipboard_is_password", &[]),
    ("virtual_display::supported", &[]),
    ("preauthorize_remote_control", &[]),
    ("desk_notifications::close_from_phone", &[]),
    ("desk_notes::unavailable", &[]),
];

fn src() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            rs_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs")
            && !is_test_file(&path)
            && !path.ends_with("readiness_guards.rs")
        {
            out.push(path);
        }
    }
}

/// Every non-test source: (path relative to `src/`, production text without
/// comment lines).
fn sources() -> Vec<(String, String)> {
    let core_src = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("core")
        .join("src");
    let mut files = Vec::new();
    rs_files(&src(), &mut files);
    rs_files(&core_src, &mut files);
    files.sort();
    files
        .into_iter()
        .map(|path| {
            // The core crate's `core/src/x.rs` is `core/x.rs` here.
            let rel = match path.strip_prefix(&core_src) {
                Ok(inside) => Path::new("core").join(inside),
                Err(_) => path.strip_prefix(src()).unwrap().to_path_buf(),
            }
            .to_string_lossy()
            .into_owned();
            let text = production(&std::fs::read_to_string(&path).unwrap());
            let code = text
                .lines()
                .filter(|line| !line.trim_start().starts_with("//"))
                .collect::<Vec<_>>()
                .join("\n");
            (rel, code)
        })
        .collect()
}

fn has_word(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        !before.is_some_and(|c| c.is_alphanumeric() || c == '_')
    })
}

/// A real toolkit use: `gtk::`, `adw::`, `gdk::`, `use gtk`, with the GLib
/// re-exports (`gtk::glib`, `gtk::gio`, `use gtk::{gio, glib}`) removed.
fn uses_gtk(code: &str) -> bool {
    let mut text = code.to_string();
    for glib in ["gtk::glib", "gtk::gio", "gdk::glib", "gdk::gio"] {
        text = text.replace(glib, "");
    }
    for braces in [
        "use gtk::{gio, glib};",
        "use gtk::{glib, gio};",
        "use gtk::{gio};",
        "use gtk::{glib};",
    ] {
        text = text.replace(braces, "");
    }
    ["gtk::", "adw::", "gdk::", "use gtk", "use adw", "use gdk"]
        .iter()
        .any(|word| has_word(&text, word))
}

fn matches_entry(rel: &str, entry: &str) -> bool {
    if entry.ends_with('/') {
        rel.starts_with(entry)
    } else {
        rel == entry
    }
}

#[test]
fn pure_modules_import_no_ui_os_or_linux_paths() {
    const FORBIDDEN: &[&str] = &[
        "gtk::",
        "adw::",
        "gdk::",
        "gstreamer",
        "gst::",
        "zbus",
        "ashpd",
        "logind",
        "\"/run",
        "\"/proc",
        "\"/sys",
        "\"/dev",
        "XDG_",
        "libc::",
    ];
    let all = sources();
    let mut found = Vec::new();
    for entry in PURE {
        let hits: Vec<_> = all
            .iter()
            .filter(|(rel, _)| matches_entry(rel, entry))
            .collect();
        assert!(!hits.is_empty(), "PURE names a missing module: {entry}");
        for (rel, code) in hits {
            for token in FORBIDDEN {
                if has_word(code, token) {
                    found.push((rel.clone(), token.to_string()));
                }
            }
        }
    }
    for (rel, token) in &found {
        assert!(
            PURE_ALLOW.iter().any(|(f, t, _)| f == rel && t == token),
            "{rel} (a pure module) uses `{token}`; keep the module free of UI and OS code"
        );
    }
    for (file, token, _) in PURE_ALLOW {
        assert!(
            found.iter().any(|(f, t)| f == file && t == token),
            "PURE_ALLOW entry {file} `{token}` is fixed: delete the entry"
        );
    }
}

#[test]
fn only_window_and_the_gtk_glue_import_gtk() {
    let all = sources();
    let mut used = Vec::new();
    for (rel, code) in &all {
        if rel.starts_with("window/") || rel.starts_with("application/") || rel == "main.rs" {
            continue;
        }
        if uses_gtk(code) {
            assert!(
                GTK_ALLOW.iter().any(|(entry, _)| matches_entry(rel, entry)),
                "{rel} uses GTK outside window/ and the glue: go through DaemonHandle, \
                 DeviceView or a platform trait"
            );
            used.push(rel.clone());
        }
    }
    for (entry, why) in GTK_ALLOW {
        assert!(
            used.iter().any(|rel| matches_entry(rel, entry)),
            "GTK_ALLOW entry `{entry}` ({why}) no longer uses GTK: delete the entry"
        );
    }
}

#[test]
fn nothing_branches_on_device_type_strings_but_the_allowlist() {
    let all = sources();
    let mut used = Vec::new();
    for (rel, code) in &all {
        if rel.starts_with("window/") || rel.ends_with("peer_words.rs") {
            continue;
        }
        // `device_type.as_str()` fed to `match`/`matches!`, or compared with a literal.
        let branches = code.lines().any(|line| {
            (line.contains("device_type.as_str()") || line.contains("device_type.to_lowercase()"))
                && (line.contains("match") || line.contains("matches!"))
                || line.contains("device_type ==")
                || line.contains("device_type !=")
        });
        if branches {
            assert!(
                DEVICE_TYPE_ALLOW.iter().any(|(entry, _)| rel == entry),
                "{rel} branches on a device type string: decide by capabilities"
            );
            used.push(rel.clone());
        }
    }
    for (entry, why) in DEVICE_TYPE_ALLOW {
        if *entry == "peer_words.rs" {
            continue;
        }
        assert!(
            used.iter().any(|rel| rel == entry),
            "DEVICE_TYPE_ALLOW entry `{entry}` ({why}) is fixed: delete the entry"
        );
    }
}

#[test]
fn os_services_are_reached_through_the_platform_except_the_allowlist() {
    let all = sources();
    for (text, allowed) in DIRECT_OS_CALLS {
        let ident = text.rsplit("::").next().unwrap_or("").trim_end_matches('(');
        let defines = |code: &str| !ident.is_empty() && code.contains(&format!("fn {ident}"));
        let callers: Vec<&String> = all
            .iter()
            .filter(|(rel, code)| {
                rel != "platform/linux.rs" && code.contains(text) && !defines(code)
            })
            .map(|(rel, _)| rel)
            .collect();
        for rel in &callers {
            assert!(
                allowed.contains(&rel.as_str()),
                "{rel} calls `{text}` directly: use the Platform service"
            );
        }
        for file in *allowed {
            assert!(
                callers.iter().any(|rel| rel.as_str() == *file),
                "DIRECT_OS_CALLS entry `{text}` in {file} is fixed: delete the entry"
            );
        }
    }
}

/// (e) The webrtcbin peer is named only by its own module, the backend seam
/// and the re-export; everything else talks to `PeerBackend`.
#[test]
fn only_the_peer_backend_seam_names_the_webrtcbin_peer() {
    for (rel, code) in sources() {
        let allowed = rel.starts_with("device_links/webrtc/peer_connection/")
            || rel == "device_links/webrtc/peer_backend.rs"
            || rel == "device_links/webrtc/mod.rs";
        assert!(
            allowed || !code.contains("DesktopWebRtcPeer"),
            "{rel} names DesktopWebRtcPeer: talk to PeerBackend"
        );
    }
}

/// (e2) The `PeerBackend` call surface is neutral: no GStreamer, PipeWire or
/// screen/audio module type appears in it (the webrtcbin conversions live in
/// `screen/desktop_capture.rs`).
#[test]
fn the_peer_backend_surface_is_backend_neutral() {
    let (_, code) = sources()
        .into_iter()
        .find(|(rel, _)| rel == "device_links/webrtc/peer_backend.rs")
        .unwrap();
    for word in [
        "DesktopSource",
        "gst::",
        "PipeWire",
        "super::screen",
        "super::audio",
    ] {
        assert!(!code.contains(word), "peer_backend.rs names `{word}`");
    }
}

/// (f) `core/` depends on nothing of the app: no `crate::` path to the UI,
/// the platform or the engine.
#[test]
fn core_imports_nothing_of_the_app() {
    let all = sources();
    let core: Vec<_> = all
        .iter()
        .filter(|(rel, _)| rel.starts_with("core/"))
        .collect();
    assert!(core.len() >= 3, "core/ is missing");
    for (rel, code) in core {
        for word in [
            "crate::device_links",
            "crate::window",
            "crate::platform",
            "crate::application",
        ] {
            assert!(!code.contains(word), "{rel} uses {word}: core must not");
        }
        // The core is its own crate: no path may name the app, and `crate::`
        // inside it is the core itself (never `crate::core::`).
        assert!(
            !code.contains("crate::core::"),
            "{rel}: inside the core crate a path is `crate::x`, not `crate::core::x`"
        );
        assert!(!code.contains("desklink::"), "{rel} names the app crate");
    }
}

/// (g) The engine never reaches up into the UI: `device_links/`, `core/`,
/// `platform/` and `update/` name no `crate::window` or `crate::application`
/// path. The UI reaches down through `DaemonHandle`, `DeviceView` and
/// `DaemonEvent`.
#[test]
fn the_engine_does_not_import_the_ui() {
    for (rel, code) in sources() {
        let engine = ["device_links/", "core/", "platform/", "update/"]
            .iter()
            .any(|dir| rel.starts_with(dir));
        if !engine {
            continue;
        }
        for word in ["crate::window", "crate::application", "super::window"] {
            assert!(
                !code.contains(word),
                "{rel} uses {word}: the engine must not"
            );
        }
    }
}
