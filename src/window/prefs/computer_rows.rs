//! The computer-wide rows: sound, forwarding, calls, clipboard, downloads,
//! history, the system check, logs, about, keep awake, start at login, the top
//! bar, appearance, the relay line and the session password.
//!
//! Sibling edges: none (the parent's icon and markup helpers). Outside:
//! `config`, `shell_dbus` (the extension), `session_lock`, `relay_link`,
//! `platform`, `window` (history, system check, toasts).

use super::*;

/// Notifications to Phone (C1): this computer's notifications on the
/// phones, off by default and only from the apps ticked here (the apps seen
/// since DeskLink started, and those already chosen).
pub(super) fn add_forward_rows(
    group: &adw::PreferencesGroup,
    daemon: &DaemonHandle,
    settings: &AppSettings,
) {
    let on = switch_row(daemon, settings, None, "forward");
    let shown = on.is_sensitive() && settings.forward_notifications;
    group.add(&on);
    if !shown {
        return;
    }
    let mut apps = crate::device_links::desk_notifications::seen_apps();
    for key in &settings.forward_apps {
        apps.entry(key.clone()).or_insert_with(|| key.clone());
    }
    if apps.is_empty() {
        let row = adw::ActionRow::builder()
            .title("No notifications yet")
            .subtitle("Apps appear here once they show a notification")
            .build();
        group.add(&row);
    }
    for (key, name) in apps {
        let row = adw::SwitchRow::builder()
            .title(&name)
            .subtitle(if name == key { "" } else { key.as_str() })
            .use_markup(false)
            .active(settings.forward_apps.contains(&key))
            .build();
        let sender = daemon.clone();
        row.connect_active_notify(move |row| {
            sender.send(DaemonCommand::SetForwardApp(key.clone(), row.is_active()))
        });
        group.add(&row);
    }
}

/// Where received files land, one click away.
pub(super) fn downloads_row() -> adw::ActionRow {
    let row = link_row("downloads");
    row.connect_activated(|row| {
        let Some(dir) = crate::device_links::transfer_log::downloads_dir() else {
            return;
        };
        let _ = std::fs::create_dir_all(&dir);
        gtk::FileLauncher::new(Some(&gio::File::for_path(dir))).launch(
            row.root().and_downcast_ref::<gtk::Window>(),
            gio::Cancellable::NONE,
            crate::window::launched(
                row.root().and_downcast::<gtk::Window>(),
                "the Downloads folder",
            ),
        );
    });
    row
}

/// The script a Flatpak user saves for their file manager (the sandbox cannot
/// write the host's menus itself).
pub(super) const FLATPAK_SCRIPT: &str =
    "#!/bin/sh\nexec flatpak run derx06.desklink.com --send-files -- \"$@\"\n";

/// The commands a Flatpak user copies (the sandbox cannot write the host's
/// menus itself): the command first, then where the script goes. The words
/// are short; the code is in a monospace, selectable panel.
pub(in crate::window) fn flatpak_commands_dialog(anchor: &impl IsA<gtk::Widget>) {
    let dialog = crate::window::ui_kit::alert(
        Some("Send to phone from a Flatpak"),
        Some(
            "Run the command to send files from a terminal. For a file manager, save the script as an executable file named \u{201c}Send to phone\u{201d} in ~/.local/share/nautilus/scripts (Nemo: ~/.local/share/nemo/scripts). In Dolphin, a service menu runs the same command.",
        ),
    );
    let code = gtk::Label::builder()
        .label(format!(
            "flatpak run derx06.desklink.com --send-files -- FILES\n\n{}",
            FLATPAK_SCRIPT.trim_end()
        ))
        .selectable(true)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .xalign(0.0)
        .use_markup(false)
        .width_request(280)
        .css_classes(["monospace", "dl-code-panel"])
        .build();
    code.update_property(&[gtk::accessible::Property::Label("Command and script")]);
    dialog.set_extra_child(Some(&code));
    dialog.add_responses(&[("close", "_Close"), ("copy", "_Copy the script")]);
    dialog.set_response_appearance("copy", adw::ResponseAppearance::Suggested);
    dialog.set_close_response("close");
    dialog.connect_response(Some("copy"), |_, _| {
        if let Some(display) = gtk::gdk::Display::default() {
            display.clipboard().set_text(FLATPAK_SCRIPT);
        }
    });
    dialog.present(Some(anchor));
}

/// "Show Send to phone in the file manager": a switch; in a Flatpak (which
/// cannot write the host's menus) a row that shows the commands to copy.
pub(super) fn file_manager_row(
    daemon: &DaemonHandle,
    settings: &AppSettings,
) -> adw::PreferencesRow {
    if crate::device_links::pty::host::in_flatpak() {
        let row = adw::ActionRow::builder()
            .title("Show Send to phone in the file manager")
            .subtitle("This Flatpak can't add it to your file manager. Copy the commands to add it yourself.")
            .subtitle_lines(0)
            .build();
        with_icon(&row, "document-send-symbolic");
        let button = gtk::Button::builder()
            .label("Copy the commands…")
            .valign(gtk::Align::Center)
            .build();
        button.connect_clicked(flatpak_commands_dialog);
        row.add_suffix(&button);
        return row.upcast();
    }
    switch_row(daemon, settings, None, "file_manager").upcast()
}

/// "Connection history": the log of connections and sessions, in a dialog.
pub(super) fn history_row() -> adw::ActionRow {
    let row = link_row("history");
    row.connect_activated(|row| {
        let types = row
            .root()
            .and_downcast::<DesklinkWindow>()
            .and_then(|window| window.daemon().map(|daemon| (window, daemon)))
            .map(|(window, daemon)| {
                window
                    .known_devices(&daemon)
                    .into_iter()
                    .map(|known| (known.id, known.device_type))
                    .collect()
            })
            .unwrap_or_default();
        crate::window::history::show_dialog(row, &types, None);
    });
    row
}

/// "Logs": where crash reports are kept.
pub(super) fn system_check_row() -> adw::ActionRow {
    let row = link_row("system_check");
    row.connect_activated(crate::window::system_check::show_dialog);
    row
}

pub(super) fn logs_row() -> adw::ActionRow {
    let row = link_row("logs");
    row.connect_activated(|row| {
        let Some(dir) = crate::crash::crash_dir() else {
            return;
        };
        let _ = std::fs::create_dir_all(&dir);
        let (shown, widget) = (dir.display().to_string(), row.clone());
        gtk::FileLauncher::new(Some(&gio::File::for_path(dir))).launch(
            row.root().and_downcast_ref::<gtk::Window>(),
            gio::Cancellable::NONE,
            move |result| {
                if let Err(error) = result {
                    eprintln!("[UI] Could not open the crash folder: {error}");
                    // No file manager (a bare window manager) is not a silent no-op.
                    crate::window::toast_from(
                        &widget,
                        &format!("No file manager opened it. The reports are in {shown}"),
                    );
                }
            },
        );
    });
    row
}

/// "About": straight to the About dialog, also over the Settings dialog
/// (where the `app.about` action would wait for that dialog to close).
pub(super) fn about_row() -> adw::ActionRow {
    let row = link_row("about");
    row.connect_activated(|row| {
        let daemon = row
            .root()
            .and_downcast::<DesklinkWindow>()
            .and_then(|window| window.daemon());
        crate::about::present(row, daemon.as_ref());
    });
    row
}

fn tray_hosted() -> bool {
    gio::Application::default()
        .and_downcast::<crate::application::DesklinkApplication>()
        .is_some_and(|app| app.tray_hosted())
}

/// What the Top Bar group shows, to redraw it when that changes.
pub(super) fn top_bar_key() -> String {
    format!(
        "{} {:?} {:?}",
        tray_hosted(),
        crate::shell_dbus::extension_status(),
        crate::shell_dbus::appindicator_off()
    )
}

/// "Log out now…" (GNOME asks to confirm).
fn log_out_button() -> gtk::Button {
    let button = gtk::Button::builder()
        .label("Log out now…")
        .valign(gtk::Align::Center)
        .build();
    button.connect_clicked(|_| crate::shell_dbus::log_out());
    button
}

/// Top Bar: whether DeskLink shows there, and the one step that fixes it.
/// The tray icon is the freedesktop way (KDE, most desktops; GNOME with the
/// AppIndicator extension); GNOME also has DeskLink's own extension.
pub(super) fn add_top_bar_rows(
    group: &adw::PreferencesGroup,
    daemon: &DaemonHandle,
    settings: &AppSettings,
) {
    use crate::shell_dbus::ExtensionStatus;
    let gnome = crate::shell_dbus::extension_possible();

    let tray = adw::ActionRow::builder().title("Tray icon").build();
    with_icon(&tray, "phone-symbolic");
    let indicator_off = crate::shell_dbus::appindicator_off();
    tray.set_subtitle(&if tray_hosted() {
        "Shown".to_string()
    } else if indicator_off.is_some() {
        "Not shown — the AppIndicator extension is installed but off".to_string()
    } else if gnome {
        "Not available — GNOME shows tray icons only with the AppIndicator extension".to_string()
    } else {
        // Each desktop's own step (Plasma's System Tray, Waybar's tray module…).
        format!("Not shown — {}", crate::desktop_env::current().tray_setup())
    });
    if let Some(uuid) = indicator_off.filter(|_| !tray_hosted()) {
        let button = gtk::Button::builder()
            .label("Turn on")
            .valign(gtk::Align::Center)
            .build();
        button.update_property(&[gtk::accessible::Property::Label(
            "Turn on the AppIndicator extension",
        )]);
        button.connect_clicked(move |button| {
            button.set_sensitive(false);
            let weak = button.downgrade();
            crate::shell_dbus::enable_extension(&uuid, move |result| {
                let Some(button) = weak.upgrade() else { return };
                button.set_sensitive(true);
                if let Err(error) = result {
                    crate::window::toast_from(
                        &button,
                        &format!("Could not turn it on{}", crate::window::because(&error)),
                    );
                }
            });
        });
        tray.add_suffix(&button);
    }
    group.add(&tray);

    if !gnome {
        return;
    }
    let menu = adw::ActionRow::builder().title("GNOME extension").build();
    with_icon(&menu, "view-app-grid-symbolic");
    match crate::shell_dbus::extension_status() {
        ExtensionStatus::Active => {
            menu.set_subtitle(
                "Active — your device, live sessions and quick actions in the top bar",
            );
            let off = gtk::Button::builder()
                .label("Turn off")
                .valign(gtk::Align::Center)
                .build();
            off.update_property(&[gtk::accessible::Property::Label(
                "Turn off the top bar menu",
            )]);
            off.connect_clicked(|button| match crate::shell_dbus::turn_off_extension() {
                Ok(()) => {
                    button.set_sensitive(false);
                    crate::window::toast_from(button, "Top bar menu turned off");
                }
                Err(error) => crate::window::toast_from(
                    button,
                    &format!("Could not turn it off{}", crate::window::because(&error)),
                ),
            });
            menu.add_suffix(&off);
        }
        ExtensionStatus::NeedsLogin => {
            menu.set_subtitle("Installed — it appears after you log in again");
            menu.add_suffix(&log_out_button());
        }
        ExtensionStatus::OutOfDate => {
            menu.set_subtitle("This GNOME is newer than the menu supports — update DeskLink");
        }
        ExtensionStatus::Off => {
            menu.set_subtitle(
                "Off — your device and quick actions in the top bar, and Unlock on the lock screen. \
                 Turning it on allows GNOME user extensions in general.",
            );
            let button = gtk::Button::builder()
                .label("Turn on")
                .valign(gtk::Align::Center)
                .build();
            button.update_property(&[gtk::accessible::Property::Label("Turn on the top bar menu")]);
            button.connect_clicked(crate::window::turn_on_top_bar_menu);
            menu.add_suffix(&button);
        }
    }
    group.add(&menu);
    group.add(&switch_row(daemon, settings, None, "top_bar_pill"));
}

/// With the relay compiled in (`relay_enabled`, i.e. `RELAY_ENABLED`): one
/// read-only line, where the relay is and how it is doing. Never a switch,
/// an address field or a TURN choice: the constant is the only control, and
/// the address lives in config.json. `None` with the relay compiled out.
pub(super) fn relay_status_row(relay_enabled: bool) -> Option<adw::ActionRow> {
    if !relay_enabled {
        return None;
    }
    let row = adw::ActionRow::builder()
        .title("Away from home")
        .use_markup(false)
        .activatable(false)
        .build();
    with_icon(&row, "desklink-globe-symbolic");
    let update = |row: &adw::ActionRow| {
        use crate::device_links::relay_link::client::{status, RelayStatus};
        let settings = crate::device_links::config::app_settings();
        let state = match status() {
            _ if !settings.relay_configured() => "no relay server built in".to_string(),
            RelayStatus::Off => "waiting for a paired device".to_string(),
            RelayStatus::Connecting => "connecting…".to_string(),
            RelayStatus::Online => "ready · end-to-end encrypted".to_string(),
            RelayStatus::Unavailable(reason) => format!("unavailable: {reason}"),
            RelayStatus::UpdateRequired => "update DeskLink to connect away from home".to_string(),
        };
        row.set_subtitle(&match relay_host(settings.relay_url()) {
            "" => state,
            host => format!("{host} · {state}"),
        });
    };
    update(&row);
    let weak = row.downgrade();
    crate::ticker::every_tick(move || match weak.upgrade() {
        Some(row) => {
            update(&row);
            glib::ControlFlow::Continue
        }
        None => glib::ControlFlow::Break,
    });
    Some(row)
}

/// "relay.desklink.app" from "wss://relay.desklink.app/v1".
pub(super) fn relay_host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    rest.split(['/', '?']).next().unwrap_or(rest)
}

/// "Ask before terminal and screen access": the session password, on or
/// off, and Change… while it is on.
pub(super) fn password_row(daemon: &DaemonHandle, settings: &AppSettings) -> adw::ActionRow {
    let set = settings.session_password.is_some();
    let row = said_row("password", "");
    row.set_subtitle(settings::password_line(set));
    let change = gtk::Button::builder()
        .label("Change…")
        .valign(gtk::Align::Center)
        .visible(set)
        .css_classes(["flat"])
        .build();
    let switch = gtk::Switch::builder()
        .active(set)
        .valign(gtk::Align::Center)
        .build();
    switch.update_property(&[gtk::accessible::Property::Label(
        "Ask for a password before terminal and screen access",
    )]);
    row.add_suffix(&change);
    row.add_suffix(&switch);
    row.set_activatable_widget(Some(&switch));

    // Drawn from the saved setting on the next refresh (the key carries it),
    // so a hash or save that fails never reads as On.
    {
        let daemon = daemon.clone();
        change.connect_clicked(move |button| {
            let daemon = daemon.clone();
            ask_for_password(button, move |password| {
                if let Some(password) = password {
                    daemon.send(DaemonCommand::SetSessionPassword(Some(password)));
                }
            });
        });
    }
    let daemon = daemon.clone();
    switch.connect_state_set(move |switch, on| {
        if !on {
            // Also reached when a cancelled dialog puts the switch back.
            if crate::device_links::config::app_settings()
                .session_password
                .is_some()
            {
                daemon.send(DaemonCommand::SetSessionPassword(None));
                // Stays On until the setting is seen to be cleared.
                return glib::Propagation::Stop;
            }
            return glib::Propagation::Proceed;
        }
        // On only once the password is saved; cancelling leaves it off.
        let (daemon, shown) = (daemon.clone(), switch.downgrade());
        ask_for_password(switch, move |password| {
            let Some(switch) = shown.upgrade() else {
                return;
            };
            match password {
                Some(password) => daemon.send(DaemonCommand::SetSessionPassword(Some(password))),
                None => {
                    switch.set_state(false);
                    switch.set_active(false);
                }
            }
        });
        glib::Propagation::Stop
    });
    row
}

#[cfg(debug_assertions)]
thread_local! {
    static DEBUG_FILL: std::cell::Cell<Option<(String, String)>> = const { std::cell::Cell::new(None) };
}

/// Debug e2e: the session password dialog with the two entries filled in.
#[cfg(debug_assertions)]
pub(super) fn debug_password(anchor: &impl IsA<gtk::Widget>, first: &str, second: &str) {
    DEBUG_FILL.with(|fill| fill.set(Some((first.into(), second.into()))));
    ask_for_password(anchor, |_| {});
}

/// Asks for a new session password twice; `done` gets it when both match,
/// or `None` when the dialog is cancelled.
pub(super) fn ask_for_password(
    parent: &impl IsA<gtk::Widget>,
    done: impl Fn(Option<String>) + 'static,
) {
    let entry = adw::PasswordEntryRow::builder()
        .title("New password")
        .build();
    let confirm = adw::PasswordEntryRow::builder()
        .title("Confirm password")
        .activates_default(true)
        .build();
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    list.append(&entry);
    list.append(&confirm);
    // Said as soon as the two differ, so a disabled
    // "Set password" is never unexplained.
    let problem = gtk::Label::builder()
        .xalign(0.0)
        .wrap(true)
        .visible(false)
        .accessible_role(gtk::AccessibleRole::Alert)
        .css_classes(["dl-field-error"])
        .build();
    let fields = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .build();
    // Above the fields: in a tall dialog (large text) the extra child
    // scrolls, and a line under the fields would be out of sight.
    fields.append(&problem);
    fields.append(&list);
    // Wide enough for the fields; the buttons stack when they do not fit.
    fields.set_width_request(280);

    let dialog =
        crate::window::ui_kit::alert(Some(settings::PASSWORD.0), Some(settings::PASSWORD.1));
    dialog.add_responses(&[("cancel", "Cancel"), ("ok", "Set password")]);
    dialog.set_response_appearance("ok", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("ok"));
    dialog.set_close_response("cancel");
    dialog.set_response_enabled("ok", false);
    dialog.set_extra_child(Some(&fields));

    // Weak: `check` is connected on the entries and enables the dialog.
    let check = {
        let dialog = dialog.downgrade();
        let entry = entry.downgrade();
        let confirm = confirm.downgrade();
        let problem = problem.downgrade();
        move || {
            let (Some(dialog), Some(entry), Some(confirm), Some(problem)) = (
                dialog.upgrade(),
                entry.upgrade(),
                confirm.upgrade(),
                problem.upgrade(),
            ) else {
                return;
            };
            let (password, again) = (entry.text(), confirm.text());
            let said = settings::password_problem(&password, &again);
            problem.set_label(said.unwrap_or_default());
            problem.set_visible(said.is_some());
            dialog.set_response_enabled(
                "ok",
                !password.is_empty() && said.is_none() && password == again,
            );
        }
    };
    entry.connect_changed({
        let check = check.clone();
        move |_| check()
    });
    confirm.connect_changed(move |_| check());
    // Debug e2e (`dialog password-mismatch`): the entries typed in already.
    #[cfg(debug_assertions)]
    if let Some((first, second)) = DEBUG_FILL.with(|fill| fill.take()) {
        entry.set_text(&first);
        confirm.set_text(&second);
    }

    dialog.choose(parent, gio::Cancellable::NONE, move |response| {
        done((response == "ok").then(|| entry.text().to_string()));
    });
}
