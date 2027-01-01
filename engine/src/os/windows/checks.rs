//! What this Windows can do, in plain words: the rows of Settings -> System check.

use crate::platform::{Check, Level};

use super::registry;

const VERSION_KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";

/// Shared terminals need the console Windows got in version 1809, the oldest one DeskLink runs on.
const CONSOLE_BUILD: u32 = 17763;
const FIRST_WINDOWS_11: u32 = 22000;

/// Windows' build number (26100 is Windows 11 24H2); 0 when it cannot be read.
pub(crate) fn build() -> u32 {
    static BUILD: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *BUILD.get_or_init(|| {
        registry::machine_text(VERSION_KEY, "CurrentBuildNumber")
            .and_then(|text| text.parse().ok())
            .unwrap_or(0)
    })
}

fn row(id: &'static str, title: &'static str, level: Level, detail: &str) -> Check {
    Check {
        id,
        title,
        level,
        detail: detail.to_string(),
        install: None,
        tech: String::new(),
    }
}

/// The facts the rows are judged by, so a test can fake any computer.
struct Facts<'a> {
    build: u32,
    has: &'a dyn Fn(&str) -> bool,
    config_writable: bool,
    /// Windows Firewall keeps devices out.
    walled: bool,
}

fn rows(facts: &Facts) -> Vec<Check> {
    let has = facts.has;
    let missing: Vec<&str> = crate::device_links::webrtc::REQUIRED_ELEMENTS
        .iter()
        .copied()
        .filter(|name| !has(name))
        .collect();
    let part = |id, title, works: bool, good: &str, bad: &str| {
        row(
            id,
            title,
            if works { Level::Ok } else { Level::Missing },
            if works { good } else { bad },
        )
    };
    // The files are all there (a part missing takes the decoder too, or is found by the installer): these two exist only
    // where the graphics driver can do them.
    const GRAPHICS: &str = "This computer's graphics driver does not offer what this needs (DirectX 12). Install the \
                            newest driver from the maker of this computer or its graphics card, then restart DeskLink.";
    const REPAIR: &str = "Part of DeskLink is missing. Install DeskLink again to repair it.";
    let mut out = vec![
        Check {
            tech: format!("Build {}", facts.build),
            ..row(
                "session",
                "Windows",
                Level::Ok,
                if facts.build >= FIRST_WINDOWS_11 { "Windows 11." } else { "Windows 10." },
            )
        },
        Check {
            tech: missing.join(", "),
            ..part("link", "Device link", missing.is_empty(), "Everything DeskLink needs to talk to devices is installed.", REPAIR)
        },
        part(
            "firewall",
            "Devices can reach this computer",
            !facts.walled,
            "Windows Firewall lets your devices in.",
            "Windows Firewall keeps your devices out. Under Pair a device, press the button it shows. Or in Windows \
             Security, Firewall & network protection, allow DeskLink and turn off \"Blocks all incoming connections\".",
        ),
        part(
            "storage",
            "Saving settings and pairings",
            facts.config_writable,
            "Settings and pairings are saved.",
            "DeskLink cannot write to its settings folder, so pairings are forgotten when it closes. Check that your \
             disk is not full and that no security program blocks DeskLink.",
        ),
        part(
            "share",
            "Share this screen and let the device control it",
            has("d3d11screencapturesrc") && has("vp8enc"),
            "DeskLink asks here before a device sees the screen. Administrator windows, the lock screen and \
             permission prompts can be used only here, unless you turn on Full control for it.",
            REPAIR,
        ),
        part(
            "view",
            "Device screen on this computer",
            has(super::desk_screen::PICTURE_SINK) && has("vp8dec"),
            "Your device's screen can be shown here.",
            if has("vp8dec") { GRAPHICS } else { REPAIR },
        ),
        part(
            "sound",
            "Sound with the device",
            has("wasapi2sink") && has("wasapi2src"),
            "Sound plays both ways. Your device's microphone can be heard here, but Windows lets no app offer it to \
             other apps as a microphone.",
            REPAIR,
        ),
        row("clipboard", "Shared clipboard", Level::Ok, "Copies are shared; passwords marked by a password manager are not."),
        part(
            "terminal",
            "Shared terminal windows here",
            facts.build == 0 || facts.build >= CONSOLE_BUILD,
            "Terminals can be shared with your device.",
            "Shared terminals need Windows 10 version 1809 or newer.",
        ),
        row("lock", "Lock from the device", Level::Ok, "Your device can lock this computer."),
        row(
            "unlock",
            "Unlock with the device",
            Level::Missing,
            "Windows lets no app open its sign-in screen. Use your PIN, fingerprint or face.",
        ),
        row("extend", "Device as a second display (Extend)", Level::Missing, super::desk_screen::NO_EXTEND),
    ];
    out.retain(|check| !check.detail.is_empty());
    out
}

/// Looks at this computer. Slow the first time: GStreamer reads its parts.
pub(crate) fn look() -> Vec<Check> {
    let _ = gst::init();
    rows(&Facts {
        build: build(),
        has: &|name| gst::ElementFactory::find(name).is_some(),
        config_writable: config_writable(),
        walled: super::firewall::need().is_some(),
    })
}

fn config_writable() -> bool {
    let dir = crate::device_links::config::desklink_config_root();
    let probe = dir.join(".write-test");
    let written = std::fs::create_dir_all(&dir)
        .and_then(|()| std::fs::write(&probe, b"x"))
        .is_ok();
    let _ = std::fs::remove_file(probe);
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level(rows: &[Check], id: &str) -> Level {
        rows.iter().find(|row| row.id == id).unwrap().level
    }

    #[test]
    fn a_complete_install_works_and_a_broken_one_says_how_to_repair_it() {
        let whole = rows(&Facts {
            build: 26100,
            has: &|_| true,
            config_writable: true,
            walled: false,
        });
        assert!(["link", "share", "view", "sound", "storage"]
            .iter()
            .all(|id| level(&whole, id) == Level::Ok));
        let broken = rows(&Facts {
            build: 17763,
            has: &|name| name != "webrtcbin",
            config_writable: false,
            walled: true,
        });
        assert_eq!(level(&broken, "link"), Level::Missing);
        assert_eq!(level(&broken, "storage"), Level::Missing);
        assert_eq!(level(&broken, "firewall"), Level::Missing);
        let old_driver = rows(&Facts {
            build: 19045,
            has: &|name| name != super::super::desk_screen::PICTURE_SINK,
            config_writable: true,
            walled: false,
        });
        let view = old_driver.iter().find(|row| row.id == "view").unwrap();
        assert!(view.detail.contains("driver"), "{}", view.detail);
        assert!(broken.iter().all(|row| !row.detail.is_empty()));
    }

    #[test]
    fn this_windows_knows_its_build() {
        assert!(build() >= 17763, "{}", build());
    }
}
