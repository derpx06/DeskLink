//! The words for "the other device". Every paired device is an equal
//! (`docs/ANY-TO-ANY.md`), so text names the peer, and only falls back to a
//! kind word when it has no name. Text about a device in general says
//! "device". Pure text; std only.

/// The noun for a device kind (the identity packet's `deviceType`):
/// "phone", "tablet", "TV", "computer" (laptop and desktop), else "device".
pub(crate) fn peer_noun(device_type: &str) -> &'static str {
    match device_type.to_lowercase().as_str() {
        "phone" | "smartphone" => "phone",
        "tablet" => "tablet",
        "tv" | "television" => "TV",
        "laptop" | "desktop" => "computer",
        _ => "device",
    }
}

/// "your phone", "your tablet", "your computer", "your device".
pub(crate) fn peer_possessive(device_type: &str) -> String {
    format!("your {}", peer_noun(device_type))
}

/// What to call a peer in a sentence: its name, or "your <kind>" while it has none.
pub(crate) fn peer_label(name: &str, device_type: &str) -> String {
    let name = name.trim();
    if name.is_empty() {
        peer_possessive(device_type)
    } else {
        name.to_string()
    }
}

/// A device's glyph and the word for it, from the identity packet's type
/// ("phone", "tablet", "tv", "laptop", "desktop"). The glyphs are bundled in
/// the app's resources, so every distribution shows the same distinct ones.
pub(crate) fn device_kind(device_type: &str) -> (&'static str, &'static str) {
    match device_type.to_lowercase().as_str() {
        "phone" | "smartphone" => ("desklink-device-phone-symbolic", "Phone"),
        "tablet" => ("desklink-device-tablet-symbolic", "Tablet"),
        "tv" | "television" => ("desklink-device-tv-symbolic", "TV"),
        "laptop" => ("desklink-device-laptop-symbolic", "Laptop"),
        "desktop" => ("desklink-device-desktop-symbolic", "Computer"),
        _ => ("desklink-device-generic-symbolic", "Device"),
    }
}

pub(crate) fn device_type_icon(device_type: &str) -> &'static str {
    device_kind(device_type).0
}

/// "phone" → "Phone", "tv" → "TV".
pub(crate) fn device_type_label(device_type: &str) -> String {
    device_kind(device_type).1.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_read_naturally_for_phones_and_computers() {
        assert_eq!(peer_noun("phone"), "phone");
        assert_eq!(peer_noun("Tablet"), "tablet");
        assert_eq!(peer_noun("laptop"), "computer");
        assert_eq!(peer_noun("desktop"), "computer");
        assert_eq!(peer_noun("toaster"), "device");
        assert_eq!(peer_possessive("desktop"), "your computer");
        assert_eq!(peer_possessive("phone"), "your phone");
    }

    #[test]
    fn a_name_wins_and_the_kind_is_the_fallback() {
        assert_eq!(peer_label("Pixel 9", "phone"), "Pixel 9");
        assert_eq!(peer_label("Work laptop", "laptop"), "Work laptop");
        assert_eq!(peer_label("  ", "tablet"), "your tablet");
    }

    /// Every paired device is an equal: production text must not call a
    /// peer "the phone" unless it is literally about a phone. The files below
    /// are about phone-only features (calls, contacts, the phone's own
    /// buttons, shared glossary and wire-pinned words) and the strings are
    /// the literal-truth leftovers; anything else with a generic "the phone",
    /// "your phone", "a phone", "phones" fails here: say the peer's name,
    /// `peer_noun`, or "device".
    #[cfg(target_os = "linux")]
    #[test]
    fn production_text_does_not_assume_a_peer_is_a_phone() {
        const FILES: &[&str] = &[
            "window/calls.rs",
            "window/dialpad.rs",
            "window/contacts.rs",
            "device_links/calls.rs",
            "device_links/asks.rs",
            "send_to.rs",
            "shared_fixtures.rs",
            "send_to/file_manager.rs",
            "window/onboarding/steps.rs",
            "present/updates/mod.rs",
            "present/about.rs",
            "present/sending.rs",
            "present/link.rs",
            "present/calls.rs",
            "present/contacts.rs",
            "remote_control.rs",
            "shell_dbus/extension.rs",
            "shell_dbus/model.rs",
        ];
        const STRINGS: &[&str] = &[
            // Pairing and the away card speak of the phone: the app being
            // installed and scanned is the phone's (the board's copy).
            "Open DeskLink on your phone",
            "Get the phone app",
            "turn on again when the phone is back",
            "lets a phone act without your say",
            "Your |phone",
            "Scan this with |your phone",
            "Scan this with\\n|your phone",
            "Can't reach |this phone",
            "open on the phone. We keep trying",
            "Applies to every paired phone. Answer or decline",
            "Applies to every paired phone. This computer's players",
            "No phone is connected to make the call.",
            "Could not attach the phone's sound",
            "The phone's DeskLink cannot play sound yet",
            "no receiver report from the phone",
            "The phone did not negotiate H.264",
            "send me the phone's screen",
            "Some phones turn the service off",
            "DeskLink: microphone to the phone",
            "S4b: the phone's older",
            "Call with the phone, after asking",
            "On the \
                   phone, turn off battery limits",
            "from the phone's camera",
            "use the phone as its",
            "On your phone: touch and hold",
            "no phone paired",
            "paired phones known",
            "no phones",
            "no phone",
        ];
        let mut found = Vec::new();
        // The core crate holds protocol wording too (file and terminal errors).
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut stack = vec![manifest.join("src"), manifest.join("core/src")];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
                // Relative to the source root it sits in, so a checkout whose own
                // folder is called `src` reads the same.
                let rel = [manifest.join("src"), manifest.join("core/src")]
                    .iter()
                    .find_map(|root| path.strip_prefix(root).ok())
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .to_string();
                if path.extension().is_none_or(|e| e != "rs")
                    || crate::source_scan::is_test_file(&path)
                    || rel == "peer_words.rs"
                    || FILES.contains(&rel.as_str())
                {
                    continue;
                }
                let text = crate::source_scan::production(&std::fs::read_to_string(&path).unwrap());
                for (n, line) in text.lines().enumerate() {
                    let code = line.trim_start();
                    if code.starts_with("//")
                        || ["println!", "log::", "debug_log!", "assert", "panic!"]
                            .iter()
                            .any(|m| line.contains(m))
                    {
                        continue;
                    }
                    for literal in line
                        .split('"')
                        .skip(1)
                        .step_by(2)
                        .filter(|l| !l.starts_with('['))
                    {
                        let lower = literal.to_lowercase();
                        let words: Vec<&str> = lower
                            .split(|c: char| !(c.is_alphanumeric() || c == '\''))
                            .filter(|w| !w.is_empty())
                            .collect();
                        let generic = words.iter().enumerate().any(|(i, w)| {
                            *w == "phones"
                                || (*w == "phone"
                                    && i > 0
                                    && [
                                        "the", "your", "a", "this", "that", "another", "every",
                                        "no",
                                    ]
                                    .contains(&words[i - 1]))
                                || *w == "phone's"
                                    && i > 0
                                    && ["the", "your", "this"].contains(&words[i - 1])
                        });
                        if generic && !STRINGS.iter().any(|s| literal.contains(s)) {
                            found.push(format!("{rel}:{}: {literal}", n + 1));
                        }
                    }
                }
            }
        }
        assert!(
            found.is_empty(),
            "a peer is not always a phone:\n{}",
            found.join("\n")
        );
    }
}
