//! The desk engine without the Linux window. The modules below are the Linux app's own files
//! (`../../src`), so a fix there is a fix here. What differs per system is in `os/<system>/`:
//! a new system adds one folder with the same names, and nothing else changes.
#![allow(dead_code, unused_imports)] // the Linux window uses more of the engine than the C interface does

macro_rules! debug_log {
    ($($arg:tt)*) => {
        if $crate::debug_logging() {
            eprintln!($($arg)*);
        }
    };
}

pub(crate) use desklink_core as core;
#[cfg(test)]
pub(crate) use desklink_core::source_scan;
#[cfg(all(test, unix))]
#[path = "../../src/test_privileges.rs"]
mod test_privileges;

#[path = "../../src/bidi.rs"]
mod bidi;
#[path = "../../src/config.rs"]
mod config;
#[path = "../../src/device_links/mod.rs"]
mod device_links;
#[path = "../../src/image_limits.rs"]
mod image_limits;
#[path = "../../src/notice_text.rs"]
mod notice_text;
#[path = "../../src/peer_words.rs"]
mod peer_words;
#[path = "../../src/platform/mod.rs"]
mod platform;
#[path = "../../src/present/mod.rs"]
mod present;
#[path = "../../src/protocol/mod.rs"]
mod protocol;

#[path = "../../src/reasons.rs"]
mod reasons;
#[path = "../../src/sys/mod.rs"]
mod sys;
#[path = "../../src/terminal_previews.rs"]
mod terminal_previews;
#[path = "../../src/terminal_spans.rs"]
mod terminal_spans;
#[path = "../../src/ticker.rs"]
mod ticker;
#[path = "../../src/viewer/mod.rs"]
mod viewer;

#[path = "../../src/window/ui_kit/accent.rs"]
mod accent;
#[path = "../../src/window/ui_kit/tokens.rs"]
mod tokens;
/// The colours are data; they live with the Linux window, which was first.
mod window {
    pub(crate) mod ui_kit {
        pub(crate) use crate::{accent, tokens};
    }
}

mod api;
mod bucket;
mod clips;
mod files;
mod messages;
mod notes;
mod notices;
mod os;
mod people;
mod state;
mod terminals;
pub(crate) use os::{autostart, desktop_env, dnd_desktop, wifi};

pub(crate) fn debug_logging() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        cfg!(debug_assertions) || std::env::var("DESKLINK_DEBUG").as_deref() == Ok("1")
    })
}

pub(crate) fn startup(stage: &str) {
    debug_log!("[Startup] {stage}");
}

/// Runs `body`; a panic becomes a logged error and `fallback`. Nothing may unwind into C.
pub(crate) fn guard<T>(what: &str, fallback: T, body: impl FnOnce() -> T) -> T {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(body)).unwrap_or_else(|_| {
        eprintln!("[Engine] {what} failed inside; carried on");
        fallback
    })
}
