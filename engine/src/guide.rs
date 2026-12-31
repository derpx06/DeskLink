//! "Get started": what DeskLink does and how each thing is started (`present::guide`), with what Windows has instead of
//! GNOME's top bar.

use serde_json::{json, Value};

use crate::device_links::daemon::{DaemonCommand, DaemonHandle};
use crate::find;
use crate::present::guide::{self, Card, Do, Facts};
use crate::present::needs::{self, PhoneFacts};
#[cfg(not(target_os = "macos"))]
use crate::settings::TASKBAR_PAGE;

/// The icon in the menu bar.
#[cfg(target_os = "macos")]
fn corner() -> Card {
    Card {
        id: "top-bar",
        icon: "desklink-keep-symbolic",
        title: "DeskLink in the menu bar",
        how: "Click its icon to send files, ring or lock in one click. Hold Command and drag it to move it.".into(),
        not_now: None,
        buttons: Vec::new(),
    }
}

/// The icon by the clock, and how to keep it in sight.
#[cfg(not(target_os = "macos"))]
fn corner() -> Card {
    Card {
        id: "top-bar",
        icon: "desklink-keep-symbolic",
        title: "DeskLink by the clock",
        how: "Right-click its icon to send files, ring or lock in one click. Windows keeps new icons under the arrow \
              there: drag DeskLink's out to see it always."
            .into(),
        not_now: None,
        buttons: vec![("Taskbar settings".into(), Do::SystemPage(TASKBAR_PAGE))],
    }
}

/// The cards now, with `device` the one the window is about.
fn cards(daemon: &DaemonHandle, device: Option<&str>) -> Vec<Card> {
    let paired: Vec<_> = (daemon.devices().into_iter())
        .filter(|device| device.trusted)
        .collect();
    guide::cards(&Facts {
        phone: (paired.iter())
            .find(|view| Some(view.id.as_str()) == device)
            .or(paired.first())
            .map(PhoneFacts::from_device),
        corner: Some(corner()),
        no_extend: Some(crate::os::NO_EXTEND.into()),
        no_unlock: !crate::platform::works("unlock"),
        ..Facts::default()
    })
}

pub(crate) fn list(daemon: &DaemonHandle, device: Option<&str>) -> Value {
    let cards: Vec<Value> = (cards(daemon, device).iter())
        .map(|card| {
            json!({
                "id": card.id,
                "icon": card.icon,
                "title": card.title,
                "how": card.how,
                "not_now": card.not_now,
                "buttons": card.buttons.iter().map(|(words, _)| words).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({ "title": guide::TITLE, "line": guide::SUBTITLE, "cards": cards })
}

/// Does what the button `words` of the card `id` says. The cards are made anew: a device may have come or gone since.
pub(crate) fn press(
    daemon: &DaemonHandle,
    device: Option<&str>,
    id: &str,
    words: &str,
) -> Result<Value, String> {
    let what = (cards(daemon, device).into_iter())
        .find(|card| card.id == id)
        .and_then(|card| (card.buttons.into_iter()).find(|(said, _)| said == words))
        .map(|(_, what)| what)
        .ok_or("Something has changed since. Open Get started again")?;
    Ok(match what {
        Do::Run(target) => find::go(daemon, target)?,
        Do::Fix(fix) => json!(needs::act(daemon, &fix)),
        Do::Discover => {
            daemon.send(DaemonCommand::Discover);
            json!({ "say": "Looking for devices on this network" })
        }
        Do::SystemPage(page) => json!({ "open": page }),
        Do::Displays => Value::Null,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every button leads somewhere, and what Windows has not is said on its card, not hidden.
    #[test]
    fn every_button_does_something_here() {
        let (daemon, _commands) = DaemonHandle::detached();
        let cards = cards(&daemon, None);
        assert_eq!(cards.len(), 15);
        for card in &cards {
            for (words, _) in &card.buttons {
                let done = press(&daemon, None, card.id, words).unwrap();
                assert!(!done.is_null(), "{}: {words}", card.id);
            }
            assert!(!card.how.contains("GNOME"), "{}", card.id);
        }
        let extend = cards.iter().find(|card| card.id == "extend").unwrap();
        assert_eq!(extend.not_now.as_deref(), Some(crate::os::NO_EXTEND));
        assert!(press(&daemon, None, "send", "Choose files").is_err());
        // The part of a section, by its first row.
        let clipboard = find::go(&daemon, guide::settings_part("Sharing", "Clipboard")).unwrap();
        assert_ne!(clipboard["thing"], "1");
        assert!(clipboard["thing"].is_string());
    }
}
