//! "Get started": what DeskLink does, one card each, with the button that
//! does it or opens the right place. The phone's Get started guide is the
//! same list in the same words, said from the phone's side.
//!
//! [`cards`] is pure: the facts come in a [`Facts`]. A card that cannot be
//! used now says why, with the fix as its button: nothing is hidden.

use super::find::{feature_of, Action, Target};
use super::needs::{self, Feature, Fix, PhoneFacts, Reach};
use super::settings::{deep, GROUPS};

pub(crate) const TITLE: &str = "Get started";
pub(crate) const SUBTITLE: &str = "What DeskLink can do, and how to start each one.";
/// Starts the first-run tour again (the main menu has it too).
pub(crate) const REPLAY: &str = "Replay the welcome tour";

/// What a card's button does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Do {
    /// The same as the palette's row ([`super::palette::run`]).
    Run(Target),
    /// A setup row's fix ([`needs::run`]).
    Fix(Fix),
    /// Look for phones on this network (the menu's "Search for devices").
    Discover,
    /// The desktop's display settings, where a second screen is placed.
    Displays,
    /// A page of the system's own settings, by its address.
    #[cfg_attr(not(windows), allow(dead_code))]
    SystemPage(&'static str),
}

/// One card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Card {
    pub id: &'static str,
    pub icon: &'static str,
    pub title: &'static str,
    /// How, in a line or two.
    pub how: String,
    /// Why it cannot be used now; the buttons are then the fix.
    pub not_now: Option<String>,
    pub buttons: Vec<(String, Do)>,
}

/// Everything [`cards`] reads.
#[derive(Debug, Clone, Default)]
pub(crate) struct Facts {
    /// The selected paired phone.
    pub phone: Option<PhoneFacts>,
    /// Where DeskLink sits outside its window: the top bar's menu, or the icon by the clock.
    pub corner: Option<Card>,
    /// What this system's DeskLink cannot do yet, said where it would be: `None` when it can.
    pub no_extend: Option<String>,
    pub no_unlock: bool,
    /// The desktop's display settings can be opened.
    pub displays: bool,
    /// The command that lets DeskLink through this computer's firewall.
    pub firewall: Option<String>,
}

/// What a card needs from the phone.
enum Needs {
    Nothing,
    /// A paired phone.
    Pair,
    /// A paired phone that is reachable and takes `Action`.
    Ready(Action),
}

/// Settings at the subpage called `name` (one of `prefs::GROUPS`).
pub(crate) fn settings(name: &str) -> Target {
    let index = GROUPS.iter().position(|group| *group == name);
    debug_assert!(index.is_some(), "no Settings section called {name}");
    Target::Settings(index.unwrap_or(0))
}

/// Settings at the part `part` of the section called `name` ("Sharing",
/// "Clipboard"): the page opens scrolled to that part's heading.
pub(crate) fn settings_part(name: &str, part: &str) -> Target {
    let Target::Settings(section) = settings(name) else {
        unreachable!("settings() is a Settings target");
    };
    Target::Settings(deep(section, part))
}

pub(crate) fn pair_button(paired: bool) -> (String, Do) {
    let words = if paired {
        "Pair another device"
    } else {
        "Pair a device"
    };
    (words.into(), Do::Run(Target::Action(Action::PairAnother)))
}

/// Why a card cannot be used now, with its fix, or `None`.
fn not_now(phone: Option<&PhoneFacts>, needs: &Needs) -> Option<(String, Vec<(String, Do)>)> {
    let action = match needs {
        Needs::Nothing => return None,
        _ if phone.is_none() => {
            return Some(("Pair a device first.".into(), vec![pair_button(false)]))
        }
        Needs::Pair => return None,
        Needs::Ready(action) => *action,
    };
    let phone = phone?;
    let need = match feature_of(action) {
        Some(feature) => needs::blocker(feature, phone),
        // Reachability is judged before the feature.
        None if phone.reach != Reach::Ready => needs::blocker(Feature::HandOff, phone),
        None => None,
    }?;
    let gap = if need.title.ends_with(['…', '.']) {
        " "
    } else {
        ". "
    };
    let buttons = need
        .fix
        .label()
        .map(|label| vec![(label.to_string(), Do::Fix(need.fix.clone()))])
        .unwrap_or_default();
    Some((format!("{}{gap}{}", need.title, need.detail), buttons))
}

/// The cards, in the phone's order.
pub(crate) fn cards(facts: &Facts) -> Vec<Card> {
    let phone = facts.phone.as_ref();
    let name = phone.map_or("your device", |phone| phone.name.as_str());
    let on_phone = |action: Action| -> Vec<(String, Do)> {
        phone.map_or_else(Vec::new, |phone| {
            let words = match action {
                Action::SendFiles => "Choose files",
                Action::PhoneScreen => "Show phone screen",
                _ => "Ring phone",
            };
            vec![(
                words.to_string(),
                Do::Run(Target::PhoneAction(phone.id.clone(), action)),
            )]
        })
    };
    let mut out = Vec::new();
    let mut add = |id, icon, title, how: String, needs: Needs, buttons: Vec<(String, Do)>| {
        let (not_now, buttons) = match not_now(phone, &needs) {
            Some((why, fix)) => (Some(why), fix),
            None => (None, buttons),
        };
        out.push(Card {
            id,
            icon,
            title,
            how,
            not_now,
            buttons,
        });
    };

    add(
        "pair",
        "desklink-qr-code-scanner-symbolic",
        "Pair a device",
        match phone {
            Some(phone) => format!(
                "Paired with {}. To add another device, show a new code.",
                phone.name
            ),
            None => "Install DeskLink on your device, open it, and scan the code this \
                     computer shows."
                .into(),
        },
        Needs::Nothing,
        vec![pair_button(phone.is_some())],
    );
    add(
        "send",
        "desklink-upload-file-symbolic",
        "Send a file",
        format!("Drop files on this window, or choose them here. They land on {name}."),
        Needs::Ready(Action::SendFiles),
        on_phone(Action::SendFiles),
    );
    add(
        "clipboard",
        "desklink-content-paste-symbolic",
        "Copy on one, paste on the other",
        "Turn on clipboard sharing, then copy on one and paste on the other.".into(),
        Needs::Pair,
        vec![(
            "Clipboard settings".into(),
            Do::Run(settings_part("Sharing", "Clipboard")),
        )],
    );
    add(
        "desk-screen",
        "desklink-desktop-windows-symbolic",
        "See your computer's screen on the device",
        format!(
            "On {name}, tap Desk screen to watch this screen and use the phone as its \
             trackpad and keyboard."
        ),
        Needs::Pair,
        vec![(
            "Control settings".into(),
            Do::Run(settings("Screen and control")),
        )],
    );
    add(
        "extend",
        "desklink-devices-symbolic",
        "Use the device as a second screen",
        format!("On {name}, open Desk screen and choose Extend, then drag windows onto it."),
        Needs::Pair,
        vec![if facts.displays {
            ("Arrange displays".into(), Do::Displays)
        } else {
            (
                "Control settings".into(),
                Do::Run(settings("Screen and control")),
            )
        }],
    );
    add(
        "phone-screen",
        "desklink-mobile-screen-share-symbolic",
        "Share your device's screen to the computer",
        format!("Show {name}'s screen in a window here. The device asks you first."),
        Needs::Ready(Action::PhoneScreen),
        on_phone(Action::PhoneScreen),
    );
    let reads = phone.and_then(|phone| phone.notification_access) != Some(false);
    add(
        "notifications",
        "desklink-notifications-symbolic",
        "Device notifications on the computer",
        if reads {
            format!("Notifications from {name} show up here. Reply to them or dismiss them from this computer.")
        } else {
            format!("Notifications from {name} show up here once {name} allows it. The Notifications page asks {name} for you.")
        },
        Needs::Pair,
        vec![(
            "Open notifications".into(),
            Do::Run(Target::Page("notifications")),
        )],
    );
    add(
        "terminals",
        "desklink-terminal-symbolic",
        "Terminals on both",
        "Start a terminal here or on the device. Make one public to use it from both.".into(),
        Needs::Nothing,
        vec![(
            "New shared terminal".into(),
            Do::Run(Target::Action(Action::NewTerminal)),
        )],
    );
    add(
        "notes",
        "desklink-edit-note-symbolic",
        "Notes on both",
        "Write a note here and it is on the device too, and the other way round.".into(),
        Needs::Nothing,
        vec![("New note".into(), Do::Run(Target::Action(Action::NewNote)))],
    );
    add(
        "ring",
        "desklink-ring-volume-symbolic",
        "Find my phone",
        format!("Make {name} ring so you can find it, even when it is on silent."),
        Needs::Ready(Action::Ring),
        on_phone(Action::Ring),
    );
    add(
        "lock",
        "desklink-lock-symbolic",
        "Lock and unlock",
        if facts.no_unlock {
            "Lock this computer from the device. Unlock it here, as always."
        } else {
            "Lock this computer from the device. To unlock it with the device too, turn that on \
             in Privacy and security."
        }
        .into(),
        Needs::Pair,
        vec![(
            "Privacy and security".into(),
            Do::Run(settings("Privacy and security")),
        )],
    );
    add(
        "glide",
        "desklink-mouse-symbolic",
        "Glide: the mouse moves onto the device",
        format!("Push the mouse past the edge of this screen and it keeps going onto {name}."),
        Needs::Pair,
        vec![(
            "Glide settings".into(),
            Do::Run(settings("Screen and control")),
        )],
    );
    add(
        "widgets",
        "desklink-device-phone-symbolic",
        "Widgets and Quick Settings tiles",
        "On your phone: touch and hold the home screen to add DeskLink widgets, and edit \
         Quick Settings to add its tiles."
            .into(),
        Needs::Nothing,
        Vec::new(),
    );
    if let (Some(why), Some(card)) = (
        facts.no_extend.clone(),
        out.iter_mut().find(|card| card.id == "extend"),
    ) {
        (card.not_now, card.buttons) = (Some(why), Vec::new());
    }
    out.extend(facts.corner.clone());
    let mut how = "Put both on the same Wi-Fi and keep DeskLink open on the device. On the \
                   phone, turn off battery limits for DeskLink: its Get started guide has \
                   the button."
        .to_string();
    let mut buttons = Vec::new();
    if let Some(phone) = phone.filter(|phone| phone.reach == Reach::Offline) {
        buttons.push((
            "Try again".to_string(),
            Do::Fix(Fix::Reconnect(phone.id.clone())),
        ));
    }
    buttons.push(("Search for devices".to_string(), Do::Discover));
    if let Some(command) = &facts.firewall {
        how.push_str(
            " If this computer has a firewall, let DeskLink through: copy the command and \
             run it in a terminal.",
        );
        buttons.push((
            "Copy firewall command".to_string(),
            Do::Fix(Fix::Copy(command.clone())),
        ));
    } else if crate::device_links::pty::host::in_flatpak() {
        // The sandbox cannot see the host's firewall tools, so no button: only the ports.
        how.push_str(
            " If this computer has a firewall, let DeskLink through it (ports 1716 to 1764, and \
             5353 for finding devices).",
        );
    }
    out.push(Card {
        id: "trouble",
        icon: "desklink-wifi-symbolic",
        title: "Can't connect?",
        how,
        not_now: None,
        buttons,
    });
    out
}
