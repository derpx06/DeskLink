//! What the Terminals page says of the shared terminals, and the colours one is drawn in. No GTK in here.

use crate::device_links::device::DeviceView;
use crate::device_links::pty::registry::SessionInfo;
use crate::present::Status;
use crate::terminal_previews::{display_title, started};

/// The small prompt Hand off shows with no open terminal: (heading, body,
/// button).
pub(crate) fn no_terminal_words(phone: &str) -> (&'static str, String, &'static str) {
    (
        "No terminal to hand off",
        format!("Start one now? This computer locks, and a tap on {phone} opens it there."),
        "Start one",
    )
}

/// What a terminal's state says, in words and as a status (a shape and a
/// colour, never colour alone). One list for both apps: the phone's pill
/// uses the same five phrases.
///
/// A program that finished is "Ended" (exit 0) or "Exited (n)"; one that is
/// waiting at a prompt for the person says so first; otherwise who has it
/// open. `phone` is the selected phone's name.
pub(crate) fn status_for(
    exit_status: Option<u32>,
    waiting: bool,
    open_here: bool,
    open_elsewhere: bool,
    phone: &str,
) -> (Status, String) {
    match exit_status {
        Some(0) => (Status::Idle, "Ended".to_string()),
        Some(status) => (Status::Err, format!("Exited ({status})")),
        None if waiting => (Status::Warn, "Waiting for your input".to_string()),
        None if open_here => (Status::Live, format!("Open on {phone}")),
        None if open_elsewhere => (Status::Live, "Open on another device".to_string()),
        None => (Status::Idle, "Only on this computer".to_string()),
    }
}

/// A row's one line of output: the last line of what the program printed
/// (a shell's bare prompt under it is skipped, it says nothing), tabs and runs
/// of spaces squeezed; the prompt itself when that is all there is; or the
/// words for a session that printed nothing.
pub(crate) fn preview_line(lines: &[String]) -> String {
    let squeezed: Vec<String> = lines
        .iter()
        .rev()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|line| !line.is_empty())
        .collect();
    squeezed
        .iter()
        .find(|line| !line.ends_with(['$', '#', '%', '>', '\u{276f}', '\u{279c}']))
        .or_else(|| squeezed.first())
        .cloned()
        .unwrap_or_else(|| "No output yet".to_string())
}

/// The tint of a card's terminal tile: blue while a phone has it, amber when it
/// waits for the person, pink when it failed, grey when it ended, green when
/// it runs only here. Never the only sign of the state: the pill says it.
pub(crate) fn tile_tint(exit_status: Option<u32>, status: Status) -> &'static str {
    match (exit_status, status) {
        (Some(0), _) => "grey",
        (Some(_), _) => "pink",
        (None, Status::Warn) => "amber",
        (None, Status::Live) => "blue",
        _ => "green",
    }
}

/// What a screen reader hears of a card: "Terminal Shell, only on this
/// computer, last output: ls".
pub(crate) fn card_label(title: &str, state: &str, line: &str) -> String {
    let mut chars = state.chars();
    let state = chars
        .next()
        .map(|first| first.to_lowercase().chain(chars).collect::<String>())
        .unwrap_or_default();
    format!("Terminal {title}, {state}, last output: {line}")
}

/// Whether a session's name matches the search words (case-insensitively,
/// by what the row shows or the raw shell name).
pub(crate) fn matches_query(title: &str, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    query.is_empty()
        || display_title(title).to_lowercase().contains(&query)
        || title.to_lowercase().contains(&query)
}

/// The size the bar says: "132 × 36" (columns by rows), and whose it is when
/// a phone holds the size claim (typing at the desk takes it back): that
/// phone's name, or "a device" when it is not a known one.
pub(crate) fn size_words(info: &SessionInfo, known: &[(String, String)]) -> String {
    let size = crate::bidi::ltr_run(&format!("{} \u{d7} {}", info.cols, info.rows));
    if !info.phone_size {
        return size;
    }
    let holder = info
        .phone_holder
        .as_ref()
        .and_then(|id| known.iter().find(|(known, _)| known == id))
        .map_or("a device", |(_, name)| name.as_str());
    format!("{size} \u{b7} set by {holder}")
}

/// Where a session was started, for its card.
pub(crate) fn origin(info: &SessionInfo) -> String {
    match (&info.cwd, started(&info.id)) {
        (Some(folder), Some(at)) => format!("Started {at} \u{b7} {folder}"),
        (Some(folder), None) => folder.clone(),
        (None, Some(at)) => format!("Started {at}"),
        (None, None) => "This computer".to_string(),
    }
}

/// Who shares the open terminal and who holds its size. `attached` are the devices that have it open, `known` every
/// device's id and name.
pub(crate) fn foot(
    info: &SessionInfo,
    attached: &[String],
    device: &DeviceView,
    known: &[(String, String)],
) -> String {
    if attached.is_empty() {
        return "Only on this computer".to_string();
    }
    // The device shown, when it is one of them; else whichever has it open.
    let who = if attached.contains(&device.id) {
        &device.name
    } else {
        (known.iter())
            .find(|(id, _)| attached.contains(id))
            .map_or("another device", |(_, name)| name)
    };
    let holder = if info.phone_size {
        "phone holds the size"
    } else {
        "this computer holds the size"
    };
    format!("Shared with {who} \u{b7} {holder}")
}

/// Why `device` cannot open these terminals.
pub(crate) struct NoAccess {
    pub(crate) title: String,
    pub(crate) words: &'static str,
    /// There is a switch for it; a computer has no terminal of its own to open them in yet.
    pub(crate) can_allow: bool,
}

pub(crate) fn no_access(device: &DeviceView) -> Option<NoAccess> {
    if device.terminal_access {
        return None;
    }
    let can_allow = !device.lacks("terminal.client");
    Some(NoAccess {
        title: if can_allow {
            format!("Terminal access is off for {}", device.name)
        } else {
            format!("Terminals are not available on {}", device.name)
        },
        words: if can_allow {
            "Turn it on under Privacy and security to open these on the device."
        } else {
            "The other computer cannot open these yet."
        },
        can_allow,
    })
}

/// The line under the list.
pub(crate) fn note(device: &DeviceView) -> String {
    let on_phone = if device.terminal_access {
        format!(" To use one on {} too, turn on Public in it.", device.name)
    } else {
        String::new()
    };
    format!("Terminals keep running after you close this window.{on_phone}")
}

/// What the session's terminal has to say once its attach client is gone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Ended {
    /// The program in the session exited (`None`: it is already gone).
    Finished(Option<u32>),
    /// The session runs on, but this view's client stopped.
    Disconnected,
    /// The client could not be started at all.
    CouldNotStart,
}

/// Windows does not tell which folder a program was in.
const AGAIN: &str = if cfg!(windows) {
    "Restart opens a new terminal."
} else {
    "Restart opens a new terminal in the same folder."
};

impl Ended {
    /// The ended state's headline and its explanation.
    pub(crate) fn words(&self) -> (String, &'static str) {
        match self {
            Self::Finished(Some(status)) => (
                format!("Session ended (exit {status})"),
                AGAIN,
            ),
            Self::Finished(None) => (
                "Session ended".to_string(),
                AGAIN,
            ),
            Self::Disconnected => (
                "Disconnected".to_string(),
                "The terminal is still running. Restart connects to it again.",
            ),
            Self::CouldNotStart => (
                "Could not open".to_string(),
                "DeskLink could not start the terminal here. Try Restart, or Open in terminal window.",
            ),
        }
    }
}

/// Why the client exited, from what the registry says of the session now.
pub(crate) fn ended(session: Option<&SessionInfo>) -> Ended {
    match session {
        None => Ended::Finished(None),
        Some(info) => match info.exit_status {
            Some(status) => Ended::Finished(Some(status)),
            None => Ended::Disconnected,
        },
    }
}

/// The DeskLink terminal colours: the phone's `TerminalPalette`.
pub(crate) const BACKGROUND: &str = "#0e0f11";
pub(crate) const FOREGROUND: &str = "#d9dbe0";
pub(crate) const CURSOR: &str = "#ff7a62";
pub(crate) const PALETTE: [&str; 16] = [
    "#2a2e37", "#ff6b6b", "#34d1a0", "#ffc24d", "#6e8cff", "#c394e8", "#5cc8d6", "#c7cbd3",
    "#5c6370", "#ff8787", "#5fe0b8", "#ffd47a", "#93a9ff", "#d2acf0", "#86d9e3", "#f2f3f5",
];

#[cfg(test)]
mod tests {
    use super::*;

    /// The words of a terminal's state, literally: the one list both apps say.
    #[test]
    fn a_terminals_state_has_the_one_set_of_words() {
        let phone = "Pixel 9";
        let words = |exit, waiting, here, elsewhere| {
            let (status, words) = status_for(exit, waiting, here, elsewhere, phone);
            (status.class(), words)
        };
        assert_eq!(
            words(None, false, true, false),
            ("live", "Open on Pixel 9".into())
        );
        assert_eq!(
            words(None, false, false, true),
            ("live", "Open on another device".into())
        );
        assert_eq!(
            words(None, false, false, false),
            ("idle", "Only on this computer".into())
        );
        assert_eq!(
            words(None, true, true, false),
            ("warn", "Waiting for your input".into()),
            "a prompt that needs the person comes before who has it open"
        );
        assert_eq!(words(Some(0), false, true, false), ("idle", "Ended".into()));
        assert_eq!(
            words(Some(2), true, false, false),
            ("err", "Exited (2)".into())
        );
    }

    /// A row's one line is the last line with something on it, squeezed.
    #[test]
    fn a_row_shows_the_last_line_with_words_on_it() {
        let lines = |all: &[&str]| all.iter().map(|l| l.to_string()).collect::<Vec<_>>();
        assert_eq!(
            preview_line(&lines(&[
                "a",
                "  test result:\tok.   1981 passed ",
                "",
                "  "
            ])),
            "test result: ok. 1981 passed"
        );
        assert_eq!(
            preview_line(&lines(&["echo hi", "hi", "[root@host ~]# ", ""])),
            "hi",
            "a bare prompt under the output says nothing"
        );
        assert_eq!(
            preview_line(&lines(&["", "[root@host ~]#"])),
            "[root@host ~]#",
            "a screen that is only a prompt shows it"
        );
        assert_eq!(preview_line(&lines(&["", " "])), "No output yet");
        assert_eq!(preview_line(&[]), "No output yet");
    }

    #[test]
    fn the_search_matches_the_shown_name_or_the_shell() {
        assert!(matches_query("-bash", ""));
        assert!(matches_query("-bash", "  BASH "));
        assert!(matches_query("claude", "cla"));
        assert!(!matches_query("-bash", "zsh"));
    }

    fn session(cols: u16) -> SessionInfo {
        SessionInfo {
            id: "t1".into(),
            title: "-bash".into(),
            rows: 37,
            cols,
            exit_status: None,
            desk_window: false,
            phone_size: false,
            phone_holder: None,
            cwd: Some("~".into()),
            started_at: 0,
            shell: Some("bash".into()),
        }
    }
    #[test]
    fn the_bar_names_the_phone_that_holds_the_size_not_the_one_on_screen() {
        let phones = [
            ("a".to_string(), "Pixel 9".to_string()),
            ("b".to_string(), "Galaxy".to_string()),
        ];
        let mut info = session(132);
        info.rows = 36;
        assert_eq!(size_words(&info, &phones), "132 \u{d7} 36");
        info.phone_size = true;
        info.phone_holder = Some("b".into());
        assert_eq!(
            size_words(&info, &phones),
            "132 \u{d7} 36 \u{b7} set by Galaxy"
        );
        info.phone_holder = Some("a".into());
        assert_eq!(
            size_words(&info, &phones),
            "132 \u{d7} 36 \u{b7} set by Pixel 9"
        );
        info.phone_holder = Some("gone".into());
        assert_eq!(
            size_words(&info, &phones),
            "132 \u{d7} 36 \u{b7} set by a device"
        );
        info.phone_holder = None;
        assert_eq!(
            size_words(&info, &[]),
            "132 \u{d7} 36 \u{b7} set by a device"
        );
    }
}
