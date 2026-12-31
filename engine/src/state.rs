//! What the engine says there is, for a window to draw: `{"state": …}`.

use serde_json::{json, Value};

use crate::device_links::daemon::{self, DaemonHandle};
use crate::device_links::device::DeviceView;
use crate::device_links::packet::*;
use crate::device_links::{asks, config, pairing_qr, vault, webrtc};
use crate::present::needs::{self, Facts, Feature, Fix, Need, PhoneFacts};
use crate::present::{self, tray, Presentation, Status};
use crate::{bucket, clips, files, notices, people};

/// The actions a window offers for a device, and the packet each sends.
const ACTIONS: [(&str, &str); 6] = [
    ("files", PACKET_TYPE_SHARE_REQUEST),
    ("clipboard", PACKET_TYPE_CLIPBOARD),
    ("photo", PACKET_TYPE_MOUSEPAD_REQUEST),
    ("ring", PACKET_TYPE_FINDMYPHONE_REQUEST),
    ("lock", PACKET_TYPE_LOCK_REQUEST),
    ("screen", PACKET_TYPE_MOUSEPAD_REQUEST),
];

/// Everything a window shows.
pub(crate) fn state(daemon: &DaemonHandle) -> Value {
    let mut settings = json!(config::app_settings());
    // The window needs to know there is a password, never its hash.
    if let Some(password) = settings.get_mut("session_password") {
        *password = json!(!password.is_null());
    }
    let devices = daemon.devices();
    let transfers = files::transfers(daemon);
    let waiting: Vec<Value> = asks::incoming()
        .iter()
        .filter_map(|ask| {
            let from = devices.iter().find(|device| device.id == ask.device)?;
            Some(json!({ "device": ask.device, "key": ask.key, "words": asks::prompt(&from.name, ask.key)? }))
        })
        .collect();
    json!({
        "phones": match daemon.paired_phones() {
            daemon::handle::PairedPhones::Pending => "loading",
            daemon::handle::PairedPhones::Known => "known",
            daemon::handle::PairedPhones::Unknown => "unknown",
        },
        "devices": devices.iter().map(|device| {
            let waiting = transfers.iter().filter(|row| row["device_id"] == device.id).count();
            let mut shown = shown(device, waiting);
            shown["photos_mark"] = json!(crate::gallery::mark(&device.id));
            shown
        }).collect::<Vec<_>>(),
        "transfers": transfers,
        "failures": files::failures(),
        "files_mark": files::mark(),
        "notes_mark": crate::device_links::notes::generation(),
        "clips_mark": clips::mark(),
        "call": people::call(&devices),
        "unsaved": unsaved(),
        "pairing_code": pairing_qr::current_uri(),
        "asks": waiting,
        "tray": { "mark": tray::Mark::of(&devices), "words": tray::tooltip(&devices) },
        "settings": settings,
        "needs": here(),
        "update": crate::updates::state(),
    })
}

/// What this computer itself still needs.
fn here() -> Vec<Value> {
    let needs = needs::missing(&Facts::now(None));
    #[cfg(windows)]
    let first = [
        crate::os::firewall::need(),
        crate::os::control::need(),
        crate::os::notices_off::need(),
    ];
    #[cfg(target_os = "macos")]
    let first = crate::os::permissions::needs();
    #[cfg(target_os = "linux")]
    let first = [None];
    (first.into_iter().flatten())
        .chain(needs.iter().map(need))
        .collect()
}

/// The sealed files that cannot be read just now, so nothing typed is saved.
fn unsaved() -> Vec<Value> {
    use crate::present::unsaved;
    [("notes", "notes and snippets"), ("contacts", "contacts")]
        .into_iter()
        .filter(|(folder, _)| !vault::blocked_under(folder).is_empty())
        .map(|(folder, what)| {
            let (title, words, yes) = unsaved::FRESH;
            json!({
                "key": folder,
                "title": unsaved::title(what),
                "words": unsaved::DETAIL,
                "fresh": { "title": title, "words": words, "yes": yes },
            })
        })
        .collect()
}

/// A device, with the words and tone for it under `shown`: a window lays them out and never makes its own.
fn shown(device: &DeviceView, waiting: usize) -> Value {
    let words = Presentation::of(device);
    let title = present::title_words(&device.name);
    let (title, accent) = title.split_once('|').unwrap_or((&title, ""));
    let mut value = json!(device);
    // Why each of Home's actions cannot run now; absent when it can.
    let facts = PhoneFacts::from_device(device);
    let blocked: serde_json::Map<String, Value> = ACTIONS
        .iter()
        .filter_map(|(name, packet)| {
            Some((
                name.to_string(),
                need(&needs::blocker(Feature::Send(packet), &facts)?),
            ))
        })
        .chain(
            needs::blocker(Feature::HandOff, &facts)
                .map(|why| ("hand-off".to_string(), need(&why))),
        )
        .collect();
    value["blocked"] = json!(blocked);
    if let Some(art) = (device.media_status.as_ref()).and_then(|media| media.album_art.as_ref()) {
        value["media_status"]["cover"] = json!(art.file);
    }
    value["needs"] = json!(device_needs(device).iter().map(need).collect::<Vec<_>>());
    if device.trusted {
        value["bucket"] = bucket::shown(device);
        value["notifications"] = json!(notices::list(device));
        value["notices"] = notices::page(device);
        value["contacts_mark"] = people::mark(device);
    }
    value["shown"] = json!({
        "title": title,
        "title_accent": accent,
        "tone": match words.status {
            Status::Ok => "good",
            Status::Idle => "idle",
            Status::Err => "bad",
            Status::Warn => "warn",
            Status::Live => "live",
        },
        "word": words.word,
        "detail": words.detail,
        "short": words.short,
        "subtitle": present::subtitle(device, waiting),
        "away": present::phone_away(device),
        "skew": present::updates::skew_line(device),
        "battery": device.battery_status.as_ref().filter(|battery| battery.current_charge >= 0).map(|battery| {
            present::battery_line(
                battery.current_charge,
                battery.is_charging && device.feature_transport_ready,
                battery.charge_time_remaining.map(|ms| ms.saturating_add(59_999) / 60_000),
            )
        }),
        "kind": present::device_type_label(&device.device_type),
        "session": present::session_line(device),
        "code": device.verification_key.as_deref().map(present::spaced_code),
        "error": device.last_error.as_deref().map(|error| present::hero_error_words(error).0),
    });
    value
}

pub(crate) fn need(need: &Need) -> Value {
    json!({
        "id": key(need),
        "title": need.title,
        "detail": need.detail,
        "on_phone": need.on_phone,
        "button": need.fix.label(),
    })
}

/// What `device` still needs, without this computer's own needs (those are the state's).
fn device_needs(device: &DeviceView) -> Vec<Need> {
    let here = needs::missing(&Facts::now(None));
    let mut all = needs::missing(&Facts::now(Some(device)));
    all.retain(|need| !here.contains(need));
    all
}

/// Does the fix of the need called `id`, looked up again: what it was about may be over. A computer's own has no device.
pub(crate) fn act(daemon: &DaemonHandle, device: Option<&str>, id: &str) -> Result<Value, String> {
    let views = daemon.devices();
    let device = device.and_then(|id| views.iter().find(|view| view.id == id));
    let mut all = needs::missing(&Facts::now(device));
    if let Some(device) = device {
        let facts = PhoneFacts::from_device(device);
        all.extend(crate::settings::steps(&facts));
        all.extend(needs::ask_needs(&facts));
        all.extend(needs::blocker(Feature::HandOff, &facts));
        all.extend(
            ACTIONS
                .iter()
                .filter_map(|(_, packet)| needs::blocker(Feature::Send(packet), &facts)),
        );
    }
    let Some(need) = all.into_iter().find(|need| key(need) == id) else {
        return Ok(json!({ "say": OVER }));
    };
    fix(daemon, device.map(|device| device.id.as_str()), &need.fix)
}

/// What a fix that is no longer needed says.
pub(crate) const OVER: &str = "That works again";

/// The name a window gives back for `need`: a device asks for several things under one.
fn key(need: &Need) -> String {
    match &need.fix {
        Fix::AllowAsk(_, key) => format!("{}:{key}", need.id),
        _ => need.id.to_string(),
    }
}

/// Does `fix`, those too that are a click in the window itself.
pub(crate) fn fix(daemon: &DaemonHandle, device: Option<&str>, fix: &Fix) -> Result<Value, String> {
    match fix {
        // The click on this button is the grant here: no system dialog follows, until DeskLink ends.
        Fix::ApproveControl(id) => {
            config::set_remote_desktop_token(id, Some(webrtc::desktop_session::DESK_APPROVAL));
            Ok(Value::Null)
        }
        Fix::AllowAsk(id, key) => crate::messages::answer_ask(daemon, id, key, true),
        fix => {
            let left = needs::act(daemon, fix);
            Ok(match device {
                Some(device) => crate::messages::about(device, left),
                None => json!(left),
            })
        }
    }
}
