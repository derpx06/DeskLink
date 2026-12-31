//! A device's contacts, its calls, and the one question before a number is called from here.

use std::collections::HashSet;
use std::sync::Mutex;
use std::time::Instant;

use serde_json::{json, Value};

use crate::device_links::daemon::{DaemonCommand, DaemonHandle};
use crate::device_links::device::DeviceView;
use crate::device_links::packet::{
    PACKET_TYPE_CONTACTS_REQUEST_ALL_UIDS_TIMESTAMPS, PACKET_TYPE_TELEPHONY_REQUEST,
};
use crate::device_links::{contacts, dial_recents};
use crate::present::calls::{self, Admit};
use crate::present::contacts::*;
use crate::present::messages::{questions::Question, Arg, Deed};
use crate::present::needs::{can_send_feature, phone_step, PhoneFacts};

/// Calls answered from this computer: they are told where the sound is.
static ANSWERED_HERE: Mutex<Option<HashSet<String>>> = Mutex::new(None);

fn answered_here<T>(look: impl FnOnce(&mut HashSet<String>) -> T) -> T {
    let mut calls = ANSWERED_HERE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    look(calls.get_or_insert_default())
}

fn can_call(device: &DeviceView) -> bool {
    device.feature_transport_ready && can_send_feature(device, PACKET_TYPE_TELEPHONY_REQUEST)
}

/// What the state says of a device's contacts: the mark is another one when there is something new to read.
pub(crate) fn mark(device: &DeviceView) -> Value {
    let (all, answers) = (contacts::generation(), contacts::answers(&device.id));
    json!(format!("{all}:{answers}"))
}

/// The call that is shown for the devices, over every page.
pub(crate) fn call(devices: &[DeviceView]) -> Option<Value> {
    let device = calls::calling(devices)?;
    let status = device.call_status.as_ref()?;
    let call = status.primary();
    let (lead, since, rest) = calls::detail(&device.name, status);
    let answered = answered_here(|calls| calls.contains(&call.call_id));
    let can = can_send_feature(device, PACKET_TYPE_TELEPHONY_REQUEST);
    Some(json!({
        "device": device.id,
        "id": call.call_id,
        "who": call.caller(),
        "lead": lead,
        "since": since,
        "rest": rest,
        "ringing": calls::ringing_here(call),
        // Calls over Bluetooth are not on every system yet, so nothing is offered here.
        "hint": calls::audio_hint(answered, call.state, false, false),
        "blocked": (!can).then_some("Update DeskLink on the phone to answer here"),
        "buttons": calls::buttons(status).into_iter().map(|(action, label, look)| json!({
            "action": action,
            "label": label,
            "look": look,
            "keys": calls::key_hint(action),
        })).collect::<Vec<_>>(),
    }))
}

/// Answer, Decline, Silence, Mute, Unmute or End, on the call `device` has now.
pub(crate) fn press(daemon: &DaemonHandle, device: String, action: &str) -> Result<(), String> {
    if !matches!(
        action,
        "answer" | "decline" | "silence" | "end" | "mute" | "unmute"
    ) {
        return Err("DeskLink could not do that".into());
    }
    if action == "answer" {
        let views = daemon.devices();
        let ringing = (views.iter())
            .find(|view| view.id == device)
            .and_then(|view| view.call_status.as_ref()?.ringing());
        if let Some(call) = ringing {
            answered_here(|calls| calls.insert(call.call_id.clone()));
        }
    }
    daemon.send(DaemonCommand::Telephony(device, action.into(), None));
    Ok(())
}

/// The words for each call that is over since the last look.
pub(crate) fn ended(devices: &[DeviceView]) -> Vec<String> {
    static ENDS: Mutex<Option<calls::Ends>> = Mutex::new(None);
    let mut ends = ENDS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let over = ends
        .get_or_insert_default()
        .look(devices, gtk::glib::real_time() / 1000);
    over.into_iter()
        .map(|(call, words)| {
            answered_here(|calls| calls.remove(&call.call_id));
            words
        })
        .collect()
}

/// Every call and message to a number starts here, and nothing is sent before the person says yes: what is left for the
/// window is a question (`ask`), or why not (`say`). `stranger`: a page or another program asks, and may ask in a loop.
pub(crate) fn ask(
    daemon: &DaemonHandle,
    number: &str,
    wanted: Option<&str>,
    action: &'static str,
    stranger: bool,
) -> Value {
    static ASKED: Mutex<Option<Instant>> = Mutex::new(None);
    let mut last = ASKED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let now = Instant::now();
    // One question at a time is the window's doing: they have the same id.
    let number = match calls::admit(number, false, last.filter(|_| stranger), now) {
        Admit::Ask(number) => number,
        Admit::NotANumber => return json!({ "say": "That is not a phone number" }),
        Admit::Refused(why) => return json!({ "say": why }),
        Admit::Throttled => return json!({ "say": calls::TOO_MANY_CALLS }),
        Admit::Open => return Value::Null,
    };
    let devices = daemon.devices();
    let Some(phone) = calls::pick_phone(devices.clone(), wanted) else {
        return json!({ "say": calls::nobody(&devices, wanted) });
    };
    *last = Some(now);
    let (title, words, yes) = calls::question(&number, &phone.name, action);
    json!({ "ask": Question {
        id: "dial".into(),
        title,
        words,
        yes,
        no: "Cancel",
        deed: Deed {
            action: "place-call",
            args: [phone.id, action.to_string(), number].map(Arg::Text).into(),
        },
        refusal: None,
    } })
}

/// The yes to [`ask`].
pub(crate) fn place(daemon: &DaemonHandle, device: String, action: &str, number: &str) {
    if action == "dial" {
        dial_recents::add(&device, number);
    }
    daemon.send(DaemonCommand::Telephony(
        device,
        action.into(),
        Some(number.into()),
    ));
}

/// The dial pad was used: a number of `device`'s own contacts or recents goes out from it alone, another one from any
/// device that can call.
pub(crate) fn dial_typed(daemon: &DaemonHandle, device: &str, number: &str) -> Value {
    let able = calls::pick_phone(daemon.devices(), Some(device)).map(|device| device.id);
    let caller = calls::dial_with(
        number,
        Some(device),
        &contacts::list_for_search(device),
        &dial_recents::load(device),
        able,
    );
    ask(daemon, number, caller.as_deref(), "dial", false)
}

/// What the dial pad offers under the field: who matches, or the last numbers while nothing is typed.
pub(crate) fn dial_pad(device: &str, typed: &str) -> Value {
    let found = calls::suggestions(&contacts::list_for_search(device), typed, 4);
    json!({
        "found": found.into_iter().map(|(name, number)| json!({ "name": name, "number": number })).collect::<Vec<_>>(),
        "recent": dial_recents::load(device),
    })
}

fn picture(contact: &contacts::Contact) -> Value {
    json!({
        "uid": contact.uid,
        // None: the name starts with no letter, so it gets the drawing of a person.
        "initials": has_initial(&contact.name).then(|| initials(&contact.name)),
        "slot": avatar_slot(&contact.name),
        "photo": contact.photo.is_some(),
    })
}

/// The page: at most [`MAX_ROWS`] contacts that match, and what is said around them.
pub(crate) fn page(device: &DeviceView, terms: &str) -> Value {
    let all = contacts::list(&device.id);
    let terms = terms.trim().to_lowercase();
    let haystacks: Vec<String> = all.iter().map(haystack).collect();
    let (shown, matched) = select_in(&all, &haystacks, &terms);
    let ready = device.feature_transport_ready;
    let can_refresh =
        ready && can_send_feature(device, PACKET_TYPE_CONTACTS_REQUEST_ALL_UIDS_TIMESTAMPS);
    let step = phone_step(&PhoneFacts::from_device(device), "contacts");
    let mut letter = String::new();
    json!({
        "total": all.len(),
        "line": if all.is_empty() { String::new() } else {
            count_words(shown.len(), matched, all.len(), !terms.is_empty(), &device.name)
        },
        "rows": shown.into_iter().map(|contact| {
            let number = contact.phones.first().map(|phone| phone.number.clone());
            let under = number.clone()
                .or_else(|| contact.emails.first().cloned())
                .or_else(|| contact.org.clone());
            let of = section(&contact.name);
            // The first of its letter carries it.
            let lead = (of != letter).then(|| of.clone());
            letter = of;
            json!({
                "name": contact.name,
                "under": subtitle_for(&contact.name, under),
                "number": number,
                "letter": lead,
                "picture": picture(contact),
            })
        }).collect::<Vec<_>>(),
        "empty": empty_words(&device.name, &device.device_type, step.is_some(), ready),
        "step": step.as_ref().map(super::state::need),
        "answers": contacts::answers(&device.id),
        "no_refresh": (!can_refresh).then(|| format!("Connect {} to refresh its contacts", device.name)),
        "no_call": (!can_call(device)).then(|| if ready {
            format!("{} does not take calls from here", device.name)
        } else {
            format!("Connect {} to call or message from here", device.name)
        }),
    })
}

/// One contact, whole.
pub(crate) fn contact(device: &str, uid: &str) -> Option<Value> {
    let contact = contacts::by_uid(device, uid)?;
    // The last word of a name of several is the one with the accent.
    let name = contact.name.trim();
    let (title, accent) = name.split_at(name.rfind(' ').map_or(name.len(), |at| at + 1));
    Some(json!({
        "name": contact.name,
        "title": title,
        "title_accent": accent,
        "org": contact.org,
        "phones": contact.phones.iter().map(|phone| json!({
            "kind": if phone.kind.is_empty() { "Phone" } else { &phone.kind },
            "number": phone.number,
        })).collect::<Vec<_>>(),
        "emails": contact.emails,
        "note": contact.note,
        "picture": picture(&contact),
    }))
}

/// A contact's photo as the device sent it: a small JPEG, in base64.
pub(crate) fn photo(device: &str, uid: &str) -> Option<String> {
    contacts::by_uid(device, uid)?.photo
}

/// For tests of the page: `cards` came from `device`, through the same store as any.
#[cfg(debug_assertions)]
pub(crate) fn pretend(device: &str, cards: &[String]) {
    use crate::device_links::packet::NetworkPacket;
    let uids: Vec<String> = (0..cards.len()).map(|at| format!("test-{at}")).collect();
    let mut list = NetworkPacket::new("desklink.contacts.response_uids_timestamps");
    let mut whole = NetworkPacket::new("desklink.contacts.response_vcards");
    list.set("uids", json!(uids));
    whole.set("uids", json!(uids));
    for (uid, card) in uids.iter().zip(cards) {
        list.set(uid, json!("1"));
        whole.set(uid, json!(card));
    }
    contacts::on_snapshot(device, None, &list);
    contacts::on_vcards(device, &whole);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_is_asked_about_and_never_called_at_once() {
        let (daemon, commands) = DaemonHandle::detached();
        for number in ["evil;rm", "*#06#"] {
            assert_eq!(
                ask(&daemon, number, None, "dial", false),
                json!({ "say": "That is not a phone number" })
            );
        }
        assert!(ask(&daemon, "112", None, "dial", false)["say"]
            .as_str()
            .is_some_and(|words| words.starts_with("Emergency numbers")));
        assert!(ask(&daemon, "+1 555 0100", None, "dial", false)["say"]
            .as_str()
            .is_some_and(|words| words.starts_with("Connect a phone")));
        assert!(commands.try_recv().is_err(), "nothing is sent");
    }

    #[test]
    fn only_the_calls_own_buttons_are_pressed() {
        let (daemon, commands) = DaemonHandle::detached();
        assert!(press(&daemon, "p".into(), "dial").is_err());
        assert!(commands.try_recv().is_err());
        assert!(press(&daemon, "p".into(), "end").is_ok());
        assert!(commands.try_recv().is_ok());
    }
}
