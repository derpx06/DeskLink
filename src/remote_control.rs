//! The phone's screen in a window, scrcpy-style: the live picture fills it,
//! and the mouse acts on the phone directly where it points — click to tap,
//! drag to swipe, hold to long-press, scroll to scroll — with the keyboard
//! typing into the phone. Right click is Back, middle click is Home, and the
//! header carries Back / Home / Recents.

use adw::prelude::*;
use gtk::gdk;
use gtk::gdk::Key;
use gtk::glib;
use serde_json::{Map, Value};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::device_links::daemon::{DaemonCommand, DaemonHandle};
use crate::device_links::webrtc::remote_session::SessionState;

mod chrome;
mod strip;
pub(crate) use strip::*;

type TickFn = Rc<RefCell<Box<dyn FnMut() -> glib::ControlFlow>>>;
type WeakTick = std::rc::Weak<RefCell<Box<dyn FnMut() -> glib::ControlFlow>>>;

thread_local! {
    /// Each open phone-screen window's state poll, to run it at once (S2).
    static TICKS: RefCell<std::collections::HashMap<String, WeakTick>> =
        RefCell::default();
}

fn register_tick(device: &str, tick: &TickFn) {
    TICKS.with(|ticks| {
        ticks
            .borrow_mut()
            .insert(device.to_string(), Rc::downgrade(tick))
    });
    // The stream is published off the main thread; its window looks at once (S2).
    crate::device_links::webrtc::screen::on_publish(|device| {
        let device = device.to_string();
        glib::MainContext::default().invoke(move || {
            let tick =
                TICKS.with(|ticks| ticks.borrow().get(&device).and_then(|tick| tick.upgrade()));
            if let Some(tick) = tick {
                if let Ok(mut tick) = tick.try_borrow_mut() {
                    let _ = tick();
                }
            }
        });
    });
}

/// A press that moves less than this (in window pixels) is a tap, not a swipe.
const TAP_SLOP: f64 = 8.0;
/// The phone's keys and (full screen) the header fade after the pointer rests this long.
/// The window's state poll: ten a second. It reads state only; input, drawing
/// and resizing never wait for it, and nothing in it runs per video frame.
const TICK: std::time::Duration = std::time::Duration::from_millis(100);
const CHROME_IDLE: std::time::Duration = std::time::Duration::from_millis(2500);
/// A still press held this long is a long-press.
const LONG_PRESS: std::time::Duration = std::time::Duration::from_millis(500);

/// Where the video is drawn inside a widget when scaled to fit (letterboxed),
/// and where a point on the widget falls on the phone's own screen. `None`
/// outside the picture (the black bars).
pub(crate) fn map_to_phone(
    point: (f64, f64),
    widget: (f64, f64),
    video: (f64, f64),
    phone: (i32, i32),
) -> Option<(i32, i32)> {
    let (ww, wh) = widget;
    let (vw, vh) = video;
    if ww <= 0.0 || wh <= 0.0 || vw <= 0.0 || vh <= 0.0 || phone.0 <= 0 || phone.1 <= 0 {
        return None;
    }
    let scale = (ww / vw).min(wh / vh);
    let (dw, dh) = (vw * scale, vh * scale);
    let (ox, oy) = ((ww - dw) / 2.0, (wh - dh) / 2.0);
    let fx = (point.0 - ox) / dw;
    let fy = (point.1 - oy) / dh;
    if !(0.0..=1.0).contains(&fx) || !(0.0..=1.0).contains(&fy) {
        return None;
    }
    let x = (fx * f64::from(phone.0)).round() as i32;
    let y = (fy * f64::from(phone.1)).round() as i32;
    Some((x.clamp(0, phone.0 - 1), y.clamp(0, phone.1 - 1)))
}

/// The window that fits a shown screen of `video` size without bars: the
/// picture gets about 860 px on its long side, plus the window's own `chrome`
/// (header, strips), and never more than `limit` (the monitor, less a margin).
pub(crate) fn fitted_window(
    video: (i32, i32),
    chrome: (i32, i32),
    limit: (i32, i32),
) -> Option<(i32, i32)> {
    if video.0 <= 0 || video.1 <= 0 {
        return None;
    }
    let (vw, vh) = (f64::from(video.0), f64::from(video.1));
    // A wide screen gets more width than a tall one gets height.
    let wanted = if vw > vh { 1060.0 } else { 860.0 } / vw.max(vh);
    let room = (f64::from(limit.0 - chrome.0) / vw).min(f64::from(limit.1 - chrome.1) / vh);
    let scale = wanted.min(room);
    if scale <= 0.0 {
        return None;
    }
    Some((
        (vw * scale).round() as i32 + chrome.0,
        (vh * scale).round() as i32 + chrome.1,
    ))
}

/// What a finished left-button press means: a drag that moved is a swipe
/// (already streaming), a still one is a tap or, if held, a long-press.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Press {
    Tap,
    Hold,
    SwipeEnded,
}

pub(crate) fn classify_press(moved: bool, held: std::time::Duration) -> Press {
    if moved {
        Press::SwipeEnded
    } else if held >= LONG_PRESS {
        Press::Hold
    } else {
        Press::Tap
    }
}

/// A long press on the phone at `point`, told once the press has ended:
/// `rightclick`, which the phone performs as a press held for its own
/// long-press time. A `singlehold` with its `singlerelease` right behind it
/// was a stroke of a few milliseconds there: every long press was a tap.
fn long_press(point: (i32, i32)) -> Map<String, Value> {
    at(action("rightclick"), point)
}

fn action(name: &str) -> Map<String, Value> {
    let mut payload = Map::new();
    payload.insert(name.to_string(), Value::Bool(true));
    payload
}

/// The phone's scroll units for one GTK scroll delta (the phone moves 30 px a
/// unit): a wheel notch is 3 units (a line or so); a touchpad's delta is in
/// desk pixels, so it follows the fingers: those pixels in the phone's scale.
fn scroll_units(delta: f64, wheel: bool, phone_per_desk: f64) -> f64 {
    if wheel {
        -delta * 3.0
    } else {
        -delta * phone_per_desk / 30.0
    }
}

fn at(mut payload: Map<String, Value>, (x, y): (i32, i32)) -> Map<String, Value> {
    payload.insert("x".to_string(), Value::from(x));
    payload.insert("y".to_string(), Value::from(y));
    payload
}

thread_local! {
    static OPEN_WINDOWS: RefCell<std::collections::HashMap<String, glib::WeakRef<adw::Window>>> =
        RefCell::new(std::collections::HashMap::new());
}

/// The phone's `asks.json` key for control of its screen.
const CONTROL_KEY: &str = "control";

/// A sideloaded app's accessibility switch is greyed out until Android's
/// "restricted settings" are allowed for it: kept in the tooltip.
const ACCESSIBILITY_STEPS: &str = "If the switch is greyed out: Settings → Apps → DeskLink → ⋮ → \
     Allow restricted settings, then turn on Accessibility → DeskLink.";

/// The Ask on phone button: the shared ask for `control` (tested).
fn ask_phone_for_control(device_id: &str) -> bool {
    crate::device_links::asks::ask_phone(device_id, CONTROL_KEY, true)
}

/// Keys, text and pastes sent to the phone: counted, at most a line a second.
fn sent_to_phone(sent: &RefCell<PacedCount>) {
    if let Some(count) = sent.borrow_mut().count(std::time::Instant::now()) {
        debug_log!("[Phone screen] {count} key, text or paste event(s) sent");
    }
}

/// Whether a key pressed without control was meant as typing into the phone
/// (said in the strip, and control asked for), not moving about this window:
/// text, Backspace, Delete, Enter or a paste, but not Tab, arrows or Escape,
/// and not Space or Enter pressing the window's own focused button.
pub(crate) fn is_typing(keyval: Key, state: gdk::ModifierType, focus_on_button: bool) -> bool {
    if is_paste(keyval, state) {
        return true;
    }
    if focus_on_button
        && matches!(
            keyval,
            Key::space | Key::KP_Space | Key::Return | Key::KP_Enter
        )
    {
        return false;
    }
    let shortcut = state.intersects(
        gdk::ModifierType::CONTROL_MASK
            | gdk::ModifierType::ALT_MASK
            | gdk::ModifierType::SUPER_MASK,
    );
    match keyval {
        Key::BackSpace | Key::Delete | Key::Return | Key::KP_Enter => true,
        _ => {
            !shortcut && map_gdk_key_to_special(keyval) == 0 && key_payload(keyval, state).is_some()
        }
    }
}

/// Input without control: logged (paced), and when the phone says control is
/// off there, asked on the phone, whose Allow opens the accessibility setup.
/// Only input asks; viewing never does (asks' own pacing: never while one
/// waits, an automatic one at most every `REASK`).
fn input_without_control(device_id: &str, drops: &RefCell<PacedCount>) {
    if let Some(count) = drops.borrow_mut().count(std::time::Instant::now()) {
        debug_log!(
            "[Phone screen] {count} input event(s) kept: this computer holds no control of the phone"
        );
    }
    if crate::device_links::asks::phone_on(device_id, CONTROL_KEY) == Some(false) {
        crate::device_links::asks::ask_phone(device_id, CONTROL_KEY, false);
    }
}

/// Whether the window may ask the phone for control: only while viewing a
/// picture of the share the phone said is on screen (`screen-ready`, which
/// the daemon answers with a control request itself). Before it the phone
/// can only refuse ("not being shared"), and a picture still held from the
/// previous share is not this one.
pub(crate) fn may_ask_control(
    state: Option<SessionState>,
    has_picture: bool,
    screen_ready: bool,
) -> bool {
    state == Some(SessionState::Viewing) && has_picture && screen_ready
}

/// How long the window waits for the phone's person to allow the view: the
/// phone's prompt goes after as long.
const ASK_WAIT: std::time::Duration = std::time::Duration::from_secs(60);

/// The wait before the `asked`-th automatic control request (0-based): the
/// first 2 s after the picture, then doubling to 30 s. A refusal used to be
/// asked again every 2 s for as long as the window was open.
pub(crate) fn control_retry_after(asked: u32) -> std::time::Duration {
    std::time::Duration::from_secs((2u64 << asked.min(4)).min(30))
}

pub fn show_remote_control_dialog(
    daemon: DaemonHandle,
    device_id: String,
    parent: &impl IsA<gtk::Window>,
) {
    // One window per phone: a second would start the session again, and
    // closing either would stop the other's.
    if let Some(open) = OPEN_WINDOWS.with(|open| {
        open.borrow()
            .get(&device_id)
            .and_then(|window| window.upgrade())
    }) {
        open.present();
        return;
    }
    let device = Rc::new(device_id);

    // Phone-shaped by default; the picture keeps its aspect when resized.
    // Its own window of the app, not one kept above the main window: the
    // owner works in DeskLink (and other apps) beside the phone's screen.
    let window = adw::Window::builder()
        .modal(false)
        .default_width(520)
        .default_height(900)
        .title("Device screen")
        .css_classes(["remote-window"])
        .build();
    // The stage and the picture are clipped to the window's rounded corners.
    window.set_overflow(gtk::Overflow::Hidden);
    window.set_application(parent.as_ref().application().as_ref());

    let toolbar = adw::ToolbarView::new();
    // A normal window: Minimise, Maximise and Close, never a true full screen
    // (which hid the header and with it every way back).
    let header = adw::HeaderBar::builder()
        .decoration_layout(":minimize,maximize,close")
        .build();
    let drops = Rc::new(RefCell::new(PacedCount::every(
        std::time::Duration::from_secs(3),
    )));
    let sent = Rc::new(RefCell::new(PacedCount::every(
        std::time::Duration::from_secs(1),
    )));
    let send = {
        let daemon = daemon.clone();
        let device = Rc::clone(&device);
        let drops = Rc::clone(&drops);
        Rc::new(move |payload: Map<String, Value>| {
            if remote_control_lease_active(device.as_str()) {
                daemon.send(DaemonCommand::SendMousepadRequest(
                    device.to_string(),
                    payload,
                ));
            } else {
                input_without_control(device.as_str(), &drops);
            }
        })
    };
    // A drag held on the phone (its finger is down). Whatever ends the window,
    // the gesture or the session lets it go.
    let held_drag = Rc::new(Cell::new(false));
    // Some phones (ColorOS) black out the status bar in any screen capture, so
    // its essentials — time, battery, charging — are shown here instead.
    let title = StageTitle::new();
    #[cfg(debug_assertions)]
    if let Some((name, line)) = debug_name() {
        title.set_title(&name);
        title.set_subtitle(&line);
    }
    // The phone's name from the first paint, not after the first tick.
    if let Some(view) = daemon.devices().into_iter().find(|d| d.id == *device) {
        title.set_title(&view.name);
    }
    title
        .root
        .set_tooltip_text(Some("Time on the phone, and its battery level"));
    // The name at the left, as the board has it; the tools go to the right.
    title.root.set_halign(gtk::Align::Start);
    header.set_title_widget(Some(&title.root));
    // How the phone is connected: local network, direct, or relayed.
    let route = gtk::Label::builder()
        .css_classes(["caption", "dim-label"])
        .valign(gtk::Align::Center)
        .build();
    let route_dot = gtk::Box::builder()
        .css_classes(["route-dot", "checking"])
        .valign(gtk::Align::Center)
        .build();
    let route_chip_box = gtk::Box::builder()
        .spacing(6)
        .css_classes(["route-chip"])
        .valign(gtk::Align::Center)
        .visible(false)
        .build();
    route_chip_box.append(&route_dot);
    route_chip_box.append(&route);
    #[cfg(debug_assertions)]
    if debug_name().is_some() {
        route.set_label("LAN");
        route.set_visible(!text_over(17.5));
        route_dot.set_css_classes(&["route-dot", "lan"]);
        route_chip_box.set_visible(true);
    }
    // Which kind of device this is: phone, tablet, …
    let kind = gtk::Image::builder()
        .icon_name("desklink-device-phone-symbolic")
        .valign(gtk::Align::Center)
        .build();
    // Sound and full screen side by side, tight: the title needs the room.
    let header_tools = gtk::Box::builder().spacing(0).build();
    toolbar.add_top_bar(&header);

    // The phone's navigation keys in a floating pill under the picture, where
    // they never cover the phone's own screen.
    let keys = gtk::Box::builder()
        .spacing(6)
        .halign(gtk::Align::Center)
        .css_classes(["toolbar", "osd", "floating-toolbar"])
        .tooltip_text("The phone\u{2019}s own navigation keys")
        .build();
    keys.update_property(&[gtk::accessible::Property::Label(
        "Phone buttons: Back, Home, Recent apps",
    )]);
    let mut nav_buttons = Vec::new();
    for (icon, tooltip, name) in [
        (
            "go-previous-symbolic",
            "Phone back (or right-click)",
            "backclick",
        ),
        (
            "go-home-symbolic",
            "Phone home (or middle-click)",
            "middleclick",
        ),
        (
            "view-app-grid-symbolic",
            "Phone recent apps",
            "forwardclick",
        ),
    ] {
        let button = gtk::Button::builder()
            .icon_name(icon)
            .tooltip_text(tooltip)
            .css_classes(["circular", "phone-key"])
            .sensitive(false)
            .build();
        button.update_property(&[gtk::accessible::Property::Label(tooltip)]);
        let send = Rc::clone(&send);
        button.connect_clicked(move |_| send(action(name)));
        keys.append(&button);
        nav_buttons.push((button, tooltip));
    }
    // The phone's sound here while its screen shows (F1): in the header,
    // beside the window's own buttons.
    let speaker_icon = gtk::Image::from_icon_name("audio-volume-muted-symbolic");
    let speaker_word = gtk::Label::new(Some("Sound off"));
    let speaker_face = gtk::Box::builder().spacing(6).build();
    speaker_face.append(&speaker_icon);
    speaker_face.append(&speaker_word);
    let speaker = gtk::ToggleButton::builder()
        .child(&speaker_face)
        .tooltip_text("Play the device\u{2019}s sound here")
        .css_classes(["flat", "stage-sound"])
        .build();
    speaker.update_property(&[gtk::accessible::Property::Label(
        "Play the device\u{2019}s sound here",
    )]);
    {
        // What it shows, whoever turned it: the click below or the tick,
        // which follows the sound itself.
        speaker.connect_toggled(move |speaker| {
            let on = speaker.is_active();
            speaker_icon.set_icon_name(Some(if on {
                "audio-volume-high-symbolic"
            } else {
                "audio-volume-muted-symbolic"
            }));
            speaker_word.set_label(if on { "Sound on" } else { "Sound off" });
        });
    }
    // When it was last clicked, and whether this window started the sound (so
    // closing it ends only what it began).
    let speaker_clicked: Rc<Cell<Option<std::time::Instant>>> = Rc::default();
    let speaker_ours = Rc::new(Cell::new(false));
    {
        let (daemon, device) = (daemon.clone(), Rc::clone(&device));
        let (clicked, ours) = (Rc::clone(&speaker_clicked), Rc::clone(&speaker_ours));
        speaker.connect_clicked(move |speaker| {
            let on = speaker.is_active();
            clicked.set(Some(std::time::Instant::now()));
            ours.set(on);
            daemon.send(DaemonCommand::Sound(
                device.to_string(),
                "phone-sound".into(),
                on,
            ));
        });
    }
    header_tools.append(&speaker);
    // Full screen: F11, and Esc leaves it. The header and the buttons come
    // back whenever the pointer moves, so there is always a way back.
    let fullscreen_button = gtk::Button::builder()
        .icon_name("view-fullscreen-symbolic")
        .tooltip_text("Full screen (F11)")
        .css_classes(["flat"])
        .build();
    fullscreen_button.update_property(&[gtk::accessible::Property::Label("Full screen")]);
    fullscreen_button.connect_clicked({
        let window = window.downgrade();
        move |_| {
            if let Some(window) = window.upgrade() {
                window.set_fullscreened(!window.is_fullscreen());
            }
        }
    });
    header_tools.append(&fullscreen_button);
    header.pack_end(&header_tools);
    header.pack_end(&route_chip_box);
    // The phone's keys sit in a bar below the picture, never over it (over it they
    // covered the phone's own bottom controls). Full screen hides the bar with the
    // header when the pointer rests; moving it (or a key's focus) brings both back.
    keys.set_margin_top(6);
    keys.set_margin_bottom(8);
    let keys_revealer = gtk::Revealer::builder()
        .transition_type(gtk::RevealerTransitionType::SlideUp)
        .transition_duration(100)
        .halign(gtk::Align::Center)
        .reveal_child(true)
        .child(&keys)
        .build();

    let picture = gtk::Picture::builder()
        .content_fit(gtk::ContentFit::Contain)
        .can_shrink(true)
        .hexpand(true)
        .vexpand(true)
        .focusable(true)
        .css_classes(["phone-screen"])
        .build();
    gtk::prelude::AccessibleExtManual::update_property(
        &picture,
        &[gtk::accessible::Property::Label("Device screen")],
    );
    // One strip above the picture, never over it ("Asking the phone for
    // control…", "Control is off on the phone…"); before there is a picture,
    // a centred spinner with the same words. It goes by itself when control
    // is granted.
    let status = adw::Banner::builder()
        .use_markup(false)
        .button_label("Ask again")
        .build();
    unclip(&status);
    toolbar.add_top_bar(&status);
    let loading = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .build();
    let loading_spinner = gtk::Spinner::builder()
        .spinning(true)
        .width_request(32)
        .height_request(32)
        .build();
    loading.append(&loading_spinner);
    let loading_icon = gtk::Image::builder()
        .pixel_size(48)
        .visible(false)
        .css_classes(["dim-label"])
        .build();
    loading.append(&loading_icon);
    let loading_head = gtk::Label::builder()
        .css_classes(["title-3", "loading-head"])
        .justify(gtk::Justification::Center)
        .build();
    loading.append(&loading_head);
    let loading_label = gtk::Label::builder()
        .wrap(true)
        .justify(gtk::Justification::Center)
        .max_width_chars(32)
        .css_classes(["dim-label"])
        .build();
    loading.append(&loading_label);
    // After the phone declined or stopped sharing: nothing asks again by
    // itself; the person does, here.
    let ask_again = gtk::Button::builder()
        .label("Ask again")
        .halign(gtk::Align::Center)
        .css_classes(["pill", "suggested-action"])
        .visible(false)
        .build();
    loading.append(&ask_again);
    let overlay = gtk::Overlay::builder().child(&picture).build();
    overlay.add_overlay(&loading);
    let keys_pill = keys_revealer.downgrade();
    {
        let hover = Rc::new(Cell::new(false));
        let pill = gtk::EventControllerMotion::new();
        pill.connect_enter({
            let hover = Rc::clone(&hover);
            move |_, _, _| hover.set(true)
        });
        pill.connect_leave({
            let hover = Rc::clone(&hover);
            move |_| hover.set(false)
        });
        keys.add_controller(pill);
        let held_focus = Rc::new(Cell::new(false));
        let pending: Rc<RefCell<Option<glib::SourceId>>> = Rc::default();
        let held_poke = Rc::clone(&held_focus);
        let poke = {
            let (revealer, toolbar, window, pending) = (
                keys_revealer.downgrade(),
                toolbar.downgrade(),
                window.downgrade(),
                Rc::clone(&pending),
            );
            Rc::new(move || {
                let (Some(revealer), Some(toolbar)) = (revealer.upgrade(), toolbar.upgrade())
                else {
                    return;
                };
                revealer.set_reveal_child(true);
                toolbar.set_reveal_top_bars(true);
                if let Some(id) = pending.borrow_mut().take() {
                    id.remove();
                }
                let (revealer, toolbar, window, slot) = (
                    revealer.downgrade(),
                    toolbar.downgrade(),
                    window.clone(),
                    Rc::clone(&pending),
                );
                let (hover, held_focus) = (Rc::clone(&hover), Rc::clone(&held_poke));
                let id = glib::timeout_add_local_once(CHROME_IDLE, move || {
                    slot.borrow_mut().take();
                    let (Some(revealer), Some(toolbar)) = (revealer.upgrade(), toolbar.upgrade())
                    else {
                        return;
                    };
                    let focused = held_focus.get();
                    if hover.get() || focused {
                        return;
                    }
                    if window.upgrade().is_some_and(|w| w.is_fullscreen()) {
                        revealer.set_reveal_child(false);
                        toolbar.set_reveal_top_bars(false);
                    }
                });
                *pending.borrow_mut() = Some(id);
            })
        };
        let motion = gtk::EventControllerMotion::new();
        motion.set_propagation_phase(gtk::PropagationPhase::Capture);
        motion.connect_motion({
            let poke = Rc::clone(&poke);
            move |_, _, _| poke()
        });
        overlay.add_controller(motion);
        // A key's focus (keyboard) shows them too.
        // Only the keyboard holds them open: a key that was clicked keeps the
        // focus, and held them on screen for good.
        let focus = gtk::EventControllerFocus::new();
        focus.connect_contains_focus_notify({
            let (poke, held_focus, window) =
                (Rc::clone(&poke), Rc::clone(&held_focus), window.downgrade());
            move |focus| {
                let by_keyboard = window
                    .upgrade()
                    .is_some_and(|window| window.gets_focus_visible());
                held_focus.set(focus.contains_focus() && by_keyboard);
                poke();
            }
        });
        keys.add_controller(focus);
        // The pointer leaving the keys starts the countdown again.
        let leaving = gtk::EventControllerMotion::new();
        leaving.connect_leave({
            let poke = Rc::clone(&poke);
            move |_| poke()
        });
        keys.add_controller(leaving);
        window.connect_fullscreened_notify({
            let poke = Rc::clone(&poke);
            move |_| poke()
        });
        poke();
    }
    toolbar.set_content(Some(&overlay));
    toolbar.add_bottom_bar(&keys_revealer);
    toolbar.set_bottom_bar_style(adw::ToolbarStyle::Flat);

    // A screen the phone offered is already being started under its id.
    let restarter = Rc::new(RefCell::new(Restarter::default()));
    let (opening, desk_shared) = window_session(device.as_str());
    if !desk_shared
        && matches!(
            opening,
            None | Some(SessionState::Idle | SessionState::Stopped)
        )
    {
        daemon.send(DaemonCommand::StartPhoneRemoteControl(device.to_string()));
        restarter.borrow_mut().sent(std::time::Instant::now());
    }
    {
        let (restarter, daemon, device) =
            (Rc::clone(&restarter), daemon.clone(), Rc::clone(&device));
        ask_again.connect_clicked(move |_| {
            restarter.borrow_mut().ask_again();
            daemon.send(DaemonCommand::StartPhoneRemoteControl(device.to_string()));
            restarter.borrow_mut().sent(std::time::Instant::now());
        });
    }
    let link_ready = Rc::new(Cell::new(true));
    // The link is up but quiet: the window says so instead of "Connecting".
    let link_quiet = Rc::new(Cell::new(false));
    let last_control_request = Rc::new(Cell::new(std::time::Instant::now()));
    // Automatic control requests since the last grant or click (backs off).
    let control_asks = Rc::new(Cell::new(0u32));
    // What the strip's button does now (set with its label each tick).
    let strip_action = Rc::new(Cell::new(Action::RequestControl));
    // When a key was last typed here without control of the phone.
    let typed_without_control: Rc<Cell<Option<std::time::Instant>>> = Rc::default();
    // Typing: keys in the capture phase (in the bubble phase the window's own
    // bindings took arrows, Tab, Space and Enter first), text through an input
    // method. The input method is attached only while this computer controls
    // the phone (the tick does it): attached without control, it took every
    // printable key, Space too, from the window's own focused button.
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let im = gtk::IMMulticontext::new();
    im.set_client_widget(Some(&picture));
    {
        let (daemon, device, last, asks, strip_action) = (
            daemon.clone(),
            Rc::clone(&device),
            Rc::clone(&last_control_request),
            Rc::clone(&control_asks),
            Rc::clone(&strip_action),
        );
        status.connect_button_clicked(move |_| match strip_action.get() {
            Action::RequestControl => {
                daemon.send(DaemonCommand::RequestPhoneControl(device.to_string()));
                last.set(std::time::Instant::now());
                asks.set(0);
            }
            Action::AskPhone => {
                ask_phone_for_control(device.as_str());
            }
        });
    }
    let nav_buttons: Vec<(glib::WeakRef<gtk::Button>, &'static str)> = nav_buttons
        .into_iter()
        .map(|(button, tooltip)| (button.downgrade(), tooltip))
        .collect();

    // State, picture and status, refreshed ten times a second ([`TICK`]).
    {
        let device = Rc::clone(&device);
        let daemon = daemon.clone();
        let picture = picture.downgrade();
        let window_weak = window.downgrade();
        let speaker_weak = speaker.downgrade();
        let fitted_landscape: Cell<Option<bool>> = Cell::new(None);
        let status = status.downgrade();
        let loading = loading.downgrade();
        let loading_label = loading_label.downgrade();
        let restarter = Rc::clone(&restarter);
        let link_ready = Rc::clone(&link_ready);
        let link_quiet = Rc::clone(&link_quiet);
        let ask_again = ask_again.downgrade();
        let last_control_request = Rc::clone(&last_control_request);
        let control_asks = Rc::clone(&control_asks);
        let strip_action = Rc::clone(&strip_action);
        let typed_without_control = Rc::clone(&typed_without_control);
        let control_on_was = Cell::new(false);
        let title = title.downgrade();
        let route = route.downgrade();
        let route_chip_box = route_chip_box.downgrade();
        let route_dot = route_dot.downgrade();
        let loading_icon = loading_icon.downgrade();
        let loading_head = loading_head.downgrade();
        let loading_spinner = loading_spinner.downgrade();
        let kind = kind.downgrade();
        let tick = Cell::new(0u32);
        let lease_was = Cell::new(false);
        let (keys, im) = (keys.downgrade(), im.downgrade());
        let paint_watch: RefCell<Option<PaintWatch>> = RefCell::default();
        let device_key = device.to_string();
        let tick_fn: TickFn = Rc::new(RefCell::new(Box::new(move || {
            let (Some(picture), Some(status)) = (picture.upgrade(), status.upgrade()) else {
                return glib::ControlFlow::Break;
            };
            tick.set(tick.get().wrapping_add(1));
            if tick.get() % 10 == 1 {
                if let Some(title) = title.upgrade() {
                    if let Some(view) = daemon.devices().into_iter().find(|d| d.id == *device) {
                        link_ready.set(view.feature_transport_ready);
                        link_quiet.set(view.quiet);
                        title.set_title(&view.name);
                        // Back, Home and Recents are a phone's own keys: a computer has none, and
                        // its handover says so (it lacks the mobile halves, such as unlock approval).
                        if let Some(keys) = keys_pill.upgrade() {
                            keys.set_visible(!view.lacks("unlock.approve"));
                        }
                        if let Some(kind) = kind.upgrade() {
                            kind.set_icon_name(Some(crate::window::device_type_icon(
                                &view.device_type,
                            )));
                            kind.set_tooltip_text(Some(&crate::window::device_type_label(
                                &view.device_type,
                            )));
                        }
                        if let (Some(chip), Some(route), Some(dot)) = (
                            route_chip_box.upgrade(),
                            route.upgrade(),
                            route_dot.upgrade(),
                        ) {
                            let shown =
                                chrome::route_chip(view.connection_path.as_deref(), view.quiet);
                            // At large text the phone's name needs the room.
                            chip.set_visible(shown.is_some() && !crate::window::large_text());
                            if let Some((kind, short, full)) = shown {
                                route.set_label(short);
                                // Dot alone at larger text: the title needs the room.
                                route.set_visible(!crate::window::large_text() && !text_over(17.5));
                                dot.set_css_classes(&["route-dot", kind.css()]);
                                chip.set_tooltip_text(Some(&full));
                            }
                        }
                        title.set_subtitle(&phone_status_line(
                            view.battery_status.as_ref(),
                            &glib::DateTime::now_local()
                                .and_then(|now| now.format("%H:%M"))
                                .map(|time| time.to_string())
                                .unwrap_or_default(),
                        ));
                    }
                }
            }
            // The sound switch is what plays, also when the phone refused or
            // the Sound window turned it; a click has 2 s to take effect.
            if let Some(speaker) = speaker_weak.upgrade() {
                let settled = speaker_clicked
                    .get()
                    .is_none_or(|at| at.elapsed() > std::time::Duration::from_secs(2));
                if settled {
                    speaker.set_active(crate::device_links::webrtc::audio_session::hearing_system(
                        device.as_str(),
                    ));
                }
            }
            let (state, desk_shared) = window_session(device.as_str());
            // Asked again only when nothing was refused: not after the phone
            // declined or stopped sharing (the person asks again, with the
            // button), only after a dropped link comes back. Not while the
            // phone views this desk: the desk refuses to start (one session per
            // device), and the window asks once that share ends.
            if !desk_shared
                && restarter.borrow_mut().step(
                    state,
                    session_said_why(device.as_str()),
                    link_ready.get(),
                    std::time::Instant::now(),
                )
            {
                daemon.send(DaemonCommand::StartPhoneRemoteControl(device.to_string()));
            }
            let paintable = crate::device_links::webrtc::screen::stream_for(device.as_str())
                .and_then(|stream| stream.paintable());
            #[cfg(debug_assertions)]
            let paintable = debug_picture().or(paintable);
            if picture.paintable() != paintable {
                picture.set_paintable(paintable.as_ref());
                paint_watch.replace(None);
            }
            // The window takes the shape of the screen it shows, and takes
            // the new one when the screen turns: no bars above and below a
            // landscape tablet in a window built for a phone.
            if let (Some(window), Some(paintable)) = (window_weak.upgrade(), paintable.as_ref()) {
                let video = (paintable.intrinsic_width(), paintable.intrinsic_height());
                let landscape = video.0 > video.1;
                let sized = picture.width() > 0 && picture.height() > 0;
                if video.0 > 0
                    && video.1 > 0
                    && sized
                    && fitted_landscape.get() != Some(landscape)
                    && !window.is_maximized()
                    && !window.is_fullscreen()
                {
                    fitted_landscape.set(Some(landscape));
                    let monitor = window
                        .surface()
                        .and_then(|surface| gdk::Display::default()?.monitor_at_surface(&surface))
                        .map_or((1920, 1080), |monitor| {
                            let area = monitor.geometry();
                            (area.width(), area.height())
                        });
                    let chrome = (
                        window.width() - picture.width(),
                        window.height() - picture.height(),
                    );
                    // A margin for the panel and the window's own frame.
                    let limit = (monitor.0 - 80, monitor.1 - 120);
                    if let Some((width, height)) = fitted_window(video, chrome, limit) {
                        window.set_default_size(width, height);
                    }
                }
            }
            // `DESKLINK_DEBUG`: once the window has a frame clock (realized).
            if crate::debug_logging() && paint_watch.borrow().is_none() {
                if let Some(paintable) = paintable.as_ref() {
                    paint_watch.replace(PaintWatch::start(&picture, paintable, &device));
                }
            }
            if let Some(at) = session_granted_at(device.as_str()) {
                restarter.borrow_mut().answering(at);
            }
            // The phone's person never answered its prompt: stop waiting, and say so.
            if restarter.borrow_mut().waited_out(
                state,
                paintable.is_some(),
                std::time::Instant::now(),
            ) {
                daemon.send(DaemonCommand::StopPhoneRemoteControl(device.to_string()));
            }
            let gave_up = restarter.borrow().gave_up();
            if let Some(button) = ask_again.upgrade() {
                // While the phone's prompt waits too: asking again shows it again.
                button
                    .set_visible(gave_up || restarter.borrow().waiting(state, paintable.is_some()));
            }
            // Viewing the picture but not controlling: the phone refused (its
            // accessibility service is off) or the request was lost. Asked
            // again with a growing wait, so turning the service on is all the
            // user has to do, without a refusal every 2 s.
            let screen_ready = session_phone_screen(device.as_str()).is_some();
            if may_ask_control(state, paintable.is_some(), screen_ready)
                && last_control_request.get().elapsed() >= control_retry_after(control_asks.get())
            {
                daemon.send(DaemonCommand::RequestPhoneControl(device.to_string()));
                last_control_request.set(std::time::Instant::now());
                control_asks.set(control_asks.get().saturating_add(1));
            }
            let denial = session_control_denial(device.as_str());
            let ended = session_ended_reason(device.as_str());
            save_frame_on_request(&picture);
            let lease_active = remote_control_lease_active(device.as_str());
            if lease_active {
                control_asks.set(0);
            }
            // The phone reports control on (its Allow, then the setup): ask
            // for control at once, not at the next backed-off retry.
            let control_on = crate::device_links::asks::phone_on(device.as_str(), CONTROL_KEY);
            if control_on == Some(true)
                && !control_on_was.replace(true)
                && !lease_active
                && may_ask_control(state, paintable.is_some(), screen_ready)
            {
                daemon.send(DaemonCommand::RequestPhoneControl(device.to_string()));
                last_control_request.set(std::time::Instant::now());
                control_asks.set(0);
            } else if control_on != Some(true) {
                control_on_was.set(false);
            }
            // The phone's buttons work exactly when control is granted; when it is
            // not they say so instead of looking usable and doing nothing.
            if lease_was.replace(lease_active) != lease_active || tick.get() == 1 {
                if let (Some(keys), Some(im)) = (keys.upgrade(), im.upgrade()) {
                    if lease_active {
                        // Candidates (IBus transliteration for Marathi or
                        // Hindi) pop up at the picture's bottom centre.
                        im.set_cursor_location(&gdk::Rectangle::new(
                            picture.width() / 2,
                            (picture.height() - 1).max(0),
                            1,
                            1,
                        ));
                        keys.set_im_context(Some(&im));
                    } else {
                        im.reset();
                        keys.set_im_context(None::<&gtk::IMContext>);
                    }
                }
                for (button, tooltip) in &nav_buttons {
                    if let Some(button) = button.upgrade() {
                        button.set_sensitive(lease_active);
                        button.set_tooltip_text(Some(if lease_active {
                            *tooltip
                        } else {
                            "Needs control of the device (see the strip above)"
                        }));
                    }
                }
            }
            let phone = title
                .upgrade()
                .map(|title| title.title().to_string())
                .filter(|name| !name.is_empty() && name != "Device screen")
                .unwrap_or_else(|| "the device".to_string());
            let typing = session_typing_refusal(device.as_str())
                .filter(|(_, at)| at.elapsed() < TYPING_HINT_FOR)
                .map(|(code, _)| code);
            let notice = status_notice(Seen {
                state,
                gave_up,
                timed_out: restarter.borrow().timed_out(),
                answered: restarter.borrow().answered,
                has_picture: paintable.is_some(),
                denial: denial.as_deref(),
                ended: ended.as_deref(),
                lease_active,
                control_off: control_on == Some(false),
                phone: &phone,
                askable: control_on.is_some(),
                control_ask: crate::device_links::asks::phone_ask(device.as_str(), CONTROL_KEY),
                typing: typing.as_deref(),
                typed_without_control: typed_without_control
                    .get()
                    .is_some_and(|at| at.elapsed() < TYPING_HINT_FOR),
                desk_shared,
            });
            let connecting = if link_quiet.get() {
                format!("Checking the connection to {phone}…")
            } else {
                format!("Connecting to {phone}…")
            };
            let waiting = paintable.is_none();
            if let (Some(loading), Some(label)) = (loading.upgrade(), loading_label.upgrade()) {
                loading.set_visible(waiting);
                label.set_label(notice.as_ref().map_or(&connecting, |n| &n.text));
                let named = chrome::screen_state_of(
                    crate::device_links::webrtc::coordinator::screen_view_status(device.as_str())
                        .as_ref(),
                    &Seen {
                        state,
                        gave_up,
                        timed_out: restarter.borrow().timed_out(),
                        has_picture: paintable.is_some(),
                        ended: ended.as_deref(),
                        ..Seen::default()
                    },
                );
                if let (Some(head), Some(icon), Some(spinner)) = (
                    loading_head.upgrade(),
                    loading_icon.upgrade(),
                    loading_spinner.upgrade(),
                ) {
                    head.set_label(named.heading());
                    icon.set_icon_name(named.icon());
                    icon.set_visible(named.is_final());
                    spinner.set_visible(!named.is_final());
                    spinner.set_spinning(waiting && !named.is_final());
                }
            }
            let strip = !waiting && notice.is_some();
            if strip != status.is_revealed() {
                status.set_revealed(strip);
            }
            if notice.is_none() && !status.title().is_empty() {
                // Hidden is not enough: a screen reader still reads the strip's words.
                status.set_title("");
                status.set_button_label(None);
                status.set_tooltip_text(None);
            }
            if let Some(notice) = &notice {
                if status.title().as_str() != notice.text {
                    status.set_title(&notice.text);
                }
                let label = notice.button.map_or("", |(label, _)| label);
                if status.button_label().as_deref().unwrap_or("") != label {
                    status.set_button_label(Some(label));
                }
                if let Some((_, action)) = notice.button {
                    strip_action.set(action);
                }
                // A mouse extra: a screen reader reads the title, which is the
                // whole (short) sentence; the tooltip holds what was cut from
                // it and the steps.
                let hint =
                    banner_tooltip(notice, denial.as_deref().unwrap_or(""), ACCESSIBILITY_STEPS);
                status.set_tooltip_text(hint.as_deref());
            }
            glib::ControlFlow::Continue
        })));
        register_tick(device_key.as_str(), &tick_fn);
        glib::timeout_add_local(TICK, {
            let tick_fn = Rc::clone(&tick_fn);
            move || (tick_fn.borrow_mut())()
        });
    }

    {
        let daemon = daemon.clone();
        let device = Rc::clone(&device);
        let speaker = speaker.downgrade();
        let (held_drag, send) = (Rc::clone(&held_drag), Rc::clone(&send));
        let im = im.downgrade();
        window.connect_close_request(move |_| {
            // Closing mid-drag: the finger comes up first.
            release_held_drag(&held_drag, &*send);
            // Nothing half composed is left in the input method.
            if let Some(im) = im.upgrade() {
                im.reset();
            }
            OPEN_WINDOWS.with(|open| open.borrow_mut().remove(device.as_str()));
            if speaker_ours.get() && speaker.upgrade().is_some_and(|speaker| speaker.is_active()) {
                daemon.send(DaemonCommand::Sound(
                    device.to_string(),
                    "phone-sound".into(),
                    false,
                ));
            }
            daemon.send(DaemonCommand::StopPhoneRemoteControl(device.to_string()));
            glib::Propagation::Proceed
        });
    }
    OPEN_WINDOWS.with(|open| {
        open.borrow_mut()
            .insert(device.to_string(), window.downgrade())
    });

    // Window point → phone pixel, using the picture's current layout.
    let to_phone = {
        let picture = picture.downgrade();
        let device = Rc::clone(&device);
        Rc::new(move |x: f64, y: f64| -> Option<(i32, i32)> {
            let picture = picture.upgrade()?;
            let paintable = picture.paintable()?;
            let phone = session_phone_screen(device.as_str())?;
            map_to_phone(
                (x, y),
                (f64::from(picture.width()), f64::from(picture.height())),
                (
                    f64::from(paintable.intrinsic_width()),
                    f64::from(paintable.intrinsic_height()),
                ),
                phone,
            )
        })
    };

    // Left button: tap, long-press, or a swipe that follows the pointer.
    {
        let drag = gtk::GestureDrag::builder()
            .button(gdk::BUTTON_PRIMARY)
            .build();
        let start = Rc::new(Cell::new((0.0, 0.0)));
        let pressed_at = Rc::new(Cell::new(std::time::Instant::now()));
        let swiping = Rc::clone(&held_drag);
        let last = Rc::new(RefCell::new(None::<(i32, i32)>));
        {
            let (start, pressed_at, swiping) = (
                Rc::clone(&start),
                Rc::clone(&pressed_at),
                Rc::clone(&swiping),
            );
            // The gesture's own widget, not a captured `picture`: the
            // gesture is attached to the picture, so that would be a cycle.
            drag.connect_drag_begin(move |gesture, x, y| {
                debug_log!("[Phone screen] press at {x:.0},{y:.0}");
                if let Some(picture) = gesture.widget() {
                    picture.grab_focus();
                }
                start.set((x, y));
                pressed_at.set(std::time::Instant::now());
                swiping.set(false);
            });
        }
        {
            let (start, swiping, last, to_phone, send) = (
                Rc::clone(&start),
                Rc::clone(&swiping),
                Rc::clone(&last),
                Rc::clone(&to_phone),
                Rc::clone(&send),
            );
            drag.connect_drag_update(move |_, dx, dy| {
                let (sx, sy) = start.get();
                if !swiping.get() {
                    if dx.hypot(dy) < TAP_SLOP {
                        return;
                    }
                    let Some(origin) = to_phone(sx, sy) else {
                        return;
                    };
                    swiping.set(true);
                    send(at(action("singlehold"), origin));
                }
                if let Some(point) = to_phone(sx + dx, sy + dy) {
                    if *last.borrow() != Some(point) {
                        *last.borrow_mut() = Some(point);
                        send(at(Map::new(), point));
                    }
                }
            });
        }
        {
            let (start, pressed_at, swiping, last, to_phone, send) = (
                Rc::clone(&start),
                Rc::clone(&pressed_at),
                Rc::clone(&swiping),
                Rc::clone(&last),
                Rc::clone(&to_phone),
                Rc::clone(&send),
            );
            drag.connect_drag_end(move |_, dx, dy| {
                let (sx, sy) = start.get();
                last.borrow_mut().take();
                match classify_press(swiping.get(), pressed_at.get().elapsed()) {
                    Press::SwipeEnded => {
                        if let Some(point) = to_phone(sx + dx, sy + dy) {
                            send(at(Map::new(), point));
                        }
                        send(action("singlerelease"));
                    }
                    Press::Hold => {
                        if let Some(point) = to_phone(sx, sy) {
                            send(long_press(point));
                        }
                    }
                    Press::Tap => {
                        if let Some(point) = to_phone(sx, sy) {
                            send(at(action("singleclick"), point));
                        } else {
                            debug_log!(
                                "[Phone screen] tap at {sx:.0},{sy:.0} not on the phone's picture \
                                 (no picture, no phone screen size, or outside it)"
                            );
                        }
                    }
                }
                swiping.set(false);
            });
        }
        // The grab was lost mid-drag (another window took focus, the compositor
        // cancelled the sequence): GTK says `cancel`, not `drag-end`, and the
        // phone's finger stayed down.
        {
            let (swiping, last, send) = (Rc::clone(&held_drag), Rc::clone(&last), Rc::clone(&send));
            drag.connect_cancel(move |_, _| {
                last.borrow_mut().take();
                release_held_drag(&swiping, &*send);
            });
        }
        picture.add_controller(drag);
    }

    // Right click is Back, middle click is Home — scrcpy's mapping.
    {
        let click = gtk::GestureClick::builder().button(0).build();
        let send = Rc::clone(&send);
        click.connect_pressed(move |gesture, _, _, _| match gesture.current_button() {
            gdk::BUTTON_SECONDARY => send(action("backclick")),
            gdk::BUTTON_MIDDLE => send(action("middleclick")),
            _ => {}
        });
        picture.add_controller(click);
    }

    // Scroll where the pointer is.
    {
        let pointer = Rc::new(Cell::new((0.0, 0.0)));
        let motion = gtk::EventControllerMotion::new();
        {
            let pointer = Rc::clone(&pointer);
            motion.connect_motion(move |_, x, y| pointer.set((x, y)));
        }
        picture.add_controller(motion);
        let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
        let (send, to_phone) = (Rc::clone(&send), Rc::clone(&to_phone));
        let device = Rc::clone(&device);
        let weak = picture.downgrade();
        scroll.connect_scroll(move |controller, dx, dy| {
            let (x, y) = pointer.get();
            let Some(point) = to_phone(x, y) else {
                return glib::Propagation::Proceed;
            };
            let wheel = controller.unit() == gdk::ScrollUnit::Wheel;
            let phone_per_desk = weak
                .upgrade()
                .zip(session_phone_screen(device.as_str()))
                .map_or(1.0, |(picture, phone)| {
                    f64::from(phone.0) / f64::from(picture.width().max(1))
                });
            // The point rides in the (reliable) scroll packet itself: sent
            // apart on the unordered pointer channel it could arrive after it.
            let mut payload = at(action("scroll"), point);
            payload.insert(
                "dx".to_string(),
                Value::from(scroll_units(dx, wheel, phone_per_desk)),
            );
            payload.insert(
                "dy".to_string(),
                Value::from(scroll_units(dy, wheel, phone_per_desk)),
            );
            send(payload);
            glib::Propagation::Stop
        });
        picture.add_controller(scroll);
    }

    // Typing goes straight to the phone. In the capture phase: in the bubble
    // phase the window's own key bindings (arrows and Tab move the focus,
    // Space and Enter press a focused header button) took those keys first.
    // Text comes through an input method (compose keys, dead keys, IBus for
    // Marathi or Hindi, emoji), committed to the phone whole; what it is still
    // composing shows under the picture. Without control the keys stay this
    // window's own, and the strip says typing needs control (asking for it).
    {
        // A key with nowhere to go: said in the strip, and control asked for
        // now (the phone may have just turned its service on), not at the
        // next backed-off retry.
        let without_control = {
            let (daemon, device, picture) =
                (daemon.clone(), Rc::clone(&device), picture.downgrade());
            let (typed, last, asks, drops) = (
                Rc::clone(&typed_without_control),
                Rc::clone(&last_control_request),
                Rc::clone(&control_asks),
                Rc::clone(&drops),
            );
            Rc::new(move || {
                input_without_control(device.as_str(), &drops);
                typed.set(Some(std::time::Instant::now()));
                let has_picture = picture.upgrade().is_some_and(|p| p.paintable().is_some());
                if may_ask_control(
                    window_session(device.as_str()).0,
                    has_picture,
                    session_phone_screen(device.as_str()).is_some(),
                ) && last.get().elapsed() >= std::time::Duration::from_secs(2)
                {
                    daemon.send(DaemonCommand::RequestPhoneControl(device.to_string()));
                    last.set(std::time::Instant::now());
                    asks.set(0);
                }
            })
        };
        {
            let (send, device, without_control, sent) = (
                Rc::clone(&send),
                Rc::clone(&device),
                Rc::clone(&without_control),
                Rc::clone(&sent),
            );
            im.connect_commit(move |_, text| {
                if !remote_control_lease_active(device.as_str()) {
                    return without_control();
                }
                if let Some(payload) = paste_payload(text) {
                    sent_to_phone(&sent);
                    send(payload);
                }
            });
        }
        let composing = gtk::Label::builder()
            .halign(gtk::Align::Center)
            .valign(gtk::Align::End)
            .margin_bottom(12)
            .css_classes(["osd", "toolbar"])
            .visible(false)
            .build();
        overlay.add_overlay(&composing);
        {
            let composing = composing.downgrade();
            im.connect_preedit_changed(move |im| {
                let (text, _, _) = im.preedit_string();
                if let Some(label) = composing.upgrade() {
                    label.set_label(&text);
                    label.set_visible(!text.is_empty());
                }
            });
        }
        // The input method follows the window's focus.
        {
            let im = im.downgrade();
            window.connect_is_active_notify(move |window| {
                if let Some(im) = im.upgrade() {
                    if window.is_active() {
                        im.focus_in();
                    } else {
                        im.focus_out();
                    }
                }
            });
        }
        let (send, device, sent) = (Rc::clone(&send), Rc::clone(&device), Rc::clone(&sent));
        keys.connect_key_pressed(move |controller, keyval, _, state| {
            // This window's own: full screen on F11, Esc leaves it (Esc is
            // the phone's only when the window is not full screen).
            if let Some(window) = controller
                .widget()
                .and_then(|widget| widget.downcast::<gtk::Window>().ok())
            {
                if keyval == Key::F11 {
                    window.set_fullscreened(!window.is_fullscreen());
                    return glib::Propagation::Stop;
                }
                if keyval == Key::Escape && window.is_fullscreen() {
                    window.set_fullscreened(false);
                    return glib::Propagation::Stop;
                }
            }
            if !remote_control_lease_active(device.as_str()) {
                let focus_on_button = controller
                    .widget()
                    .and_then(|widget| widget.downcast::<gtk::Window>().ok())
                    .and_then(|window| gtk::prelude::GtkWindowExt::focus(&window))
                    .is_some_and(|focus| focus.is::<gtk::Button>());
                if is_typing(keyval, state, focus_on_button) {
                    without_control();
                }
                return glib::Propagation::Proceed;
            }
            // Paste: the computer's clipboard is typed into the phone's field,
            // whatever the phone's own clipboard holds.
            if is_paste(keyval, state) {
                if let Some(widget) = controller.widget() {
                    let (send, sent) = (Rc::clone(&send), Rc::clone(&sent));
                    widget.clipboard().read_text_async(
                        None::<&gtk::gio::Cancellable>,
                        move |text| match text {
                            Ok(Some(text)) => {
                                if let Some(payload) = paste_payload(&text) {
                                    sent_to_phone(&sent);
                                    send(payload);
                                }
                            }
                            _ => debug_log!(
                                "[Phone screen] paste: no text on this computer's clipboard"
                            ),
                        },
                    );
                }
                return glib::Propagation::Stop;
            }
            match key_payload(keyval, state) {
                Some(payload) => {
                    sent_to_phone(&sent);
                    send(payload);
                    glib::Propagation::Stop
                }
                None => glib::Propagation::Proceed,
            }
        });
        window.add_controller(keys);
    }

    window.set_content(Some(&toolbar));
    window.present();
    picture.grab_focus();
}

/// With `DESKLINK_FRAME_DIR` set: `touch $DESKLINK_FRAME_DIR/request` and the
/// window writes what it shows to `frame.png` there — the device test
/// harness's eyes (a release build too, so latency is measured on what ships).
/// The phone's screen is private: written for this user only (0600), never
/// through a link, and only into a folder of this user's that nobody else can
/// write ([`crate::device_links::webrtc::screen::frame_dir`]).
fn save_frame_on_request(picture: &gtk::Picture) {
    let Some(dir) = crate::device_links::webrtc::screen::frame_dir() else {
        return;
    };
    if std::fs::remove_file(dir.join("request")).is_err() {
        return;
    }
    let (Some(paintable), Some(native)) = (picture.paintable(), picture.native()) else {
        return;
    };
    let Some(renderer) = native.renderer() else {
        return;
    };
    let (width, height) = (paintable.intrinsic_width(), paintable.intrinsic_height());
    let snapshot = gtk::Snapshot::new();
    paintable.snapshot(&snapshot, f64::from(width), f64::from(height));
    if let Some(node) = snapshot.to_node() {
        let png = renderer.render_texture(node, None).save_to_png_bytes();
        let written =
            crate::device_links::webrtc::screen::open_private(dir, "frame.png.tmp", false)
                .and_then(|mut file| std::io::Write::write_all(&mut file, &png))
                .and_then(|()| std::fs::rename(dir.join("frame.png.tmp"), dir.join("frame.png")));
        if let Err(error) = written {
            eprintln!("[DeskLink] Could not save the shown frame: {error}");
        }
    }
}

/// `DESKLINK_DEBUG`: a `phone-screen-paint` line every 2 s while it lives —
/// how long a decoded frame waits from the sink to GTK's main loop (the
/// paintable invalidated) and from there to the frame clock painting it.
/// Dropped (its handlers with it) when the window shows another paintable.
struct PaintWatch {
    paintable: gdk::Paintable,
    invalidated: Option<glib::SignalHandlerId>,
    clock: gdk::FrameClock,
    painted: Option<glib::SignalHandlerId>,
}

impl PaintWatch {
    /// `None` until the picture is realized (no frame clock yet).
    fn start(picture: &gtk::Picture, paintable: &gdk::Paintable, device: &str) -> Option<Self> {
        use std::time::{Duration, Instant};
        let clock = picture.frame_clock()?;
        // (sink to invalidate ms, invalidated at)
        type Invalidated = (Option<f64>, Instant);
        let pending: Rc<Cell<Option<Invalidated>>> = Rc::default();
        let invalidated = {
            let (pending, device) = (Rc::clone(&pending), device.to_string());
            paintable.connect_invalidate_contents(move |_| {
                if pending.get().is_none() {
                    let queued = crate::device_links::webrtc::screen::stream_for(&device)
                        .and_then(|stream| stream.since_last_frame())
                        .map(|since| since.as_secs_f64() * 1e3);
                    pending.set(Some((queued, Instant::now())));
                }
            })
        };
        // (queued sum, queued n, queued max, paint sum, painted n, paint max)
        let sums = Cell::new((0.0, 0u32, 0f64, 0.0, 0u32, 0f64));
        let line_at = Cell::new(Instant::now());
        let painted = clock.connect_after_paint(move |_| {
            if let Some((queued, at)) = pending.take() {
                let painted = at.elapsed().as_secs_f64() * 1e3;
                let (mut qs, mut qn, mut qm, ps, pn, pm) = sums.get();
                if let Some(queued) = queued {
                    (qs, qn, qm) = (qs + queued, qn + 1, qm.max(queued));
                }
                sums.set((qs, qn, qm, ps + painted, pn + 1, pm.max(painted)));
            }
            if line_at.get().elapsed() >= Duration::from_secs(2) {
                let (qs, qn, qm, ps, pn, pm) = sums.take();
                if pn > 0 {
                    eprintln!(
                        "[DeskLink] phone-screen-paint: {pn} frames, sink to main loop {:.1} ms avg / {qm:.1} max, \
                         to painted {:.1} ms avg / {pm:.1} max",
                        qs / f64::from(qn.max(1)),
                        ps / f64::from(pn),
                    );
                }
                line_at.set(Instant::now());
            }
        });
        Some(Self {
            paintable: paintable.clone(),
            invalidated: Some(invalidated),
            clock,
            painted: Some(painted),
        })
    }
}

impl Drop for PaintWatch {
    fn drop(&mut self) {
        // A disposed object (the stream's paintable once its sink stopped,
        // the clock of a closed window) has dropped its handlers already:
        // disconnecting one again is a GLib critical.
        fn disconnect(object: &impl IsA<glib::Object>, id: Option<glib::SignalHandlerId>) {
            let Some(id) = id else { return };
            // SAFETY: a live object (held by this watch) and an id GLib handed
            // out for it; GLib never reuses handler ids, so a dropped handler's
            // id cannot name another one.
            let connected = unsafe {
                glib::gobject_ffi::g_signal_handler_is_connected(
                    object.as_ref().as_ptr(),
                    id.as_raw(),
                ) != 0
            };
            if connected {
                object.disconnect(id);
            }
        }
        disconnect(&self.paintable, self.invalidated.take());
        disconnect(&self.clock, self.painted.take());
    }
}

/// Whether the UI font is over `px` pixels (the default is about 15).
fn text_over(px: f64) -> bool {
    let Some(settings) = gtk::Settings::default() else {
        return false;
    };
    let Some(name) = settings.gtk_font_name() else {
        return false;
    };
    let points =
        gtk::pango::FontDescription::from_string(&name).size() as f64 / gtk::pango::SCALE as f64;
    points * f64::from(settings.gtk_xft_dpi()) / 1024.0 / 72.0 > px
}

/// The header's title: the phone's name in the serif with its last word in
/// italic, over one mono line (route, time, battery) in capitals. The stage
/// is always dark, so the accent is the dark theme's.
#[derive(Clone)]
struct StageTitle {
    root: gtk::Box,
    name: gtk::Label,
    line: gtk::Label,
}

struct StageTitleWeak(
    glib::WeakRef<gtk::Box>,
    glib::WeakRef<gtk::Label>,
    glib::WeakRef<gtk::Label>,
);

impl StageTitleWeak {
    fn upgrade(&self) -> Option<StageTitle> {
        Some(StageTitle {
            root: self.0.upgrade()?,
            name: self.1.upgrade()?,
            line: self.2.upgrade()?,
        })
    }
}

impl StageTitle {
    fn new() -> Self {
        let name = gtk::Label::builder()
            .xalign(0.0)
            .css_classes(["dl-serif", "stage-name"])
            .accessible_role(gtk::AccessibleRole::Heading)
            .build();
        let line = gtk::Label::builder()
            .xalign(0.0)
            .css_classes(["dl-mono", "stage-line", "subtitle"])
            .visible(false)
            .build();
        let root = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .valign(gtk::Align::Center)
            .build();
        root.append(&name);
        root.append(&line);
        let title = Self { root, name, line };
        title.set_title("Device screen");
        title
    }

    fn set_title(&self, text: &str) {
        // Kept in the widget's name, as the serif titles do.
        self.name.set_widget_name(text);
        let accent = crate::window::ui_kit::tokens::value("dl_accent_text", true, false)
            .unwrap_or("#a9b4ff");
        let markup = match text.rsplit_once(' ') {
            Some((head, word)) => format!(
                "{} <i><span foreground=\"{accent}\">{}</span></i>",
                glib::markup_escape_text(head),
                glib::markup_escape_text(word)
            ),
            None => glib::markup_escape_text(text).to_string(),
        };
        self.name.set_markup(&markup);
    }

    fn set_subtitle(&self, text: &str) {
        self.line.set_label(&text.to_uppercase());
        self.line.set_visible(!text.is_empty());
    }

    fn title(&self) -> String {
        self.name.widget_name().to_string()
    }

    fn downgrade(&self) -> StageTitleWeak {
        StageTitleWeak(
            self.root.downgrade(),
            self.name.downgrade(),
            self.line.downgrade(),
        )
    }
}

fn phone_status_line(
    battery: Option<&crate::device_links::device::BatteryStatus>,
    time: &str,
) -> String {
    match battery.filter(|battery| battery.current_charge >= 0) {
        Some(battery) => format!(
            "{time} · {}%{}",
            battery.current_charge,
            if battery.is_charging { " ⚡" } else { "" }
        ),
        None => time.to_string(),
    }
}

/// The session as the Phone Screen window reads it, and whether the device is
/// viewing this computer's screen instead. One session per device serves both
/// directions: a share of this desk is not the phone's screen, and read as it
/// the window said "Waiting for <phone>: tap Allow there" for a prompt nobody
/// had been shown, then "did not answer".
fn window_session(device_id: &str) -> (Option<SessionState>, bool) {
    crate::device_links::webrtc::remote_session::sessions()
        .lock()
        .ok()
        .map_or((None, false), |open| window_view(open.get(device_id)))
}

fn window_view(
    session: Option<&crate::device_links::webrtc::remote_session::RemoteSession>,
) -> (Option<SessionState>, bool) {
    use crate::device_links::webrtc::remote_session::ScreenDirection;
    let Some(session) = session else {
        return (None, false);
    };
    let desk_shared = session.direction() == Some(ScreenDirection::DesktopToPhone)
        && !matches!(session.state(), SessionState::Idle | SessionState::Stopped);
    if desk_shared {
        (None, true)
    } else {
        (Some(session.state()), false)
    }
}

/// Whether the session ended with a word on how (declined, stopped, no
/// answer), rather than with the link under it.
fn session_said_why(device_id: &str) -> bool {
    crate::device_links::webrtc::remote_session::sessions()
        .lock()
        .ok()
        .and_then(|open| open.get(device_id)?.viewer_state())
        .is_some()
}

fn session_control_denial(device_id: &str) -> Option<String> {
    crate::device_links::webrtc::remote_session::sessions()
        .lock()
        .ok()?
        .get(device_id)?
        .control_denial()
        .map(str::to_string)
}

fn session_ended_reason(device_id: &str) -> Option<String> {
    crate::device_links::webrtc::remote_session::sessions()
        .lock()
        .ok()?
        .get(device_id)?
        .ended_reason()
        .map(str::to_string)
}

fn session_granted_at(device_id: &str) -> Option<std::time::Instant> {
    crate::device_links::webrtc::remote_session::sessions()
        .lock()
        .ok()?
        .get(device_id)?
        .granted_at()
}

fn session_typing_refusal(device_id: &str) -> Option<(String, std::time::Instant)> {
    crate::device_links::webrtc::remote_session::sessions()
        .lock()
        .ok()?
        .get(device_id)?
        .typing_refusal()
        .map(|(code, at)| (code.to_string(), at))
}

fn session_phone_screen(device_id: &str) -> Option<(i32, i32)> {
    crate::device_links::webrtc::remote_session::sessions()
        .lock()
        .ok()?
        .get(device_id)?
        .phone_screen()
}

fn remote_control_lease_active(device_id: &str) -> bool {
    crate::device_links::webrtc::coordinator::has_remote_control_lease(device_id)
}

/// Ctrl+V or Shift+Insert.
fn is_paste(keyval: Key, state: gdk::ModifierType) -> bool {
    let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
    let shift = state.contains(gdk::ModifierType::SHIFT_MASK);
    (ctrl && !shift && matches!(keyval, Key::v | Key::V)) || (shift && keyval == Key::Insert)
}

/// Text from the computer's clipboard, typed into the phone's focused field
/// as one edit; at most 16 KiB (a data-channel message holds 128).
pub(crate) fn paste_payload(text: &str) -> Option<Map<String, Value>> {
    if text.is_empty() {
        return None;
    }
    let text =
        crate::device_links::webrtc::remote_session::cut_to_bytes(text.to_string(), 16 * 1024);
    let mut payload = Map::new();
    payload.insert("key".to_string(), Value::String(text));
    Some(payload)
}

/// One key for the phone's focused field (`AccessibilityTyping` there): a
/// special key by code, or the character it types. `None` for a key that
/// types nothing (a lone modifier, a dead key).
pub(crate) fn key_payload(keyval: Key, state: gdk::ModifierType) -> Option<Map<String, Value>> {
    let mut payload = Map::new();
    for (name, mask) in [
        ("shift", gdk::ModifierType::SHIFT_MASK),
        ("ctrl", gdk::ModifierType::CONTROL_MASK),
        ("alt", gdk::ModifierType::ALT_MASK),
        ("super", gdk::ModifierType::SUPER_MASK),
    ] {
        payload.insert(name.to_string(), Value::Bool(state.contains(mask)));
    }
    let special = map_gdk_key_to_special(keyval);
    if special > 0 {
        payload.insert("specialKey".to_string(), Value::from(special));
    } else {
        let text = keyval.to_unicode().filter(|c| !c.is_control())?;
        payload.insert("key".to_string(), Value::String(text.to_string()));
    }
    Some(payload)
}

pub(crate) fn map_gdk_key_to_special(keyval: Key) -> i32 {
    match keyval {
        Key::BackSpace => 1,
        Key::Tab => 2,
        Key::Left => 4,
        Key::Up => 5,
        Key::Right => 6,
        Key::Down => 7,
        Key::Page_Up => 8,
        Key::Page_Down => 9,
        Key::Home => 10,
        Key::End => 11,
        Key::Return | Key::KP_Enter => 12,
        Key::Delete => 13,
        Key::Escape => 14,
        Key::Sys_Req => 15,
        Key::Scroll_Lock => 16,
        Key::F1 => 21,
        Key::F2 => 22,
        Key::F3 => 23,
        Key::F4 => 24,
        Key::F5 => 25,
        Key::F6 => 26,
        Key::F7 => 27,
        Key::F8 => 28,
        Key::F9 => 29,
        Key::F10 => 30,
        Key::F11 => 31,
        Key::F12 => 32,
        _ => 0,
    }
}

/// Lets go of a drag held on the phone (a `singlerelease`), once, if one is.
fn release_held_drag(held: &Cell<bool>, send: &dyn Fn(Map<String, Value>)) {
    if held.replace(false) {
        send(action("singlerelease"));
    }
}

/// When the Phone Screen window asks the phone to share its screen. It asks
/// at the start and, when the link dropped and came back, again; it never asks
/// again after the phone declined or stopped sharing (the consent dialog
/// would come back every few seconds): that is the person's choice, through
/// "Ask Again".
#[derive(Default)]
struct Restarter {
    last_ask: Option<std::time::Instant>,
    gave_up: bool,
    /// Gave up because the phone never answered within [`ASK_WAIT`].
    timed_out: bool,
    /// The phone's person tapped Allow for this ask (F33).
    answered: bool,
    /// The phone said `view-granted` for this ask at least once.
    acknowledged: bool,
}

/// A fresh ask is left alone this long before the answer is judged.
const ASK_SETTLE: std::time::Duration = std::time::Duration::from_secs(3);

impl Restarter {
    fn gave_up(&self) -> bool {
        self.gave_up
    }

    fn sent(&mut self, now: std::time::Instant) {
        self.last_ask = Some(now);
    }

    fn timed_out(&self) -> bool {
        self.timed_out
    }

    /// Whether the phone's person has its prompt to answer: asked, no
    /// picture yet, not given up.
    fn waiting(&self, state: Option<SessionState>, has_picture: bool) -> bool {
        !self.gave_up
            && !has_picture
            && matches!(
                state,
                Some(
                    SessionState::RequestingView
                        | SessionState::Viewing
                        | SessionState::RequestingControl
                        | SessionState::Controlling
                )
            )
    }

    /// True once, when the phone has left its prompt unanswered for
    /// [`ASK_WAIT`]: the caller stops the view, and the window says so
    /// (never an endless spinner).
    fn waited_out(
        &mut self,
        state: Option<SessionState>,
        has_picture: bool,
        now: std::time::Instant,
    ) -> bool {
        let out = self.waiting(state, has_picture)
            && self
                .last_ask
                .is_some_and(|at| now.saturating_duration_since(at) >= ASK_WAIT);
        if out {
            self.gave_up = true;
            self.timed_out = true;
        }
        out
    }

    /// The phone said again that its person is answering (Allow tapped,
    /// Android's sheet up): the wait for the picture starts from then.
    fn answering(&mut self, at: std::time::Instant) {
        if self.last_ask.is_some_and(|ask| at > ask) {
            // The phone's first `view-granted` comes at once with the ask; only
            // a later one is its person tapping Allow.
            self.answered = self.acknowledged;
            self.acknowledged = true;
            self.last_ask = Some(at);
        }
    }

    fn ask_again(&mut self) {
        *self = Self::default();
    }

    /// Whether to send a start request now. `said_why`: the session ended
    /// with a word on how (the phone declined or stopped, or no answer came:
    /// its `ViewerState`), not because the link under it went.
    ///
    /// A session the link took is asked for again once the link is ready; it
    /// is never read as a refusal. Telling the two apart by the link's state
    /// alone did not work: a rebuilt peer resets the session and is ready
    /// again within a second, before the window ever saw the link down, and
    /// the window said "stopped sharing its screen" for good.
    fn step(
        &mut self,
        state: Option<SessionState>,
        said_why: bool,
        link_ready: bool,
        now: std::time::Instant,
    ) -> bool {
        if self
            .last_ask
            .is_some_and(|at| now.saturating_duration_since(at) < ASK_SETTLE)
        {
            return false;
        }
        let start = match state {
            None | Some(SessionState::Idle) => link_ready && !self.gave_up,
            Some(SessionState::Stopped) if self.gave_up => false,
            // The phone said no, or stopped: the person asks again.
            Some(SessionState::Stopped) if said_why => {
                self.gave_up = true;
                false
            }
            // The link took it: asked again once the link is back.
            Some(SessionState::Stopped) => link_ready,
            _ => false,
        };
        if start {
            self.last_ask = Some(now);
        }
        start
    }
}

/// The strip's sentence is the whole sentence: libadwaita's banner cuts a long
/// title with an ellipsis (at large text a 420 px window held "Turn it …"),
/// so its label wraps without a limit instead.
pub(crate) fn unclip(banner: &adw::Banner) {
    let mut stack = vec![banner.clone().upcast::<gtk::Widget>()];
    while let Some(widget) = stack.pop() {
        if let Some(label) = widget.downcast_ref::<gtk::Label>() {
            label.set_ellipsize(gtk::pango::EllipsizeMode::None);
            label.set_lines(-1);
        }
        let mut child = widget.first_child();
        while let Some(next) = child {
            child = next.next_sibling();
            stack.push(next);
        }
    }
}

#[cfg(debug_assertions)]
thread_local! {
    static DEBUG_PICTURE: RefCell<Option<gdk::Paintable>> = const { RefCell::new(None) };
    static DEBUG_NAME: RefCell<Option<(String, String)>> = const { RefCell::new(None) };
}

#[cfg(debug_assertions)]
fn debug_picture() -> Option<gdk::Paintable> {
    DEBUG_PICTURE.with(|picture| picture.borrow().clone())
}

#[cfg(debug_assertions)]
fn debug_name() -> Option<(String, String)> {
    DEBUG_NAME.with(|name| name.borrow().clone())
}

/// Debug e2e, `phone-screen MODE`: the window over a made-up session
/// (`connecting`, `live`, `viewonly`, `typing`, `stopped`, `denied`), named
/// "Pixel 9", with a drawn lock screen as the picture where there is one.
#[cfg(debug_assertions)]
pub(crate) fn debug_show(
    daemon: DaemonHandle,
    device: String,
    parent: &impl IsA<gtk::Window>,
    mode: &str,
) {
    use crate::device_links::webrtc::remote_session::{sessions, RemoteSession};
    if mode == "close" {
        let open: Vec<_> = OPEN_WINDOWS.with(|open| open.borrow().values().cloned().collect());
        for window in open.iter().filter_map(|window| window.upgrade()) {
            window.close();
        }
        return;
    }
    let (state, denial, typing, ended, picture) = match mode {
        "live" => (SessionState::Viewing, None, None, None, true),
        "viewonly" => (
            SessionState::Viewing,
            Some("DeskLink's accessibility service is off"),
            None,
            None,
            true,
        ),
        "typing" => (SessionState::Viewing, None, Some("no-field"), None, true),
        "stopped" => (SessionState::Stopped, None, None, Some("stopped"), false),
        "denied" => (SessionState::Stopped, None, None, Some("declined"), false),
        _ => (SessionState::RequestingView, None, None, None, false),
    };
    if let Ok(mut all) = sessions().lock() {
        let mut session = RemoteSession::new();
        session.debug_set(state, denial, typing, ended);
        all.insert(device.clone(), session);
    }
    DEBUG_NAME.with(|name| {
        name.replace(Some(("Pixel 9".into(), "12:41 \u{b7} 82%".into())));
    });
    DEBUG_PICTURE.with(|slot| {
        slot.replace(picture.then(|| lock_screen().upcast()));
    });
    show_remote_control_dialog(daemon, device, parent);
}

/// A drawn lock screen: a dark gradient, the time and the date.
#[cfg(debug_assertions)]
fn lock_screen() -> gdk::MemoryTexture {
    let (w, h) = (360, 780);
    let mut surface =
        gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, w, h).expect("surface");
    {
        let cr = gtk::cairo::Context::new(&surface).expect("context");
        let gradient = gtk::cairo::LinearGradient::new(0.0, 0.0, 0.0, f64::from(h));
        gradient.add_color_stop_rgb(0.0, 0.1, 0.14, 0.34);
        gradient.add_color_stop_rgb(1.0, 0.03, 0.05, 0.12);
        let _ = cr.set_source(&gradient);
        let _ = cr.paint();
        cr.set_source_rgb(1.0, 1.0, 1.0);
        cr.set_font_size(72.0);
        cr.move_to(90.0, 250.0);
        let _ = cr.show_text("12:41");
        cr.set_font_size(18.0);
        cr.move_to(88.0, 290.0);
        let _ = cr.show_text("Wednesday, 19 November");
    }
    let stride = surface.stride() as usize;
    let bytes = surface.data().map(|d| d.to_vec()).unwrap_or_default();
    gdk::MemoryTexture::new(
        w,
        h,
        gdk::MemoryFormat::B8g8r8a8Premultiplied,
        &glib::Bytes::from_owned(bytes),
        stride,
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_touchpad_scrolls_by_its_fingers_not_by_wheel_notches() {
        use super::scroll_units;
        assert_eq!(scroll_units(1.0, true, 2.0), -3.0, "one notch, three units");
        // 10 desk pixels at 2x: 20 phone pixels, two thirds of a unit.
        assert!((scroll_units(-10.0, false, 2.0) - 20.0 / 30.0).abs() < 1e-9);
        assert!(
            scroll_units(0.5, false, 2.0).abs() < 0.1,
            "a tiny step stays tiny"
        );
    }

    use super::*;

    /// The sound switch is in the header, at its start so the title is centred in the room left (with the window's own Minimise,
    /// Maximise and Close), the phone's own keys alone in the floating pill
    /// under the picture, which is flat and in the stage's colours.
    #[test]
    fn the_header_holds_sound_and_the_pill_only_the_phone_keys() {
        let production = crate::source_scan::production(include_str!("remote_control.rs"));
        assert!(production.contains("header_tools.append(&speaker);"));
        assert!(!production.contains("keys.append(&speaker);"));
        assert!(production.contains(".decoration_layout(\":minimize,maximize,close\")"));
        let css = include_str!("style.css");
        assert!(css.contains(".remote-window .floating-toolbar {"));
        assert!(css.contains("background-color: alpha(@dl_stage_raised, 0.92);"));
        // The names of the two buttons, in the one apostrophe the app uses.
        assert!(production.contains("Play the device\\u{2019}s sound here"));
    }

    /// Full screen (F11, or the header button) used to be refused because it
    /// hid the header, the only way back. It is allowed now only with a way
    /// back that needs no header: Esc and F11 leave it, and the header and the
    /// phone's keys return with any pointer motion.
    #[test]
    fn full_screen_always_has_a_way_back() {
        let production = crate::source_scan::production(include_str!("remote_control.rs"));
        assert!(production.contains("keyval == Key::F11"));
        assert!(production.contains("keyval == Key::Escape && window.is_fullscreen()"));
        assert!(production.contains("connect_motion"));
        assert!(production.contains("toolbar.set_reveal_top_bars(true)"));
        // Hidden only after the pointer rested, and only when full screen.
        assert!(production.contains("w.is_fullscreen()"));
        assert!(production.contains(".decoration_layout(\":minimize,maximize,close\")"));
    }

    /// (A COPY-2 pin for this window's own buttons; the rest of the desk is
    /// covered by the palette and notification tests.)
    /// Every tooltip and accessible name in this window is sentence case
    /// ("Phone recent apps"), like the rest of the desk.
    #[test]
    fn the_viewer_buttons_are_sentence_case() {
        let production = crate::source_scan::production(include_str!("remote_control.rs"));
        let title_case = |text: &str| {
            let mut words = text.split(' ');
            words.next();
            words.any(|word| {
                word.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                    && word.chars().skip(1).all(|c| c.is_ascii_lowercase())
            })
        };
        let mut seen = 0;
        for line in production.lines() {
            for marker in [
                "tooltip_text(\"",
                "Property::Label(\"",
                "set_tooltip_text(Some(\"",
            ] {
                if let Some(at) = line.find(marker) {
                    seen += 1;
                    let text = &line[at + marker.len()..];
                    let text = &text[..text.find('"').unwrap_or(text.len())];
                    assert!(!title_case(text), "Title Case: {text:?}");
                }
            }
        }
        assert!(seen > 1, "the scan found the buttons ({seen})");
        // The ones that were Title Case, as the tooltips list them.
        for text in [
            "Phone back (or right-click)",
            "Phone home (or middle-click)",
            "Phone recent apps",
        ] {
            assert!(production.contains(&format!("\"{text}\"")), "{text}");
        }
    }

    #[test]
    fn the_window_takes_the_shape_of_the_screen_it_shows() {
        let chrome = (0, 100);
        // A phone: tall. A tablet: wide. A square-ish laptop screen.
        let phone = fitted_window((864, 1920), chrome, (1840, 960)).unwrap();
        assert!(phone.1 <= 960 && phone.0 < phone.1, "{phone:?}");
        let tablet = fitted_window((1920, 1200), chrome, (1840, 960)).unwrap();
        assert!(tablet.0 > tablet.1, "{tablet:?}");
        assert_eq!(tablet.0, 1060);
        // Whatever the shape, the picture's own aspect is kept to a pixel.
        for (video, limit) in [((864, 1920), (1840, 960)), ((1920, 1200), (1400, 700))] {
            let (w, h) = fitted_window(video, chrome, limit).unwrap();
            let (pw, ph) = (f64::from(w - chrome.0), f64::from(h - chrome.1));
            let aspect = f64::from(video.0) / f64::from(video.1);
            assert!((pw / ph - aspect).abs() < 0.01, "{w}x{h}");
            assert!(w <= limit.0 && h <= limit.1, "{w}x{h} over {limit:?}");
        }
        assert_eq!(fitted_window((0, 0), chrome, (1000, 800)), None);
    }

    #[test]
    fn a_point_maps_through_the_letterbox_to_phone_pixels() {
        // 576x1280 video of a 1080x2400 phone, shown in a 1000x1000 widget:
        // scaled to 450x1000, centred with 275 px bars either side.
        let video = (576.0, 1280.0);
        let phone = (1080, 2400);
        let widget = (1000.0, 1000.0);
        assert_eq!(
            map_to_phone((500.0, 500.0), widget, video, phone),
            Some((540, 1200))
        );
        assert_eq!(
            map_to_phone((275.0, 0.0), widget, video, phone),
            Some((0, 0))
        );
        assert_eq!(
            map_to_phone((725.0, 1000.0), widget, video, phone),
            Some((1079, 2399))
        );
        // The black bars are not the phone.
        assert_eq!(map_to_phone((100.0, 500.0), widget, video, phone), None);
        assert_eq!(map_to_phone((900.0, 500.0), widget, video, phone), None);
        // Nothing to map onto yet.
        assert_eq!(
            map_to_phone((500.0, 500.0), widget, (0.0, 0.0), phone),
            None
        );
    }

    /// Not granted: a strip with the instruction and the one action. Granted: no
    /// strip and the buttons enabled, with no click. Revoked: back.
    #[test]
    fn the_control_strip_follows_the_grant_and_goes_by_itself() {
        let notice = |state, denial, lease| {
            status_notice(Seen {
                state,
                has_picture: true,
                denial,
                lease_active: lease,
                phone: "Pixel",
                ..Seen::default()
            })
        };
        let asking = notice(Some(SessionState::Viewing), None, false).unwrap();
        assert_eq!(asking.text, "View only: asking Pixel for control…");
        assert_eq!(asking.button, None);

        let refused = notice(
            Some(SessionState::Viewing),
            Some("Enable DeskLink accessibility control on this Android device"),
            false,
        )
        .unwrap();
        assert_eq!(
            refused.button,
            Some(("Ask again", Action::RequestControl)),
            "an older phone: the one action asks for control again"
        );
        assert!(
            refused.text.starts_with(
                "View only: control needs DeskLink\u{2019}s accessibility service on Pixel"
            ),
            "{}",
            refused.text
        );
        // There is no "Let <computer> control this phone" switch for this: never sent there.
        assert!(!refused.text.contains("Let "));

        // Granted: nothing is said, whatever the state or a stale reason says.
        for state in [
            SessionState::Viewing,
            SessionState::RequestingControl,
            SessionState::Controlling,
        ] {
            assert_eq!(notice(Some(state), Some("stale"), true), None);
        }
        // Revoked: it comes back.
        assert!(notice(Some(SessionState::Viewing), Some("x"), false)
            .unwrap()
            .button
            .is_some());
        // Other states keep their own words and never offer to ask.
        let locked = notice(Some(SessionState::PausedLocked), None, false).unwrap();
        assert_eq!(locked.button, None);
        assert_eq!(notice(Some(SessionState::Idle), None, false), None);
    }

    /// The holder's neutral `control-denied` codes (after a `wantControl` view): accessibility says who has not turned it
    /// on and offers Ask on phone; not allowed and not supported are final and offer nothing to repeat.
    #[test]
    fn the_neutral_control_denials_are_said_plainly() {
        let notice = |denial, askable| {
            status_notice(Seen {
                state: Some(SessionState::Viewing),
                has_picture: true,
                denial: Some(denial),
                phone: "Pixel",
                askable,
                ..Seen::default()
            })
            .unwrap()
        };
        let off = notice("accessibility_off", true);
        assert_eq!(off.text, "View only: Pixel hasn\u{2019}t turned on Accessibility. Ask on phone, then Allow there.");
        assert_eq!(off.button, Some(("Ask on phone", Action::AskPhone)));
        let plain = notice("accessibility_off", false);
        assert_eq!(
            plain.text,
            "View only: Pixel hasn\u{2019}t turned on Accessibility. Turn it on there."
        );
        let no = notice("not_allowed", true);
        assert_eq!(no.text, "View only: Pixel did not allow control");
        assert_eq!(no.button, None);
        let unsupported = notice("not_supported", true);
        assert_eq!(
            unsupported.text,
            "View only: Pixel cannot be controlled from here"
        );
        assert_eq!(unsupported.button, None);
    }

    /// Refused for the accessibility service by a phone that can be asked:
    /// Ask on phone beside the words, then where the ask stands, in this
    /// window (waiting: no button; not now, no answer, unreachable, prompts
    /// off: Ask again).
    #[test]
    fn an_accessibility_refusal_offers_ask_on_phone() {
        use crate::device_links::asks::{words, AskState};
        let notice = |control_ask| {
            status_notice(Seen {
                state: Some(SessionState::Viewing),
                has_picture: true,
                denial: Some("Enable DeskLink accessibility control on this Android device"),
                phone: "Pixel",
                askable: true,
                control_ask,
                ..Seen::default()
            })
            .unwrap()
        };
        let first = notice(None);
        assert_eq!(first.button, Some(("Ask on phone", Action::AskPhone)));
        assert!(first.text.contains("Ask on phone"), "{}", first.text);
        assert!(!first.text.contains("Turn it on there"), "{}", first.text);
        let waiting = notice(Some(AskState::Waiting));
        assert_eq!(waiting.text, words(AskState::Waiting, "Pixel"));
        assert_eq!(waiting.button, None);
        for state in [
            AskState::Declined,
            AskState::TimedOut,
            AskState::Undelivered,
            AskState::Blocked,
        ] {
            let after = notice(Some(state));
            assert_eq!(after.text, words(state, "Pixel"));
            assert_eq!(after.button, Some(("Ask again", Action::AskPhone)));
        }
        // Another refusal is not the phone's to fix by an ask.
        let other = status_notice(Seen {
            state: Some(SessionState::Viewing),
            has_picture: true,
            denial: Some("busy"),
            phone: "Pixel",
            askable: true,
            ..Seen::default()
        })
        .unwrap();
        assert_eq!(other.button, Some(("Ask again", Action::RequestControl)));
    }

    /// The banner shows about two lines at a window as narrow as 420 px: no
    /// sentence is longer than that, so none is cut ("...(off and\u{2026}").
    #[test]
    fn every_banner_sentence_fits_two_lines() {
        let denials = [
            "Enable DeskLink accessibility control on this Android device",
            "Android turned off DeskLink accessibility control on this Android device (after an update or a force stop)",
            "something else",
        ];
        for denial in denials {
            for askable in [false, true] {
                for ask in [None, Some(crate::device_links::asks::AskState::Waiting)] {
                    let notice = status_notice(Seen {
                        state: Some(SessionState::Viewing),
                        has_picture: true,
                        denial: Some(denial),
                        phone: "Pixel 9",
                        askable,
                        control_ask: ask,
                        ..Seen::default()
                    });
                    if let Some(notice) = notice {
                        assert!(notice.text.chars().count() <= 105, "{}", notice.text);
                    }
                }
            }
        }
    }

    /// The banner's tooltip carries what its short sentence dropped, and the
    /// steps with a button; it is not overwritten by anything else.
    #[test]
    fn the_banner_tooltip_holds_the_dropped_explanation() {
        let stopped = status_notice(Seen {
            state: Some(SessionState::Viewing),
            has_picture: true,
            denial: Some(
                "Android turned off DeskLink accessibility control on this Android device",
            ),
            phone: "Pixel",
            askable: true,
            ..Seen::default()
        })
        .unwrap();
        let tip = banner_tooltip(&stopped, "denied", ACCESSIBILITY_STEPS).unwrap();
        assert!(tip.contains("force stop"), "{tip}");
        assert!(
            tip.contains("notification on the phone opens the setting"),
            "{tip}"
        );
        assert!(tip.contains(ACCESSIBILITY_STEPS), "{tip}");
        let plain = Notice {
            stopped: false,
            text: "View only".into(),
            button: None,
        };
        assert_eq!(banner_tooltip(&plain, "denied", ACCESSIBILITY_STEPS), None);
    }

    /// Android turned the service off (ColorOS on a force stop or an update):
    /// said as such, with the same one-click ask.
    #[test]
    fn a_service_android_turned_off_is_said_so() {
        let notice = status_notice(Seen {
            state: Some(SessionState::Viewing),
            has_picture: true,
            denial: Some(
                "Android turned off DeskLink accessibility control on this Android device \
                 (after an update or a force stop)",
            ),
            phone: "Pixel",
            askable: true,
            ..Seen::default()
        })
        .unwrap();
        assert!(
            notice.text.contains("is not running on Pixel"),
            "{}",
            notice.text
        );
        assert_eq!(notice.button, Some(("Ask on phone", Action::AskPhone)));
    }

    /// Every input kept for want of control is counted, but logged at most
    /// every 3 s with the count (a drag is dozens of events a second).
    #[test]
    fn kept_input_is_logged_paced_with_its_count() {
        let mut drops = PacedCount::every(std::time::Duration::from_secs(3));
        let t = std::time::Instant::now();
        assert_eq!(drops.count(t), Some(1), "the first is said at once");
        for ms in [10, 500, 2_999] {
            assert_eq!(drops.count(t + std::time::Duration::from_millis(ms)), None);
        }
        assert_eq!(drops.count(t + std::time::Duration::from_secs(3)), Some(4));
        assert_eq!(drops.count(t + std::time::Duration::from_secs(7)), Some(1));
    }

    /// Without control, typing is said in the strip (and control asked for);
    /// moving about the window is not, nor pressing its own focused button.
    #[test]
    fn typing_without_control_is_text_editing_keys_or_a_paste() {
        use gdk::ModifierType as M;
        let none = M::empty();
        for key in [
            Key::a,
            Key::space,
            Key::BackSpace,
            Key::Delete,
            Key::Return,
            Key::KP_Enter,
        ] {
            assert!(is_typing(key, none, false), "{key:?}");
        }
        assert!(is_typing(Key::v, M::CONTROL_MASK, false), "paste");
        assert!(is_typing(Key::A, M::SHIFT_MASK, false), "capital");
        for key in [
            Key::Tab,
            Key::Left,
            Key::Up,
            Key::Escape,
            Key::Home,
            Key::F5,
            Key::Shift_L,
        ] {
            assert!(!is_typing(key, none, false), "{key:?}");
        }
        assert!(!is_typing(Key::w, M::CONTROL_MASK, false), "a shortcut");
        for key in [Key::space, Key::Return, Key::KP_Enter] {
            assert!(
                !is_typing(key, none, true),
                "{key:?} presses the focused button"
            );
        }
        assert!(is_typing(Key::a, none, true), "a letter is still typing");
    }

    /// Keys never vanish (owner 11-16): typed without control, the strip says
    /// typing needs control (with the reason and its button); with control,
    /// it says why the phone's keys reached no text field, then goes.
    #[test]
    fn keys_that_reach_nothing_are_said_in_the_strip() {
        let viewing = Seen {
            state: Some(SessionState::Viewing),
            has_picture: true,
            phone: "Pixel",
            ..Seen::default()
        };
        let asking = status_notice(Seen {
            typed_without_control: true,
            ..viewing
        })
        .unwrap();
        assert_eq!(
            asking.text,
            "Typing needs control \u{b7} asking Pixel for control\u{2026}"
        );
        let refused = status_notice(Seen {
            typed_without_control: true,
            denial: Some("Enable DeskLink accessibility control on this Android device"),
            askable: true,
            ..viewing
        })
        .unwrap();
        assert!(
            refused.text.starts_with("Typing needs control"),
            "{}",
            refused.text
        );
        assert_eq!(refused.button, Some(("Ask on phone", Action::AskPhone)));

        let controlling = Seen {
            state: Some(SessionState::Controlling),
            lease_active: true,
            ..viewing
        };
        assert_eq!(
            status_notice(controlling),
            None,
            "typing works: nothing said"
        );
        let no_field = status_notice(Seen {
            typing: Some(crate::device_links::packet::TYPING_NO_TEXT_FIELD),
            ..controlling
        })
        .unwrap();
        assert!(
            no_field.text.contains("no text field is selected on Pixel"),
            "{}",
            no_field.text
        );
        assert_eq!(no_field.button, None);
        // Before the picture there is nothing to type into yet: the wait is said.
        let early = status_notice(Seen {
            has_picture: false,
            typing: Some("no-text-field"),
            ..controlling
        })
        .unwrap();
        assert!(
            early.text.starts_with("Waiting for Pixel"),
            "{}",
            early.text
        );
    }

    /// The button's ask is the shared one: `desklink.settings.request
    /// {set: {control: true}}`, a key the phone's table has.
    #[test]
    fn ask_on_phone_sends_the_control_request() {
        use crate::device_links::{asks, desk_features};
        let phone = format!("{}askctl", desk_features::TEST_OUTBOX_PREFIX);
        assert!(ask_phone_for_control(&phone));
        let sent = desk_features::test_sent(&phone);
        let packet = sent.last().expect("sent");
        assert_eq!(
            packet.packet_type,
            crate::device_links::packet::PACKET_TYPE_SETTINGS_REQUEST
        );
        assert_eq!(
            packet.body.get("set"),
            Some(&serde_json::json!({"control": true}))
        );
        assert_eq!(
            asks::phone_ask(&phone, CONTROL_KEY),
            Some(asks::AskState::Waiting)
        );
    }

    /// Before the phone's picture the window waits for its person's Allow, and says
    /// so; it never reads a refusal of control into "Control is off" (the owner's
    /// black window), and its end is explicit: declined, or no answer.
    #[test]
    fn before_the_picture_the_window_waits_for_allow_and_ends_explicitly() {
        let seen = Seen {
            phone: "realme 14 5G",
            ..Seen::default()
        };
        for state in [
            SessionState::RequestingView,
            SessionState::Viewing,
            SessionState::RequestingControl,
        ] {
            let waiting = status_notice(Seen {
                state: Some(state),
                denial: Some("The phone's screen is not being shared"),
                ..seen
            })
            .unwrap();
            assert_eq!(waiting.text, "Waiting for realme 14 5G: tap Allow there");
        }
        let ended = |timed_out, ended| {
            status_notice(Seen {
                state: Some(SessionState::Stopped),
                gave_up: true,
                timed_out,
                ended,
                ..seen
            })
            .unwrap()
            .text
        };
        let off = status_notice(Seen {
            state: Some(SessionState::Controlling),
            has_picture: true,
            lease_active: true,
            control_off: true,
            ..seen
        })
        .unwrap();
        assert_eq!(
            off.text,
            "Control stopped on realme 14 5G \u{b7} turn Accessibility back on there"
        );
        assert_eq!(ended(true, None), "realme 14 5G did not answer");
        assert_eq!(
            ended(false, Some("device_locked")),
            "realme 14 5G locked, so it stopped sharing · unlock it and try again"
        );
        assert_eq!(
            ended(false, Some("declined")),
            "Not allowed on realme 14 5G"
        );
        assert_eq!(
            ended(
                false,
                Some("Phone screen-sharing permission was not granted")
            ),
            "Not allowed on realme 14 5G"
        );
        assert_eq!(
            ended(false, Some("notifications_off")),
            "Notifications are off on realme 14 5G: open DeskLink there to allow"
        );
        assert_eq!(
            ended(false, None),
            "realme 14 5G stopped sharing its screen"
        );
    }

    /// No answer to the phone's prompt in [`ASK_WAIT`]: one stop, then the window has given up.
    #[test]
    fn an_unanswered_prompt_times_out_once() {
        let start = std::time::Instant::now();
        let mut restarter = Restarter::default();
        restarter.sent(start);
        let viewing = Some(SessionState::Viewing);
        assert!(restarter.waiting(viewing, false));
        assert!(!restarter.waited_out(viewing, false, start + std::time::Duration::from_secs(59)));
        // A picture arrived: nothing to time out.
        assert!(!restarter.waited_out(viewing, true, start + ASK_WAIT));
        assert!(restarter.waited_out(viewing, false, start + ASK_WAIT));
        assert!(restarter.gave_up() && restarter.timed_out());
        assert!(!restarter.waited_out(viewing, false, start + ASK_WAIT * 2));
        // Asking again starts over.
        restarter.ask_again();
        assert!(!restarter.timed_out() && !restarter.gave_up());
    }

    /// F25: the phone's second `view-granted` (Allow tapped, Android's sheet
    /// up) restarts the wait; an older one does not shorten it.
    #[test]
    fn allow_on_the_phone_keeps_the_ask_alive() {
        let start = std::time::Instant::now();
        let viewing = Some(SessionState::Viewing);
        let mut restarter = Restarter::default();
        restarter.sent(start);
        restarter.answering(start - std::time::Duration::from_secs(5));
        restarter.answering(start + std::time::Duration::from_secs(54));
        assert!(!restarter.waited_out(viewing, false, start + ASK_WAIT));
        assert!(!restarter.waited_out(viewing, false, start + std::time::Duration::from_secs(113)));
        assert!(restarter.waited_out(viewing, false, start + std::time::Duration::from_secs(114)));
    }

    /// F33: once the phone's person tapped Allow, the window stops saying
    /// "tap Allow" and a timeout is not "did not answer". The phone's first
    /// `view-granted`, sent at once with the ask, is not an answer.
    #[test]
    fn after_allow_the_window_says_the_phone_answered() {
        let start = std::time::Instant::now();
        let mut restarter = Restarter::default();
        restarter.sent(start);
        restarter.answering(start + std::time::Duration::from_millis(80));
        assert!(!restarter.answered, "the phone's own acknowledgement");
        restarter.answering(start + std::time::Duration::from_secs(9));
        assert!(restarter.answered, "Allow tapped");
        restarter.ask_again();
        assert!(!restarter.answered);

        let seen = Seen {
            phone: "realme",
            answered: true,
            ..Seen::default()
        };
        let waiting = status_notice(Seen {
            state: Some(SessionState::RequestingView),
            ..seen
        });
        assert_eq!(
            waiting.unwrap().text,
            "Waiting for realme: confirm sharing there"
        );
        let ended = status_notice(Seen {
            state: Some(SessionState::Stopped),
            gave_up: true,
            timed_out: true,
            ..seen
        });
        assert_eq!(ended.unwrap().text, "realme did not start sharing");
    }

    /// A refused control request is asked again with a growing wait, never every 2 s.
    /// F29: a view granted but not yet on screen is not asked for control
    /// (the phone refused each such ask, 6 in 15 s, with "not being shared").
    #[test]
    fn control_is_asked_only_once_the_phone_screen_is_ready() {
        let viewing = Some(SessionState::Viewing);
        assert!(
            !may_ask_control(viewing, true, false),
            "old picture, no screen-ready"
        );
        assert!(!may_ask_control(viewing, false, true));
        assert!(may_ask_control(viewing, true, true));
        assert!(!may_ask_control(
            Some(SessionState::Controlling),
            true,
            true
        ));
        let mut session = crate::device_links::webrtc::remote_session::RemoteSession::new();
        session.set_phone_screen(1080, 2400);
        session.stop();
        assert_eq!(
            session.phone_screen(),
            None,
            "the next share says its screen again"
        );
    }

    #[test]
    fn control_is_asked_again_with_a_growing_wait() {
        let waits: Vec<u64> = (0..8).map(|n| control_retry_after(n).as_secs()).collect();
        assert_eq!(waits, [2, 4, 8, 16, 30, 30, 30, 30]);
    }

    /// Letters, Backspace, Enter, arrows and non-ASCII reach the phone; a lone
    /// modifier does not; Ctrl+V and Shift+Insert paste the computer's clipboard.
    #[test]
    fn keys_reach_the_phone_as_its_typing_expects() {
        let none = gdk::ModifierType::empty();
        let key = |keyval, state| key_payload(keyval, state).map(Value::Object);
        assert_eq!(key(Key::a, none).unwrap()["key"], "a");
        assert_eq!(key(Key::eacute, none).unwrap()["key"], "é");
        assert_eq!(key(Key::BackSpace, none).unwrap()["specialKey"], 1);
        assert_eq!(key(Key::Return, none).unwrap()["specialKey"], 12);
        assert_eq!(key(Key::Left, none).unwrap()["specialKey"], 4);
        assert_eq!(key(Key::Down, none).unwrap()["specialKey"], 7);
        let ctrl_a = key(Key::a, gdk::ModifierType::CONTROL_MASK).unwrap();
        assert_eq!(
            (ctrl_a["key"].clone(), ctrl_a["ctrl"].clone()),
            ("a".into(), true.into())
        );
        assert_eq!(key(Key::Shift_L, gdk::ModifierType::SHIFT_MASK), None);
        assert!(is_paste(Key::v, gdk::ModifierType::CONTROL_MASK));
        assert!(is_paste(Key::Insert, gdk::ModifierType::SHIFT_MASK));
        assert!(!is_paste(Key::v, none));
        assert_eq!(
            paste_payload("héllo\nworld").unwrap()["key"],
            "héllo\nworld"
        );
        assert_eq!(paste_payload(""), None);
        assert_eq!(
            paste_payload(&"x".repeat(40_000)).unwrap()["key"]
                .as_str()
                .unwrap()
                .len(),
            16 * 1024
        );
    }

    #[test]
    fn the_header_shows_time_and_battery_like_the_phones_status_bar() {
        use crate::device_links::device::BatteryStatus;
        let battery = |charge, charging| BatteryStatus {
            current_charge: charge,
            is_charging: charging,
            battery_quantity: None,
            threshold_event: None,
            charge_time_remaining: None,
        };
        assert_eq!(
            phone_status_line(Some(&battery(22, true)), "14:39"),
            "14:39 · 22% ⚡"
        );
        assert_eq!(
            phone_status_line(Some(&battery(80, false)), "14:39"),
            "14:39 · 80%"
        );
        assert_eq!(
            phone_status_line(Some(&battery(-1, false)), "14:39"),
            "14:39"
        );
        assert_eq!(phone_status_line(None, "14:39"), "14:39");
    }

    #[test]
    fn a_press_is_a_tap_a_long_press_or_the_end_of_a_swipe() {
        use std::time::Duration;
        assert_eq!(
            classify_press(false, Duration::from_millis(120)),
            Press::Tap
        );
        assert_eq!(
            classify_press(false, Duration::from_millis(700)),
            Press::Hold
        );
        assert_eq!(
            classify_press(true, Duration::from_millis(120)),
            Press::SwipeEnded
        );
    }

    /// A long press reaches the phone as one press held for its long-press
    /// time, at the point, never as a hold released at once (a tap there).
    #[test]
    fn a_long_press_is_held_on_the_phone() {
        let press = long_press((10, 20));
        assert_eq!(press.get("rightclick"), Some(&Value::Bool(true)));
        assert_eq!(
            (press.get("x"), press.get("y")),
            (Some(&Value::from(10)), Some(&Value::from(20)))
        );
        assert!(!press.contains_key("singlehold") && !press.contains_key("singlerelease"));
    }

    #[test]
    fn taps_and_swipes_use_the_android_receivers_absolute_fields() {
        let tap = at(action("singleclick"), (10, 20));
        assert_eq!(tap.get("singleclick"), Some(&Value::Bool(true)));
        assert_eq!(
            (tap.get("x"), tap.get("y")),
            (Some(&Value::from(10)), Some(&Value::from(20)))
        );
        // A move during a swipe is just a position.
        let step = at(Map::new(), (5, 6));
        assert_eq!(step.len(), 2);
    }

    /// A refusal or a stop by the phone is asked again by nobody but the
    /// person; a dropped link that comes back is asked again once.
    #[test]
    fn the_phone_screen_never_asks_again_after_a_refusal() {
        use std::time::{Duration, Instant};
        let start = Instant::now();
        let mut restarter = Restarter::default();
        restarter.sent(start);
        // The phone declined: Stopped with the link up. Nothing more, ever.
        let mut asked = 0;
        for second in 4..600 {
            let now = start + Duration::from_secs(second);
            if restarter.step(Some(SessionState::Stopped), true, true, now) {
                asked += 1;
            }
        }
        assert_eq!(asked, 0, "asked again after a refusal");
        assert!(restarter.gave_up());
        // The person asks again.
        restarter.ask_again();
        assert!(!restarter.gave_up());
        restarter.sent(start + Duration::from_secs(700));
        // Still settling: nothing is judged for 3 s.
        assert!(!restarter.step(
            Some(SessionState::Stopped),
            true,
            true,
            start + Duration::from_secs(701)
        ));
        assert!(!restarter.gave_up());
    }

    #[test]
    fn a_dropped_link_that_comes_back_is_asked_once() {
        use std::time::{Duration, Instant};
        let start = Instant::now();
        let mut restarter = Restarter::default();
        restarter.sent(start);
        // The link drops: the session reads Stopped, with no word on why.
        assert!(!restarter.step(
            Some(SessionState::Stopped),
            false,
            false,
            start + Duration::from_secs(5)
        ));
        assert!(!restarter.gave_up());
        // It is back: one ask.
        assert!(restarter.step(
            Some(SessionState::Stopped),
            false,
            true,
            start + Duration::from_secs(10)
        ));
        // Not again until it settles; then (declined) it gives up.
        assert!(!restarter.step(
            Some(SessionState::Stopped),
            false,
            true,
            start + Duration::from_secs(11)
        ));
        assert!(!restarter.step(
            Some(SessionState::Stopped),
            true,
            true,
            start + Duration::from_secs(14)
        ));
        assert!(restarter.gave_up());
        // A session that never started asks while the link is up.
        let mut fresh = Restarter::default();
        assert!(fresh.step(None, false, true, start));
        assert!(!fresh.step(None, false, true, start + Duration::from_secs(1)));
        assert!(fresh.step(None, false, true, start + Duration::from_secs(4)));
        assert!(!Restarter::default().step(None, false, false, start));
    }

    /// The phone viewing this desk is not its screen being asked for: the
    /// window neither waits for an Allow nobody was shown nor asks (the desk
    /// would refuse), and says why; once that share ends it is its own again.
    #[test]
    fn a_share_of_this_desk_is_not_read_as_the_phones_screen() {
        use crate::device_links::webrtc::remote_session::{RemoteSession, ScreenDirection};
        let mut session = RemoteSession::new();
        session.begin_view(ScreenDirection::DesktopToPhone);
        assert_eq!(window_view(Some(&session)), (None, true));
        let notice = status_notice(Seen {
            state: None,
            phone: "Pixel 9",
            desk_shared: true,
            ..Seen::default()
        })
        .unwrap();
        assert_eq!(
            notice.text,
            "Pixel 9 is viewing this computer \u{b7} its screen shows here once that ends"
        );
        let restarter = Restarter::default();
        assert!(!restarter.waiting(window_view(Some(&session)).0, false));
        session.stop();
        assert_eq!(
            window_view(Some(&session)),
            (Some(SessionState::Stopped), false)
        );
        let mut viewing = RemoteSession::new();
        viewing.begin_view(ScreenDirection::PhoneToDesktop);
        assert_eq!(
            window_view(Some(&viewing)),
            (Some(SessionState::RequestingView), false)
        );
        assert_eq!(window_view(None), (None, false));
    }

    /// A peer rebuilt mid-share (the phone restarted its offer, a dead data
    /// channel rebuilt) resets the session and is ready again before the
    /// window's once-a-second look at the link ever reads it down. That is
    /// not the phone stopping: the window asks again, it does not give up.
    #[test]
    fn a_share_the_link_took_is_asked_again_even_when_the_link_never_read_down() {
        use crate::device_links::webrtc::remote_session::{RemoteSession, ScreenDirection};
        use std::time::{Duration, Instant};
        let mut session = RemoteSession::new();
        session.begin_view(ScreenDirection::PhoneToDesktop);
        // What `reset_device_webrtc_state` does to it.
        session.stop();
        let said_why = session.viewer_state().is_some();
        assert!(!said_why, "a reset says nothing about the phone");
        let start = Instant::now();
        let mut restarter = Restarter::default();
        restarter.sent(start);
        assert!(restarter.step(
            Some(session.state()),
            said_why,
            true,
            start + Duration::from_secs(4)
        ));
        assert!(!restarter.gave_up());
        // The phone stopping says so: that is final.
        let mut stopped = RemoteSession::new();
        stopped.begin_view(ScreenDirection::PhoneToDesktop);
        stopped.stop_viewing();
        assert!(stopped.viewer_state().is_some());
    }

    /// A drag cut off (a cancelled gesture, a closing window) lets go on the
    /// phone, once; with nothing held nothing is sent.
    #[test]
    fn a_cancelled_drag_lets_go_of_the_phone_once() {
        let sent = RefCell::new(Vec::new());
        let held = Cell::new(true);
        release_held_drag(&held, &|payload| sent.borrow_mut().push(payload));
        release_held_drag(&held, &|payload| sent.borrow_mut().push(payload));
        let sent = sent.into_inner();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].get("singlerelease"), Some(&Value::Bool(true)));
        assert!(!held.get());
        let idle = RefCell::new(Vec::new());
        release_held_drag(&Cell::new(false), &|payload| {
            idle.borrow_mut().push(payload)
        });
        assert!(idle.into_inner().is_empty());
    }
}
