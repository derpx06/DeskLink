//! Feature health (`docs/HEALTH.md`): why a feature cannot work, and what fixes
//! it. Pure, mirrored by `plugins/permissions/Health.kt` and pinned by the
//! shared fixture `testdata/health.json`.
//!
//! [`evaluate`] returns the first unmet [`Requirement`] for one feature of one
//! peer; [`parse_req`] / [`req_to_value`] read and write the `req` array a
//! device reports about itself. Everything on the wire is a name from a closed
//! table below: a peer's report selects a row, it never carries an action.
//! [`super::effective::effective`] stays as the older summary every screen
//! binds to.

use serde_json::{json, Map, Value};

use super::effective::Negotiated;
use super::model::{Grant, Key, Reason};

/// Most `req` entries read or written.
pub const MAX_REQ: usize = 32;
/// Longest `id`, `r` or `fix` token read.
pub const MAX_TOKEN: usize = 48;
/// The `req` field's schema version, sent as `health` beside it.
pub const SCHEMA: u32 = 1;

/// Which device a blocker sits on, as the viewer sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Here,
    Peer,
}

impl Side {
    pub fn wire(self) -> &'static str {
        match self {
            Side::Here => "here",
            Side::Peer => "peer",
        }
    }
}

/// What kind of thing is unmet. The declaration order is the order
/// [`evaluate`] reports them in (a link before a switch before an OS
/// permission ...).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ReqKind {
    Link,
    Capability,
    Switch,
    OsPermission,
    Service,
    Power,
    Portal,
    Extension,
    Password,
    Locked,
    Unsupported,
    Unknown,
}

impl ReqKind {
    pub fn wire(self) -> &'static str {
        match self {
            ReqKind::Link => "link",
            ReqKind::Capability => "capability",
            ReqKind::Switch => "switch",
            ReqKind::OsPermission => "os_permission",
            ReqKind::Service => "service",
            ReqKind::Power => "power",
            ReqKind::Portal => "portal",
            ReqKind::Extension => "extension",
            ReqKind::Password => "password",
            ReqKind::Locked => "locked",
            ReqKind::Unsupported => "unsupported",
            ReqKind::Unknown => "unknown",
        }
    }
}

/// Why a requirement is unmet: the five [`Reason`] words plus the new ones, a
/// closed wire list. A word this build does not know reads [`Reason2::Other`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason2 {
    AccessibilityOff,
    OsPermissionMissing,
    Locked,
    NotSupported,
    NeedsUserPresent,
    BatteryOptimised,
    AutostartOff,
    NotificationsOff,
    ServiceOff,
    PortalDenied,
    PortalMissing,
    ExtensionOff,
    PasswordNeeded,
    ConsentPending,
    TerminalAccessOff,
    SwitchOff,
    LinkDown,
    Connecting,
    CantTell,
    Other,
}

impl Reason2 {
    pub const ALL: [Reason2; 20] = [
        Reason2::AccessibilityOff,
        Reason2::OsPermissionMissing,
        Reason2::Locked,
        Reason2::NotSupported,
        Reason2::NeedsUserPresent,
        Reason2::BatteryOptimised,
        Reason2::AutostartOff,
        Reason2::NotificationsOff,
        Reason2::ServiceOff,
        Reason2::PortalDenied,
        Reason2::PortalMissing,
        Reason2::ExtensionOff,
        Reason2::PasswordNeeded,
        Reason2::ConsentPending,
        Reason2::TerminalAccessOff,
        Reason2::SwitchOff,
        Reason2::LinkDown,
        Reason2::Connecting,
        Reason2::CantTell,
        Reason2::Other,
    ];

    pub fn wire(self) -> &'static str {
        match self {
            Reason2::AccessibilityOff => "accessibility_off",
            Reason2::OsPermissionMissing => "os_permission_missing",
            Reason2::Locked => "locked",
            Reason2::NotSupported => "not_supported",
            Reason2::NeedsUserPresent => "needs_user_present",
            Reason2::BatteryOptimised => "battery_optimised",
            Reason2::AutostartOff => "autostart_off",
            Reason2::NotificationsOff => "notifications_off",
            Reason2::ServiceOff => "service_off",
            Reason2::PortalDenied => "portal_denied",
            Reason2::PortalMissing => "portal_missing",
            Reason2::ExtensionOff => "extension_off",
            Reason2::PasswordNeeded => "password_needed",
            Reason2::ConsentPending => "consent_pending",
            Reason2::TerminalAccessOff => "terminal_access_off",
            Reason2::SwitchOff => "switch_off",
            Reason2::LinkDown => "link_down",
            Reason2::Connecting => "connecting",
            Reason2::CantTell => "cant_tell",
            Reason2::Other => "other",
        }
    }

    /// The word named `name`; any other word reads [`Reason2::Other`].
    pub fn from_wire(name: &str) -> Reason2 {
        Reason2::ALL
            .into_iter()
            .find(|reason| reason.wire() == name)
            .unwrap_or(Reason2::Other)
    }

    /// One of the five words of the older `blocked` map.
    pub fn from_reason(reason: Reason) -> Reason2 {
        Reason2::from_wire(reason.wire())
    }

    /// The line for a tooltip. `name` is the device the line is about: this
    /// device's noun ("this computer", "this phone") for [`Side::Here`], the
    /// peer's name for [`Side::Peer`]; for the link words (`link_down`,
    /// `connecting`, `cant_tell`) always the peer's name.
    pub fn words(self, name: &str) -> String {
        let line = match self {
            Reason2::AccessibilityOff => format!("{name} has accessibility off"),
            Reason2::OsPermissionMissing => {
                format!("{name} hasn't given DeskLink the permission this needs")
            }
            Reason2::Locked => format!("{name} is locked"),
            Reason2::NotSupported => format!("DeskLink on {name} can't do this yet"),
            Reason2::NeedsUserPresent => format!("Someone needs to be at {name} to allow this"),
            Reason2::BatteryOptimised => format!("Battery saving is limiting DeskLink on {name}"),
            Reason2::AutostartOff => {
                format!("DeskLink isn't allowed to run in the background on {name}")
            }
            Reason2::NotificationsOff => format!("Notifications are off for DeskLink on {name}"),
            Reason2::ServiceOff => format!("A DeskLink service is off on {name}"),
            Reason2::PortalDenied => {
                format!("{name} hasn't allowed DeskLink to share its screen or input")
            }
            Reason2::PortalMissing => {
                format!("{name} is missing a component DeskLink needs for this")
            }
            Reason2::ExtensionOff => format!("The DeskLink top bar extension is off on {name}"),
            Reason2::PasswordNeeded => format!("{name} needs a session password for this"),
            Reason2::ConsentPending => format!("{name} asks for permission each time"),
            Reason2::TerminalAccessOff => format!("Terminal access is off on {name}"),
            Reason2::SwitchOff => format!("{name} has this turned off"),
            Reason2::LinkDown => format!("Can't reach {name}"),
            Reason2::Connecting => format!("Connecting to {name}…"),
            Reason2::CantTell => format!("Can't tell yet what {name} needs"),
            Reason2::Other => format!("{name} needs attention"),
        };
        let mut chars = line.chars();
        match chars.next() {
            Some(first) => first.to_uppercase().chain(chars).collect(),
            None => line,
        }
    }

    /// The kind of requirement a bare reason (a legacy `blocked` entry, or an
    /// unknown id) stands for.
    fn kind(self) -> ReqKind {
        match self {
            Reason2::AccessibilityOff | Reason2::ServiceOff => ReqKind::Service,
            Reason2::OsPermissionMissing | Reason2::NotificationsOff | Reason2::ConsentPending => {
                ReqKind::OsPermission
            }
            Reason2::Locked | Reason2::NeedsUserPresent => ReqKind::Locked,
            Reason2::BatteryOptimised | Reason2::AutostartOff => ReqKind::Power,
            Reason2::PortalDenied | Reason2::PortalMissing => ReqKind::Portal,
            Reason2::ExtensionOff => ReqKind::Extension,
            Reason2::PasswordNeeded => ReqKind::Password,
            Reason2::SwitchOff | Reason2::TerminalAccessOff => ReqKind::Switch,
            Reason2::LinkDown | Reason2::Connecting => ReqKind::Link,
            Reason2::NotSupported => ReqKind::Unsupported,
            Reason2::CantTell | Reason2::Other => ReqKind::Unknown,
        }
    }
}

/// A fix, by name: the closed list a report's `fix` and a `fix.request` draw
/// from. Never an intent, command, URL or component name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fix {
    OpenAccessibility,
    OpenListener,
    OpenNotifications,
    OpenBattery,
    OpenAutostart,
    OpenDnd,
    OpenPrivacy,
    GrantContacts,
    GrantCalls,
    GrantCamera,
    GrantAudio,
    GrantMedia,
    ConsentScreen,
    Switch(Key),
    PortalRestart,
    ExtensionEnable,
    PasswordSet,
    TerminalAccess,
    InstallGstreamer,
    InstallSound,
    InstallPortal,
}

impl Fix {
    /// Every fix, switches last in [`Key::ALL`] order.
    pub const ALL: [Fix; 34] = [
        Fix::OpenAccessibility,
        Fix::OpenListener,
        Fix::OpenNotifications,
        Fix::OpenBattery,
        Fix::OpenAutostart,
        Fix::OpenDnd,
        Fix::OpenPrivacy,
        Fix::GrantContacts,
        Fix::GrantCalls,
        Fix::GrantCamera,
        Fix::GrantAudio,
        Fix::GrantMedia,
        Fix::ConsentScreen,
        Fix::PortalRestart,
        Fix::ExtensionEnable,
        Fix::PasswordSet,
        Fix::TerminalAccess,
        Fix::InstallGstreamer,
        Fix::InstallSound,
        Fix::InstallPortal,
        Fix::Switch(Key::Screen),
        Fix::Switch(Key::Control),
        Fix::Switch(Key::Notifications),
        Fix::Switch(Key::Clipboard),
        Fix::Switch(Key::Files),
        Fix::Switch(Key::Terminals),
        Fix::Switch(Key::Glide),
        Fix::Switch(Key::Unlock),
        Fix::Switch(Key::Photos),
        Fix::Switch(Key::Contacts),
        Fix::Switch(Key::Calls),
        Fix::Switch(Key::Media),
        Fix::Switch(Key::Dnd),
        Fix::Switch(Key::KeepAwake),
    ];

    pub fn wire(self) -> String {
        let fixed = match self {
            Fix::OpenAccessibility => "open:accessibility",
            Fix::OpenListener => "open:listener",
            Fix::OpenNotifications => "open:notifications",
            Fix::OpenBattery => "open:battery",
            Fix::OpenAutostart => "open:autostart",
            Fix::OpenDnd => "open:dnd",
            Fix::OpenPrivacy => "open:privacy",
            Fix::GrantContacts => "grant:contacts",
            Fix::GrantCalls => "grant:calls",
            Fix::GrantCamera => "grant:camera",
            Fix::GrantAudio => "grant:audio",
            Fix::GrantMedia => "grant:media",
            Fix::ConsentScreen => "consent:screen",
            Fix::PortalRestart => "portal:restart",
            Fix::ExtensionEnable => "extension:enable",
            Fix::PasswordSet => "password:set",
            Fix::TerminalAccess => "terminal:access",
            Fix::InstallGstreamer => "install:gstreamer",
            Fix::InstallSound => "install:sound",
            Fix::InstallPortal => "install:portal",
            Fix::Switch(key) => return format!("switch:{}", key.wire()),
        };
        fixed.to_string()
    }

    /// The fix named `name`; `None` for a name outside the closed list.
    pub fn from_wire(name: &str) -> Option<Fix> {
        Fix::ALL.into_iter().find(|fix| fix.wire() == name)
    }

    /// The words after "<device> asks to ...".
    pub fn words(self) -> &'static str {
        match self {
            Fix::OpenAccessibility => "turn on the DeskLink accessibility service",
            Fix::OpenListener => "allow notification access",
            Fix::OpenNotifications => "allow notifications",
            Fix::OpenBattery => "let DeskLink run without battery limits",
            Fix::OpenAutostart => "let DeskLink start in the background",
            Fix::OpenDnd => "allow Do Not Disturb access",
            Fix::OpenPrivacy => "open the privacy settings",
            Fix::GrantContacts => "allow access to contacts",
            Fix::GrantCalls => "allow phone calls",
            Fix::GrantCamera => "allow the camera",
            Fix::GrantAudio => "allow the microphone",
            Fix::GrantMedia => "allow access to photos and media",
            Fix::ConsentScreen => "allow screen sharing",
            Fix::PortalRestart => "allow screen and input access again",
            Fix::ExtensionEnable => "turn on the DeskLink top bar extension",
            Fix::PasswordSet => "set a session password",
            Fix::TerminalAccess => "allow terminal access",
            Fix::InstallGstreamer => "install the missing media component",
            Fix::InstallSound => "install the missing sound component",
            Fix::InstallPortal => "install the missing screen sharing component",
            Fix::Switch(key) => match key {
                Key::Screen => "share its screen",
                Key::Control => "be controlled",
                Key::Notifications => "show its notifications",
                Key::Clipboard => "share the clipboard",
                Key::Files => "receive files",
                Key::Terminals => "open terminals",
                Key::Glide => "use Glide",
                Key::Unlock => "unlock the computer",
                Key::Photos => "send new photos and screenshots",
                Key::Contacts => "show its contacts",
                Key::Calls => "show and answer its calls",
                Key::Media => "show and control its music",
                Key::Dnd => "share Do Not Disturb",
                Key::KeepAwake => "keep the computer awake",
            },
        }
    }

    /// Whether a person must confirm it in the app, never from the
    /// notification shade (`docs/HEALTH.md`, security).
    pub fn sensitive(self) -> bool {
        matches!(
            self,
            Fix::TerminalAccess
                | Fix::PasswordSet
                | Fix::Switch(Key::Terminals | Key::Unlock | Key::Control)
        )
    }

    /// Whether the fix opens a page or prompt of the OS (as against a switch
    /// or action of DeskLink's own).
    fn opens_os(self) -> bool {
        matches!(
            self,
            Fix::OpenAccessibility
                | Fix::OpenListener
                | Fix::OpenNotifications
                | Fix::OpenBattery
                | Fix::OpenAutostart
                | Fix::OpenDnd
                | Fix::OpenPrivacy
                | Fix::GrantContacts
                | Fix::GrantCalls
                | Fix::GrantCamera
                | Fix::GrantAudio
                | Fix::GrantMedia
                | Fix::ConsentScreen
        )
    }
}

/// What the viewer's button does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FixKind {
    /// A button here that changes this device after a tap.
    Local,
    /// A button here that opens the OS page or prompt on this device.
    Open,
    /// "Ask <device>": only the peer's person can do it.
    Ask,
    /// Words only (wait, update, unknown, locked).
    None,
}

impl FixKind {
    pub fn wire(self) -> &'static str {
        match self {
            FixKind::Local => "local",
            FixKind::Open => "open",
            FixKind::Ask => "ask",
            FixKind::None => "none",
        }
    }
}

/// One row of the closed requirement table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Requirement {
    pub id: &'static str,
    pub kind: ReqKind,
    pub reason: Reason2,
    pub fix: Option<Fix>,
}

const fn row(id: &'static str, kind: ReqKind, reason: Reason2, fix: Option<Fix>) -> Requirement {
    Requirement {
        id,
        kind,
        reason,
        fix,
    }
}

const fn switch_row(id: &'static str, key: Key) -> Requirement {
    row(
        id,
        ReqKind::Switch,
        Reason2::SwitchOff,
        Some(Fix::Switch(key)),
    )
}

/// The closed requirement ids, each with its fixed kind, reason and fix. The
/// older `blocked` map's entries read as `blocked.<reason>` (not listed).
pub const REQUIREMENTS: [Requirement; 42] = [
    row("link.connecting", ReqKind::Link, Reason2::Connecting, None),
    row("link.reach", ReqKind::Link, Reason2::LinkDown, None),
    row(
        "cap.negotiated",
        ReqKind::Capability,
        Reason2::NotSupported,
        None,
    ),
    row(
        "cap.matrix",
        ReqKind::Capability,
        Reason2::NotSupported,
        None,
    ),
    switch_row("switch.screen", Key::Screen),
    switch_row("switch.control", Key::Control),
    switch_row("switch.notifications", Key::Notifications),
    switch_row("switch.clipboard", Key::Clipboard),
    switch_row("switch.files", Key::Files),
    switch_row("switch.terminals", Key::Terminals),
    switch_row("switch.glide", Key::Glide),
    switch_row("switch.unlock", Key::Unlock),
    switch_row("switch.photos", Key::Photos),
    switch_row("switch.contacts", Key::Contacts),
    switch_row("switch.calls", Key::Calls),
    switch_row("switch.media", Key::Media),
    switch_row("switch.dnd", Key::Dnd),
    switch_row("switch.keepAwake", Key::KeepAwake),
    row(
        "terminal.access",
        ReqKind::Switch,
        Reason2::TerminalAccessOff,
        Some(Fix::TerminalAccess),
    ),
    row(
        "os.contacts",
        ReqKind::OsPermission,
        Reason2::OsPermissionMissing,
        Some(Fix::GrantContacts),
    ),
    row(
        "os.calls",
        ReqKind::OsPermission,
        Reason2::OsPermissionMissing,
        Some(Fix::GrantCalls),
    ),
    row(
        "os.camera",
        ReqKind::OsPermission,
        Reason2::OsPermissionMissing,
        Some(Fix::GrantCamera),
    ),
    row(
        "os.audio",
        ReqKind::OsPermission,
        Reason2::OsPermissionMissing,
        Some(Fix::GrantAudio),
    ),
    row(
        "os.media",
        ReqKind::OsPermission,
        Reason2::OsPermissionMissing,
        Some(Fix::GrantMedia),
    ),
    row(
        "os.dnd",
        ReqKind::OsPermission,
        Reason2::OsPermissionMissing,
        Some(Fix::OpenDnd),
    ),
    row(
        "os.notifications",
        ReqKind::OsPermission,
        Reason2::NotificationsOff,
        Some(Fix::OpenNotifications),
    ),
    row(
        "consent.screen",
        ReqKind::OsPermission,
        Reason2::ConsentPending,
        Some(Fix::ConsentScreen),
    ),
    row(
        "os.listener",
        ReqKind::Service,
        Reason2::ServiceOff,
        Some(Fix::OpenListener),
    ),
    row(
        "service.accessibility",
        ReqKind::Service,
        Reason2::AccessibilityOff,
        Some(Fix::OpenAccessibility),
    ),
    row(
        "power.battery",
        ReqKind::Power,
        Reason2::BatteryOptimised,
        Some(Fix::OpenBattery),
    ),
    row(
        "power.autostart",
        ReqKind::Power,
        Reason2::AutostartOff,
        Some(Fix::OpenAutostart),
    ),
    row(
        "portal.input_capture",
        ReqKind::Portal,
        Reason2::PortalDenied,
        Some(Fix::PortalRestart),
    ),
    row(
        "portal.screencast",
        ReqKind::Portal,
        Reason2::PortalDenied,
        Some(Fix::PortalRestart),
    ),
    row(
        "portal.missing",
        ReqKind::Portal,
        Reason2::PortalMissing,
        Some(Fix::InstallPortal),
    ),
    row(
        "media.gstreamer",
        ReqKind::Portal,
        Reason2::PortalMissing,
        Some(Fix::InstallGstreamer),
    ),
    row(
        "sound.capture",
        ReqKind::Portal,
        Reason2::PortalMissing,
        Some(Fix::InstallSound),
    ),
    row(
        "extension.top_bar",
        ReqKind::Extension,
        Reason2::ExtensionOff,
        Some(Fix::ExtensionEnable),
    ),
    row(
        "password.session",
        ReqKind::Password,
        Reason2::PasswordNeeded,
        Some(Fix::PasswordSet),
    ),
    row("locked.device", ReqKind::Locked, Reason2::Locked, None),
    row(
        "present.user",
        ReqKind::Locked,
        Reason2::NeedsUserPresent,
        None,
    ),
    row("unknown.peer", ReqKind::Unknown, Reason2::CantTell, None),
    row(
        "privacy.settings",
        ReqKind::Switch,
        Reason2::SwitchOff,
        Some(Fix::OpenPrivacy),
    ),
];

impl Requirement {
    /// The row with this id.
    pub fn get(id: &str) -> Option<Requirement> {
        REQUIREMENTS.into_iter().find(|req| req.id == id)
    }
}

/// One unmet requirement a device reports about itself (`req` entry).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reported {
    /// The feature, or `None` for the whole device (`"*"`).
    pub feature: Option<Key>,
    pub id: String,
    pub reason: Reason2,
    pub fix: Option<Fix>,
}

impl Reported {
    /// The report line for a table row, for a feature (`None`: device-wide).
    pub fn of(req: Requirement, feature: Option<Key>) -> Reported {
        Reported {
            feature,
            id: req.id.to_string(),
            reason: req.reason,
            fix: req.fix,
        }
    }
}

fn token(value: Option<&Value>) -> Option<&str> {
    let text = value?.as_str()?;
    let good = !text.is_empty()
        && text.chars().count() <= MAX_TOKEN
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._:-".contains(c));
    good.then_some(text)
}

/// Reads a peer's `req` array: at most [`MAX_REQ`] entries, an entry that is
/// malformed (not an object, `f` not a key or `*`, `id` missing or not a
/// short token) is dropped; an unknown `r` reads `other`, an unknown or
/// missing `fix` reads no fix. Anything but an array reads as no entries.
pub fn parse_req(value: &Value) -> Vec<Reported> {
    let Some(items) = value.as_array() else {
        return Vec::new();
    };
    items
        .iter()
        .take(MAX_REQ)
        .filter_map(|item| {
            let entry = item.as_object()?;
            let feature = match entry.get("f")?.as_str()? {
                "*" => None,
                name => Some(Key::from_wire(name)?),
            };
            Some(Reported {
                feature,
                id: token(entry.get("id"))?.to_string(),
                reason: token(entry.get("r")).map_or(Reason2::Other, Reason2::from_wire),
                fix: token(entry.get("fix")).and_then(Fix::from_wire),
            })
        })
        .collect()
}

/// The `req` array for `reports`, the first [`MAX_REQ`] only.
pub fn req_to_value(reports: &[Reported]) -> Value {
    Value::Array(
        reports
            .iter()
            .take(MAX_REQ)
            .map(|req| {
                let mut entry = Map::new();
                entry.insert("f".into(), req.feature.map_or("*", Key::wire).into());
                entry.insert("id".into(), req.id.clone().into());
                entry.insert("r".into(), req.reason.wire().into());
                if let Some(fix) = req.fix {
                    entry.insert("fix".into(), fix.wire().into());
                }
                Value::Object(entry)
            })
            .collect(),
    )
}

/// What the receiver holds of a peer, for [`evaluate`].
#[derive(Debug, Clone, Default)]
pub struct PeerState {
    /// What the peer allows for the feature; `None`: it never reported.
    pub grant: Option<Grant>,
    /// The older `blocked` entry for the feature.
    pub blocked: Option<Reason>,
    /// The peer's reported `req` (all features; [`evaluate`] picks).
    pub req: Vec<Reported>,
}

/// The first unmet requirement of one feature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Blocker {
    pub id: String,
    pub side: Side,
    pub kind: ReqKind,
    pub reason: Reason2,
    pub fix: Option<Fix>,
    /// What the viewer's button does about it.
    pub action: FixKind,
}

/// What `peer` reports about the whole device: a step for the setup list.
/// It blocks no feature, so [`evaluate`] never returns it.
pub fn device_wide(req: &[Reported]) -> impl Iterator<Item = Blocker> + '_ {
    req.iter()
        .filter(|req| req.feature.is_none())
        .filter_map(|req| {
            let kind = Requirement::get(&req.id).map_or_else(|| req.reason.kind(), |r| r.kind);
            blocker(&req.id, Side::Peer, kind, req.reason, req.fix)
        })
}

fn blocker(
    id: &str,
    side: Side,
    kind: ReqKind,
    reason: Reason2,
    fix: Option<Fix>,
) -> Option<Blocker> {
    let action = match (side, fix) {
        (_, None) => FixKind::None,
        (Side::Here, Some(fix)) if fix.opens_os() => FixKind::Open,
        (Side::Here, Some(_)) => FixKind::Local,
        // Asking a locked device cannot succeed: say so, no button.
        (Side::Peer, Some(_)) if kind == ReqKind::Locked => FixKind::None,
        (Side::Peer, Some(_)) => FixKind::Ask,
    };
    Some(Blocker {
        id: id.to_string(),
        side,
        kind,
        reason,
        fix,
        action,
    })
}

/// The first unmet requirement for `key`, or `None` when it can work. Order,
/// first unmet wins: a link requirement in `here`; the handover
/// (`negotiated`); the rest of `here` by [`ReqKind`] order; the peer's
/// legacy `blocked` entry; the peer's reported `req` (this feature's and
/// device-wide) by kind order; the peer's grant (`off` is its switch,
/// never reported is `unknown.peer`, `on` and `ask` are fine).
///
/// `here` is what is unmet on this device for the feature, from its OS facts
/// (platform glue builds them with [`Requirement::get`]). The peer's report
/// is never an instruction: it only picks rows to show.
pub fn evaluate(
    key: Key,
    negotiated: Negotiated,
    here: &[Requirement],
    peer: &PeerState,
) -> Option<Blocker> {
    let mut here: Vec<Requirement> = here.to_vec();
    here.sort_by_key(|req| req.kind);
    let own = |req: &Requirement| blocker(req.id, Side::Here, req.kind, req.reason, req.fix);
    if let Some(req) = here.first().filter(|req| req.kind == ReqKind::Link) {
        return own(req);
    }
    let theirs = |id: &str| {
        let req = Requirement::get(id)?;
        blocker(id, Side::Peer, req.kind, req.reason, req.fix)
    };
    match negotiated {
        Negotiated::NoHandover => return theirs("link.connecting"),
        Negotiated::Missing => return theirs("cap.negotiated"),
        Negotiated::NotOnPeer => return theirs("cap.matrix"),
        Negotiated::Yes => {}
    }
    if let Some(req) = here.first() {
        return own(req);
    }
    if let Some(reason) = peer.blocked {
        let reason = Reason2::from_reason(reason);
        let fix = (reason == Reason2::AccessibilityOff).then_some(Fix::OpenAccessibility);
        return blocker(
            &format!("blocked.{}", reason.wire()),
            Side::Peer,
            reason.kind(),
            reason,
            fix,
        );
    }
    let reported = peer
        .req
        .iter()
        // A device-wide one (battery limits, DeskLink's own notifications, the
        // top bar) makes a phone less reliable but stops no feature: it is a
        // step in the setup list, never a refusal.
        .filter(|req| req.feature == Some(key))
        .map(|req| {
            let known = Requirement::get(&req.id);
            let kind = known.map_or_else(|| req.reason.kind(), |known| known.kind);
            (kind, req)
        })
        .min_by_key(|(kind, _)| *kind);
    if let Some((kind, req)) = reported {
        return blocker(&req.id, Side::Peer, kind, req.reason, req.fix);
    }
    match peer.grant {
        Some(Grant::On | Grant::Ask) => None,
        Some(Grant::Off) => {
            let id = format!("switch.{}", key.wire());
            let req = Requirement::get(&id)?;
            blocker(&id, Side::Peer, req.kind, req.reason, req.fix)
        }
        None => theirs("unknown.peer"),
    }
}

/// The fixture's text of a blocker: `{id, side, kind, reason, fix, action}`.
pub fn blocker_json(blocker: &Option<Blocker>) -> Value {
    match blocker {
        None => Value::Null,
        Some(b) => json!({
            "id": b.id,
            "side": b.side.wire(),
            "kind": b.kind.wire(),
            "reason": b.reason.wire(),
            "fix": b.fix.map(Fix::wire),
            "action": b.action.wire(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn fixture() -> Value {
        serde_json::from_str(include_str!("../../../testdata/health.json")).unwrap()
    }

    fn strings(value: &Value) -> Vec<String> {
        value
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect()
    }

    #[test]
    fn the_closed_lists_are_the_fixtures() {
        let f = fixture();
        let reasons: Vec<String> = Reason2::ALL.iter().map(|r| r.wire().into()).collect();
        assert_eq!(reasons, strings(&f["reasons"]));
        let fixes: Vec<String> = Fix::ALL.iter().map(|x| x.wire()).collect();
        assert_eq!(fixes, strings(&f["fixes"]));
        let rows: Vec<Value> = REQUIREMENTS
            .iter()
            .map(|r| json!([r.id, r.kind.wire(), r.reason.wire(), r.fix.map(Fix::wire)]))
            .collect();
        assert_eq!(&Value::Array(rows), &f["requirements"]);
        assert_eq!(f["maxReq"], MAX_REQ);
        assert_eq!(f["maxToken"], MAX_TOKEN);
    }

    #[test]
    fn no_row_names_a_fix_or_reason_outside_the_lists() {
        for req in REQUIREMENTS {
            assert!(
                req.fix.is_none_or(|fix| Fix::ALL.contains(&fix)),
                "{}",
                req.id
            );
            assert_eq!(Reason2::from_wire(req.reason.wire()), req.reason);
        }
        for fix in Fix::ALL {
            assert_eq!(Fix::from_wire(&fix.wire()), Some(fix));
        }
        let ids: std::collections::BTreeSet<_> = REQUIREMENTS.iter().map(|r| r.id).collect();
        assert_eq!(ids.len(), REQUIREMENTS.len());
        assert_eq!(Reason2::from_wire("a_future_word"), Reason2::Other);
        // The five older words keep their meaning.
        for reason in Reason::ALL {
            assert_eq!(Reason2::from_reason(reason).wire(), reason.wire());
        }
    }

    #[test]
    fn words_are_the_fixtures() {
        let f = fixture();
        for reason in Reason2::ALL {
            let want = &f["reasonWords"][reason.wire()];
            assert_eq!(want["here"], reason.words("this computer"), "{reason:?}");
            assert_eq!(want["peer"], reason.words("Pixel"), "{reason:?}");
        }
        for fix in Fix::ALL {
            assert_eq!(f["fixWords"][fix.wire()], fix.words(), "{}", fix.wire());
        }
    }

    fn key(name: &str) -> Key {
        Key::from_wire(name).unwrap()
    }

    #[test]
    fn req_parse_cases_are_the_fixtures() {
        for case in fixture()["reqParse"].as_array().unwrap() {
            let got = req_to_value(&parse_req(&case["input"]));
            assert_eq!(got, case["expect"], "{}", case["name"]);
        }
    }

    #[test]
    fn evaluate_cases_are_the_fixtures() {
        for case in fixture()["evaluate"].as_array().unwrap() {
            let negotiated = match case["negotiated"].as_str().unwrap_or("yes") {
                "none" => Negotiated::NoHandover,
                "missing" => Negotiated::Missing,
                "matrix" => Negotiated::NotOnPeer,
                _ => Negotiated::Yes,
            };
            let here: Vec<Requirement> = strings(&case["here"])
                .iter()
                .map(|id| Requirement::get(id).unwrap_or_else(|| panic!("{id}")))
                .collect();
            let peer = &case["peer"];
            let state = PeerState {
                grant: peer["grant"].as_str().and_then(Grant::from_wire),
                blocked: peer["blocked"].as_str().and_then(Reason::from_wire),
                req: parse_req(&peer["req"]),
            };
            let got = blocker_json(&evaluate(
                key(case["feature"].as_str().unwrap()),
                negotiated,
                &here,
                &state,
            ));
            assert_eq!(got, case["expect"], "{}", case["name"]);
        }
    }

    #[test]
    fn a_long_report_is_cut_and_a_report_survives_a_round_trip() {
        let many: Vec<Value> = (0..40)
            .map(|_| json!({"f": "*", "id": "power.battery", "r": "battery_optimised"}))
            .collect();
        assert_eq!(parse_req(&Value::Array(many)).len(), MAX_REQ);
        let one = vec![Reported::of(
            Requirement::get("os.listener").unwrap(),
            Some(Key::Notifications),
        )];
        assert_eq!(parse_req(&req_to_value(&one)), one);
        assert!(parse_req(&json!({"f": "*"})).is_empty());
    }
}
