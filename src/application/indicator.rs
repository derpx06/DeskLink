//! The session indicator (`impl DesklinkApplication`): the once-a-second
//! poll that turns daemon events into notifications, approvals, held links,
//! Glide and Bucket questions, walk-away locking and transfer notices.
//!
//! Sibling edges: none (the parent's helpers). Outside: `device_links`
//! (`daemon`, `asks`, `config`, `device`, `dnd`, `folders`, `glide`,
//! `transfer_log`, `walk_away`, `webrtc`), `desk_menu`, `tray`, `shell_dbus`,
//! `terminal_previews`, `ticker`, `transfer_notice`, `crate::guard`.

use super::*;

impl DesklinkApplication {
    /// Shows what phones are doing here — in the top bar when a tray host
    /// exists, otherwise as a notification when a session starts — once a
    /// second, from the daemon's device view.
    pub(super) fn start_session_indicator(&self) {
        let app = self.downgrade();
        let actions = crate::tray::TrayActions {
            open: Box::new({
                let app = app.clone();
                move || {
                    if let Some(app) = app.upgrade() {
                        app.activate();
                    }
                }
            }),
            run: Box::new({
                let app = app.clone();
                move |action| {
                    if let Some(app) = app.upgrade() {
                        crate::desk_menu::run(&app, action);
                    }
                }
            }),
        };
        match self.platform().tray.show(actions) {
            Ok(tray) => {
                self.imp().tray.replace(Some(tray));
            }
            Err(error) => eprintln!("[DeskLink] No top-bar indicator: {error}"),
        }

        let mut notified = std::collections::HashSet::<String>::new();
        let mut asked = std::collections::HashSet::<String>::new();
        let mut approving = std::collections::HashSet::<String>::new();
        let mut glide_asking = std::collections::HashSet::<String>::new();
        let mut glide_paused = std::collections::HashSet::<String>::new();
        let mut notices = crate::transfer_notice::Notices::default();
        let mut reminded = std::time::Instant::now();
        crate::ticker::every_tick(move || {
            crate::guard("app tick", glib::ControlFlow::Continue, || {
                let Some(app) = app.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                // Note reminders come due with no window open too (the service
                // starts without one).
                if reminded.elapsed() >= std::time::Duration::from_secs(10) {
                    reminded = std::time::Instant::now();
                    crate::window::tick_reminders();
                }
                let Some(daemon) = app.daemon_handle() else {
                    return glib::ControlFlow::Continue;
                };
                let active: Vec<_> = daemon
                    .devices()
                    .into_iter()
                    .filter_map(|device| session_line(&device).map(|line| (device, line)))
                    .collect();
                let hosted = app
                    .imp()
                    .tray
                    .borrow()
                    .as_ref()
                    .is_some_and(|tray| tray.hosted())
                    || crate::shell_dbus::extension_active();
                if !hosted {
                    for (device, line) in &active {
                        if notified.insert(device.id.clone()) {
                            let notification = crate::application::desk_notification(line);
                            notification.set_body(Some("Open DeskLink to see more."));
                            notification.add_button_with_target_value(
                                "End session",
                                "app.end-sessions",
                                Some(&device.id.to_variant()),
                            );
                            app.send_notification(
                                Some(&format!("session-{}", device.id)),
                                &notification,
                            );
                        }
                    }
                }
                notified.retain(|id| {
                    let on = active.iter().any(|(device, _)| &device.id == id);
                    if !on {
                        // Its button would end a later session.
                        app.withdraw_notification(&format!("session-{id}"));
                    }
                    on
                });
                // A phone that asks for a Bucket is answered with one click
                // on a notification, once per ask (turning it on stays the
                // person's choice).
                for offer in
                    new_bucket_questions(&crate::device_links::folders::offers(), &mut asked)
                {
                    let phone = daemon
                        .devices()
                        .into_iter()
                        .find(|device| device.id == offer.device)
                        .map_or(offer.name.clone(), |device| {
                            crate::peer_words::peer_label(&device.name, &device.device_type)
                        });
                    let notification = crate::application::desk_notification(&format!(
                        "{phone} wants to share a Bucket"
                    ));
                    notification.set_body(Some(
                        "One place for files, pictures, text and links on the device and the computer.",
                    ));
                    notification.add_button_with_target_value(
                        "Turn on",
                        "app.bucket-turn-on",
                        Some(&offer.device.to_variant()),
                    );
                    crate::application::open_on_click(
                        &notification,
                        "app.open-bucket",
                        Some(&offer.device.to_variant()),
                    );
                    app.send_notification(
                        Some(&format!("bucket-ask-{}", offer.device)),
                        &notification,
                    );
                }
                // A phone's screen request waits for an answer in GNOME's own dialog,
                // which says nothing about DeskLink: say where to look, and take
                // the notice down the moment it is answered.
                let waiting = crate::device_links::webrtc::coordinator::phones_awaiting_approval();
                let (to_post, to_withdraw) = approval_changes(&waiting, &mut approving);
                for device in to_post {
                    let phone = daemon
                        .devices()
                        .into_iter()
                        .find(|known| known.id == device)
                        .map_or_else(
                            || "A device".to_string(),
                            |known| crate::peer_words::peer_label(&known.name, &known.device_type),
                        );
                    let notification =
                        gio::Notification::new(&format!("{phone} wants to show this screen"));
                    notification.set_body(Some("Approve it in the window that just opened."));
                    notification.set_priority(gio::NotificationPriority::High);
                    notification.set_icon(&gio::ThemedIcon::new("derx06.desklink.com-symbolic"));
                    // The dialog itself cannot be cancelled from here, but the
                    // request can: ends this phone's sessions and tells it.
                    notification.add_button_with_target_value(
                        "Deny",
                        "app.end-sessions",
                        Some(&device.to_variant()),
                    );
                    app.send_notification(Some(&format!("screen-approve-{device}")), &notification);
                }
                for device in to_withdraw {
                    app.withdraw_notification(&format!("screen-approve-{device}"));
                }
                // A share that could not start: said here as well as on the phone.
                for (device, reason) in
                    crate::device_links::webrtc::coordinator::take_share_failures()
                {
                    let phone = daemon
                        .devices()
                        .into_iter()
                        .find(|known| known.id == device)
                        .map_or_else(
                            || "the device".to_string(),
                            |known| crate::peer_words::peer_label(&known.name, &known.device_type),
                        );
                    let notification = gio::Notification::new(&format!(
                        "This screen could not be shown on {phone}"
                    ));
                    notification.set_body(Some(&reason));
                    notification.set_priority(gio::NotificationPriority::High);
                    notification.set_icon(&gio::ThemedIcon::new("derx06.desklink.com-symbolic"));
                    app.send_notification(Some(&format!("screen-failed-{device}")), &notification);
                }
                // Sound that was playing when the connection was rebuilt: it
                // does not start again by itself, so say so.
                for device in crate::device_links::webrtc::audio_session::take_dropped() {
                    let phone = daemon
                        .devices()
                        .into_iter()
                        .find(|known| known.id == device)
                        .map_or_else(
                            || "the device".to_string(),
                            |known| crate::peer_words::peer_label(&known.name, &known.device_type),
                        );
                    let notification = gio::Notification::new(&format!(
                        "Sound with {phone} stopped when the connection dropped"
                    ));
                    notification.set_body(Some("Turn it on again when you want it."));
                    notification.set_icon(&gio::ThemedIcon::new("derx06.desklink.com-symbolic"));
                    app.send_notification(Some(&format!("sound-dropped-{device}")), &notification);
                }
                // Chrome (or an Electron app) was open when accessibility came
                // on: it cannot report text fields until restarted. Said once.
                if crate::device_links::webrtc::text_focus::take_restart_hint() {
                    let notification =
                        gio::Notification::new("Restart Chrome once for the device keyboard");
                    notification.set_body(Some(
                        "Restart Chrome and apps like VS Code once, and the device's keyboard comes up \
                         for their text fields too.",
                    ));
                    notification.set_icon(&gio::ThemedIcon::new("derx06.desklink.com-symbolic"));
                    app.send_notification(Some("text-focus-restart"), &notification);
                }
                // Glide is about to put GNOME's "Capture Input" dialog up: say
                // so, and take the notice down the moment it is answered.
                let glide = crate::device_links::glide::status();
                let (to_post, to_withdraw) = approval_changes(
                    &glide_waiting(
                        glide.asking,
                        crate::device_links::config::app_settings()
                            .glide
                            .map(|setting| setting.device),
                    ),
                    &mut glide_asking,
                );
                for device in to_post {
                    let phone = daemon
                        .devices()
                        .into_iter()
                        .find(|known| known.id == device)
                        .map_or_else(
                            || "your device".to_string(),
                            |known| crate::peer_words::peer_label(&known.name, &known.device_type),
                        );
                    let notification = gio::Notification::new(&format!(
                        "DeskLink is asking to move your mouse to {phone} (Glide)"
                    ));
                    notification.set_body(Some("Approve it in the window that just opened."));
                    notification.set_priority(gio::NotificationPriority::High);
                    notification.set_icon(&gio::ThemedIcon::new("derx06.desklink.com-symbolic"));
                    app.send_notification(Some(&format!("glide-ask-{device}")), &notification);
                }
                for device in to_withdraw {
                    app.withdraw_notification(&format!("glide-ask-{device}"));
                }
                // Glide ended with the person here and waits for them: said
                // once, withdrawn when it is on again (GL5).
                let (to_post, to_withdraw) = approval_changes(
                    &glide_waiting(
                        glide.paused(),
                        crate::device_links::config::app_settings()
                            .glide
                            .map(|setting| setting.device),
                    ),
                    &mut glide_paused,
                );
                for device in to_post {
                    let notification = gio::Notification::new("Glide paused");
                    notification.set_body(Some(
                        "The desktop ended Glide's permission. Turn it on again from the tray \
                         or the phone's page.",
                    ));
                    notification.set_icon(&gio::ThemedIcon::new("derx06.desklink.com-symbolic"));
                    notification.add_button_with_target_value(
                        "Turn on again",
                        "app.glide-again",
                        None,
                    );
                    app.send_notification(Some(&format!("glide-paused-{device}")), &notification);
                }
                for device in to_withdraw {
                    app.withdraw_notification(&format!("glide-paused-{device}"));
                }
                {
                    let devices = daemon.devices();
                    app.walk_away_step(&devices);
                    app.transfer_notices(&mut notices, &devices);
                    let settings = crate::device_links::config::app_settings();
                    let paired = || devices.iter().filter(|device| device.trusted);
                    if let Some(problem) = crate::device_links::dnd::step(
                        &paired()
                            .filter(|d| settings.shares_dnd_with(&d.id))
                            .map(|d| d.id.clone())
                            .collect(),
                        &paired()
                            .filter(|d| d.feature_transport_ready)
                            .map(|d| d.id.clone())
                            .collect(),
                    ) {
                        let notification =
                            crate::application::desk_notification("Do Not Disturb was not shared");
                        notification.set_body(Some(&problem));
                        app.send_notification(Some("dnd-problem"), &notification);
                    }
                }
                // Asks from a phone (Ask on computer): a notification with
                // Allow and Not now, once per ask, withdrawn when answered.
                if let Some(bus) = app.dbus_connection() {
                    crate::device_links::asks::probe_buttons(&bus);
                }
                // What only this thread sees (the top bar menu, the probe)
                // goes into the health report; a change sends it again.
                if crate::device_links::permissions::health::publish_ui(
                    crate::device_links::permissions::health::UiFacts {
                        extension_off: crate::shell_dbus::extension_possible()
                            && crate::shell_dbus::extension_status()
                                == crate::shell_dbus::ExtensionStatus::Off,
                        probes: crate::platform::generation(),
                    },
                ) {
                    crate::device_links::desk_features::push_settings();
                }
                let (new_asks, gone_asks) = crate::device_links::asks::notices();
                for id in gone_asks {
                    app.withdraw_notification(&id);
                }
                for ask in new_asks {
                    let phone = daemon
                        .devices()
                        .into_iter()
                        .find(|device| device.id == ask.device)
                        .map_or_else(
                            || "Your device".to_string(),
                            |device| {
                                crate::peer_words::peer_label(&device.name, &device.device_type)
                            },
                        );
                    let Some(title) = crate::device_links::asks::prompt(&phone, ask.key) else {
                        continue;
                    };
                    let notification = crate::application::desk_notification(&title);
                    notification.set_body(Some("Allow turns it on. Nothing changes until you do."));
                    notification.set_priority(gio::NotificationPriority::High);
                    for (label, allow) in [("Allow", true), ("Not now", false)] {
                        notification.add_button_with_target_value(
                            label,
                            "app.ask-answer",
                            Some(&(ask.device.as_str(), ask.key, allow).to_variant()),
                        );
                    }
                    crate::application::open_on_click(&notification, "app.show-window", None);
                    app.send_notification(
                        Some(&crate::device_links::asks::notice_id(&ask.device, ask.key)),
                        &notification,
                    );
                }
                app.fix_notices(&daemon.devices());
                if let Some(tray) = app.imp().tray.borrow().as_ref() {
                    let devices = daemon.devices();
                    let hand_off = crate::device_links::desk_features::handoff_possible();
                    let menu = crate::desk_menu::entries(
                        &devices,
                        &crate::device_links::config::app_settings(),
                        &crate::device_links::transfer_log::recent(),
                        hand_off,
                    );
                    let icon = crate::desk_menu::tray_icon(&devices);
                    // A waiting ask is a line too: the indicator asks for
                    // attention (the badge) while the window is closed.
                    let mut lines: Vec<String> = active.into_iter().map(|(_, line)| line).collect();
                    lines.extend(crate::desk_menu::ask_lines(&devices));
                    tray.update(
                        lines,
                        crate::desk_menu::tooltip(&devices),
                        menu,
                        icon,
                        // DeskLink's own extension is in the top bar already.
                        crate::shell_dbus::extension_active(),
                    );
                }
                glib::ControlFlow::Continue
            })
        });
    }

    /// Fix requests (`desklink.fix.request`) and problems as notifications
    /// (`docs/HEALTH.md` section 6): a request from a phone with Fix and Not
    /// now; what this computer asked, "Waiting" replaced by the answer; a
    /// problem on a feature the person tried, with Fix here or Ask.
    fn fix_notices(&self, devices: &[crate::device_links::device::DeviceView]) {
        use crate::device_links::fix_ask;
        let name_of = |id: &str| {
            devices.iter().find(|d| d.id == id).map_or_else(
                || "Your device".to_string(),
                |d| crate::peer_words::peer_label(&d.name, &d.device_type),
            )
        };
        let (new, gone) = fix_ask::prompt_notices();
        for id in gone {
            self.withdraw_notification(&id);
        }
        for prompt in new {
            let notification = crate::application::desk_notification(&format!(
                "{} asks to {}",
                name_of(&prompt.device),
                prompt.fix.words()
            ));
            notification.set_body(Some(if prompt.fix.sensitive() {
                "You confirm this in DeskLink. Nothing changes until you do."
            } else {
                "Fix opens the right place. Nothing changes until you do."
            }));
            notification.set_priority(gio::NotificationPriority::High);
            for (label, accept) in [("Fix", true), ("Not now", false)] {
                notification.add_button_with_target_value(
                    label,
                    "app.fix-answer",
                    Some(
                        &(
                            prompt.device.as_str(),
                            prompt.key.wire(),
                            prompt.id.as_str(),
                            accept,
                        )
                            .to_variant(),
                    ),
                );
            }
            crate::application::open_on_click(
                &notification,
                "app.show-page",
                Some(&page_of(prompt.key).to_variant()),
            );
            self.send_notification(
                Some(&fix_ask::prompt_id(&prompt.device, prompt.key, &prompt.id)),
                &notification,
            );
        }
        let unmet = |device: &str, key, id: &str| {
            devices.iter().find(|d| d.id == device).is_none_or(|d| {
                d.peer_req
                    .iter()
                    .any(|r| r.id == id && (r.feature.is_none() || r.feature == Some(key)))
            })
        };
        for notice in fix_ask::ask_notices(unmet) {
            let (title, body) = fix_ask::ask_words(&notice, &name_of(&notice.device));
            let notification = crate::application::desk_notification(&title);
            // GIO refuses a null body (a critical in the log): leave it unset.
            if let Some(body) = body {
                notification.set_body(Some(&body));
            }
            self.send_notification(Some(&notice.id), &notification);
        }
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
        for id in withdraw {
            self.withdraw_notification(&id);
        }
        for problem in post {
            use crate::core::permissions::health::{FixKind, Side};
            let name = name_of(&problem.device);
            let subject = match problem.blocker.side {
                Side::Here => "this computer",
                Side::Peer => name.as_str(),
            };
            let notification = crate::application::desk_notification(&format!(
                "{} can't work: {}",
                fix_ask::feature_title(problem.key),
                problem.blocker.reason.words(subject)
            ));
            let target = (problem.device.as_str(), problem.key.wire()).to_variant();
            match problem.blocker.action {
                FixKind::Open | FixKind::Local => {
                    notification.add_button_with_target_value(
                        "Fix here",
                        "app.problem-fix",
                        Some(&target),
                    );
                }
                FixKind::Ask => {
                    notification.add_button_with_target_value(
                        &format!("Ask {}", name),
                        "app.problem-ask",
                        Some(&target),
                    );
                }
                FixKind::None => {}
            }
            crate::application::open_on_click(
                &notification,
                "app.show-page",
                Some(&page_of(problem.key).to_variant()),
            );
            self.send_notification(Some(&problem.id), &notification);
        }
    }

    /// Walk-away lock: the look at every phone, and what it asks for (a
    /// warning with Cancel, then the lock). See `walk_away`.
    fn walk_away_step(&self, devices: &[crate::device_links::device::DeviceView]) {
        use crate::device_links::walk_away::{network_is_up, observe, Seen, Step};
        let settings = crate::device_links::config::app_settings();
        for device in devices.iter().filter(|device| device.trusted) {
            let seen = Seen::of(
                device,
                settings.locks_when_away(&device.id),
                crate::device_links::webrtc::coordinator::is_dozing(&device.id),
                network_is_up(gio::NetworkMonitor::default().connectivity()),
            );
            let id = format!("walk-away-{}", device.id);
            match observe(&device.id, seen) {
                Some(Step::Warn) => {
                    let notification = crate::application::desk_notification(
                        "Locking this computer in 10 seconds",
                    );
                    notification.set_body(Some(&format!(
                        "{} has been out of reach. Cancel to stay unlocked.",
                        glib::markup_escape_text(&device.name)
                    )));
                    notification.set_priority(gio::NotificationPriority::Urgent);
                    notification.add_button_with_target_value(
                        "Cancel",
                        "app.walk-away-cancel",
                        Some(&device.id.to_variant()),
                    );
                    self.send_notification(Some(&id), &notification);
                }
                Some(Step::ClearWarning) => self.withdraw_notification(&id),
                Some(Step::Lock) => {
                    self.withdraw_notification(&id);
                    // D-Bus with a timeout: not on the main loop.
                    let _ = std::thread::Builder::new()
                        .name("desklink-walk-away".into())
                        .spawn(crate::device_links::daemon::packet_handler::lock_desktop);
                }
                None => {}
            }
        }
    }

    /// The "DeskLink" notification for files moving (see `transfer_notice`):
    /// progress while they move, how they ended after.
    fn transfer_notices(
        &self,
        notices: &mut crate::transfer_notice::Notices,
        devices: &[crate::device_links::device::DeviceView],
    ) {
        use crate::device_links::webrtc::transfer_board as board;
        use crate::transfer_notice::Action;
        // Together, under one lock; the Bucket's own sync is not here (its
        // module announces it).
        let (rows, news, seen) = board::snapshot(notices.seen());
        notices.set_seen(seen);
        notices.set_lanes(board::lanes());
        let name_of = |id: &str| {
            devices.iter().find(|device| device.id == id).map_or_else(
                || "your device".to_string(),
                |device| crate::peer_words::peer_label(&device.name, &device.device_type),
            )
        };
        let actions = notices.look(std::time::Instant::now(), &rows, &news, &name_of, &|id| {
            board::note(id)
        });
        // Do Not Disturb on: the desktop keeps banners back, and a progress
        // line every few seconds is not worth interrupting for.
        let quiet = crate::device_links::dnd::desk_state() == Some(true);
        for action in actions {
            match action {
                Action::Progress { device, body } if !quiet => {
                    let notification = gio::Notification::new("DeskLink");
                    notification.set_body(Some(&body));
                    notification.set_priority(gio::NotificationPriority::Low);
                    notification.set_icon(&gio::ThemedIcon::new("derx06.desklink.com-symbolic"));
                    notification.add_button_with_target_value(
                        "Cancel",
                        "app.cancel-transfers",
                        Some(&device.to_variant()),
                    );
                    crate::application::open_on_click(
                        &notification,
                        "app.open-bucket",
                        Some(&device.to_variant()),
                    );
                    self.send_notification(Some(&format!("transfers-{device}")), &notification);
                }
                Action::Progress { .. } => {}
                Action::Ended { .. } if quiet => {}
                Action::Ended {
                    device,
                    title,
                    path,
                } => {
                    let notification = gio::Notification::new("DeskLink");
                    notification.set_body(Some(&title));
                    notification.set_icon(&gio::ThemedIcon::new("derx06.desklink.com-symbolic"));
                    crate::application::open_on_click(
                        &notification,
                        "app.open-bucket",
                        Some(&device.to_variant()),
                    );
                    if let Some(path) = path {
                        let target = path.to_string_lossy().to_variant();
                        notification.add_button_with_target_value(
                            "Open",
                            "app.open-received",
                            Some(&target),
                        );
                        notification.add_button_with_target_value(
                            "Show in folder",
                            "app.show-received",
                            Some(&target),
                        );
                    }
                    self.send_notification(Some(&format!("transfers-{device}")), &notification);
                }
                Action::Clear { device } => {
                    self.withdraw_notification(&format!("transfers-{device}"));
                }
            }
        }
    }
}

/// The page a notification's click opens for a feature.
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
