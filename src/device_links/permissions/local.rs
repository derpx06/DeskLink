//! This computer's own `desklink.permissions` report for one peer, built from
//! the per-peer settings it already keeps (what the settings report's
//! `features` say too, in the neutral names).

use crate::device_links::config::AppSettings;
use crate::device_links::packet::NetworkPacket;

use super::model::{Grant, Key, Reason, Report};

/// What the report needs besides [`AppSettings`]: state kept elsewhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Facts {
    /// "Allow terminal access" for the peer (the gate's own mirror).
    pub terminal_access: bool,
    /// The peer holds a remote-control grant on this computer.
    pub control_granted: bool,
    /// The desktop has a Do Not Disturb setting to share.
    pub dnd_available: bool,
}

impl Facts {
    /// The facts now, for `device_id`.
    pub fn now(device_id: &str) -> Self {
        Self {
            terminal_access: crate::device_links::config::terminal_access_allowed(device_id),
            control_granted: crate::device_links::config::remote_desktop_token(device_id).is_some(),
            dnd_available: crate::device_links::dnd::desk_state().is_some(),
        }
    }
}

/// What this computer allows `device_id` to do to it.
///
/// - `screen`: `ask`: a peer viewing this screen always meets the desktop
///   portal's own prompt, and nothing here remembers a standing yes.
/// - `control`: `on` while the person's approval is held (it ends when
///   DeskLink restarts or the device is unpaired), else `off`: the peer may
///   ask, and its request opens the portal's prompt here.
/// - `files`, `media`: `on` (a transfer asks at the receiving end; the
///   players are served to every paired peer).
/// - `contacts`, `calls`: `off`, blocked `not_supported`: this computer has
///   none to share.
/// - `dnd`: the person's switch, blocked `not_supported` when the desktop has
///   no Do Not Disturb setting.
/// - the rest: the person's per-peer switch.
pub fn report(settings: &AppSettings, device_id: &str, facts: Facts) -> Report {
    let mut report = Report::empty();
    let mut set = |key: Key, grant: Grant| {
        report.grants.insert(key, grant);
    };
    set(Key::Screen, Grant::Ask);
    set(Key::Control, Grant::from_bool(facts.control_granted));
    set(
        Key::Notifications,
        Grant::from_bool(settings.shows_notifications(device_id)),
    );
    set(
        Key::Clipboard,
        Grant::from_bool(settings.shares_clipboard_with(device_id)),
    );
    set(Key::Files, Grant::On);
    set(Key::Terminals, Grant::from_bool(facts.terminal_access));
    set(
        Key::Glide,
        Grant::from_bool(
            settings
                .glide
                .as_ref()
                .is_some_and(|glide| glide.device == device_id),
        ),
    );
    set(
        Key::Unlock,
        Grant::from_bool(settings.unlocks_from(device_id)),
    );
    set(
        Key::Photos,
        Grant::from_bool(settings.accepts_gallery_from(device_id)),
    );
    set(Key::Media, Grant::On);
    set(
        Key::Dnd,
        Grant::from_bool(settings.shares_dnd_with(device_id)),
    );
    set(
        Key::KeepAwake,
        Grant::from_bool(settings.lets_keep_awake(device_id)),
    );
    report.blocked.insert(Key::Contacts, Reason::NotSupported);
    report.blocked.insert(Key::Calls, Reason::NotSupported);
    if crate::device_links::caps::lacks(crate::core::caps::NO_UNLOCK_CAP) {
        report.blocked.insert(Key::Unlock, Reason::NotSupported);
    }
    if !facts.dnd_available {
        report.blocked.insert(Key::Dnd, Reason::NotSupported);
    }
    // Normalise (a blocked key reads off) and stamp the rev.
    let rev = report
        .to_packet()
        .get_str("rev")
        .unwrap_or_default()
        .to_string();
    report.rev = rev;
    report
}

/// Whether this computer refuses to show its screen to `device_id`: the
/// `screen` grant is `off` (or blocked). Today the report says `ask`, so a
/// viewer always meets the portal's prompt; this is where a standing `off`
/// would end the request before any prompt.
pub fn screen_refused(device_id: &str) -> bool {
    let report = report(
        &crate::device_links::config::app_settings(),
        device_id,
        Facts::now(device_id),
    );
    report
        .grants
        .get(&Key::Screen)
        .copied()
        .unwrap_or(Grant::Off)
        == Grant::Off
        || report.blocked.contains_key(&Key::Screen)
}

/// The `desklink.permissions` packet for `device_id`, from the settings now.
pub fn packet(device_id: &str) -> NetworkPacket {
    let mut packet = report(
        &crate::device_links::config::app_settings(),
        device_id,
        Facts::now(device_id),
    )
    .to_packet();
    super::health::add_to_packet(
        &mut packet,
        &super::health::Local::now(device_id),
        &crate::device_links::fix_ask::answers_for(device_id),
    );
    packet
}
