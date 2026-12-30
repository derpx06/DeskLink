//! Every string of the update popup and its Settings rows (sentence case,
//! "computer" and "phone", no jargon). One place, so a test reads them all.
//! `popup` is what the popup shows, `opening` whether an open of the window shows it.

use gtk::glib;

use crate::device_links::device::DeviceView;
use crate::update::{Decision, Snapshot, Status};

pub(crate) mod opening;
pub(crate) mod popup;

/// The page every version is on.
pub(crate) const RELEASES_PAGE: &str = "https://github.com/derpx06/DeskLink/releases";

pub(crate) const HOW_TO_UPDATE: &str = "How to update";
pub(crate) const REMIND_TOMORROW: &str = "Remind me tomorrow";
pub(crate) const SKIP_VERSION: &str = "Skip this version";
pub(crate) const DONE: &str = "Done";
pub(crate) const COPY_COMMAND: &str = "Copy command";
pub(crate) const COMMAND_COPIED: &str = "Command copied";
pub(crate) const TO_UPDATE_RUN: &str = "To update, run:";
pub(crate) const NEVER_BY_ITSELF: &str = "DeskLink never downloads or installs updates by itself.";
pub(crate) const RELEASE_NOTES: &str = "Release notes";
pub(crate) const OPEN_DOWNLOAD_PAGE: &str = "Open the download page";
pub(crate) const REQUIRED_TITLE: &str = "Update needed";
pub(crate) const REQUIRED_BODY: &str =
    "This version of DeskLink can't connect to your device any more. Update to keep using it. Your device stays paired.";

pub(crate) const CHECK_ROW: &str = "Check for updates";
pub(crate) const CHECK_BUTTON: &str = "Check";
pub(crate) const CHECKING: &str = "Checking for updates…";
pub(crate) const UP_TO_DATE: &str = "You're up to date";
pub(crate) const CHECK_FAILED: &str = "Could not check for updates. Try again later.";
pub(crate) const NONE_PUBLISHED: &str = "No update has been published yet";
pub(crate) const AUTO_ROW: &str = "Check automatically";
pub(crate) const AUTO_SUB: &str = "Once a day. Sends no personal information.";
pub(crate) const AUTO_OFF_SUB: &str = "Automatic checks are off. You can still check by hand.";
pub(crate) const SKIPPED_SUB: &str = "DeskLink will tell you about newer versions.";
pub(crate) const CHANNEL_ROW: &str = "Update channel";
pub(crate) const CHANNEL_BETA: &str = "Beta";
pub(crate) const CHANNEL_STABLE: &str = "Stable";
pub(crate) const STABLE_LATER: &str = "Stable starts at 1.0. Until then DeskLink is in beta.";
pub(crate) const UNDO: &str = "Undo";
pub(crate) const NOT_SET_UP: &str = "This copy doesn't check for updates by itself";
pub(crate) const ALL_VERSIONS: &str = "All versions";
pub(crate) const ALL_VERSIONS_SUB: &str = "See what is new and download it from GitHub";
pub(crate) const SHARE_NOTE: &str =
    "DeskLink asks its update server for the newest version once a day. Nothing about \
                 you, this computer or your devices is sent; like any website, the server sees your \
                 network address. The answer is signed, and anything else is ignored.";
pub(crate) const GROUP_TITLE: &str = "Updates";
pub(crate) const WHAT_A_CHECK_SENDS: &str = "What a check sends";
pub(crate) const CHANNEL_SUB: &str = "Which releases DeskLink tells you about.";

pub(crate) fn available_title(version: &str) -> String {
    format!("DeskLink {version} is available")
}

pub(crate) fn none_published(installed: &str) -> String {
    format!("DeskLink {installed} · {NONE_PUBLISHED}")
}

pub(crate) fn installed_with(source: &str) -> String {
    format!("Installed with {source}")
}

pub(crate) fn may_not_have_yet(version: &str) -> String {
    format!("Your distribution may not have {version} yet.")
}

pub(crate) fn skipped_row(version: &str) -> String {
    format!("Skipped {version}")
}

pub(crate) fn up_to_date_detail(version: &str, checked: &str) -> String {
    format!("DeskLink {version} · Checked {checked}")
}

/// "from 0.3.0 beta to 0.4.0 beta": what a screen reader says for the chips.
pub(crate) fn chips_spoken(from: &str, to: &str) -> String {
    format!("From {from} to {to}")
}

pub(crate) fn skew_older(version: &str) -> String {
    format!("Runs DeskLink {version}. Update it for the newest features.")
}

pub(crate) fn skew_newer(version: &str) -> String {
    format!("Runs a newer DeskLink ({version}). Update this computer.")
}

/// "today, 20:04", or the date for an older check (local time).
fn checked_text(at: u64) -> String {
    let Ok(time) = glib::DateTime::from_unix_local(at as i64) else {
        return String::new();
    };
    let hm = time
        .format(crate::desktop_env::clock_format())
        .map(|s| s.to_string())
        .unwrap_or_default();
    let today = glib::DateTime::now_local()
        .map(|now| now.format("%Y-%m-%d").ok() == time.format("%Y-%m-%d").ok())
        .unwrap_or(false);
    if today {
        format!("today, {hm}")
    } else {
        let day = time
            .format("%e %b")
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        format!("{day}, {hm}")
    }
}

/// "DeskLink 0.4.0 is available", when `decision` says so.
fn offered(decision: &Decision) -> Option<String> {
    match decision {
        Decision::Available(new) | Decision::Required(new) => {
            Some(available_title(&new.version.to_string()))
        }
        _ => None,
    }
}

/// The line under "Check for updates": the last result, or the version.
pub(crate) fn result_text(snapshot: &Snapshot) -> String {
    if let (Status::Idle, Some(new)) = (&snapshot.last_check, offered(&snapshot.manual_decision)) {
        // Put off or skipped, it is still there.
        return format!("{new} · You have {}", snapshot.installed);
    }
    match &snapshot.last_check {
        // Nothing at the address, and never was: not a fault, so not told as
        // one. After a first manifest a 404 is a failure like any other.
        Status::Failed {
            reason: "missing", ..
        } if snapshot.last_checked == 0 => none_published(&snapshot.installed.to_string()),
        Status::Failed { .. } => CHECK_FAILED.to_string(),
        _ if snapshot.last_checked == 0 => format!("DeskLink {}", snapshot.installed),
        _ => format!(
            "{} · {}",
            UP_TO_DATE,
            up_to_date_detail(
                &snapshot.installed.to_string(),
                &checked_text(snapshot.last_checked)
            )
        ),
    }
}

/// The muted line under a phone's name when it runs another DeskLink minor
/// version (`docs/UPDATES.md` 6.8): never a card, never a gate.
pub(crate) fn skew_line(device: &DeviceView) -> Option<String> {
    let ours = crate::update::Version::parse(crate::config::VERSION)?;
    match crate::update::skew(ours, device.app_version.as_deref())? {
        crate::update::Skew::PhoneOlder(v) => Some(skew_older(&v.to_string())),
        crate::update::Skew::PhoneNewer(v) => Some(skew_newer(&v.to_string())),
    }
}
