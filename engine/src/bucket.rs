//! The Bucket of a device, the one folder that is the same on both. Here a window shows how it is and what it needs; the
//! folder itself is opened, sorted and tidied in the system's own file manager.

use std::path::PathBuf;

use serde::Deserialize;
use serde_json::{json, Value};

use crate::device_links::device::DeviceView;
use crate::device_links::folders::{self, ItemState, PairView, Phase, Resolve, BUCKET_ID};
use crate::device_links::webrtc::transfer_board;
use crate::present::bucket::{counts, one_liner, problem, sync_status, Fix, ASKED, WAITING};
use crate::present::files::size_words;

fn of(device: &str) -> Option<PairView> {
    folders::pairs()
        .into_iter()
        .find(|view| view.pair.device == device && view.pair.bucket && view.pair.id == BUCKET_ID)
}

/// How `device`'s Bucket is: `"is"` is "off", "asked", "waiting" or "on".
pub(crate) fn shown(device: &DeviceView) -> Value {
    let Some(view) = of(&device.id) else {
        let asked = folders::offers()
            .iter()
            .any(|offer| offer.device == device.id && offer.bucket);
        return if asked {
            json!({ "is": "asked", "title": ASKED.0, "words": format!("{} {}", device.name, ASKED.1) })
        } else {
            json!({ "is": "off", "title": "The Bucket", "words": format!("{} What you put in it on one shows up on the other.", one_liner(&device.name)) })
        };
    };
    if view.phase == Phase::Offered {
        return json!({ "is": "waiting", "title": format!("Waiting for {}", device.name), "words": WAITING, "folder": view.pair.root });
    }
    let moving: Vec<_> = transfer_board::synced_rows()
        .into_iter()
        .filter(|row| row.device_id == device.id)
        .collect();
    let paused = !moving.is_empty() && moving.iter().all(|row| row.paused);
    let counts = counts(&view, paused);
    let (words, _) = sync_status(
        device.feature_transport_ready,
        &device.name,
        &view.phase,
        &counts,
    );
    let limit = folders::limit().max(1);
    json!({
        "is": "on",
        "title": "The Bucket",
        "words": words,
        "folder": view.pair.root,
        "items": view.items.iter().filter(|item| !item.dir).count(),
        "part": (view.bytes as f64 / limit as f64).clamp(0.0, 1.0),
        "size": format!("{} of {}", size_words(view.bytes), folders::limit_words(limit)),
        "failed": counts.failed > 0 && device.feature_transport_ready,
        "limit": limit >> 30,
        "limits": folders::LIMIT_CHOICES_GIB,
        "not_synced": view.skipped,
        "problem": problem(&view).map(|problem| json!({
            "title": problem.title,
            "detail": problem.detail,
            "fix": problem.fix.map(Fix::label),
            "sure": problem.fix.and_then(Fix::question).map(|(title, words, yes)| json!({ "title": title, "words": words, "yes": yes })),
        })),
        "conflicts": view.conflicts.iter()
            // One already settled on the other side is no longer an item in question.
            .filter(|conflict| view.items.iter().any(|item| item.state == ItemState::Conflict && (item.path == conflict.path || item.path == conflict.copy)))
            .map(|conflict| json!({
                "path": conflict.path,
                "copy": conflict.copy,
                "for_good": folders::replace_anyway_offered(&device.id, &conflict.path),
            }))
            .collect::<Vec<_>>(),
    })
}

/// What a window asks of the Bucket.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Do {
    TurnOn,
    Decline,
    TurnOff,
    /// Copies these files and folders into it.
    Add(Vec<PathBuf>),
    Retry,
    /// The button of its `problem`.
    Fix,
    /// Its limit, in GiB.
    Limit(u64),
    /// A file changed on both sides: keep "both", "here", "there", or "there_for_good" where there is no recycle bin.
    Settle(String, String),
}

pub(crate) fn act(device: &str, what: Do) -> Result<(), String> {
    let queued =
        match what {
            Do::TurnOn => folders::turn_on_bucket(device),
            Do::Decline => folders::decline(device, BUCKET_ID),
            Do::TurnOff => folders::remove(device, BUCKET_ID),
            Do::Add(paths) => folders::import(device, paths, ""),
            Do::Retry => folders::retry_failed(device),
            Do::Limit(gib) if folders::LIMIT_CHOICES_GIB.contains(&gib) => {
                folders::set_limit(gib << 30);
                true
            }
            Do::Limit(_) => return Err("That is not one of the limits".into()),
            Do::Settle(path, keep) => folders::resolve(
                device,
                BUCKET_ID,
                &path,
                match keep.as_str() {
                    "both" => Resolve::Both,
                    "here" => Resolve::Desk,
                    "there" => Resolve::Phone,
                    "there_for_good" => Resolve::PhoneAnyway,
                    _ => return Err(format!("no such choice: {keep}")),
                },
            ),
            Do::Fix => {
                let view = of(device).ok_or("The Bucket is off")?;
                match problem(&view).and_then(|problem| problem.fix) {
                    Some(Fix::CreateFolder) => folders::recreate_root(&view.pair.root)
                        .map(|()| true)
                        .map_err(|error| format!("Could not create the folder: {error}"))?,
                    Some(Fix::EmptyOnPurpose) => folders::confirm_empty(device, BUCKET_ID),
                    None => true,
                }
            }
        };
    if queued {
        Ok(())
    } else {
        Err("Folder sync is busy. Try again".into())
    }
}
