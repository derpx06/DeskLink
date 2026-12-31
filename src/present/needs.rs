//! What is still missing, for this computer and the selected phone, and the
//! one fix for each: the one list behind Home's "Finish setting up" card,
//! Settings' "Finish setting up" group, and the reason every unavailable
//! tile, menu row and palette action gives when it is clicked.
//!
//! [`missing`] and [`blocker`] are pure: the facts come in a [`Facts`], so a
//! test fakes any computer and phone. Phone-side items are only what the
//! phone reports (today its notification access); nothing here sends a
//! packet the protocol does not already have. [`act`] does what a fix can do
//! without a window; the Linux window's own half is `window/requirements.rs`.

use super::INSTALL_HINT;
use crate::core::permissions::health::{
    Blocker, Fix as HealthFix, FixKind, Reported, ReqKind, Side,
};
use crate::device_links::daemon::{DaemonCommand, DaemonHandle};
use crate::device_links::device::{DeviceStatus, DeviceView};
use crate::device_links::packet::PACKET_TYPE_MOUSEPAD_REQUEST;
use crate::device_links::permissions::Key;
use crate::platform::{Check, Distro, Level};

/// DeskLink's menu in GNOME's top bar.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub enum ExtensionStatus {
    Active,
    /// Written for this user; GNOME loads it at the next login.
    NeedsLogin,
    Off,
    /// The running GNOME Shell is newer than this DeskLink's extension supports.
    OutOfDate,
}

/// What turning on the top bar menu also does (`shell_dbus::turn_on_extension`
/// sets `disable-user-extensions` to false), said wherever it can be turned on.
pub(crate) const EXTENSION_NOTE: &str =
    "This allows GNOME user extensions in general. GNOME shows it after you log out and \
                 back in.";

/// The Settings subpage of passwords, terminals and unlocking.
pub(crate) const PRIVACY_PAGE: usize = 3;
/// The Settings subpage of Glide and remote control.
pub(crate) const CONTROL_PAGE: usize = 2;

/// What a need's button does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Fix {
    /// Nothing to click here: the words say what to do.
    None,
    StartAtLogin,
    /// A Settings subpage (an index into `prefs::GROUPS`).
    OpenSettings(usize),
    /// Glide asks the desktop's permission again.
    AskGlide,
    /// The desktop's permission dialog was never seen: ends the wait and asks again at once.
    AskGlideAgain,
    TurnOnExtension,
    /// Restarts the desktop's screen sharing service (`portal_health::restart`).
    RestartPortal,
    LogOut,
    /// Approve the phone controlling this screen, now, at the desk.
    ApproveControl(String),
    /// Ask the phone to turn a feature on there (`asks::TO_PHONE` key): a
    /// prompt on the phone, which decides. `again`: asked before.
    AskPhone(String, &'static str, bool),
    /// Allow a phone's ask for this computer's `asks::TO_DESK` key (the
    /// rows add Not now beside it).
    AllowAsk(String, &'static str),
    /// Ask the phone to fix what blocks a feature there (`desklink.fix.request`):
    /// device, feature, requirement id, the fix. A prompt on the phone, which
    /// decides.
    Request(String, Key, String, HealthFix),
    /// Turn Glide on for this phone (on the right, as Settings' switch does),
    /// then show where it sits in Settings.
    TurnOnGlide(String),
    /// Turn on the Bucket with this phone, then show it on the Files page.
    TurnOnBucket(String),
    /// Turn on one of this computer's own switches (for this phone).
    TurnOnHere(String, Switch),
    Reconnect(String),
    /// Copies an install command.
    Copy(String),
}

/// This computer's switches that a feature's row turns on in one click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Switch {
    Photos,
    ForwardNotifications,
    Clipboard,
    WalkAway,
}

impl Switch {
    /// What turns it on, and what is said then.
    fn on(self, id: String) -> (DaemonCommand, &'static str) {
        match self {
            Self::Photos => (
                DaemonCommand::SetGalleryAccept(id, true),
                "On. New photos will show up in Files",
            ),
            Self::ForwardNotifications => (
                DaemonCommand::SetForwardNotifications(true),
                "On. Notifications here show on the device too",
            ),
            Self::Clipboard => (
                DaemonCommand::SetClipboardSync(true),
                "On. What you copy goes both ways",
            ),
            Self::WalkAway => (
                DaemonCommand::SetWalkAwayLock(id, true),
                "On. This computer locks when the device leaves",
            ),
        }
    }
}

impl Fix {
    /// The button's words; `None` when there is no button.
    pub(crate) fn label(&self) -> Option<&'static str> {
        Some(match self {
            Self::None => return None,
            Self::StartAtLogin => "Turn on",
            Self::OpenSettings(PRIVACY_PAGE) => "Open Privacy and security",
            Self::OpenSettings(_) => "Open Settings",
            Self::AskGlide => "Turn on again",
            Self::AskGlideAgain => "Ask again",
            Self::TurnOnExtension => "Turn on",
            Self::RestartPortal => "Fix",
            Self::LogOut => "Log out…",
            Self::ApproveControl(_) => "Approve now",
            Self::AskPhone(_, _, again) => crate::device_links::asks::ask_label(
                again.then_some(crate::device_links::asks::AskState::TimedOut),
            ),
            Self::AllowAsk(..) => "Allow",
            Self::Request(device, key, id, _) => crate::device_links::asks::ask_label(
                crate::device_links::fix_ask::outcome(device, *key, id, true)
                    .map(|_| crate::device_links::asks::AskState::TimedOut),
            ),
            Self::TurnOnGlide(_) => "Turn on Glide",
            Self::TurnOnBucket(_) | Self::TurnOnHere(..) => "Turn on",
            Self::Reconnect(_) => "Try again",
            Self::Copy(_) => "Copy command",
        })
    }
}

/// What "Allow all on this computer" does for a need (after the person
/// confirms the list).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Allow {
    StartAtLogin,
    TerminalAccess(String),
    Unlock(String),
    Extension,
    AskGlide,
}

/// One thing that is missing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Need {
    pub id: &'static str,
    /// Done on the phone, not here.
    pub on_phone: bool,
    /// What is missing, in one line: "Terminal access is off for Pixel 9".
    pub title: String,
    /// What it unlocks, or what to do where there is no button.
    pub detail: String,
    pub fix: Fix,
    /// What "Allow all on this computer" does about it, if anything.
    pub allow: Option<Allow>,
}

/// How far the phone is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Reach {
    Ready,
    Connecting,
    /// Was ready, nothing heard for a few seconds: being checked.
    Checking,
    #[default]
    Offline,
}

/// The selected phone, as far as the needs go.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct PhoneFacts {
    pub id: String,
    pub name: String,
    pub reach: Reach,
    /// What its build takes (`incomingCapabilities`).
    pub incoming: Vec<String>,
    pub terminal_access: bool,
    pub unlock_on: bool,
    /// Control of this screen approved at the desk (until DeskLink restarts).
    pub control_approved: bool,
    /// Glide is set to this phone.
    pub glide_here: bool,
    /// The phone said Glide is off there (its switch for this computer, or
    /// the accessibility service it needs).
    pub glide_off_there: bool,
    /// The phone said Glide waits for it to be unlocked.
    pub glide_locked: bool,
    /// The phone said Glide is allowed there but its accessibility service
    /// is off (so asking it to allow Glide changes nothing).
    pub glide_service_off: bool,
    /// Where the last "Ask on device" stands.
    pub glide_ask: Option<crate::device_links::glide::PhoneAsk>,
    /// Android lets it read notifications (`None`: an older phone, unknown).
    pub notification_access: Option<bool>,
    /// It sends its own settings report, so it can be asked for any
    /// `asks::TO_PHONE` feature (an older build: Glide only).
    pub reports: bool,
    /// Each `asks::TO_PHONE` feature: on there, and where an ask stands.
    pub steps: Vec<PhoneStep>,
    /// What it asks this computer to turn on, waiting for the person here.
    pub asked: Vec<&'static str>,
    /// What it lets this computer do (`DeviceView::permissions`).
    pub permissions: Vec<crate::device_links::permissions::PermissionRow>,
    /// What its build can do (`DeviceView::peer_caps`); empty until known.
    pub peer_caps: Vec<String>,
    /// The first blocker of each feature that cannot work with it
    /// (`DeviceView::blockers`, `evaluate`).
    pub blockers: Vec<(Key, Blocker)>,
    /// What it reports it needs (`DeviceView::peer_req`).
    pub peer_req: Vec<Reported>,
}

/// One feature only the phone can turn on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PhoneStep {
    pub key: &'static str,
    /// `None`: the phone has not said.
    pub on: Option<bool>,
    pub ask: Option<crate::device_links::asks::AskState>,
}

impl PhoneFacts {
    /// Its build said what it can do, and `cap` is not in it.
    pub(crate) fn lacks(&self, cap: &str) -> bool {
        !self.peer_caps.is_empty() && !self.peer_caps.iter().any(|has| has == cap)
    }

    pub(crate) fn from_device(device: &DeviceView) -> Self {
        let settings = crate::device_links::config::app_settings();
        Self {
            id: device.id.clone(),
            name: device.name.clone(),
            reach: match device.status {
                DeviceStatus::Paired if device.feature_transport_ready && device.quiet => {
                    Reach::Checking
                }
                DeviceStatus::Paired if device.feature_transport_ready => Reach::Ready,
                DeviceStatus::Paired if device.gave_up() => Reach::Offline,
                DeviceStatus::Paired => Reach::Connecting,
                _ => Reach::Offline,
            },
            incoming: device.incoming_capabilities.clone(),
            terminal_access: device.terminal_access,
            unlock_on: settings.unlocks_from(&device.id),
            control_approved: crate::device_links::config::remote_desktop_token(&device.id)
                .is_some(),
            glide_here: settings
                .glide
                .as_ref()
                .is_some_and(|glide| glide.device == device.id),
            glide_off_there: crate::device_links::glide::phone_allows(&device.id) == Some(false),
            glide_locked: crate::device_links::glide::phone_locked(&device.id),
            glide_service_off: crate::device_links::glide::phone_needs_service(&device.id),
            glide_ask: crate::device_links::glide::phone_ask(&device.id),
            notification_access: device.notification_access,
            reports: crate::device_links::asks::phone_reports(&device.id),
            steps: crate::device_links::asks::TO_PHONE
                .iter()
                .map(|(key, _)| PhoneStep {
                    key,
                    on: crate::device_links::asks::phone_on(&device.id, key),
                    ask: crate::device_links::asks::phone_ask(&device.id, key),
                })
                .collect(),
            asked: crate::device_links::asks::incoming()
                .into_iter()
                .filter(|ask| ask.device == device.id)
                .map(|ask| ask.key)
                .collect(),
            permissions: device.permissions.clone(),
            peer_caps: device.peer_caps.clone(),
            blockers: device.blockers.clone(),
            peer_req: device.peer_req.clone(),
        }
    }
}

/// Everything [`missing`] reads.
#[derive(Debug, Clone, Default)]
pub(crate) struct Facts {
    pub phone: Option<PhoneFacts>,
    /// The capability probe's rows (empty until it has run).
    pub checks: Vec<Check>,
    pub distro: Option<Distro>,
    pub start_at_login: bool,
    /// DeskLink's top-bar extension; `None` where GNOME is not running.
    pub extension: Option<ExtensionStatus>,
    /// Glide waits for the person instead of asking again.
    pub glide_can_ask_again: bool,
    /// The desktop's input-capture dialog is up now.
    pub glide_asking: bool,
}

impl Facts {
    /// This computer and `device`, as they are now.
    pub(crate) fn now(device: Option<&DeviceView>) -> Self {
        let glide = crate::device_links::glide::status();
        Self {
            phone: device
                .filter(|device| device.trusted)
                .map(PhoneFacts::from_device),
            checks: crate::platform::report()
                .map(|rows| rows.to_vec())
                .unwrap_or_default(),
            distro: crate::platform::distro(),
            start_at_login: crate::device_links::config::app_settings()
                .start_at_login
                .unwrap_or(true),
            #[cfg(target_os = "linux")]
            extension: crate::shell_dbus::extension_possible()
                .then(crate::shell_dbus::extension_status),
            #[cfg(not(target_os = "linux"))]
            extension: None,
            glide_can_ask_again: glide.can_ask_again,
            glide_asking: glide.asking,
        }
    }

    fn check(&self, id: &str) -> Option<&Check> {
        self.checks.iter().find(|check| check.id == id)
    }

    /// The command that installs what `check` misses, if it misses anything.
    pub(crate) fn install(&self, check: &Check) -> Option<String> {
        check
            .install
            .filter(|_| check.level != Level::Ok)
            .and_then(|packages| packages.command(self.distro))
    }
}

/// The setup step's title for the media checks that are not ok: only what is
/// actually missing is named.
pub(crate) fn plugins_title(ids: &[&str]) -> &'static str {
    match (ids.contains(&"sound"), ids.iter().any(|id| *id != "sound")) {
        (true, false) => "Sound support is missing",
        (false, _) => "Video support is missing",
        (true, true) => "Video and sound support is missing",
    }
}

#[cfg(debug_assertions)]
thread_local! {
    /// `no-needs on` (debug verb): nothing is missing, whatever this host lacks.
    pub(crate) static DEBUG_NO_NEEDS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Everything still missing, this computer's first, then the phone's, in a
/// fixed order. Empty when all is set up.
pub(crate) fn missing(facts: &Facts) -> Vec<Need> {
    // Debug builds, for screenshots: `no-needs on` shows a set-up computer.
    #[cfg(debug_assertions)]
    if DEBUG_NO_NEEDS.with(|flag| flag.get()) {
        return Vec::new();
    }
    let mut needs = Vec::new();
    let copy = |check: &Check| facts.install(check).map_or(Fix::None, Fix::Copy);

    // Not where the desktop starts nothing at login (sway, Hyprland, i3):
    // Settings says what to add to the compositor's config instead.
    let autostart_works = facts
        .check("autostart")
        .is_none_or(|check| check.level == Level::Ok);
    if !facts.start_at_login && autostart_works {
        needs.push(Need {
            id: "start-at-login",
            on_phone: false,
            title: "Start at login is off".into(),
            detail: "Your device can reach this computer after a restart only if DeskLink starts \
                     at login."
                .into(),
            fix: Fix::StartAtLogin,
            allow: Some(Allow::StartAtLogin),
        });
    }
    if let Some(check) = facts
        .check("notifications")
        .filter(|check| check.level != Level::Ok)
    {
        needs.push(Need {
            id: "notifications",
            on_phone: false,
            title: "This desktop cannot show notifications".into(),
            detail: format!(
                "Your device's notifications and DeskLink's alerts need one to show here.{}",
                facts
                    .install(check)
                    .map(|_| format!("\n{}", INSTALL_HINT))
                    .unwrap_or_default()
            ),
            fix: copy(check),
            allow: None,
        });
    }
    let plugins: Vec<&Check> = ["link", "view", "sound"]
        .iter()
        .filter_map(|id| facts.check(id))
        .filter(|check| check.level != Level::Ok)
        .collect();
    if !plugins.is_empty() {
        let mut commands: Vec<String> = Vec::new();
        for command in plugins.iter().filter_map(|check| facts.install(check)) {
            if !commands.contains(&command) {
                commands.push(command);
            }
        }
        let detail = plugins
            .iter()
            .map(|check| check.detail.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        needs.push(Need {
            id: "plugins",
            on_phone: false,
            title: plugins_title(&plugins.iter().map(|check| check.id).collect::<Vec<_>>()).into(),
            detail: if commands.is_empty() {
                detail
            } else {
                format!("{detail}\n{}", INSTALL_HINT)
            },
            fix: if commands.is_empty() {
                Fix::None
            } else {
                Fix::Copy(commands.join("\n"))
            },
            allow: None,
        });
    }
    match facts.extension {
        Some(ExtensionStatus::Off) => needs.push(Need {
            id: "extension",
            on_phone: false,
            title: "The top bar menu is off".into(),
            detail: format!(
                "Your device's battery, connection and quick actions in GNOME's top bar. {}",
                EXTENSION_NOTE
            ),
            fix: Fix::TurnOnExtension,
            allow: Some(Allow::Extension),
        }),
        Some(ExtensionStatus::NeedsLogin) => needs.push(Need {
            id: "extension",
            on_phone: false,
            title: "The top bar menu needs you to log in again".into(),
            detail: "It is installed. GNOME shows it after you log out and back in.".into(),
            fix: Fix::LogOut,
            allow: None,
        }),
        Some(ExtensionStatus::OutOfDate) => needs.push(Need {
            id: "extension",
            on_phone: false,
            title: "The top bar menu needs a newer DeskLink".into(),
            detail: "This GNOME is newer than the menu supports. Update DeskLink to get it.".into(),
            fix: Fix::None,
            allow: None,
        }),
        _ => {}
    }

    let Some(phone) = &facts.phone else {
        return needs;
    };
    let name = &phone.name;
    // What the phone asks this computer for: Allow or Not now, here.
    needs.extend(asked_needs(phone));
    // A computer has no terminal client and no unlock approval: nothing to turn on for it, and
    // its row says "Not available" in Settings (an unknown peer, no caps yet, is not "lacking").
    let lacks = |cap: &str| phone.lacks(cap);
    if !phone.terminal_access && !lacks("terminal.client") {
        needs.push(Need {
            id: "terminal-access",
            on_phone: false,
            title: format!("Terminal access is off for {name}"),
            detail: format!("Open and share terminals from {name}, and use Hand off."),
            fix: Fix::OpenSettings(PRIVACY_PAGE),
            allow: Some(Allow::TerminalAccess(phone.id.clone())),
        });
    }
    if !phone.unlock_on
        && !crate::device_links::caps::lacks(crate::core::caps::NO_UNLOCK_CAP)
        && !lacks("unlock.approve")
        && facts
            .check("lock")
            .is_some_and(|check| check.level == Level::Ok)
    {
        needs.push(Need {
            id: "unlock",
            on_phone: false,
            title: format!("Unlock with {name} is off"),
            detail: format!(
                "Unlock this computer from {name} while both are on this network; you approve \
                 it on the phone each time."
            ),
            fix: Fix::OpenSettings(PRIVACY_PAGE),
            allow: Some(Allow::Unlock(phone.id.clone())),
        });
    }
    if !phone.control_approved
        && facts
            .check("share")
            .is_some_and(|check| check.level == Level::Ok)
    {
        needs.push(Need {
            id: "screen-control",
            on_phone: false,
            title: format!("Control from {name} is not approved yet"),
            detail: format!(
                "Approve it once here{}. {name} can then see and control this screen until DeskLink \
                 restarts, with nobody at the computer.",
                if cfg!(not(target_os = "linux")) {
                    ""
                } else {
                    " (on GNOME, with Allow Remote Interaction on)"
                }
            ),
            fix: Fix::ApproveControl(phone.id.clone()),
            allow: None,
        });
    }
    if phone.glide_here && phone.glide_locked {
        // An instruction, not a fix: nothing here can unlock the phone.
        needs.push(Need {
            id: "glide-phone",
            on_phone: true,
            title: crate::device_links::glide::unlock_words(name),
            detail: format!(
                "Glide waits while {name} is locked and works again once it is unlocked."
            ),
            fix: Fix::None,
            allow: None,
        });
    } else if phone.glide_here && phone.glide_service_off {
        needs.push(glide_service_off(phone));
    } else if phone.glide_here && phone.glide_off_there {
        needs.push(glide_off_there(phone));
    }
    if phone.glide_here && facts.glide_asking {
        needs.push(Need {
            id: "glide",
            on_phone: false,
            title: "Glide is asking for permission".into(),
            detail:
                "Allow it in the Capture Input dialog to move your mouse across to the device. \
                     No dialog? Ask again."
                    .into(),
            fix: Fix::AskGlideAgain,
            allow: None,
        });
    } else if phone.glide_here && facts.glide_can_ask_again {
        needs.push(Need {
            id: "glide",
            on_phone: false,
            title: "Glide is paused".into(),
            detail: format!(
                "Turn it on again and allow the dialog, so your mouse can move across to {name}."
            ),
            fix: Fix::AskGlide,
            allow: Some(Allow::AskGlide),
        });
    }
    needs.extend(reported_needs(phone));
    if let Some(need) = phone_step(phone, "notifications") {
        needs.push(need);
    } else if phone.notification_access == Some(false) && !phone.reports {
        // An older phone: it cannot be asked, so the words say where.
        needs.push(Need {
            id: "phone-notification-access",
            on_phone: true,
            title: format!("On {name}: allow notification access"),
            detail: format!(
                "So {name}'s notifications show here. On the device, open DeskLink, then \
                 Settings, Permissions, Notification access."
            ),
            fix: Fix::None,
            allow: None,
        });
    }
    needs
}

/// Glide is allowed on the phone but its accessibility service is off: the
/// step there, and "Ask on device" for control where its build takes it (that
/// ask opens the Accessibility settings there).
pub(crate) fn glide_service_off(phone: &PhoneFacts) -> Need {
    let name = &phone.name;
    let askable = phone.reports && phone.steps.iter().any(|step| step.key == "control");
    Need {
        id: "glide-phone",
        on_phone: true,
        title: crate::device_links::glide::service_words(name),
        detail: format!(
            "Android turned DeskLink's accessibility access off (it does after an update or a \
             force stop). Glide needs it on {name}."
        ),
        fix: if askable {
            Fix::AskPhone(phone.id.clone(), "control", false)
        } else {
            Fix::None
        },
        allow: None,
    }
}

/// Glide is on here but off on the phone: what to do there, and "Ask on
/// phone" when its build can show the prompt (an older one: the words only).
fn glide_off_there(phone: &PhoneFacts) -> Need {
    use crate::device_links::glide::PhoneAsk;
    let name = &phone.name;
    // While the prompt is up on the phone there is nothing to press here.
    let askable = crate::device_links::glide::can_ask_phone(&phone.incoming)
        && phone.glide_ask != Some(PhoneAsk::Waiting);
    Need {
        id: "glide-phone",
        on_phone: true,
        title: match phone.glide_ask {
            Some(ask) => crate::device_links::glide::ask_words(name, ask),
            None => format!("Glide is off on {name}"),
        },
        detail: if phone.glide_ask == Some(crate::device_links::asks::AskState::Waiting) {
            format!("The request is in {name}'s notifications.")
        } else if askable {
            format!("Tap Allow on {name} when it asks.")
        } else {
            // An older phone cannot be asked: the words say where.
            format!(
                "On {name}, open DeskLink, then Settings, Control, and turn on control from this \
                 computer."
            )
        },
        fix: if askable {
            Fix::AskPhone(phone.id.clone(), "glide", phone.glide_ask.is_some())
        } else {
            Fix::None
        },
        allow: None,
    }
}

/// What `phone` asks this computer to turn on (Ask on computer), each with
/// Allow (and Not now in the rows).
pub(crate) fn asked_needs(phone: &PhoneFacts) -> Vec<Need> {
    phone
        .asked
        .iter()
        .filter_map(|key| {
            let title = crate::device_links::asks::prompt(&phone.name, key)?;
            Some(ask_need(&phone.id, &phone.name, title, key))
        })
        .collect()
}

/// Every phone's ask waiting here, for the top of Home: the phone shown there
/// is often not the one asking.
pub(crate) fn waiting_asks(devices: &[DeviceView]) -> Vec<Need> {
    ask_rows(devices, &crate::device_links::asks::incoming())
        .into_iter()
        .filter_map(|(title, id, key)| {
            let name = &devices.iter().find(|device| device.id == id)?.name;
            Some(ask_need(&id, name, title, key))
        })
        .collect()
}

pub(crate) fn ask_need(id: &str, name: &str, title: String, key: &'static str) -> Need {
    Need {
        id: "phone-asks",
        on_phone: false,
        title,
        detail: format!("Allow turns it on for {name}. Nothing changes until you do."),
        fix: Fix::AllowAsk(id.to_string(), key),
        allow: None,
    }
}

/// Every ask either way for Find anything: the phone's asks, then each
/// feature only the phone can turn on that is off there.
pub(crate) fn ask_needs(phone: &PhoneFacts) -> Vec<Need> {
    let mut needs = asked_needs(phone);
    needs.extend(
        crate::device_links::asks::TO_PHONE
            .iter()
            .filter_map(|(key, _)| phone_step(phone, key)),
    );
    needs
}

/// The need's id for a phone feature (the existing ones keep theirs).
fn step_id(key: &str) -> &'static str {
    match key {
        "glide" => "glide-phone",
        "notifications" => "phone-notification-access",
        "contacts" => "phone-contacts",
        "calls" => "phone-calls",
        "media" => "phone-media",
        "photos" => "phone-photos",
        "dnd" => "phone-dnd",
        "control" => "phone-control",
        _ => "phone-clipboard",
    }
}

/// What is off on the phone, in a line.
fn step_off_words(key: &str, name: &str) -> String {
    match key {
        "glide" => format!("Glide is off on {name}"),
        "notifications" => format!("{name}'s notifications are off"),
        "contacts" => format!("Contacts are off on {name}"),
        "calls" => format!("Calls are off on {name}"),
        "media" => format!("Music controls are off on {name}"),
        "photos" => format!("Photos are off on {name}"),
        "dnd" => format!("Do Not Disturb sharing needs access on {name}"),
        "control" => format!("Control of {name}'s screen is off"),
        _ => format!("Clipboard sharing is off on {name}"),
    }
}

/// A feature only the phone can turn on (`asks::TO_PHONE`), off there: the
/// need with "Ask on device" (a prompt on the phone, where the person
/// decides), or where the ask stands. `None` while it is on, or when the
/// phone has not said (an older build, or no report yet).
pub(crate) fn phone_step(phone: &PhoneFacts, key: &str) -> Option<Need> {
    use crate::device_links::asks::AskState;
    let step = phone.steps.iter().find(|step| step.key == key)?;
    if step.on != Some(false) || !(phone.reports || key == "glide") {
        return None;
    }
    // "Not now" is an answer: the feature is not wanted, so it is not a step.
    if step.ask == Some(AskState::Declined) {
        return None;
    }
    let name = &phone.name;
    let waiting = step.ask == Some(AskState::Waiting);
    Some(Need {
        id: step_id(key),
        on_phone: true,
        title: match step.ask {
            Some(state) => crate::device_links::asks::words(state, name),
            None => step_off_words(key, name),
        },
        detail: match step.ask {
            Some(AskState::Waiting) => format!("The request is in {name}'s notifications."),
            Some(AskState::Blocked) => format!(
                "The request waits at the top of DeskLink on {name}. Ask again sends it again."
            ),
            _ => format!("Tap Allow on {name} when it asks."),
        },
        fix: if waiting {
            Fix::None
        } else {
            Fix::AskPhone(phone.id.clone(), step.key, step.ask.is_some())
        },
        allow: None,
    })
}

impl Need {
    /// A need that only carries a fix to run (a notification's button).
    pub(crate) fn just(fix: Fix) -> Need {
        Need {
            id: "fix",
            on_phone: false,
            title: String::new(),
            detail: String::new(),
            fix,
            allow: None,
        }
    }

    /// The need a [`Blocker`] stands for (`evaluate`): its reason as the
    /// line, its fix as the button where this computer can do it.
    pub(crate) fn from_blocker(blocker: &Blocker, phone: &PhoneFacts, key: Key) -> Need {
        let name = &phone.name;
        let here = blocker.side == Side::Here;
        let subject = if here { "this computer" } else { name.as_str() };
        let detail = match (blocker.side, blocker.kind, blocker.fix) {
            (Side::Peer, ReqKind::Unsupported | ReqKind::Capability, _) => {
                format!("Update DeskLink on {name} to use it.")
            }
            (Side::Peer, ReqKind::Locked, _) => {
                format!("This works again as soon as {name} is unlocked.")
            }
            (Side::Peer, _, Some(fix)) => {
                format!("{name} asks to {}: choose Allow there.", fix.words())
            }
            (Side::Peer, ..) => format!("This works again as soon as {name} is set up."),
            (Side::Here, _, Some(fix)) => format!("To fix it: {}.", fix.words()),
            (Side::Here, ..) => "Fix it in this computer's settings.".to_string(),
        };
        let asked = match (blocker.side, blocker.fix) {
            (Side::Peer, Some(fix)) if blocker.action == FixKind::Ask => Some((
                fix,
                crate::device_links::fix_ask::outcome(&phone.id, key, &blocker.id, true),
            )),
            _ => None,
        };
        let waiting = matches!(
            asked,
            Some((_, Some(crate::device_links::fix_ask::Outcome::Waiting)))
        );
        Need {
            id: match blocker.kind {
                ReqKind::Link => "reach",
                ReqKind::Capability | ReqKind::Unsupported => "phone-update",
                _ => "peer-permission",
            },
            on_phone: !here,
            title: if waiting {
                format!("Waiting for {name}")
            } else {
                blocker.reason.words(subject)
            },
            detail,
            fix: match (blocker.side, blocker.fix) {
                (Side::Peer, _) if waiting => Fix::None,
                (Side::Peer, Some(fix)) if asked.is_some() => {
                    Fix::Request(phone.id.clone(), key, blocker.id.clone(), fix)
                }
                (Side::Here, Some(HealthFix::PortalRestart)) => Fix::RestartPortal,
                (Side::Here, Some(HealthFix::ExtensionEnable)) => Fix::TurnOnExtension,
                (
                    Side::Here,
                    Some(
                        HealthFix::PasswordSet | HealthFix::TerminalAccess | HealthFix::OpenPrivacy,
                    ),
                ) => Fix::OpenSettings(PRIVACY_PAGE),
                _ => Fix::None,
            },
            allow: None,
        }
    }
}

/// What stops `key` with `phone` now (`evaluate`, read from
/// `PhoneFacts::blockers`) as a need: `None` when it can work, while it is
/// connecting or not on this build (the reach and the update say that), and
/// when the peer has not said (never a block: an older build works). A
/// peer's switch is the existing one-tap ask for the features
/// `asks::TO_PHONE` knows (with where it stands), and nothing for the rest:
/// a `screen` the phone has off is not a need, viewing is itself the request.
pub(crate) fn health_need(phone: &PhoneFacts, key: Key) -> Option<Need> {
    let (_, blocker) = phone.blockers.iter().find(|(known, _)| *known == key)?;
    match (blocker.side, blocker.kind) {
        (_, ReqKind::Link | ReqKind::Capability | ReqKind::Unknown) => None,
        (Side::Peer, ReqKind::Switch) => phone_step(phone, key.wire()),
        _ => Some(Need::from_blocker(blocker, phone, key)),
    }
}

/// What the phone reports it needs that only it can fix (a service, a power
/// setting, an OS permission), once each, for the "Finish setting up" list.
/// Its locked screen is not a step.
pub(crate) fn reported_needs(phone: &PhoneFacts) -> Vec<Need> {
    let mut seen: Vec<String> = Vec::new();
    let wide = crate::core::permissions::health::device_wide(&phone.peer_req);
    phone
        .blockers
        .iter()
        .cloned()
        .chain(wide.map(|blocker| (Key::ALL[0], blocker)))
        .filter(|(_, blocker)| {
            blocker.side == Side::Peer
                && !matches!(
                    blocker.kind,
                    ReqKind::Link
                        | ReqKind::Capability
                        | ReqKind::Unknown
                        | ReqKind::Switch
                        | ReqKind::Locked
                        | ReqKind::Unsupported
                )
        })
        .filter(|(_, blocker)| {
            let new = !seen.contains(&blocker.id);
            seen.push(blocker.id.clone());
            new
        })
        .map(|(key, blocker)| Need::from_blocker(&blocker, phone, key))
        .collect()
}

/// "Not available on <peer>": the pair cannot do this at all (the
/// compatibility matrix), so the tile or row stays, greyed, with this and no
/// fix. Never hidden, never a button that is refused after a click.
pub(crate) fn not_available(name: &str) -> Need {
    Need {
        id: "not-available",
        on_phone: false,
        title: format!("Not available on {name}"),
        detail: format!("{name} does not have this, so there is nothing to turn on or fix."),
        fix: Fix::None,
        allow: None,
    }
}

/// The permission key a packet type is used for, where the matrix has a row.
pub(crate) fn key_of_packet(packet: &str) -> Option<Key> {
    use crate::device_links::packet::*;
    Some(match packet {
        PACKET_TYPE_SHARE_REQUEST => Key::Files,
        PACKET_TYPE_CLIPBOARD => Key::Clipboard,
        PACKET_TYPE_NOTIFICATION => Key::Notifications,
        PACKET_TYPE_TELEPHONY_REQUEST => Key::Calls,
        PACKET_TYPE_MPRIS_REQUEST => Key::Media,
        PACKET_TYPE_SHARE_INPUT_DEVICES_REQUEST => Key::Glide,
        PACKET_TYPE_CONTACTS_REQUEST_ALL_UIDS_TIMESTAMPS
        | PACKET_TYPE_CONTACTS_REQUEST_VCARDS_BY_UID => Key::Contacts,
        _ => return None,
    })
}

pub(crate) fn row_not_available(phone: &PhoneFacts, key: Key) -> bool {
    use crate::device_links::permissions::{Effective, Why};
    phone
        .permissions
        .iter()
        .any(|row| row.key == key && row.effective == Effective::Disabled(Why::NotAvailable))
}

/// What an unavailable action is blocked by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Feature {
    /// Anything sent to the phone as this packet type.
    Send(&'static str),
    /// Lock here and carry on in the newest terminal on the phone.
    HandOff,
}

/// Why `feature` cannot run on `phone` now, as a need with its fix; `None`
/// when it can. Reachability first, then what the phone's build takes, then
/// the feature's own requirements. No open terminal does not block Hand off:
/// it offers to start one ([`crate::window`]).
pub(crate) fn blocker(feature: Feature, phone: &PhoneFacts) -> Option<Need> {
    let name = &phone.name;
    match phone.reach {
        Reach::Offline => {
            return Some(Need {
                id: "reach",
                on_phone: false,
                title: format!("Can't reach {name}"),
                detail: format!(
                    "Check that {name} is on, with DeskLink open, and on your network."
                ),
                fix: Fix::Reconnect(phone.id.clone()),
                allow: None,
            })
        }
        Reach::Connecting => {
            return Some(Need {
                id: "reach",
                on_phone: false,
                title: format!("Connecting to {name}…"),
                detail: "This works as soon as the device is connected.".into(),
                fix: Fix::None,
                allow: None,
            })
        }
        Reach::Checking => {
            return Some(Need {
                id: "reach",
                on_phone: false,
                title: format!("Checking the connection to {name}…"),
                detail: "This works again as soon as the device answers.".into(),
                fix: Fix::None,
                allow: None,
            })
        }
        Reach::Ready => {}
    }
    match feature {
        // The pair cannot do it at all: greyed with the reason, before any
        // question of the phone's build or permission.
        Feature::Send(packet)
            if key_of_packet(packet).is_some_and(|key| row_not_available(phone, key))
                || (packet == PACKET_TYPE_MOUSEPAD_REQUEST
                    && row_not_available(phone, Key::Screen)) =>
        {
            Some(not_available(name))
        }
        // Hand off continues in a terminal the peer attaches to: a peer
        // without the terminal client (a computer, for now) cannot.
        Feature::HandOff
            if !phone.peer_caps.is_empty()
                && !phone.peer_caps.iter().any(|cap| cap == "terminal.client") =>
        {
            Some(not_available(name))
        }
        Feature::Send(packet) if !phone.incoming.iter().any(|known| known == packet) => {
            Some(Need {
                id: "phone-update",
                on_phone: true,
                title: format!("{name}'s DeskLink can't do this yet"),
                detail: format!("Update DeskLink on {name} to use it."),
                fix: Fix::None,
                allow: None,
            })
        }
        // What stops the feature itself: here or on the phone (`evaluate`).
        Feature::Send(packet) => (if packet == PACKET_TYPE_MOUSEPAD_REQUEST {
            Some(Key::Screen)
        } else {
            key_of_packet(packet)
        })
        .and_then(|key| health_need(phone, key)),
        Feature::HandOff if !phone.terminal_access => Some(Need {
            id: "terminal-access",
            on_phone: false,
            title: format!("Needs terminal access for {name}"),
            detail: format!("Hand off opens your newest terminal on {name}, so it needs access."),
            fix: Fix::OpenSettings(PRIVACY_PAGE),
            allow: Some(Allow::TerminalAccess(phone.id.clone())),
        }),
        Feature::HandOff => None,
    }
}

/// The short words a tile's hint line shows for `need`.
pub(crate) fn short(need: &Need) -> &'static str {
    match need.id {
        "reach" if need.fix == Fix::None && need.title.starts_with("Checking") => {
            "Checking connection…"
        }
        "reach" if need.fix == Fix::None => "Connecting…",
        "reach" => "Can't reach",
        "phone-update" => "Needs an update",
        "terminal-access" => "Needs access",
        "not-available" => "Not available",
        _ => "Needs a step",
    }
}

/// What "Allow all on this computer" will do, one line each, for the dialog
/// that asks first.
pub(crate) fn allow_all_lines(needs: &[Need]) -> Vec<String> {
    needs
        .iter()
        .filter_map(|need| {
            Some(match need.allow.as_ref()? {
                Allow::StartAtLogin => "Start at login".to_string(),
                Allow::TerminalAccess(_) | Allow::Unlock(_) => need
                    .title
                    .replace(" is off for ", " for ")
                    .replace(" is off", ""),
                Allow::Extension => {
                    "The top bar menu, which also allows GNOME user extensions (it shows after \
                     you log in again)"
                        .into()
                }
                Allow::AskGlide => "Glide asks the desktop for permission".into(),
            })
        })
        .collect()
}

/// `(line, device, key)` for each ask from a paired phone (tested).
pub(crate) fn ask_rows(
    devices: &[DeviceView],
    asks: &[crate::device_links::asks::Incoming],
) -> Vec<(String, String, &'static str)> {
    asks.iter()
        .filter_map(|ask| {
            let phone = devices
                .iter()
                .find(|device| device.trusted && device.id == ask.device)?;
            let line = crate::device_links::asks::prompt(&phone.name, ask.key)?;
            Some((line, ask.device.clone(), ask.key))
        })
        .collect()
}

/// What a page's redraw key is made of: each need's id, its words and its
/// button, so a row that goes from "Ask on device" to Waiting or Timed out
/// (same id) is drawn again.
pub(crate) fn key(needs: &[Need]) -> String {
    needs
        .iter()
        .map(|need| format!("{}:{}:{:?}", need.id, need.title, need.fix))
        .collect::<Vec<_>>()
        .join(",")
}

/// What a window does after [`act`]: says a line, shows a place, or gives words to the clipboard.
#[derive(Debug, Default, PartialEq, Eq, serde::Serialize)]
pub(crate) struct Acted {
    pub say: Option<String>,
    pub show: Option<Place>,
    pub copy: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub(crate) enum Place {
    Files,
    /// A Settings subpage.
    Settings(usize),
}

impl Acted {
    fn say(words: impl Into<String>) -> Self {
        Self {
            say: Some(words.into()),
            ..Self::default()
        }
    }
}

/// Does `fix`. What only a desktop's own window can do (the top bar menu, logging out, its Approve dialog, answering an
/// ask) is that window's and does nothing here.
pub(crate) fn act(daemon: &DaemonHandle, fix: &Fix) -> Acted {
    match fix {
        Fix::None
        | Fix::TurnOnExtension
        | Fix::LogOut
        | Fix::RestartPortal
        | Fix::ApproveControl(_)
        | Fix::AllowAsk(..) => Acted::default(),
        Fix::StartAtLogin => {
            daemon.send(DaemonCommand::SetStartAtLogin(true));
            Acted::say("Turning on start at login")
        }
        Fix::OpenSettings(index) => Acted {
            show: Some(Place::Settings(*index)),
            ..Acted::default()
        },
        Fix::AskGlide | Fix::AskGlideAgain => {
            crate::device_links::glide::ask_again();
            Acted::say("Asking for permission")
        }
        Fix::AskPhone(id, key, _) => {
            use crate::device_links::asks::{ask_phone, phone_ask, AskState};
            Acted::say(if !ask_phone(id, key, true) {
                "Already asked. Check the device"
            } else if phone_ask(id, key) == Some(AskState::Undelivered) {
                "Can't reach the device right now. It will ask once it is connected"
            } else {
                "Asking the device. Tap Allow on it"
            })
        }
        Fix::Request(id, key, req, fix) => {
            use crate::device_links::fix_ask::{ask, Ask};
            Acted::say(match ask(id, *key, req, *fix, true) {
                Ask::Sent => "Asking the device. Tap Fix on it",
                Ask::Queued => "Can't reach the device right now. It will ask once it is connected",
                Ask::Pending => "Already asked. Check the device",
                Ask::Limited => "Asked a few times already. Try again later",
                Ask::Unsupported => "That device's DeskLink can't be asked this yet",
            })
        }
        Fix::TurnOnGlide(id) => {
            let devices = daemon.devices();
            let moved = crate::device_links::glide::moved_words(
                crate::device_links::config::app_settings()
                    .glide
                    .as_ref()
                    .map(|glide| glide.device.as_str()),
                id,
                |device| {
                    devices
                        .iter()
                        .find(|view| view.id == device)
                        .map(|view| view.name.clone())
                },
            );
            daemon.send(DaemonCommand::SetGlide(
                id.clone(),
                Some(crate::device_links::glide::Edge::Right),
            ));
            Acted {
                say: Some(
                    moved.unwrap_or_else(|| "Glide turned on. Choose where the device sits".into()),
                ),
                show: Some(Place::Settings(CONTROL_PAGE)),
                copy: None,
            }
        }
        Fix::TurnOnBucket(id) => {
            if crate::device_links::folders::turn_on_bucket(id) {
                Acted {
                    show: Some(Place::Files),
                    ..Acted::say("Turning on the Bucket")
                }
            } else {
                Acted::say("Could not turn on the Bucket")
            }
        }
        Fix::TurnOnHere(id, switch) => {
            let (command, said) = switch.on(id.clone());
            daemon.send(command);
            Acted::say(said)
        }
        Fix::Reconnect(id) => {
            daemon.send(DaemonCommand::Reconnect(id.clone()));
            Acted::default()
        }
        Fix::Copy(command) => Acted {
            copy: Some(command.clone()),
            ..Acted::say("Command copied. Run it, then restart DeskLink so it notices")
        },
    }
}

/// Whether the window offers what `packet_type` does for `device`: this
/// build sends it, the phone's identity lists it, and for the phone-screen
/// capability the effective screen permission is not a refusal (its build
/// lacks it after the handover, or it reports the screen blocked). While the
/// handover is pending the tile stays and says "Connecting…".
pub(crate) fn can_send_feature(device: &DeviceView, packet_type: &str) -> bool {
    use crate::device_links::permissions::{Effective, Why};
    crate::device_links::features::FeatureRegistry::desktop()
        .outgoing_capabilities()
        .iter()
        .any(|capability| capability == packet_type)
        && device
            .incoming_capabilities
            .iter()
            .any(|capability| capability == packet_type)
        && !(packet_type == PACKET_TYPE_MOUSEPAD_REQUEST
            && matches!(
                device.permission(Key::Screen),
                Some(Effective::Disabled(Why::Peer(_) | Why::Here(_)))
            ))
}
