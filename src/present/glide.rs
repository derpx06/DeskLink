//! What Glide says about itself for one device.

use crate::device_links::config::AppSettings;
use crate::device_links::device::DeviceView;
use crate::device_links::glide::{Edge, Status};

/// The keys that bring the pointer back, by the names on this system's keyboards.
const BACK: &str = if cfg!(target_os = "linux") {
    "Super+Esc"
} else if cfg!(target_os = "macos") {
    "Command+Esc"
} else {
    "Windows key+Esc"
};

/// What the system itself asks, and when.
const ASKS: &str = if cfg!(target_os = "linux") {
    " GNOME asks once each time DeskLink starts or the screen locks."
} else {
    ""
};

/// The words under the glide switch: what it does, or (until the phone says
/// it allows glide) what to do on the phone first. Glide stays off until then.
pub(crate) fn explained(
    phone: &str,
    allowed: Option<bool>,
    locked: bool,
    service_off: bool,
    computer: &str,
) -> String {
    if service_off {
        return format!(
            "{}. Android switches it off after an update or a force-stop.",
            crate::device_links::glide::service_words(phone)
        );
    }
    if locked {
        return format!(
            "{}. It works again as soon as {phone} is unlocked.",
            crate::device_links::glide::unlock_words(phone)
        );
    }
    if allowed == Some(true) {
        format!(
            "Move the pointer past the edge of this screen to use {phone} with this mouse and \
             keyboard. {BACK} brings it back.{ASKS}"
        )
    } else {
        format!("{phone} needs to allow “Let {computer} control this device” first.")
    }
}

/// The line under "Glide onto <device>": waiting, ready, or what it needs.
pub(crate) fn line(device: &DeviceView, settings: &AppSettings, status: &Status) -> String {
    let phone = device.name.clone();
    let current = settings
        .glide
        .as_ref()
        .filter(|glide| glide.device == device.id)
        .map(|glide| glide.edge);
    // Set to this phone, but its link is not up: the barrier waits for the
    // phone's own report, so say that instead of "needs to allow".
    let waiting = current.is_some() && !device.feature_transport_ready;
    match status.ready.filter(|edge| current == Some(*edge)) {
        _ if waiting => {
            format!("Waiting for {phone} to connect. Glide is ready as soon as it does.")
        }
        Some(edge) => format!(
            "Ready: move the pointer off the {} edge of this screen to use {phone}. {BACK} \
             brings it back.",
            match edge {
                Edge::Left => "left",
                Edge::Right => "right",
                Edge::Top => "top",
                Edge::Bottom => "bottom",
            }
        ),
        None if crate::device_links::glide::phone_allows(&device.id).is_none()
            || crate::device_links::webrtc::coordinator::is_dozing(&device.id) =>
        {
            crate::device_links::glide::why_for(device, settings)
                .map(|why| why.words)
                .unwrap_or_else(|| format!("Waiting for {phone} to say whether Glide is allowed."))
        }
        None => explained(
            &phone,
            crate::device_links::glide::phone_allows(&device.id),
            crate::device_links::glide::phone_locked(&device.id),
            crate::device_links::glide::phone_needs_service(&device.id),
            &crate::device_links::glide::desk_name(),
        ),
    }
}
