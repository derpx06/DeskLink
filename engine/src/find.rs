//! "Find anything": one box that finds what DeskLink can do and show (`present::find`). The list is made when the box is
//! opened, a query ranks it, and a chosen row is done from here by its number, so nothing private leaves with a row but
//! the words on it.

use std::collections::HashMap;
use std::sync::Mutex;

use serde_json::{json, Value};

use crate::device_links::daemon::{DaemonCommand, DaemonHandle};
use crate::device_links::pty::registry;
use crate::device_links::{asks, contacts};
use crate::present::capture::CAPTURES;
use crate::present::find::{self, Action, Group, Item, Target};
use crate::present::messages::{questions::Question, Arg, Deed};
use crate::present::settings::first_row;
use crate::present::{links, needs, sent_words, terminals, unavailable_reason};
use crate::{settings, state};

#[derive(Default)]
struct List {
    /// Another one each time the box is opened, so a row is never taken for one of an older list.
    opening: u64,
    items: Vec<Item>,
    scope: String,
    /// The settings there are here, by their title: a row of theirs opens at itself.
    settings: HashMap<String, String>,
}

static LIST: Mutex<Option<List>> = Mutex::new(None);

fn list() -> std::sync::MutexGuard<'static, Option<List>> {
    LIST.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// What a native window has no place for yet.
// ponytail: drop an arm when its page is made
fn has_a_place(target: &Target) -> bool {
    !matches!(target, Target::Page("actions") | Target::Feature(_))
}

/// The box was opened: what there is to find now, with `device` the one the window is about.
pub(crate) fn open(daemon: &DaemonHandle, device: Option<&str>) {
    let devices: Vec<_> = (daemon.devices().into_iter())
        .filter(|device| device.trusted)
        .collect();
    let people = devices
        .iter()
        .flat_map(|device| {
            contacts::list_for_search(&device.id)
                .into_iter()
                .map(|contact| (device.id.clone(), device.name.clone(), contact))
        })
        .collect();
    let sources = find::gather(&devices, device, people);
    let settings = titles(&settings::list(daemon, device, ""));
    let mut items = find::build(&sources);
    items.extend(own_rows());
    items.retain(|item| has_a_place(&item.target) && is_here(item, &settings));
    let mut now = list();
    *now = Some(List {
        opening: now.as_ref().map_or(0, |before| before.opening) + 1,
        items,
        scope: find::scope_line(sources.paired, sources.phone.as_ref()),
        settings,
    });
}

/// The settings only this app has (the shared list is the Linux app's): group, title and what people type for it.
#[cfg(target_os = "macos")]
const OWN_ROWS: [(usize, &str, &str); 2] = [
    (
        0,
        "Icon in the menu bar",
        "tray status icon menu bar notch clock",
    ),
    (
        5,
        "Permissions",
        "privacy security screen recording accessibility notifications local network allow macos",
    ),
];
#[cfg(not(target_os = "macos"))]
const OWN_ROWS: [(usize, &str, &str); 2] = [
    (0, "Icon by the clock", "tray status icon taskbar notification area system tray"),
    (2, "Full control", "administrator admin windows uac permission prompt lock screen password lid closed unattended \
                         remote control anydesk"),
];

fn own_rows() -> impl Iterator<Item = Item> {
    OWN_ROWS.iter().map(|(group, title, words)| {
        let line = format!(
            "Settings \u{00B7} {}",
            crate::present::settings::GROUPS[*group]
        );
        let icon = "desklink-settings-symbolic";
        Item::new(
            Target::Settings(*group),
            Group::Settings,
            title,
            &line,
            icon,
            &format!("setting {words}"),
        )
    })
}

/// A setting of another system is not offered: the settings page has no such row.
fn is_here(item: &Item, settings: &HashMap<String, String>) -> bool {
    item.group != Group::Settings
        || crate::present::settings::GROUPS.contains(&item.title.as_str())
        || settings.contains_key(&item.title)
}

fn titles(sections: &Value) -> HashMap<String, String> {
    let each = |value: &Value, name: &str| value[name].as_array().cloned().unwrap_or_default();
    (sections.as_array().into_iter().flatten())
        .flat_map(|section| each(section, "parts"))
        .flat_map(|part| each(&part, "rows"))
        .filter_map(|row| Some((row["title"].as_str()?.into(), row["key"].as_str()?.into())))
        .collect()
}

/// The box was left: what was copied, written and saved is not kept a second time.
pub(crate) fn close() {
    if let Some(list) = list().as_mut() {
        list.items.clear();
        list.settings.clear();
    }
}

/// The groups that `query` finds, best first, each word cut where it matched.
pub(crate) fn search(query: &str) -> Value {
    let now = list();
    let Some(now) = now.as_ref() else {
        return Value::Null;
    };
    let blank = query.trim().is_empty();
    let sections = find::search(&now.items, query);
    let runs = |text: &str| -> Vec<Value> {
        (find::matched_runs(text, query).into_iter())
            .map(|(text, hit)| json!({ "text": text, "hit": hit }))
            .collect()
    };
    json!({
        "opening": now.opening,
        "scope": now.scope,
        "count": find::count_words(find::count(&sections), blank),
        "nothing": sections.is_empty().then_some([find::NOTHING.0, find::NOTHING.1]),
        "groups": sections.iter().map(|section| json!({
            "title": section.group.title(),
            "rows": section.items.iter().map(|at| {
                let item = &now.items[*at];
                let line = if blank && item.private_subtitle { "" } else { &item.subtitle };
                json!({
                    "at": at,
                    "title": runs(&item.title),
                    "line": runs(line),
                    "icon": item.icon,
                    "action": item.group == Group::Actions,
                    "keys": item.accel.filter(|_| item.target != Target::Action(Action::PairAnother)).map(keys),
                    "blocked": matches!(item.target, Target::Blocked(_)),
                })
            }).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    })
}

/// "<control><shift>d" as it is written on the keys: "Ctrl+Shift+D".
fn keys(accelerator: &str) -> String {
    let named = accelerator
        .replace("<control>", "Ctrl+")
        .replace("<shift>", "Shift+");
    let (held, key) = named.rsplit_once('+').unwrap_or(("", &named));
    let key = match key {
        "comma" => ",".to_string(),
        "question" => "?".to_string(),
        key => key.to_uppercase(),
    };
    format!("{held}+{key}")
}

/// Does what a chosen row stands for; what is left is the window's (`Shell/After.cs`).
pub(crate) fn choose(daemon: &DaemonHandle, opening: u64, at: usize) -> Result<Value, String> {
    let (target, title, settings) = {
        let now = list();
        let item = (now.as_ref())
            .filter(|now| now.opening == opening)
            .and_then(|now| Some((now.items.get(at)?, now)));
        let Some((item, now)) = item else {
            return Err("That list is old. Search again".into());
        };
        (
            item.target.clone(),
            item.title.clone(),
            now.settings.get(&item.title).cloned(),
        )
    };
    match (target, settings) {
        (Target::Settings(_), Some(key)) => Ok(json!({ "page": "settings", "thing": key })),
        (Target::Phone(id), _) => {
            Ok(json!({ "device": id, "say": format!("Now showing {title}") }))
        }
        (target, _) => go(daemon, target),
    }
}

/// Does what a row of the box, or a button of the guide, stands for.
pub(crate) fn go(daemon: &DaemonHandle, target: Target) -> Result<Value, String> {
    Ok(match target {
        Target::Action(action) => on_the_computer(daemon, action)?,
        Target::PhoneAction(device, action) => on_a_device(daemon, &device, action)?,
        // The two shelves beside the notes.
        Target::Page(name @ ("snippets" | "clipboard")) => {
            json!({ "page": "notes", "thing": name })
        }
        Target::Page(name) => json!({ "page": name }),
        Target::Settings(section) => json!({
            "page": "settings",
            "thing": first_row(section).map_or_else(|| section.to_string(), Into::into),
        }),
        Target::Phone(id) => json!({ "device": id }),
        Target::Terminal(id) => json!({ "page": "terminals", "thing": id }),
        Target::File(path) if !path.exists() => {
            return Err("That file is no longer there. It was moved or deleted.".into())
        }
        Target::File(path) => json!({ "open": path }),
        Target::Note(id) => json!({ "page": "notes", "thing": id }),
        Target::Snippet(text) | Target::Clip(text) => json!({ "copy": text, "say": "Copied" }),
        Target::Contact { device, uid } => {
            json!({ "device": device, "page": "contacts", "thing": uid })
        }
        Target::Blocked(need) => json!({ "need": state::need(&need) }),
        Target::Feature(_) => Value::Null,
    })
}

fn on_the_computer(daemon: &DaemonHandle, action: Action) -> Result<Value, String> {
    Ok(match action {
        Action::NewNote => json!({ "page": "notes", "thing": "new" }),
        Action::NewTerminal => json!({ "page": "terminals", "thing": "new" }),
        Action::Dial if !daemon.devices().iter().any(|device| device.trusted) => {
            return Err("Pair a phone first: the call goes out from it".into())
        }
        Action::Dial => json!({ "page": "contacts", "thing": "dial pad" }),
        Action::PairAnother => json!({ "dialog": "pair" }),
        Action::History => json!({ "dialog": "history" }),
        Action::Guide => json!({ "dialog": "guide" }),
        Action::Shortcuts => json!({ "dialog": "shortcuts" }),
        Action::About => json!({ "dialog": "about" }),
        _ => Value::Null,
    })
}

fn on_a_device(daemon: &DaemonHandle, id: &str, action: Action) -> Result<Value, String> {
    let device = (daemon.devices().into_iter())
        .find(|device| device.trusted && device.id == id)
        .ok_or("That device is no longer paired")?;
    // It may have gone since the list was made.
    if let Some(reason) = unavailable_reason(&device) {
        return Err(reason);
    }
    let id = device.id.clone();
    let command = match action {
        Action::SendFiles => return Ok(json!({ "dialog": "files", "device": id })),
        Action::SendLink => return Ok(json!({ "dialog": "link", "device": id })),
        Action::PhoneScreen => return Ok(json!({ "screen": id })),
        Action::HandOff => return hand_off(daemon, id),
        Action::SendClipboard => DaemonCommand::SendClipboard(id),
        Action::Ring => DaemonCommand::SendFindPhone(id),
        Action::Nudge => DaemonCommand::SendPing(id),
        Action::Lock => DaemonCommand::SendLockRequest(id, true),
        Action::Insert(index) => {
            let (kind, target, _, _) = CAPTURES.get(index).ok_or("DeskLink could not do that")?;
            DaemonCommand::Capture(id, (*kind).into(), (*target).into())
        }
        Action::Sound(what, on) => DaemonCommand::Sound(id, what.into(), on),
        _ => return Ok(Value::Null),
    };
    let said = sent_words(&command, &device.name);
    daemon.send(command);
    Ok(json!({ "say": said }))
}

/// Locks here and carries on in the newest terminal on the device; with none it asks whether to start one.
pub(crate) fn hand_off(daemon: &DaemonHandle, id: String) -> Result<Value, String> {
    let device = (daemon.devices().into_iter())
        .find(|device| device.trusted && device.id == id)
        .ok_or("That device is no longer paired")?;
    let name = &device.name;
    if let Some(why) = crate::device_links::desk_features::handoff_refusal(&id, name) {
        return Err(why);
    }
    if registry::newest_session_for(&id).is_some() {
        daemon.send(DaemonCommand::LockAndHandOff);
        return Ok(Value::Null);
    }
    let (title, words, yes) = terminals::no_terminal_words(name);
    Ok(json!({ "ask": Question {
        id: "hand-off".into(),
        title: title.into(),
        words,
        yes,
        no: "Cancel",
        deed: Deed { action: "hand-off-start", args: vec![Arg::Text(id)] },
        refusal: None,
    } }))
}

/// The dialog that sends a link: its words, and for what is typed whether it is one.
pub(crate) fn link_words(device: &str, typed: &str) -> Value {
    json!({
        "title": links::SEND_A_LINK.0,
        "words": links::opens_on(device),
        "hint": links::SEND_A_LINK.1,
        "ready": links::link_to_send(typed).is_some(),
    })
}

pub(crate) fn send_link(
    daemon: &DaemonHandle,
    device: String,
    typed: &str,
) -> Result<Value, String> {
    let link = links::link_to_send(typed).ok_or("That is not a web address")?;
    daemon.send(DaemonCommand::SendShareText(device, link));
    Ok(json!({ "say": links::SEND_A_LINK.2 }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(title: &str, group: Group, target: Target) -> Item {
        find::build(&find::Sources::default())
            .into_iter()
            .next()
            .map(|mut item| {
                (item.title, item.group, item.target) = (title.into(), group, target);
                item
            })
            .unwrap()
    }

    /// The Linux app's own settings and pages are in the shared list; here they lead nowhere.
    #[test]
    fn only_what_this_window_has_is_offered() {
        let settings = HashMap::from([("Start at login".to_string(), "login".to_string())]);
        let row = |title: &str| item(title, Group::Settings, Target::Settings(0));
        assert!(is_here(&row("Start at login"), &settings));
        assert!(is_here(&row("Sharing"), &settings), "a section");
        assert!(!is_here(&row("GNOME extension"), &settings));
        assert!(is_here(
            &item("Notes", Group::Pages, Target::Page("notes")),
            &settings
        ));
        assert!(!has_a_place(&Target::Page("actions")));
        assert!(has_a_place(&Target::Action(Action::NewNote)));
    }

    /// Settings the Linux app does not have are found too, by what people call them, and only where there is a row.
    #[test]
    fn this_apps_own_settings_are_found() {
        let items: Vec<_> = own_rows().collect();
        #[cfg(not(target_os = "macos"))]
        let wanted = [
            ("full control", "Full control"),
            ("admin", "Full control"),
            ("tray", "Icon by the clock"),
        ];
        #[cfg(target_os = "macos")]
        let wanted = [
            ("permissions", "Permissions"),
            ("accessibility", "Permissions"),
            ("tray", "Icon in the menu bar"),
        ];
        for (typed, title) in wanted {
            let found = find::search(&items, typed);
            assert_eq!(items[found[0].items[0]].title, title, "{typed}");
        }
        assert!(
            !is_here(&items[1], &HashMap::new()),
            "no device: no such row"
        );
    }

    /// A row is done by its number: never one of a list that was made anew since, and none once the box is left.
    #[test]
    fn a_row_of_an_older_list_does_nothing() {
        let (daemon, _commands) = DaemonHandle::detached();
        open(&daemon, None);
        let before = search("new note");
        let at = before["groups"][0]["rows"][0]["at"].as_u64().unwrap() as usize;
        let opening = before["opening"].as_u64().unwrap();
        let note = choose(&daemon, opening, at).unwrap();
        assert_eq!(note, json!({ "page": "notes", "thing": "new" }));
        open(&daemon, None);
        assert!(choose(&daemon, opening, at).is_err());
        close();
        assert!(choose(&daemon, opening + 1, at).is_err());
        assert!(search("new note")["groups"].as_array().unwrap().is_empty());
    }

    #[test]
    fn keys_are_written_as_on_the_keyboard() {
        assert_eq!(keys("<control>o"), "Ctrl+O");
        assert_eq!(keys("<control><shift>d"), "Ctrl+Shift+D");
        assert_eq!(keys("<control>comma"), "Ctrl+,");
        assert_eq!(keys("<control>question"), "Ctrl+?");
    }
}
