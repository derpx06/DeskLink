//! Home's quick actions: one row of buttons (the column count by width when
//! it wraps), each with what it needs, the More button, and handing off to
//! the phone.
//!
//! Sibling edges: `links` (the send-link dialog).

use super::*;

/// The gap between tiles, px.
const TILE_GAP: i32 = 12;

/// How many tiles a row of `width` px holds when each needs `tile` px: four
/// (the shortcut grid has eight, two rows of four), or two when four do not
/// fit; both divide 8, so there is never an orphan tile on a line of its own.
pub(in crate::window) fn tile_columns(width: i32, tile: i32) -> u32 {
    if 4 * tile.max(1) + 3 * TILE_GAP <= width {
        4
    } else {
        2
    }
}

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

/// The shortcuts: Clipboard, Link, Notes, Bucket, Ring, the phone's screen,
/// Hand off and More, four by two (`apply_tile_columns`). Send files is the
/// hero's primary button.
pub(super) fn tiles(daemon: &DaemonHandle, device: &DeviceView) -> gtk::FlowBox {
    let kind = device_type_label(&device.device_type);
    let flow = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .homogeneous(true)
        .hexpand(true)
        .halign(gtk::Align::Fill)
        .min_children_per_line(4)
        .max_children_per_line(4)
        .column_spacing(TILE_GAP as u32)
        .row_spacing(TILE_GAP as u32)
        .build();
    flow.set_widget_name("tile-row");
    let add = |tile: &gtk::Button| {
        flow.append(tile);
        if let Some(cell) = tile.parent() {
            cell.set_focusable(false);
        }
    };
    let phone = PhoneFacts::from_device(device);
    let blocked = |feature| blocker(feature, &phone);
    // Shortcuts: Clipboard, Link, Notes, Bucket, the screen, Ring, Hand off, More.
    let clipboard_type = crate::device_links::packet::PACKET_TYPE_CLIPBOARD;
    if desktop_sends(clipboard_type) {
        let clip = quick_tile("desklink-content-paste-symbolic", "Clipboard", "blue");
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
        add(&clip);
    }
    // Link: a web address to open on the phone.
    if desktop_sends(crate::device_links::packet::PACKET_TYPE_SHARE_REQUEST) {
        let link = quick_tile("desklink-link-symbolic", "Link", "green");
        describe(&link, "Open a web address on the phone");
        link.set_tooltip_text(Some(&format!("Open a link on {}", device.name)));
        match blocked(Feature::Send(PACKET_TYPE_SHARE_REQUEST)) {
            Some(need) => unavailable(&link, &need),
            None => {
                let (daemon, id, name) = (daemon.clone(), device.id.clone(), device.name.clone());
                link.connect_clicked(move |button| {
                    show_send_link_dialog(daemon.clone(), id.clone(), &name, button);
                });
            }
        }
        add(&link);
    }
    // Notes and the Bucket are here, on this computer: always available.
    let notes = quick_tile("desklink-edit-note-symbolic", "Notes", "amber");
    notes.set_tooltip_text(Some("Start a note"));
    notes.connect_clicked(|button| {
        if let Some(window) = button.root().and_downcast::<DesklinkWindow>() {
            window.new_note();
        }
    });
    add(&notes);
    let bucket = quick_tile("desklink-inventory-symbolic", "Bucket", "purple");
    bucket.set_tooltip_text(Some("Open the Bucket in Files"));
    bucket.set_action_name(Some("win.show-page"));
    bucket.set_action_target_value(Some(&"files".to_variant()));
    add(&bucket);
    if desktop_sends(PACKET_TYPE_MOUSEPAD_REQUEST) {
        let need = blocked(Feature::Send(PACKET_TYPE_MOUSEPAD_REQUEST));
        let screen = quick_tile(
            "desklink-mobile-screen-share-symbolic",
            &format!("{kind} screen"),
            "blue",
        );
        describe(&screen, "See and control it");
        screen.set_tooltip_text(Some(&format!("Show {kind} Screen")));
        match &need {
            Some(need) => unavailable(&screen, need),
            None => {
                let (screen_daemon, id) = (daemon.clone(), device.id.clone());
                screen.connect_clicked(move |button| {
                    if let Some(root) = button.root().and_downcast::<gtk::Window>() {
                        crate::remote_control::show_remote_control_dialog(
                            screen_daemon.clone(),
                            id.clone(),
                            &root,
                        );
                    }
                });
            }
        }
        add(&screen);
    }
    if desktop_sends(PACKET_TYPE_FINDMYPHONE_REQUEST) {
        let ring = quick_tile(
            "desklink-ring-volume-symbolic",
            &format!("Ring {}", kind.to_lowercase()),
            "pink",
        );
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
        add(&ring);
    }
    // Walk away: lock here, carry on from the phone, in the newest terminal.
    let hand_off = quick_tile("desklink-lock-symbolic", "Hand off", "green");
    describe(&hand_off, "Continue on phone");
    hand_off.set_tooltip_text(Some(&format!(
        "Lock this computer and open the newest terminal on {}",
        device.name
    )));
    match blocked(Feature::HandOff) {
        Some(need) => unavailable(&hand_off, &need),
        // Drawn as usable with or without an open terminal: with none, the
        // click offers to start one (no terminal is not a blocker).
        None => {
            let name = device.name.clone();
            hand_off.connect_clicked(move |button| {
                if let Some(window) = button.root().and_downcast::<DesklinkWindow>() {
                    self::hand_off(&window, &name);
                }
            });
        }
    }
    add(&hand_off);
    add(&all_actions_tile());

    flow
}

/// "All actions": the page that has every action (Lock, nudge, send a link
/// and the rest).
fn all_actions_tile() -> gtk::Button {
    let all = quick_tile("desklink-more-horiz-symbolic", "All actions", "grey");
    all.set_widget_name("home-see-all");
    describe(&all, "Every action DeskLink has for this phone");
    all.set_tooltip_text(Some("Every action DeskLink has for this phone"));
    all.set_action_name(Some("win.show-page"));
    all.set_action_target_value(Some(&"actions".to_variant()));
    all
}

/// The small prompt Hand off shows with no open terminal: (heading, body,
/// button).
pub(super) fn no_terminal_words(phone: &str) -> (&'static str, String, &'static str) {
    (
        "No terminal to hand off",
        format!(
            "Start one now? DeskLink starts a shared terminal, then locks this computer and \
             opens it on {phone}."
        ),
        "Start one",
    )
}

/// Hand off (the Home tile, the palette): lock here and carry on in the
/// newest terminal on the phone. With no open terminal, a small prompt
/// offers to start one, and then hands it off.
pub(in crate::window) fn hand_off(window: &DesklinkWindow, phone: &str) {
    if crate::device_links::pty::registry::newest_session().is_some() {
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
    dialog.connect_response(Some("start"), move |_, _| {
        let Some(window) = weak.upgrade() else {
            return;
        };
        match crate::device_links::pty::desk::new_desk_session() {
            // Registered before this returns, so the hand-off finds it.
            Ok(_) => {
                gtk::prelude::WidgetExt::activate_action(&window, "app.lock-hand-off", None).ok();
                window.refresh_soon();
            }
            Err(error) => {
                eprintln!("[UI] Could not start a terminal: {error}");
                window.show_feature_toast("Could not start a terminal");
            }
        }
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
