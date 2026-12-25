//! The update check as a window shows it: the rows in Settings, when the popup comes up and what is in it. What decides
//! is `update` and `present::updates`; nothing here downloads or runs anything.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::device_links::config::{self, AppSettings};
use crate::device_links::daemon::state::wake_ui;
use crate::present::updates as words;
use crate::present::updates::opening::{State, Step};
use crate::present::updates::popup::{guide, popup, Popup};
use crate::update::{
    detect_source, handle, Channel, Command, Decision, Env, Snapshot, Status, Version,
    OPEN_BUDGET_MS,
};

/// How long a check by hand may take before its row reads as failed: more than the fetch itself may.
const CHECK_BUDGET: Duration = Duration::from_secs(13);
/// In the menu by the clock, while there is one.
const AVAILABLE: &str = "Update available";

#[derive(Default)]
struct Opens {
    state: Option<State>,
    visible: bool,
}

static OPENS: Mutex<Opens> = Mutex::new(Opens {
    state: None,
    visible: false,
});
static CHECKING: AtomicBool = AtomicBool::new(false);

fn opens() -> MutexGuard<'static, Opens> {
    OPENS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The snapshot, when this build checks for updates at all.
fn now() -> Option<Snapshot> {
    handle()
        .map(|update| update.snapshot())
        .filter(|snapshot| !matches!(snapshot.status, Status::NotConfigured))
}

/// The window is there to be seen, or was closed. `show` puts the popup up; whether something else is in the way only
/// the window knows, and it then leaves it out.
pub(crate) fn seen(visible: bool, show: impl Fn(Value) + Send + 'static) {
    let mut opens = opens();
    let opened = visible && !opens.visible;
    opens.visible = visible;
    let Some(before) = now().filter(|_| opened) else {
        return;
    };
    let (open, step) = opens
        .state
        .get_or_insert_with(State::default)
        .open(&before, false);
    drop(opens);
    match step {
        Step::Nothing => {}
        Step::Show { required } => show_it(&before, &before.decision, required, false, &show),
        Step::Refresh => {
            send(Command::Check { manual: false });
            crate::api::spawn("desklink-update-open", move || {
                let budget = Duration::from_millis(OPEN_BUDGET_MS);
                let answered = wait(before.generation, budget);
                let Some(now) = now() else { return };
                // What failed changes nothing, and what comes late is kept for the next open.
                let answered =
                    answered.filter(|_| !matches!(now.last_check, Status::Failed { .. }));
                let failed = matches!(now.last_check, Status::Failed { .. });
                let answered = answered.or((!failed).then_some(OPEN_BUDGET_MS + 1));
                let opens = self::opens();
                let step = opens.state.as_ref().map(|state| {
                    state.settled(open, opens.visible, false, answered, &now.decision)
                });
                drop(opens);
                if let Some(Step::Show { required }) = step {
                    show_it(&now, &now.decision, required, false, &show);
                }
            })
            .unwrap_or_else(|error| debug_log!("[Update] {error}"));
        }
    }
}

fn send(command: Command) {
    if let Some(update) = handle() {
        update.send(command);
    }
}

/// Waits for the check after `before`; how long it took in ms, or nothing when it did not come in time.
fn wait(before: u64, budget: Duration) -> Option<u64> {
    let started = Instant::now();
    while started.elapsed() <= budget {
        if now()?.generation != before {
            return Some(started.elapsed().as_millis() as u64);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    None
}

/// `asked`: the person wants to see it, so it waits for a dialog that is open instead of being left out.
fn show_it(now: &Snapshot, what: &Decision, required: bool, asked: bool, show: &impl Fn(Value)) {
    let Some(component) = what.component() else {
        return;
    };
    let beta = now.channel == Channel::Beta;
    let source = detect_source(&Env::detect());
    let popup = popup(component, now.installed, beta, required, source);
    show(json!({ "update": shown(&popup, asked) }));
}

/// The popup with every word in it.
fn shown(popup: &Popup, asked: bool) -> Value {
    let guide = guide(popup);
    let (command, note) = guide.command.unzip();
    json!({
        "asked": asked,
        "required": popup.required,
        "version": popup.version.to_string(),
        "title": popup.title,
        "from": popup.from,
        "to": popup.to,
        "spoken": words::chips_spoken(&popup.from, &popup.to),
        "body": popup.body,
        "installed_with": popup.installed_with,
        "notes": popup.notes.iter().map(|note| json!({
            "icon": note.icon, "title": note.title, "detail": note.detail,
        })).collect::<Vec<_>>(),
        "how": words::HOW_TO_UPDATE,
        "later": words::REMIND_TOMORROW,
        "skip": words::SKIP_VERSION,
        "done": words::DONE,
        "run": command.map(|_| words::TO_UPDATE_RUN),
        "command": command,
        "command_note": note.flatten(),
        "copy": words::COPY_COMMAND,
        "copied": words::COMMAND_COPIED,
        "text": guide.text,
        "lag": guide.lag,
        "promise": words::NEVER_BY_ITSELF,
        "page": popup.release_url.as_deref().unwrap_or(words::RELEASES_PAGE),
        "page_button": if guide.open_page { words::OPEN_DOWNLOAD_PAGE } else { words::RELEASE_NOTES },
    })
}

/// The person closed the popup: "skip" this version, or be reminded ("later"). A needed update is neither.
pub(crate) fn chosen(what: &str, version: &str) -> Result<(), String> {
    let version = Version::parse(version).ok_or("There is no such version")?;
    match what {
        "skip" => send(Command::Skip(version)),
        "later" => send(Command::Snooze(version)),
        _ => return Err("DeskLink could not do that".into()),
    }
    Ok(())
}

/// The person asked to see what is on offer (the menu by the clock).
pub(crate) fn asked(show: &impl Fn(Value)) {
    let Some(now) = now() else { return };
    let required = matches!(now.manual_decision, Decision::Required(_));
    if required || matches!(now.manual_decision, Decision::Available(_)) {
        show_it(&now, &now.manual_decision, required, true, show);
    }
}

/// Checks because the person pressed Check, and shows what it found.
pub(crate) fn check(show: impl Fn(Value) + Send + 'static) -> Result<(), String> {
    let Some(before) = now() else { return Ok(()) };
    if CHECKING.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    send(Command::Check { manual: true });
    let started = crate::api::spawn("desklink-update-check", move || {
        let answered = wait(before.generation, CHECK_BUDGET).is_some();
        CHECKING.store(false, Ordering::SeqCst);
        wake_ui();
        let failed = now().is_none_or(|now| matches!(now.last_check, Status::Failed { .. }));
        if answered && !failed {
            asked(&show);
        }
    });
    if started.is_err() {
        CHECKING.store(false, Ordering::SeqCst);
    }
    started
}

/// A setting was changed: the update thread hears of it once the daemon has saved it, or after 2 s.
pub(crate) fn changed(saved: impl Fn(&AppSettings) -> bool + Send + 'static) {
    let _ = crate::api::spawn("desklink-update-setting", move || {
        let started = Instant::now();
        while !saved(&config::app_settings()) && started.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(50));
        }
        send(Command::Settings);
        wake_ui();
    });
}

/// The other channel than the one in use.
pub(crate) fn other_channel() -> &'static str {
    match now().map(|now| now.channel) {
        Some(Channel::Stable) => "beta",
        _ => "stable",
    }
}

/// For the state: what is on offer, and a mark that changes when the rows below do.
pub(crate) fn state() -> Value {
    let Some(now) = now() else { return Value::Null };
    let (offered, version, required) = crate::update::top_bar(&now);
    json!({
        "mark": format!("{}:{}:{:?}:{:?}", now.generation, CHECKING.load(Ordering::SeqCst), now.skipped, now.channel),
        "offer": offered.then(|| format!("{} \u{b7} DeskLink {version}", if required { words::REQUIRED_TITLE } else { AVAILABLE })),
    })
}

fn row(key: &str, kind: &str, title: &str, line: &str) -> Value {
    json!({ "key": key, "kind": kind, "title": title, "line": line })
}

fn button(key: &str, title: &str, line: &str, words: &str) -> Value {
    let mut row = row(key, "button", title, line);
    row["button"] = json!(words);
    row
}

/// The rows in Settings, in the order the Linux window has them.
pub(crate) fn rows(settings: &AppSettings) -> Vec<Value> {
    rows_of(now().as_ref(), settings, CHECKING.load(Ordering::SeqCst))
}

fn rows_of(now: Option<&Snapshot>, settings: &AppSettings, checking: bool) -> Vec<Value> {
    let versions = row(
        "versions",
        "open",
        words::ALL_VERSIONS,
        words::ALL_VERSIONS_SUB,
    );
    let Some(now) = now else {
        let title = format!("DeskLink {}", crate::config::VERSION);
        return vec![row("updates", "note", &title, words::NOT_SET_UP), versions];
    };
    let mut auto = row(
        "update_check",
        "switch",
        words::AUTO_ROW,
        if settings.update_check {
            words::AUTO_SUB
        } else {
            words::AUTO_OFF_SUB
        },
    );
    auto["on"] = json!(settings.update_check);
    let mut rows = vec![
        if checking {
            row("updates", "note", words::CHECK_ROW, words::CHECKING)
        } else {
            let line = words::result_text(now);
            button("updates", words::CHECK_ROW, &line, words::CHECK_BUTTON)
        },
        auto,
    ];
    rows.push(if now.installed.is_beta_line() {
        // Stable starts at 1.0: nothing to choose until then.
        row(
            "update_channel",
            "note",
            words::CHANNEL_ROW,
            words::STABLE_LATER,
        )
    } else {
        let (is, other) = match now.channel {
            Channel::Beta => (words::CHANNEL_BETA, words::CHANNEL_STABLE),
            Channel::Stable => (words::CHANNEL_STABLE, words::CHANNEL_BETA),
        };
        button(
            "update_channel",
            &format!("{}: {is}", words::CHANNEL_ROW),
            words::CHANNEL_SUB,
            &format!("Change to {other}"),
        )
    });
    if let Some(version) = now.skipped {
        rows.push(button(
            "update_skipped",
            &words::skipped_row(&version.to_string()),
            words::SKIPPED_SUB,
            words::UNDO,
        ));
    }
    rows.push(versions);
    rows.push(row(
        "update_note",
        "note",
        words::WHAT_A_CHECK_SENDS,
        words::SHARE_NOTE,
    ));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::update::{Component, Note, Source};

    fn snapshot() -> Snapshot {
        Snapshot {
            status: Status::Idle,
            last_check: Status::Idle,
            decision: Decision::UpToDate,
            manual_decision: Decision::UpToDate,
            installed: Version(0, 3, 0),
            channel: Channel::Beta,
            last_checked: 0,
            cache_age: None,
            skipped: None,
            generation: 0,
        }
    }

    fn keys(rows: &[Value]) -> Vec<&str> {
        rows.iter().filter_map(|row| row["key"].as_str()).collect()
    }

    #[test]
    fn the_rows_say_what_this_copy_can_do() {
        let settings = AppSettings::default();
        let none = rows_of(None, &settings, false);
        assert_eq!(keys(&none), ["updates", "versions"]);
        let mut now = snapshot();
        let rows = rows_of(Some(&now), &settings, false);
        assert_eq!(
            keys(&rows),
            [
                "updates",
                "update_check",
                "update_channel",
                "versions",
                "update_note"
            ]
        );
        assert_eq!(rows[0]["button"], words::CHECK_BUTTON);
        assert_eq!(rows[2]["kind"], "note", "nothing to choose before 1.0");
        // While it checks there is nothing to press.
        assert_eq!(rows_of(Some(&now), &settings, true)[0]["kind"], "note");
        now.skipped = Some(Version(0, 4, 0));
        now.installed = Version(1, 0, 0);
        let rows = rows_of(Some(&now), &settings, false);
        assert_eq!(rows[2]["button"], "Change to Stable");
        assert_eq!(rows[3]["title"], "Skipped 0.4.0");
    }

    #[test]
    fn the_popup_has_all_its_words() {
        let component = Component {
            version: Version(0, 4, 0),
            released: None,
            min_supported: Version(0, 3, 0),
            required_reason: None,
            rollout: 100,
            notes: Vec::<Note>::new(),
            notes_url: None,
            release_url: None,
            tarball: None,
        };
        let popup = popup(&component, Version(0, 3, 0), true, false, Source::Setup);
        let shown = shown(&popup, false);
        assert_eq!(shown["version"], "0.4.0");
        assert!(shown["command"].as_str().unwrap().contains("install.ps1"));
        assert_eq!(shown["page"], words::RELEASES_PAGE);
        assert_eq!(shown["page_button"], words::OPEN_DOWNLOAD_PAGE);
    }

    #[test]
    fn only_a_real_version_is_put_off() {
        assert!(chosen("later", "newest").is_err());
        assert!(chosen("install", "0.4.0").is_err());
        assert!(chosen("skip", "0.4.0").is_ok());
    }
}
