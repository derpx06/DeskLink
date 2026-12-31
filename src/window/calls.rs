//! The phone's calls in the window: a card on the phone's overview, the same
//! card as a bar over every other page, and the ringing and missed-call
//! notifications. Answer, Decline, Silence, Mute and End go to the phone as
//! `desklink.telephony.request`; what it does comes back as its next
//! snapshot.

use std::cell::{Cell, RefCell};
use std::time::Instant;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::glib;

use super::ui_kit::{icon_button, icon_square, ButtonKind, Tone};
use super::{can_send_feature, named_widgets, wrapped};
use super::{DesklinkWindow, DeviceView};
use crate::device_links::daemon::{DaemonCommand, DaemonHandle};
use crate::device_links::device::CallState;
use crate::device_links::packet::PACKET_TYPE_TELEPHONY_REQUEST;
use crate::present::calls::*;
use crate::present::messages::{calls::shown_here, Tell};

thread_local! {
    /// Calls answered from this computer (shown the audio hint).
    static ANSWERED_HERE: RefCell<std::collections::HashSet<String>> = RefCell::default();
    /// The calls that are up, for the "Call ended" summary.
    static ENDS: RefCell<Ends> = RefCell::default();
}

fn now_ms() -> i64 {
    glib::real_time() / 1000
}

/// The picture and the kind of button for an action (Answer has its own green, `#0B7A59`, white on it 5.33:1).
fn dress(action: &str, look: Look) -> (&'static str, ButtonKind) {
    let icon = match action {
        "silence" => "desklink-volume-mute-symbolic",
        "mute" | "unmute" => "desklink-mic-symbolic",
        _ => "desklink-call-symbolic",
    };
    let kind = match look {
        Look::Answer => ButtonKind::Primary,
        Look::End => ButtonKind::Danger,
        Look::Plain => ButtonKind::Tonal,
    };
    (icon, kind)
}

const TALK_HERE: &str = "Talk here";
const TALK_HERE_ICON: &str = "desklink-desktop-windows-symbolic";

/// The call as a card (`compact`: the bar over other pages; `icons`: its
/// buttons without words, for a page with no room for them).
pub(super) fn card(
    daemon: &DaemonHandle,
    device: &DeviceView,
    compact: bool,
    icons: bool,
) -> Option<gtk::Box> {
    if !device.feature_transport_ready || !shown_here() {
        return None;
    }
    let status = device.call_status.as_ref()?;
    let call = status.primary();
    let ringing = ringing_here(call);
    let card = gtk::Box::builder()
        .spacing(12)
        .css_classes(["call-card"])
        .build();
    if compact {
        card.add_css_class("compact");
    } else {
        // On a narrow page the buttons go under the caller.
        card.set_widget_name("responsive");
    }
    if ringing {
        card.add_css_class("ringing");
    }
    let icon = icon_square("desklink-call-symbolic", Tone::Success);
    icon.add_css_class("call-icon");
    // The ring pulses, unless the user turned animations off (GNOME's
    // "Reduce animation" sets this).
    if ringing
        && gtk::Settings::default().is_some_and(|settings| settings.is_gtk_enable_animations())
    {
        icon.add_css_class("pulse");
    }
    card.append(&icon);
    let words = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(2)
        .hexpand(true)
        .valign(gtk::Align::Center)
        .build();
    let caller = call.caller();
    // Who is calling and what it is are what the person came for: two lines
    // each before anything is cut (the whole text is then a tooltip).
    let who = wrapped(
        &caller,
        &[if compact { "heading" } else { "dl-card-title" }],
    );
    who.set_lines(2);
    who.set_ellipsize(gtk::pango::EllipsizeMode::End);
    super::tooltip_when_cut(&who);
    words.append(&who);
    let detail = wrapped(
        &detail_words(&device.name, status, now_ms()),
        &["dl-secondary"],
    );
    detail.set_lines(3);
    detail.set_ellipsize(gtk::pango::EllipsizeMode::End);
    super::tooltip_when_cut(&detail);
    if let (CallState::Talking, Some(started)) = (call.state, call.started_at) {
        detail.set_widget_name(&format!("call-timer:{started}"));
    }
    words.append(&detail);
    let answered = ANSWERED_HERE.with(|set| set.borrow().contains(&call.call_id));
    let here = crate::device_links::calls::here(&device.id);
    if let Some(hint) = audio_hint(answered, call.state, here, true) {
        words.append(&wrapped(hint, &["dl-secondary"]));
    }
    card.append(&words);
    card.update_property(&[gtk::accessible::Property::Label(&format!(
        "{caller}, {}",
        detail_words(&device.name, status, now_ms())
    ))]);
    let can = can_send_feature(device, PACKET_TYPE_TELEPHONY_REQUEST);
    // On a narrow page the buttons wrap under the caller.
    let actions = super::overview::wrap_row(1, 3);
    actions.set_column_spacing(8);
    actions.set_row_spacing(8);
    if !compact {
        actions.set_widget_name("hero-wrap");
    }
    for (action, label, look) in buttons(status) {
        let (icon, kind) = dress(action, look);
        // The bar over other pages stays one line at any width: icons only
        // where it is narrow, their words in the tooltip and for screen readers.
        let button = if icons {
            icon_button(icon, label)
        } else {
            super::ui_kit::button(kind, label, Some(icon))
        };
        match look {
            Look::Answer => {
                button.remove_css_class("dl-btn-primary");
                button.add_css_class("call-answer");
            }
            Look::End => button.add_css_class("call-danger"),
            Look::Plain => {}
        }
        button.set_sensitive(can);
        if !can {
            button.set_tooltip_text(Some("Update DeskLink on the phone to answer here"));
        }
        if let Some(keys) = key_hint(action) {
            if can {
                button.set_tooltip_text(Some(&format!("{label} ({keys})")));
            }
            button.update_property(&[gtk::accessible::Property::KeyShortcuts(keys)]);
        }
        let (daemon, id) = (daemon.clone(), device.id.clone());
        let call_id = call.call_id.clone();
        button.connect_clicked(move |_| {
            if action == "answer" {
                ANSWERED_HERE.with(|set| set.borrow_mut().insert(call_id.clone()));
            }
            daemon.send(DaemonCommand::Telephony(
                id.clone(),
                action.to_string(),
                None,
            ))
        });
        super::overview::add_wrapped(&actions, &button);
    }
    if offers_talk_here(call.state, here, device.lacks("telephony.host")) {
        let button = if icons {
            icon_button(TALK_HERE_ICON, TALK_HERE)
        } else {
            super::ui_kit::button(ButtonKind::Tonal, TALK_HERE, Some(TALK_HERE_ICON))
        };
        let (daemon, device) = (daemon.clone(), device.clone());
        button.connect_clicked(move |button| {
            super::call_audio::talk_here(&daemon, &device, button);
        });
        super::overview::add_wrapped(&actions, &button);
    }
    card.append(&actions);
    Some(card)
}

/// The bar over every page but that phone's own overview (which has the
/// card), redrawn when the call changes; its timer ticks in place.
pub(super) fn update_bar(win: &DesklinkWindow, daemon: &DaemonHandle, devices: &[DeviceView]) {
    announce_ends(win, devices);
    let imp = win.imp();
    let on_overview = |device: &DeviceView| {
        imp.page.borrow().as_str() == "home"
            && imp.selected_device_id.borrow().as_deref() == Some(device.id.as_str())
    };
    if let Some(device) = calling(devices) {
        crate::device_links::calls::check_here(&device.id);
    }
    let shown = calling(devices).filter(|device| !on_overview(device));
    let icons = imp.narrow.get() || imp.compact.get();
    let key = shown
        .map(|device| {
            let here = crate::device_links::calls::here(&device.id);
            serde_json::to_string(&(&device.id, &device.call_status, here, icons))
                .unwrap_or_default()
        })
        .unwrap_or_default();
    if *imp.call_bar_key.borrow() != key {
        imp.call_bar_key.replace(key);
        match shown.and_then(|device| card(daemon, device, true, icons)) {
            Some(bar) => {
                bar.set_margin_start(12);
                bar.set_margin_end(12);
                bar.set_margin_top(6);
                bar.set_margin_bottom(6);
                imp.call_bar.set_child(Some(&bar));
                imp.call_bar.set_reveal_child(true);
            }
            None => imp.call_bar.set_reveal_child(false),
        }
    }
    tick(&imp.call_bar.clone().upcast());
    if let Some((_, body)) = imp.bodies.borrow().get("home").cloned() {
        tick(&body.upcast());
    }
}

/// Moves every call timer under `root` to now.
fn tick(root: &gtk::Widget) {
    for widget in named_widgets(root, "call-timer:") {
        let Some(label) = widget.downcast_ref::<gtk::Label>() else {
            continue;
        };
        let Ok(started) = widget
            .widget_name()
            .trim_start_matches("call-timer:")
            .parse::<i64>()
        else {
            continue;
        };
        let text = label.label();
        // "On a call · 1:05 · …": only the time moves.
        let mut parts: Vec<String> = text.split(" · ").map(str::to_string).collect();
        if parts.len() >= 2 {
            parts[1] = timer_words(started, now_ms());
            let updated = parts.join(" · ");
            if updated != text {
                label.set_label(&updated);
            }
        }
    }
}

/// One soft chime from the sound theme, never blocking; silent where no
/// player exists.
fn ring_sound() {
    let _ = std::process::Command::new("canberra-gtk-play")
        .args(["-i", "phone-incoming-call", "-V", "-6"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|mut child| std::thread::spawn(move || drop(child.wait())));
}

/// Says how each call ended (its length, or that contact was lost).
fn announce_ends(win: &DesklinkWindow, devices: &[DeviceView]) {
    for (call, words) in ENDS.with(|ends| ends.borrow_mut().look(devices, now_ms())) {
        ANSWERED_HERE.with(|set| set.borrow_mut().remove(&call.call_id));
        win.show_feature_toast(&words);
    }
}

/// Whether `key` belongs to what has the keyboard rather than to a call: the
/// person is typing (a field, a note, a terminal), or a button in focus would
/// be pressed by it (Enter on Decline must not answer).
fn key_is_the_focus_ones(focus: &gtk::Widget, key: &str) -> bool {
    let terminal = glib::Type::from_name("VteTerminal").is_some_and(|vte| focus.type_().is_a(vte));
    terminal
        || focus.is::<gtk::Editable>()
        || focus.is::<gtk::TextView>()
        || focus.ancestor(gtk::Text::static_type()).is_some()
        || focus.ancestor(gtk::Popover::static_type()).is_some()
        || (matches!(key, "Return" | "KP_Enter") && focus.is::<gtk::Actionable>())
}

/// Keys on the whole window act on a ringing or live call, unless the
/// person is typing or a dialog is open (Esc closes that).
pub(super) fn install_shortcuts(win: &DesklinkWindow) {
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = win.downgrade();
    keys.connect_key_pressed(move |_, key, _, state| {
        let Some(win) = weak.upgrade() else {
            return glib::Propagation::Proceed;
        };
        if state.intersects(
            gtk::gdk::ModifierType::CONTROL_MASK
                | gtk::gdk::ModifierType::ALT_MASK
                | gtk::gdk::ModifierType::SUPER_MASK,
        ) || win.visible_dialog().is_some()
        {
            return glib::Propagation::Proceed;
        }
        let Some(name) = key.name() else {
            return glib::Propagation::Proceed;
        };
        if gtk::prelude::GtkWindowExt::focus(&win)
            .is_some_and(|focus| key_is_the_focus_ones(&focus, &name))
        {
            return glib::Propagation::Proceed;
        }
        let (Some(daemon), devices) = (win.daemon(), win.paired_devices()) else {
            return glib::Propagation::Proceed;
        };
        let Some(device) = calling(&devices) else {
            return glib::Propagation::Proceed;
        };
        let Some(status) = device.call_status.as_ref() else {
            return glib::Propagation::Proceed;
        };
        let talking = status.primary().state == CallState::Talking;
        match shortcut_action(&name, status.ringing().is_some(), talking, status.muted) {
            Some(action) if can_send_feature(device, PACKET_TYPE_TELEPHONY_REQUEST) => {
                if action == "answer" {
                    if let Some(call) = status.ringing() {
                        ANSWERED_HERE.with(|set| set.borrow_mut().insert(call.call_id.clone()));
                    }
                }
                daemon.send(DaemonCommand::Telephony(
                    device.id.clone(),
                    action.to_string(),
                    None,
                ));
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        }
    });
    win.add_controller(keys);
}

/// The ringing calls as the desktop's own notifications, and the ring itself.
pub(super) fn notify(win: &DesklinkWindow, devices: &[DeviceView]) {
    let (rings, over) = win.imp().ringing.borrow_mut().look(devices);
    for id in over {
        win.tell(Tell::Unsay(id));
    }
    // The top-bar extension shows its own.
    if crate::shell_dbus::client_handles("calls") {
        return;
    }
    for ring in rings {
        win.tell(Tell::Say(ring.message));
        let banners = crate::device_links::dnd::desk_state().map(|quiet| !quiet);
        let wanted = crate::device_links::config::app_settings().ring_on_computer;
        if ring.first && should_ring(wanted, shown_here(), banners) {
            ring_sound();
        }
    }
}

thread_local! {
    static DIAL_ASKED: Cell<Option<Instant>> = const { Cell::new(None) };
    static DIAL_DIALOG: RefCell<Option<glib::WeakRef<adw::AlertDialog>>> = const { RefCell::new(None) };
}

/// The selected phone's id if it can place calls now: what a pad opened on
/// that phone dials with (otherwise any phone that can, `pick_phone`).
pub(super) fn selected_caller(win: &DesklinkWindow) -> Option<String> {
    use adw::subclass::prelude::ObjectSubclassIsExt;
    let id = win.selected_id()?;
    let daemon = win.imp().daemon.borrow().clone()?;
    pick_phone(daemon.devices(), Some(&id)).map(|device| device.id)
}

/// Asks before calling `number` from a link (`tel:`), `desklink --dial`, the
/// search provider, a missed-call button or a contact: a web page, or any
/// process on the session bus, can start a call request without the user
/// meaning to. Every dial goes through here and nowhere else. The default
/// answer is Cancel, so a stray Enter never places a call. With `phone`, that
/// phone places the call; else the first that can,
/// by name then id.
pub(crate) fn confirm_dial(win: &DesklinkWindow, number: &str, phone: Option<&str>) {
    confirm_telephony(win, number, phone, "dial");
}

/// The same question for a text message: the phone opens its composer for
/// `number`, so a session-bus caller cannot do it unasked either.
pub(crate) fn confirm_message(win: &DesklinkWindow, number: &str, phone: Option<&str>) {
    confirm_telephony(win, number, phone, "message");
}

fn confirm_telephony(
    win: &DesklinkWindow,
    number: &str,
    phone: Option<&str>,
    action: &'static str,
) {
    let Some(daemon) = win.imp().daemon.borrow().clone() else {
        return;
    };
    let open = DIAL_DIALOG.with(|slot| {
        slot.borrow()
            .as_ref()
            .and_then(glib::WeakRef::upgrade)
            .is_some_and(|dialog| dialog.is_mapped())
    });
    let now = Instant::now();
    let number = match admit(number, open, DIAL_ASKED.with(Cell::get), now) {
        Admit::Ask(number) => number,
        Admit::NotANumber => {
            win.show_feature_toast("That is not a phone number");
            return;
        }
        Admit::Refused(why) => {
            win.show_feature_toast(why);
            return;
        }
        Admit::Throttled => {
            win.show_feature_toast(TOO_MANY_CALLS);
            return;
        }
        Admit::Open => return,
    };
    // Only a request that will be asked uses up the allowance.
    DIAL_ASKED.with(|last| last.set(Some(now)));
    let wanted = phone;
    let devices = daemon.devices();
    let phone = pick_phone(devices.clone(), wanted);
    let Some(phone) = phone else {
        let dialog = crate::window::ui_kit::alert(
            Some("No phone to call with"),
            Some(&nobody(&devices, wanted)),
        );
        dialog.add_response("close", "_Close");
        dialog.present(Some(win));
        return;
    };
    let (title, body, button) = question(&number, &phone.name, action);
    let dialog = crate::window::ui_kit::alert(Some(&title), Some(&body));
    dialog.add_response("cancel", "_Cancel");
    dialog.add_response("go", &format!("_{button}"));
    dialog.set_response_appearance("go", adw::ResponseAppearance::Suggested);
    // Cancel is the default: Enter or Space never places a call.
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    DIAL_DIALOG.with(|slot| *slot.borrow_mut() = Some(dialog.downgrade()));
    dialog.connect_response(Some("go"), move |_, _| {
        if action == "dial" {
            crate::device_links::dial_recents::add(&phone.id, &number);
        }
        daemon.send(DaemonCommand::Telephony(
            phone.id.clone(),
            action.to_string(),
            Some(number.clone()),
        ));
    });
    dialog.present(Some(win));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_links::device::{CallStatus, PhoneCall};

    fn status(state: CallState, incoming: bool, muted: bool) -> CallStatus {
        CallStatus {
            calls: vec![PhoneCall {
                call_id: "1".into(),
                state,
                contact_name: Some("Alice".into()),
                number: Some("+1 555 0100".into()),
                started_at: Some(1_000),
                incoming,
            }],
            muted,
            silenced: false,
        }
    }

    /// Nothing but the confirmation starts a dial: the only production files
    /// that mention both the `"dial"` verb and a telephony command are this
    /// one (which asks first) and `application/`, whose `app.call` hands a
    /// dial to the same confirmation (`call_action_kind`).
    #[test]
    fn only_the_confirmation_dialog_places_a_call() {
        fn scan(dir: &std::path::Path, found: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    scan(&path, found);
                } else if path.extension().is_some_and(|ext| ext == "rs")
                    && !crate::source_scan::is_test_file(&path)
                {
                    let text = std::fs::read_to_string(&path).unwrap();
                    // Production code only: every `#[cfg(test)]` item left out.
                    let text = crate::source_scan::production(&text);
                    if text.contains("\"dial\"") && text.contains("Telephony(") {
                        found.push(path.display().to_string());
                    }
                }
            }
        }
        let mut found = Vec::new();
        scan(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut found,
        );
        found.sort();
        assert!(
            found.iter().any(|path| path.ends_with("window/calls.rs")),
            "{found:?}"
        );
        assert!(
            found.iter().all(|path| path.ends_with("window/calls.rs")
                || path.contains("/src/application/")),
            "{found:?}"
        );
    }

    #[test]
    fn the_call_bar_has_labelled_buttons_with_key_hints() {
        crate::test_display::run(|| {
            let (daemon, _commands) = DaemonHandle::detached();
            let info =
                crate::device_links::device_info::DeviceInfo::local("p".into(), "Pixel".into());
            let mut device = DeviceView::from_info(&info, "192.168.1.9".into(), true);
            device.trusted = true;
            device.feature_transport_ready = true;
            device.incoming_capabilities = vec![PACKET_TYPE_TELEPHONY_REQUEST.to_string()];
            device.call_status = Some(status(CallState::Ringing, true, false));
            let bar = card(&daemon, &device, true, true).expect("a card for a ringing call");
            let mut tips = Vec::new();
            fn walk(widget: &gtk::Widget, tips: &mut Vec<String>) {
                if let Some(tip) = widget.tooltip_text() {
                    tips.push(tip.to_string());
                }
                let mut child = widget.first_child();
                while let Some(c) = child {
                    walk(&c, tips);
                    child = c.next_sibling();
                }
            }
            walk(bar.upcast_ref(), &mut tips);
            for want in ["Answer (A or Enter)", "Decline (D or Esc)", "Silence (S)"] {
                assert!(tips.iter().any(|t| t == want), "{want} in {tips:?}");
            }
        });
    }

    #[test]
    fn keys_go_to_what_the_person_is_typing_in_not_to_the_call() {
        crate::test_display::run(|| {
            let note: gtk::Widget = gtk::TextView::new().upcast();
            assert!(key_is_the_focus_ones(&note, "a"));
            let decline: gtk::Widget = gtk::Button::new().upcast();
            assert!(key_is_the_focus_ones(&decline, "Return"));
            assert!(!key_is_the_focus_ones(&decline, "a"));
            let plain: gtk::Widget = gtk::Label::new(None).upcast();
            assert!(!key_is_the_focus_ones(&plain, "Return"));
        });
    }
}
