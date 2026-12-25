//! What a device, a state or an error is *called*, for every window: the Linux app's, and the native windows on the
//! engine. Words and rules only: nothing here draws, so nothing here may import GTK (`readiness_guards`).

pub(crate) mod about;
pub(crate) mod bucket;
pub(crate) mod calls;
pub(crate) mod capture;
pub(crate) mod contacts;
pub(crate) mod files;
pub(crate) mod find;
pub(crate) mod glide;
pub(crate) mod guide;
pub(crate) mod history;
mod home;
mod link;
pub(crate) mod links;
pub(crate) mod messages;
pub(crate) mod needs;
pub(crate) mod notes;
pub(crate) mod notifications;
pub(crate) mod progress;
pub(crate) mod sending;
pub(crate) mod settings;
pub(crate) mod terminals;
pub(crate) mod tray;
pub(crate) mod unsaved;
pub(crate) mod updates;
pub(crate) mod when;
mod words;
pub(crate) mod your_devices;

#[cfg(test)]
pub(crate) use crate::peer_words::device_kind;
pub(crate) use crate::peer_words::{device_type_icon, device_type_label};
pub(crate) use home::{battery_line, phone_away, subtitle, title_words};
pub(crate) use link::{
    link_bars, rtt_chip, session_line, sound_is_on, status_words, unavailable_reason, LinkState,
    Presentation, RttQuality, Status,
};
pub(crate) use words::*;
