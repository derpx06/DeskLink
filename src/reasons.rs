//! Whether a failure reads as plain words, and the end of a "Could not …" message made from it.

/// Words a person would not know. Shown text says "address", "network",
/// "connection" or the feature's name instead; the jargon test reads the
/// window's strings against the same lists.
const JARGON: [&str; 50] = [
    "webrtc",
    "sdp",
    "pty",
    "tls",
    "ssl",
    "certificate",
    "certificates",
    "payload",
    "handshake",
    "daemon",
    "portal",
    "gstreamer",
    "pipewire",
    "codec",
    "bitrate",
    "ssrc",
    "mime",
    "uri",
    "ip address",
    "socket",
    "packet",
    "packets",
    "protocol",
    "mdns",
    "udp",
    "tcp",
    "d bus",
    "dbus",
    "xdg",
    "stun",
    "peer",
    "backend",
    "json",
    "hostname",
    "subnet",
    "ipv4",
    "ipv6",
    "plugin",
    "plugins",
    "signaling",
    "handover",
    "logind",
    "mpris",
    "encoder",
    "decoder",
    "vp8",
    "h 264",
    "rtp",
    "uuid",
    "websocket",
];

/// Jargon that is a word only in capitals ("turn" and "ice" are English).
const JARGON_CAPS: [&str; 6] = ["ICE", "TURN", "LAN", "IP", "URL", "API"];

/// Whether `text` uses a word from [`JARGON`] or [`JARGON_CAPS`] (whole
/// words; "D-Bus" is "d bus", "H.264" is "h 264").
pub(crate) fn has_jargon(text: &str) -> bool {
    let words = |text: &str| {
        let spaced: String = text
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { ' ' })
            .collect();
        format!(
            " {} ",
            spaced.split_whitespace().collect::<Vec<_>>().join(" ")
        )
    };
    let lower = words(&text.to_lowercase());
    let cased = words(text);
    JARGON
        .iter()
        .any(|term| lower.contains(&format!(" {term} ")))
        || JARGON_CAPS
            .iter()
            .any(|term| cased.contains(&format!(" {term} ")))
}

/// The end of a "Could not …" message: ": <reason>" when the reason reads
/// as plain words, else "." (the reason is logged instead).
pub(crate) fn because(error: &str) -> String {
    let error = error.trim();
    if error.is_empty() || looks_technical(error) || has_jargon(error) {
        eprintln!("[UI] Not shown to the user: {error}");
        ".".to_string()
    } else {
        format!(": {error}")
    }
}

/// Text a person would not write: library names, error codes, paths.
pub(crate) fn looks_technical(text: &str) -> bool {
    let lower = text.to_lowercase();
    text.contains("::")
        || text.contains(": ")
            && ["error", "failed", "errno", "code", "os error"]
                .iter()
                .any(|word| lower.contains(word))
        || lower.contains("os error")
        || lower.contains("panicked")
        || text.contains('/') && text.contains(".rs")
}
