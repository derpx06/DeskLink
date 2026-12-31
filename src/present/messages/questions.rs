//! What a device brings that the person has to agree to first, in a window. The safe answer is always the easy one.

use super::{Arg, Deed};
use crate::device_links::webrtc::capture::Wifi;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub(crate) struct Question {
    /// While one is on show, the same one again is not asked.
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) words: String,
    pub(crate) yes: &'static str,
    pub(crate) no: &'static str,
    pub(crate) deed: Deed,
    /// What a no does, where somebody waits for it.
    pub(crate) refusal: Option<Deed>,
}

fn deed(action: &'static str, args: impl IntoIterator<Item = Arg>) -> Deed {
    Deed {
        action,
        args: args.into_iter().collect(),
    }
}

fn link_kind_words(url: &str) -> &'static str {
    match url
        .split_once(':')
        .map(|(scheme, _)| scheme.to_ascii_lowercase())
        .as_deref()
    {
        Some("mailto") => "an email link",
        Some("sms") => "a text message link",
        Some("geo") => "a map location",
        Some("tel") => "a device number link",
        _ => "a link",
    }
}

/// `device` wants to open `url` here, which is not a web page. One at a time: a device cannot pile them up.
pub(crate) fn open_link(device: &str, url: &str) -> Question {
    Question {
        id: "link".into(),
        title: format!("Open {} from {device}?", link_kind_words(url)),
        words: url.chars().take(200).collect(),
        yes: "Open",
        no: "Cancel",
        deed: deed("open-link", [url.into()]),
        refusal: None,
    }
}

/// A paired device offered another one: who, by whom, and what a yes does and does not do. Nothing is paired by the
/// offer, only by this answer and the pinned handshake after it.
pub(crate) fn connect(nonce: &str, introducer: &str, name: &str) -> Question {
    let by = match introducer {
        "" => "A paired device",
        name => name,
    };
    Question {
        id: format!("introduction-{nonce}"),
        title: format!("Connect to {name}?"),
        words: format!(
            "{by} offered {name}. Connecting pairs this computer with it; it can use only what you then allow."
        ),
        yes: "Connect",
        no: "Decline",
        deed: deed("introduction", [nonce.into(), true.into()]),
        refusal: Some(deed("introduction", [nonce.into(), false.into()])),
    }
}

/// A device scanned a Wi-Fi code for this computer. The password stays out of the question.
/// (The Linux window still asks with its own card, `window::notices`.)
#[cfg_attr(target_os = "linux", allow(dead_code))]
pub(crate) fn join(network: &Wifi) -> Question {
    Question {
        id: "wifi".into(),
        title: format!("Join “{}”?", network.ssid),
        words: "Your device scanned this Wi-Fi network. It may drop off DeskLink if this computer changes network."
            .into(),
        yes: "Join",
        no: "Not now",
        deed: deed("join-wifi", [(&network.ssid).into()]),
        refusal: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_names_what_it_is_and_never_a_password() {
        assert_eq!(
            open_link("Pixel 9", "MAILTO:a@b.c").title,
            "Open an email link from Pixel 9?"
        );
        assert_eq!(open_link("Pixel 9", &"x".repeat(900)).words.len(), 200);
        assert!(connect("n", "", "Pad")
            .words
            .starts_with("A paired device offered Pad."));
        assert!(connect("n", "Pixel 9", "Pad").refusal.is_some());
        let network = Wifi {
            ssid: "Home".into(),
            security: "WPA".into(),
            password: "correct horse".into(),
            hidden: false,
        };
        assert!(!format!("{:?}", join(&network)).contains("horse"));
    }
}
