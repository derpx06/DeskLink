//! The application's actions (`impl DesklinkApplication`): the GActions and
//! their accelerators, opening received files, the resume and network
//! watchers, the crash report, and the History, About, Preferences and
//! Shortcuts windows.
//!
//! Sibling edges: none (the parent's imp and helpers). Outside: `window`
//! (history, preferences), `about`, `send_to`, `device_links` (`daemon`,
//! `folders`, `logind`, `walk_away`, `webrtc`, `transfer_log`).

use super::*;

impl DesklinkApplication {
    pub(super) fn setup_gactions(&self) {
        let quit_action = gio::ActionEntry::builder("quit")
            .activate(move |app: &Self, _, _| app.quit())
            .build();
        let about_action = gio::ActionEntry::builder("about")
            .activate(move |app: &Self, _, _| app.show_about())
            .build();
        let preferences_action = gio::ActionEntry::builder("preferences")
            .activate(move |app: &Self, _, _| app.show_preferences())
            .build();
        let shortcuts_action = gio::ActionEntry::builder("shortcuts")
            .activate(move |app: &Self, _, _| app.show_shortcuts())
            .build();
        // Target: a device id, or "" for every device. Used by the session
        // notification's button and the tray menu.
        let end_sessions_action = gio::ActionEntry::builder("end-sessions")
            .parameter_type(Some(glib::VariantTy::STRING))
            .activate(move |app: &Self, _, target| {
                let id = target
                    .and_then(|target| target.get::<String>())
                    .filter(|id| !id.is_empty());
                let everything = id.is_none();
                if let Some(daemon) = app.daemon_handle() {
                    daemon.send(crate::device_links::daemon::DaemonCommand::EndPhoneSessions(id));
                }
                // "End everything" also ends the terminals: asked first, since
                // it is the one thing here that costs work.
                if everything {
                    let running = crate::device_links::pty::remote::running_terminals();
                    if running > 0 {
                        app.confirm_end_terminals(running, true);
                    }
                }
            })
            .build();
        let end_terminals_action = gio::ActionEntry::builder("end-all-terminals")
            .activate(move |app: &Self, _, _| {
                let running = crate::device_links::pty::remote::running_terminals();
                if running > 0 {
                    app.confirm_end_terminals(running, false);
                }
            })
            .build();
        // Lock this computer and offer the newest terminal to the phones:
        // the tray, the top-bar menu and the overview.
        let lock_hand_off_action = gio::ActionEntry::builder("lock-hand-off")
            .activate(move |app: &Self, _, _| {
                if let Some(daemon) = app.daemon_handle() {
                    daemon.send(crate::device_links::daemon::DaemonCommand::LockAndHandOff);
                }
            })
            .build();
        // A phone's Bucket page (the sync notification, the tray, the top bar).
        let open_bucket_action = gio::ActionEntry::builder("open-bucket")
            .parameter_type(Some(glib::VariantTy::STRING))
            .activate(move |app: &Self, _, target| {
                let window = app.main_window();
                super::present_window(&window);
                if let Some(device) = target.and_then(|target| target.get::<String>()) {
                    window.show_device(&device);
                }
                window.show_page("files");
            })
            .build();
        // "Turn on" on the notification that says a phone asked for a Bucket.
        let turn_on_bucket_action = gio::ActionEntry::builder("bucket-turn-on")
            .parameter_type(Some(glib::VariantTy::STRING))
            .activate(move |app: &Self, _, target| {
                if let Some(device) = target.and_then(|target| target.get::<String>()) {
                    // Any process on the session bus can activate this: it
                    // only answers an ask the phone actually made.
                    if !bucket_ask_pending(&crate::device_links::folders::offers(), &device) {
                        return;
                    }
                    crate::window::folder_queued(crate::device_links::folders::turn_on_bucket(
                        &device,
                    ));
                    app.withdraw_notification(&format!("bucket-ask-{device}"));
                }
            })
            .build();
        // "Cancel" on the walk-away warning. It only ever keeps the computer
        // unlocked for one absence; nothing outward.
        let walk_away_cancel_action = gio::ActionEntry::builder("walk-away-cancel")
            .parameter_type(Some(glib::VariantTy::STRING))
            .activate(move |app: &Self, _, target| {
                if let Some(device) = target.and_then(|target| target.get::<String>()) {
                    crate::device_links::walk_away::cancel(&device);
                    app.withdraw_notification(&format!("walk-away-{device}"));
                }
            })
            .build();
        // "Cancel" on the file transfer notification: every transfer with that
        // phone that is running or waiting (never the Bucket's own sync).
        let cancel_transfers_action = gio::ActionEntry::builder("cancel-transfers")
            .parameter_type(Some(glib::VariantTy::STRING))
            .activate(move |app: &Self, _, target| {
                let (Some(device), Some(daemon)) = (
                    target.and_then(|target| target.get::<String>()),
                    app.daemon_handle(),
                ) else {
                    return;
                };
                for row in crate::device_links::webrtc::transfer_board::rows() {
                    if row.device_id == device {
                        daemon.send(crate::device_links::daemon::DaemonCommand::CancelTransfer(
                            device.clone(),
                            row.id,
                        ));
                    }
                }
            })
            .build();
        // "Open" and "Show in Files" on a received file's notification. Any
        // process on the session bus can activate them, so only a file that is
        // in the received history opens.
        let open_received_action = gio::ActionEntry::builder("open-received")
            .parameter_type(Some(glib::VariantTy::STRING))
            .activate(move |app: &Self, _, target| {
                if let Some(path) = target.and_then(|target| target.get::<String>()) {
                    app.open_received(&path, false);
                }
            })
            .build();
        let show_received_action = gio::ActionEntry::builder("show-received")
            .parameter_type(Some(glib::VariantTy::STRING))
            .activate(move |app: &Self, _, target| {
                if let Some(path) = target.and_then(|target| target.get::<String>()) {
                    app.open_received(&path, true);
                }
            })
            .build();
        // The "closed to the background" notification's click: with no tray
        // to reopen from, the notification is the way back.
        let show_window_action = gio::ActionEntry::builder("show-window")
            .activate(move |app: &Self, _, _| super::present_window(&app.main_window()))
            .build();
        // A notification's click: the window, on the page it is about.
        let show_page_action = gio::ActionEntry::builder("show-page")
            .parameter_type(Some(glib::VariantTy::STRING))
            .activate(move |app: &Self, _, target| {
                let window = app.main_window();
                super::present_window(&window);
                if let Some(page) = target.and_then(|target| target.get::<String>()) {
                    window.show_page(&page);
                }
            })
            .build();
        // A note reminder's notification: its buttons and its click.
        let note_open_action = gio::ActionEntry::builder("note-open")
            .parameter_type(Some(glib::VariantTy::STRING))
            .activate(move |app: &Self, _, target| {
                let window = app.main_window();
                super::present_window(&window);
                if let Some(id) = target.and_then(|target| target.get::<String>()) {
                    window.open_note(&id);
                }
            })
            .build();
        let note_snooze_action = gio::ActionEntry::builder("note-snooze")
            .parameter_type(Some(glib::VariantTy::STRING))
            .activate(move |app: &Self, _, target| {
                if let Some(id) = target.and_then(|target| target.get::<String>()) {
                    crate::window::snooze_note_reminder(&id, 10);
                    app.main_window().refresh_soon();
                }
            })
            .build();
        let history_action = gio::ActionEntry::builder("history")
            .activate(move |app: &Self, _, _| app.show_history())
            .build();
        // (device, action, number): a call button in a notification. Answer,
        // decline, end and the like go straight to the phone; a *dial* never
        // does: anything on the session bus can activate this action, so
        // starting a call is asked first, in the window, like every other dial.
        let call_action = gio::ActionEntry::builder("call")
            .parameter_type(Some(glib::VariantTy::new("(sss)").expect("valid type")))
            .activate(move |app: &Self, _, target| {
                let Some((device, action, number)) =
                    target.and_then(|target| target.get::<(String, String, String)>())
                else {
                    return;
                };
                match call_action_kind(&action) {
                    CallAction::Dial => app.dial_with(&number, &device),
                    CallAction::Message => app.message_with(&number, &device),
                    CallAction::OnTheCall => {
                        if let Some(daemon) = app.daemon_handle() {
                            daemon.send(crate::device_links::daemon::DaemonCommand::Telephony(
                                device, action, None,
                            ));
                        }
                    }
                    CallAction::Refused => {}
                }
            })
            .build();
        // A number from outside (`tel:` links, `desklink --dial`): asked
        // first, in the window.
        let dial_action = gio::ActionEntry::builder("dial")
            .parameter_type(Some(glib::VariantTy::STRING))
            .activate(move |app: &Self, _, target| {
                if let Some(number) = target.and_then(|target| target.get::<String>()) {
                    app.dial(&number);
                }
            })
            .build();
        // "Open" on the held-links notification: (device, url). Any process
        // on the session bus can activate it, so only a link that phone sent
        // and that is still held opens.
        let open_held_link_action = gio::ActionEntry::builder("open-held-link")
            .parameter_type(Some(glib::VariantTy::new("(ss)").expect("valid type")))
            .activate(move |app: &Self, _, target| {
                let Some((device, url)) =
                    target.and_then(|target| target.get::<(String, String)>())
                else {
                    return;
                };
                if crate::device_links::daemon::take_held_link(&device, &url) {
                    if let Err(error) = crate::device_links::daemon::open_link_now(&url) {
                        eprintln!("[DeskLink] {error}");
                    }
                    app.show_held_links(&device);
                }
            })
            .build();
        // Allow / Not now on a phone's ask (Ask on computer): the one way
        // the asked setting is turned on, from the person's click here.
        let ask_answer_action = gio::ActionEntry::builder("ask-answer")
            .parameter_type(Some(glib::VariantTy::new("(ssb)").expect("valid type")))
            .activate(move |app: &Self, _, target| {
                if let Some((device, key, allow)) =
                    target.and_then(|target| target.get::<(String, String, bool)>())
                {
                    app.answer_ask(&device, &key, allow);
                }
            })
            .build();
        // Fix / Not now on a phone's fix request, and the buttons of a
        // problem notification.
        let fix_answer_action = gio::ActionEntry::builder("fix-answer")
            .parameter_type(Some(glib::VariantTy::new("(sssb)").expect("valid type")))
            .activate(move |app: &Self, _, target| {
                if let Some((device, key, id, accept)) =
                    target.and_then(|target| target.get::<(String, String, String, bool)>())
                {
                    app.answer_fix(&device, &key, &id, accept);
                }
            })
            .build();
        let problem_fix_action = gio::ActionEntry::builder("problem-fix")
            .parameter_type(Some(glib::VariantTy::new("(ss)").expect("valid type")))
            .activate(move |app: &Self, _, target| {
                if let Some((device, key)) =
                    target.and_then(|target| target.get::<(String, String)>())
                {
                    app.problem_fix(&device, &key);
                }
            })
            .build();
        let problem_ask_action = gio::ActionEntry::builder("problem-ask")
            .parameter_type(Some(glib::VariantTy::new("(ss)").expect("valid type")))
            .activate(move |app: &Self, _, target| {
                if let Some((device, key)) =
                    target.and_then(|target| target.get::<(String, String)>())
                {
                    app.problem_ask(&device, &key);
                }
            })
            .build();
        let glide_again_action = gio::ActionEntry::builder("glide-again")
            .activate(|_: &Self, _, _| crate::device_links::glide::ask_again())
            .build();
        let stop_ring_action = gio::ActionEntry::builder("stop-ring")
            .activate(|_: &Self, _, _| crate::device_links::daemon::packet_handler::stop_ring())
            .build();
        crate::send_to::add_action(self);
        crate::send_to::add_bucket_action(self);
        crate::send_to::add_direct_actions(self);
        self.add_action_entries([
            quit_action,
            about_action,
            preferences_action,
            shortcuts_action,
            end_sessions_action,
            end_terminals_action,
            lock_hand_off_action,
            history_action,
            show_window_action,
            show_page_action,
            note_open_action,
            note_snooze_action,
            open_bucket_action,
            turn_on_bucket_action,
            walk_away_cancel_action,
            cancel_transfers_action,
            open_received_action,
            show_received_action,
            call_action,
            dial_action,
            open_held_link_action,
            ask_answer_action,
            fix_answer_action,
            problem_fix_action,
            problem_ask_action,
            glide_again_action,
            stop_ring_action,
        ]);
    }
}

impl DesklinkApplication {
    /// Opens a received file, or the folder it is in: only one the received
    /// history knows.
    fn open_received(&self, path: &str, show_folder: bool) {
        let path = std::path::PathBuf::from(path);
        let known = crate::device_links::transfer_log::recent()
            .iter()
            .any(|file| file.path == path);
        if !known {
            return;
        }
        let window = self.active_window();
        // A file that was moved or deleted since the notification came: say so, do not do nothing.
        if !path.exists() {
            // A closed window is only hidden: a toast in it would be seen by nobody.
            if let Some(window) = window
                .filter(|window| window.is_active())
                .and_then(|w| w.downcast::<crate::window::DesklinkWindow>().ok())
            {
                window.show_feature_toast("That file is no longer there");
            } else {
                let notice = gio::Notification::new("That file is no longer there");
                notice.set_body(Some("It was moved or deleted after it arrived."));
                self.send_notification(Some("received-gone"), &notice);
            }
            return;
        }
        let launcher = gtk::FileLauncher::new(Some(&gio::File::for_path(&path)));
        if show_folder {
            launcher.open_containing_folder(
                window.as_ref(),
                gio::Cancellable::NONE,
                crate::window::launched(window.clone(), "the folder"),
            );
        } else {
            launcher.launch(
                window.as_ref(),
                gio::Cancellable::NONE,
                crate::window::launched(window.clone(), "the file"),
            );
        }
    }

    /// A resume from sleep is a sign of the network changing under the
    /// links: after the network has had two seconds to come back, the same
    /// recovery runs as for a network change.
    pub(super) fn watch_resume(&self) {
        let app = self.downgrade();
        self.platform().lock.watch_resume(Box::new(move || {
            let app = app.clone();
            // At once, not after the network had its two seconds: the first
            // click after a wake must not trust clocks that stood still.
            if let Some(daemon) = app.upgrade().and_then(|app| app.daemon_handle()) {
                daemon.send(crate::device_links::daemon::DaemonCommand::Resumed);
            }
            glib::timeout_add_seconds_local_once(2, move || {
                if let Some(daemon) = app.upgrade().and_then(|app| app.daemon_handle()) {
                    daemon.send(crate::device_links::daemon::DaemonCommand::NetworkChanged);
                }
            });
        }));
    }

    /// Tells the daemon whenever the OS says the network changed (debounced:
    /// one switch fires several signals); it acts only on a real change.
    pub(super) fn watch_network(&self) {
        let pending: std::rc::Rc<std::cell::Cell<Option<glib::SourceId>>> = Default::default();
        let app = self.downgrade();
        gio::NetworkMonitor::default().connect_network_changed(move |_, _| {
            if let Some(source) = pending.take() {
                source.remove();
            }
            let app = app.clone();
            let pending_inner = pending.clone();
            pending.set(Some(glib::timeout_add_seconds_local_once(2, move || {
                pending_inner.set(None);
                // The daemon decides whether it touched a phone's link.
                if let Some(daemon) = app.upgrade().and_then(|app| app.daemon_handle()) {
                    daemon.send(crate::device_links::daemon::DaemonCommand::NetworkMaybeChanged);
                }
            })));
        });
    }

    /// Mentions a crash report written since the last start, once.
    pub(super) fn report_previous_crash(&self) {
        let Some(dir) = crate::crash_dir() else {
            return;
        };
        if !self.is_registered() || !take_unreported_crash(&dir) {
            return;
        }
        let notification = crate::application::desk_notification("DeskLink stopped unexpectedly");
        notification.set_body(Some(&format!(
            "A crash report was saved in {}. Attaching it to a bug report helps fix this.",
            dir.display()
        )));
        self.send_notification(Some("crash-report"), &notification);
    }

    /// Connection History, a dialog (Settings -> Advanced opens the same).
    fn show_history(&self) {
        let window = self.main_window();
        super::present_window(&window);
        if window.visible_dialog().is_some() {
            return;
        }
        crate::window::history::show_dialog(&window, &self.device_types(), None);
    }

    fn show_about(&self) {
        let Some(window) = self.window_for_dialog() else {
            return;
        };
        crate::about::present(&window, self.daemon_handle().as_ref());
    }

    /// The Settings page, or the computer-wide part as a dialog while no
    /// phone is paired.
    fn show_preferences(&self) {
        let window = self.main_window();
        super::present_window(&window);
        if window.show_page("settings") || window.visible_dialog().is_some() {
            return;
        }
        if let Some(daemon) = self.daemon_handle() {
            crate::window::prefs::show_dialog(&window, &daemon);
        }
    }

    /// The stock shortcuts dialog from `shortcuts-dialog.ui` where libadwaita
    /// has one (1.8); before that, the same shortcuts in a plain list.
    fn show_shortcuts(&self) {
        let Some(parent) = self.window_for_dialog() else {
            return;
        };
        // Debug builds can force the list (`DESKLINK_DEBUG_OLD_SHORTCUTS=1`) to see it
        // on a libadwaita that has the stock dialog.
        let stock = adw::minor_version() >= 8
            && !(cfg!(debug_assertions)
                && std::env::var_os("DESKLINK_DEBUG_OLD_SHORTCUTS").is_some());
        if stock {
            let builder = gtk::Builder::new();
            match builder.add_from_resource("/derx06/desklink/com/shortcuts-dialog.ui") {
                Ok(()) => {
                    if let Some(dialog) = builder.object::<adw::Dialog>("shortcuts_dialog") {
                        dialog.present(Some(&parent));
                        return;
                    }
                }
                Err(error) => eprintln!("[UI] No shortcuts dialog: {error}"),
            }
        }
        // The same file the stock dialog loads: one list, two presentations.
        let xml = gio::resources_lookup_data(
            "/derx06/desklink/com/shortcuts-dialog.ui",
            gio::ResourceLookupFlags::NONE,
        )
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default();
        let page = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(18)
            .build();
        for section in super::shortcuts::sections(&xml) {
            let list = gtk::ListBox::builder()
                .selection_mode(gtk::SelectionMode::None)
                .css_classes(["boxed-list"])
                .build();
            for item in section.items {
                // Plain text: a row title is markup, and the "&" in
                // "Notes & clipboard" left it blank.
                let row = adw::ActionRow::builder()
                    .title(glib::markup_escape_text(&item.title))
                    .subtitle(
                        item.subtitle
                            .as_deref()
                            .map(glib::markup_escape_text)
                            .unwrap_or_default(),
                    )
                    .build();
                row.add_suffix(
                    &gtk::Label::builder()
                        .label(&item.keys)
                        .valign(gtk::Align::Center)
                        .css_classes(["dim-label", "monospace"])
                        .build(),
                );
                list.append(&row);
            }
            page.append(
                &gtk::Label::builder()
                    .label(&section.title)
                    .xalign(0.0)
                    .css_classes(["heading"])
                    .build(),
            );
            page.append(&list);
        }
        let content = adw::Clamp::builder()
            .child(
                &gtk::ScrolledWindow::builder()
                    .hscrollbar_policy(gtk::PolicyType::Never)
                    .propagate_natural_height(true)
                    .child(&page)
                    .build(),
            )
            .margin_top(12)
            .margin_bottom(24)
            .margin_start(12)
            .margin_end(12)
            .build();
        adw::Dialog::builder()
            .title("Keyboard shortcuts")
            .content_width(420)
            .child(&with_header(&content))
            .build()
            .present(Some(&parent));
    }
}

impl DesklinkApplication {
    /// Asks before ending `running` terminals and the host that keeps them.
    fn confirm_end_terminals(&self, running: usize, everything: bool) {
        let window = self.main_window();
        super::present_window(&window);
        let heading = if everything {
            "End everything?"
        } else {
            "End all terminals?"
        };
        let body = format!(
            "{} running. Ending them closes every program in them.",
            match running {
                1 => "1 terminal is".to_string(),
                n => format!("{n} terminals are"),
            }
        );
        let dialog = adw::AlertDialog::new(Some(heading), Some(&body));
        dialog.add_response("cancel", "Cancel");
        dialog.add_response("end", "End all terminals");
        dialog.set_response_appearance("end", adw::ResponseAppearance::Destructive);
        dialog.set_default_response(Some("cancel"));
        dialog.set_close_response("cancel");
        let app = self.downgrade();
        dialog.connect_response(None, move |_, response| {
            if response == "end" {
                crate::device_links::pty::remote::end_all();
                if let Some(app) = app.upgrade() {
                    app.withdraw_notification("terminals-running");
                }
            }
        });
        dialog.present(Some(&window));
    }
}
