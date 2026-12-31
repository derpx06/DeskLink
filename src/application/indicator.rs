//! The session indicator (`impl DesklinkApplication`): the once-a-second poll behind the tray, and behind the messages
//! that need no window (`present::messages::watch`).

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

        let mut watch = messages::watch::Watch::default();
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
                let devices = daemon.devices();
                let around = messages::watch::Around {
                    sessions_shown: app
                        .imp()
                        .tray
                        .borrow()
                        .as_ref()
                        .is_some_and(|tray| tray.hosted())
                        || crate::shell_dbus::extension_active(),
                    online: crate::device_links::daemon::signs::online(),
                };
                for tell in watch.look(&devices, &around) {
                    app.tell(tell);
                }
                // Whether a notification here shows its buttons.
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
                if let Some(tray) = app.imp().tray.borrow().as_ref() {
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
                    let mut lines: Vec<String> = devices
                        .iter()
                        .filter_map(crate::present::session_line)
                        .collect();
                    lines.extend(crate::desk_menu::ask_lines(&devices));
                    tray.update(
                        lines,
                        crate::present::tray::tooltip(&devices),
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
}
