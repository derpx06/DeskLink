//! The All actions page ("Everything DeskLink does"): every feature this build
//! offers for the selected phone, in a few plain groups of flat rows in one
//! 720 px column, each with what it does, a pill only when it needs a step,
//! and the whole row opening it (a step's own button takes the step).
//! A search entry in the header filters them. Nothing is greyed out: what
//! cannot run says why.
//!
//! [`rows`] is pure (the facts come in a [`Facts`]). The steps are
//! `requirements`' needs and blockers (the same as the Finish setting up
//! card, the tiles and Find anything say), and the buttons are the guide's
//! and the palette's ([`super::guide::run`]), so the four cannot disagree.
//! Every Get started card and every Find anything action has a row here
//! (tests).

use adw::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::OnceLock;

use super::guide::{self, Do};
use super::palette_model::{feature_of, Action, Target};
use super::requirements::{self, blocker, Feature, Fix, Need, PhoneFacts, Reach, Switch};
use super::ui_kit::{self, ButtonKind, Status};
use super::DesklinkWindow;
use crate::device_links::daemon::{DaemonCommand, DaemonHandle};
use crate::device_links::device::DeviceView;
use crate::device_links::glide::Availability;
use crate::device_links::packet::{
    PACKET_TYPE_CLIPBOARD, PACKET_TYPE_CONTACTS_REQUEST_ALL_UIDS_TIMESTAMPS,
    PACKET_TYPE_FINDMYPHONE_REQUEST, PACKET_TYPE_FOLDERS, PACKET_TYPE_LOCK_REQUEST,
    PACKET_TYPE_MOUSEPAD_REQUEST, PACKET_TYPE_MPRIS_REQUEST, PACKET_TYPE_NOTIFICATION,
    PACKET_TYPE_PING, PACKET_TYPE_SHARE_INPUT_DEVICES_REQUEST, PACKET_TYPE_SHARE_REQUEST,
    PACKET_TYPE_TELEPHONY_REQUEST,
};
use crate::platform::Level;
use crate::shell_dbus::ExtensionStatus;

/// The page's column, px.
const COLUMN: i32 = ui_kit::page_frame::LIST_MAX;

/// Shows the rows a search finds.
type Filter = Rc<dyn Fn(&str)>;
/// A group's block, and each of its rows with their folded search words.
type Block = (gtk::Box, Vec<(gtk::ListBoxRow, String)>);

/// The groups, in the order they are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Group {
    Share,
    Screen,
    Phone,
    Notes,
    Computer,
    Help,
}

impl Group {
    pub(super) const ALL: [Group; 6] = [
        Group::Share,
        Group::Screen,
        Group::Phone,
        Group::Notes,
        Group::Computer,
        Group::Help,
    ];

    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Share => "Share and files",
            Self::Screen => "Screen and control",
            Self::Phone => "Phone and calls",
            Self::Notes => "Notes and clipboard",
            Self::Computer => "This computer",
            Self::Help => "Help",
        }
    }
}

/// Whether a feature can be used now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum State {
    Ready,
    /// One step first, in words; the button takes it when it can.
    Step(String),
    /// Not on this phone or computer, and why. No button.
    Off(String),
    /// Done on the phone; the line says where.
    OnPhone,
}

impl State {
    /// The pill: its look and its word. Only a pending step has one; what is
    /// off says why in the row, and a feature done on the phone says so in
    /// its line.
    fn pill(&self) -> Option<(Status, &'static str)> {
        match self {
            Self::Step(_) => Some((Status::Warn, "One step")),
            Self::Ready | Self::Off(_) | Self::OnPhone => None,
        }
    }

    /// Stable words for the Home page's key.
    fn key(&self) -> &str {
        match self {
            Self::Ready => "ready",
            Self::Step(words) | Self::Off(words) => words,
            Self::OnPhone => "phone",
        }
    }
}

/// What a row's button does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Go {
    /// What a guide card's button does (a palette target, a fix, ...).
    Do(Do),
    /// The Insert tile's menu.
    Insert,
    /// The Sound tile's menu.
    Sound,
    /// Play or pause the phone's player, if one is known.
    Music(Option<String>),
}

/// One feature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Row {
    /// The guide card's id where the guide has the feature.
    pub id: &'static str,
    pub group: Group,
    pub icon: &'static str,
    pub title: String,
    /// What it does, in a line.
    pub line: String,
    pub state: State,
    pub button: Option<(String, Go)>,
}

/// Everything [`rows`] reads.
#[derive(Debug, Clone)]
pub(super) struct Facts {
    /// The needs' facts: the phone, this computer's checks, the top bar.
    pub base: requirements::Facts,
    /// "Phone", "Tablet", ...
    pub kind: String,
    pub glide: Availability,
    /// Why Glide is not working, when it is not.
    pub glide_problem: Option<String>,
    pub clipboard_sync: bool,
    pub photos: bool,
    pub forward: bool,
    pub walk_away: bool,
    pub bucket: bool,
    /// The phone's music player, while it has one.
    pub player: Option<String>,
    /// The desktop's display settings can be opened.
    pub displays: bool,
}

impl Facts {
    /// `device` and this computer, as they are now (`base` is Home's).
    pub(super) fn now(base: requirements::Facts, device: &DeviceView) -> Self {
        static DISPLAYS: OnceLock<bool> = OnceLock::new();
        let settings = crate::device_links::config::app_settings();
        let glide = crate::device_links::glide::status();
        Self {
            base,
            kind: super::device_type_label(&device.device_type),
            glide: glide.availability,
            glide_problem: glide.problem,
            clipboard_sync: settings.clipboard_sync,
            photos: settings.gallery_devices.contains(&device.id),
            forward: settings.forward_notifications,
            walk_away: settings.walk_away_devices.contains(&device.id),
            bucket: crate::device_links::folders::bucket_on(&device.id),
            player: device
                .media_status
                .as_ref()
                .map(|media| media.player.clone())
                .filter(|player| !player.is_empty()),
            displays: *DISPLAYS
                .get_or_init(|| gtk::glib::find_program_in_path("gnome-control-center").is_some()),
        }
    }
}

/// A state and the button that goes with it.
type Gate = (State, Option<(String, Go)>);

fn ready(words: &str, go: Go) -> Gate {
    (State::Ready, Some((words.to_string(), go)))
}

fn open(words: &str, target: Target) -> Gate {
    ready(words, Go::Do(Do::Run(target)))
}

/// Off by choice: the button turns it on, there and then.
fn turned_off(phone: &PhoneFacts, switch: Switch) -> Gate {
    let fix = Fix::TurnOnHere(phone.id.clone(), switch);
    (
        State::Step("It is off".into()),
        Some(("Turn on".into(), Go::Do(Do::Fix(fix)))),
    )
}

/// A need as a state, its fix as the button. With nothing to click, the
/// words say what to do. What this phone's DeskLink cannot do, or what waits
/// for the phone to connect, is not a step: it says why.
fn from_need(need: &Need) -> Gate {
    let button = need
        .fix
        .label()
        .map(|label| (label.to_string(), Go::Do(Do::Fix(need.fix.clone()))));
    let words = if button.is_some() {
        need.title.clone()
    } else {
        let gap = if need.title.ends_with(['…', '.']) {
            " "
        } else {
            ". "
        };
        format!("{}{gap}{}", need.title, need.detail)
    };
    if need.id == "phone-update" || (need.id == "reach" && button.is_none()) {
        return (State::Off(words), None);
    }
    (State::Step(words), button)
}

/// Whether this build of DeskLink sends `packet` (has the feature at all).
fn sends(packet: &str) -> bool {
    crate::device_links::features::FeatureRegistry::desktop()
        .outgoing_capabilities()
        .iter()
        .any(|known| known == packet)
}

/// Every feature, group by group.
pub(super) fn rows(facts: &Facts) -> Vec<Row> {
    let Some(phone) = facts.base.phone.as_ref() else {
        return Vec::new();
    };
    let needs = requirements::missing(&facts.base);
    let need = |id: &str| needs.iter().find(|need| need.id == id).map(from_need);
    let check = |id: &str| facts.base.checks.iter().find(|check| check.id == id);
    // A check that failed: why, and its install command as the button.
    let broken = |id: &str| -> Option<Gate> {
        let check = check(id).filter(|check| check.level != Level::Ok)?;
        if crate::device_links::portal_health::is_stale_words(&check.detail) {
            return Some(stale_portal(&check.detail));
        }
        Some(match facts.base.install(check) {
            Some(command) => (
                State::Step(check.detail.clone()),
                Some(("Copy command".into(), Go::Do(Do::Fix(Fix::Copy(command))))),
            ),
            None => (State::Off(check.detail.clone()), None),
        })
    };
    let gate = |feature: Feature| blocker(feature, phone).map(|need| from_need(&need));
    // Off on the phone: Ask on device (a request there; the person allows it).
    let step = |key: &str| requirements::phone_step(phone, key).map(|need| from_need(&need));
    let on_phone = |action: Action, words: &str| -> Gate {
        feature_of(action).and_then(gate).unwrap_or_else(|| {
            ready(
                words,
                Go::Do(Do::Run(Target::PhoneAction(phone.id.clone(), action))),
            )
        })
    };
    let name = phone.name.as_str();
    let kind = facts.kind.to_lowercase();
    let mut out = Vec::new();
    let mut add = |id, group, icon, title: String, line: String, (state, button): Gate| {
        out.push(Row {
            id,
            group,
            icon,
            title,
            line,
            state,
            button,
        });
    };

    // ---- Share and files ----
    if sends(PACKET_TYPE_SHARE_REQUEST) {
        add(
            "send",
            Group::Share,
            "desklink-upload-file-symbolic",
            "Send files".into(),
            format!("Drop files on this window, or choose them. They land on {name}."),
            on_phone(Action::SendFiles, "Choose files"),
        );
        add(
            "link",
            Group::Share,
            "desklink-link-symbolic",
            "Send a link".into(),
            format!("A web page you send opens on {name}."),
            on_phone(Action::SendLink, "Send a link"),
        );
    }
    if sends(PACKET_TYPE_FOLDERS) {
        add(
            "bucket",
            Group::Share,
            "desklink-directory-sync-symbolic",
            "Bucket".into(),
            format!("A shared space: anything you put in it is on {name} too."),
            gate(Feature::Send(PACKET_TYPE_FOLDERS)).unwrap_or_else(|| {
                if facts.bucket {
                    open("Open Files", Target::Page("files"))
                } else {
                    (
                        State::Step("It is off".into()),
                        Some((
                            "Turn on".into(),
                            Go::Do(Do::Fix(Fix::TurnOnBucket(phone.id.clone()))),
                        )),
                    )
                }
            }),
        );
    }
    add(
        "photos",
        Group::Share,
        "desklink-photo-library-symbolic",
        format!("Photos from {name}"),
        format!("New photos and screenshots from {name} show up in Files."),
        if facts.photos {
            step("photos").unwrap_or_else(|| open("Open Files", Target::Page("files")))
        } else {
            turned_off(phone, Switch::Photos)
        },
    );
    add(
        "files",
        Group::Share,
        "desklink-folder-symbolic",
        "Sent and received".into(),
        "Every file sent both ways, and where it was saved.".into(),
        open("Open Files", Target::Page("files")),
    );

    // ---- Screen and control ----
    if sends(PACKET_TYPE_MOUSEPAD_REQUEST) {
        let screen = gate(Feature::Send(PACKET_TYPE_MOUSEPAD_REQUEST));
        add(
            "phone-screen",
            Group::Screen,
            "desklink-mobile-screen-share-symbolic",
            format!("{} screen", facts.kind),
            format!("See and control {name} in a window here. The device asks you first."),
            screen
                .clone()
                .or_else(|| need("plugins"))
                .unwrap_or_else(|| on_phone(Action::PhoneScreen, &format!("Show {kind} screen"))),
        );
        add(
            "insert",
            Group::Screen,
            "desklink-photo-camera-symbolic",
            format!("Insert from {name}"),
            "A photo, a scan, text or a QR code from the phone's camera, straight into this \
             computer."
                .into(),
            screen
                .clone()
                .unwrap_or_else(|| ready("Choose what", Go::Insert)),
        );
        add(
            "sound",
            Group::Screen,
            "desklink-volume-up-symbolic",
            "Sound".into(),
            format!(
                "Play {name}'s sound here, this computer's sound on {name}, or use {name} as a \
                 microphone."
            ),
            screen.unwrap_or_else(|| ready("Sound options", Go::Sound)),
        );
    }
    // Shared view only (a wlroots portal): watching works, so the row is
    // not off; its line says what is missing.
    let view_only = check("share").filter(|check| check.level == Level::Limited);
    let share_off = || broken("share").filter(|_| view_only.is_none());
    add(
        "desk-screen",
        Group::Screen,
        "desklink-desktop-windows-symbolic",
        format!("This screen on {name}"),
        match view_only {
            Some(check) => format!(
                "On {name}, tap Desk screen to watch this screen. {}",
                check
                    .detail
                    .trim_start_matches(crate::platform::SHARE_THROUGH_DESKTOP)
                    .trim()
            ),
            None => format!(
                "On {name}, tap Desk screen to watch this screen and use {name} as its \
                 trackpad and keyboard."
            ),
        },
        share_off()
            .or_else(|| need("plugins"))
            .or_else(|| need("screen-control"))
            .unwrap_or_else(|| open("Control settings", guide::settings("Screen and control"))),
    );
    add(
        "extend",
        Group::Screen,
        "desklink-devices-symbolic",
        format!("{} as a second screen", facts.kind),
        format!("On {name}, open Desk screen and choose Extend, then drag windows onto it."),
        share_off().or_else(|| broken("extend")).unwrap_or_else(|| {
            if facts.displays {
                ready("Arrange displays", Go::Do(Do::Displays))
            } else {
                open("Control settings", guide::settings("Screen and control"))
            }
        }),
    );
    if sends(PACKET_TYPE_SHARE_INPUT_DEVICES_REQUEST) {
        add(
            "glide",
            Group::Screen,
            "desklink-mouse-symbolic",
            "Glide".into(),
            format!("Push the mouse past the edge of this screen and it keeps going onto {name}."),
            glide(facts, phone, &needs),
        );
    }

    // ---- Phone and calls ----
    add(
        "notifications",
        Group::Phone,
        "desklink-notifications-symbolic",
        format!("{name}'s notifications"),
        "They show up here. Reply to them or dismiss them from this computer.".into(),
        need("notifications")
            .or_else(|| need("phone-notification-access"))
            .unwrap_or_else(|| open("Open notifications", Target::Page("notifications"))),
    );
    if sends(PACKET_TYPE_NOTIFICATION) {
        add(
            "forward",
            Group::Phone,
            "desklink-notifications-active-symbolic",
            format!("This computer's notifications on {name}"),
            format!("Notifications from apps here show on {name} too."),
            gate(Feature::Send(PACKET_TYPE_NOTIFICATION)).unwrap_or_else(|| {
                if facts.forward {
                    open(
                        "Notification settings",
                        guide::settings_part("Sharing", "Notifications"),
                    )
                } else {
                    turned_off(phone, Switch::ForwardNotifications)
                }
            }),
        );
    }
    if sends(PACKET_TYPE_TELEPHONY_REQUEST) {
        add(
            "calls",
            Group::Phone,
            "desklink-call-symbolic",
            "Calls".into(),
            format!("Answer and decline {name}'s calls here, and dial a number with it."),
            gate(Feature::Send(PACKET_TYPE_TELEPHONY_REQUEST))
                .or_else(|| step("calls"))
                .unwrap_or_else(|| open("Dial a number", Target::Action(Action::Dial))),
        );
    }
    if !phone.lacks("telephony.host") && sends(PACKET_TYPE_TELEPHONY_REQUEST) {
        add(
            "talk-here",
            Group::Phone,
            "desklink-mic-symbolic",
            "Talk on this computer".into(),
            format!("Speak and listen here during {name}'s calls, over Bluetooth."),
            ready("Set up", Go::Sound),
        );
    }
    if sends(PACKET_TYPE_CONTACTS_REQUEST_ALL_UIDS_TIMESTAMPS) {
        add(
            "contacts",
            Group::Phone,
            "desklink-person-symbolic",
            "Contacts".into(),
            format!("{name}'s contacts, to look up, call or copy."),
            step("contacts").unwrap_or_else(|| open("Open contacts", Target::Page("contacts"))),
        );
    }
    if sends(PACKET_TYPE_FINDMYPHONE_REQUEST) {
        add(
            "ring",
            Group::Phone,
            "desklink-ring-volume-symbolic",
            format!("Ring {kind}"),
            format!("Make {name} ring so you can find it, even when it is on silent."),
            on_phone(Action::Ring, &format!("Ring {kind}")),
        );
    }
    if sends(PACKET_TYPE_LOCK_REQUEST) {
        add(
            "lock-phone",
            Group::Phone,
            "desklink-lock-symbolic",
            format!("Lock {kind}"),
            format!("Lock {name}'s screen from here."),
            on_phone(Action::Lock, &format!("Lock {kind}")),
        );
    }
    if sends(PACKET_TYPE_PING) {
        add(
            "nudge",
            Group::Phone,
            "desklink-vibration-symbolic",
            "Send a nudge".into(),
            format!("A quiet notification on {name}."),
            on_phone(Action::Nudge, "Send a nudge"),
        );
    }
    if sends(PACKET_TYPE_MPRIS_REQUEST) {
        add(
            "music",
            Group::Phone,
            "desklink-music-note-symbolic",
            "Music and videos".into(),
            format!(
                "Play, pause and skip {name}'s music from here. Its controls show at the top of \
                 Home while it plays."
            ),
            gate(Feature::Send(PACKET_TYPE_MPRIS_REQUEST))
                .or_else(|| step("media"))
                .unwrap_or_else(|| ready("Play or pause", Go::Music(facts.player.clone()))),
        );
    }

    // ---- Notes and clipboard ----
    if sends(PACKET_TYPE_CLIPBOARD) {
        add(
            "clipboard",
            Group::Notes,
            "desklink-content-paste-symbolic",
            "Clipboard".into(),
            "With clipboard sharing on, what you copy on one is ready to paste on the other."
                .into(),
            if facts.clipboard_sync {
                broken("clipboard")
                    .or_else(|| step("clipboard"))
                    .unwrap_or_else(|| on_phone(Action::SendClipboard, "Send clipboard now"))
            } else {
                turned_off(phone, Switch::Clipboard)
            },
        );
    }
    add(
        "clip-history",
        Group::Notes,
        "desklink-history-symbolic",
        "Clipboard history".into(),
        "What was copied on both, to copy again.".into(),
        open("Open history", Target::Page("clipboard")),
    );
    add(
        "notes",
        Group::Notes,
        "desklink-edit-note-symbolic",
        "Notes".into(),
        format!("Write a note here and it is on {name} too, and the other way round."),
        // The guide's button: the Notes page would open on whichever of its
        // tabs was last shown.
        open("New note", Target::Action(Action::NewNote)),
    );
    add(
        "snippets",
        Group::Notes,
        "desklink-keep-symbolic",
        "Snippets".into(),
        "Bits of text you keep, to paste again on either one.".into(),
        open("Open snippets", Target::Page("snippets")),
    );

    // ---- This computer ----
    add(
        "terminals",
        Group::Computer,
        "desklink-terminal-symbolic",
        "Terminals".into(),
        format!("Start a terminal here or on {name}. Make one public to use it from both."),
        need("terminal-access")
            .unwrap_or_else(|| open("Open terminals", Target::Page("terminals"))),
    );
    add(
        "hand-off",
        Group::Computer,
        "desklink-lock-open-symbolic",
        "Hand off".into(),
        format!("Lock this computer and carry on in your newest terminal on {name}."),
        on_phone(Action::HandOff, "Hand off"),
    );
    add(
        "lock",
        Group::Computer,
        "desklink-lock-symbolic",
        "Lock and unlock".into(),
        format!("Lock this computer from {name}, and unlock it with {name} once that is on."),
        broken("lock")
            .or_else(|| need("unlock"))
            .unwrap_or_else(|| {
                open(
                    "Privacy and security",
                    guide::settings("Privacy and security"),
                )
            }),
    );
    add(
        "walk-away",
        Group::Computer,
        "desklink-front-hand-symbolic",
        "Lock when you walk away".into(),
        format!("This computer locks about a minute after {name} goes out of reach (a few minutes if it was asleep)."),
        broken("lock").unwrap_or_else(|| {
            if facts.walk_away {
                open("Privacy and security", guide::settings("Privacy and security"))
            } else {
                turned_off(phone, Switch::WalkAway)
            }
        }),
    );
    add(
        "top-bar",
        Group::Computer,
        "desklink-more-horiz-symbolic",
        "Top bar menu".into(),
        "DeskLink in GNOME's top bar: send files, ring or lock in one click.".into(),
        match facts.base.extension {
            None => (
                State::Off("Only on GNOME. Here, use this window or DeskLink's tray icon.".into()),
                None,
            ),
            Some(ExtensionStatus::Active) => {
                open("Appearance settings", guide::settings("This device"))
            }
            Some(_) => need("extension")
                .unwrap_or_else(|| open("Appearance settings", guide::settings("This device"))),
        },
    );
    add(
        "start-at-login",
        Group::Computer,
        "desklink-restart-alt-symbolic",
        "Start at login".into(),
        format!("So {name} can reach this computer after a restart."),
        need("start-at-login")
            .unwrap_or_else(|| open("Connection settings", guide::settings("This device"))),
    );
    add(
        "widgets",
        Group::Computer,
        "desklink-device-phone-symbolic",
        "Tiles and widgets (on the device)".into(),
        format!(
            "On {name}: touch and hold the home screen to add DeskLink widgets, and edit Quick \
             Settings to add its tiles."
        ),
        (State::OnPhone, None),
    );

    // ---- Help ----
    add(
        "pair",
        Group::Help,
        "desklink-qr-code-scanner-symbolic",
        "Pair another device".into(),
        "Add a device: this computer shows a code to scan.".into(),
        open("Show a code", Target::Action(Action::PairAnother)),
    );
    add(
        "guide",
        Group::Help,
        "desklink-info-symbolic",
        "Get started".into(),
        "A short guide to each feature, one card each.".into(),
        open("Open the guide", Target::Action(Action::Guide)),
    );
    add(
        "trouble",
        Group::Help,
        "desklink-wifi-symbolic",
        "Can't connect?".into(),
        "Put both on the same Wi-Fi and keep DeskLink open on the device.".into(),
        if phone.reach == Reach::Offline {
            ready(
                "Try again",
                Go::Do(Do::Fix(Fix::Reconnect(phone.id.clone()))),
            )
        } else {
            ready("Search for devices", Go::Do(Do::Discover))
        },
    );
    add(
        "history",
        Group::Help,
        "desklink-schedule-symbolic",
        "Connection history".into(),
        "When your devices connected.".into(),
        open("Open history", Target::Action(Action::History)),
    );
    add(
        "shortcuts",
        Group::Help,
        "desklink-keyboard-symbolic",
        "Keyboard shortcuts".into(),
        "Every key that does something.".into(),
        open("Show shortcuts", Target::Action(Action::Shortcuts)),
    );
    add(
        "about",
        Group::Help,
        "desklink-info-symbolic",
        "About DeskLink".into(),
        "Version, what's new, credits, and where to tell us when something goes wrong.".into(),
        open("Open About", Target::Action(Action::About)),
    );
    out
}

/// The screen sharing service started incompletely: one click restarts it,
/// or, where that cannot be done from here, log out and back in. (The words
/// never name a version: this is not a missing feature.)
fn stale_portal(words: &str) -> Gate {
    use crate::device_links::portal_health::can_restart;
    if can_restart() {
        (
            State::Step(words.into()),
            Some(("Fix".into(), Go::Do(Do::Fix(Fix::RestartPortal)))),
        )
    } else {
        (
            State::Step(format!("{words}. Log out and back in to fix it")),
            Some(("Log out…".into(), Go::Do(Do::Fix(Fix::LogOut)))),
        )
    }
}

/// Glide's state, every one of them: this computer cannot capture the
/// mouse; the phone is away or too old; off here (turn it on); the phone is
/// locked or said no (unlock it, or ask it); the desktop's dialog is up or
/// was refused (turn on again); some other problem; ready.
fn glide(facts: &Facts, phone: &PhoneFacts, needs: &[Need]) -> Gate {
    if let Availability::Unavailable(why) = facts.glide {
        return (State::Off(why.to_string()), None);
    }
    if facts.glide == Availability::PortalStale {
        return stale_portal(crate::device_links::portal_health::stale_words());
    }
    if let Some(gate) = blocker(
        Feature::Send(PACKET_TYPE_SHARE_INPUT_DEVICES_REQUEST),
        phone,
    ) {
        return from_need(&gate);
    }
    if !phone.glide_here {
        return (
            State::Step("It is off on this computer".into()),
            Some((
                "Turn on Glide".into(),
                Go::Do(Do::Fix(Fix::TurnOnGlide(phone.id.clone()))),
            )),
        );
    }
    let settings = || open("Glide settings", guide::settings("Screen and control"));
    if let Some(need) = needs
        .iter()
        .find(|need| need.id == "glide-phone" || need.id == "glide")
    {
        return from_need(need);
    }
    match &facts.glide_problem {
        Some(problem) => (State::Step(problem.clone()), settings().1),
        None => settings(),
    }
}

/// Words that change only when a row's state or button does: the Home
/// page's key, so the section is never rebuilt under the pointer for
/// nothing.
pub(super) fn key(rows: &[Row]) -> String {
    rows.iter()
        .map(|row| {
            format!(
                "{}:{}:{}",
                row.id,
                row.state.key(),
                row.button.as_ref().map_or("", |(words, _)| words)
            )
        })
        .collect::<Vec<_>>()
        .join("|")
}

// ---- Drawing -------------------------------------------------------------------

fn label(text: &str, classes: &[&str]) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .xalign(0.0)
        .css_classes(classes)
        .build()
}

/// Does what a row's button says.
fn go(button: &gtk::Button, what: &Go, daemon: &DaemonHandle, device: &DeviceView) {
    match what {
        // The tiles' own menus, on this button.
        Go::Insert => super::insert::attach_menu(daemon, device, button),
        Go::Sound => super::sound::attach_menu(daemon, device, button),
        Go::Do(what) => {
            let what = what.clone();
            button.connect_clicked(move |button| {
                if let Some(window) = button.root().and_downcast::<DesklinkWindow>() {
                    guide::run(&window, &what);
                }
            });
        }
        Go::Music(player) => {
            let (daemon, id, name, player) = (
                daemon.clone(),
                device.id.clone(),
                device.name.clone(),
                player.clone(),
            );
            button.connect_clicked(move |button| {
                let Some(window) = button.root().and_downcast::<DesklinkWindow>() else {
                    return;
                };
                match &player {
                    Some(player) => {
                        daemon.send(DaemonCommand::SendMprisAction(
                            id.clone(),
                            player.clone(),
                            "PlayPause".into(),
                        ));
                        window.show_feature_toast(&format!("Asking {name} to play or pause"));
                    }
                    None => window.show_feature_toast(&format!(
                        "Play music on {name} and its controls show at the top of Home"
                    )),
                }
            });
        }
    }
}

/// One row: icon, title, what it does (and, for a step or a "not here", what
/// to do or why), then its button: the step's own ("Turn on"), or a chevron for
/// a feature that opens. A pill only for a step no button here can do. Returns the row and the button
/// a click on the whole row presses.
fn action_row(
    row: &Row,
    daemon: &DaemonHandle,
    device: &DeviceView,
) -> (gtk::ListBoxRow, Option<gtk::Button>) {
    let square = ui_kit::icon_square(row.icon, ui_kit::Tone::Neutral);
    let text = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(2)
        .hexpand(true)
        .valign(gtk::Align::Center)
        .build();
    text.append(&label(&row.title, &["dl-need-title"]));
    text.append(&label(&row.line, &["dl-secondary"]));
    // Said once, in the row: not in a tooltip nobody hovers.
    let pill = row.state.pill();
    let mut spoken = format!("{}. {}.", row.title, row.line);
    if let State::Step(why) | State::Off(why) = &row.state {
        let note = gtk::Box::builder()
            .spacing(6)
            .css_classes(["dl-guide-not-now"])
            .build();
        note.append(
            &gtk::Image::builder()
                .icon_name("desklink-info-symbolic")
                .pixel_size(16)
                .valign(gtk::Align::Start)
                .accessible_role(gtk::AccessibleRole::Presentation)
                .build(),
        );
        // An install command is read and copied whole.
        let words = label(why, &[]);
        words.set_selectable(matches!(row.state, State::Step(_)) && why.contains("sudo "));
        note.append(&words);
        text.append(&note);
        spoken = format!("{spoken} {why}");
    }
    // The row's words, then (a step) its button, which goes under
    // the words when the page is narrow (`responsive`, `apply_layout`); a
    // feature that opens has its chevron at the end of the words instead.
    let head = gtk::Box::builder().spacing(12).hexpand(true).build();
    head.append(&square);
    head.append(&text);
    let content = gtk::Box::builder().spacing(12).build();
    let end = gtk::Box::builder()
        .halign(gtk::Align::End)
        .valign(gtk::Align::Center)
        .build();
    if let Some((status, word)) = pill {
        // The button says the step; the pill beside it said it twice.
        if row.button.is_none() {
            end.append(&ui_kit::status_pill(status, word));
        }
        spoken = format!("{spoken} {word}.");
        content.set_widget_name("responsive");
    }
    // A step: its own tonal button. A feature that opens: a chevron the row
    // presses (not a Tab stop of its own: the row is).
    let button = row.button.as_ref().map(|(words, what)| {
        let button = if pill.is_some() {
            let step = ui_kit::button(ButtonKind::Tonal, words, None);
            // One width for every step's button.
            step.set_width_request(150);
            step
        } else {
            let chevron = ui_kit::icon_button("desklink-chevron-right-symbolic", words);
            chevron.set_focusable(false);
            chevron
        };
        button.set_widget_name(&format!("everything-{}", row.id));
        button.set_tooltip_text(Some(&row.line));
        button.set_valign(gtk::Align::Center);
        button.update_property(&[
            gtk::accessible::Property::Label(&format!("{words}: {}", row.title)),
            gtk::accessible::Property::Description(&format!("{spoken} {}", row.line)),
        ]);
        go(&button, what, daemon, device);
        if pill.is_some() {
            end.append(&button);
        } else {
            head.append(&button);
        }
        button
    });
    content.append(&head);
    if pill.is_some() {
        content.append(&end);
    }
    let widget = gtk::ListBoxRow::builder()
        .activatable(button.is_some())
        .child(&content)
        .build();
    widget.set_widget_name(row.id);
    widget.update_property(&[
        gtk::accessible::Property::Label(&spoken),
        gtk::accessible::Property::Description(&row.line),
    ]);
    (widget, button)
}

/// Words that find a row besides its own: its group and `FEATURE_WORDS`.
fn search_text(row: &Row) -> String {
    let words = super::palette_model::FEATURE_WORDS
        .iter()
        .find(|(id, _)| *id == row.id)
        .map_or("", |(_, words)| *words);
    super::palette_model::fold(&format!(
        "{} {} {} {}",
        row.title,
        row.line,
        row.group.title(),
        words
    ))
}

/// Whether `query` (words, all of which must occur) finds `text` (folded).
fn matches(text: &str, query: &str) -> bool {
    super::palette_model::fold(query)
        .split_whitespace()
        .all(|word| text.contains(word))
}

/// The page body: each group's title and its rows in one flat list, in a
/// 720 px column. The returned filter shows only the rows `query` finds (and
/// only the groups that still have one).
fn page(daemon: &DaemonHandle, device: &DeviceView, rows: &[Row]) -> (adw::Clamp, Filter) {
    let column = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(24)
        .margin_top(16)
        .margin_bottom(32)
        .margin_start(16)
        .margin_end(16)
        .css_classes(["dl-everything"])
        .build();
    column.set_widget_name("everything");
    // (the group's block, each row and its folded words)
    let mut blocks: Vec<Block> = Vec::new();
    for group in Group::ALL {
        let list = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["dl-actions-list"])
            .build();
        list.update_property(&[gtk::accessible::Property::Label(group.title())]);
        let mut found = Vec::new();
        let mut buttons: Vec<Option<gtk::Button>> = Vec::new();
        for row in rows.iter().filter(|row| row.group == group) {
            let (widget, button) = action_row(row, daemon, device);
            list.append(&widget);
            buttons.push(button);
            found.push((widget, search_text(row)));
        }
        if found.is_empty() {
            continue;
        }
        // Pressing the row presses its button (a menu opens under it).
        list.connect_row_activated(move |_, row| {
            let button = usize::try_from(row.index())
                .ok()
                .and_then(|at| buttons.get(at))
                .and_then(Option::as_ref);
            if let Some(button) = button {
                button.emit_clicked();
            }
        });
        let block = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(8)
            .build();
        block.append(&ui_kit::section_header(group.title()));
        block.append(&list);
        column.append(&block);
        blocks.push((block, found));
    }
    // Nothing found: what was searched, and "Clear search" (the box is in
    // the window's search bar, found when pressed).
    let none = ui_kit::banner::empty_state_illustrated(
        ui_kit::empty_scenes::EmptyKind::NoResults,
        "",
        "Try another word, or what the action does.",
    );
    none.root.set_widget_name("everything-none");
    none.root.set_visible(false);
    ui_kit::banner::empty_action(&none, "Clear search", |button| {
        if let Some(entry) = button
            .root()
            .and_downcast::<DesklinkWindow>()
            .and_then(|win| win.actions_entry())
        {
            entry.set_text("");
            entry.grab_focus();
        }
    });
    column.append(&none.root);
    let (none_title, none) = (none.title, none.root);
    let filter = move |query: &str| {
        none_title.set_label(&ui_kit::search::nothing_matches(query));
        let mut any = false;
        for (block, rows) in &blocks {
            let mut shown = false;
            for (row, text) in rows {
                let hit = matches(text, query);
                row.set_visible(hit);
                shown |= hit;
            }
            block.set_visible(shown);
            any |= shown;
        }
        none.set_visible(!any);
    };
    let clamp = adw::Clamp::builder()
        .maximum_size(COLUMN)
        .tightening_threshold(COLUMN)
        // The list's edge under the title's first letter.
        .margin_start(14)
        .margin_end(14)
        .child(&column)
        .build();
    clamp.set_widget_name("everything-page");
    (clamp, Rc::new(filter))
}

thread_local! {
    /// The shown page's filter, for the header's entry.
    static FILTER: RefCell<Option<Filter>> = const { RefCell::new(None) };
}

/// The header's search toggle and the entry in the bar under it, made once:
/// the toggle (a page action) opens the bar, Ctrl+F opens it too (`find`),
/// Escape closes it and clears the filter.
fn ensure_search(win: &DesklinkWindow) -> Option<gtk::SearchEntry> {
    let bar = win.actions_bar()?;
    let entry = match win.actions_entry() {
        Some(entry) => entry,
        None => {
            let entry = ui_kit::search::search_entry("Search actions");
            entry.set_width_chars(12);
            // Enter: the first action found runs, as a click on its row.
            entry.connect_activate(|entry| {
                let page = entry.root().and_then(|root| {
                    super::named_widgets(root.upcast_ref(), "everything-page")
                        .into_iter()
                        .find(|page| page.is_mapped())
                });
                let first = page.and_then(|page| {
                    ui_kit::search::first_shown(&page, |widget| {
                        widget
                            .downcast_ref::<gtk::ListBoxRow>()
                            .is_some_and(|row| row.is_activatable())
                    })
                });
                if let Some(row) = first.and_downcast::<gtk::ListBoxRow>() {
                    row.emit_activate();
                }
            });
            // Ctrl+F finds it by name; Escape clears it.
            super::find::register(&entry);
            entry.connect_search_changed(|entry| {
                let query = entry.text();
                if let Some(filter) = FILTER.with(|filter| filter.borrow().clone()) {
                    filter(&query);
                }
            });
            bar.add_css_class("dl-search-bar");
            bar.set_child(Some(
                &adw::Clamp::builder()
                    .maximum_size(COLUMN)
                    .tightening_threshold(COLUMN)
                    .child(&entry)
                    .build(),
            ));
            bar.connect_entry(&entry);
            // Open from the start: the way to find one of many rows is not itself hidden.
            bar.set_search_mode(true);
            // Closed: nothing stays filtered.
            bar.connect_search_mode_enabled_notify({
                let entry = entry.downgrade();
                move |bar| {
                    if let (false, Some(entry)) = (bar.is_search_mode(), entry.upgrade()) {
                        entry.set_text("");
                    }
                }
            });
            entry
        }
    };
    // The toggle is the page's action in the header (it leaves with the page).
    if win.header_has_actions() {
        return Some(entry);
    }
    let toggle = gtk::ToggleButton::builder()
        .icon_name("desklink-search-symbolic")
        .tooltip_text("Search actions (Ctrl+F)")
        .css_classes(["flat"])
        .build();
    toggle.update_property(&[gtk::accessible::Property::Label("Search actions")]);
    toggle
        .bind_property("active", &bar, "search-mode-enabled")
        .bidirectional()
        .sync_create()
        .build();
    win.set_page_actions(&[toggle.upcast()]);
    Some(entry)
}

/// Draws the All actions page when what it shows changed, and puts the
/// search toggle in the header.
pub(super) fn update(win: &DesklinkWindow, daemon: &DaemonHandle, device: &DeviceView) {
    let facts = Facts::now(requirements::Facts::now(Some(device)), device);
    let rows = rows(&facts);
    let Some(entry) = ensure_search(win) else {
        return;
    };
    // The Music row plays the player it was drawn with.
    let key = format!("{}|{}|{:?}", key(&rows), device.id, facts.player);
    if !win.page_changed("actions", key) {
        return;
    }
    let (clamp, filter) = page(daemon, device, &rows);
    // A rebuild keeps what was typed.
    filter(&entry.text());
    FILTER.with(|slot| slot.replace(Some(filter)));
    win.replace_body("actions", &clamp);
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::device_links::packet::PACKET_TYPE_SETTINGS_REQUEST;
    use crate::platform::{evaluate, Distro, Probe};

    fn phone() -> PhoneFacts {
        PhoneFacts {
            id: "p".into(),
            name: "Pixel 9".into(),
            reach: Reach::Ready,
            incoming: crate::device_links::features::FeatureRegistry::desktop()
                .outgoing_capabilities()
                .to_vec(),
            terminal_access: true,
            unlock_on: true,
            control_approved: true,
            glide_here: true,
            notification_access: Some(true),
            ..PhoneFacts::default()
        }
    }

    /// A set-up computer (the probe of `requirements`' tests) and phone,
    /// with everything turned on.
    fn facts() -> Facts {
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
            base: requirements::Facts {
                phone: Some(phone()),
                checks: evaluate(&probe),
                distro: Some(Distro::Arch),
                start_at_login: true,
                extension: Some(ExtensionStatus::Active),
                glide_can_ask_again: false,
                glide_asking: false,
            },
            kind: "Phone".into(),
            glide: Availability::Available,
            glide_problem: None,
            clipboard_sync: true,
            photos: true,
            forward: true,
            walk_away: true,
            bucket: true,
            player: Some("Spotify".into()),
            displays: true,
        }
    }

    fn with_phone(change: impl FnOnce(&mut PhoneFacts)) -> Facts {
        let mut facts = facts();
        change(facts.base.phone.as_mut().unwrap());
        facts
    }

    fn row(facts: &Facts, id: &str) -> Row {
        rows(facts)
            .into_iter()
            .find(|row| row.id == id)
            .unwrap_or_else(|| panic!("no {id} row"))
    }

    /// The row a Find anything action is found in. Exhaustive: a new action
    /// must be given a row.
    fn row_of(action: Action) -> &'static str {
        match action {
            Action::SendFiles => "send",
            Action::SendLink => "link",
            Action::SendClipboard => "clipboard",
            Action::Ring => "ring",
            Action::Nudge => "nudge",
            Action::Lock => "lock-phone",
            Action::PhoneScreen => "phone-screen",
            Action::Insert(_) => "insert",
            Action::Sound(..) => "sound",
            Action::HandOff => "hand-off",
            Action::NewNote => "notes",
            Action::NewTerminal => "terminals",
            Action::Dial => "calls",
            Action::PairAnother => "pair",
            Action::History => "history",
            Action::Shortcuts => "shortcuts",
            Action::Guide => "guide",
            Action::About => "about",
        }
    }

    /// Every Get started card and every Find anything action has its row,
    /// once, in a group; and a phone action that is ready does exactly what
    /// the palette's row does.
    #[test]
    fn every_feature_of_the_guide_and_the_palette_has_a_row() {
        let facts = facts();
        let rows = rows(&facts);
        let ids: Vec<&str> = rows.iter().map(|row| row.id).collect();
        let mut unique = ids.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), ids.len(), "{ids:?}");
        let cards = guide::cards(&guide::Facts {
            phone: facts.base.phone.clone(),
            displays: true,
            ..guide::Facts::default()
        });
        for card in &cards {
            assert!(ids.contains(&card.id), "the guide's {} card", card.id);
        }
        let palette = super::super::palette_model::PhoneState {
            id: "p".into(),
            name: "Pixel 9".into(),
            kind: "phone".into(),
            usable: true,
            files: true,
            clipboard: true,
            ring: true,
            ping: true,
            lock: true,
            screen: true,
            captures: vec![0, 1],
            ..Default::default()
        };
        for action in super::super::palette_model::offered_actions(Some(&palette)) {
            let id = row_of(action);
            let row = rows
                .iter()
                .find(|row| row.id == id)
                .unwrap_or_else(|| panic!("{action:?}: no {id} row"));
            if let Some(Do::Run(Target::PhoneAction(_, sent))) =
                row.button.as_ref().and_then(|(_, go)| match go {
                    Go::Do(what) => Some(what),
                    _ => None,
                })
            {
                assert_eq!(feature_of(*sent), feature_of(action), "{id}");
            }
        }
        for group in Group::ALL {
            assert!(rows.iter().any(|row| row.group == group), "{group:?}");
        }
        assert!(rows.len() >= 30, "{}", rows.len());
    }

    /// No dead row, whatever the state: ready has a button that goes
    /// somewhere real, a step says what it is, what is not available says
    /// why and has no button. Plain words throughout.
    #[test]
    fn no_row_is_dead_in_any_state() {
        let mut broken = facts();
        broken.base.checks = evaluate(&Probe {
            desktop: "sway".into(),
            wayland_display: true,
            session_bus: true,
            config_writable: true,
            ..Probe::default()
        });
        broken.base.distro = Some(Distro::Debian);
        broken.base.extension = None;
        broken.glide = Availability::Unavailable("This desktop cannot share the mouse");
        let mut off = facts();
        off.clipboard_sync = false;
        off.photos = false;
        off.forward = false;
        off.walk_away = false;
        off.bucket = false;
        off.player = None;
        off.base.start_at_login = false;
        off.base.extension = Some(ExtensionStatus::Off);
        let states = [
            facts(),
            broken,
            off,
            with_phone(|p| p.reach = Reach::Offline),
            with_phone(|p| p.reach = Reach::Connecting),
            with_phone(|p| p.incoming.clear()),
            with_phone(|p| {
                p.terminal_access = false;
                p.unlock_on = false;
                p.control_approved = false;
                p.glide_here = false;
                p.notification_access = Some(false);
            }),
        ];
        for facts in &states {
            assert!(rows(facts).len() >= 30, "every state lists every feature");
            for row in rows(facts) {
                let id = row.id;
                match &row.state {
                    State::Ready => assert!(row.button.is_some(), "{id}: ready, no button"),
                    State::Step(words) => assert!(!words.is_empty(), "{id}"),
                    State::Off(why) => {
                        assert!(!why.is_empty(), "{id}");
                        assert!(row.button.is_none(), "{id}: a dead button");
                    }
                    State::OnPhone => assert!(row.line.starts_with("On "), "{id}"),
                }
                if let Some((words, go)) = &row.button {
                    super::super::onboarding::assert_plain(words);
                    match go {
                        Go::Do(Do::Run(Target::Settings(index))) => {
                            let index = &super::super::prefs::section_of(*index);
                            assert!(*index < super::super::prefs::GROUPS.len());
                            // 0 is also what a misspelt name falls back to
                            // (debug builds panic on one): only the rows of
                            // This device may open it.
                            assert!(
                                *index != 0 || ["start-at-login", "top-bar"].contains(&id),
                                "{id}: a named page, not the first"
                            );
                        }
                        Go::Do(Do::Run(Target::Page(page))) => {
                            let (page, _) = super::super::resolve_page(page);
                            assert!(
                                super::super::PAGES.iter().any(|(name, _, _)| *name == page),
                                "{id}: {page}"
                            )
                        }
                        Go::Do(Do::Fix(fix)) => assert!(fix.label().is_some(), "{id}"),
                        _ => {}
                    }
                }
                super::super::onboarding::assert_plain(&row.title);
                super::super::onboarding::assert_plain(&row.line);
            }
        }
    }

    /// A phone action: ready does what its tile does; away it is Try again;
    /// an older phone says to update it, with no button.
    /// A wlroots portal (ScreenCast, no RemoteDesktop): the phone watches
    /// this screen, so its row is not off, and Extend says its own reason.
    #[test]
    fn a_view_only_desktop_shares_the_screen_and_says_control_is_missing() {
        let mut sway = facts();
        sway.base.checks = evaluate(&Probe {
            portals: ["ScreenCast"].map(String::from).into(),
            session_names: ["org.freedesktop.portal.Desktop".to_string()].into(),
            ..sway_probe()
        });
        let screen = row(&sway, "desk-screen");
        assert!(!matches!(screen.state, State::Off(_)), "{:?}", screen.state);
        assert!(screen.line.contains("not control it"), "{}", screen.line);
        assert!(!screen.line.contains(crate::platform::SHARE_THROUGH_DESKTOP));
        // The portal started incompletely: the stale words and one Fix, no "needs a newer ...".
        let mut stale = facts();
        let words = "Plasma's screen sharing service started incompletely";
        for check in stale.base.checks.iter_mut().filter(|c| c.id == "extend") {
            check.level = Level::Missing;
            check.detail = words.into();
        }
        let extend = row(&stale, "extend");
        assert!(matches!(&extend.state, State::Step(shown) if shown.starts_with(words)));
        assert!(matches!(
            extend.button,
            Some((_, Go::Do(Do::Fix(Fix::RestartPortal | Fix::LogOut))))
        ));
        match row(&sway, "extend").state {
            State::Off(why) => assert!(why.contains("second screen"), "{why}"),
            other => panic!("extend: {other:?}"),
        }
    }

    fn sway_probe() -> Probe {
        Probe {
            desktop: "sway".into(),
            session_type: Some("wayland".into()),
            wayland_display: true,
            session_bus: true,
            config_writable: true,
            elements: ["webrtcbin", "pipewiresrc", "vp8enc", "vp8dec"]
                .map(String::from)
                .into(),
            ..Probe::default()
        }
    }

    #[test]
    fn a_phone_action_says_what_it_needs() {
        let send = row(&facts(), "send");
        assert_eq!(send.state, State::Ready);
        assert_eq!(
            send.button,
            Some((
                "Choose files".into(),
                Go::Do(Do::Run(Target::PhoneAction("p".into(), Action::SendFiles)))
            ))
        );
        let away = row(&with_phone(|p| p.reach = Reach::Offline), "send");
        assert_eq!(away.state, State::Step("Can't reach Pixel 9".into()));
        assert_eq!(
            away.button,
            Some((
                "Try again".into(),
                Go::Do(Do::Fix(Fix::Reconnect("p".into())))
            ))
        );
        let connecting = row(&with_phone(|p| p.reach = Reach::Connecting), "send");
        assert!(
            matches!(connecting.state, State::Off(_)),
            "waits, no button"
        );
        let old = row(&with_phone(|p| p.incoming.clear()), "ring");
        let State::Off(why) = &old.state else {
            panic!("{:?}", old.state)
        };
        assert!(why.contains("Update DeskLink on Pixel 9"), "{why}");
        assert_eq!(old.button, None);

        // Off by choice: the step turns it on (the Bucket at once).
        let mut off = facts();
        off.bucket = false;
        off.clipboard_sync = false;
        assert_eq!(
            row(&off, "bucket").button.unwrap().1,
            Go::Do(Do::Fix(Fix::TurnOnBucket("p".into())))
        );
        assert_eq!(
            row(&off, "clipboard").button.unwrap().1,
            Go::Do(Do::Fix(Fix::TurnOnHere("p".into(), Switch::Clipboard)))
        );
        // Each of these is one click, not a trip to Settings.
        off.photos = false;
        off.forward = false;
        off.walk_away = false;
        for (id, switch) in [
            ("photos", Switch::Photos),
            ("forward", Switch::ForwardNotifications),
            ("walk-away", Switch::WalkAway),
        ] {
            assert_eq!(
                row(&off, id).button,
                Some((
                    "Turn on".into(),
                    Go::Do(Do::Fix(Fix::TurnOnHere("p".into(), switch)))
                ))
            );
        }
        // A step the phone takes: the words, no button.
        let access = row(
            &with_phone(|p| p.notification_access = Some(false)),
            "notifications",
        );
        let State::Step(words) = &access.state else {
            panic!("{:?}", access.state)
        };
        assert!(words.contains("Notification access"), "{words}");
        assert_eq!(access.button, None);
        // Insert and Sound open their tiles' menus.
        assert_eq!(row(&facts(), "insert").button.unwrap().1, Go::Insert);
        assert_eq!(row(&facts(), "sound").button.unwrap().1, Go::Sound);
    }

    /// Glide's row follows every state, with the one action that helps.
    #[test]
    fn glide_says_every_state_with_its_action() {
        let glide = |facts: &Facts| {
            let row = row(facts, "glide");
            (row.state, row.button)
        };
        let fix = |words: &str, fix: Fix| Some((words.to_string(), Go::Do(Do::Fix(fix))));

        // Ready.
        assert_eq!(
            glide(&facts()),
            (
                State::Ready,
                Some((
                    "Glide settings".into(),
                    Go::Do(Do::Run(guide::settings("Screen and control")))
                ))
            )
        );
        // This computer cannot capture the mouse: why, no button.
        let mut unsupported = facts();
        unsupported.glide = Availability::Unavailable("This desktop cannot share the mouse");
        assert_eq!(
            glide(&unsupported),
            (
                State::Off("This desktop cannot share the mouse".into()),
                None
            )
        );
        // The portal started incompletely: one button, never a version claim.
        let mut stale = facts();
        stale.glide = Availability::PortalStale;
        let (state, button) = glide(&stale);
        let State::Step(words) = state else {
            panic!("stale portal is a step")
        };
        assert!(words.starts_with(crate::device_links::portal_health::stale_words()));
        assert!(!words.contains("needs"));
        assert!(matches!(
            button,
            Some((_, Go::Do(Do::Fix(Fix::RestartPortal | Fix::LogOut))))
        ));
        // Off here: turn it on.
        assert_eq!(
            glide(&with_phone(|p| p.glide_here = false)),
            (
                State::Step("It is off on this computer".into()),
                fix("Turn on Glide", Fix::TurnOnGlide("p".into()))
            )
        );
        // The phone said no: ask it (it takes the ask).
        let said_no = with_phone(|p| p.glide_off_there = true);
        assert!(phone()
            .incoming
            .iter()
            .any(|t| t == PACKET_TYPE_SETTINGS_REQUEST));
        assert_eq!(
            glide(&said_no).1,
            fix("Ask on device", Fix::AskPhone("p".into(), "glide", false))
        );
        // Locked: unlock it, nothing to click here.
        let locked = glide(&with_phone(|p| {
            p.glide_off_there = true;
            p.glide_locked = true;
        }));
        let State::Step(words) = &locked.0 else {
            panic!("{locked:?}")
        };
        assert!(words.starts_with("Unlock Pixel 9 to use Glide"), "{words}");
        assert_eq!(locked.1, None);
        // The desktop's dialog is up: answer it.
        let mut asking = facts();
        asking.base.glide_asking = true;
        // ... and when it never shows, "Ask again" ends the wait and asks anew.
        let (State::Step(words), action) = glide(&asking) else {
            panic!("{:?}", glide(&asking))
        };
        assert_eq!(action, fix("Ask again", Fix::AskGlideAgain));
        assert!(words.contains("asking for permission"), "{words}");
        // Refused or unanswered: turn on again.
        let mut paused = facts();
        paused.base.glide_can_ask_again = true;
        paused.glide_problem = Some("Off for now because you said no.".into());
        assert_eq!(glide(&paused).1, fix("Turn on again", Fix::AskGlide));
        // Some other problem: said, with its settings.
        let mut stuck = facts();
        stuck.glide_problem = Some("Glide stopped working".into());
        assert_eq!(glide(&stuck).0, State::Step("Glide stopped working".into()));
        // Away, or an older phone.
        assert_eq!(
            glide(&with_phone(|p| p.reach = Reach::Offline)).1,
            fix("Try again", Fix::Reconnect("p".into()))
        );
        assert!(matches!(
            glide(&with_phone(|p| p.incoming.clear())),
            (State::Off(_), None)
        ));
    }

    /// The key moves with a state or a button, nothing else.
    #[test]
    fn the_key_follows_the_states() {
        let same = key(&rows(&facts()));
        assert_eq!(same, key(&rows(&facts())));
        assert_ne!(same, key(&rows(&with_phone(|p| p.glide_here = false))));
        assert_ne!(same, key(&rows(&with_phone(|p| p.reach = Reach::Offline))));
    }

    // ---- On Home (the dedicated test display) ---------------------------------

    /// Every label's text under `widget`, and every status pill's word.
    fn texts(widget: &gtk::Widget, out: &mut Vec<String>) {
        if let Some(label) = widget.downcast_ref::<gtk::Label>() {
            out.push(label.label().to_string());
        }
        let mut child = widget.first_child();
        while let Some(c) = child {
            texts(&c, out);
            child = c.next_sibling();
        }
    }

    fn drawn(facts: &Facts, id: &str) -> (gtk::ListBoxRow, Vec<String>, i32) {
        let (daemon, _commands) = DaemonHandle::detached();
        let device = super::super::debug_fake_device("paired", "Pixel 9");
        let (widget, _button) = action_row(&row(facts, id), &daemon, &device);
        let mut words = Vec::new();
        texts(widget.upcast_ref(), &mut words);
        let height = widget.measure(gtk::Orientation::Vertical, 760).0;
        (widget, words, height)
    }

    /// The All actions page: no "Ready" chip when all is fine (it is still
    /// said to a screen reader), the one-line explanation is in the row and
    /// the row is compact; a step says why and has its button, nothing twice; a feature that is off says why in the row and has no pill.
    #[test]
    fn a_ready_row_is_quiet_and_compact_and_a_step_row_says_why() {
        crate::test_display::run(|| {
            let resources = crate::load_resources().expect("the bundled resources");
            gtk::gio::resources_register(&resources);
            let (widget, words, height) = drawn(&facts(), "send");
            assert!(!words.iter().any(|w| w == "Ready"), "{words:?}");
            assert!(
                words.iter().any(|w| w.contains("They land on")),
                "the line is in the row: {words:?}"
            );
            assert!(widget.is_activatable(), "the whole row opens it");
            assert!(height <= 64, "a compact row, not {height}px");
            let mut off = facts();
            off.bucket = false;
            let (widget, words, _) = drawn(&off, "bucket");
            assert!(words.iter().any(|w| w == "It is off"), "{words:?}");
            assert!(words.iter().any(|w| w == "Turn on"), "{words:?}");
            assert!(!words.iter().any(|w| w == "One step"), "{words:?}");
            assert!(widget.is_activatable());
            let (widget, words, _) = drawn(&with_phone(|p| p.incoming.clear()), "ring");
            assert!(!words.iter().any(|w| w == "Not available"), "{words:?}");
            assert!(
                words.iter().any(|w| w.contains("can't do this yet")),
                "it says why: {words:?}"
            );
            assert!(!widget.is_activatable(), "nothing to press");
        });
    }

    /// Search finds a row by its title, its line, its group and the words
    /// people use for it; every word must occur; nothing typed finds all.
    #[test]
    fn a_search_finds_rows_by_title_group_and_synonym() {
        let rows = rows(&facts());
        let glide = rows.iter().find(|row| row.id == "glide").unwrap();
        let text = search_text(glide);
        for hit in ["glide", "Mouse", "touchpad edge", "screen and control", ""] {
            assert!(matches(&text, hit), "{hit}");
        }
        for miss in ["bucket", "glide zzz"] {
            assert!(!matches(&text, miss), "{miss}");
        }
    }

    /// The header's search entry narrows the All actions page to the rows it
    /// finds and hides a group left with none; clearing it brings them back,
    /// and leaving the page takes the entry out of the header.
    #[test]
    fn the_header_search_filters_the_all_actions_page() {
        crate::test_display::run(|| {
            let resources = crate::load_resources().expect("the bundled resources");
            gtk::gio::resources_register(&resources);
            let app = adw::Application::builder()
                .application_id("derx06.desklink.com.test")
                .build();
            let window = DesklinkWindow::new(&app);
            let (daemon, _commands) = DaemonHandle::detached();
            window.set_daemon(daemon);
            let phone = super::super::debug_fake_device("paired", "Pixel 9");
            let id = phone.id.clone();
            use adw::subclass::prelude::ObjectSubclassIsExt;
            window.imp().fake_devices.borrow_mut().push(phone);
            window.select_device(&id);
            window.present();
            pump();
            assert!(window.show_page("actions"));
            window.refresh_devices();
            pump();
            let entry = window.page_search_entry().expect("the entry in the bar");
            let visible = |name: &str| {
                super::super::named_widgets(window.upcast_ref(), name)
                    .into_iter()
                    .any(|w| w.widget_name() == name && w.is_mapped())
            };
            assert!(visible("glide") && visible("send"), "everything at first");
            entry.set_text("glide");
            for _ in 0..4 {
                pump();
            }
            assert!(visible("glide") && !visible("send"), "only Glide");
            entry.set_text("zzzz");
            for _ in 0..4 {
                pump();
            }
            assert!(!visible("glide") && visible("everything-none"), "says so");
            entry.set_text("");
            for _ in 0..4 {
                pump();
            }
            assert!(visible("glide") && visible("send"), "all back");
            window.show_page("home");
            pump();
            assert!(
                !window.header_has_actions(),
                "the toggle left with the page"
            );
            window.close();
        });
    }

    /// The pill is for a pending step only (the All actions page).
    #[test]
    fn only_a_step_has_a_pill() {
        assert!(State::Ready.pill().is_none());
        assert!(State::Step("x".into()).pill().is_some());
        assert!(State::Off("x".into()).pill().is_none());
        assert!(State::OnPhone.pill().is_none());
    }

    fn pump() {
        let context = gtk::glib::MainContext::default();
        for _ in 0..30 {
            while context.iteration(false) {}
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    /// Find anything finds every row of this list, every sidebar page and
    /// every setting by its title and by a word people use for it; a row
    /// that is also an action is listed once.
    #[test]
    fn find_anything_finds_every_feature_page_and_setting_by_title_and_synonym() {
        use super::super::palette::feature_entries;
        use super::super::palette_model::{
            build, fold, search, subpages, PhoneState, Sources, Target, FEATURE_WORDS,
            PAGE_SYNONYMS,
        };
        let rows = rows(&facts());
        let device = super::super::debug_fake_device("paired", "Pixel 9");
        let sources = Sources {
            paired: true,
            phone: Some(PhoneState::from_device(&device)),
            pages: super::super::PAGES.to_vec(),
            settings: subpages(true),
            features: feature_entries(&rows),
            ..Sources::default()
        };
        let items = build(&sources);
        let finds = |query: &str, title: &str| {
            search(&items, query)
                .iter()
                .flat_map(|section| section.items.iter())
                .any(|i| fold(&items[*i].title) == fold(title))
        };
        for row in &rows {
            let (_, words) = FEATURE_WORDS
                .iter()
                .find(|(id, _)| *id == row.id)
                .unwrap_or_else(|| panic!("{} has no words in FEATURE_WORDS", row.id));
            assert!(finds(&row.title, &row.title), "its title finds {}", row.id);
            let word = words.split_whitespace().next().unwrap();
            assert!(finds(word, &row.title), "{word} finds {}", row.id);
            assert_eq!(
                items
                    .iter()
                    .filter(
                        |item| item.group != super::super::palette_model::Group::Settings
                            && fold(&item.title) == fold(&row.title)
                    )
                    .count(),
                1,
                "{} is listed once (bar its settings page)",
                row.title
            );
        }
        for (id, _) in FEATURE_WORDS {
            assert!(rows.iter().any(|row| row.id == id), "{id} is no row");
        }
        for (name, title, _) in super::super::PAGES {
            assert!(finds(title, title), "its title finds the {name} page");
            let word = PAGE_SYNONYMS
                .iter()
                .find(|(page, _)| page == name)
                .map(|(_, words)| words.split_whitespace().next().unwrap())
                .unwrap();
            assert!(
                search(&items, word)
                    .iter()
                    .flat_map(|section| section.items.iter())
                    .any(|i| items[*i].target == Target::Page(name)),
                "{word} finds the {name} page"
            );
        }
        // The owner's own words.
        for (query, title) in [
            ("pictures", "Photos from Pixel 9"),
            ("gallery", "Photos from Pixel 9"),
            ("mouse", "Glide"),
            ("touchpad", "Glide"),
            ("mirror", "Phone screen"),
            ("cast", "Phone screen"),
            ("see my phone", "Phone screen"),
            ("unlock", "Lock and unlock"),
            ("copy paste", "Clipboard"),
            ("dial", "Dial a number"),
            ("contacts", "Contacts"),
            ("alerts", "Pixel 9's notifications"),
            // The names these rows had before they took the phone's.
            ("find my phone", "Ring phone"),
            ("sound both ways", "Sound"),
            ("copy on one", "Clipboard"),
            ("notes on both", "Notes"),
            ("terminals on both", "Terminals"),
            ("quick settings tiles", "Tiles and widgets (on the device)"),
            ("alerts on", "This computer's notifications on Pixel 9"),
            ("music", "Music and videos"),
            ("ping", "Send a nudge"),
            ("share", "Send files"),
            ("bucket", "Bucket"),
            ("shell", "New terminal"),
            ("forget", "Unpair Pixel 9…"),
            ("remove phone", "Unpair Pixel 9…"),
        ] {
            assert!(finds(query, title), "{query} finds {title}");
        }
    }

    /// The All actions page (it was Home's last section): a row for each
    /// feature, and a button that does something: Turn on Glide sends the
    /// setting and opens Settings; New note opens a note to type in.
    #[test]
    fn the_all_actions_page_has_every_feature_and_each_button_acts() {
        use adw::subclass::prelude::ObjectSubclassIsExt;
        crate::test_display::run(|| {
            let resources = crate::load_resources().expect("the bundled resources");
            gtk::gio::resources_register(&resources);
            let app = adw::Application::builder()
                .application_id("derx06.desklink.com.test")
                .build();
            let window = DesklinkWindow::new(&app);
            let (daemon, commands) = DaemonHandle::detached();
            daemon.set_load_state_for_tests(crate::device_links::daemon::handle::LOAD_KNOWN);
            window.set_daemon(daemon);
            let phone = super::super::debug_fake_device("paired", "Pixel 9");
            let id = phone.id.clone();
            window.imp().fake_devices.borrow_mut().push(phone.clone());
            window.select_device(&id);
            window.present();
            pump();
            assert!(window.show_page("actions"));
            window.refresh_devices();
            pump();
            let root: gtk::Widget = window.clone().upcast();
            let section = super::super::named_widgets(&root, "everything")
                .into_iter()
                .find(|w| w.widget_name() == "everything")
                .expect("the list on the All actions page");
            let expected = rows(&Facts::now(requirements::Facts::now(Some(&phone)), &phone));
            for row in &expected {
                assert!(
                    super::super::named_widgets(&section, row.id)
                        .iter()
                        .any(|w| w.widget_name() == row.id),
                    "{} is listed",
                    row.id
                );
                if row.button.is_some() {
                    assert!(
                        !super::super::named_widgets(&section, &format!("everything-{}", row.id))
                            .is_empty(),
                        "{}: its button",
                        row.id
                    );
                }
            }
            let button = |id: &str| {
                super::super::named_widgets(&section, &format!("everything-{id}"))
                    .into_iter()
                    .next()
                    .and_downcast::<gtk::Button>()
            };
            // Glide is off for a fresh phone: the button turns it on.
            let glide = expected.iter().find(|row| row.id == "glide");
            // Off here; or, once another test started Glide's worker on this
            // display, not available (no Wayland), with no button.
            assert!(
                matches!(
                    glide,
                    Some(Row {
                        button: Some((_, Go::Do(Do::Fix(Fix::TurnOnGlide(_))))),
                        ..
                    }) | Some(Row {
                        state: State::Off(_),
                        button: None,
                        ..
                    })
                ),
                "{glide:?}"
            );
            if let Some(Row {
                button: Some((_, Go::Do(Do::Fix(Fix::TurnOnGlide(_))))),
                ..
            }) = glide
            {
                button("glide").expect("Turn on Glide").emit_clicked();
                pump();
                let sent: Vec<_> = commands.try_iter().collect();
                assert!(
                    sent.iter()
                        .any(|c| matches!(c, DaemonCommand::SetGlide(d, Some(_)) if *d == id)),
                    "{sent:?}"
                );
                assert_eq!(window.imp().page.borrow().as_str(), "settings");
                window.show_page("actions");
                pump();
            }
            let section = super::super::named_widgets(&window.clone().upcast(), "everything")
                .into_iter()
                .find(|w| w.widget_name() == "everything")
                .expect("the list on the All actions page");
            super::super::named_widgets(&section, "everything-notes")
                .into_iter()
                .next()
                .and_downcast::<gtk::Button>()
                .expect("New note")
                .emit_clicked();
            pump();
            assert_eq!(
                window.imp().page.borrow().as_str(),
                "notes",
                "a new note, on the Notes page"
            );
            window.close();
        });
    }
}
