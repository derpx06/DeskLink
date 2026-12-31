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
    // The one list that is not of settings.
    let kind = if plain_title(group) == "Your devices" {
        "device"
    } else {
        "setting"
    };
    let counted = format!("{count} {kind}{}", if count == 1 { "" } else { "s" });
    let words = gtk::Label::new(Some(&counted));
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    content.append(&words);
    content.append(&chevron);
    let button = gtk::Button::builder()
        .child(&content)
        .valign(gtk::Align::Center)
        .css_classes(["flat", "dl-fold"])
        .tooltip_text(format!("Show or hide: {}", plain_title(group)))
        .build();
    button.update_property(&[gtk::accessible::Property::Label(&format!(
        "{}, {counted}",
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
    let add = |group: &adw::PreferencesGroup, key: &'static str| match key {
        "name" => group.add(&said_row("name", "")),
        "pair" => group.add(&pair_row()),
        "style" => group.add(&appearance_row()),
        "accent" => group.add(&accent_row()),
        "serif" => {
            for row in appearance::look_rows() {
                group.add(&row);
            }
        }
        // Drawn with "serif" and "tray".
        "compact" | "top_bar_pill" => {}
        "tray" => add_top_bar_rows(group, daemon, settings),
        "forward" => add_forward_rows(group, daemon, settings),
        "talk_here" => {
            if !device.lacks("telephony.host") {
                group.add(&super::super::call_audio::row(daemon, device));
            }
        }
        "bucket" => group.add(&bucket_row(device)),
        "downloads" => group.add(&downloads_row()),
        "file_manager" => group.add(&file_manager_row(daemon, settings)),
        "glide" => add_glide_rows(group, daemon, settings, device, glide_status),
        "remote_control" => group.add(&remote_control_row(device, approving)),
        "keep_approval" => group.add(&keep_approval_row(device)),
        "password" => group.add(&password_row(daemon, settings)),
        "unpair" => group.add(&unpair_row(daemon, device)),
        key => match key.strip_prefix("step:") {
            Some(step) => phone_step_rows(group, device, &[step]),
            None => group.add(&switch_row(daemon, settings, Some(device), key)),
        },
    };
    crate::present::settings::PARTS
        .iter()
        .enumerate()
        .map(|(section, parts)| match section {
            4 => vec![updates_group(daemon, settings)],
            5 => vec![advanced_group()],
            _ => parts
                .iter()
                .map(|part| {
                    if part.rows == ["devices"] {
                        return your_devices::group(daemon, part.line);
                    }
                    let made = group(if part.title.is_empty() {
                        GROUPS[section]
                    } else {
                        part.title
                    });
                    if !part.line.is_empty() {
                        made.set_description(Some(&esc(part
                            .line
                            .replace("{phone}", &device.name))));
                    }
                    for key in part.rows {
                        add(&made, key);
                    }
                    made
                })
                .collect(),
        })
        .collect()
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
    if let Some(row) = relay_status_row(crate::device_links::relay_link::RELAY_ENABLED) {
        advanced.add(&row);
    }
    advanced.add(&history_row());
    advanced.add(&system_check_row());
    advanced.add(&logs_row());
    advanced.add(&about_row());
    advanced
}

/// "Pair another device…": the same window as the menu's and Ctrl+N.
fn pair_row() -> adw::ActionRow {
    let row = link_row("pair");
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
    device.add(&switch_row(daemon, &settings, None, "awake"));
    device.add(&switch_row(daemon, &settings, None, "login"));
    device.add(&said_row("name", ""));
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
