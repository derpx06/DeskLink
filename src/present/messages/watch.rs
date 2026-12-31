//! What is going on now, looked at once a second: phones using this computer, questions waiting for an answer, files
//! moving, things that stopped working. Each is said once and taken back when it is over.

use std::collections::HashSet;
use std::time::Instant;

use super::transfers::{Action, Notices};
use super::{file_buttons, name_of, Message, Tell, Weight};
use crate::device_links::device::DeviceView;
use crate::device_links::{asks, config, dnd, fix_ask, folders, glide, walk_away, webrtc};

/// What only the system's own part of DeskLink knows.
pub(crate) struct Around {
    /// A tray icon or a top bar shows who uses this computer: no message has to.
    pub(crate) sessions_shown: bool,
    /// The computer has a network at all.
    pub(crate) online: bool,
}

#[derive(Default)]
pub(crate) struct Watch {
    sessions: HashSet<String>,
    asked: HashSet<String>,
    approving: HashSet<String>,
    glide_asking: HashSet<String>,
    glide_paused: HashSet<String>,
    transfers: Notices,
}

impl Watch {
    pub(crate) fn look(&mut self, devices: &[DeviceView], around: &Around) -> Vec<Tell> {
        let mut out = Vec::new();
        self.sessions(devices, around, &mut out);
        self.buckets(devices, &mut out);
        self.screens(devices, &mut out);
        self.glide(devices, &mut out);
        walk_aways(devices, around, &mut out);
        self.files(devices, &mut out);
        quiet(devices, &mut out);
        asks(devices, &mut out);
        fixes(devices, &mut out);
        problems(devices, &mut out);
        out
    }

    fn sessions(&mut self, devices: &[DeviceView], around: &Around, out: &mut Vec<Tell>) {
        let active: Vec<_> = devices
            .iter()
            .filter_map(|device| Some((&device.id, crate::present::session_line(device)?)))
            .collect();
        if !around.sessions_shown {
            for (device, line) in &active {
                if self.sessions.insert(device.to_string()) {
                    out.push(Tell::Say(
                        Message::new(session_id(device), line, "Open DeskLink to see more.")
                            .button("End session", "end-sessions", [(*device).into()]),
                    ));
                }
            }
        }
        // Its button would end a later session.
        self.sessions.retain(|id| {
            let on = active.iter().any(|(device, _)| *device == id);
            if !on {
                out.push(Tell::Unsay(session_id(id)));
            }
            on
        });
    }

    /// A phone that asks for a Bucket is answered with one click, once per ask (turning it on stays the person's choice).
    fn buckets(&mut self, devices: &[DeviceView], out: &mut Vec<Tell>) {
        for offer in new_bucket_questions(&folders::offers(), &mut self.asked) {
            let phone = name_of(devices, &offer.device, &offer.name);
            out.push(Tell::Say(
                Message::new(
                    format!("bucket-ask-{}", offer.device),
                    format!("{phone} wants to share a Bucket"),
                    "One place for files, pictures, text and links on the device and the computer.",
                )
                .button("Turn on", "bucket-turn-on", [(&offer.device).into()])
                .opens("open-bucket", [(&offer.device).into()]),
            ));
        }
    }

    fn screens(&mut self, devices: &[DeviceView], out: &mut Vec<Tell>) {
        // A request that waits in the system's own dialog, which says nothing about DeskLink. The dialog cannot be
        // cancelled from here, but the request can: Deny ends this phone's sessions and tells it.
        let waiting = webrtc::coordinator::phones_awaiting_approval();
        changes(
            &waiting,
            &mut self.approving,
            "screen-approve",
            out,
            |device, id| {
                let phone = name_of(devices, device, "A device");
                Message::new(
                    id,
                    format!("{phone} wants to show this screen"),
                    "Approve it in the window that just opened.",
                )
                .weighs(Weight::High)
                .button("Deny", "end-sessions", [device.into()])
            },
        );
        // Could not start: said here as well as on the phone.
        for (device, reason) in webrtc::coordinator::take_share_failures() {
            let phone = name_of(devices, &device, "the device");
            out.push(Tell::Say(
                Message::new(
                    format!("screen-failed-{device}"),
                    format!("This screen could not be shown on {phone}"),
                    reason,
                )
                .weighs(Weight::High),
            ));
        }
        // Playing when the connection was rebuilt: it does not start again by itself.
        for device in webrtc::audio_session::take_dropped() {
            let phone = name_of(devices, &device, "the device");
            out.push(Tell::Say(Message::new(
                format!("sound-dropped-{device}"),
                format!("Sound with {phone} stopped when the connection dropped"),
                "Turn it on again when you want it.",
            )));
        }
        // Chrome (or an Electron app) was open when accessibility came on: it cannot report text fields until restarted.
        if webrtc::text_focus::take_restart_hint() {
            out.push(Tell::Say(Message::new(
                "text-focus-restart",
                "Restart Chrome once for the device keyboard",
                "Restart Chrome and apps like VS Code once, and the device's keyboard comes up for their text fields too.",
            )));
        }
    }

    fn glide(&mut self, devices: &[DeviceView], out: &mut Vec<Tell>) {
        let now = glide::status();
        let phone = || config::app_settings().glide.map(|setting| setting.device);
        let asking = glide_waiting(now.asking, phone());
        changes(
            &asking,
            &mut self.glide_asking,
            "glide-ask",
            out,
            |device, id| {
                let phone = name_of(devices, device, "your device");
                Message::new(
                    id,
                    format!("DeskLink is asking to move your mouse to {phone} (Glide)"),
                    "Approve it in the window that just opened.",
                )
                .weighs(Weight::High)
            },
        );
        // Ended with the person here, and waits for them (GL5).
        let paused = glide_waiting(now.paused(), phone());
        changes(
            &paused,
            &mut self.glide_paused,
            "glide-paused",
            out,
            |_, id| {
                Message::new(
                id,
                "Glide paused",
                "The desktop ended Glide's permission. Turn it on again from the tray or the device's page.",
            )
            .button("Turn on again", "glide-again", [])
            },
        );
    }

    /// Files moving: progress while they move, how they ended after. The Bucket's own sync is not here.
    fn files(&mut self, devices: &[DeviceView], out: &mut Vec<Tell>) {
        use webrtc::transfer_board as board;
        // Together, under one lock.
        let (rows, news, seen) = board::snapshot(self.transfers.seen());
        self.transfers.set_seen(seen);
        self.transfers.set_lanes(board::lanes());
        let name = |id: &str| name_of(devices, id, "your device");
        let actions = self
            .transfers
            .look(Instant::now(), &rows, &news, &name, &|id| board::note(id));
        // Do Not Disturb on: a progress line every few seconds is not worth interrupting for.
        let quiet = dnd::desk_state() == Some(true);
        for action in actions {
            match action {
                Action::Progress { .. } | Action::Ended { .. } if quiet => {}
                Action::Progress { device, body } => out.push(Tell::Say(
                    Message::new(files_id(&device), "DeskLink", body)
                        .weighs(Weight::Low)
                        .button("Cancel", "cancel-transfers", [(&device).into()])
                        .opens("open-bucket", [(&device).into()]),
                )),
                Action::Ended {
                    device,
                    title,
                    path,
                } => {
                    let message = Message::new(files_id(&device), "DeskLink", title)
                        .opens("open-bucket", [(&device).into()]);
                    out.push(Tell::Say(match path {
                        Some(path) => file_buttons(message, &path),
                        None => message,
                    }));
                }
                Action::Clear { device } => out.push(Tell::Unsay(files_id(&device))),
            }
        }
    }
}

fn session_id(device: &str) -> String {
    format!("session-{device}")
}

fn files_id(device: &str) -> String {
    format!("transfers-{device}")
}

/// Walk-away lock: the look at every phone, and what it asks for (a warning with Cancel, then the lock).
fn walk_aways(devices: &[DeviceView], around: &Around, out: &mut Vec<Tell>) {
    use walk_away::{observe, Seen, Step};
    let settings = config::app_settings();
    for device in devices.iter().filter(|device| device.trusted) {
        let seen = Seen::of(
            device,
            settings.locks_when_away(&device.id),
            webrtc::coordinator::is_dozing(&device.id),
            around.online,
        );
        let id = format!("walk-away-{}", device.id);
        match observe(&device.id, seen) {
            Some(Step::Warn) => out.push(Tell::Say(
                Message::new(
                    id,
                    "Locking this computer in 10 seconds",
                    format!(
                        "{} has been out of reach. Cancel to stay unlocked.",
                        device.name
                    ),
                )
                .weighs(Weight::Urgent)
                .button("Cancel", "walk-away-cancel", [(&device.id).into()]),
            )),
            Some(Step::ClearWarning) => out.push(Tell::Unsay(id)),
            Some(Step::Lock) => {
                out.push(Tell::Unsay(id));
                // It may wait for the system: not on the main loop.
                let _ = std::thread::Builder::new()
                    .name("desklink-walk-away".into())
                    .spawn(crate::device_links::daemon::packet_handler::lock_desktop);
            }
            None => {}
        }
    }
}

/// Do Not Disturb, shared with the phones that share it.
fn quiet(devices: &[DeviceView], out: &mut Vec<Tell>) {
    let settings = config::app_settings();
    let ids = |keep: &dyn Fn(&DeviceView) -> bool| {
        devices
            .iter()
            .filter(|device| device.trusted && keep(device))
            .map(|device| device.id.clone())
            .collect()
    };
    if let Some(problem) = dnd::step(
        &ids(&|device| settings.shares_dnd_with(&device.id)),
        &ids(&|device| device.feature_transport_ready),
    ) {
        out.push(Tell::Say(Message::new(
            "dnd-problem",
            "Do Not Disturb was not shared",
            problem,
        )));
    }
}

/// Asks from a phone (Ask on computer): Allow and Not now, once per ask, taken back when answered.
fn asks(devices: &[DeviceView], out: &mut Vec<Tell>) {
    let (new, gone) = asks::notices();
    out.extend(gone.into_iter().map(Tell::Unsay));
    for ask in new {
        let phone = name_of(devices, &ask.device, "Your device");
        let Some(title) = asks::prompt(&phone, ask.key) else {
            continue;
        };
        let message = Message::new(
            asks::notice_id(&ask.device, ask.key),
            title,
            "Allow turns it on. Nothing changes until you do.",
        )
        .weighs(Weight::High)
        .opens_window();
        out.push(Tell::Say(
            [("Allow", true), ("Not now", false)].into_iter().fold(
                message,
                |message, (label, allow)| {
                    let args = [(&ask.device).into(), ask.key.into(), allow.into()];
                    message.button(label, "ask-answer", args)
                },
            ),
        ));
    }
}

/// Fix requests (`docs/HEALTH.md` section 6): one from a phone with Fix and Not now, and what became of ours.
fn fixes(devices: &[DeviceView], out: &mut Vec<Tell>) {
    let (new, gone) = fix_ask::prompt_notices();
    out.extend(gone.into_iter().map(Tell::Unsay));
    for prompt in new {
        let message = Message::new(
            fix_ask::prompt_id(&prompt.device, prompt.key, &prompt.id),
            format!(
                "{} asks to {}",
                name_of(devices, &prompt.device, "Your device"),
                prompt.fix.words()
            ),
            if prompt.fix.sensitive() {
                "You confirm this in DeskLink. Nothing changes until you do."
            } else {
                "Fix opens the right place. Nothing changes until you do."
            },
        )
        .weighs(Weight::High)
        .opens_page(page_of(prompt.key), &prompt.device);
        out.push(Tell::Say(
            [("Fix", true), ("Not now", false)].into_iter().fold(
                message,
                |message, (label, accept)| {
                    let args = [
                        (&prompt.device).into(),
                        prompt.key.wire().into(),
                        (&prompt.id).into(),
                        accept.into(),
                    ];
                    message.button(label, "fix-answer", args)
                },
            ),
        ));
    }
    let unmet = |device: &str, key, id: &str| {
        devices.iter().find(|d| d.id == device).is_none_or(|d| {
            d.peer_req
                .iter()
                .any(|r| r.id == id && (r.feature.is_none() || r.feature == Some(key)))
        })
    };
    for notice in fix_ask::ask_notices(unmet) {
        let (title, body) =
            fix_ask::ask_words(&notice, &name_of(devices, &notice.device, "Your device"));
        out.push(Tell::Say(Message::new(
            notice.id,
            title,
            body.unwrap_or_default(),
        )));
    }
}

/// A problem on a feature the person tried, with Fix here or Ask.
fn problems(devices: &[DeviceView], out: &mut Vec<Tell>) {
    use crate::core::permissions::health::{FixKind, Side};
    let current: Vec<_> = devices
        .iter()
        .filter(|d| d.trusted && d.feature_transport_ready)
        .flat_map(|d| {
            d.blockers
                .iter()
                .map(|(key, blocker)| (d.id.clone(), *key, blocker.clone()))
        })
        .collect();
    let (post, withdraw) = fix_ask::problems_step(&current);
    out.extend(withdraw.into_iter().map(Tell::Unsay));
    for problem in post {
        let name = name_of(devices, &problem.device, "Your device");
        let subject = match problem.blocker.side {
            Side::Here => "this computer",
            Side::Peer => name.as_str(),
        };
        let message = Message::new(
            problem.id,
            format!(
                "{} can't work: {}",
                fix_ask::feature_title(problem.key),
                problem.blocker.reason.words(subject)
            ),
            "",
        )
        .opens_page(page_of(problem.key), &problem.device);
        let about = [(&problem.device).into(), problem.key.wire().into()];
        out.push(Tell::Say(match problem.blocker.action {
            FixKind::Open | FixKind::Local => message.button("Fix here", "problem-fix", about),
            FixKind::Ask => message.button(format!("Ask {name}"), "problem-ask", about),
            FixKind::None => message,
        }));
    }
}

/// The page a problem or a request is about.
fn page_of(key: crate::device_links::permissions::Key) -> &'static str {
    use crate::device_links::permissions::Key;
    match key {
        Key::Terminals => "terminals",
        Key::Notifications => "notifications",
        Key::Files | Key::Photos => "files",
        Key::Contacts | Key::Calls => "contacts",
        _ => "home",
    }
}

/// Says `kind` for each device that waits now and did not before, and takes it back for those that no longer do.
fn changes(
    waiting: &[String],
    shown: &mut HashSet<String>,
    kind: &str,
    out: &mut Vec<Tell>,
    message: impl Fn(&str, String) -> Message,
) {
    let (fresh, gone) = approval_changes(waiting, shown);
    out.extend(
        fresh
            .iter()
            .map(|device| Tell::Say(message(device, format!("{kind}-{device}")))),
    );
    out.extend(
        gone.iter()
            .map(|device| Tell::Unsay(format!("{kind}-{device}"))),
    );
}

/// Which of the devices waiting now are new, and which of those already told about are gone.
fn approval_changes(waiting: &[String], shown: &mut HashSet<String>) -> (Vec<String>, Vec<String>) {
    let gone: Vec<String> = shown
        .iter()
        .filter(|device| !waiting.contains(device))
        .cloned()
        .collect();
    for device in &gone {
        shown.remove(device);
    }
    let fresh = waiting
        .iter()
        .filter(|device| shown.insert((*device).clone()))
        .cloned()
        .collect();
    (fresh, gone)
}

/// The phone Glide's permission dialog is up for, if it is.
fn glide_waiting(asking: bool, phone: Option<String>) -> Vec<String> {
    phone.filter(|_| asking).into_iter().collect()
}

/// The Bucket questions (a phone asked, the desk has not turned it on) not yet told about: each is returned once.
/// `told` forgets a question once it is gone, so a phone that asks again later is told again.
fn new_bucket_questions(
    offers: &[folders::Offer],
    told: &mut HashSet<String>,
) -> Vec<folders::Offer> {
    told.retain(|device| super::bucket_ask_pending(offers, device));
    offers
        .iter()
        .filter(|offer| offer.bucket)
        .filter(|offer| told.insert(offer.device.clone()))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_approval_notice_is_posted_once_and_withdrawn_when_answered() {
        let mut shown = HashSet::new();
        let waiting = vec!["phone-a".to_string()];
        assert_eq!(
            approval_changes(&waiting, &mut shown),
            (vec!["phone-a".to_string()], vec![])
        );
        assert_eq!(
            approval_changes(&waiting, &mut shown),
            (vec![], vec![]),
            "not again"
        );
        assert_eq!(
            approval_changes(&[], &mut shown),
            (vec![], vec!["phone-a".to_string()])
        );
        assert_eq!(approval_changes(&[], &mut shown), (vec![], vec![]));
    }

    #[test]
    fn the_glide_notice_lives_exactly_as_long_as_the_dialog() {
        let mut shown = HashSet::new();
        let phone = || Some("phone-a".to_string());
        // Glide on but no dialog (the usual case): nothing is posted.
        assert_eq!(
            approval_changes(&glide_waiting(false, phone()), &mut shown),
            (vec![], vec![])
        );
        // The dialog goes up: posted once, however many ticks it takes.
        assert_eq!(
            approval_changes(&glide_waiting(true, phone()), &mut shown),
            (vec!["phone-a".to_string()], vec![])
        );
        assert_eq!(
            approval_changes(&glide_waiting(true, phone()), &mut shown),
            (vec![], vec![])
        );
        // Answered (or Glide switched off while it was up): withdrawn.
        assert_eq!(
            approval_changes(&glide_waiting(false, phone()), &mut shown),
            (vec![], vec!["phone-a".to_string()])
        );
        assert!(glide_waiting(true, None).is_empty());
    }

    fn ask(device: &str, bucket: bool) -> crate::device_links::folders::Offer {
        crate::device_links::folders::Offer {
            device: device.into(),
            id: "bucket".into(),
            name: "Bucket".into(),
            bucket,
        }
    }

    /// A phone asking for a Bucket is told about once; asking again after the
    /// question went away is a new question; a folder offer is not a Bucket.
    #[test]
    fn a_bucket_question_is_notified_once_per_ask() {
        let mut told = HashSet::new();
        let first = new_bucket_questions(&[ask("p1", true), ask("p2", false)], &mut told);
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].device, "p1");
        // Still asked on the next tick: not again.
        assert!(new_bucket_questions(&[ask("p1", true)], &mut told).is_empty());
        // Answered (the offer is gone), then asked again later.
        assert!(new_bucket_questions(&[], &mut told).is_empty());
        assert_eq!(new_bucket_questions(&[ask("p1", true)], &mut told).len(), 1);
    }
}
