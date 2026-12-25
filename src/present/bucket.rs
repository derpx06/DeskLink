//! What a window says about the Bucket: its one sync line, how full it is, and what needs the person.

use super::files::size_words;
use crate::device_links::folders::{self, ItemState, PairView, Phase};
use crate::device_links::webrtc::transfer_board;

/// The question when the other device asked for a Bucket: its title, and what follows that device's name.
pub(crate) const ASKED: (&str, &str) = (
    "Turn on the Bucket?",
    "asked for a Bucket with this computer: what either of you puts in it shows up on both, and removing it removes it \
     from both.",
);
/// Said while the other device has not chosen its side yet.
pub(crate) const WAITING: &str =
    "Open DeskLink on the device and choose where its Bucket goes. You can add things here already.";

/// "A folder that is the same on this computer and Pixel 9": the Bucket's
/// one line (`UI-REDESIGN.md` 5.2).
pub(crate) fn one_liner(device: &str) -> String {
    format!("A folder that is the same on this computer and {device}.")
}

/// What the one sync line is made from.
pub(crate) struct Counts {
    pub(crate) total: usize,
    pub(crate) synced: usize,
    pub(crate) failed: usize,
    /// Every file still moving is paused.
    pub(crate) paused: bool,
}

/// The one overall sync line, and whether "last synced" may follow it (only
/// when idle): "Up to date", "Syncing 3 of 12", "Waiting for Pixel 9",
/// "Paused", "Sync problem: 2 files failed".
pub(crate) fn sync_status(
    connected: bool,
    phone: &str,
    phase: &Phase,
    counts: &Counts,
) -> (String, bool) {
    if !connected {
        return (format!("Waiting for {phone}"), false);
    }
    if counts.failed > 0 {
        let files = if counts.failed == 1 { "file" } else { "files" };
        return (
            format!("Sync problem: {} {files} failed", counts.failed),
            false,
        );
    }
    match phase {
        Phase::Syncing(_) if counts.paused => ("Paused".into(), false),
        Phase::Syncing(_) => (
            format!(
                "Syncing {} of {}",
                counts.synced.min(counts.total),
                counts.total
            ),
            false,
        ),
        Phase::Scanning => ("Checking\u{2026}".into(), false),
        Phase::Problem(_) => ("Sync problem".into(), false),
        _ => ("Up to date".into(), true),
    }
}

/// The numbers for [`sync_status`]; `paused`: every file still moving is paused.
pub(crate) fn counts(view: &PairView, paused: bool) -> Counts {
    let with = |state| view.items.iter().filter(|item| item.state == state).count();
    Counts {
        total: view.items.len(),
        synced: with(ItemState::Synced),
        failed: with(ItemState::Failed),
        paused,
    }
}

/// What the Bucket's size says: a warning from 8 GiB, "full" at 10 GiB, where
/// adding more is refused.
pub(crate) fn size_notice(bytes: u64) -> Option<(String, String)> {
    let limit = folders::limit();
    let words = folders::limit_words(limit);
    if bytes >= limit {
        Some((
            format!("The Bucket is full ({words})"),
            "Nothing more can be added until you remove something or raise the limit (\u{22EF} menu).".to_string(),
        ))
    } else if bytes > folders::warn_at(limit) {
        Some((
            "The Bucket is getting big".to_string(),
            format!(
                "{} of {words} — the device keeps a copy of everything in it.",
                size_words(bytes)
            ),
        ))
    } else {
        None
    }
}

/// What the button of a [`Problem`] does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fix {
    CreateFolder,
    EmptyOnPurpose,
}

impl Fix {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::CreateFolder => "Create folder",
            Self::EmptyOnPurpose => "It's empty on purpose",
        }
    }

    /// What to ask first: the question, what it means, and the button that says yes.
    pub(crate) fn question(self) -> Option<(&'static str, &'static str, &'static str)> {
        (self == Self::EmptyOnPurpose).then_some((
            "Empty the Bucket on the device too?",
            "Everything in it is removed from the device (to its trash).",
            "Empty it",
        ))
    }
}

/// Something about the Bucket that needs the person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Problem {
    pub(crate) title: String,
    pub(crate) detail: String,
    pub(crate) fix: Option<Fix>,
    /// Nothing is wrong yet.
    pub(crate) mild: bool,
}

pub(crate) fn problem(view: &PairView) -> Option<Problem> {
    let say = |title: &str, detail: &str| Problem {
        title: title.to_string(),
        detail: detail.to_string(),
        fix: None,
        mild: false,
    };
    Some(match &view.phase {
        Phase::EmptyHeld => Problem {
            fix: Some(Fix::EmptyOnPurpose),
            ..say(
                "The Bucket folder is empty here",
                "Is its drive connected? Nothing is deleted on the device until you say so.",
            )
        },
        Phase::Problem(problem) => Problem {
            fix: (problem == folders::FOLDER_MISSING).then_some(Fix::CreateFolder),
            ..say("Something needs a look", problem)
        },
        Phase::TooMany => say("The Bucket is full", "Only the first 10,000 items sync."),
        Phase::NotOnPhone => say(
            "Not set up on the device",
            "Turn on the Bucket in DeskLink on the device.",
        ),
        _ => match folders::held(&view.pair.device) {
            Some(folders::Held::Disk) => say(
                "Syncing is paused: this computer is low on disk space",
                "Free some space and it goes on by itself.",
            ),
            Some(_) => say(
                "Syncing is paused: the Bucket is full",
                "Remove something or raise the limit (\u{22EF} menu) and it goes on by itself.",
            ),
            None if transfer_board::waiting_for_space(&view.pair.device) => say(
                "The device has no space",
                "Syncing waits and goes on by itself once the device has room. Nothing is deleted.",
            ),
            None => {
                let (title, detail) = size_notice(view.bytes)?;
                Problem {
                    mild: true,
                    ..say(&title, &detail)
                }
            }
        },
    })
}
