//! Sound both ways in the window (F1 A2/A5): the Sound window, opened on Home
//! and in All actions, and coral in-use bars, with Stop, while this computer's
//! sound or microphone goes to the phone or the phone's comes here.

use adw::prelude::*;

use super::DeviceView;
use crate::device_links::daemon::{DaemonCommand, DaemonHandle};

fn send(daemon: &DaemonHandle, device: &DeviceView, what: &str, on: bool) {
    daemon.send(DaemonCommand::Sound(device.id.clone(), what.into(), on));
}

/// Whether `what` is on for this phone (asked or flowing).
pub(super) fn is_on(device: &DeviceView, what: &str) -> bool {
    let Some(sound) = device.sound.as_ref() else {
        return false;
    };
    match what {
        "desk-sound" => sound.sending.is_some(),
        "phone-mic" => sound.hearing.as_deref() == Some("mic"),
        _ => sound.hearing.as_deref() == Some("system"),
    }
}

/// A button that turns `what` on or off, its words following its state.
pub(super) fn toggle(
    daemon: &DaemonHandle,
    device: &DeviceView,
    what: &'static str,
    button: &gtk::Button,
) {
    let (daemon, view) = (daemon.clone(), device.clone());
    button.connect_clicked(move |_| send(&daemon, &view, what, !is_on(&view, what)));
}

/// The three sounds DeskLink carries: what each is, and its line.
const SOUNDS: [(&str, &str, &str); 3] = [
    (
        "phone-sound",
        "Play its sound here",
        "desklink-volume-up-symbolic",
    ),
    (
        "desk-sound",
        "Play this computer's sound there",
        "computer-symbolic",
    ),
    (
        "phone-mic",
        "Use it as this computer's microphone",
        "audio-input-microphone-symbolic",
    ),
];

/// What a sound switch says under its name now.
fn sound_line(device: &DeviceView, what: &str) -> String {
    let waiting = device
        .sound
        .as_ref()
        .is_some_and(|sound| !sound.hearing_live);
    match (what, is_on(device, what)) {
        ("desk-sound", true) => "Playing there now".into(),
        ("desk-sound", false) => "Music, videos and calls from this computer".into(),
        (_, true) if waiting => format!("Tap Allow on {}", device.name),
        ("phone-mic", true) => format!(
            "Choose “{}” in your call app",
            crate::device_links::webrtc::audio::MICROPHONE_NODE_DESCRIPTION
        ),
        ("phone-mic", _) => "For calls and recordings on this computer".into(),
        (_, true) => "Playing here now".into(),
        _ => format!("{} asks you to allow it", device.name),
    }
}

/// Opens [`show`] from the Sound button on Home and in All actions.
pub(super) fn attach_menu(daemon: &DaemonHandle, device: &DeviceView, button: &gtk::Button) {
    let (daemon, shown) = (daemon.clone(), device.clone());
    button.connect_clicked(move |button| {
        // Built when opened, from what is true now.
        let device = daemon.devices().into_iter().find(|now| now.id == shown.id);
        show(&daemon, device.as_ref().unwrap_or(&shown), button);
    });
}

/// The Sound window: the phone's sound here, this computer's there, the
/// phone as a microphone, and calls over Bluetooth, each one switch. The
/// switches follow what really happens while it is open. A window and not a
/// menu: Home is redrawn when a sound starts, and a menu would close with it.
pub(super) fn show(daemon: &DaemonHandle, device: &DeviceView, parent: &impl IsA<gtk::Widget>) {
    use std::cell::Cell;
    use std::rc::Rc;
    // Set while a switch follows the state, so that is not taken for a click.
    let following = Rc::new(Cell::new(false));
    // A click shows at once; the state is believed again a moment later.
    let clicked = Rc::new(Cell::new(None::<std::time::Instant>));
    let group = adw::PreferencesGroup::new();
    let rows: Vec<_> = SOUNDS
        .into_iter()
        .map(|(what, title, icon)| {
            let row = adw::SwitchRow::builder()
                .title(title)
                .subtitle(gtk::glib::markup_escape_text(&sound_line(device, what)))
                .active(is_on(device, what))
                .build();
            row.set_widget_name(&format!("switch:{what}"));
            super::prefs::with_icon(&row, icon);
            let (daemon, view) = (daemon.clone(), device.clone());
            let (following, clicked) = (following.clone(), clicked.clone());
            row.connect_active_notify(move |row| {
                if !following.get() {
                    clicked.set(Some(std::time::Instant::now()));
                    send(&daemon, &view, what, row.is_active());
                }
            });
            group.add(&row);
            (what, row.downgrade())
        })
        .collect();
    let (handle, id) = (daemon.clone(), device.id.clone());
    gtk::glib::timeout_add_local(std::time::Duration::from_millis(500), move || {
        let settling = clicked
            .get()
            .is_some_and(|at| at.elapsed() < std::time::Duration::from_millis(1500));
        let device = handle.devices().into_iter().find(|device| device.id == id);
        for (what, row) in &rows {
            let Some(row) = row.upgrade() else {
                return gtk::glib::ControlFlow::Break;
            };
            if let Some(device) = device.as_ref().filter(|_| !settling) {
                following.set(true);
                row.set_active(is_on(device, what));
                following.set(false);
                let line = gtk::glib::markup_escape_text(&sound_line(device, what));
                if row.subtitle().as_deref() != Some(line.as_str()) {
                    row.set_subtitle(&line);
                }
            }
        }
        gtk::glib::ControlFlow::Continue
    });
    let page = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(18)
        .margin_top(6)
        .margin_bottom(24)
        .margin_start(18)
        .margin_end(18)
        .build();
    page.append(&group);
    // Calls: only a device that has them.
    if !device.lacks("telephony.host") {
        let calls = adw::PreferencesGroup::new();
        calls.add(&super::call_audio::row(daemon, device));
        page.append(&calls);
    }
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&adw::HeaderBar::new());
    toolbar.set_content(Some(
        &gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .child(&page)
            .build(),
    ));
    let dialog = adw::Dialog::builder()
        .title(format!("Sound with {}", device.name))
        .content_width(520)
        .child(&toolbar)
        .build();
    dialog.present(Some(parent));
}

fn bar(
    daemon: &DaemonHandle,
    device: &DeviceView,
    icon: &str,
    headline: String,
    detail: String,
    what: &'static str,
) -> gtk::Box {
    // The kit's live banner, like the "using this computer" strip above it.
    let bar = super::ui_kit::banner::banner(
        super::ui_kit::banner::BannerKind::Live,
        icon,
        &headline,
        Some(&detail),
    );
    // The kit's End look, as on every live bar.
    let stop = super::ui_kit::button(super::ui_kit::ButtonKind::Danger, "Stop", None);
    stop.set_valign(gtk::Align::Center);
    let (daemon, view) = (daemon.clone(), device.clone());
    stop.connect_clicked(move |_| send(&daemon, &view, what, false));
    bar.add_action(&stop);
    bar.root
}

/// The in-use bars: any capture of this computer's sound (coral, A5), and
/// the phone's sound or microphone playing here.
pub(super) fn bars(daemon: &DaemonHandle, device: &DeviceView) -> Vec<gtk::Box> {
    let Some(sound) = device.sound.as_ref() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(source) = sound.sending.as_deref() {
        let (icon, what) = if source == "mic" {
            (
                "audio-input-microphone-symbolic",
                "this computer's microphone",
            )
        } else {
            ("audio-speakers-symbolic", "this computer's sound")
        };
        out.push(bar(
            daemon,
            device,
            icon,
            format!("{} hears {what}", device.name),
            "Sound is being recorded here and sent to the device".to_string(),
            "desk-sound",
        ));
    }
    if let Some(source) = sound.hearing.as_deref() {
        let mic = source == "mic";
        let headline = match (mic, sound.hearing_live) {
            (true, true) => format!("{}'s microphone is in use", device.name),
            (false, true) => format!("Playing {}'s sound", device.name),
            (_, false) => format!("Asking {} for its sound…", device.name),
        };
        let detail = if !sound.hearing_live {
            "Allow it on the device".to_string()
        } else if mic {
            format!(
                "As “{}” for apps here",
                crate::device_links::webrtc::audio::MICROPHONE_NODE_DESCRIPTION
            )
        } else {
            "On this computer's speakers".to_string()
        };
        out.push(bar(
            daemon,
            device,
            if mic {
                "audio-input-microphone-symbolic"
            } else {
                "audio-speakers-symbolic"
            },
            headline,
            detail,
            if mic { "phone-mic" } else { "phone-sound" },
        ));
    }
    out
}
