//! The settings as a window lists them: `present::settings` in its order, with what each row is now and what pressing it
//! does. The rows that are only this system's are here; the look (`look`) and the dialogs are the window's to draw.

use serde::Deserialize;
use serde_json::{json, Value};

use crate::device_links::config::{self, AppSettings};
use crate::device_links::daemon::{DaemonCommand, DaemonHandle};
use crate::device_links::device::DeviceView;
use crate::device_links::glide::{self, Availability, Edge};
use crate::device_links::webrtc::desktop_session::DESK_APPROVAL;
use crate::device_links::{asks, connection_log, desk_notifications, folders, transfer_log};
use crate::present::messages::{questions::Question, Arg, Deed};
use crate::present::needs::{self, PhoneFacts};
use crate::present::settings::{self, GROUPS, PARTS, ROWS};
use crate::present::{about, history, updates, when, your_devices};
use crate::state::need;

/// The pages the system has for what only it can change.
const ABOUT_PAGE: &str = if cfg!(target_os = "macos") {
    "x-apple.systempreferences:com.apple.SystemProfiler.AboutExtension"
} else {
    "ms-settings:about"
};
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) const TASKBAR_PAGE: &str = "ms-settings:taskbar";

/// `kind` is how it is drawn: "switch", "open" (leads somewhere), "button", "note", "step" (a need), "device", "edge",
/// "look".
fn row(key: &str, kind: &str, title: &str, line: &str) -> Value {
    json!({ "key": key, "kind": kind, "title": title, "line": line })
}

fn button(mut row: Value, words: &str) -> Value {
    row["kind"] = json!("button");
    row["button"] = json!(words);
    row
}

struct Now<'a> {
    settings: AppSettings,
    device: Option<&'a DeviceView>,
    all: &'a [DeviceView],
}

impl Now<'_> {
    fn id(&self) -> &str {
        self.device.map_or("", |device| &device.id)
    }

    fn name(&self) -> &str {
        self.device.map_or("", |device| &device.name)
    }

    fn said(&self, key: &str, kind: &str) -> Value {
        let said = settings::said(key, self.name());
        row(key, kind, &said.title, &said.line)
    }

    fn has_full_control(&self) -> bool {
        (crate::platform::Platform::current().full_control)
            .is_some_and(|helper| helper.allowed(self.id()))
    }

    /// Only Windows keeps some of its screens from ordinary programs (docs/FULL-CONTROL.md).
    fn full_control(&self) -> Value {
        let on = self.has_full_control();
        let name = self.name();
        #[cfg(windows)]
        let (old, remote) = (crate::os::control::outdated(), crate::os::control::remote());
        #[cfg(not(windows))]
        let (old, remote) = (false, false);
        let line = if on && old {
            "Its helper is from an earlier DeskLink. Turn this off and on again to renew it."
                .to_string()
        } else if on && remote {
            format!(
                "Works only when you are signed in at this computer itself. Through Remote Desktop, {name} gets the \
                 ordinary control."
            )
        } else if on {
            let lid = if self.settings.stay_awake {
                "It keeps working with the lid closed."
            } else {
                "For it to keep working with the lid closed, also turn on \u{201c}Keep this computer awake\u{201d} under This device."
            };
            format!(
                "{name} can also use administrator windows, permission prompts and the lock screen, without asking here. {lid}"
            )
        } else {
            format!(
                "Lets {name} also use administrator windows, permission prompts and the lock screen, without asking \
                 here. An administrator approves it once."
            )
        };
        let mut row = row("full_control", "switch", "Full control", &line);
        row["on"] = json!(on);
        // Shown while the question is open, so the row changes, and is drawn again, whatever the answer is.
        #[cfg(windows)]
        if crate::os::control::asking(self.id()) {
            row["line"] = json!("Waiting for a yes on this computer\u{2026}");
            (row["on"], row["blocked"]) = (json!(true), json!(true));
        }
        row
    }

    /// The rows drawn for one entry of `PARTS`.
    fn rows(&self, key: &str) -> Vec<Value> {
        // Without a device only what is this computer's own.
        const ITS_OWN: [&str; 7] = [
            "bucket",
            "glide",
            "remote_control",
            "keep_approval",
            "unpair",
            "talk_here",
            "devices",
        ];
        if self.device.is_none() && (ITS_OWN.contains(&key) || key.starts_with("step:")) {
            return Vec::new();
        }
        if let Some(step) = key.strip_prefix("step:") {
            return self.step(step).into_iter().collect();
        }
        match key {
            "name" => vec![button(self.said(key, ""), "Rename…")],
            "about" => vec![
                row(
                    "guide",
                    "open",
                    crate::present::guide::TITLE,
                    crate::present::guide::SUBTITLE.trim_end_matches('.'),
                ),
                self.said(key, "open"),
            ],
            "system_check" if cfg!(target_os = "macos") => vec![
                row(
                    "permissions",
                    "open",
                    "Permissions",
                    "What macOS lets DeskLink do on this Mac",
                ),
                self.said(key, "open"),
            ],
            "pair" | "downloads" | "history" | "system_check" | "logs" => {
                vec![self.said(key, "open")]
            }
            "style" => vec![row(key, "look", "Style", "")],
            "accent" => vec![row(key, "look", "Accent colour", "")],
            "serif" | "compact" => {
                let (title, line) = match key {
                    "serif" => ("Serif titles", "Big names and headings"),
                    _ => ("Compact density", "Tighter rows for small windows"),
                };
                let mut row = row(key, "switch", title, line);
                row["on"] = json!(crate::look::is_on(key));
                vec![row]
            }
            "tray" if cfg!(target_os = "macos") => vec![row(
                key,
                "note",
                "Icon in the menu bar",
                "Hold Command and drag it to move it. With many icons there, macOS can hide it behind the notch.",
            )],
            "tray" => vec![button(
                row(
                    key,
                    "",
                    "Icon by the clock",
                    "Windows keeps new icons under the arrow there. Drag DeskLink's out to see it always.",
                ),
                "Taskbar settings",
            )],
            // GNOME's alone.
            "top_bar_pill" => Vec::new(),
            "devices" => self.devices(),
            "forward" => self.forward(),
            "talk_here" => self.talk_here().into_iter().collect(),
            "bucket" => {
                let mut row = self.said(key, "switch");
                row["on"] = json!(folders::bucket_on(self.id()));
                vec![row]
            }
            "glide" => self.glide(),
            "remote_control" => {
                let mut row = self.said(key, "button");
                let approved = config::remote_desktop_token(self.id()).is_some();
                row["line"] = json!(settings::control_line(self.id()));
                row["button"] = json!(if approved { "Forget" } else { "Approve" });
                if self.has_full_control() {
                    row["line"] = json!("Full control is on: nothing is asked here");
                    row["button"] = Value::Null;
                }
                vec![row]
            }
            "keep_approval" => {
                let mut row = self.said(key, "switch");
                row["on"] = json!(config::keeps_screen_approval(self.id()));
                let mut rows = vec![row];
                // Computers do not know how to seal their keys for the helper.
                if !cfg!(target_os = "macos") && self.device.is_some_and(|device| matches!(device.device_type.as_str(), "phone" | "tablet")) {
                    rows.push(self.full_control());
                }
                rows
            }
            "password" => {
                let set = self.settings.session_password.is_some();
                let mut row = self.said(key, "switch");
                row["on"] = json!(set);
                row["line"] = json!(settings::password_line(set));
                row["button"] = json!(set.then_some("Change…"));
                vec![row]
            }
            "unpair" => {
                let mut row = self.said(key, "open");
                row["bad"] = json!(true);
                vec![row]
            }
            "updates" => crate::updates::rows(&self.settings),
            // Compiled out, as on Linux.
            "relay" => Vec::new(),
            key => settings::switch(key, &self.settings, self.device)
                .filter(|_| self.device.is_some() || is_the_computers(key))
                .map(|switch| {
                    json!({
                        "key": key,
                        "kind": "switch",
                        "title": switch.title,
                        "line": switch.line,
                        "on": switch.on,
                        "blocked": switch.blocked,
                    })
                })
                .into_iter()
                .collect(),
        }
    }

    fn step(&self, key: &str) -> Option<Value> {
        let facts = PhoneFacts::from_device(self.device?);
        needs::phone_step(&facts, key).map(|step| step_row(&step))
    }

    fn devices(&self) -> Vec<Value> {
        let mut rows: Vec<Value> = your_devices::lines(self.all)
            .iter()
            .map(|line| {
                let mut row = row(
                    &format!("device:{}", line.id),
                    "device",
                    &line.name,
                    &line.words(),
                );
                row["device_type"] = json!(self
                    .all
                    .iter()
                    .find(|one| one.id == line.id)
                    .map(|one| &one.device_type));
                row["chip"] = json!(line.round_trip);
                row["button"] = json!("Remove…");
                row
            })
            .collect();
        for offer in your_devices::offers(self.all, &your_devices::takes, &[]) {
            let key = format!("offer:{}:{}", offer.a.0, offer.b.0);
            rows.push(button(
                row(&key, "", &offer.title(), your_devices::OFFER_LINE),
                "Connect",
            ));
        }
        rows
    }

    /// The switch, and while it is on the apps that have shown something, each with its own.
    fn forward(&self) -> Vec<Value> {
        let Some(all) = settings::switch("forward", &self.settings, None) else {
            return Vec::new();
        };
        let shown = all.on && !all.blocked;
        let mut rows = vec![json!({
            "key": "forward", "kind": "switch", "title": all.title, "line": all.line, "on": all.on, "blocked": all.blocked,
        })];
        if !shown {
            return rows;
        }
        let mut apps = desk_notifications::seen_apps();
        for key in &self.settings.forward_apps {
            apps.entry(key.clone()).or_insert_with(|| key.clone());
        }
        if apps.is_empty() {
            rows.push(row(
                "no_apps",
                "note",
                "No notifications yet",
                "Apps appear here once they show a notification",
            ));
        }
        rows.extend(apps.into_iter().map(|(key, name)| {
            let mut row = row(&format!("app:{key}"), "switch", &name, "");
            row["on"] = json!(self.settings.forward_apps.contains(&key));
            row["under"] = json!(true);
            row
        }));
        rows
    }

    fn talk_here(&self) -> Option<Value> {
        let device = self.device?;
        if device.lacks("telephony.host") {
            return None;
        }
        let mut row = self.said("talk_here", "switch");
        row["line"] = json!(crate::os::NO_CALLS);
        row["blocked"] = json!(true);
        row["on"] = json!(false);
        Some(row)
    }

    fn glide(&self) -> Vec<Value> {
        let Some(device) = self.device else {
            return Vec::new();
        };
        let status = glide::status();
        let title = format!("Glide onto {}", device.name);
        let blocked = match status.availability {
            _ if device.lacks("glide.receive") => format!("Not available on {}", device.name),
            Availability::Unavailable(reason) => reason.to_string(),
            Availability::PortalStale | Availability::Checking => "Looking…".to_string(),
            Availability::Available => String::new(),
        };
        let mut switch = row("glide", "switch", &title, &blocked);
        switch["on"] = json!(false);
        switch["blocked"] = json!(!blocked.is_empty());
        if !blocked.is_empty() {
            return vec![switch];
        }
        let edge = (self.settings.glide.as_ref())
            .filter(|glide| glide.device == device.id)
            .map(|glide| glide.edge);
        switch["on"] = json!(edge.is_some());
        switch["line"] = json!(crate::present::glide::line(device, &self.settings, &status));
        let mut rows = vec![switch];
        let Some(edge) = edge else {
            return rows;
        };
        let mut place = row("edge", "edge", &format!("Where {} sits", device.name), "");
        place["device_type"] = json!(device.device_type);
        place["edges"] = json!(Edge::ALL.map(|one| json!({
            "id": one,
            "words": format!("{} is {} this screen", device.name, one.words()),
            "on": one == edge,
        })));
        rows.push(place);
        let facts = PhoneFacts::from_device(device);
        if glide::phone_needs_service(&device.id) {
            rows.push(step_row(&needs::glide_service_off(&facts)));
        } else if !glide::phone_locked(&device.id) {
            rows.extend(self.step("glide"));
        }
        if let Some(problem) = status.problem {
            let title = if status.can_ask_again {
                "Glide is paused"
            } else {
                "Glide is not working"
            };
            let row = row("glide_again", "note", title, &problem);
            rows.push(if status.can_ask_again {
                button(row, "Turn on again")
            } else {
                row
            });
        }
        rows
    }
}

fn step_row(step: &needs::Need) -> Value {
    let mut row = row(
        &format!("step:{}", step.id),
        "step",
        &step.title,
        &step.detail,
    );
    row["step"] = need(step);
    row
}

/// A switch that is about no device.
fn is_the_computers(key: &str) -> bool {
    settings::switch(key, &AppSettings::default(), None)
        .is_some_and(|switch| (ROWS.iter()).any(|row| !row.phone && row.title == switch.title))
}

/// The six sections with their parts and rows; `query` leaves only the rows it finds, by the words on them and the
/// everyday ones people type for them.
pub(crate) fn list(daemon: &DaemonHandle, device: Option<&str>, query: &str) -> Value {
    let all = daemon.devices();
    let settings = config::app_settings();
    let device = device.and_then(|id| all.iter().find(|view| view.trusted && view.id == id));
    let now = Now {
        settings,
        device,
        all: &all,
    };
    now.sections(query.trim())
}

impl Now<'_> {
    fn sections(&self, query: &str) -> Value {
        let meant = settings::meant(query);
        let found = |row: &Value, around: &str| {
            let text = |name: &str| row[name].as_str().unwrap_or_default();
            let title = text("title");
            query.is_empty()
                || meant.is_some_and(|meant| title.starts_with(meant))
                || settings::holds(
                    &format!(
                        "{title} {} {around} {}",
                        text("line"),
                        settings::keywords_of(title)
                    ),
                    query,
                )
        };
        let sections: Vec<Value> = PARTS
        .iter()
        .enumerate()
        .map(|(at, parts)| {
            let parts: Vec<Value> = parts
                .iter()
                .filter_map(|part| {
                    let around = format!("{} {}", GROUPS[at], part.title);
                    let rows: Vec<Value> = (part.rows.iter())
                        .flat_map(|key| self.rows(key))
                        .filter(|row| found(row, &around))
                        .collect();
                    (!rows.is_empty()).then(|| {
                        json!({
                            "title": part.title,
                            "line": part.line.replace("{phone}", self.name()),
                            "rows": rows,
                        })
                    })
                })
                .collect();
            json!({
                "title": GROUPS[at],
                "line": self.device.map(|device| settings::section_status(at, &self.settings, device, &glide::status())),
                "parts": parts,
            })
        })
        .collect();
        json!(sections)
    }
}

/// Turns the switch `key` on or off. What is left for the window is words, if any.
pub(crate) fn set(
    daemon: &DaemonHandle,
    device: &str,
    key: &str,
    on: bool,
) -> Result<Value, String> {
    let id = || device.to_string();
    match key {
        "bucket" => {
            let sent = if on {
                folders::turn_on_bucket(device)
            } else {
                folders::remove(device, folders::BUCKET_ID)
            };
            if !sent {
                return Err("The Bucket is busy. Try again".into());
            }
        }
        "glide" => {
            let edge = config::app_settings()
                .glide
                .filter(|glide| glide.device == device)
                .map_or(Edge::Right, |glide| glide.edge);
            daemon.send(DaemonCommand::SetGlide(id(), on.then_some(edge)));
        }
        "keep_approval" => {
            let held = config::remote_desktop_token(device).filter(|_| on);
            config::set_keeps_screen_approval(device, on);
            if config::keeps_screen_approval(device) != on {
                return Err("Could not save this. Check that the disk is not full".into());
            }
            config::set_remote_desktop_token(device, held.as_deref());
        }
        "update_check" => {
            daemon.send(DaemonCommand::SetUpdateCheck(on));
            crate::updates::changed(move |settings| settings.update_check == on);
        }
        // On is asked for with the password itself ([`password`]).
        "password" if !on => daemon.send(DaemonCommand::SetSessionPassword(None)),
        key => match key.strip_prefix("app:") {
            Some(app) => daemon.send(DaemonCommand::SetForwardApp(app.into(), on)),
            None => {
                daemon.send(settings::command(key, device, on).ok_or("There is no such setting")?)
            }
        },
    }
    Ok(Value::Null)
}

/// Where the device sits, for Glide.
pub(crate) fn place(daemon: &DaemonHandle, device: String, edge: Edge) {
    daemon.send(DaemonCommand::SetGlide(device, Some(edge)));
}

/// What pressing the row `key`, or its button, does here and leaves for the window.
pub(crate) fn press(daemon: &DaemonHandle, device: &str, key: &str) -> Result<Value, String> {
    let folder = |path: Option<std::path::PathBuf>| {
        let path = path.ok_or("This computer did not say where that folder is")?;
        std::fs::create_dir_all(&path).map_err(|error| error.to_string())?;
        Ok(json!({ "open": path }))
    };
    match key {
        "name" => Ok(json!({ "open": ABOUT_PAGE })),
        "tray" => Ok(json!({ "open": TASKBAR_PAGE })),
        "update_channel" => {
            let channel = crate::updates::other_channel();
            daemon.send(DaemonCommand::SetUpdateChannel(channel.into()));
            crate::updates::changed(move |settings| settings.update_channel == channel);
            Ok(Value::Null)
        }
        "update_skipped" => {
            if let Some(update) = crate::update::handle() {
                update.send(crate::update::Command::Unskip);
                crate::updates::changed(|_| true);
            }
            Ok(Value::Null)
        }
        "versions" => Ok(json!({ "open": updates::RELEASES_PAGE })),
        "downloads" => folder(transfer_log::downloads_dir()),
        "logs" => folder(crate::crash::crash_dir()),
        "glide_again" => {
            glide::ask_again();
            Ok(Value::Null)
        }
        "remote_control" => {
            let approve = config::remote_desktop_token(device).is_none();
            config::set_remote_desktop_token(device, approve.then_some(DESK_APPROVAL));
            Ok(json!({ "say": if approve { "Approved" } else { "It will ask here again" } }))
        }
        "unpair" => ask_to_end(daemon, device, false),
        key => match key.split(':').collect::<Vec<_>>()[..] {
            ["device", id] => Ok(json!({ "device": id, "page": "home" })),
            ["remove", id] => ask_to_end(daemon, id, true),
            ["offer", a, b] => {
                daemon.send(DaemonCommand::Introduce(a.into(), b.into()));
                Ok(json!({ "say": "Offered. Each device asks its owner now" }))
            }
            _ => Err("DeskLink could not do that".into()),
        },
    }
}

/// The question before a pairing ends: of the device the page is about, or of one in the list of all.
fn ask_to_end(daemon: &DaemonHandle, id: &str, listed: bool) -> Result<Value, String> {
    let all = daemon.devices();
    let device = all
        .iter()
        .find(|view| view.id == id)
        .ok_or("That device is not paired any more")?;
    let (title, words, yes) = if listed {
        settings::remove_question(device)
    } else {
        let (title, words, yes) = settings::unpair_question(&device.name);
        (title, words.to_string(), yes)
    };
    let question = Question {
        id: "unpair".into(),
        title,
        words,
        yes: yes.trim_start_matches('_'),
        no: "Cancel",
        deed: Deed {
            action: "unpair",
            args: vec![Arg::Text(id.into())],
        },
        refusal: None,
    };
    Ok(json!({ "ask": question }))
}

/// The words over the two fields, and what is wrong with what is in them.
pub(crate) fn password_words(first: &str, again: &str) -> Value {
    let problem = settings::password_problem(first, again);
    json!({
        "title": settings::PASSWORD.0,
        "words": settings::PASSWORD.1,
        "problem": problem,
        "ready": problem.is_none() && !first.is_empty() && first == again,
    })
}

pub(crate) fn password(daemon: &DaemonHandle, first: String, again: &str) -> Result<(), String> {
    if password_words(&first, again)["ready"] != true {
        return Err("The passwords don’t match".into());
    }
    daemon.send(DaemonCommand::SetSessionPassword(Some(first)));
    Ok(())
}

#[derive(Deserialize)]
pub(crate) struct Past {
    device: Option<String>,
    limit: usize,
}

/// The connection history, newest first, by day. Reads a file: not for the window's thread.
pub(crate) fn past(asked: &Past) -> Value {
    let entries: Vec<_> = connection_log::recent()
        .into_iter()
        .filter(|entry| {
            asked
                .device
                .as_ref()
                .is_none_or(|id| *id == entry.device_id)
        })
        .collect();
    let mut days: Vec<(String, Vec<Value>)> = Vec::new();
    let now = gtk::glib::DateTime::now_local().ok();
    let limit = asked.limit.max(history::PAGE);
    for entry in entries.iter().take(limit) {
        let at = gtk::glib::DateTime::from_unix_local(entry.ts as i64).ok();
        let (Some(now), Some(at)) = (&now, at) else {
            continue;
        };
        let day = when::day_label(now, &at);
        if days.last().is_none_or(|(last, _)| *last != day) {
            days.push((day, Vec::new()));
        }
        let full = at
            .format(&format!("%e %B %Y, {}", crate::desktop_env::clock_format()))
            .map(|text| text.trim().to_string());
        if let Some((_, rows)) = days.last_mut() {
            rows.push(json!({
                "event": entry.event,
                "title": entry.event.label(),
                "line": history::line(entry),
                "time": when::time_label(now, &at),
                "full": full.unwrap_or_default(),
                "bad": history::failed(entry.event),
            }));
        }
    }
    json!({
        "days": days.into_iter().map(|(title, rows)| json!({ "title": title, "rows": rows })).collect::<Vec<_>>(),
        "older": entries.len().saturating_sub(limit),
        "empty": { "title": history::EMPTY.0, "words": history::EMPTY.1 },
    })
}

/// What works on this computer. The first look can take a second: not for the window's thread.
pub(crate) fn check() -> Value {
    let rows = crate::os::checks::look();
    json!({
        "rows": rows.iter().map(|row| json!({
            "title": row.title,
            "line": row.detail,
            "tech": row.tech,
            "tone": match row.level {
                crate::platform::Level::Ok => "good",
                crate::platform::Level::Limited => "warn",
                crate::platform::Level::Missing => "bad",
            },
        })).collect::<Vec<_>>(),
        "report": crate::platform::as_text(&rows, None),
    })
}

/// The About window's words; `details` is what a report of a problem needs, with no name, address or key in it.
pub(crate) fn about(daemon: &DaemonHandle) -> Value {
    let paired = daemon
        .devices()
        .iter()
        .filter(|device| device.trusted)
        .count();
    let (major, minor, micro, _) = gst::version();
    json!({
        "version": crate::config::VERSION,
        "by": about::DEVELOPER,
        "profile": about::PROFILE,
        "copyright": about::COPYRIGHT,
        "website": about::WEBSITE,
        "repo": about::REPO,
        "contribute": about::CONTRIBUTE,
        "issues": about::ISSUES,
        "privacy": about::PRIVACY,
        "news": { "lead": about::NEWS.0, "lines": about::NEWS.1 },
        "notices": about::NOTICES.iter().map(|(name, whose, licence)| json!({ "name": name, "whose": whose, "licence": licence })).collect::<Vec<_>>(),
        "details": format!(
            "DeskLink {}\n{}\nGStreamer {major}.{minor}.{micro}\nPaired devices: {paired}\n",
            crate::config::VERSION,
            crate::os::system_words(),
        ),
    })
}

/// Every thing a device can be asked to turn on, for the button of a step.
pub(crate) fn steps(facts: &PhoneFacts) -> Vec<needs::Need> {
    (asks::TO_PHONE.iter())
        .filter_map(|(key, _)| needs::phone_step(facts, key))
        .chain([needs::glide_service_off(facts)])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_links::device_info::DeviceInfo;

    fn keys(sections: &Value) -> Vec<String> {
        let each = |value: &Value, name: &str| value[name].as_array().cloned().unwrap_or_default();
        let sections = sections.as_array().cloned().unwrap_or_default();
        (sections.iter().flat_map(|section| each(section, "parts")))
            .flat_map(|part| each(&part, "rows"))
            .map(|row| row["key"].as_str().unwrap_or_default().to_string())
            .collect()
    }

    #[test]
    fn a_device_brings_its_own_rows_and_a_search_finds_by_everyday_words() {
        let info = DeviceInfo::local("p".into(), "Pixel".into());
        let device = DeviceView::from_info(&info, String::new(), true);
        let all = [device];
        let of = |device| Now {
            settings: AppSettings::default(),
            device,
            all: &all,
        };
        let alone = keys(&of(None).sections(""));
        for key in ["awake", "login", "style", "password", "updates", "about"] {
            assert!(alone.iter().any(|one| one == key), "{key}");
        }
        for key in ["unpair", "bucket", "awake_from", "show_notifications"] {
            assert!(!alone.iter().any(|one| one == key), "{key}");
        }
        let whole = of(Some(&all[0]));
        let with = keys(&whole.sections(""));
        assert!(with.len() > alone.len() + 10);
        assert!(["unpair", "device:p", "show_notifications"]
            .iter()
            .all(|key| with.iter().any(|one| one == key)));
        // One of each: a window keeps its rows by their keys.
        assert_eq!(
            with.iter().collect::<std::collections::HashSet<_>>().len(),
            with.len()
        );
        for (typed, key) in [
            ("dark mode", "style"),
            ("trackpad", "glide"),
            ("forget", "unpair"),
            ("pictures", "gallery"),
        ] {
            assert!(
                keys(&whole.sections(typed)).iter().any(|one| one == key),
                "{typed}"
            );
        }
        assert!(keys(&whole.sections("no such thing")).is_empty());
    }
}
