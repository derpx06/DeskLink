//! Home's Quick panel (canvas): the drop strip and the chips, each with what
//! it needs, and handing off to the phone.
//!
//! Sibling edges: `links` (the send-link dialog).

use super::*;

/// What a quick action does, for a screen reader (its label is its name).
fn describe(button: &gtk::Button, hint: &str) {
    button.update_property(&[gtk::accessible::Property::Description(hint)]);
}

/// A control that cannot be used now: it looks disabled but stays a focus
/// stop, its hint (a tile's) is the short reason, its tooltip the need, and a
/// click says why with the fix. Nothing it would send is wired.
pub(super) fn unavailable(control: &gtk::Button, need: &Need) {
    control.add_css_class("dl-unavailable");
    control.set_tooltip_text(Some(&need.title));
    if let Some(hint) = named_widgets(control.upcast_ref(), "")
        .into_iter()
        .find(|w| w.has_css_class("dl-tile-hint"))
        .and_downcast::<gtk::Label>()
    {
        hint.set_label(crate::window::requirements::short(need));
    }
    control.update_property(&[gtk::accessible::Property::Description(&format!(
        "Unavailable. {}",
        need.title
    ))]);
    let need = need.clone();
    control.connect_clicked(move |control| crate::window::requirements::explain(control, &need));
}

/// The Quick panel's body (canvas): a drop-zone strip ("Drop files here to
/// send", a Choose pill) and one row of pill chips, Clipboard, Photo, Sound,
/// Ring, Lock and Hand off, for what this build and the phone can do, sharing the row.
pub(super) fn tiles(daemon: &DaemonHandle, device: &DeviceView) -> gtk::Box {
    let kind = device_type_label(&device.device_type);
    let root = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(10)
        .hexpand(true)
        .build();
    root.set_widget_name("tile-row");
    let phone = PhoneFacts::from_device(device);
    let blocked = |feature| blocker(feature, &phone);
    if desktop_sends(PACKET_TYPE_SHARE_REQUEST) {
        let disc = gtk::Box::builder()
            .valign(gtk::Align::Center)
            .css_classes(["home-q-disc"])
            .build();
        disc.append(
            &gtk::Image::builder()
                .icon_name("desklink-arrow-upward-symbolic")
                .accessible_role(gtk::AccessibleRole::Presentation)
                .build(),
        );
        let words = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .valign(gtk::Align::Center)
            .hexpand(true)
            .build();
        words.append(
            &gtk::Label::builder()
                .label("Drop files here to send")
                .xalign(0.0)
                .wrap(true)
                .css_classes(["home-q-label"])
                .build(),
        );
        // The line under the name; `unavailable` swaps it for the reason.
        words.append(
            &gtk::Label::builder()
                .label("or choose them from this computer")
                .xalign(0.0)
                .wrap(true)
                .css_classes(["home-q-hint", "dl-tile-hint"])
                .build(),
        );
        let content = gtk::Box::builder().spacing(14).build();
        content.append(&disc);
        content.append(&words);
        content.append(
            &gtk::Label::builder()
                .label("Choose")
                .valign(gtk::Align::Center)
                .css_classes(["home-q-choose"])
                .build(),
        );
        let send = gtk::Button::builder()
            .css_classes(["home-q", "lead"])
            .child(&content)
            .tooltip_text(format!("Send files to {} (Ctrl+O)", device.name))
            .build();
        send.set_widget_name("home-q-send");
        send.update_property(&[gtk::accessible::Property::Label("Send files")]);
        match blocked(Feature::Send(PACKET_TYPE_SHARE_REQUEST)) {
            Some(need) => unavailable(&send, &need),
            None => {
                let (daemon, id) = (daemon.clone(), device.id.clone());
                send.connect_clicked(move |button| pick_and_send_files(&daemon, &id, button));
            }
        }
        // A real drop target: files dropped on the strip go to this device.
        {
            let (daemon, id, strip) = (daemon.clone(), device.id.clone(), send.downgrade());
            super::super::accept_dropped_files_hover(
                &send,
                move || Some((daemon.clone(), id.clone())),
                move |over| {
                    if let Some(strip) = strip.upgrade() {
                        if over {
                            strip.add_css_class("drop-target");
                        } else {
                            strip.remove_css_class("drop-target");
                        }
                    }
                },
            );
        }
        root.append(&send);
    }
    // Wraps: chips squeezed into one line lose their names ("Clipb…").
    let chips = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .homogeneous(true)
        .min_children_per_line(2)
        .max_children_per_line(5)
        .column_spacing(8)
        .row_spacing(8)
        .hexpand(true)
        .css_classes(["home-q-chips"])
        .build();
    chips.set_widget_name("home-q-chips");
    let clipboard_type = crate::device_links::packet::PACKET_TYPE_CLIPBOARD;
    if desktop_sends(clipboard_type) {
        let clip = chip("desklink-content-paste-symbolic", "Clipboard");
        clip.set_tooltip_text(Some(&format!(
            "Send this computer's clipboard to {}",
            device.name
        )));
        match blocked(Feature::Send(clipboard_type)) {
            Some(need) => unavailable(&clip, &need),
            None => {
                clip.connect_clicked(|button| {
                    if let Some(window) = button.root().and_downcast::<DesklinkWindow>() {
                        window.quick_action(QuickAction::Clipboard);
                    }
                });
            }
        }
        super::add_wrapped(&chips, &clip);
    }
    // A computer has no camera to hold up.
    if desktop_sends(PACKET_TYPE_MOUSEPAD_REQUEST)
        && !crate::peer_words::is_computer(&device.device_type)
    {
        let photo = chip("desklink-photo-camera-symbolic", "Photo");
        photo.set_tooltip_text(Some(&format!(
            "A photo, scan or QR code from {}'s camera",
            device.name
        )));
        match blocked(Feature::Send(PACKET_TYPE_MOUSEPAD_REQUEST)) {
            Some(need) => unavailable(&photo, &need),
            None => crate::window::insert::attach_menu(daemon, device, &photo),
        }
        super::add_wrapped(&chips, &photo);
    }
    // Sound both ways and calls: one menu, lit while something plays.
    if desktop_sends(PACKET_TYPE_MOUSEPAD_REQUEST) {
        let sound = chip("desklink-volume-up-symbolic", "Sound");
        sound.set_tooltip_text(Some(&format!(
            "Play {}'s sound here, this computer's there, or take calls here",
            device.name
        )));
        if device
            .sound
            .as_ref()
            .is_some_and(|sound| sound.sending.is_some() || sound.hearing.is_some())
        {
            sound.add_css_class("on");
        }
        match blocked(Feature::Send(PACKET_TYPE_MOUSEPAD_REQUEST)) {
            Some(need) => unavailable(&sound, &need),
            None => crate::window::sound::attach_menu(daemon, device, &sound),
        }
        super::add_wrapped(&chips, &sound);
    }
    if desktop_sends(PACKET_TYPE_FINDMYPHONE_REQUEST) {
        let ring = chip("desklink-ring-volume-symbolic", "Ring");
        describe(&ring, "Find it");
        ring.set_tooltip_text(Some(&format!("Ring {kind}")));
        match blocked(Feature::Send(PACKET_TYPE_FINDMYPHONE_REQUEST)) {
            Some(need) => unavailable(&ring, &need),
            None => {
                ring.connect_clicked(|button| {
                    if let Some(window) = button.root().and_downcast::<DesklinkWindow>() {
                        window.quick_action(QuickAction::Ring);
                    }
                });
            }
        }
        super::add_wrapped(&chips, &ring);
    }
    if desktop_sends(PACKET_TYPE_LOCK_REQUEST) {
        let lock = chip("desklink-lock-symbolic", "Lock");
        lock.set_tooltip_text(Some(&format!("Lock {kind}")));
        match blocked(Feature::Send(PACKET_TYPE_LOCK_REQUEST)) {
            Some(need) => unavailable(&lock, &need),
            None => {
                lock.connect_clicked(|button| {
                    if let Some(window) = button.root().and_downcast::<DesklinkWindow>() {
                        window.quick_action(QuickAction::Lock);
                    }
                });
            }
        }
        super::add_wrapped(&chips, &lock);
    }
    {
        let hand = chip("desklink-terminal-symbolic", "Hand off");
        hand.set_tooltip_text(Some(&format!(
            "Lock this computer and carry on in its terminal on {}",
            device.name
        )));
        match blocked(Feature::HandOff) {
            Some(need) => unavailable(&hand, &need),
            None => {
                let (id, name) = (device.id.clone(), device.name.clone());
                hand.connect_clicked(move |button| {
                    if let Some(window) = button.root().and_downcast::<DesklinkWindow>() {
                        hand_off(&window, &id, &name);
                    }
                });
            }
        }
        super::add_wrapped(&chips, &hand);
    }
    // Glide is off until someone turns it on: this is where, one click. Shown
    // when this computer can glide and the phone takes the pointer; why it
    // cannot is told in the phone's Settings page.
    {
        use crate::device_links::glide::{status, Availability, Edge};
        if !device.lacks("glide.receive") && status().availability == Availability::Available {
            let current = crate::device_links::config::app_settings()
                .glide
                .filter(|glide| glide.device == device.id)
                .map(|glide| glide.edge);
            let blocked = crate::device_links::glide::why_for(
                device,
                &crate::device_links::config::app_settings(),
            );
            let glide = chip(
                "input-mouse-symbolic",
                &match &blocked {
                    Some(why) => format!("Glide · {}", why.short),
                    None => "Glide".to_string(),
                },
            );
            let why = blocked
                .map(|why| format!("\n{}", why.words))
                .unwrap_or_default();
            glide.set_tooltip_text(Some(&format!(
                "Move this computer's pointer onto {} and back by crossing the screen edge{why}",
                device.name
            )));
            let pressed = |button: &gtk::Button, on: bool| {
                if on {
                    button.add_css_class("on");
                } else {
                    button.remove_css_class("on");
                }
                button.update_property(&[gtk::accessible::Property::Description(if on {
                    "On. Press to turn Glide off."
                } else {
                    "Off. Press to turn Glide on."
                })]);
            };
            pressed(&glide, current.is_some());
            let (daemon, id) = (daemon.clone(), device.id.clone());
            glide.connect_clicked(move |button| {
                let on = !button.has_css_class("on");
                pressed(button, on);
                daemon.send(DaemonCommand::SetGlide(
                    id.clone(),
                    on.then_some(current.unwrap_or(Edge::Right)),
                ));
            });
            super::add_wrapped(&chips, &glide);
        }
    }
    // Six make 3 + 3 and seven 4 + 3, never a lone one under the rest.
    if chips.child_at_index(6).is_some() {
        chips.set_max_children_per_line(4);
    } else if chips.child_at_index(5).is_some() {
        chips.set_max_children_per_line(3);
    }
    chips.set_visible(chips.first_child().is_some());
    root.append(&chips);
    root
}

/// A pill chip: the icon and its name, centred.
fn chip(icon: &str, label: &str) -> gtk::Button {
    let content = gtk::Box::builder()
        .spacing(6)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .build();
    content.append(
        &gtk::Image::builder()
            .icon_name(icon)
            .css_classes([super::super::ui_kit::hue(icon)])
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build(),
    );
    content.append(
        &gtk::Label::builder()
            .label(label)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes(["home-q-label"])
            .build(),
    );
    let button = gtk::Button::builder()
        .css_classes(["home-q"])
        .child(&content)
        .build();
    button.update_property(&[gtk::accessible::Property::Label(label)]);
    button
}

pub(super) use crate::present::terminals::no_terminal_words;

/// Hand off (the Home tile, the palette): lock here and carry on in the
/// newest terminal the phone may see. With none (a terminal opened here is
/// private until it is made public), a small prompt offers to start one for
/// the phone, and then hands it off.
pub(in crate::window) fn hand_off(window: &DesklinkWindow, phone_id: &str, phone: &str) {
    if let Some(why) = crate::device_links::desk_features::handoff_refusal(phone_id, phone) {
        window.show_feature_toast(&why);
        return;
    }
    if crate::device_links::pty::registry::newest_session_for(phone_id).is_some() {
        gtk::prelude::WidgetExt::activate_action(window, "app.lock-hand-off", None).ok();
        return;
    }
    let (heading, body, start) = no_terminal_words(phone);
    let dialog = crate::window::ui_kit::alert(Some(heading), Some(&body));
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("start", start);
    dialog.set_response_appearance("start", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("start"));
    dialog.set_close_response("cancel");
    let weak = window.downgrade();
    let phone_id = phone_id.to_string();
    dialog.connect_response(Some("start"), move |_, _| {
        let Some(window) = weak.upgrade() else {
            return;
        };
        // No terminal app: nothing would open here, so the computer is not locked.
        if !crate::device_links::pty::desk::terminal_app_available() {
            window.show_feature_toast("No terminal app found. Install one");
            return;
        }
        // Registered before `done` runs, so the hand-off finds it.
        let owner = Some(phone_id.clone());
        window.start_desk_terminal(None, owner, "Could not start a terminal", |window| {
            gtk::prelude::WidgetExt::activate_action(window, "app.lock-hand-off", None).ok();
            window.refresh_soon();
        });
    });
    dialog.present(Some(window));
}

/// Whether this build of DeskLink sends `packet` at all (a feature it has).
pub(super) fn desktop_sends(packet: &str) -> bool {
    crate::device_links::features::FeatureRegistry::desktop()
        .outgoing_capabilities()
        .iter()
        .any(|capability| capability == packet)
}
