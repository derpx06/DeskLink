//! What this Mac can do, in plain words: the rows of Settings -> System check.

use objc2_foundation::NSProcessInfo;

use crate::platform::{Check, Level};

/// macOS' version, "15.2".
pub(crate) fn version() -> String {
    let version = NSProcessInfo::processInfo().operatingSystemVersion();
    let mut words = format!("{}.{}", version.majorVersion, version.minorVersion);
    if version.patchVersion > 0 {
        words.push_str(&format!(".{}", version.patchVersion));
    }
    words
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
    version: String,
    has: &'a dyn Fn(&str) -> bool,
    config_writable: bool,
    may_see_screen: bool,
    may_control: bool,
    clipboard_refused: bool,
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
    const REPAIR: &str =
        "Part of DeskLink is missing. Download DeskLink again and put it in the Applications folder.";
    let can_share = has("appsrc") && has("vp8enc");
    vec![
        Check {
            tech: std::env::consts::ARCH.into(),
            ..row(
                "session",
                "macOS",
                Level::Ok,
                &format!("macOS {}.", facts.version),
            )
        },
        Check {
            tech: missing.join(", "),
            ..part(
                "link",
                "Device link",
                missing.is_empty(),
                "Everything DeskLink needs to talk to devices is installed.",
                REPAIR,
            )
        },
        part(
            "storage",
            "Saving settings and pairings",
            facts.config_writable,
            "Settings and pairings are saved.",
            "DeskLink cannot write to its settings folder, so pairings are forgotten when it closes. Check that your \
             disk is not full.",
        ),
        part(
            "share",
            "Share this screen",
            can_share && facts.may_see_screen,
            "DeskLink asks here before a device sees the screen.",
            if can_share {
                super::permissions::NO_SCREEN_RECORDING
            } else {
                REPAIR
            },
        ),
        part(
            "control",
            "Let the device control this Mac",
            facts.may_control,
            "Your device can move the pointer and type, once you allow it here.",
            "The Mac does not let DeskLink move the pointer or type yet. Turn on DeskLink in System Settings, Privacy & \
             Security, Accessibility.",
        ),
        part(
            "view",
            "Device screen on this computer",
            has(super::desk_screen::PICTURE_SINK) && has("vp8dec"),
            "Your device's screen can be shown here.",
            REPAIR,
        ),
        part(
            "sound",
            "Sound with the device",
            has("osxaudiosink") && has("osxaudiosrc") && has("appsrc"),
            "Sound plays both ways. Your device's microphone can be heard here, but macOS lets no app offer it to other \
             apps as a microphone.",
            REPAIR,
        ),
        part(
            "clipboard",
            "Shared clipboard",
            !facts.clipboard_refused,
            "Copies are shared; passwords marked by a password manager are not.",
            "macOS keeps DeskLink from reading what you copy. Allow it in System Settings, Privacy & Security, Paste \
             from Other Apps.",
        ),
        row(
            "players",
            "What plays here",
            Level::Ok,
            "Music and Spotify show on your device, once macOS has asked you about each. macOS keeps what other apps \
             play to itself.",
        ),
        row(
            "terminal",
            "Shared terminal windows here",
            Level::Ok,
            "Terminals can be shared with your device.",
        ),
        row(
            "lock",
            "Lock from the device",
            Level::Ok,
            "Your device can lock this computer.",
        ),
        row(
            "unlock",
            "Unlock with the device",
            Level::Missing,
            "macOS lets no app open its lock screen. Use Touch ID or your password.",
        ),
        row(
            "extend",
            "Device as a second display (Extend)",
            Level::Missing,
            super::NO_EXTEND,
        ),
    ]
}

/// Looks at this computer. Slow the first time: GStreamer reads its parts.
pub(crate) fn look() -> Vec<Check> {
    let _ = gst::init();
    rows(&Facts {
        version: version(),
        has: &|name| gst::ElementFactory::find(name).is_some(),
        config_writable: config_writable(),
        may_see_screen: super::permissions::may_see_screen(),
        may_control: super::permissions::may_control(),
        clipboard_refused: super::desk_clipboard::refused(),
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

    fn facts<'a>(has: &'a dyn Fn(&str) -> bool, allowed: bool) -> Facts<'a> {
        Facts {
            version: "14.0".into(),
            has,
            config_writable: allowed,
            may_see_screen: allowed,
            may_control: allowed,
            clipboard_refused: !allowed,
        }
    }

    #[test]
    fn a_complete_app_works_and_a_broken_one_says_how_to_repair_it() {
        let whole = rows(&facts(&|_| true, true));
        for id in [
            "link",
            "storage",
            "share",
            "control",
            "view",
            "sound",
            "clipboard",
        ] {
            assert_eq!(level(&whole, id), Level::Ok, "{id}");
        }
        let broken = rows(&facts(
            &|name| name != "webrtcbin" && name != "vp8enc",
            false,
        ));
        for id in ["link", "storage", "share", "control", "clipboard"] {
            assert_eq!(level(&broken, id), Level::Missing, "{id}");
        }
        assert!(broken.iter().all(|row| !row.detail.is_empty()));
    }

    #[test]
    fn this_mac_knows_its_version() {
        let version = version();
        let major: u32 = version.split('.').next().unwrap().parse().unwrap();
        assert!(major >= 14, "{version}");
    }
}
