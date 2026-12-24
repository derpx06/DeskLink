//! What the window tells the person (`impl DesklinkWindow`): effects of a
//! device's state, quick actions, app notifications, finished transfers,
//! sticky notices, errors and their details, Wi-Fi offers, links and toasts.
//!
//! Sibling edges: `imp`, `words`.

use super::*;

impl DesklinkWindow {
    /// Starts a shared shell at the desk off the GTK thread (a cold start waits
    /// for the terminal host, up to seconds); `done` runs here once it exists,
    /// `failure` is toasted when it does not.
    pub(super) fn start_desk_terminal(
        &self,
        folder: Option<String>,
        owner: Option<String>,
        failure: &'static str,
        done: impl FnOnce(&Self) + 'static,
    ) {
        let weak = self.downgrade();
        glib::spawn_future_local(async move {
            let result = gtk::gio::spawn_blocking(move || match (folder, owner) {
                (Some(folder), _) => crate::device_links::pty::desk::new_desk_session_in(&folder),
                (None, Some(phone)) => crate::device_links::pty::desk::new_session_for(&phone),
                (None, None) => crate::device_links::pty::desk::new_desk_session(),
            })
            .await
            .unwrap_or_else(|_| Err("the start was interrupted".to_string()));
            let Some(window) = weak.upgrade() else {
                return;
            };
            match result {
                Ok(_) => done(&window),
                Err(error) => {
                    eprintln!("[UI] {failure}: {error}");
                    window.show_feature_toast(failure);
                }
            }
        });
    }

    /// Pairing dialogs, mirrored phone notifications and the error banner.
    ///
    /// Driven by every known device, not by the page on show: a pair request
    /// or a notification from a device not selected must still be seen.
    pub(super) fn mirror_device_side_effects(
        &self,
        daemon: &DaemonHandle,
        devices: &[DeviceView],
        errors_empty: bool,
    ) {
        let imp = self.imp();

        let current_pair_requests = devices
            .iter()
            .filter(|device| matches!(device.status, DeviceStatus::PairRequestedByPeer))
            .map(|device| device.id.clone())
            .collect::<std::collections::HashSet<_>>();
        self.forget_pair_requests(|device_id| current_pair_requests.contains(device_id));
        // A request that ended (accepted on the phone, timed out) or whose code
        // changed takes its dialog with it.
        let stale: Vec<(String, adw::AlertDialog)> = {
            let mut dialogs = imp.pair_dialogs.borrow_mut();
            let ids: Vec<String> = dialogs
                .iter()
                .filter(|(id, (key, _))| {
                    !devices.iter().any(|device| {
                        &device.id == *id
                            && matches!(device.status, DeviceStatus::PairRequestedByPeer)
                            && &device.verification_key == key
                    })
                })
                .map(|(id, _)| id.clone())
                .collect();
            ids.into_iter()
                .filter_map(|id| dialogs.remove(&id).map(|(_, dialog)| (id, dialog)))
                .collect()
        };
        // Requests still open whose code changed: shown again with the new code.
        let mut reopen = std::collections::HashSet::new();
        for (id, dialog) in stale {
            dialog.force_close();
            reopen.insert(id);
        }
        for device in devices
            .iter()
            .filter(|device| matches!(device.status, DeviceStatus::PairRequestedByPeer))
        {
            // The borrow is resolved to a bool before the notification call.
            // Holding a `RefMut` across `send_app_notification` risked a panic
            // if GIO ever pumped the main loop and re-entered this timeout.
            let is_new = imp
                .notified_pair_requests
                .borrow_mut()
                .insert(device.id.clone());
            if is_new {
                let body = device
                    .verification_key
                    .as_ref()
                    .map(|key| format!("Verification code: {}", spaced_code(key)))
                    .unwrap_or_else(|| {
                        "Open DeskLink to accept or reject the request.".to_string()
                    });
                self.send_app_notification(
                    &format!("pair-request-{}", device.id),
                    &crate::application::notice_text::title(&device.name, "Pairing request"),
                    &body,
                );
            }
            // A dismissed dialog stays dismissed until the code changes; the
            // device's overview still offers Pair and Reject.
            if is_new || reopen.contains(&device.id) {
                pairing::present_pair_dialog(self, daemon, device);
            }
        }

        // A lasting state (offline) keeps its banner a while after its last
        // report, so a once-a-cycle error does not make it flicker.
        let banner_settled = imp
            .banner_since
            .get()
            .is_none_or(|since| since.elapsed() >= std::time::Duration::from_secs(10));
        // A standing problem (no WebRTC plugins, nothing can be saved) is
        // asserted again at every poll, so it outlives the banner timer.
        let sticky = self.assert_sticky_notice();
        if !sticky
            && errors_empty
            && banner_settled
            && devices.iter().all(|device| device.last_error.is_none())
        {
            imp.error_banner.set_revealed(false);
        }

        let settings = crate::device_links::config::app_settings();
        let announce = imp.notified_remote_notifications.borrow_mut().pass(
            devices,
            &|id| settings.shows_notifications(id),
            crate::shell_dbus::client_handles("notifications"),
            std::time::Instant::now(),
        );
        // A notification that left the phone's list leaves the desktop's
        // too (NOTIF-2).
        let withdrawn = imp
            .notified_remote_notifications
            .borrow_mut()
            .take_withdrawn();
        if let Some(application) = self.application().filter(|_| !withdrawn.is_empty()) {
            for id in withdrawn {
                application.withdraw_notification(&format!("phone-notification-{id}"));
            }
        }
        // Once per batch, and never blocking the main loop (C2).
        let locked = !announce.is_empty() && crate::desktop_env::locked_for_ui();
        for (device, notification) in announce {
            let unique_id = format!("{}:{}", device.id, notification.id);
            let settings = crate::device_links::config::app_settings();
            // One paragraph, cut, and private text kept off a locked screen.
            let (title, body) = crate::application::notice_text::mirrored(
                &device.name,
                &notification.app_name,
                &notification.title,
                super::notifications::body(notification),
                locked,
                settings.caller_on_lock_screen,
            );
            // In front of the user: a toast (none when it lands in the list being
            // read); otherwise the desktop's own.
            if self.is_active() && self.is_visible() {
                if imp.page_stack.visible_child_name().as_deref() == Some("notifications")
                    && imp.main_stack.visible_child_name().as_deref() == Some("devices")
                    && (!imp.split_view.is_collapsed() || imp.split_view.shows_content())
                    && imp.selected_device_id.borrow().as_deref() == Some(device.id.as_str())
                {
                    continue;
                }
                let toast = adw::Toast::new(&banner_line(&format!("{title} — {body}")));
                toast.set_use_markup(false);
                toast.set_timeout(5);
                toast.set_button_label(Some("View"));
                toast.set_action_name(Some("win.show-page"));
                toast.set_action_target_value(Some(&"notifications".to_variant()));
                self.queue_toast(&toast);
            } else {
                self.send_phone_notification(
                    &format!("phone-notification-{unique_id}"),
                    &title,
                    &body,
                    notification.app_icon.as_deref(),
                );
            }
        }
    }

    pub(super) fn quick_action(&self, action: QuickAction) {
        let Some(daemon) = self.imp().daemon.borrow().clone() else {
            return;
        };
        let Some(id) = self.imp().selected_device_id.borrow().clone() else {
            return;
        };
        let name = daemon
            .devices()
            .into_iter()
            .find(|device| device.id == id)
            .map(|device| device.name)
            .unwrap_or_default();
        let (command, message) = match action {
            QuickAction::Ring => (
                DaemonCommand::SendFindPhone(id),
                format!("Asking {name} to ring"),
            ),
            QuickAction::Lock => (
                DaemonCommand::SendLockRequest(id, true),
                format!("Asking {name} to lock"),
            ),
            QuickAction::Ping => (DaemonCommand::SendPing(id), format!("Nudging {name}")),
            QuickAction::Clipboard => (
                DaemonCommand::SendClipboard(id),
                format!("Sending the clipboard to {name}"),
            ),
        };
        daemon.send(command);
        self.show_feature_toast(&message);
    }

    /// Forgets the pair requests `keep` rejects and takes their notification
    /// down: a request that ended (accepted on the phone, timed out) must not
    /// leave its code in the shade.
    pub(super) fn forget_pair_requests(&self, keep: impl Fn(&String) -> bool) {
        let ended: Vec<String> = {
            let mut notified = self.imp().notified_pair_requests.borrow_mut();
            let ended = notified.iter().filter(|id| !keep(id)).cloned().collect();
            notified.retain(|id| keep(id));
            ended
        };
        if let Some(application) = self.application() {
            for id in ended {
                application.withdraw_notification(&format!("pair-request-{id}"));
            }
        }
    }

    fn send_app_notification(&self, id: &str, title: &str, body: &str) {
        self.send_app_notification_for(id, title, body, None);
    }

    /// A notification that opens the window when clicked, on `page` if one is
    /// named. The default action is explicit: GLib's freedesktop backend
    /// (Plasma, Xfce, MATE, Cinnamon, dunst) offers a click only for one, and
    /// without it clicking a phone's notification did nothing.
    fn send_app_notification_for(&self, id: &str, title: &str, body: &str, page: Option<&str>) {
        let Some(application) = self.application() else {
            return;
        };
        let markup = crate::device_links::asks::body_markup();
        let notification = gio::Notification::new(&crate::application::notice_text::safe(
            title,
            crate::application::notice_text::MAX_TITLE,
            markup,
        ));
        notification.set_body(Some(&crate::application::notice_text::safe(
            body,
            crate::application::notice_text::MAX_BODY,
            markup,
        )));
        notification.set_icon(&gio::ThemedIcon::new("derx06.desklink.com-symbolic"));
        match page {
            Some(page) => crate::application::open_on_click(
                &notification,
                "app.show-page",
                Some(&page.to_variant()),
            ),
            None => crate::application::open_on_click(&notification, "app.show-window", None),
        }
        application.send_notification(Some(id), &notification);
    }

    /// A phone's notification as the desktop's own: opens the Notifications
    /// page; the app's icon when the phone sent one.
    fn send_phone_notification(&self, id: &str, title: &str, body: &str, icon: Option<&str>) {
        let Some(application) = self.application() else {
            return;
        };
        let markup = crate::device_links::asks::body_markup();
        let notification = gio::Notification::new(&crate::application::notice_text::safe(
            title,
            crate::application::notice_text::MAX_TITLE,
            markup,
        ));
        notification.set_body(Some(&crate::application::notice_text::safe(
            body,
            crate::application::notice_text::MAX_BODY,
            markup,
        )));
        match icon.and_then(crate::device_links::app_icons::png) {
            Some(png) => notification.set_icon(&gio::BytesIcon::new(&glib::Bytes::from(&*png))),
            None => notification.set_icon(&gio::ThemedIcon::new("derx06.desklink.com-symbolic")),
        }
        crate::application::open_on_click(
            &notification,
            "app.show-page",
            Some(&"notifications".to_variant()),
        );
        application.send_notification(Some(id), &notification);
    }

    /// [`Self::send_feature_notification`], only when the window is not the
    /// one in front (a toast there is seen).
    pub(super) fn notify_if_unseen(&self, id: &str, title: &str, body: &str) {
        if !self.is_active() {
            self.send_feature_notification(id, title, body);
        }
    }

    pub(super) fn send_feature_notification(&self, id: &str, title: &str, body: &str) {
        let Some(application) = self.application() else {
            return;
        };
        let markup = crate::device_links::asks::body_markup();
        let notification = gio::Notification::new(&crate::application::notice_text::safe(
            title,
            crate::application::notice_text::MAX_TITLE,
            markup,
        ));
        notification.set_body(Some(&crate::application::notice_text::safe(
            body,
            crate::application::notice_text::MAX_BODY,
            markup,
        )));
        notification.set_priority(gio::NotificationPriority::High);
        notification.set_icon(&gio::ThemedIcon::new("derx06.desklink.com-symbolic"));
        crate::application::open_on_click(&notification, "app.show-window", None);
        application.send_notification(Some(id), &notification);
    }

    /// Tells the user how each transfer ended. The Transfers page shows the
    /// ones still moving.
    pub(super) fn follow_transfers(&self, daemon: &DaemonHandle) {
        let finished = daemon.take_finished_transfers();
        if finished.is_empty() {
            return;
        }
        let names: std::collections::HashMap<String, String> = daemon
            .devices()
            .into_iter()
            .map(|device| (device.id, device.name))
            .collect();
        for done in &finished {
            let device = names
                .get(&done.device_id)
                .map_or("your device", String::as_str);
            self.announce_transfer(done, device);
        }
        // "Received here" has a new entry.
        self.imp().snapshots.borrow_mut().remove("files");
    }

    fn announce_transfer(&self, done: &Finished, device: &str) {
        let name = &done.name;
        let (message, notify) = match &done.outcome {
            Outcome::Received(path) => (
                format!("Received {name} from {device}. Saved in {}", saved_in(path)),
                true,
            ),
            Outcome::Sent => (format!("Sent {name} to {device}"), false),
            Outcome::Cancelled => (format!("Cancelled {name}"), false),
            Outcome::Failed(reason) => {
                let what = if done.incoming { "receive" } else { "send" };
                (
                    format!("Could not {what} {name}{}", super::because(reason)),
                    true,
                )
            }
        };
        // Names and reasons come from the peer; toasts read markup by default.
        let toast = adw::Toast::new(&message);
        toast.set_use_markup(false);
        toast.set_timeout(if matches!(done.outcome, Outcome::Received(_)) {
            10
        } else {
            5
        });
        if let Outcome::Received(path) = &done.outcome {
            toast.set_button_label(Some("Show in folder"));
            toast.set_action_name(Some("win.show-download"));
            toast.set_action_target_value(Some(&path.to_string_lossy().to_string().to_variant()));
        } else if let (Outcome::Failed(_), Some(source)) = (&done.outcome, &done.retry) {
            // A send that failed after the last block (the phone could not
            // place the file) can be sent again.
            let target = format!("{}\n{}", done.device_id, source.to_string_lossy());
            offer_retry(&target);
            toast.set_button_label(Some("Try again"));
            toast.set_action_name(Some("win.send-again"));
            toast.set_action_target_value(Some(&target.to_variant()));
        }
        self.queue_toast(&toast);
        if notify {
            self.notify_transfer(done, device);
        }
    }

    /// The desktop's own notice for a finished transfer: the phone and what
    /// happened in the title, "Open" and "Show in folder" for a received file.
    fn notify_transfer(&self, done: &Finished, device: &str) {
        use crate::application::notice_text as text;
        let Some(application) = self.application() else {
            return;
        };
        let markup = crate::device_links::asks::body_markup();
        let (title, body) = match &done.outcome {
            Outcome::Received(path) => text::file_received(device, &done.name, &saved_in(path)),
            Outcome::Failed(reason) => text::file_failed(device, &done.name, reason, done.incoming),
            _ => return,
        };
        let notification =
            crate::application::desk_notification(&text::safe(&title, text::MAX_TITLE, markup));
        notification.set_body(Some(&text::safe(&body, text::MAX_BODY, markup)));
        crate::application::open_on_click(&notification, "app.show-window", None);
        if let Outcome::Received(path) = &done.outcome {
            let target = path.to_string_lossy().to_variant();
            notification.add_button_with_target_value("Open", "app.open-received", Some(&target));
            notification.add_button_with_target_value(
                "Show in folder",
                "app.show-received",
                Some(&target),
            );
        }
        application.send_notification(
            Some(&format!("desklink-transfer-{}", done.id)),
            &notification,
        );
    }

    /// Shows the standing problem, if any, in the banner and keeps it there
    /// (called at every poll). Returns whether the banner shows it. It waits
    /// for another banner to go rather than replace it, and stays hidden once
    /// the person dismissed it.
    pub(super) fn assert_sticky_notice(&self) -> bool {
        let imp = self.imp();
        // A setup problem is a quiet note on Home and Settings, where it can
        // be fixed; the other pages are not its business (Home has the card).
        let on_page = matches!(imp.page.borrow().as_str(), "home" | "settings");
        let notice = crate::platform::sticky_notice()
            .filter(|(id, _, _)| !imp.sticky_dismissed.borrow().contains(id))
            .filter(|_| on_page);
        let showing = imp.sticky_id.borrow().is_some();
        match notice {
            Some((id, words, command)) if showing || !imp.error_banner.is_revealed() => {
                // An AdwBanner has one button: "Copy command" when there is
                // something to install (it also puts the banner away, as the
                // same need stays in Finish setting up), "Dismiss" otherwise.
                let title = match &command {
                    Some(_) => format!("{words} {INSTALL_HINT}"),
                    None => words,
                };
                imp.error_banner.set_title(&title);
                imp.error_banner
                    .set_button_label(Some(if command.is_some() {
                        "Copy command"
                    } else {
                        "Dismiss"
                    }));
                imp.sticky_command.replace(command);
                imp.error_banner.add_css_class("calm");
                imp.error_banner.set_revealed(true);
                imp.sticky_id.replace(Some(id));
                true
            }
            Some(_) => false,
            None => {
                if showing {
                    imp.sticky_id.replace(None);
                    imp.error_banner.remove_css_class("calm");
                    imp.error_banner.set_revealed(false);
                }
                false
            }
        }
    }

    /// The banner button on a standing problem: copies its install command
    /// when it has one, and dismisses it for this run.
    /// `false` when the banner shows an error instead.
    pub(super) fn dismiss_sticky_notice(&self) -> bool {
        let imp = self.imp();
        let Some(id) = imp.sticky_id.replace(None) else {
            return false;
        };
        if let Some(command) = imp.sticky_command.take() {
            self.clipboard().set_text(&command);
            self.show_feature_toast("Command copied");
        }
        imp.sticky_dismissed.borrow_mut().insert(id);
        imp.error_banner.remove_css_class("calm");
        imp.error_banner.set_revealed(false);
        true
    }

    /// Puts a daemon error in words a person can act on: a banner for a
    /// lasting state, a toast (once per half minute) for a passing one. The
    /// raw text stays one click away for bug reports.
    pub(super) fn report_error(&self, raw: &str, connected: bool) {
        let imp = self.imp();
        let (message, lasting) = friendly_error(raw);
        if connected && is_offline_message(&message) {
            debug_log!("[UI] Offline report while a device is connected: {raw}");
            return;
        }
        super::notifications::restore_unsent_reply();
        super::prefs::offers_failed();
        if lasting {
            // An error takes the banner over; a standing problem returns to
            // it once the error's time is up.
            // Details opens what the banner shows: only a lasting error sets it
            // (a toast carries its own raw text as its action's target).
            imp.last_raw_error.replace(raw.to_string());
            imp.sticky_id.replace(None);
            imp.banner_since.set(Some(std::time::Instant::now()));
            imp.error_banner.remove_css_class("calm");
            imp.error_banner.set_title(&message);
            imp.error_banner.set_button_label(Some("Details"));
            imp.error_banner.set_revealed(true);
            return;
        }
        // A click on a phone that does not answer: the optimistic toast that
        // click raised ("Asking X to ring") goes, and the answer is shown
        // again even if the same words were shown a few seconds ago (the
        // person pressed it again because nothing happened).
        let clicked_since = {
            let toast = imp.last_feature_toast.borrow();
            let since_error = imp.last_error_toast.borrow().as_ref().map(|(_, at)| *at);
            toast
                .as_ref()
                .is_some_and(|(_, clicked)| since_error.is_none_or(|error| *clicked > error))
        };
        // Any failure arriving soon after a click retracts what that click claimed.
        dismiss_optimistic(&imp.last_feature_toast, std::time::Instant::now());
        let repeated = imp
            .last_error_toast
            .borrow()
            .as_ref()
            .is_some_and(|(shown, at)| {
                suppress_repeat(shown, at.elapsed(), &message, clicked_since)
            });
        if repeated {
            return;
        }
        imp.last_error_toast
            .replace(Some((message.clone(), std::time::Instant::now())));
        let toast = adw::Toast::new(&message);
        toast.set_use_markup(false);
        toast.set_timeout(10);
        toast.set_button_label(Some("Details"));
        toast.set_action_name(Some("win.error-details"));
        toast.set_action_target_value(Some(&raw.to_variant()));
        self.queue_toast(&toast);
        self.send_app_notification("desklink-error", "DeskLink", &message);
    }

    pub(super) fn show_error_details(&self, raw: &str) {
        if self.visible_dialog().is_some() {
            return;
        }
        let dialog =
            crate::window::ui_kit::alert(Some("Error details"), Some(&friendly_error(raw).0));
        dialog.set_extra_child(Some(
            &gtk::Label::builder()
                .label(raw)
                .selectable(true)
                .wrap(true)
                .wrap_mode(gtk::pango::WrapMode::WordChar)
                .xalign(0.0)
                .css_classes(["monospace", "dl-code-panel"])
                .build(),
        ));
        // Close on the left, the one action (Copy) on the right.
        dialog.add_responses(&[("close", "_Close"), ("copy", "_Copy")]);
        dialog.set_response_appearance("copy", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("close"));
        dialog.set_close_response("close");
        let (window, raw) = (self.downgrade(), raw.to_string());
        dialog.connect_response(Some("copy"), move |_, _| {
            if let Some(window) = window.upgrade() {
                gtk::prelude::WidgetExt::clipboard(&window).set_text(&raw);
                window.show_feature_toast("Copied");
            }
        });
        dialog.present(Some(self));
    }

    /// A Wi-Fi QR code from the phone (F3): its text is already copied;
    /// Join adds the network through NetworkManager.
    pub(super) fn offer_wifi(&self, network: crate::device_links::webrtc::capture::Wifi) {
        // A toast on a window nobody is looking at is lost: say it outside too.
        self.notify_if_unseen(
            "desklink-wifi-scanned",
            &format!("Wi-Fi network “{}” scanned", network.ssid),
            "The Join button is in DeskLink for 15 seconds.",
        );
        let toast = adw::Toast::new(&format!("Wi-Fi network “{}” scanned", network.ssid));
        toast.set_use_markup(false);
        toast.set_timeout(15);
        // The sandbox has no NetworkManager (system bus): there the text is only copied.
        if !crate::device_links::pty::host::in_flatpak() {
            toast.set_button_label(Some("Join"));
        }
        let window = self.downgrade();
        toast.connect_button_clicked(move |_| {
            let (network, window) = (network.clone(), window.clone());
            if let Some(window) = window.upgrade() {
                window.show_feature_toast(&format!(
                    "Joining “{}”. Your device may drop off DeskLink if this computer changes network",
                    network.ssid
                ));
            }
            let ssid = network.ssid.clone();
            let (sender, receiver) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = sender.send(crate::device_links::webrtc::capture::join_wifi(&network));
            });
            glib::timeout_add_local(std::time::Duration::from_millis(200), move || {
                let result = match try_result(&receiver) {
                    Poll::Waiting => return glib::ControlFlow::Continue,
                    Poll::Done(result) => result,
                    // The worker died without answering: there is nothing to wait for.
                    Poll::Gone => Err("NetworkManager did not answer".to_string()),
                };
                if let Some(window) = window.upgrade() {
                    match result {
                        Ok(()) => window.show_feature_toast(&format!("Joined “{ssid}”")),
                        Err(error) => {
                            window.show_feature_toast(&format!("Could not join{}", because(&error)))
                        }
                    }
                }
                glib::ControlFlow::Break
            });
        });
        self.queue_toast(&toast);
    }

    /// A dialog on the hidden window (DeskLink in the tray) is never seen and
    /// the offer lapses: bring the window up first.
    pub(super) fn raise_if_hidden(&self) {
        if !self.is_visible() {
            if let Some(app) = self
                .application()
                .and_downcast::<crate::DesklinkApplication>()
            {
                app.raise_main_window();
            }
        }
    }

    /// A phone wants to open `url`, which is not a web page: asked first, with
    /// the kind named, Cancel as the default, and one question at a time.
    pub(super) fn ask_to_open_link(&self, phone: &str, url: &str) {
        thread_local! {
            static OPEN: std::cell::RefCell<Option<glib::WeakRef<adw::AlertDialog>>> =
                const { std::cell::RefCell::new(None) };
        }
        let already = OPEN.with(|slot| {
            slot.borrow()
                .as_ref()
                .and_then(glib::WeakRef::upgrade)
                .is_some_and(|dialog| dialog.is_mapped())
        });
        if already {
            return;
        }
        let kind = link_kind_words(url);
        let shown: String = url.chars().take(200).collect();
        let dialog =
            crate::window::ui_kit::alert(Some(&format!("Open {kind} from {phone}?")), Some(&shown));
        dialog.add_response("cancel", "_Cancel");
        dialog.add_response("open", "_Open");
        // Accent, but Cancel is the default: Enter never opens a link.
        dialog.set_response_appearance("open", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("cancel"));
        dialog.set_close_response("cancel");
        let url = url.to_string();
        dialog.connect_response(Some("open"), move |_, _| {
            if let Err(error) = crate::device_links::daemon::open_link_now(&url) {
                eprintln!("[UI] {error}");
            }
        });
        OPEN.with(|slot| *slot.borrow_mut() = Some(dialog.downgrade()));
        dialog.present(Some(self));
    }

    /// "Connect to <name>?": a paired device offered another one. Declining is
    /// the default (Enter, Escape and closing all decline); nothing is paired
    /// by the offer, only by this answer and the pinned handshake after it.
    pub(super) fn ask_to_connect(&self, nonce: &str, introducer: &str, name: &str) {
        let (title, body) = connect_words(introducer, name);
        let dialog = crate::window::ui_kit::alert(Some(&title), Some(&body));
        dialog.add_response("decline", "_Decline");
        dialog.add_response("accept", "_Connect");
        dialog.set_response_appearance("accept", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("decline"));
        dialog.set_close_response("decline");
        let (accept_nonce, decline_nonce) = (nonce.to_string(), nonce.to_string());
        let daemon = self.daemon();
        let accept_daemon = daemon.clone();
        dialog.connect_response(Some("accept"), move |_, _| {
            if let Some(daemon) = &accept_daemon {
                daemon.send(DaemonCommand::AcceptIntroduction(accept_nonce.clone()));
            }
        });
        dialog.connect_response(Some("decline"), move |_, _| {
            if let Some(daemon) = &daemon {
                daemon.send(DaemonCommand::DeclineIntroduction(decline_nonce.clone()));
            }
        });
        dialog.present(Some(self));
    }

    /// Saves the note being typed, if any, on the phone's page and on the one
    /// shown without a phone: before the app quits, before another notebook is
    /// shown. False: some text could not be saved, and is still in its editor.
    pub(crate) fn flush_unsaved(&self) -> bool {
        let page = (self.imp().notes.borrow().as_ref()).is_none_or(|page| page.flush());
        // The page shown without a phone keeps its own text: once a phone's page is on show it holds nothing up.
        let solo = (self.imp().solo.borrow().as_ref())
            .is_none_or(|solo| solo.notes.flush() || !solo.notes.on_show());
        page && solo
    }

    /// Adds a toast, but never a backlog: at most [`TOASTS_AT_ONCE`] wait
    /// here (the oldest is dismissed for a new one), and the same words
    /// twice are one toast. A group chat of thirty messages, or Ring pressed
    /// five times, used to queue minutes of stale toasts.
    pub(super) fn queue_toast(&self, toast: &adw::Toast) {
        thread_local! {
            static LIVE: std::cell::RefCell<Vec<glib::WeakRef<adw::Toast>>> = const { std::cell::RefCell::new(Vec::new()) };
        }
        LIVE.with(|live| {
            let mut live = live.borrow_mut();
            live.retain(|toast| toast.upgrade().is_some());
            let titles: Vec<String> = live
                .iter()
                .filter_map(|toast| toast.upgrade())
                .map(|toast| {
                    toast
                        .title()
                        .map(|title| title.to_string())
                        .unwrap_or_default()
                })
                .collect();
            match toast_plan(
                &titles,
                &toast
                    .title()
                    .map(|title| title.to_string())
                    .unwrap_or_default(),
            ) {
                ToastPlan::Skip => return,
                ToastPlan::Dismiss(count) => {
                    for old in live.drain(..count) {
                        if let Some(old) = old.upgrade() {
                            old.dismiss();
                        }
                    }
                }
                ToastPlan::Add => {}
            }
            wrap_long_toast(toast, self.imp().narrow.get(), self.width());
            live.push(toast.downgrade());
            self.imp().toast_overlay.add_toast(toast.clone());
        });
    }

    pub(crate) fn show_feature_toast(&self, message: &str) {
        let toast = adw::Toast::new(message);
        toast.set_use_markup(false);
        toast.set_timeout(toast_seconds(message));
        self.imp()
            .last_feature_toast
            .replace(Some((toast.downgrade(), std::time::Instant::now())));
        self.queue_toast(&toast);
    }
}

/// A toast's title is one line, cut with "…": a failure lost its reason and
/// its fix. Longer words are shown as a label that wraps (the title stays,
/// for the queue's "same words twice" check).
fn wrap_long_toast(toast: &adw::Toast, narrow: bool, window: i32) {
    // The toast is as tall as its words at their natural width, so that width
    // must fit the window: narrower than it, the lines spill out of the pill.
    // Its button and Close need their room beside the words.
    let (fits, width) = match window {
        _ if narrow => (30, 26),
        1..=860 => (46, 40),
        _ => (70, 60),
    };
    let Some(title) = toast.title().filter(|title| title.chars().count() > fits) else {
        return;
    };
    let label = gtk::Label::builder()
        .label(title.as_str())
        .use_markup(toast.uses_markup())
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .max_width_chars(width)
        .xalign(0.0)
        // Clear of the pill's round ends.
        .margin_start(10)
        .margin_top(6)
        .margin_bottom(6)
        .css_classes(["heading"])
        .build();
    toast.set_custom_title(Some(&label));
}

/// How long a feature toast stays: 2 s and 60 ms a character, from 3 to 8 s;
/// one that tells the person what to do next (a sentence with a dash, or an
/// instruction) at least 6 s, so it can be read and acted on.
pub(super) fn toast_seconds(message: &str) -> u32 {
    let ms = 2000 + 60 * message.chars().count() as u32;
    let seconds = ms.div_ceil(1000).clamp(3, 8);
    let words = message.to_lowercase();
    let instruction = message.contains(" — ")
        || [
            "open ", "select ", "check ", "try ", "turn on", "scan ", "pick ", "switch ",
        ]
        .iter()
        .any(|verb| words.contains(verb));
    if instruction {
        seconds.max(6)
    } else {
        seconds
    }
}

/// How long after a feature toast a failing click still takes it down.
const OPTIMISTIC_TOAST_LIFE: std::time::Duration = std::time::Duration::from_secs(6);

/// Takes down the feature toast a click raised, if it is still fresh at `now`.
/// Whether one was dismissed.
pub(super) fn dismiss_optimistic(
    slot: &std::cell::RefCell<Option<(gtk::glib::WeakRef<adw::Toast>, std::time::Instant)>>,
    now: std::time::Instant,
) -> bool {
    let Some((toast, at)) = slot.take() else {
        return false;
    };
    if now.saturating_duration_since(at) >= OPTIMISTIC_TOAST_LIFE {
        return false;
    }
    match toast.upgrade() {
        Some(toast) => {
            toast.dismiss();
            true
        }
        None => false,
    }
}

/// The answer to a click on a phone that does not answer ("Can't reach …").
#[cfg(test)]
pub(super) fn is_unreachable_message(message: &str) -> bool {
    message.starts_with("Can't reach ")
}

/// Whether an error toast with the same words as `shown` (`age` ago) is left
/// out: a repeat within half a minute is, unless the person clicked again
/// since (`clicked_again`: a click's answer is never swallowed).
pub(super) fn suppress_repeat(
    shown: &str,
    age: std::time::Duration,
    message: &str,
    clicked_again: bool,
) -> bool {
    shown == message && age < std::time::Duration::from_secs(30) && !clicked_again
}

/// A toast's words: at most 160 characters (a toast is one or two lines).
fn banner_line(words: &str) -> String {
    match words.char_indices().nth(160) {
        Some((at, _)) => format!("{}…", &words[..at]),
        None => words.to_string(),
    }
}

/// The words of the "Connect to <name>?" question: what was offered, by whom,
/// and what saying yes does and does not do.
pub(super) fn connect_words(introducer: &str, name: &str) -> (String, String) {
    let by = if introducer.is_empty() {
        "A paired device".to_string()
    } else {
        introducer.to_string()
    };
    (
        format!("Connect to {name}?"),
        format!(
            "{by} offered {name}. Connecting pairs this computer with it; \
             it can use only what you then allow."
        ),
    )
}

#[cfg(test)]
mod toast_time_tests {
    use super::toast_seconds;

    #[test]
    fn a_toast_stays_as_long_as_it_takes_to_read() {
        assert_eq!(toast_seconds("Sent"), 3);
        assert_eq!(toast_seconds(&"x".repeat(200)), 8);
        assert!(toast_seconds("That code has expired — scan the new one") >= 6);
        assert!(toast_seconds("Select a device first") >= 6);
    }
}
