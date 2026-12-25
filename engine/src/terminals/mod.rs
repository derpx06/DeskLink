//! The Terminals page: the shared terminals at this computer, and the one that is open in the window (`live`).

mod frame;
mod keys;
mod live;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use serde_json::{json, Value};

use crate::device_links::config;
use crate::device_links::daemon::DaemonHandle;
use crate::device_links::device::DeviceView;
use crate::device_links::pty::registry::{folders, SessionInfo};
use crate::device_links::pty::{desk, system as sys};
use crate::device_links::webrtc::terminal_bridge::{
    attached_devices, end_device_sessions, set_public,
};
use crate::present::terminals as words;
use crate::present::Status;
use crate::terminal_previews as previews;
use crate::terminal_spans::{hex, Span};
use live::Live;

/// The device the page is about, and every device's id and name.
struct Around {
    device: DeviceView,
    known: Vec<(String, String)>,
}

/// The page for `device`.
pub(crate) fn page(daemon: &DaemonHandle, device: &str) -> Result<Value, String> {
    let views = daemon.devices();
    let around = Around {
        known: views
            .iter()
            .map(|view| (view.id.clone(), view.name.clone()))
            .collect(),
        device: views
            .into_iter()
            .find(|view| view.id == device)
            .ok_or("That device is not paired")?,
    };
    let sessions = previews::sessions();
    let recent: Vec<String> = (config::app_settings()
        .folders_by_phone
        .into_values()
        .flatten())
    .collect();
    let access = words::no_access(&around.device);
    Ok(json!({
        "no_access": access.map(|why| json!({ "title": why.title, "words": why.words, "can_allow": why.can_allow })),
        "note": words::note(&around.device),
        "folders": folders(&sessions, &recent),
        "sessions": sessions.iter().map(|info| {
            let alone = sessions.iter().filter(|other| other.title == info.title).count() == 1;
            session(info, alone, &around)
        }).collect::<Vec<_>>(),
    }))
}

/// What a terminal's tab says: its name, and where or since when it runs if another has the same name.
fn tab(title: &str, alone: bool, folder: Option<&str>, started: Option<&str>) -> String {
    let which = folder
        .and_then(|folder| folder.rsplit(['/', '\\']).find(|part| !part.is_empty()))
        .or(started);
    match which {
        Some(which) if !alone => format!("{title} \u{b7} {which}"),
        _ => title.to_string(),
    }
}

fn session(info: &SessionInfo, alone: bool, Around { device, known }: &Around) -> Value {
    let attached = attached_devices(&info.id);
    let running = info.exit_status.is_none();
    let view = previews::screen_view(info, previews::CARD_LINES);
    let lines = previews::last_lines(&view.contents, usize::MAX);
    let (status, state) = words::status_for(
        info.exit_status,
        running && previews::waiting_for_input(&lines),
        attached.contains(&device.id),
        attached.iter().any(|other| *other != device.id),
        &device.name,
    );
    let title = previews::display_title(&info.title);
    let public = previews::is_public(&info.id);
    let started = previews::started(&info.id);
    let tab = tab(&title, alone, info.cwd.as_deref(), started.as_deref());
    let facts = [
        ("Folder", info.cwd.clone()),
        (
            "Shell",
            Some(
                info.shell
                    .clone()
                    .unwrap_or_else(|| info.title.trim_start_matches('-').to_string()),
            ),
        ),
        ("Started", started),
        ("Size", Some(format!("{} \u{d7} {}", info.cols, info.rows))),
    ];
    json!({
        "id": info.id,
        "label": words::card_label(&title, &state, &words::preview_line(&lines)),
        "title": title,
        "tab": tab,
        "origin": words::origin(info),
        "state": state,
        "tone": match status {
            Status::Ok => "good",
            Status::Idle => "idle",
            Status::Err => "bad",
            Status::Warn => "warn",
            Status::Live => "live",
        },
        "tint": words::tile_tint(info.exit_status, status),
        "running": running,
        "lines": view.styled.iter().map(|line| line.iter().map(span).collect()).collect::<Vec<Value>>(),
        "size": words::size_words(info, known),
        "phone_size": info.phone_size,
        "foot": words::foot(info, &attached, device, known),
        "shared": !attached.is_empty(),
        "on": attached.iter().map(|id| json!({
            "id": id,
            "name": known.iter().find(|(known, _)| known == id).map_or("A device", |(_, name)| name),
        })).collect::<Vec<_>>(),
        "public": public,
        "hint": (public && !attached.contains(&device.id) && device.terminal_access).then(|| {
            format!("Not open on {}. It can join from its Terminals tab.", device.name)
        }),
        "facts": facts.into_iter().filter_map(|(name, value)| Some([name.to_string(), value?])).collect::<Vec<_>>(),
    })
}

fn span(span: &Span) -> Value {
    json!({
        "text": span.text,
        "color": span.fg.map(hex),
        "bold": span.bold,
        "italic": span.italic,
        "underline": span.underline,
        "dim": span.dim,
    })
}

/// The terminals open in the window.
fn open() -> MutexGuard<'static, HashMap<String, Live>> {
    static OPEN: OnceLock<Mutex<HashMap<String, Live>>> = OnceLock::new();
    OPEN.get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The calls whose name starts with `terminal_`.
pub(crate) fn act(what: &str, with: Value, tell: fn(&str)) -> Result<Value, String> {
    fn read<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, String> {
        serde_json::from_value(value).map_err(|error| error.to_string())
    }
    let on = |id: &str, body: &mut dyn FnMut(&mut Live) -> Value| {
        open()
            .get_mut(id)
            .map(body)
            .ok_or_else(|| "That terminal is not open here".to_string())
    };
    match what {
        // A new one, in a folder or none. It can take a moment: not for the window's thread.
        "new" => {
            let folder: Option<String> = read(with)?;
            return desk::start_session(desk::DESK_OWNER, folder.as_deref())
                .map(Value::from)
                .inspect_err(|error| eprintln!("[Terminal] Could not start one: {error}"));
        }
        "open" => {
            let (id, rows, cols): (String, u16, u16) = read(with)?;
            // Joined before the lock is taken: it can take seconds.
            let live = Live::open(&id, rows, cols, Arc::new(tell));
            // One that was open is let go of after the lock: it may take a moment.
            let before = open().insert(id, live);
            drop(before);
        }
        "close" => {
            let id: String = read(with)?;
            let left = open().remove(&id);
            drop(left);
        }
        "size" => {
            let (id, rows, cols): (String, u16, u16) = read(with)?;
            return on(&id, &mut |live| {
                live.resize(rows, cols);
                Value::Null
            });
        }
        "frame" => {
            let (id, all): (String, bool) = read(with)?;
            return on(&id, &mut |live| live.frame(all));
        }
        "type" => {
            let (id, text): (String, String) = read(with)?;
            return on(&id, &mut |live| {
                live.type_in(&text);
                Value::Null
            });
        }
        "paste" => {
            let (id, text, sure): (String, String, bool) = read(with)?;
            return on(&id, &mut |live| json!(live.paste(&text, sure)));
        }
        "key" => {
            let (id, key): (String, keys::Key) = read(with)?;
            return on(&id, &mut |live| json!(live.key(&key)));
        }
        "mouse" => {
            let (id, mouse): (String, keys::Mouse) = read(with)?;
            return on(&id, &mut |live| json!(live.mouse(&mouse)));
        }
        "scroll" => {
            let (id, lines): (String, i32) = read(with)?;
            return on(&id, &mut |live| {
                live.scroll(lines);
                Value::Null
            });
        }
        "words" => {
            let (id, from, to): (String, (usize, u16), (usize, u16)) = read(with)?;
            return on(&id, &mut |live| json!(live.words(from, to)));
        }
        "text" => return on(&read::<String>(with)?, &mut |live| json!(live.text())),
        "take_size" => {
            return on(&read::<String>(with)?, &mut |live| {
                live.take_size();
                Value::Null
            })
        }
        "end" => previews::close(&read::<String>(with)?),
        "window" => desk::open_on_desktop(&read::<String>(with)?),
        "public" => {
            let (id, public): (String, bool) = read(with)?;
            set_public(&id, public);
        }
        "detach" => end_device_sessions(&read::<String>(with)?),
        _ => return Err(format!("no such call: terminal_{what}")),
    }
    Ok(Value::Null)
}

/// Closes what is open here; the terminals themselves live on.
pub(crate) fn let_go() {
    open().clear();
}

#[cfg(test)]
mod tests {
    use super::tab;

    #[test]
    fn tabs_of_one_name_can_be_told_apart() {
        assert_eq!(tab("Shell", true, Some("~/work"), Some("09:12")), "Shell");
        assert_eq!(
            tab("Shell", false, Some("~/work"), Some("09:12")),
            "Shell \u{b7} work"
        );
        assert_eq!(tab("Shell", false, Some("~"), None), "Shell \u{b7} ~");
        assert_eq!(
            tab("Shell", false, None, Some("09:12")),
            "Shell \u{b7} 09:12"
        );
        assert_eq!(tab("Shell", false, None, None), "Shell");
    }
}
