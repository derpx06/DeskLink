//! What DeskLink says outside its window, as the desktop's own notifications: which, when, in what words and with
//! what buttons. Every system shows them its own way (GIO's on Linux, toasts on Windows) and none makes its own words.
//!
//! - `watch` looks at what is going on once a second and says what is new and what is over.
//! - `announce` decides which of the phones' notifications are said here too.
//! - `calls` follows ringing calls.
//! - `questions` are asked in a window, before what they are about is done.
//! - Here: one message, and those that answer a single event.

pub(crate) mod announce;
pub(crate) mod calls;
pub(crate) mod questions;
pub(crate) mod transfers;
pub(crate) mod watch;

use crate::device_links::device::{DeviceNotification, DeviceView};
use crate::device_links::webrtc::transfer_board::{Finished, Outcome};
use crate::notice_text as text;

/// What a message's button carries to its deed.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
pub(crate) enum Arg {
    Text(String),
    Flag(bool),
}

impl From<&str> for Arg {
    fn from(text: &str) -> Self {
        Self::Text(text.to_string())
    }
}

impl From<&String> for Arg {
    fn from(text: &String) -> Self {
        Self::Text(text.clone())
    }
}

impl From<bool> for Arg {
    fn from(flag: bool) -> Self {
        Self::Flag(flag)
    }
}

/// What a click does: a name every system knows, and what it is about.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub(crate) struct Deed {
    pub(crate) action: &'static str,
    pub(crate) args: Vec<Arg>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub(crate) struct Button {
    pub(crate) label: String,
    #[serde(flatten)]
    pub(crate) deed: Deed,
}

/// How much it may interrupt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Weight {
    /// There to be looked up: never a banner.
    Low,
    #[default]
    Normal,
    /// Somebody waits for an answer.
    High,
    /// Now or never, such as a call.
    Urgent,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Icon {
    #[default]
    DeskLink,
    Call,
    MissedCall,
    /// The icon of an app on the phone, by its hash.
    App(String),
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub(crate) struct Message {
    /// It takes the place of the one said before under the same id.
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) body: String,
    pub(crate) weight: Weight,
    pub(crate) icon: Icon,
    pub(crate) buttons: Vec<Button>,
    /// A click on the message itself.
    pub(crate) click: Option<Deed>,
    /// What is typed into it does this, where a system has room to type there.
    pub(crate) answer: Option<Deed>,
}

/// What to do with the messages on screen.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Tell {
    Say(Message),
    /// Its matter is over: take it down.
    Unsay(String),
}

impl Message {
    pub(crate) fn new(
        id: impl Into<String>,
        title: impl Into<String>,
        body: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            body: body.into(),
            weight: Weight::default(),
            icon: Icon::default(),
            buttons: Vec::new(),
            click: None,
            answer: None,
        }
    }

    pub(crate) fn weighs(mut self, weight: Weight) -> Self {
        self.weight = weight;
        self
    }

    pub(crate) fn with_icon(mut self, icon: Icon) -> Self {
        self.icon = icon;
        self
    }

    pub(crate) fn button(
        mut self,
        label: impl Into<String>,
        action: &'static str,
        args: impl IntoIterator<Item = Arg>,
    ) -> Self {
        self.buttons.push(Button {
            label: label.into(),
            deed: Deed {
                action,
                args: args.into_iter().collect(),
            },
        });
        self
    }

    pub(crate) fn opens(
        mut self,
        action: &'static str,
        args: impl IntoIterator<Item = Arg>,
    ) -> Self {
        self.click = Some(Deed {
            action,
            args: args.into_iter().collect(),
        });
        self
    }

    #[cfg_attr(target_os = "linux", allow(dead_code))]
    pub(crate) fn answers(
        mut self,
        action: &'static str,
        args: impl IntoIterator<Item = Arg>,
    ) -> Self {
        self.answer = Some(Deed {
            action,
            args: args.into_iter().collect(),
        });
        self
    }

    pub(crate) fn opens_window(self) -> Self {
        self.opens("show-window", [])
    }

    /// `device`: whose page, for the page on show may be another's.
    pub(crate) fn opens_page(self, page: &str, device: &str) -> Self {
        self.opens("show-page", [page.into(), device.into()])
    }
}

/// An id no other message has, for things that do not replace each other.
fn once(kind: &str, device: &str) -> String {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let next = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("{kind}-{device}-{}-{next}", std::process::id())
}

/// The device as messages name it, or `otherwise` when it is not known.
pub(crate) fn name_of(devices: &[DeviceView], id: &str, otherwise: &str) -> String {
    devices.iter().find(|device| device.id == id).map_or_else(
        || otherwise.to_string(),
        |device| crate::peer_words::peer_label(&device.name, &device.device_type),
    )
}

// ── Answers to one event ────────────────────────────────────────────────────

pub(crate) fn nudge(device: &str, name: &str, words: Option<&str>) -> Message {
    Message::new(
        once("desklink-ping", device),
        text::title(name, "Nudge"),
        words.unwrap_or("Your device sent a nudge through DeskLink."),
    )
    .weighs(Weight::High)
    .opens_window()
}

pub(crate) fn looking_for_this_computer(device: &str, name: &str) -> Message {
    Message::new(
        format!("desklink-find-phone-{device}"),
        text::title(name, "Looking for this computer"),
        "Your device asked this computer to ring.",
    )
    .weighs(Weight::High)
    .button("Stop", "stop-ring", [])
    .opens_window()
}

pub(crate) fn hand_off(words: &str) -> Message {
    Message::new("hand-off", "Lock and hand off", words)
        .weighs(Weight::High)
        .opens_window()
}

pub(crate) fn pairing_replaced(name: &str) -> Message {
    Message::new(
        once("desklink-replaced", ""),
        format!("Replaced the old pairing of {name}"),
        replaced_words(name),
    )
    .weighs(Weight::High)
    .opens_window()
}

pub(crate) fn replaced_words(name: &str) -> String {
    format!(
        "The earlier pairing of {name} was replaced. If that was a different phone, pair it again."
    )
}

pub(crate) fn pair_request_id(device: &str) -> String {
    format!("pair-request-{device}")
}

pub(crate) fn pair_request(device: &DeviceView) -> Message {
    let body = match &device.verification_key {
        Some(key) => format!("Verification code: {}", crate::present::spaced_code(key)),
        None => "Open DeskLink to accept or reject the request.".to_string(),
    };
    Message::new(
        pair_request_id(&device.id),
        text::title(&device.name, "Pairing request"),
        body,
    )
    .weighs(Weight::High)
    .opens_window()
}

/// `unique`: "<device>:<notification>", as `announce` names them.
pub(crate) fn mirrored_id_of(unique: &str) -> String {
    format!("phone-notification-{unique}")
}

/// A phone's notification as this desktop's own. Private text is kept off a locked screen.
pub(crate) fn mirrored(
    device: &DeviceView,
    notification: &DeviceNotification,
    locked: bool,
) -> Message {
    let (title, body) = text::mirrored(
        &device.name,
        &notification.app_name,
        &notification.title,
        crate::present::notifications::body(notification),
        locked,
        crate::device_links::config::app_settings().caller_on_lock_screen,
    );
    let id = mirrored_id_of(&format!("{}:{}", device.id, notification.id));
    Message::new(id, title, body)
        .with_icon(
            notification
                .app_icon
                .clone()
                .map_or(Icon::DeskLink, Icon::App),
        )
        .opens_page("notifications", &device.id)
}

/// How a file ended, when that is worth more than a line in the window.
pub(crate) fn transfer(done: &Finished, device: &str) -> Option<Message> {
    let (title, body) = match &done.outcome {
        Outcome::Received(path) => {
            text::file_received(device, &done.name, &crate::present::files::saved_in(path))
        }
        Outcome::Failed(reason) => text::file_failed(device, &done.name, reason, done.incoming),
        Outcome::Sent | Outcome::Cancelled => return None,
    };
    let message =
        Message::new(format!("desklink-transfer-{}", done.id), title, body).opens_window();
    Some(match &done.outcome {
        Outcome::Received(path) => file_buttons(message, path),
        _ => message,
    })
}

fn file_buttons(message: Message, path: &std::path::Path) -> Message {
    let path = &*path.to_string_lossy();
    message
        .button("Open", "open-received", [path.into()])
        .button("Show in folder", "show-received", [path.into()])
}

pub(crate) fn reminder(due: &crate::present::notes::Due) -> Message {
    Message::new(format!("note-reminder-{}", due.id), &*due.title, &*due.body)
        .weighs(Weight::High)
        .button("Snooze 10 min", "note-snooze", [(&due.id).into()])
        .button("Open note", "note-open", [(&due.id).into()])
        .opens("note-open", [(&due.id).into()])
}

pub(crate) fn held_links_id(device: &str) -> String {
    format!("held-links-{device}")
}

/// "N more links from <phone>", with a button for each of the newest three; or that none is left.
pub(crate) fn held_links(device: &str) -> Tell {
    let id = held_links_id(device);
    let Some((phone, links)) = crate::device_links::daemon::held_links(device) else {
        return Tell::Unsay(id);
    };
    let (title, body) = held_links_words(&phone, &links);
    let newest = links.iter().rev().take(3);
    Tell::Say(newest.fold(Message::new(id, title, body), |message, url| {
        message.button(
            format!("Open {}", link_host(url)),
            "open-held-link",
            [device.into(), url.into()],
        )
    }))
}

/// A web link's host, for a button ("Open example.com").
fn link_host(url: &str) -> &str {
    let rest = url
        .split_once(':')
        .map_or(url, |(_, rest)| rest)
        .trim_start_matches('/');
    let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    let host = host.rsplit('@').next().unwrap_or(host);
    if host.is_empty() {
        "link"
    } else {
        host
    }
}

/// The held-links notification's (title, body).
fn held_links_words(phone: &str, links: &[String]) -> (String, String) {
    let title = match links.len() {
        1 => format!("1 more link from {phone}"),
        n => format!("{n} more links from {phone}"),
    };
    let hosts: Vec<&str> = links
        .iter()
        .rev()
        .take(3)
        .map(|url| link_host(url))
        .collect();
    (
        title,
        format!(
            "Not opened yet, so they do not fill the screen: {}",
            hosts.join(", ")
        ),
    )
}

/// What an add to the Bucket left out (too deep, too big, full…).
pub(crate) fn bucket_report(words: &str) -> Message {
    Message::new("bucket-report", "Bucket", words)
}

/// A photo or screenshot came by itself from `name`.
pub(crate) fn gallery_arrived(device: &str, name: &str) -> Message {
    Message::new(
        "gallery-arrived",
        format!("Photo or screenshot from {name}"),
        "It is on the Files page, ready to copy or save.",
    )
    .opens("open-files", [device.into()])
}

pub(crate) fn bucket_synced(sync: &crate::present::progress::Ended, phone: &str) -> Message {
    Message::new(
        format!("bucket-synced-{}", sync.device),
        "Bucket up to date",
        crate::present::progress::ended_words(sync, phone),
    )
    .button("Open Bucket", "open-bucket", [(&sync.device).into()])
    .opens("open-bucket", [(&sync.device).into()])
}

/// Whether `device` has asked to turn on a Bucket and is waiting for the answer.
pub(crate) fn bucket_ask_pending(
    offers: &[crate::device_links::folders::Offer],
    device: &str,
) -> bool {
    offers
        .iter()
        .any(|offer| offer.bucket && offer.device == device)
}

/// The first time ever the window is closed: that did not end DeskLink. Remembered under `dir`.
pub(crate) fn first_hide(dir: &std::path::Path) -> Option<Message> {
    let marker = dir.join(".background-told");
    if marker.exists() {
        return None;
    }
    let _ = std::fs::create_dir_all(dir);
    std::fs::write(&marker, b"").ok()?;
    Some(Message::new(
        "desklink-background",
        "DeskLink is still running",
        if cfg!(windows) {
            "Closing the window keeps DeskLink connected in the background. Its icon is by the clock: right-click it to quit."
        } else if cfg!(target_os = "macos") {
            "Closing the window keeps DeskLink connected in the background. Its icon is in the menu bar: click it to quit."
        } else {
            "Closing the window keeps DeskLink connected in the background. Quit it from the tray or the app menu."
        },
    ).opens_window())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_background_note_is_for_the_first_close_only() {
        let dir = std::env::temp_dir().join(format!("desklink-hide-{}", uuid::Uuid::new_v4()));
        assert!(first_hide(&dir).is_some());
        assert!(first_hide(&dir).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Links held for the person are counted and named by host.
    #[test]
    fn held_links_are_counted_and_named_by_host() {
        let links = vec![
            "https://a.example/x?y".to_string(),
            "http://u@b.example:8080/".into(),
        ];
        let (title, body) = held_links_words("Pixel", &links);
        assert_eq!(title, "2 more links from Pixel");
        assert!(body.ends_with("b.example:8080, a.example"), "{body}");
        assert_eq!(link_host("https:"), "link");
    }

    #[test]
    fn turning_on_a_bucket_answers_only_an_ask_that_was_made() {
        let offers = vec![crate::device_links::folders::Offer {
            device: "phone-a".into(),
            id: "bucket".into(),
            name: "Bucket".into(),
            bucket: true,
        }];
        assert!(bucket_ask_pending(&offers, "phone-a"));
        assert!(!bucket_ask_pending(&offers, "phone-b"));
        assert!(!bucket_ask_pending(&[], "phone-a"));
    }

    /// The shape every window that is not GTK reads.
    #[test]
    fn a_message_as_the_other_windows_read_it() {
        let message = Message::new("a", "T", "B")
            .weighs(Weight::Urgent)
            .button("Allow", "ask-answer", ["p".into(), true.into()])
            .opens_page("files", "p");
        assert_eq!(
            serde_json::to_value(Tell::Say(message)).unwrap(),
            serde_json::json!({"say": {
                "id": "a", "title": "T", "body": "B", "weight": "urgent", "icon": "desk_link",
                "buttons": [{"label": "Allow", "action": "ask-answer", "args": ["p", true]}],
                "click": {"action": "show-page", "args": ["files", "p"]}, "answer": null,
            }})
        );
        assert_eq!(
            serde_json::to_value(Tell::Unsay("a".into())).unwrap(),
            serde_json::json!({"unsay": "a"})
        );
    }
}
