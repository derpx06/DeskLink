//! The neutral permission vocabulary and the `desklink.permissions` packet.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::device_links::packet::{NetworkPacket, PACKET_TYPE_PERMISSIONS};
use crate::device_links::sync::MAX_REV_CHARS;

/// Most entries a peer's `grants` or `blocked` may hold: far above the 14
/// keys, so a longer one is not this protocol.
pub const MAX_ENTRIES: usize = 64;

/// What a peer may be allowed to do to a device (the neutral names).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Key {
    Screen,
    Control,
    Notifications,
    Clipboard,
    Files,
    Terminals,
    Glide,
    Unlock,
    Photos,
    Contacts,
    Calls,
    Media,
    Dnd,
    KeepAwake,
}

impl Key {
    /// Every key, in the fixture's order.
    pub const ALL: [Key; 14] = [
        Key::Screen,
        Key::Control,
        Key::Notifications,
        Key::Clipboard,
        Key::Files,
        Key::Terminals,
        Key::Glide,
        Key::Unlock,
        Key::Photos,
        Key::Contacts,
        Key::Calls,
        Key::Media,
        Key::Dnd,
        Key::KeepAwake,
    ];

    /// The key's name on the wire.
    pub fn wire(self) -> &'static str {
        match self {
            Key::Screen => "screen",
            Key::Control => "control",
            Key::Notifications => "notifications",
            Key::Clipboard => "clipboard",
            Key::Files => "files",
            Key::Terminals => "terminals",
            Key::Glide => "glide",
            Key::Unlock => "unlock",
            Key::Photos => "photos",
            Key::Contacts => "contacts",
            Key::Calls => "calls",
            Key::Media => "media",
            Key::Dnd => "dnd",
            Key::KeepAwake => "keepAwake",
        }
    }

    /// The key named `name` on the wire; `None` for an unknown one.
    pub fn from_wire(name: &str) -> Option<Key> {
        Key::ALL.into_iter().find(|key| key.wire() == name)
    }

    /// The neutral key a legacy `asks.json` / `desklink.settings` key stands
    /// for (`legacyToNeutral`); `None` for a key that is not a permission.
    /// A neutral name maps to itself where it is also the legacy name.
    pub fn from_legacy(name: &str) -> Option<Key> {
        Some(match name {
            "glide" => Key::Glide,
            "contacts" => Key::Contacts,
            "notifications" => Key::Notifications,
            "calls" => Key::Calls,
            "media" => Key::Media,
            "photos" | "galleryAccepted" => Key::Photos,
            "dnd" | "dndSync" => Key::Dnd,
            "clipboard" => Key::Clipboard,
            "control" => Key::Control,
            "terminalAccess" => Key::Terminals,
            "unlockNearby" => Key::Unlock,
            "keepAwakeAllowed" => Key::KeepAwake,
            _ => return None,
        })
    }
}

/// What a device lets a peer do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Grant {
    /// Allowed now.
    On,
    /// Not allowed; the peer may ask.
    Off,
    /// Each use prompts the person on that device.
    Ask,
}

impl Grant {
    pub fn wire(self) -> &'static str {
        match self {
            Grant::On => "on",
            Grant::Off => "off",
            Grant::Ask => "ask",
        }
    }

    pub fn from_wire(name: &str) -> Option<Grant> {
        match name {
            "on" => Some(Grant::On),
            "off" => Some(Grant::Off),
            "ask" => Some(Grant::Ask),
            _ => None,
        }
    }

    pub fn from_bool(on: bool) -> Grant {
        if on {
            Grant::On
        } else {
            Grant::Off
        }
    }
}

/// Why a key cannot be used now (a closed set).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    AccessibilityOff,
    OsPermissionMissing,
    Locked,
    NotSupported,
    NeedsUserPresent,
}

impl Reason {
    pub const ALL: [Reason; 5] = [
        Reason::AccessibilityOff,
        Reason::OsPermissionMissing,
        Reason::Locked,
        Reason::NotSupported,
        Reason::NeedsUserPresent,
    ];

    pub fn wire(self) -> &'static str {
        match self {
            Reason::AccessibilityOff => "accessibility_off",
            Reason::OsPermissionMissing => "os_permission_missing",
            Reason::Locked => "locked",
            Reason::NotSupported => "not_supported",
            Reason::NeedsUserPresent => "needs_user_present",
        }
    }

    pub fn from_wire(name: &str) -> Option<Reason> {
        Reason::ALL.into_iter().find(|reason| reason.wire() == name)
    }

    /// The reason in a line about `name`'s device (a tooltip).
    pub fn words_for_peer(self, name: &str) -> String {
        match self {
            Reason::AccessibilityOff => format!("Accessibility is off on {name}"),
            Reason::OsPermissionMissing => {
                format!("{name} hasn't given DeskLink the permission this needs")
            }
            Reason::Locked => format!("{name} is locked"),
            Reason::NotSupported => format!("{name}'s DeskLink can't do this yet"),
            Reason::NeedsUserPresent => format!("Someone needs to be at {name} to allow this"),
        }
    }

    /// The reason in a line about this computer.
    pub fn words_here(self) -> &'static str {
        match self {
            Reason::AccessibilityOff => "Accessibility is off on this computer",
            Reason::OsPermissionMissing => {
                "This computer hasn't given DeskLink the permission this needs"
            }
            Reason::Locked => "This computer is locked",
            Reason::NotSupported => "This computer can't do this",
            Reason::NeedsUserPresent => "Someone needs to be at this computer to allow this",
        }
    }
}

/// One side's permissions report, as the receiver reads it: every key has a
/// grant (missing keys read `off`, a blocked key reads `off`), and the keys
/// with a reason are in `blocked`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub rev: String,
    pub grants: BTreeMap<Key, Grant>,
    pub blocked: BTreeMap<Key, Reason>,
}

impl Report {
    /// A report with every key off and nothing blocked, no rev yet.
    pub fn empty() -> Self {
        Self {
            rev: String::new(),
            grants: Key::ALL.into_iter().map(|key| (key, Grant::Off)).collect(),
            blocked: BTreeMap::new(),
        }
    }

    /// What the report grants for `key` (a blocked key reads off).
    pub fn grant(&self, key: Key) -> Grant {
        if self.blocked.contains_key(&key) {
            return Grant::Off;
        }
        self.grants.get(&key).copied().unwrap_or(Grant::Off)
    }

    /// Why `key` is blocked, if it is.
    pub fn blocked(&self, key: Key) -> Option<Reason> {
        self.blocked.get(&key).copied()
    }

    /// The packet for this report: every key under `grants` (a blocked one
    /// as `off`), only blocked keys under `blocked`, and a `rev` that is a
    /// digest of that content, so it changes exactly when the content does.
    pub fn to_packet(&self) -> NetworkPacket {
        let mut grants = Map::new();
        for key in Key::ALL {
            grants.insert(key.wire().into(), self.grant(key).wire().into());
        }
        let mut blocked = Map::new();
        for key in Key::ALL {
            if let Some(reason) = self.blocked(key) {
                blocked.insert(key.wire().into(), reason.wire().into());
            }
        }
        let mut packet = NetworkPacket::new(PACKET_TYPE_PERMISSIONS);
        packet.set("grants", Value::Object(grants));
        packet.set("blocked", Value::Object(blocked));
        let rev = crate::device_links::sync::rev_of(std::slice::from_ref(&packet), &[]);
        packet.set("rev", rev);
        packet
    }
}

/// Why a body was not read as a report (logged, never shown).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Malformed {
    NoGrants,
    GrantsNotAnObject,
    BlockedNotAnObject,
    TooManyEntries,
}

/// Reads a peer's `desklink.permissions` body. Unknown keys are ignored, a
/// missing key reads off, a value that is not on/off/ask reads off, a key in
/// `blocked` reads off with its reason (a reason outside the closed set is
/// read as `not_supported`: blocked, whatever the cause). `grants` must be an
/// object of at most [`MAX_ENTRIES`] entries, `blocked` too when present;
/// anything else is malformed and the packet is ignored. A `rev` longer than
/// the delta-resync limit, or missing, is replaced by this side's digest of
/// the content.
pub fn parse(packet: &NetworkPacket) -> Result<Report, Malformed> {
    let grants = packet
        .body
        .get("grants")
        .ok_or(Malformed::NoGrants)?
        .as_object()
        .ok_or(Malformed::GrantsNotAnObject)?;
    let blocked = match packet.body.get("blocked") {
        None | Some(Value::Null) => None,
        Some(value) => Some(value.as_object().ok_or(Malformed::BlockedNotAnObject)?),
    };
    if grants.len() > MAX_ENTRIES || blocked.is_some_and(|blocked| blocked.len() > MAX_ENTRIES) {
        return Err(Malformed::TooManyEntries);
    }
    let mut report = Report::empty();
    for (name, value) in grants {
        if let (Some(key), Some(grant)) = (
            Key::from_wire(name),
            value.as_str().and_then(Grant::from_wire),
        ) {
            report.grants.insert(key, grant);
        }
    }
    for (name, value) in blocked.into_iter().flatten() {
        if let Some(key) = Key::from_wire(name) {
            let reason = value
                .as_str()
                .and_then(Reason::from_wire)
                .unwrap_or(Reason::NotSupported);
            report.blocked.insert(key, reason);
        }
    }
    report.rev = match packet.get_str("rev") {
        Some(rev) if !rev.is_empty() && rev.chars().count() <= MAX_REV_CHARS => rev.to_string(),
        _ => report
            .to_packet()
            .get_str("rev")
            .unwrap_or_default()
            .to_string(),
    };
    Ok(report)
}
