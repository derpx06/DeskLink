//! The per-phone rows: the Bucket, unlock nearby, gallery, Do Not Disturb,
//! walk away, command alerts, keep the phone awake, terminal access, remote
//! control (and approving it), unpair, and Glide with its phone steps.
//!
//! Sibling edges: `search` (`OWN_VISIBILITY`). Outside: `config`, `glide`,
//! `folders`, `dnd`, `desk_features`, `webrtc`, `window` (confirm,
//! requirements).

use super::*;

/// "The Bucket": on or off for this phone.
pub(super) fn bucket_row(device: &DeviceView) -> adw::SwitchRow {
    let on = crate::device_links::folders::bucket_on(&device.id);
    let said = settings::said("bucket", &device.name);
    let row = adw::SwitchRow::builder()
        .title(esc(&said.title))
        .subtitle(&said.line)
        .active(on)
        .build();
    with_icon(&row, said.icon);
    let id = device.id.clone();
    row.connect_active_notify(move |row| {
        if row.is_active() {
            let queued = crate::device_links::folders::turn_on_bucket(&id);
            crate::window::folder_queued(queued);
            // Refused (no room, no folder): the switch must not say "on".
            if !queued {
                row.set_active(false);
            }
        } else if crate::device_links::folders::bucket_on(&id) {
            crate::window::folder_queued(crate::device_links::folders::remove(
                &id,
                crate::device_links::folders::BUCKET_ID,
            ));
        }
    });
    row
}

/// A row the peer cannot do: greyed with "Not available on <peer>", never
/// hidden (the compatibility matrix, `docs/ANY-TO-ANY.md` section 8).
fn grey_out(row: &impl IsA<adw::ActionRow>, device: &DeviceView) {
    let words = format!("Not available on {}", device.name);
    let row = row.upcast_ref::<adw::ActionRow>();
    row.set_sensitive(false);
    row.set_subtitle(&esc(&words));
    row.update_property(&[gtk::accessible::Property::Description(&words)]);
}

/// Approve, while at the desk, the phone controlling this computer — so
/// later sessions from the phone start without anyone here to click Share.
pub(in crate::window) fn approve_remote_control(window: &DesklinkWindow, id: &str) {
    const VIEW_ONLY: &str =
        "Shared without remote interaction, so not remembered. Try again with \u{201c}Allow Remote Interaction\u{201d} on.";
    window.imp().approving.borrow_mut().insert(id.to_string());
    window.refresh_soon();
    let (window, id) = (window.downgrade(), id.to_string());
    glib::spawn_future_local(async move {
        let worker_id = id.clone();
        let outcome = gio::spawn_blocking(move || {
            crate::platform::Platform::current()
                .input
                .preauthorize(&worker_id)
        })
        .await
        .unwrap_or_else(|_| Err("The approval was interrupted".to_string()));
        let Some(window) = window.upgrade() else {
            return;
        };
        window.imp().approving.borrow_mut().remove(&id);
        // The phone's "Ask on computer" for control follows the grant.
        crate::device_links::desk_features::push_settings();
        match &outcome {
            Ok(true) => window.show_feature_toast("Approved"),
            Ok(false) => window.show_feature_toast(VIEW_ONLY),
            Err(error) if error.contains("was cancelled") => {
                window.show_feature_toast("Approval cancelled");
            }
            Err(error) => {
                eprintln!("[UI] Remote-control approval did not complete: {error}");
                window.show_feature_toast("The approval did not complete");
            }
        }
        window.refresh_soon();
    });
}

/// Keep the approval across restarts: off unless turned on here, and explained.
pub(super) fn keep_approval_row(device: &DeviceView) -> adw::SwitchRow {
    let said = settings::said("keep_approval", &device.name);
    let row = adw::SwitchRow::builder()
        .title(&said.title)
        .subtitle(esc(&said.line))
        .active(crate::device_links::config::keeps_screen_approval(
            &device.id,
        ))
        .build();
    with_icon(&row, said.icon);
    row.update_property(&[gtk::accessible::Property::Description(&said.line)]);
    let id = device.id.clone();
    toggled(&row, move |row| {
        crate::device_links::config::set_keeps_screen_approval(&id, row.is_active());
        if crate::device_links::config::keeps_screen_approval(&id) != row.is_active() {
            if let Some(window) = row.root().and_downcast::<DesklinkWindow>() {
                window.show_feature_toast("Could not save this. Check that the disk is not full");
            }
        }
        // Either way the next approval is a new one, of the kind just chosen.
        crate::device_links::config::set_remote_desktop_token(&id, None);
        if let Some(window) = row.root().and_downcast::<DesklinkWindow>() {
            window.refresh_soon();
        }
    });
    row
}

/// "Let the device control mouse and keyboard": approve it here once, so the
/// phone's later sessions need no one at the desk.
///
/// Drawn from state only (the remembered grant and whether an approval is
/// under way), because the page is redrawn when either changes and a label
/// set by hand would be lost.
pub(super) fn remote_control_row(device: &DeviceView, approving: bool) -> adw::ActionRow {
    const WAITING: &str =
        "Choose the screen, turn on \u{201c}Allow Remote Interaction\u{201d}, then Share";

    let approved = crate::device_links::config::remote_desktop_token(&device.id).is_some();
    let row = said_row("remote_control", &device.name);
    row.set_subtitle(if approving {
        WAITING
    } else {
        settings::control_line(&device.id)
    });
    let approve = gtk::Button::builder()
        .label(match (approving, approved) {
            (true, _) => "Cancel",
            (false, true) => "Approve again…",
            (false, false) => "Approve…",
        })
        .valign(gtk::Align::Center)
        .css_classes(["dl-btn", "dl-btn-tonal"])
        .build();
    let forget = gtk::Button::builder()
        .label("Forget")
        .valign(gtk::Align::Center)
        .visible(approved && !approving)
        .css_classes(["flat"])
        .build();
    forget.update_property(&[gtk::accessible::Property::Description(
        "Stop this device controlling the computer without asking",
    )]);
    row.add_suffix(&forget);
    row.add_suffix(&approve);
    // A desktop that cannot share its screen, or shares it view only (no
    // control to approve), says why instead of a button that opens nothing.
    if let Some(reason) = crate::platform::note("share") {
        approve.set_sensitive(false);
        row.set_subtitle(&esc(reason));
        row.set_subtitle_lines(0);
    }
    let id = device.id.clone();
    approve.connect_clicked(move |button| {
        if approving {
            crate::platform::cancel_preauthorize();
            return;
        }
        if let Some(window) = button.root().and_downcast::<DesklinkWindow>() {
            approve_remote_control(&window, &id);
        }
    });
    let id = device.id.clone();
    forget.connect_clicked(move |button| {
        crate::device_links::config::set_remote_desktop_token(&id, None);
        if let Some(window) = button.root().and_downcast::<DesklinkWindow>() {
            window.refresh_soon();
        }
    });
    row
}

/// Asks "Unpair <phone>?" (Cancel left, the destructive Unpair right).
pub(in crate::window) fn ask_unpair(
    anchor: &impl IsA<gtk::Widget>,
    name: &str,
    unpair: impl Fn() + 'static,
) {
    let (heading, body, verb) = settings::unpair_question(name);
    crate::window::confirm(anchor, &heading, body, verb, unpair);
}

/// Asks "Remove <name>?" once, in the app's own dialog, then unpairs it.
pub(crate) fn ask_remove(
    anchor: &impl IsA<gtk::Widget>,
    daemon: &DaemonHandle,
    device: &DeviceView,
) {
    let (heading, body, verb) = settings::remove_question(device);
    let (daemon, id) = (daemon.clone(), device.id.clone());
    crate::window::confirm(anchor, &heading, &body, verb, move || {
        debug_log!("[UI] Remove clicked for {}", id);
        daemon.send(DaemonCommand::Unpair(id.clone()));
    });
}

/// "Unpair Pixel 9…", red, after asking.
pub(super) fn unpair_row(daemon: &DaemonHandle, device: &DeviceView) -> adw::ActionRow {
    let said = settings::said("unpair", &device.name);
    let row = adw::ActionRow::builder()
        .title(esc(&said.title))
        .subtitle(&said.line)
        .activatable(true)
        .css_classes(["error"])
        .build();
    // Like every other row, an icon tile first (in the error tone).
    row.add_prefix(&ui_kit::icon_square(said.icon, Tone::Error));
    let (daemon, id, name) = (daemon.clone(), device.id.clone(), device.name.clone());
    row.connect_activated(move |row| {
        let (daemon, id) = (daemon.clone(), id.clone());
        ask_unpair(row, &name, move || {
            debug_log!("[UI] Unpair clicked for {}", id);
            daemon.send(DaemonCommand::Unpair(id.clone()));
        });
    });
    row
}

/// Each feature in `keys` (`asks::TO_PHONE`) that is off on the phone: what
/// is off and the one button that asks the phone to turn it on (a request
/// there; the person allows it), or where that ask stands.
pub(super) fn phone_step_rows(group: &adw::PreferencesGroup, device: &DeviceView, keys: &[&str]) {
    let facts = crate::window::requirements::PhoneFacts::from_device(device);
    for key in keys {
        let Some(need) = crate::window::requirements::phone_step(&facts, key) else {
            continue;
        };
        need_row(group, need);
    }
}

/// One need as a row: its words and its button.
fn need_row(group: &adw::PreferencesGroup, need: crate::window::requirements::Need) {
    {
        let row = adw::ActionRow::builder()
            .title(esc(&need.title))
            .subtitle(esc(&need.detail))
            .build();
        with_icon(&row, "desklink-device-phone-symbolic");
        if let Some(label) = need.fix.label() {
            let ask = gtk::Button::builder()
                .label(label)
                .valign(gtk::Align::Center)
                .build();
            ask.update_property(&[gtk::accessible::Property::Description(&need.title)]);
            ask.connect_clicked(move |button| {
                crate::window::requirements::run(button, &need);
                button.set_sensitive(false);
            });
            row.add_suffix(&ask);
        }
        group.add(&row);
    }
}

/// Glide (F4): the pointer glides onto this phone past an edge of this
/// screen. A switch, and where the phone sits (a small arrangement: this
/// screen with a phone slot on each side). Hidden, with the reason, where
/// the desktop cannot capture input.
pub(super) fn add_glide_rows(
    group: &adw::PreferencesGroup,
    daemon: &DaemonHandle,
    settings: &AppSettings,
    device: &DeviceView,
    status: &crate::device_links::glide::Status,
) {
    use crate::device_links::glide::{Availability, Edge};
    // The peer receives the pointer: a computer does not (yet).
    if device.lacks("glide.receive") {
        let row = adw::ActionRow::builder()
            .title(esc(format!("Glide onto {}", device.name)))
            .build();
        with_icon(&row, "input-mouse-symbolic");
        grey_out(&row, device);
        group.add(&row);
        return;
    }
    match status.availability {
        Availability::Checking => return,
        Availability::PortalStale => {
            let row = adw::ActionRow::builder()
                .title(esc(format!("Glide onto {}", device.name)))
                .subtitle(esc(crate::device_links::portal_health::stale_words()))
                .build();
            with_icon(&row, "input-mouse-symbolic");
            group.add(&row);
            return;
        }
        Availability::Unavailable(reason) => {
            let row = adw::ActionRow::builder()
                .title(esc(format!("Glide onto {}", device.name)))
                .subtitle(esc(reason))
                .build();
            with_icon(&row, "input-mouse-symbolic");
            row.update_property(&[gtk::accessible::Property::Description(reason)]);
            group.add(&row);
            return;
        }
        Availability::Available => {}
    }
    let phone = device.name.clone();
    let current = settings
        .glide
        .as_ref()
        .filter(|glide| glide.device == device.id)
        .map(|glide| glide.edge);
    let explained = crate::present::glide::line(device, settings, status);
    let switch = adw::SwitchRow::builder()
        .title(esc(format!("Glide onto {phone}")))
        .subtitle(esc(&explained))
        .active(current.is_some())
        .build();
    with_icon(&switch, "input-mouse-symbolic");
    switch.update_property(&[gtk::accessible::Property::Description(&explained)]);
    follow(&switch, "glide");
    group.add(&switch);

    // The arrangement: a phone slot on each side of this screen.
    let grid = gtk::Grid::builder()
        .row_spacing(8)
        .column_spacing(8)
        .halign(gtk::Align::Center)
        .margin_top(14)
        .margin_bottom(14)
        .build();
    let screen = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(4)
        .width_request(132)
        .height_request(80)
        .valign(gtk::Align::Center)
        .css_classes(["glide-screen"])
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    let monitor = gtk::Image::builder()
        .icon_name("desklink-device-desktop-symbolic")
        .pixel_size(24)
        .vexpand(true)
        .valign(gtk::Align::End)
        .build();
    screen.append(&monitor);
    let label = gtk::Label::builder()
        .label("This screen")
        .vexpand(true)
        .valign(gtk::Align::Start)
        .css_classes(["caption", "dim-label"])
        .build();
    screen.append(&label);
    grid.attach(&screen, 1, 1, 1, 1);
    let mut first: Option<gtk::ToggleButton> = None;
    let mut slots = Vec::new();
    for edge in Edge::ALL {
        let words = format!("{phone} is {} this screen", edge.words());
        let button = gtk::ToggleButton::builder()
            .icon_name("desklink-device-phone-symbolic")
            .tooltip_text(&words)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .css_classes(["circular", "glide-slot"])
            .active(current.unwrap_or(Edge::Right) == edge)
            .build();
        button.update_property(&[gtk::accessible::Property::Label(&words)]);
        match first.as_ref() {
            Some(group) => button.set_group(Some(group)),
            None => first = Some(button.clone()),
        }
        let (row, column) = match edge {
            Edge::Left => (1, 0),
            Edge::Right => (1, 2),
            Edge::Top => (0, 1),
            Edge::Bottom => (2, 1),
        };
        grid.attach(&button, column, row, 1, 1);
        slots.push((edge, button.clone()));
        let (daemon, id, switch) = (daemon.clone(), device.id.clone(), switch.downgrade());
        button.connect_toggled(move |button| {
            if button.is_active() && switch.upgrade().is_some_and(|switch| switch.is_active()) {
                daemon.send(DaemonCommand::SetGlide(id.clone(), Some(edge)));
            }
        });
    }
    let arrangement = adw::PreferencesRow::builder()
        .activatable(false)
        .child(&grid)
        .visible(current.is_some())
        .build();
    arrangement.update_property(&[gtk::accessible::Property::Label(&format!(
        "Where {phone} sits"
    ))]);
    // Its visibility follows the glide switch, never the search's.
    arrangement.set_widget_name(OWN_VISIBILITY);
    group.add(&arrangement);
    let (daemon, id) = (daemon.clone(), device.id.clone());
    switch.connect_active_notify(move |switch| {
        arrangement.set_visible(switch.is_active());
        if SYNCING.with(|syncing| syncing.get()) {
            return;
        }
        // The slot shown as chosen (right by default).
        let edge = switch.is_active().then(|| {
            slots
                .iter()
                .find(|(_, button)| button.is_active())
                .map_or(Edge::Right, |(edge, _)| *edge)
        });
        daemon.send(DaemonCommand::SetGlide(id.clone(), edge));
    });
    // On here, off on the phone: said, with Ask on device where the phone
    // takes it. (A locked phone is not "off": the row above says to unlock
    // it.)
    if current.is_some() && crate::device_links::glide::phone_needs_service(&device.id) {
        // The same need Find anything shows: the step, and the control ask.
        let facts = crate::window::requirements::PhoneFacts::from_device(device);
        need_row(
            group,
            crate::window::requirements::glide_service_off(&facts),
        );
    } else if current.is_some() && !crate::device_links::glide::phone_locked(&device.id) {
        phone_step_rows(group, device, &["glide"]);
    }
    if status.asking {
        let row = adw::ActionRow::builder()
            .title("Waiting for your OK on this computer")
            .subtitle("Approve “Capture Input” in the window that just opened.")
            .build();
        with_icon(&row, "dialog-information-symbolic");
        group.add(&row);
    } else if let Some(problem) = status.problem.as_deref() {
        let row = adw::ActionRow::builder()
            .title(if status.can_ask_again {
                "Glide is paused"
            } else {
                "Glide is not working"
            })
            .subtitle(esc(problem))
            .build();
        with_icon(&row, "dialog-warning-symbolic");
        if status.can_ask_again {
            let ask = gtk::Button::builder()
                .label("Turn on again")
                .valign(gtk::Align::Center)
                .build();
            ask.connect_clicked(|_| crate::device_links::glide::ask_again());
            row.add_suffix(&ask);
        }
        group.add(&row);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peer(name: &str, caps: &[&str]) -> DeviceView {
        let info = crate::device_links::device_info::DeviceInfo::local(
            format!("rows-{name}-0123456789abcdef0123456789"),
            name.into(),
        );
        let mut device = DeviceView::from_info(&info, String::new(), true);
        device.peer_caps = caps.iter().map(|cap| cap.to_string()).collect();
        device
    }

    /// The rows only a phone can do (approve an unlock, open a terminal on this
    /// computer, follow Do Not Disturb) stay for a computer peer, greyed with
    /// "Not available on <peer>"; for a phone they are live.
    #[test]
    fn rows_a_peer_cannot_do_are_greyed_with_the_reason_and_a_phones_are_live() {
        crate::test_display::run(|| {
            let (daemon, _commands) = DaemonHandle::detached();
            let settings = crate::device_links::config::app_settings();
            let phone = peer(
                "Pixel",
                &[
                    "unlock.approve",
                    "terminal.client",
                    "dnd.host",
                    "glide.receive",
                ],
            );
            let desk = peer(
                "Studio",
                &["screen.share", "terminal.host", "keepawake.host"],
            );
            for (device, live) in [(&phone, true), (&desk, false)] {
                let rows = [
                    switch_row(&daemon, &settings, Some(device), "unlock")
                        .upcast::<adw::ActionRow>(),
                    switch_row(&daemon, &settings, Some(device), "terminal").upcast(),
                ];
                for row in rows {
                    assert_eq!(row.is_sensitive(), live, "{}", row.title());
                    let subtitle = row.subtitle().map(|s| s.to_string()).unwrap_or_default();
                    assert_eq!(
                        subtitle == format!("Not available on {}", device.name),
                        !live,
                        "{}: {subtitle}",
                        row.title()
                    );
                }
                let dnd = switch_row(&daemon, &settings, Some(device), "dnd");
                if !live {
                    assert!(!dnd.is_sensitive());
                    assert_eq!(dnd.subtitle().unwrap(), "Not available on Studio");
                }
                // Glide: one greyed row for a computer, none of the phone's steps.
                let group = adw::PreferencesGroup::new();
                add_glide_rows(
                    &group,
                    &daemon,
                    &settings,
                    device,
                    &crate::device_links::glide::status(),
                );
                if !live {
                    let row = group.first_child();
                    let mut count = 0;
                    let mut stack = vec![group.clone().upcast::<gtk::Widget>()];
                    while let Some(w) = stack.pop() {
                        if let Some(row) = w.downcast_ref::<adw::ActionRow>() {
                            count += 1;
                            assert!(!row.is_sensitive());
                            assert_eq!(row.subtitle().unwrap(), "Not available on Studio");
                        }
                        let mut c = w.first_child();
                        while let Some(n) = c {
                            c = n.next_sibling();
                            stack.push(n);
                        }
                    }
                    assert_eq!(count, 1, "one greyed row, never hidden");
                    let _ = row;
                }
            }
            // Caps not known yet: nothing is judged.
            assert!(!peer("New", &[]).lacks("unlock.approve"));
        });
    }
}
