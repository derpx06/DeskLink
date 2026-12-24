//! What is still missing, for this computer and the selected phone, and the
//! one fix for each: the one list behind Home's "Finish setting up" card,
//! Settings' "Finish setting up" group, and the reason every unavailable
//! tile, menu row and palette action gives when it is clicked.
//!
//! [`missing`] and [`blocker`] are pure: the facts come in a [`Facts`], so a
//! test fakes any computer and phone. Phone-side items are only what the
//! phone reports (today its notification access); nothing here sends a
//! packet the protocol does not already have.

use adw::prelude::*;

use crate::core::permissions::health::{
    Blocker, Fix as HealthFix, FixKind, Reported, ReqKind, Side,
};
use crate::device_links::daemon::{DaemonCommand, DaemonHandle};
use crate::device_links::device::{DeviceStatus, DeviceView};
use crate::device_links::packet::PACKET_TYPE_MOUSEPAD_REQUEST;
use crate::device_links::permissions::Key;
use crate::platform::{Check, Distro, Level};
use crate::shell_dbus::ExtensionStatus;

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
    /// Where the last "Ask on phone" stands.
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
    pub(super) fn lacks(&self, cap: &str) -> bool {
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
            extension: crate::shell_dbus::extension_possible()
                .then(crate::shell_dbus::extension_status),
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
fn plugins_title(ids: &[&str]) -> &'static str {
    match (ids.contains(&"sound"), ids.iter().any(|id| *id != "sound")) {
        (true, false) => "Sound support is missing",
        (false, _) => "Video support is missing",
        (true, true) => "Video and sound support is missing",
    }
}

#[cfg(debug_assertions)]
thread_local! {
    /// `no-needs on` (debug verb): nothing is missing, whatever this host lacks.
    pub(super) static DEBUG_NO_NEEDS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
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
                    .map(|_| format!("\n{}", super::INSTALL_HINT))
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
                format!("{detail}\n{}", super::INSTALL_HINT)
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
                "Approve it once here (on GNOME, with Allow Remote Interaction on). {name} can then \
                 see and control this screen until DeskLink restarts, with nobody at the computer."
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
/// step there, and "Ask on phone" for control where its build takes it (that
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
    crate::desk_menu::ask_rows(devices, &crate::device_links::asks::incoming())
        .into_iter()
        .filter_map(|(title, id, key)| {
            let name = &devices.iter().find(|device| device.id == id)?.name;
            Some(ask_need(&id, name, title, key))
        })
        .collect()
}

fn ask_need(id: &str, name: &str, title: String, key: &'static str) -> Need {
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
/// need with "Ask on phone" (a prompt on the phone, where the person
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
                format!("{name} asks to {}: tap Allow there.", fix.words())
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
        detail: format!("{name} cannot do this."),
        fix: Fix::None,
        allow: None,
    }
}

/// The permission key a packet type is used for, where the matrix has a row.
fn key_of_packet(packet: &str) -> Option<Key> {
    use crate::device_links::packet::*;
    Some(match packet {
        PACKET_TYPE_SHARE_REQUEST => Key::Files,
        PACKET_TYPE_CLIPBOARD => Key::Clipboard,
        PACKET_TYPE_NOTIFICATION => Key::Notifications,
        PACKET_TYPE_TELEPHONY_REQUEST => Key::Calls,
        PACKET_TYPE_MPRIS_REQUEST => Key::Media,
        PACKET_TYPE_SHARE_INPUT_DEVICES_REQUEST => Key::Glide,
        PACKET_TYPE_LOCK_REQUEST => Key::Unlock,
        PACKET_TYPE_CONTACTS_REQUEST_ALL_UIDS_TIMESTAMPS
        | PACKET_TYPE_CONTACTS_REQUEST_VCARDS_BY_UID => Key::Contacts,
        _ => return None,
    })
}

fn row_not_available(phone: &PhoneFacts, key: Key) -> bool {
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
/// it offers to start one ([`super::overview::hand_off`]).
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

// ---- Doing it ------------------------------------------------------------------

/// Runs `need`'s fix from `anchor` (a widget in the main window).
pub(crate) fn run(anchor: &impl IsA<gtk::Widget>, need: &Need) {
    let Some(window) = anchor.root().and_downcast::<super::DesklinkWindow>() else {
        return;
    };
    let daemon = window.daemon();
    match &need.fix {
        Fix::None => {}
        Fix::StartAtLogin => match daemon {
            Some(daemon) => {
                daemon.send(DaemonCommand::SetStartAtLogin(true));
                window.show_feature_toast("Turning on start at login");
            }
            None => window.show_feature_toast("DeskLink is not ready yet. Try again"),
        },
        Fix::OpenSettings(index) => open_settings(&window, *index),
        Fix::AskGlide | Fix::AskGlideAgain => {
            crate::device_links::glide::ask_again();
            window.show_feature_toast("Asking for permission");
        }
        Fix::TurnOnExtension => super::turn_on_top_bar_menu(&window),
        Fix::RestartPortal => {
            crate::device_links::portal_health::restart();
            window.show_feature_toast("Restarting the screen sharing service");
        }
        Fix::LogOut => crate::shell_dbus::log_out(),
        Fix::ApproveControl(id) => super::prefs::approve_remote_control(&window, id),
        Fix::AskPhone(id, key, _) => {
            if crate::device_links::asks::ask_phone(id, key, true) {
                use crate::device_links::asks::{phone_ask, AskState};
                window.show_feature_toast(if phone_ask(id, key) == Some(AskState::Undelivered) {
                    "Can't reach the device right now. It will ask once it is connected"
                } else {
                    "Asking the device. Tap Allow on it"
                });
            } else {
                window.show_feature_toast("Already asked. Check the device");
            }
        }
        Fix::Request(id, key, req, fix) => {
            use crate::device_links::fix_ask::{ask, Ask};
            window.show_feature_toast(match ask(id, *key, req, *fix, true) {
                Ask::Sent => "Asking the device. Tap Fix on it",
                Ask::Queued => "Can't reach the device right now. It will ask once it is connected",
                Ask::Pending => "Already asked. Check the device",
                Ask::Limited => "Asked a few times already. Try again later",
                Ask::Unsupported => "That device's DeskLink can't be asked this yet",
            });
        }
        Fix::AllowAsk(id, key) => {
            if let Some(app) = window
                .application()
                .and_downcast::<crate::application::DesklinkApplication>()
            {
                app.answer_ask(id, key, true);
            }
        }
        Fix::TurnOnGlide(id) => {
            let mut moved = None;
            if let Some(daemon) = daemon {
                let devices = daemon.devices();
                moved = crate::device_links::glide::moved_words(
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
            }
            open_settings(&window, CONTROL_PAGE);
            window
                .show_feature_toast(&moved.unwrap_or_else(|| {
                    "Glide turned on. Choose where the device sits".to_string()
                }));
        }
        Fix::TurnOnBucket(id) => {
            if crate::device_links::folders::turn_on_bucket(id) {
                window.show_page("files");
                window.show_feature_toast("Turning on the Bucket");
            } else {
                window.show_feature_toast("Could not turn on the Bucket");
            }
        }
        Fix::TurnOnHere(id, switch) => {
            if let Some(daemon) = daemon {
                let (command, said) = switch.on(id.clone());
                daemon.send(command);
                window.show_feature_toast(said);
            }
        }
        Fix::Reconnect(id) => {
            if let Some(daemon) = daemon {
                daemon.send(DaemonCommand::Reconnect(id.clone()));
            }
        }
        Fix::Copy(command) => {
            window.clipboard().set_text(command);
            window
                .show_feature_toast("Command copied. Run it, then restart DeskLink so it notices");
        }
    }
    window.refresh_soon();
}

/// Settings at subpage `index` (the preferences window when no phone is
/// paired, so there is no Settings page).
fn open_settings(window: &super::DesklinkWindow, index: usize) {
    super::prefs::show_group(index);
    if !window.show_page("settings") {
        if let Some(app) = window.application() {
            app.activate_action("preferences", None);
        }
    }
}

/// Says why something is unavailable: the need in a dialog, with its fix as
/// the suggested response.
pub(crate) fn explain(anchor: &impl IsA<gtk::Widget>, need: &Need) {
    let dialog = crate::window::ui_kit::alert(Some(&need.title), Some(&need.detail));
    dialog.add_response(
        "close",
        if need.fix.label().is_some() {
            "Not now"
        } else {
            "OK"
        },
    );
    dialog.set_close_response("close");
    if let Some(label) = need.fix.label() {
        dialog.add_response("fix", label);
        dialog.set_response_appearance("fix", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("fix"));
    }
    let (need, anchor_weak) = (need.clone(), anchor.as_ref().downgrade());
    dialog.connect_response(Some("fix"), move |_, _| {
        if let Some(anchor) = anchor_weak.upgrade() {
            run(&anchor, &need);
        }
    });
    dialog.present(Some(anchor));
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

/// "Allow all on this computer": asks once, listing what it turns on, then
/// does each.
pub(crate) fn allow_all(anchor: &impl IsA<gtk::Widget>, daemon: &DaemonHandle, needs: &[Need]) {
    let allows: Vec<Allow> = needs.iter().filter_map(|need| need.allow.clone()).collect();
    if allows.is_empty() {
        return;
    }
    let body = allow_all_lines(needs)
        .iter()
        .map(|line| format!("• {line}"))
        .collect::<Vec<_>>()
        .join("\n");
    let dialog = crate::window::ui_kit::alert(
        Some("Allow all on this computer?"),
        Some(&format!("DeskLink turns these on:\n{body}")),
    );
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("allow", "Allow all");
    dialog.set_response_appearance("allow", adw::ResponseAppearance::Suggested);
    dialog.set_close_response("cancel");
    let daemon = daemon.clone();
    let anchor_weak = anchor.as_ref().downgrade();
    dialog.connect_response(Some("allow"), move |_, _| {
        for allow in &allows {
            match allow {
                Allow::StartAtLogin => daemon.send(DaemonCommand::SetStartAtLogin(true)),
                Allow::TerminalAccess(id) => {
                    daemon.send(DaemonCommand::SetTerminalAccess(id.clone(), true))
                }
                Allow::Unlock(id) => daemon.send(DaemonCommand::SetUnlockNearby(id.clone(), true)),
                // Told by its own message below: it can need a log out, or a yes to replace a
                // copy someone changed, and it must never be reported as done when it was not.
                Allow::Extension => {}
                Allow::AskGlide => crate::device_links::glide::ask_again(),
            }
        }
        if let Some(window) = anchor_weak
            .upgrade()
            .and_then(|anchor| anchor.root())
            .and_downcast::<super::DesklinkWindow>()
        {
            if allows
                .iter()
                .any(|allow| !matches!(allow, Allow::Extension))
            {
                window.show_feature_toast("Turning on");
            }
            window.refresh_soon();
            if allows.iter().any(|allow| matches!(allow, Allow::Extension)) {
                super::turn_on_top_bar_menu(&window);
            }
        }
    });
    dialog.present(Some(anchor));
}

/// The needs as rows: icon, what is missing, what it unlocks, and the fix
/// under the words (so a narrow window or large text keeps the words wide).
pub(crate) fn rows(needs: &[Need]) -> gtk::ListBox {
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["dl-row-group", "dl-needs"])
        .build();
    for need in needs {
        let (icon, tone) = if need.on_phone {
            (
                "desklink-device-phone-symbolic",
                super::ui_kit::Tone::Accent,
            )
        } else {
            ("desklink-info-symbolic", super::ui_kit::Tone::Accent)
        };
        let square = super::ui_kit::icon_square(icon, tone);
        square.set_valign(gtk::Align::Start);
        let text = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(4)
            .hexpand(true)
            .build();
        let line = |words: &str, classes: &[&str]| {
            gtk::Label::builder()
                .label(words)
                .wrap(true)
                .wrap_mode(gtk::pango::WrapMode::WordChar)
                .xalign(0.0)
                .css_classes(classes)
                .build()
        };
        text.append(&line(&need.title, &["dl-need-title"]));
        let detail = line(&need.detail, &["dl-secondary"]);
        // An install command is read and copied whole, with the mouse: not a
        // Tab stop (each one took the focus and selected all its words).
        detail.set_selectable(true);
        detail.set_focusable(false);
        text.append(&detail);
        if let Some(label) = need.fix.label() {
            let button = super::ui_kit::button(super::ui_kit::ButtonKind::Tonal, label, None);
            button.set_halign(gtk::Align::Start);
            button.set_margin_top(4);
            button.update_property(&[gtk::accessible::Property::Description(&need.title)]);
            let fix_need = need.clone();
            button.connect_clicked(move |button| run(button, &fix_need));
            if let Fix::AllowAsk(id, key) = &need.fix {
                // A phone's ask: Allow and Not now side by side.
                let both = gtk::Box::builder().spacing(8).margin_top(4).build();
                button.set_margin_top(0);
                both.append(&button);
                let not_now =
                    super::ui_kit::button(super::ui_kit::ButtonKind::Text, "Not now", None);
                not_now.update_property(&[gtk::accessible::Property::Description(&need.title)]);
                let (id, key) = (id.clone(), *key);
                not_now.connect_clicked(move |button| {
                    if let Some(app) = button
                        .root()
                        .and_downcast::<gtk::Window>()
                        .and_then(|window| window.application())
                        .and_downcast::<crate::application::DesklinkApplication>()
                    {
                        app.answer_ask(&id, key, false);
                    }
                });
                both.append(&not_now);
                text.append(&both);
            } else {
                text.append(&button);
            }
        }
        let content = gtk::Box::builder()
            .spacing(12)
            .css_classes(["dl-need"])
            .build();
        content.append(&square);
        content.append(&text);
        let row = gtk::ListBoxRow::builder()
            .activatable(false)
            .focusable(false)
            .child(&content)
            .build();
        row.set_widget_name(need.id);
        row.update_property(&[gtk::accessible::Property::Label(&need.title)]);
        list.append(&row);
    }
    list
}

thread_local! {
    /// What the person chose for the list (for this run); until then it is
    /// folded.
    static FOLDED: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Home's setup pill: a ring and "N steps to finish setting up", closed
/// until the person opens it; open, every step with its fix (a phone's ask
/// keeps its Allow / Not now), "Allow all on this computer" when any can be,
/// and "See all steps". `None` when nothing is missing.
pub(crate) fn card(daemon: &DaemonHandle, needs: &[Need]) -> Option<gtk::Box> {
    needs.first()?;
    let card = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .build();
    card.set_widget_name("finish-setup");
    let left = needs.len();
    let ring = gtk::DrawingArea::builder()
        .content_width(32)
        .content_height(32)
        .valign(gtk::Align::Center)
        .css_classes(["dl-setup-ring"])
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    ring.set_draw_func(|area, cr, w, h| {
        let colour = area.color();
        let (cx, cy) = (f64::from(w) / 2.0, f64::from(h) / 2.0);
        let radius = cx.min(cy) - 2.0;
        cr.set_line_width(4.0 * f64::from(w) / 36.0);
        let rgba = |a: f64| {
            cr.set_source_rgba(
                f64::from(colour.red()),
                f64::from(colour.green()),
                f64::from(colour.blue()),
                a,
            )
        };
        // A plain ring: the card does not know how many steps there were in
        // all, so no part of it claims progress (it was a fixed half arc).
        rgba(0.6);
        cr.arc(cx, cy, radius, 0.0, std::f64::consts::TAU);
        let _ = cr.stroke();
    });
    let words = if left == 1 {
        "1 step to finish setting up".to_string()
    } else {
        format!("{left} steps to finish setting up")
    };
    let line = gtk::Box::builder().spacing(12).build();
    line.append(&ring);
    let label = super::ellipsized(&words, &["home-pill-words"]);
    label.set_hexpand(true);
    line.append(&label);
    let chevron = gtk::Image::builder()
        .icon_name("desklink-chevron-right-symbolic")
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    line.append(&chevron);
    let pill = gtk::Button::builder()
        .css_classes(["home-pill"])
        .child(&line)
        .build();
    pill.update_property(&[gtk::accessible::Property::Label(&words)]);
    card.append(&pill);
    // Minimised until the person opens it (kept across redraws).
    let folded = FOLDED.with(|cell| cell.get()).unwrap_or(true);
    let body = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .css_classes(["home-steps"])
        .visible(!folded)
        .build();
    body.append(&rows(needs));
    if needs.iter().any(|need| need.allow.is_some()) {
        let all = super::ui_kit::button(
            super::ui_kit::ButtonKind::Primary,
            "Allow all on this computer",
            None,
        );
        all.set_halign(gtk::Align::Start);
        let (daemon, needs) = (daemon.clone(), needs.to_vec());
        all.connect_clicked(move |button| allow_all(button, &daemon, &needs));
        body.append(&all);
    }
    // The whole list of this computer's steps, done and not, in one layout.
    let see_all = super::ui_kit::button(super::ui_kit::ButtonKind::Text, "See all steps", None);
    see_all.set_halign(gtk::Align::Start);
    let daemon_for_setup = daemon.clone();
    see_all.connect_clicked(move |button| {
        super::onboarding::show_setup_dialog(&daemon_for_setup, button)
    });
    body.append(&see_all);
    card.append(&body);
    let open_now = body.clone();
    chevron.set_icon_name(Some(if folded {
        "desklink-chevron-right-symbolic"
    } else {
        "desklink-expand-more-symbolic"
    }));
    pill.connect_clicked(move |_| {
        let folded = open_now.is_visible();
        open_now.set_visible(!folded);
        FOLDED.with(|cell| cell.set(Some(folded)));
        chevron.set_icon_name(Some(if folded {
            "desklink-chevron-right-symbolic"
        } else {
            "desklink-expand-more-symbolic"
        }));
    });
    Some(card)
}

/// What a page's redraw key is made of: each need's id, its words and its
/// button, so a row that goes from "Ask on phone" to Waiting or Timed out
/// (same id) is drawn again.
pub(crate) fn key(needs: &[Need]) -> String {
    needs
        .iter()
        .map(|need| format!("{}:{}:{:?}", need.id, need.title, need.fix))
        .collect::<Vec<_>>()
        .join(",")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rule: wherever a feature is blocked, the person gets ONE action that
    /// does it (a fix button here, Ask on phone, Allow on a phone's ask, the
    /// desktop's own dialog, Copy command), never only instructions to go and do
    /// it by hand. Every production string that still reads like such an
    /// instruction is listed here with what goes with it, or why nothing can
    /// (tested: `every_instruction_to_do_it_by_hand_has_its_action`).
    const BY_HAND: &[(&str, &str)] = &[
        (
            "{name} did not answer. Open DeskLink on it",
            "a device that is not paired cannot be asked to open anything; the Pair button is beside it",
        ),
        (
            "Open DeskLink on your phone",
            "the pairing dialog's first step and the first page's sentence; the page has Show pairing code and Get the phone app",
        ),
        // The quit notice and the tour's last page are statements, not
        // instructions to do something by hand: the notice has its End all
        // terminals button and the page its three exits.
        (
            "terminal keeps running in the background. Open DeskLink to see it",
            "quit notice (one terminal); it carries the End all terminals button",
        ),
        (
            "keep running in the background. Open DeskLink to see",
            "quit notice; it carries the End all terminals button",
        ),
        (
            "You can replay this tour any time from Settings",
            "tour's last page; Settings > Help has the Welcome tour row",
        ),
        // A call notice on a server that draws no buttons: the Answer and
        // Decline buttons exist whenever it does (`with_hint`).
        // Glide's reasons (`why_not_armed`, `refusal_words`): the phone has not
        // answered, so nothing here can open DeskLink on it; the row says so.
        (
            "has not said whether Glide is allowed. Open DeskLink on",
            "Glide's waiting-for-the-phone reason; nothing on this side can ask a phone that has not answered",
        ),
        (
            "it did not answer. Open DeskLink on it",
            "Glide's refused-crossing reason when the phone did not answer; there is no one to ask",
        ),
        (
            "Open DeskLink to answer",
            "notification server without action buttons; the notice has Answer/Decline otherwise",
        ),
        // An older phone, which cannot be asked (no Ask report): the words alone.
        (
            "open DeskLink, then Settings, Control",
            "legacy phone build; Ask on phone otherwise",
        ),
        (
            "Settings, Permissions, Notification access.",
            "legacy phone build (notification access); Ask on phone otherwise",
        ),
        (
            "Turn on notification access in DeskLink on",
            "legacy phone build; set_step shows Ask on phone",
        ),
        // The shared "blocked" words: the phone's notifications cannot show the
        // request, which waits at the top of its app.
        (
            "open DeskLink there to allow",
            "asks.json words.blocked; Ask again",
        ),
        // The phone-screen window's control refusal from an older phone,
        // which cannot be asked for control (no "control" in its report).
        (
            "Turn it on there.",
            "legacy phone build (its own notification opens the setup); Ask on phone otherwise",
        ),
        // Panel applets: no desktop offers an API to add one; System check
        // shows the step and DeskLink falls back to notifications.
        ("Settings, Desktop, Panel", "no API: desktop panel applet"),
        ("Settings, Panel.", "no API: desktop panel applet"),
        // Not a blocked feature: the session notice's own click opens DeskLink.
        (
            "Open DeskLink to see more.",
            "notification click opens the window",
        ),
        // Only an update of the phone's app does it.
        (
            "update DeskLink on the device",
            "no remote action: an app update",
        ),
        // Steps only the phone can take, where the phone already shows its
        // own question or has nothing a computer could trigger.
        (
            "Open DeskLink on the device and choose where its Bucket goes",
            "the device shows its own Bucket question (folders offer)",
        ),
        (
            "Turn on the Bucket in DeskLink on the device.",
            "the device shows its own Bucket question (folders offer)",
        ),
        (
            "touch and hold the home screen to add DeskLink widgets",
            "no API: a launcher action on the device",
        ),
        (
            "Update DeskLink on the phone",
            "no remote action: an app update",
        ),
        // Pairing: the phone scans the code shown here; the window's Accept
        // answers a phone's request.
        (
            "Open DeskLink on your device, on the same Wi-Fi",
            "pairing: the code beside it",
        ),
        (
            "Open DeskLink to accept or reject the request.",
            "notification click opens the window's Accept",
        ),
        // Where to find the whole list, after the list's own fixes.
        (
            "Settings, Advanced, System check",
            "informational: Open system check",
        ),
    ];

    /// Every string telling the person to do something by hand is in
    /// [`BY_HAND`] with its action, and every entry still matches a string.
    #[test]
    fn every_instruction_to_do_it_by_hand_has_its_action() {
        const PATTERNS: &[&str] = &[
            "Settings, ",
            "in DeskLink on",
            "DeskLink on the phone",
            "DeskLink on the device",
            "pen DeskLink on",
            "pen DeskLink to",
            "pen DeskLink there",
            "On your phone:",
            "on the device first",
            "Turn it on there",
            "Turn on Calls",
        ];
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, out);
                } else if path.extension().is_some_and(|ext| ext == "rs")
                    && !crate::source_scan::is_test_file(&path)
                {
                    out.push(path);
                }
            }
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        walk(&root, &mut files);
        let (mut misses, mut used) = (Vec::new(), vec![false; BY_HAND.len()]);
        for file in files {
            let text = std::fs::read_to_string(&file).unwrap();
            let production = crate::source_scan::production(&text);
            for (number, line) in production.lines().enumerate() {
                let code = line.trim_start();
                if code.starts_with("//") || !line.contains('"') && !line.ends_with('\\') {
                    continue;
                }
                if !PATTERNS.iter().any(|pattern| line.contains(pattern)) {
                    continue;
                }
                match BY_HAND.iter().position(|(words, _)| line.contains(words)) {
                    Some(index) => used[index] = true,
                    None => misses.push(format!(
                        "{}:{}: {}",
                        file.strip_prefix(&root).unwrap().display(),
                        number + 1,
                        code
                    )),
                }
            }
        }
        assert!(
            misses.is_empty(),
            "instructions with no action (add the button, or list why in BY_HAND):\n{}",
            misses.join("\n")
        );
        let stale: Vec<_> = BY_HAND
            .iter()
            .zip(&used)
            .filter(|(_, used)| !**used)
            .map(|((words, _), _)| *words)
            .collect();
        assert!(
            stale.is_empty(),
            "BY_HAND entries matching nothing: {stale:?}"
        );
    }

    fn key_of(phone: &PhoneFacts, key: &str) -> String {
        super::key(&phone_step(phone, key).into_iter().collect::<Vec<_>>())
    }

    /// Each feature only the phone can turn on has its ask: off there, the
    /// need says so with Ask on phone; asked, where it stands; waiting, no
    /// button; on, nothing. An older phone that sends no report: no need.
    #[test]
    fn every_phone_step_has_an_ask() {
        use crate::device_links::asks::{AskState, TO_PHONE};
        for (key, _) in TO_PHONE {
            let mut phone = phone();
            phone.reports = true;
            phone.steps = vec![PhoneStep {
                key,
                on: Some(false),
                ask: None,
            }];
            let need = phone_step(&phone, key).unwrap_or_else(|| panic!("{key}"));
            assert!(need.on_phone);
            assert_eq!(need.fix, Fix::AskPhone("p1".into(), key, false), "{key}");
            assert_eq!(need.fix.label(), Some("Ask on phone"));
            assert!(need.detail.contains("Allow"), "{key}: {}", need.detail);
            for (state, label) in [
                (AskState::TimedOut, Some("Ask again")),
                (AskState::Undelivered, Some("Ask again")),
                (AskState::Blocked, Some("Ask again")),
                (AskState::Waiting, None),
            ] {
                phone.steps[0].ask = Some(state);
                let need = phone_step(&phone, key).expect("listed");
                assert_eq!(
                    need.title,
                    crate::device_links::asks::words(state, "Pixel 9")
                );
                assert_eq!(need.fix.label(), label, "{key} {state:?}");
            }
            // ASKS-1: each state is a different row, so a page redraws.
            let keys: Vec<String> = [None, Some(AskState::Waiting), Some(AskState::TimedOut)]
                .into_iter()
                .map(|ask| {
                    phone.steps[0].ask = ask;
                    key_of(&phone, key)
                })
                .collect();
            assert!(keys[0] != keys[1] && keys[1] != keys[2], "{keys:?}");
            // ASKS-2: after Not now it is not a step.
            phone.steps[0].ask = Some(AskState::Declined);
            assert_eq!(phone_step(&phone, key), None, "{key}: declined");
            phone.steps[0].ask = None;
            phone.steps[0].on = Some(true);
            assert_eq!(phone_step(&phone, key), None, "{key}: on");
            phone.steps[0].on = Some(false);
            phone.reports = false;
            assert_eq!(
                phone_step(&phone, key).is_some(),
                key == "glide",
                "{key}: an older phone can be asked for Glide only"
            );
        }
    }

    /// A phone's ask for this computer is a need with Allow (and Not now in
    /// the rows), never switched on by itself.
    #[test]
    fn a_phones_ask_is_answered_here() {
        let mut phone = phone();
        phone.asked = vec!["terminalAccess"];
        let needs = missing(&Facts {
            phone: Some(phone),
            ..complete()
        });
        let ask = needs
            .iter()
            .find(|need| need.id == "phone-asks")
            .expect("listed");
        assert_eq!(ask.title, "Pixel 9 asks to open terminals on this computer");
        assert_eq!(ask.fix, Fix::AllowAsk("p1".into(), "terminalAccess"));
        assert_eq!(ask.fix.label(), Some("Allow"));
        assert!(ask.allow.is_none(), "not in Allow all: one at a time");
    }
    use crate::device_links::packet::{
        PACKET_TYPE_LOCK_REQUEST, PACKET_TYPE_MOUSEPAD_REQUEST, PACKET_TYPE_PING,
    };
    use crate::device_links::permissions::model::Reason;
    use crate::device_links::permissions::{Effective, Why};
    use crate::platform::{evaluate, Probe};
    use gtk::{gio, glib};

    fn phone() -> PhoneFacts {
        PhoneFacts {
            id: "p1".into(),
            name: "Pixel 9".into(),
            reach: Reach::Ready,
            incoming: vec![PACKET_TYPE_PING.into()],
            terminal_access: true,
            unlock_on: true,
            control_approved: true,
            glide_here: false,
            glide_off_there: false,
            glide_locked: false,
            glide_service_off: false,
            glide_ask: None,
            notification_access: Some(true),
            reports: false,
            steps: Vec::new(),
            asked: Vec::new(),
            permissions: Vec::new(),
            peer_caps: Vec::new(),
            blockers: Vec::new(),
            peer_req: Vec::new(),
        }
    }

    /// The effective view as the blocker `evaluate` gives for it (the rows
    /// and the blockers are built from the same facts in the daemon).
    fn with_permission(mut phone: PhoneFacts, key: Key, effective: Effective) -> PhoneFacts {
        use crate::core::permissions::health::{evaluate, PeerState, Requirement};
        use crate::device_links::permissions::effective::Negotiated;
        use crate::device_links::permissions::model::Grant;
        phone
            .permissions
            .push(crate::device_links::permissions::PermissionRow { key, effective });
        let (negotiated, here, peer): (_, Vec<Requirement>, _) = match effective {
            Effective::Enabled => (
                Negotiated::Yes,
                vec![],
                PeerState {
                    grant: Some(Grant::On),
                    ..PeerState::default()
                },
            ),
            Effective::AskPeer(_) => (
                Negotiated::Yes,
                vec![],
                PeerState {
                    grant: Some(Grant::Off),
                    ..PeerState::default()
                },
            ),
            Effective::Disabled(Why::Connecting) => {
                (Negotiated::NoHandover, vec![], PeerState::default())
            }
            Effective::Disabled(Why::NotAvailable) => {
                (Negotiated::NotOnPeer, vec![], PeerState::default())
            }
            Effective::Disabled(Why::Peer(reason)) => (
                Negotiated::Yes,
                vec![],
                PeerState {
                    blocked: Some(reason),
                    ..PeerState::default()
                },
            ),
            Effective::Disabled(Why::Here(_)) => (
                Negotiated::Yes,
                vec![Requirement::get("portal.missing").unwrap()],
                PeerState {
                    grant: Some(Grant::On),
                    ..PeerState::default()
                },
            ),
        };
        phone
            .blockers
            .extend(evaluate(key, negotiated, &here, &peer).map(|blocker| (key, blocker)));
        phone
    }

    /// The effective view reaches the needs: the peer's or this computer's
    /// reason as words, "ask to allow" as the one-tap step, and nothing for
    /// what works, is connecting (the reach says so), or is not filled in.
    #[test]
    fn the_effective_permission_becomes_a_need_with_its_reason_or_its_ask() {
        use crate::device_links::asks::AskState;
        let screen = |effective| {
            blocker(
                Feature::Send(PACKET_TYPE_MOUSEPAD_REQUEST),
                &with_permission(
                    PhoneFacts {
                        incoming: vec![PACKET_TYPE_MOUSEPAD_REQUEST.into()],
                        ..phone()
                    },
                    Key::Screen,
                    effective,
                ),
            )
        };
        assert!(screen(Effective::Enabled).is_none());
        assert!(screen(Effective::Disabled(Why::Connecting)).is_none());
        // Viewing is itself the request: a screen the phone has off is asked
        // at the view, not by a button here.
        assert!(screen(Effective::AskPeer(Key::Screen)).is_none());
        let blocked = screen(Effective::Disabled(Why::Peer(Reason::Locked))).expect("blocked");
        assert_eq!(blocked.title, "Pixel 9 is locked");
        assert!(blocked.on_phone);
        assert_eq!(blocked.fix, Fix::None);
        let old = screen(Effective::Disabled(Why::Peer(Reason::NotSupported))).expect("old");
        assert_eq!(old.title, "DeskLink on Pixel 9 can't do this yet");
        assert!(old.detail.contains("Update"));
        let here =
            screen(Effective::Disabled(Why::Here(Reason::OsPermissionMissing))).expect("here");
        assert!(!here.on_phone);
        assert!(here.title.contains("This computer"));
        // Not filled in: nothing to say.
        assert!(health_need(&phone(), Key::Screen).is_none());

        // Control off on the phone: the existing one-tap ask.
        let mut off = with_permission(phone(), Key::Control, Effective::AskPeer(Key::Control));
        off.reports = true;
        off.steps = vec![PhoneStep {
            key: "control",
            on: Some(false),
            ask: None,
        }];
        let need = health_need(&off, Key::Control).expect("ask");
        assert_eq!(need.fix, Fix::AskPhone("p1".into(), "control", false));
        assert_eq!(need.fix.label(), Some("Ask on phone"));
        off.steps[0].ask = Some(AskState::Waiting);
        assert_eq!(
            health_need(&off, Key::Control).unwrap().fix,
            Fix::None,
            "waiting: no second tap"
        );
        // The phone has not said it is off: nothing to ask yet.
        off.steps[0].on = None;
        assert!(health_need(&off, Key::Control).is_none());
        // Reachability still comes first.
        let mut offline = with_permission(
            phone(),
            Key::Screen,
            Effective::Disabled(Why::Peer(Reason::Locked)),
        );
        offline.reach = Reach::Offline;
        assert_eq!(
            blocker(Feature::Send(PACKET_TYPE_MOUSEPAD_REQUEST), &offline)
                .unwrap()
                .id,
            "reach"
        );
    }

    fn with_blockers(
        mut phone: PhoneFacts,
        here: &[&str],
        req: Vec<crate::core::permissions::health::Reported>,
    ) -> PhoneFacts {
        use crate::core::permissions::health::{evaluate, PeerState, Requirement};
        use crate::device_links::permissions::effective::Negotiated;
        use crate::device_links::permissions::model::Grant;
        let here: Vec<Requirement> = here.iter().filter_map(|id| Requirement::get(id)).collect();
        let peer = PeerState {
            grant: Some(Grant::On),
            blocked: None,
            req,
        };
        phone.peer_req = peer.req.clone();
        phone.blockers = Key::ALL
            .into_iter()
            .filter_map(|key| Some((key, evaluate(key, Negotiated::Yes, &here, &peer)?)))
            .collect();
        phone
    }

    /// `evaluate`'s blocker is the need: the reason as the title, the
    /// phone's own fix as "Ask on phone" (a device-wide one listed once),
    /// this computer's fix as a button here, and nothing for what only
    /// waits (can't tell, connecting).
    #[test]
    fn a_blocker_is_a_need_with_its_reason_and_its_fix() {
        use crate::core::permissions::health::{Fix as HFix, Reason2, Reported};
        let listener = Reported {
            feature: Some(Key::Notifications),
            id: "os.listener".into(),
            reason: Reason2::ServiceOff,
            fix: Some(HFix::OpenListener),
        };
        let battery = Reported {
            feature: None,
            id: "power.battery".into(),
            reason: Reason2::BatteryOptimised,
            fix: Some(HFix::OpenBattery),
        };
        let p = with_blockers(phone(), &[], vec![listener, battery]);
        let need = health_need(&p, Key::Notifications).expect("blocked");
        assert_eq!(need.title, "A DeskLink service is off on Pixel 9");
        assert!(need.on_phone);
        assert!(need.detail.contains("allow notification access"));
        // The device-wide one blocks no feature and is one step.
        assert!(health_need(&p, Key::Clipboard).is_none());
        let listed = reported_needs(&p);
        assert_eq!(listed.len(), 2, "{listed:?}");
        assert!(listed.iter().any(|n| n.title.contains("Battery saving")));
        assert!(missing(&Facts {
            phone: Some(p),
            ..Facts::default()
        })
        .iter()
        .any(|n| n.title.contains("Battery saving")));

        let here = with_blockers(phone(), &["portal.input_capture"], vec![]);
        let need = health_need(&here, Key::Glide).expect("blocked here");
        assert!(!need.on_phone);
        assert!(need.title.starts_with("This computer"));
        assert_eq!(need.fix, Fix::RestartPortal);
        assert!(
            reported_needs(&here).is_empty(),
            "this computer's own are listed elsewhere"
        );

        // An old phone (nothing reported): not a block.
        let mut unknown = phone();
        unknown.blockers = vec![(
            Key::Files,
            crate::core::permissions::health::evaluate(
                Key::Files,
                crate::device_links::permissions::effective::Negotiated::Yes,
                &[],
                &crate::core::permissions::health::PeerState::default(),
            )
            .unwrap(),
        )];
        assert!(health_need(&unknown, Key::Files).is_none());
    }

    /// Glide on here, off on the phone: said on the phone's line with the
    /// ask when the phone's build takes it, the instruction alone when not;
    /// nothing when Glide is not set to this phone or is on there.
    #[test]
    fn glide_off_on_the_phone_says_so_and_asks_when_it_can() {
        let facts = |phone: PhoneFacts| Facts {
            phone: Some(phone),
            ..complete()
        };
        let glide_need = |phone: PhoneFacts| {
            missing(&facts(phone))
                .into_iter()
                .find(|need| need.id == "glide-phone")
        };
        let mut off = phone();
        off.glide_here = true;
        off.glide_off_there = true;
        let need = glide_need(off.clone()).expect("listed");
        assert_eq!(need.title, "Glide is off on Pixel 9");
        assert!(need.on_phone);
        assert_eq!(need.fix, Fix::None, "an older phone: the words only");
        assert!(need.detail.contains("Settings, Control"));
        off.incoming
            .push(crate::device_links::packet::PACKET_TYPE_SETTINGS_REQUEST.into());
        let need = glide_need(off.clone()).expect("listed");
        assert_eq!(need.fix, Fix::AskPhone("p1".into(), "glide", false));
        assert_eq!(need.fix.label(), Some("Ask on phone"));
        assert!(need.allow.is_none(), "never switched from here");

        // Accessibility off there: the step, and the control ask where the
        // phone reports (the same need Settings and the tray show).
        let mut service = off.clone();
        service.glide_service_off = true;
        let need = glide_need(service.clone()).expect("listed");
        assert_eq!(
            need.title,
            "Turn on DeskLink in Pixel 9's Accessibility settings to use Glide"
        );
        assert_eq!(
            need.fix,
            Fix::None,
            "a device that does not report: words only"
        );
        service.reports = true;
        service.steps = vec![PhoneStep {
            key: "control",
            on: Some(false),
            ask: None,
        }];
        let need = glide_need(service).expect("listed");
        assert_eq!(need.fix, Fix::AskPhone("p1".into(), "control", false));

        // Locked: the step to take there, no button, until allowed again.
        let mut locked = off.clone();
        locked.glide_locked = true;
        let need = glide_need(locked).expect("listed");
        assert_eq!(need.title, "Unlock Pixel 9 to use Glide");
        assert_eq!(need.fix, Fix::None);

        // Asked: waiting says so with nothing to press; no answer or "Not
        // now" says that, and the ask is offered again.
        let mut asked = off.clone();
        asked.glide_ask = Some(crate::device_links::glide::PhoneAsk::Waiting);
        let need = glide_need(asked.clone()).expect("listed");
        assert_eq!(need.title, "Waiting for Pixel 9: tap Allow there");
        assert_eq!(need.fix, Fix::None);
        asked.glide_ask = Some(crate::device_links::glide::PhoneAsk::TimedOut);
        let need = glide_need(asked).expect("listed");
        assert_eq!(need.title, "Pixel 9 didn't answer");
        assert_eq!(need.fix, Fix::AskPhone("p1".into(), "glide", true));
        assert_eq!(need.fix.label(), Some("Ask again"));

        let mut on_there = off.clone();
        on_there.glide_off_there = false;
        assert_eq!(glide_need(on_there), None);
        let mut not_here = off;
        not_here.glide_here = false;
        assert_eq!(glide_need(not_here), None);
    }

    fn complete() -> Facts {
        let probe = Probe {
            desktop: "GNOME".into(),
            session_type: Some("wayland".into()),
            wayland_display: true,
            x11_display: true,
            session_bus: true,
            system_bus: true,
            runtime_dir: true,
            session_names: [
                "org.freedesktop.portal.Desktop",
                "org.freedesktop.Notifications",
            ]
            .map(String::from)
            .into(),
            system_names: ["org.freedesktop.login1".to_string()].into(),
            portals: ["ScreenCast", "RemoteDesktop", "InputCapture"]
                .map(String::from)
                .into(),
            input_capture: Some(3),
            elements: [
                "webrtcbin",
                "dtlsdec",
                "dtlssrtpenc",
                "nicesrc",
                "opusenc",
                "opusdec",
                "vp8dec",
                "vp8enc",
                "pipewiresrc",
                "pipewiresink",
            ]
            .map(String::from)
            .into(),
            pipewire_socket: true,
            config_writable: true,
            ..Probe::default()
        };
        Facts {
            phone: Some(phone()),
            checks: evaluate(&probe),
            distro: Some(Distro::Arch),
            start_at_login: true,
            extension: Some(ExtensionStatus::Active),
            glide_can_ask_again: false,
            glide_asking: false,
        }
    }

    fn ids(needs: &[Need]) -> Vec<&'static str> {
        needs.iter().map(|need| need.id).collect()
    }

    #[test]
    fn nothing_is_missing_on_a_set_up_computer_and_phone() {
        assert!(
            missing(&complete()).is_empty(),
            "{:?}",
            missing(&complete())
        );
    }

    /// sway, Hyprland, i3: the compositor reads no XDG autostart entry, so
    /// "Turn on" would write one nothing starts (the Settings row says what
    /// to add to the compositor's config instead).
    #[test]
    fn start_at_login_is_not_offered_where_the_desktop_starts_nothing() {
        let mut facts = complete();
        facts.start_at_login = false;
        assert!(ids(&missing(&facts)).contains(&"start-at-login"));
        for check in facts
            .checks
            .iter_mut()
            .filter(|check| check.id == "autostart")
        {
            check.level = Level::Limited;
        }
        assert!(!ids(&missing(&facts)).contains(&"start-at-login"));
    }

    /// Every missing piece, in order, each with what it unlocks and its one
    /// fix; Allow all covers only what is safe to turn on from here.
    #[test]
    fn every_missing_piece_is_listed_with_its_fix() {
        let mut facts = complete();
        facts.start_at_login = false;
        facts.extension = Some(ExtensionStatus::Off);
        facts.glide_can_ask_again = true;
        let phone = facts.phone.as_mut().unwrap();
        phone.terminal_access = false;
        phone.unlock_on = false;
        phone.control_approved = false;
        phone.glide_here = true;
        phone.notification_access = Some(false);
        let needs = missing(&facts);
        assert_eq!(
            ids(&needs),
            [
                "start-at-login",
                "extension",
                "terminal-access",
                "unlock",
                "screen-control",
                "glide",
                "phone-notification-access"
            ]
        );
        let by = |id| needs.iter().find(|need| need.id == id).unwrap();
        assert!(
            by("extension")
                .detail
                .contains("allows GNOME user extensions"),
            "{}",
            by("extension").detail
        );
        assert_eq!(by("start-at-login").fix, Fix::StartAtLogin);
        assert_eq!(by("terminal-access").fix, Fix::OpenSettings(PRIVACY_PAGE));
        assert_eq!(
            by("terminal-access").fix.label(),
            Some("Open Privacy and security")
        );
        assert_eq!(by("screen-control").fix, Fix::ApproveControl("p1".into()));
        assert_eq!(by("glide").fix, Fix::AskGlide);
        let phone_side = by("phone-notification-access");
        assert!(phone_side.on_phone);
        assert!(phone_side.title.starts_with("On Pixel 9: allow"));
        assert_eq!(phone_side.fix, Fix::None, "no packet asks the device");
        assert!(phone_side.detail.contains("Settings, Permissions"));
        assert_eq!(
            needs
                .iter()
                .filter_map(|need| need.allow.clone())
                .collect::<Vec<_>>(),
            [
                Allow::StartAtLogin,
                Allow::Extension,
                Allow::TerminalAccess("p1".into()),
                Allow::Unlock("p1".into()),
                Allow::AskGlide
            ]
        );
        assert_eq!(
            allow_all_lines(&needs),
            [
                "Start at login",
                "The top bar menu, which also allows GNOME user extensions (it shows after you \
                 log in again)",
                "Terminal access for Pixel 9",
                "Unlock with Pixel 9",
                "Glide asks the desktop for permission"
            ]
        );
        for need in &needs {
            assert!(!need.detail.is_empty(), "{}", need.id);
            assert!(!need.title.contains('!'));
        }
    }

    #[test]
    fn a_broken_computer_says_what_to_install() {
        let facts = Facts {
            checks: evaluate(&Probe {
                desktop: "sway".into(),
                wayland_display: true,
                session_bus: true,
                config_writable: true,
                ..Probe::default()
            }),
            distro: Some(Distro::Debian),
            start_at_login: true,
            ..Facts::default()
        };
        let needs = missing(&facts);
        assert_eq!(ids(&needs), ["notifications", "plugins"]);
        let Fix::Copy(command) = &needs[1].fix else {
            panic!("{:?}", needs[1].fix)
        };
        assert!(command.starts_with("sudo apt install"), "{command}");
    }

    /// A computer missing only its sound server is told about sound, not
    /// "video and sound" (every bare X11 session without PipeWire, F-p25).
    #[test]
    fn only_what_is_missing_is_named() {
        assert_eq!(plugins_title(&["sound"]), "Sound support is missing");
        assert_eq!(plugins_title(&["view"]), "Video support is missing");
        assert_eq!(
            plugins_title(&["link", "sound"]),
            "Video and sound support is missing"
        );
    }

    /// An unavailable action says why and what fixes it: reachability first,
    /// then the phone's build, then Hand off's own needs.
    #[test]
    fn a_blocked_action_names_its_reason_and_fix() {
        let ping = Feature::Send(PACKET_TYPE_PING);
        let lock = Feature::Send(PACKET_TYPE_LOCK_REQUEST);
        assert_eq!(blocker(ping, &phone()), None);
        let need = blocker(lock, &phone()).unwrap();
        assert_eq!(need.id, "phone-update");
        assert!(need.detail.contains("Update DeskLink on Pixel 9"));
        assert_eq!(short(&need), "Needs an update");

        let mut offline = phone();
        offline.reach = Reach::Offline;
        let need = blocker(ping, &offline).unwrap();
        assert_eq!(need.fix, Fix::Reconnect("p1".into()));
        assert_eq!(short(&need), "Can't reach");
        offline.reach = Reach::Connecting;
        assert_eq!(short(&blocker(ping, &offline).unwrap()), "Connecting…");

        // No open terminal is not a blocker: Hand off offers to start one.
        assert_eq!(blocker(Feature::HandOff, &phone()), None);
        let mut closed = phone();
        closed.terminal_access = false;
        let need = blocker(Feature::HandOff, &closed).unwrap();
        assert_eq!(need.fix, Fix::OpenSettings(PRIVACY_PAGE));
        assert_eq!(short(&need), "Needs access");
    }

    #[test]
    fn the_card_is_gone_when_nothing_is_missing() {
        crate::test_display::run(|| {
            let (daemon, _commands) = DaemonHandle::detached();
            assert!(card(&daemon, &[]).is_none());
            let mut facts = complete();
            facts.start_at_login = false;
            let needs = missing(&facts);
            let card = card(&daemon, &needs).expect("one step left");
            assert_eq!(card.widget_name(), "finish-setup");
        });
    }

    /// The setup pill: "N steps to finish setting up", closed until the
    /// person opens it (any count), then every step with "Allow all on this
    /// computer" and "See all steps".
    #[test]
    fn the_steps_are_a_closed_pill_until_opened() {
        crate::test_display::run(|| {
            let (daemon, _commands) = DaemonHandle::detached();
            let need = |id: &'static str, allow: bool| Need {
                id,
                on_phone: false,
                title: format!("Step {id}"),
                detail: String::new(),
                fix: Fix::StartAtLogin,
                allow: allow.then_some(Allow::StartAtLogin),
            };
            let drawn = |count: usize, allow: bool| {
                FOLDED.with(|cell| cell.set(None));
                let ids = ["a", "b", "c", "d", "e"];
                let needs: Vec<Need> = ids[..count].iter().map(|id| need(id, allow)).collect();
                card(&daemon, &needs).expect("a card")
            };
            let list_shown = |card: &gtk::Box| card.last_child().is_some_and(|b| b.is_visible());
            let pill_of = |card: &gtk::Box| {
                card.first_child()
                    .and_downcast::<gtk::Button>()
                    .expect("the pill")
            };
            for count in [1, 3, 5] {
                let card = drawn(count, true);
                assert!(!list_shown(&card), "{count} steps: closed at first");
                let words = find(card.upcast_ref(), &|w| {
                    w.downcast_ref::<gtk::Label>()
                        .is_some_and(|l| l.css_classes().iter().any(|c| c == "home-pill-words"))
                })
                .and_downcast::<gtk::Label>()
                .expect("the words");
                let want = if count == 1 {
                    "1 step to finish setting up".to_string()
                } else {
                    format!("{count} steps to finish setting up")
                };
                assert_eq!(words.label(), want);
            }
            let five = drawn(5, true);
            pill_of(&five).emit_clicked();
            assert!(list_shown(&five), "opened");
            let body = five.last_child().expect("the list");
            let has = |label: &str| {
                find(body.upcast_ref(), &|w| {
                    w.downcast_ref::<gtk::Button>()
                        .is_some_and(|b| b.label().as_deref() == Some(label))
                })
                .is_some()
            };
            assert!(has("Allow all on this computer"));
            assert!(has("See all steps"));
            // Every step is listed, the first too.
            assert!(find(body.upcast_ref(), &|w| w.widget_name() == "a").is_some());
            pill_of(&five).emit_clicked();
            assert!(!list_shown(&five), "closed again");
        });
    }

    fn find(root: &gtk::Widget, test: &dyn Fn(&gtk::Widget) -> bool) -> Option<gtk::Widget> {
        let mut stack = vec![root.clone()];
        while let Some(widget) = stack.pop() {
            if test(&widget) {
                return Some(widget);
            }
            let mut child = widget.first_child();
            while let Some(next) = child {
                child = next.next_sibling();
                stack.push(next);
            }
        }
        None
    }

    /// A pair that cannot do a thing gets the tile greyed with "Not available on
    /// <peer>" and no fix, and never a Finish-setting-up step: a desktop peer for
    /// Glide and Hand off, a phone for what it has; "connecting" still comes first.
    #[test]
    fn a_feature_the_pair_cannot_do_is_not_available_not_a_step_to_fix() {
        use crate::device_links::packet::PACKET_TYPE_SHARE_INPUT_DEVICES_REQUEST as GLIDE;
        let mut desk = phone();
        desk.name = "Studio PC".into();
        desk.incoming = vec![GLIDE.into(), PACKET_TYPE_MOUSEPAD_REQUEST.into()];
        desk.peer_caps = vec!["screen.share".into(), "terminal.host".into()];
        let desk = with_permission(desk, Key::Glide, Effective::Disabled(Why::NotAvailable));
        let need = blocker(Feature::Send(GLIDE), &desk).expect("greyed");
        assert_eq!(need.id, "not-available");
        assert_eq!(need.title, "Not available on Studio PC");
        assert_eq!(need.fix, Fix::None);
        assert_eq!(short(&need), "Not available");
        // Hand off needs the peer to attach to a terminal: a computer cannot.
        let hand_off = blocker(Feature::HandOff, &desk).expect("greyed");
        assert_eq!(hand_off.id, "not-available");
        // Never listed as something to set up.
        assert!(health_need(&desk, Key::Glide).is_none());

        // A phone: Glide is its to receive, Hand off its to attach to.
        let mut pixel = phone();
        pixel.incoming = vec![GLIDE.into()];
        pixel.peer_caps = vec!["glide.receive".into(), "terminal.client".into()];
        let pixel = with_permission(pixel, Key::Glide, Effective::Enabled);
        assert!(blocker(Feature::Send(GLIDE), &pixel).is_none());
        assert!(blocker(Feature::HandOff, &pixel).is_none());
        // A peer whose caps are not known yet is not judged.
        let mut unknown = phone();
        unknown.terminal_access = true;
        assert!(blocker(Feature::HandOff, &unknown).is_none());
        // Offline still says so first.
        let mut away = desk.clone();
        away.reach = Reach::Offline;
        assert_eq!(blocker(Feature::HandOff, &away).unwrap().id, "reach");
    }

    /// The latency chip beside the device's status on Home: it appears when
    /// the round trip is measured, with its quality class and the route in its
    /// tooltip, is changed in place (the same label, no rebuild), says "asleep"
    /// for a dozing phone and is hidden when the number would mislead.
    #[test]
    fn home_shows_the_latency_chip_when_measured_and_asleep_when_dozing() {
        use adw::subclass::prelude::ObjectSubclassIsExt;
        crate::test_display::run(|| {
            let resources = crate::load_resources().expect("the bundled resources");
            gio::resources_register(&resources);
            let app = adw::Application::builder()
                .application_id("derx06.desklink.com.test.rtt")
                .build();
            let window = super::super::DesklinkWindow::new(&app);
            let (daemon, _commands) = DaemonHandle::detached();
            window.set_daemon(daemon);
            let mut phone = super::super::debug_fake_device("paired-new", "Pixel 9");
            phone.status = crate::device_links::device::DeviceStatus::Paired;
            phone.feature_transport_ready = true;
            phone.quiet = false;
            phone.connection_path = Some("lan".into());
            phone.rtt_ms = Some(9);
            let id = phone.id.clone();
            window.imp().fake_devices.borrow_mut().push(phone);
            window.select_device(&id);
            window.present();
            let context = glib::MainContext::default();
            let settle = || {
                for _ in 0..20 {
                    while context.iteration(false) {}
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                window.refresh_devices();
            };
            settle();
            let root: gtk::Widget = window.clone().upcast();
            let chip = || {
                find(&root, &|w| w.widget_name() == "hero-rtt")
                    .and_downcast::<gtk::Label>()
                    .expect("the chip is in the device header")
            };
            let first = chip();
            assert!(first.is_visible(), "a measured link shows the chip");
            assert!(first.label().contains("9 MS"), "{}", first.label());
            assert!(first.has_css_class("dl-rtt-good"));
            assert!(first
                .tooltip_text()
                .is_some_and(|tip| tip.starts_with("LAN")));
            // A new reading changes the label in place: the same widget.
            window.imp().fake_devices.borrow_mut()[0].rtt_ms = Some(87);
            settle();
            let again = chip();
            assert_eq!(again, first, "not rebuilt for a reading");
            assert!(again.label().contains("87 MS") && again.has_css_class("dl-rtt-ok"));
            assert!(!again.has_css_class("dl-rtt-good"));
            // Dozing: the word, not the stale number.
            window.imp().fake_devices.borrow_mut()[0].dozing = true;
            settle();
            assert_eq!(chip().label(), "· SCREEN OFF");
            assert!(!chip().has_css_class("dl-rtt-ok"));
            // Checking connection: nothing.
            {
                let mut fakes = window.imp().fake_devices.borrow_mut();
                fakes[0].dozing = false;
                fakes[0].quiet = true;
            }
            settle();
            assert!(!chip().is_visible(), "no number while the link is checked");
        });
    }

    /// The card's "Allow all on this computer" button sits inside the card: the card is as tall as
    /// its content, so the button never hangs below the tinted background (seen on a real screen).
    #[test]
    fn the_allow_all_button_is_inside_the_finish_setup_card() {
        use adw::subclass::prelude::ObjectSubclassIsExt;
        crate::test_display::run(|| {
            let resources = crate::load_resources().expect("the bundled resources");
            gio::resources_register(&resources);
            let app = adw::Application::builder()
                .application_id("derx06.desklink.com.test")
                .build();
            let window = super::super::DesklinkWindow::new(&app);
            let (daemon, _commands) = DaemonHandle::detached();
            window.set_daemon(daemon);
            let phone = super::super::debug_fake_device("paired-new", "Pixel 9");
            let id = phone.id.clone();
            window.imp().fake_devices.borrow_mut().push(phone);
            window.select_device(&id);
            window.present();
            let context = glib::MainContext::default();
            for _ in 0..30 {
                while context.iteration(false) {}
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            window.refresh_devices();
            let root: gtk::Widget = window.clone().upcast();
            let card = find(&root, &|w| {
                w.widget_name() == "finish-setup" && w.is_mapped()
            })
            .expect("the Finish setting up card");
            let all = find(&card, &|w| {
                w.downcast_ref::<gtk::Button>()
                    .is_some_and(|b| b.label().as_deref() == Some("Allow all on this computer"))
            });
            if let Some(all) = all.filter(|b| b.is_mapped()) {
                let bounds = all
                    .compute_bounds(&card)
                    .expect("the button's place in the card");
                assert!(
                    bounds.y() + bounds.height() <= card.height() as f32 + 0.5,
                    "the button ends at {} but the card at {}",
                    bounds.y() + bounds.height(),
                    card.height()
                );
            }
        });
    }

    /// Home with a phone that has no terminal access: the "Finish setting
    /// up" card lists it with its fix, and the Hand off tile is listed,
    /// looks unavailable, and a click says why with the fix (it does not
    /// lock anything).
    #[test]
    fn home_lists_what_is_missing_and_an_unavailable_tile_explains_itself() {
        use adw::subclass::prelude::ObjectSubclassIsExt;
        crate::test_display::run(|| {
            let resources = crate::load_resources().expect("the bundled resources");
            gio::resources_register(&resources);
            let app = adw::Application::builder()
                .application_id("derx06.desklink.com.test")
                .build();
            let window = super::super::DesklinkWindow::new(&app);
            let (daemon, _commands) = DaemonHandle::detached();
            window.set_daemon(daemon);
            let phone = super::super::debug_fake_device("paired-new", "Pixel 9");
            assert!(!phone.terminal_access);
            let id = phone.id.clone();
            window.imp().fake_devices.borrow_mut().push(phone);
            window.select_device(&id);
            window.present();
            let context = glib::MainContext::default();
            for _ in 0..30 {
                while context.iteration(false) {}
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            window.refresh_devices();
            let root: gtk::Widget = window.clone().upcast();
            let card = find(&root, &|w| {
                w.widget_name() == "finish-setup" && w.is_mapped()
            })
            .expect("the Finish setting up card");
            // Terminal access is the card's first step, so it is the line itself
            // (the title and its own fix button), which the list under it does not
            // repeat; it would be a named row only if another step came first.
            assert!(
                find(&card, &|w| w.downcast_ref::<gtk::Label>().is_some_and(
                    |l| l.label() == "Terminal access is off for Pixel 9"
                ))
                .is_some()
                    || find(&card, &|w| w.widget_name() == "terminal-access").is_some(),
                "terminal access is listed, as the line or a row"
            );
            assert!(
                find(&card, &|w| w
                    .downcast_ref::<gtk::Label>()
                    .is_some_and(|l| l.label() == "Open Privacy and security"))
                .is_some(),
                "and its fix is one click from the line"
            );
            // Keyboard: Tab goes from fix to fix, not through every line of words.
            assert!(
                find(&card, &|w| w.is::<gtk::Label>() && w.is_focusable()).is_none(),
                "no label in the card is a Tab stop"
            );
            // The needs line comes before the widgets in reading order (one
            // line, so it never pushes them below the fold): it is on Home's
            // page above the Studio body, which holds the quick actions.
            let grid = find(&root, &|w| w.widget_name() == "home-studio").expect("the grid");
            let tiles = find(&root, &|w| w.widget_name() == "tile-row" && w.is_mapped())
                .expect("the tile row");
            assert!(
                tiles.is_ancestor(&grid),
                "the quick actions are in the grid"
            );
            // The needs line is one cell of the bento, above the hero and
            // the Quick card (what is left to do comes first).
            assert!(card.is_ancestor(&grid), "the needs line is in the grid");
            let (_, row, _, _) = grid
                .downcast_ref::<gtk::Grid>()
                .expect("a grid")
                .query_child(&card);
            let (_, tiles_row, _, _) = grid
                .downcast_ref::<gtk::Grid>()
                .expect("a grid")
                .query_child(&find(&root, &|w| w.widget_name() == "home-w-quick").expect("Quick"));
            assert!(
                row < tiles_row,
                "the needs line comes above the quick actions"
            );
            assert_eq!(
                card.observe_children().n_items(),
                2,
                "one line, and the folded list"
            );
            // A tile that cannot be used while the link is not ready looks
            // unavailable, stays clickable, and a click says why.
            window.imp().fake_devices.borrow_mut()[0].feature_transport_ready = false;
            window.refresh_devices();
            for _ in 0..30 {
                while context.iteration(false) {}
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            let clipboard = find(&root, &|w| {
                w.has_css_class("dl-unavailable")
                    && w.is_mapped()
                    && w.downcast_ref::<gtk::Button>().is_some_and(|button| {
                        find(button.upcast_ref(), &|l| {
                            l.downcast_ref::<gtk::Label>()
                                .is_some_and(|l| l.label() == "Clipboard")
                        })
                        .is_some()
                    })
            })
            .and_downcast::<gtk::Button>()
            .expect("Clipboard is listed, unavailable");
            assert!(clipboard.is_sensitive(), "clickable, not inert grey");
            assert_eq!(clipboard.action_name(), None, "nothing to send");
            clipboard.emit_clicked();
            let dialog = window
                .visible_dialog()
                .and_downcast::<adw::AlertDialog>()
                .expect("a click says why");
            assert!(dialog.heading().is_some_and(|h| !h.is_empty()));
            dialog.close();
        });
    }
}
