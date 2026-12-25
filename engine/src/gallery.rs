//! "From your device" on the Files page: the photos and screenshots a device sent by itself, newest first. Another list
//! only when the state's `photos_mark` is another one.

use std::path::Path;

use serde_json::{json, Value};

use crate::device_links::gallery::{self, STRIP_ITEMS};
use crate::device_links::{config, transfer_log};
use crate::present::files::size_words;
use crate::present::when;

/// Another text when what is kept, or whether it is shown, is another.
pub(crate) fn mark(device: &str) -> String {
    let on = config::app_settings().accepts_gallery_from(device);
    format!("{on}-{}", gallery::generation())
}

pub(crate) fn list(device: &str) -> Value {
    let files: Vec<Value> = gallery::list(device)
        .into_iter()
        .take(STRIP_ITEMS)
        .map(|item| {
            let extension = Path::new(&item.name).extension();
            json!({
                "ts": item.arrived,
                "name": item.name,
                "path": item.path,
                "incoming": true,
                "here": true,
                "size": size_words(item.size),
                "when": when::since(item.arrived),
                "kind": "image",
                "extension": extension.map(|extension| extension.to_string_lossy().to_uppercase()),
            })
        })
        .collect();
    json!({
        "on": config::app_settings().accepts_gallery_from(device),
        "files": files,
    })
}

/// A copy in Downloads; its name there.
pub(crate) fn save(path: &Path, name: &str) -> Result<Value, String> {
    // Only what is kept here: the window names a path.
    if !gallery::root().is_some_and(|root| path.starts_with(root)) {
        return Err("That picture is no longer here".into());
    }
    let folder = transfer_log::downloads_dir().ok_or("There is no Downloads folder")?;
    let saved = gallery::save_to(&folder, path, name)
        .map_err(|error| format!("Could not save it: {error}"))?;
    let name = saved.file_name().unwrap_or_default().to_string_lossy();
    Ok(json!({ "say": format!("Saved as {name}") }))
}
