//! The words the window uses for errors and devices: friendly error text,
//! the jargon list, device kinds and icons, the install hint, what is said
//! when a quick action goes out.
//!
//! Sibling edges: none. Outside: the daemon's commands, by name (pure
//! text, tested in `jargon_tests`).

use crate::device_links::daemon::DaemonCommand;
use crate::reasons::{has_jargon, looks_technical};

const OFFLINE: &str = "This computer is offline. DeskLink reconnects when the network is back.";

pub(crate) fn is_offline_message(message: &str) -> bool {
    message == OFFLINE
}

/// A daemon error in plain words, and whether it is a lasting state (shown
/// as a banner) rather than a passing failure (a toast). Unknown errors keep
/// their text, minus the "(os error N)" tail.
pub(crate) fn friendly_error(raw: &str) -> (String, bool) {
    let lower = raw.to_lowercase();
    let has = |needles: &[&str]| needles.iter().any(|needle| lower.contains(needle));
    // The settings save names itself (see `Config::save`); any other file
    // error is not about the settings.
    let saving = lower.contains(&crate::device_links::config::SAVE_FAILED.to_lowercase());
    let (message, lasting) = if has(&[
        "(os error 101)",
        "network is unreachable",
        "(os error 113)",
        "no route to host",
    ]) {
        (OFFLINE, true)
    } else if has(&["downgraded protocol"]) {
        (
            "That device runs an older DeskLink. Update DeskLink on it to connect.",
            true,
        )
    } else if has(&["trusted device certificate changed"]) {
        (
            "This device's identity changed. If DeskLink was reinstalled on it, \
             pair it again by scanning the QR code.",
            true,
        )
    } else if has(&[
        "clocks of this computer and the device",
        "expired desklink webrtc signaling",
    ]) {
        (
            "The clocks of this computer and the device differ by more than 5 minutes. Set both \
             to automatic, then try again.",
            false,
        )
    } else if has(&["could not show a safe code"]) {
        (
            "The other device could not show a safe code. Press Pair again. If it happens again, \
             update DeskLink there, or pair with the QR code.",
            false,
        )
    } else if has(&["too many pairing requests"]) {
        (
            "Too many pairing requests. Wait a minute, then try again.",
            false,
        )
    } else if has(&["too many wrong qr", "malformed qr"]) {
        (
            "That QR code can't be used any more. Scan the new one shown on this computer.",
            false,
        )
    } else if has(&["too many links are waiting to pair"]) {
        (
            "Several devices are trying to pair at once. Wait a moment, then scan again.",
            false,
        )
    } else if has(&["qr pairing code expired"]) {
        (
            "That QR code expired. Scan the new one shown on this computer.",
            false,
        )
    } else if has(&["no qr pairing code is active"]) {
        (
            "Open the pairing QR code on this computer first, then scan it.",
            false,
        )
    } else if has(&["invalid qr pairing proof"]) {
        (
            "That QR code is not from this computer. Scan the one shown here.",
            false,
        )
    } else if has(&["gstreamer webrtc plugins"]) {
        // The start-up check's own words: what to install, kept whole.
        return (raw.to_string(), true);
    } else if saving && has(&["(os error 30)", "read-only file system"]) {
        (
            "DeskLink cannot save anything: its settings folder is read-only. Make your \
             home folder writable, then restart DeskLink.",
            true,
        )
    } else if saving && has(&["(os error 28)", "no space left on device"]) {
        (
            "The disk is full, so DeskLink cannot save its settings. Free some space.",
            true,
        )
    } else if has(&["(os error 30)", "read-only file system"]) {
        (
            "A folder DeskLink needs is on a read-only file system.",
            false,
        )
    } else if has(&["(os error 28)", "no space left on device"]) {
        ("The disk is full. Free some space.", false)
    } else if has(&["(os error 98)", "address already in use"]) {
        (
            "Another app is using DeskLink's network ports. Close other phone-link apps, \
             then restart DeskLink.",
            true,
        )
    } else if has(&["(os error 111)", "connection refused"]) {
        (
            "The device refused the connection. Make sure DeskLink is open on it.",
            false,
        )
    } else if has(&["(os error 110)", "timed out"]) {
        (
            "The connection timed out. DeskLink will keep trying.",
            false,
        )
    } else if has(&[
        "(os error 104)",
        "connection reset",
        "(os error 32)",
        "broken pipe",
    ]) {
        (
            "The connection was interrupted. DeskLink will reconnect.",
            false,
        )
    } else if has(&[
        "certificate verify failed",
        "peer certificate",
        "bad certificate",
        "bad_certificate",
        "certificate unknown",
        "certificate required",
        "certificate has expired",
        "self-signed certificate",
        "unknown ca",
        "unknown_ca",
        "unable to get local issuer",
    ]) {
        (
            "This device's identity could not be checked. If DeskLink was reinstalled on it, \
             pair it again by scanning the QR code.",
            true,
        )
    } else if has(&[
        "handshake",
        "tls error",
        "tls alert",
        "ssl error",
        "ssl routines",
        "ssl handshake",
        "sslv3 alert",
        "unexpected eof",
        "unexpected end of file",
        "failed to fill whole buffer",
        "connection aborted",
        "connection closed",
        "early eof",
    ]) {
        (
            "The connection dropped while it was being set up. DeskLink will try again.",
            false,
        )
    } else if has(&[
        "failed to lookup",
        "name or service not known",
        "no such host",
        "temporary failure in name resolution",
        "could not resolve",
        "failed to resolve",
    ]) {
        (
            "DeskLink could not find the device on the network. It will keep looking.",
            false,
        )
    } else if has(&["(os error 13)", "(os error 1)", "permission denied"]) {
        (
            "DeskLink was not allowed to do that. Check its permissions.",
            false,
        )
    } else {
        let trimmed = match raw.rfind(" (os error ") {
            Some(at) if raw.ends_with(')') => &raw[..at],
            _ => raw,
        };
        // Text written for developers stays behind Details.
        if has_jargon(trimmed) {
            return (SOMETHING_WENT_WRONG.to_string(), false);
        }
        return (trimmed.to_string(), false);
    };
    (message.to_string(), lasting)
}

/// What the Home hero says about a connection error, and the technical text
/// for a "Details" disclosure when it differs. Everything shown on the hero
/// goes through here: nothing the system or a library said is shown as is.
pub(crate) fn hero_error_words(raw: &str) -> (String, Option<String>) {
    let (words, _) = friendly_error(raw);
    // The table found nothing: the text is the library's own. It stays out of
    // the hero (it is behind Details) unless it already reads as a sentence.
    let own = words == raw.trim()
        || raw
            .rfind(" (os error ")
            .is_some_and(|at| words == raw[..at]);
    let readable = own && !looks_technical(raw);
    if readable || !own {
        let details = (words != raw.trim()).then(|| raw.trim().to_string());
        return (words, details);
    }
    (
        "Something went wrong with the connection. DeskLink will try again.".to_string(),
        Some(raw.trim().to_string()),
    )
}

/// What an error says when its own words are for developers (they stay
/// behind Details).
const SOMETHING_WENT_WRONG: &str = "Something went wrong. Open Details to see more.";

/// Said where a "Copy command" button holds what to install: the package
/// names stay behind the button, the words stay plain.
pub(crate) const INSTALL_HINT: &str =
    "To install what is missing, copy the command and paste it into a terminal.";

/// What is said when a quick action goes to `device`: it is on its way, and the device has yet to answer.
pub(crate) fn sent_words(command: &DaemonCommand, device: &str) -> Option<String> {
    Some(match command {
        DaemonCommand::SendFindPhone(_) => format!("Asking {device} to ring"),
        DaemonCommand::SendLockRequest(_, true) => format!("Asking {device} to lock"),
        DaemonCommand::SendPing(_) => format!("Nudging {device}"),
        DaemonCommand::SendClipboard(_) => format!("Sending the clipboard to {device}"),
        _ => return None,
    })
}

/// "482913" → "482 913": two groups read aloud and compare more easily.
pub(crate) fn spaced_code(code: &str) -> String {
    let digits: Vec<char> = code.chars().collect();
    if digits.len() == 6 {
        format!(
            "{} {}",
            digits[..3].iter().collect::<String>(),
            digits[3..].iter().collect::<String>()
        )
    } else {
        code.to_string()
    }
}
