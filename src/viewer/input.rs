//! What the mouse and the keyboard become on the phone: `desklink.mousepad.request` bodies, in the phone's own pixels.

use serde_json::{Map, Value};

/// A press that moves less than this (in window pixels) is a tap, not a swipe.
pub(crate) const TAP_SLOP: f64 = 8.0;
/// A still press held this long is a long-press.
pub(crate) const LONG_PRESS: std::time::Duration = std::time::Duration::from_millis(500);

/// Where the video is drawn inside a widget when scaled to fit (letterboxed),
/// and where a point on the widget falls on the phone's own screen. `None`
/// outside the picture (the black bars).
pub(crate) fn map_to_phone(
    point: (f64, f64),
    widget: (f64, f64),
    video: (f64, f64),
    phone: (i32, i32),
) -> Option<(i32, i32)> {
    let (ww, wh) = widget;
    let (vw, vh) = video;
    if ww <= 0.0 || wh <= 0.0 || vw <= 0.0 || vh <= 0.0 || phone.0 <= 0 || phone.1 <= 0 {
        return None;
    }
    let scale = (ww / vw).min(wh / vh);
    let (dw, dh) = (vw * scale, vh * scale);
    let (ox, oy) = ((ww - dw) / 2.0, (wh - dh) / 2.0);
    let fx = (point.0 - ox) / dw;
    let fy = (point.1 - oy) / dh;
    if !(0.0..=1.0).contains(&fx) || !(0.0..=1.0).contains(&fy) {
        return None;
    }
    let x = (fx * f64::from(phone.0)).round() as i32;
    let y = (fy * f64::from(phone.1)).round() as i32;
    Some((x.clamp(0, phone.0 - 1), y.clamp(0, phone.1 - 1)))
}

/// The window that fits a shown screen of `video` size without bars: the
/// picture gets about 860 px on its long side, plus the window's own `chrome`
/// (header, strips), and never more than `limit` (the monitor, less a margin).
pub(crate) fn fitted_window(
    video: (i32, i32),
    chrome: (i32, i32),
    limit: (i32, i32),
) -> Option<(i32, i32)> {
    if video.0 <= 0 || video.1 <= 0 {
        return None;
    }
    let (vw, vh) = (f64::from(video.0), f64::from(video.1));
    // A wide screen gets more width than a tall one gets height.
    let wanted = if vw > vh { 1060.0 } else { 860.0 } / vw.max(vh);
    let room = (f64::from(limit.0 - chrome.0) / vw).min(f64::from(limit.1 - chrome.1) / vh);
    let scale = wanted.min(room);
    if scale <= 0.0 {
        return None;
    }
    Some((
        (vw * scale).round() as i32 + chrome.0,
        (vh * scale).round() as i32 + chrome.1,
    ))
}

/// What a finished left-button press means: a drag that moved is a swipe
/// (already streaming), a still one is a tap or, if held, a long-press.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Press {
    Tap,
    Hold,
    SwipeEnded,
}

pub(crate) fn classify_press(moved: bool, held: std::time::Duration) -> Press {
    if moved {
        Press::SwipeEnded
    } else if held >= LONG_PRESS {
        Press::Hold
    } else {
        Press::Tap
    }
}

/// A long press on the phone at `point`, told once the press has ended:
/// `rightclick`, which the phone performs as a press held for its own
/// long-press time. A `singlehold` with its `singlerelease` right behind it
/// was a stroke of a few milliseconds there: every long press was a tap.
pub(crate) fn long_press(point: (i32, i32)) -> Map<String, Value> {
    at(action("rightclick"), point)
}

/// The right or middle button at `point` (`None`: beside the picture). A phone has Back and Home there; a computer has
/// the buttons themselves, where they were pressed.
pub(crate) fn other_button(
    middle: bool,
    computer: bool,
    point: Option<(i32, i32)>,
) -> Option<Map<String, Value>> {
    let own = if middle { "middleclick" } else { "rightclick" };
    if computer {
        point.map(|point| at(action(own), point))
    } else {
        Some(action(if middle { own } else { "backclick" }))
    }
}

pub(crate) fn action(name: &str) -> Map<String, Value> {
    let mut payload = Map::new();
    payload.insert(name.to_string(), Value::Bool(true));
    payload
}

pub(crate) fn at(mut payload: Map<String, Value>, (x, y): (i32, i32)) -> Map<String, Value> {
    payload.insert("x".to_string(), Value::from(x));
    payload.insert("y".to_string(), Value::from(y));
    payload
}

/// Text from the computer's clipboard, typed into the phone's focused field
/// as one edit; at most 16 KiB (a data-channel message holds 128).
pub(crate) fn paste_payload(text: &str) -> Option<Map<String, Value>> {
    if text.is_empty() {
        return None;
    }
    let text =
        crate::device_links::webrtc::remote_session::cut_to_bytes(text.to_string(), 16 * 1024);
    let mut payload = Map::new();
    payload.insert("key".to_string(), Value::String(text));
    Some(payload)
}
