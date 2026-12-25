//! Calls on the phones, as messages here: who is ringing, with Answer and Decline, and who was missed.

use std::collections::HashSet;

use super::{once, Icon, Message, Weight};
use crate::device_links::config::app_settings;
use crate::device_links::device::{DeviceView, PhoneCall};
use crate::notice_text as text;

/// Whether calls are shown on this computer at all.
pub(crate) fn shown_here() -> bool {
    app_settings().calls_on_computer
}

fn locked() -> bool {
    crate::platform::Platform::current()
        .lock
        .locked()
        .unwrap_or(false)
}

/// The ringing calls already told about.
#[derive(Debug, Default)]
pub struct Ringing {
    told: HashSet<String>,
}

/// A call to tell about. `first`: it has not rung here yet; otherwise the message only says more than before.
pub(crate) struct Ring {
    pub(crate) message: Message,
    pub(crate) first: bool,
}

impl Ringing {
    /// The calls to tell about now, and the messages of those that ring no more.
    pub(crate) fn look(&mut self, devices: &[DeviceView]) -> (Vec<Ring>, Vec<String>) {
        let shown = shown_here();
        let ringing: Vec<(&DeviceView, &PhoneCall)> = devices
            .iter()
            .filter(|device| shown && device.trusted && device.feature_transport_ready)
            .filter_map(|device| Some((device, device.call_status.as_ref()?.ringing()?)))
            .collect();
        let keys: HashSet<String> = ringing.iter().map(|(d, call)| key(d, call)).collect();
        let known = self.told.clone();
        let mut over = Vec::new();
        self.told.retain(|key| {
            let on = keys.contains(key);
            if let Some((device, _)) = key.split_once(':').filter(|_| !on) {
                if !ringing.iter().any(|(ringing, _)| ringing.id == device) {
                    over.push(ring_id(device));
                }
            }
            on
        });
        let mut new = Vec::new();
        for (device, call) in ringing {
            if self.told.insert(key(device, call)) {
                // The same call, now with the caller's name: it does not ring a second time.
                let same = format!("{}:{}:", device.id, call.call_id);
                new.push(Ring {
                    message: ring(device, call),
                    first: !known.iter().any(|key| key.starts_with(&same)),
                });
            }
        }
        (new, over)
    }
}

/// A call by what is said of it too: the caller's name often arrives a moment after the ring, and the message must then
/// say who it is.
fn key(device: &DeviceView, call: &PhoneCall) -> String {
    format!(
        "{}:{}:{}:{}",
        device.id,
        call.call_id,
        call.caller(),
        call.number.as_deref().unwrap_or_default()
    )
}

fn ring_id(device: &str) -> String {
    format!("call-{device}")
}

fn ring(device: &DeviceView, call: &PhoneCall) -> Message {
    // Locked: the name and number stay off the lock screen unless allowed.
    let (title, body) = crate::device_links::calls::ring_text(
        &call.caller(),
        call.number.as_deref(),
        call.contact_name.is_some(),
        &device.name,
        locked(),
        app_settings().caller_on_lock_screen,
    );
    let buttons = crate::device_links::asks::prompts_shown();
    let message = Message::new(
        ring_id(&device.id),
        title,
        text::with_hint(&body, "Open DeskLink to answer", buttons),
    )
    .weighs(Weight::Urgent)
    .with_icon(Icon::Call)
    .opens_page("contacts", &device.id);
    if !crate::present::needs::can_send_feature(
        device,
        crate::device_links::packet::PACKET_TYPE_TELEPHONY_REQUEST,
    ) {
        return message;
    }
    [
        ("answer", "Answer"),
        ("decline", "Decline"),
        ("silence", "Silence"),
    ]
    .into_iter()
    .fold(message, |message, (action, label)| {
        message.button(
            label,
            "call",
            [(&device.id).into(), action.into(), "".into()],
        )
    })
}

/// "Missed call from Alice", with Call back when the number came; `None` when calls are not shown here.
pub(crate) fn missed(
    device: &str,
    device_name: &str,
    caller: Option<&str>,
    number: Option<&str>,
) -> Option<Message> {
    if !shown_here() {
        return None;
    }
    let (caller, number) = match locked() && !app_settings().caller_on_lock_screen {
        true => (None, None),
        false => (caller, number),
    };
    let title = match caller.or(number) {
        Some(who) => format!("Missed call from {who}"),
        None => "Missed call".to_string(),
    };
    let mut body = format!("On {device_name}");
    if let (Some(_), Some(number)) = (caller, number) {
        body.push_str(&format!(" · {number}"));
    }
    let message = Message::new(once("missed-call", device), title, body)
        .with_icon(Icon::MissedCall)
        .opens_page("contacts", device);
    Some(match number {
        Some(number) => message.button(
            "Call back",
            "call",
            [device.into(), "dial".into(), number.into()],
        ),
        None => message,
    })
}
