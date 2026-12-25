//! What a device, a state or an error is *called*, for every window: the Linux app's, and the native windows on the
//! engine. Words and rules only: nothing here draws, so nothing here may import GTK (`readiness_guards`).

pub(crate) mod bucket;
pub(crate) mod calls;
pub(crate) mod contacts;
pub(crate) mod files;
mod home;
mod link;
pub(crate) mod messages;
pub(crate) mod needs;
pub(crate) mod notes;
pub(crate) mod notifications;
pub(crate) mod progress;
pub(crate) mod terminals;
pub(crate) mod tray;
pub(crate) mod unsaved;
pub(crate) mod when;
mod words;

#[cfg(test)]
pub(crate) use crate::peer_words::device_kind;
pub(crate) use crate::peer_words::{device_type_icon, device_type_label};
pub(crate) use home::{battery_line, phone_away, subtitle, title_words};
pub(crate) use link::{
    link_bars, reinstalled_words, rtt_chip, session_line, status_words, LinkState, Presentation,
    RttQuality, Status,
};
pub(crate) use words::*;
