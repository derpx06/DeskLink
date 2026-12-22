//! Building the settings groups for a page from the computer-wide and
//! per-phone rows, plus the first-run dialog without a phone.
//!
//! Sibling edges: `computer_rows`, `phone_rows`, `search`.

use super::*;

pub(super) fn group(title: &str) -> adw::PreferencesGroup {
    // A group's title is read as markup: "Privacy & security" is not valid
    // markup as it is, and the heading was not drawn at all.
    adw::PreferencesGroup::builder()
        .title(glib::markup_escape_text(title))
        .build()
}

/// Folds `group` so a page opens calm: the rows hide behind a header button
/// ("4 settings" and a chevron) until it is pressed. Nothing is removed (the
/// rows stay where they were built, in order); returns what opens or closes
/// it, or `None` for a group with no list of rows.
pub(super) fn fold(group: &adw::PreferencesGroup) -> Option<Fold> {
    fn list_in(widget: &gtk::Widget) -> Option<gtk::ListBox> {
        if let Some(list) = widget.downcast_ref::<gtk::ListBox>() {
            return Some(list.clone());
        }
        let mut child = widget.first_child();
        while let Some(next) = child {
            if let Some(found) = list_in(&next) {
                return Some(found);
            }
            child = next.next_sibling();
        }
        None
    }
    let list = list_in(group.upcast_ref())?;
    let count = list.observe_children().n_items();
    let chevron = gtk::Image::from_icon_name("pan-down-symbolic");
    let words = gtk::Label::new(Some(&format!(
        "{count} setting{}",
        if count == 1 { "" } else { "s" }
    )));
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    content.append(&words);
    content.append(&chevron);
    let button = gtk::Button::builder()
        .child(&content)
        .valign(gtk::Align::Center)
        .css_classes(["flat", "dl-fold"])
        .tooltip_text(format!("Show or hide the {} settings", plain_title(group)))
        .build();
    button.update_property(&[gtk::accessible::Property::Label(&format!(
        "{}, {count} settings",
        plain_title(group)
    ))]);
    group.set_header_suffix(Some(&button));
    // The rows slide in and out of a revealer put where the list was (the group still fills the list itself).
    let slide = gtk::Revealer::builder()
        .transition_type(gtk::RevealerTransitionType::SlideDown)
        .transition_duration(200)
        .build();
    let holder = list.parent().and_downcast::<gtk::Box>()?;
    let before = list.prev_sibling();
    holder.remove(&list);
    slide.set_child(Some(&list));
    holder.insert_child_after(&slide, before.as_ref());
    let set = {
        let (slide, button) = (slide.clone(), button.clone());
        std::rc::Rc::new(move |open: bool| {
            slide.set_reveal_child(open);
            if open {
                button.add_css_class("open");
            } else {
                button.remove_css_class("open");
            }
            button.update_state(&[gtk::accessible::State::Expanded(Some(open))]);
        })
    };
    set(false);
    let toggle = set.clone();
    button.connect_clicked(move |_| toggle(!slide.reveals_child()));
    Some(set)
}

fn plain_title(group: &adw::PreferencesGroup) -> String {
    gtk::pango::parse_markup(&group.title(), '\0').map_or_else(
        |_| group.title().to_string(),
        |(_, text, _)| text.to_string(),
    )
}

/// The groups of each of the six sections ([`GROUPS`]), in order. A section
/// with one group (Screen and control, Privacy and security, Updates,
/// Advanced) has its own title on it; This device and Sharing have the
/// parts of the old groups as sub-groups, each under a small heading:
/// Connection and Appearance; Notifications, Clipboard, Calls, Sound and
/// Files (the five the phone's Sharing page has too).
pub(super) fn groups(
    daemon: &DaemonHandle,
    settings: &AppSettings,
    device: &DeviceView,
    glide_status: &crate::device_links::glide::Status,
    approving: bool,
) -> Vec<Vec<adw::PreferencesGroup>> {
    let connection = group("Connection");
    connection.set_description(Some(
        "How this computer stays reachable, and how devices see it",
    ));
    connection.add(&keep_awake_row(daemon, settings));
    connection.add(&phone_keep_awake_row(daemon, settings, device));
    connection.add(&start_at_login_row(daemon, settings));
    connection.add(&computer_name_row());
    connection.add(&pair_row());
    let appearance = group("Appearance");
    appearance.set_description(Some("How DeskLink looks on this computer"));
    appearance.add(&appearance_row());
    appearance.add(&accent_row());
    for row in appearance::look_rows() {
        appearance.add(&row);
    }
    // The tray icon and the GNOME extension are about the desktop, not the
    // look: their own part (the contract keeps them in This device, after
    // Style and Accent colour, which is the order they are built in).
    let desktop = group("Desktop integration");
    desktop.set_description(Some("Where DeskLink shows in your panel or tray"));
    add_top_bar_rows(&desktop, daemon, settings);

    let notifications = group("Notifications");
    notifications.set_description(Some(
        "Where notifications from your devices show, and which of this computer's go to the device",
    ));
    let shown = show_notifications_row(daemon, settings, device);
    notifications.add(&shown);
    notifications.add(&command_alerts_row(daemon, settings, device));
    add_forward_rows(&notifications, daemon, settings);
    notifications.add(&peer_pref_row(
        daemon,
        settings,
        device,
        crate::device_links::config::PeerPref::ForwardNotifications,
    ));
    notifications.add(&dnd_row(daemon, settings, device));
    phone_step_rows(&notifications, device, &["notifications", "dnd"]);

    let clipboard = group("Clipboard");
    clipboard.set_description(Some("Copy on one device, paste on the other"));
    clipboard.add(&clipboard_row(daemon, settings));
    clipboard.add(&peer_pref_row(
        daemon,
        settings,
        device,
        crate::device_links::config::PeerPref::Clipboard,
    ));
    phone_step_rows(&clipboard, device, &["clipboard"]);

    let calls = calls_group(daemon, settings, device);
    phone_step_rows(&calls, device, &["calls", "contacts"]);
    calls.set_title("Calls");

    let sound = sound_group(daemon, settings);
    sound.add(&peer_pref_row(
        daemon,
        settings,
        device,
        crate::device_links::config::PeerPref::DeskMic,
    ));
    phone_step_rows(&sound, device, &["media"]);
    sound.set_title("Sound");

    let files = group("Files");
    files.set_description(Some("Where files go, and how you send them"));
    files.add(&bucket_row(device));
    files.add(&downloads_row());
    files.add(&file_manager_row(daemon, settings));
    files.add(&gallery_row(daemon, settings, device));
    phone_step_rows(&files, device, &["photos"]);

    let control = group(GROUPS[2]);
    add_glide_rows(&control, daemon, settings, device, glide_status);
    control.add(&remote_control_row(device, approving));
    control.add(&keep_approval_row(device));

    let privacy = group(GROUPS[3]);
    privacy.add(&password_row(daemon, settings));
    privacy.add(&terminal_access_row(daemon, device));
    privacy.add(&unlock_nearby_row(daemon, settings, device));
    privacy.add(&walk_away_row(daemon, settings, device));
    // Last, as on the phone.
    privacy.add(&unpair_row(daemon, device));

    let updates = updates_group(daemon, settings);
    let advanced = advanced_group();
    let mut this_device = vec![connection];
    this_device.extend(your_devices::group(daemon));
    this_device.extend([appearance, desktop]);
    vec![
        this_device,
        vec![notifications, clipboard, calls, sound, files],
        vec![control],
        vec![privacy],
        vec![updates],
        vec![advanced],
    ]
}

/// The update controls, under Updates (not Advanced, as before).
fn updates_group(daemon: &DaemonHandle, settings: &AppSettings) -> adw::PreferencesGroup {
    let updates = group(GROUPS[4]);
    for row in
        crate::window::updates::updates_rows(daemon, settings, crate::window::updates::main_window)
    {
        updates.add(&row);
    }
    updates
}

fn advanced_group() -> adw::PreferencesGroup {
    let advanced = group(GROUPS[5]);
    if let Some(row) = relay_status_row(RELAY_ENABLED) {
        advanced.add(&row);
    }
    advanced.add(&history_row());
    advanced.add(&system_check_row());
    advanced.add(&logs_row());
    advanced.add(&about_row());
    advanced
}

/// "Show <phone>'s notifications here": in its group and among the quick switches.
pub(super) fn show_notifications_row(
    daemon: &DaemonHandle,
    settings: &AppSettings,
    device: &DeviceView,
) -> adw::SwitchRow {
    let shown = adw::SwitchRow::builder()
        .title(esc(format!("Show {}'s notifications here", device.name)))
        .subtitle("See them on this computer and reply from here")
        .active(settings.shows_notifications(&device.id))
        .build();
    with_icon(&shown, "preferences-system-notifications-symbolic");
    let (sender, id) = (daemon.clone(), device.id.clone());
    toggled(&shown, move |row| {
        sender.send(DaemonCommand::SetShowNotifications(
            id.clone(),
            row.is_active(),
        ));
    });
    follow(&shown, |settings, id| settings.shows_notifications(id));
    shown
}

/// The name phones see for this computer: the system's own, changed there.
fn computer_name_row() -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title("This computer's name")
        .use_markup(false)
        .build();
    row.set_subtitle(&format!(
        "Devices see it as {}. Rename it in system settings (About), then restart DeskLink.",
        crate::device_links::glide::desk_name()
    ));
    with_icon(&row, "desklink-device-desktop-symbolic");
    row
}

/// "Pair another device…": the same window as the menu's and Ctrl+N.
fn pair_row() -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title("Pair another device…")
        .subtitle("Connect a device by scanning a QR code")
        .activatable(true)
        .build();
    with_icon(&row, "desklink-add-symbolic");
    row.add_suffix(
        &gtk::Image::builder()
            .icon_name("desklink-chevron-right-symbolic")
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build(),
    );
    row.connect_activated(|row| {
        let _ = row.activate_action("win.pair-new", None);
    });
    row
}

/// The computer-wide settings as a dialog, for when no phone is paired: the
/// sections that need no phone (This device, Privacy and security, Updates,
/// Advanced), under the same titles as the page.
pub(crate) fn show_dialog(parent: &impl IsA<gtk::Widget>, daemon: &DaemonHandle) {
    let settings = crate::device_links::config::app_settings();
    let dialog = adw::PreferencesDialog::builder()
        .title("Settings")
        .content_width(640)
        .build();
    let page = adw::PreferencesPage::new();
    let device = group(GROUPS[0]);
    device.add(&keep_awake_row(daemon, &settings));
    device.add(&start_at_login_row(daemon, &settings));
    device.add(&computer_name_row());
    device.add(&pair_row());
    device.add(&appearance_row());
    device.add(&accent_row());
    for row in appearance::look_rows() {
        device.add(&row);
    }
    add_top_bar_rows(&device, daemon, &settings);
    page.add(&device);
    let privacy = group(GROUPS[3]);
    privacy.add(&password_row(daemon, &settings));
    page.add(&privacy);
    let updates = updates_group(daemon, &settings);
    let advanced = advanced_group();
    page.add(&updates);
    page.add(&advanced);
    // The page's look: the same boxed lists.
    for group in [&device, &privacy, &updates, &advanced] {
        group.add_css_class("dl-settings-group");
    }
    dialog.add(&page);
    dialog.present(Some(parent));
}
