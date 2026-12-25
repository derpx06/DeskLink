//! Every string of the update popup and its Settings rows (sentence case,
//! "computer" and "phone", no jargon). One place, so a test reads them all.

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
    "This version of DeskLink can't connect to your phone any more. Update to keep using it. Your phone stays paired.";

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
                 you, this computer or your phones is sent; like any website, the server sees your \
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
