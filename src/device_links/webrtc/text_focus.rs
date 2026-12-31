//! Desktop text focus, so the phone controlling this desktop can raise its
//! keyboard when a text input takes focus — the way a phone's own text fields
//! do — and drop it when one loses focus.
//!
//! Two sources. The input method ([`ime_focus`]: IBus, Fcitx 5) is told about
//! every text field in every toolkit — Chromium and Electron web fields,
//! Flatpak apps (through the IBus portal), X11 and Wayland — however the app
//! was packaged, so it decides whenever it is running. AT-SPI covers desktops
//! without one (and terminals, whose input method may be off); while the input
//! method is live AT-SPI may only raise the keyboard, never drop it, and an
//! answer from one source that merely repeats the other within
//! [`CROSS_SOURCE_ECHO`] is not sent twice.
//!
//! The keyboard comes up only for a tap in a text field ([`Keyboard`]): one that
//! focuses it, or one inside the field that has focus already. A field an app
//! focuses by itself, and a click beside a field that keeps its focus (a
//! toolbar, a picture, the dock), leave the phone alone.
//!
//! GNOME keeps accessibility events off until a client asks
//! (`org.a11y.Status.IsEnabled`, stored as the `toolkit-accessibility`
//! setting). DeskLink turns it on while it watches and while a phone holds a
//! remembered control grant ([`hold_accessibility`]), and puts the previous
//! setting back when neither does (or DeskLink quits). GTK apps and terminals
//! report at once; Chromium and Electron apps read the setting once at launch
//! and never join later (Chromium's `ShouldEnableAccessibility` is latched),
//! so one already open when it turned on is told about in a one-time hint.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;

use gtk::gio::prelude::*;
use gtk::{gio, glib};

use super::ime_focus;

const A11Y_BUS: &str = "org.a11y.Bus";
const A11Y_BUS_PATH: &str = "/org/a11y/bus";
const REGISTRY: &str = "org.a11y.atspi.Registry";
const REGISTRY_PATH: &str = "/org/a11y/atspi/registry";
const FOCUS_EVENT: &str = "object:state-changed:focused";
/// `ATSPI_STATE_EDITABLE`, in the first word of `GetState`'s bit set.
const STATE_EDITABLE: u32 = 7;

/// `AtspiRole` numbers of elements that take typing: password text, spin
/// button, terminal, text, editbar, entry, document text. Numbers, not
/// `GetRoleName`: GTK 4 names its text fields "text box", which no list of
/// AT-SPI names matched, so the phone keyboard never came up for them.
const TYPING_ROLES: [u32; 7] = [40, 52, 60, 61, 77, 79, 94];

/// `ATSPI_ROLE_TERMINAL`.
const TERMINAL: u32 = 60;

/// Does an element with this role and state take typing? A terminal does,
/// though it reports itself as not "editable".
pub(crate) fn takes_typing(role: u32, state_low_word: u32) -> bool {
    state_low_word & (1 << STATE_EDITABLE) != 0 || TYPING_ROLES.contains(&role)
}

/// Watches until dropped.
pub(crate) struct TextFocusWatcher {
    stop: Arc<AtomicBool>,
    clicked: Arc<Mutex<Option<Click>>>,
    thread: Option<thread::JoinHandle<()>>,
}

impl TextFocusWatcher {
    /// Calls `on_change(editable)` whenever focus moves onto or off a text
    /// input. Failures (no accessibility bus) are logged, never fatal.
    pub(crate) fn start(on_change: impl Fn(bool) + Send + 'static) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let clicked = Arc::new(Mutex::new(None));
        let (flag, click) = (Arc::clone(&stop), Arc::clone(&clicked));
        let thread = thread::Builder::new()
            .name("desklink-text-focus".into())
            .spawn(move || {
                if let Err(error) = watch(&flag, &click, &on_change) {
                    eprintln!("[DeskLink] Desktop text-focus watching is unavailable: {error}");
                }
            })
            .ok();
        Self {
            stop,
            clicked,
            thread,
        }
    }

    /// The phone clicked on the desktop, at `spot`. A click into the text
    /// field that already has focus moves no focus, so AT-SPI sends nothing:
    /// the field is told again (see [`repeat_after_click`]), and the keyboard
    /// the person put away comes back the way a phone's own field brings it.
    pub(crate) fn clicked(&self, spot: (f64, f64)) {
        if let Ok(mut clicked) = self.clicked.lock() {
            *clicked = Some(Click {
                at: std::time::Instant::now(),
                spot,
            });
        }
    }
}

impl Drop for TextFocusWatcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// A click the phone made: when, and where on the shared screen.
#[derive(Clone, Copy)]
pub(crate) struct Click {
    at: std::time::Instant,
    spot: (f64, f64),
}

/// The text field with focus, as far as it is known.
struct Field {
    seen: std::time::Instant,
    /// A place that is inside it: where it was tapped.
    spot: Option<(f64, f64)>,
    /// Its width and height. Where it is, no Wayland app can say.
    size: Option<(f64, f64)>,
    terminal: bool,
}

/// How soon after a click a focus change is the click's doing.
const AFTER_CLICK: Duration = Duration::from_millis(800);
/// A keyboard that went down while the person typed (Enter opened the next page of a form) comes back for a field
/// focused within this.
const BACK_WITHIN: Duration = Duration::from_secs(10);

/// Whether the phone's keyboard should be up: only ever raised by a tap in a text field.
#[derive(Default)]
struct Keyboard {
    up: bool,
    lost: Option<std::time::Instant>,
    click: Option<Click>,
    field: Option<Field>,
}

impl Keyboard {
    fn tapped(&self, now: std::time::Instant) -> Option<Click> {
        self.click
            .filter(|click| now.saturating_duration_since(click.at) <= AFTER_CLICK)
    }

    /// A text field took focus. Both sources see one field: what is known of it is kept.
    fn field(&mut self, about: Option<((f64, f64), bool)>, now: std::time::Instant) {
        if about.is_none()
            && self
                .field
                .as_ref()
                .is_some_and(|field| now.saturating_duration_since(field.seen) < CROSS_SOURCE_ECHO)
        {
            return;
        }
        self.field = Some(Field {
            seen: now,
            spot: self.tapped(now).map(|click| click.spot),
            size: about
                .map(|(size, _)| size)
                .filter(|(w, h)| *w > 0.0 && *h > 0.0),
            terminal: about.is_some_and(|(_, terminal)| terminal),
        });
    }

    /// Focus moved onto (`typing`) or off a text field: what the phone is told, if anything.
    fn focus(&mut self, typing: bool, now: std::time::Instant) -> Option<bool> {
        let tapped = self.tapped(now).is_some();
        if !typing {
            self.lost = (self.up && !tapped).then_some(now);
            self.up = false;
            return Some(false);
        }
        let back = self
            .lost
            .take()
            .is_some_and(|at| now.saturating_duration_since(at) <= BACK_WITHIN);
        if !tapped && !back {
            return None;
        }
        self.up = true;
        Some(true)
    }

    /// A click that moved no focus, with a text field focused: was it made in that field?
    fn in_field(&mut self, click: Click, caret_moved: bool) -> bool {
        let Some(field) = &mut self.field else {
            return caret_moved;
        };
        let near = field.spot.is_none_or(|spot| {
            let (w, h) = field.size.unwrap_or((240.0, 24.0));
            // A terminal is one big field. Beside a big text there may be buttons: its caret tells the rest.
            let (w, h) = if field.terminal {
                (w, h)
            } else {
                (w * 0.75, (h * 0.75).min(60.0))
            };
            (click.spot.0 - spot.0).abs() <= w && (click.spot.1 - spot.1).abs() <= h
        });
        // A terminal's caret moves by itself, with every line printed.
        let inside = near || (caret_moved && !field.terminal);
        if inside {
            field.spot = Some(click.spot);
            self.up = true;
        }
        inside
    }
}

/// Who needs accessibility on now (a watch, a phone's remembered control
/// grant), and the setting as it was before DeskLink turned it on.
#[derive(Default)]
struct Accessibility {
    holders: std::collections::HashSet<String>,
    before: Option<bool>,
}

fn accessibility() -> &'static std::sync::Mutex<Accessibility> {
    static STATE: std::sync::OnceLock<std::sync::Mutex<Accessibility>> = std::sync::OnceLock::new();
    STATE.get_or_init(Default::default)
}

/// What to do with `IsEnabled`, given whether anybody holds it and what it
/// was before DeskLink turned it on (`None`: DeskLink has not).
#[derive(Debug, PartialEq)]
pub(crate) enum AccessibilityStep {
    /// Remember the current setting and turn it on.
    TurnOn,
    /// Nobody needs it any more: put this back.
    PutBack(bool),
    Nothing,
}

pub(crate) fn accessibility_step(wanted: bool, before: Option<bool>) -> AccessibilityStep {
    match (wanted, before) {
        (true, None) => AccessibilityStep::TurnOn,
        (false, Some(before)) => AccessibilityStep::PutBack(before),
        _ => AccessibilityStep::Nothing,
    }
}

/// Keeps accessibility on while `holder` wants it; the setting as found is
/// put back when the last holder lets go. Blocking D-Bus calls: not for the
/// GTK thread.
pub(crate) fn hold_accessibility(holder: &str, wanted: bool) {
    let Ok(mut state) = accessibility().lock() else {
        return;
    };
    if wanted {
        state.holders.insert(holder.to_string());
    } else {
        state.holders.remove(holder);
    }
    let Ok(session) = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>) else {
        return;
    };
    match accessibility_step(!state.holders.is_empty(), state.before) {
        AccessibilityStep::TurnOn => match accessibility_enabled(&session) {
            Ok(enabled) => {
                state.before = Some(enabled);
                if !enabled {
                    match set_accessibility(&session, true) {
                        Ok(()) => {
                            debug_log!("[DeskLink] Accessibility turned on for text focus");
                            set_turned_on_marker(true);
                            if chromium_running() {
                                HINT_PENDING.store(true, Ordering::Release);
                            }
                        }
                        Err(error) => {
                            eprintln!("[DeskLink] Could not turn accessibility on: {error}")
                        }
                    }
                }
            }
            Err(error) => eprintln!("[DeskLink] Could not read the accessibility setting: {error}"),
        },
        AccessibilityStep::PutBack(before) => {
            state.before = None;
            if !before {
                debug_log!("[DeskLink] Accessibility put back off");
                let _ = set_accessibility(&session, false);
            }
            set_turned_on_marker(false);
        }
        AccessibilityStep::Nothing => {}
    }
}

/// Remembers on disk that DeskLink turned accessibility on (it was off), so a
/// crash or SIGKILL does not leave it on for good.
fn turned_on_marker() -> std::path::PathBuf {
    gtk::glib::user_data_dir()
        .join("desklink")
        .join("accessibility-turned-on")
}

fn set_turned_on_marker(on: bool) {
    let path = turned_on_marker();
    if on {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(&path, b"");
    } else {
        let _ = std::fs::remove_file(&path);
    }
}

/// At start: accessibility that a previous run turned on and never put back
/// (it died first) goes back off, unless something holds it already.
/// Blocking D-Bus: not for the GTK thread.
pub(crate) fn recover_accessibility() {
    if !turned_on_marker().exists() {
        return;
    }
    let Ok(state) = accessibility().lock() else {
        return;
    };
    if state.holders.is_empty() {
        if let Ok(session) = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>) {
            debug_log!("[DeskLink] Accessibility put back off after an unclean exit");
            let _ = set_accessibility(&session, false);
        }
    }
    set_turned_on_marker(false);
}

/// Lets go of every hold (DeskLink is quitting): the setting goes back.
pub(crate) fn release_accessibility() {
    let holders: Vec<String> = accessibility()
        .lock()
        .map(|state| state.holders.iter().cloned().collect())
        .unwrap_or_default();
    for holder in holders {
        hold_accessibility(&holder, false);
    }
}

static HINT_PENDING: AtomicBool = AtomicBool::new(false);
static HINT_SHOWN: AtomicBool = AtomicBool::new(false);

/// True once per run, after accessibility was turned on while a Chromium or
/// Electron app was open: that app cannot report its text fields until it is
/// restarted, and the person at the desk is told so.
pub(crate) fn take_restart_hint() -> bool {
    HINT_PENDING.swap(false, Ordering::AcqRel) && !HINT_SHOWN.swap(true, Ordering::AcqRel)
}

/// Process names of browsers and apps built on Chromium (Electron).
pub(crate) fn is_chromium_family(comm: &str) -> bool {
    const NAMES: [&str; 9] = [
        "chrome", "chromium", "brave", "msedge", "vivaldi", "opera", "electron", "code", "slack",
    ];
    let comm = comm.trim();
    NAMES
        .iter()
        .any(|name| comm == *name || comm.starts_with(&format!("{name}-")))
}

fn chromium_running() -> bool {
    std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| std::fs::read_to_string(entry.path().join("comm")).ok())
        .any(|comm| is_chromium_family(&comm))
}

/// Lets go of a watch's hold however the watch ends.
struct HoldAccessibility(String);

impl Drop for HoldAccessibility {
    fn drop(&mut self) {
        hold_accessibility(&self.0, false);
    }
}

fn accessibility_enabled(session: &gio::DBusConnection) -> Result<bool, String> {
    let reply = session
        .call_sync(
            Some(A11Y_BUS),
            A11Y_BUS_PATH,
            "org.freedesktop.DBus.Properties",
            "Get",
            Some(&("org.a11y.Status", "IsEnabled").to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            2_000,
            None::<&gio::Cancellable>,
        )
        .map_err(|error| error.to_string())?;
    Ok(reply
        .child_value(0)
        .as_variant()
        .and_then(|value| value.get::<bool>())
        .unwrap_or(false))
}

fn set_accessibility(session: &gio::DBusConnection, enabled: bool) -> Result<(), String> {
    session
        .call_sync(
            Some(A11Y_BUS),
            A11Y_BUS_PATH,
            "org.freedesktop.DBus.Properties",
            "Set",
            Some(&("org.a11y.Status", "IsEnabled", enabled.to_variant()).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            2_000,
            None::<&gio::Cancellable>,
        )
        .map(|_| ())
        .map_err(|error| error.to_string())
}

fn watch(
    stop: &AtomicBool,
    clicked: &Mutex<Option<Click>>,
    on_change: &dyn Fn(bool),
) -> Result<(), String> {
    let context = glib::MainContext::new();
    context
        .with_thread_default(|| -> Result<(), String> {
            // The input method sees every text field (browsers included);
            // AT-SPI covers desktops without one, and focus already in place.
            let mut ime = ime_focus::connect();
            let mut ime_state = ime_focus::ImeFocus::default();
            let mut ime_retry = std::time::Instant::now() + IME_RETRY;
            let atspi = AtSpi::connect();
            if let Err(error) = &atspi {
                if ime.is_empty() {
                    return Err(error.clone());
                }
                debug_log!(
                    "[DeskLink] Text focus: AT-SPI unavailable ({error}), input method only"
                );
            }
            let atspi = atspi.ok();

            let mut reported: Option<Reported> = None;
            let mut keyboard = Keyboard::default();
            // An element whose query timed out, asked again shortly.
            let mut retry: Option<(String, String, u32, std::time::Instant)> = None;
            let look = |a11y: &gio::DBusConnection,
                        sender: &str,
                        path: &str,
                        tries: u32,
                        ime_live: bool,
                        reported: &mut Option<Reported>,
                        keyboard: &mut Keyboard| {
                let element = format!("{sender}{path}");
                match element_takes_typing(a11y, sender, path) {
                    Some((editable, terminal)) => {
                        let now = std::time::Instant::now();
                        if editable {
                            keyboard.field(Some((size_of(a11y, sender, path), terminal)), now);
                        }
                        // With an input method live it alone says "no
                        // typing": Chrome's frame takes AT-SPI focus as a
                        // non-text element while its page field has focus.
                        if (editable || !ime_live)
                            && !cross_source_echo(reported.as_ref(), false, editable, now)
                            && should_report(reported.as_ref(), &element, editable, now)
                        {
                            if let Some(up) = keyboard.focus(editable, now) {
                                on_change(up);
                            }
                            *reported = Some(Reported {
                                element,
                                sender: sender.to_string(),
                                path: path.to_string(),
                                editable,
                                at: now,
                            });
                        }
                        None
                    }
                    None if tries < FOCUS_RETRIES => Some((
                        sender.to_string(),
                        path.to_string(),
                        tries + 1,
                        std::time::Instant::now() + FOCUS_RETRY_AFTER,
                    )),
                    None => None,
                }
            };
            // Focus that was already somewhere when control began sends no
            // event. Known now, a tap into it raises the keyboard; by itself it does not.
            if let Some(atspi) = &atspi {
                if let Some((sender, path)) = current_focus(&atspi.bus) {
                    retry = look(
                        &atspi.bus,
                        &sender,
                        &path,
                        0,
                        !ime.is_empty(),
                        &mut reported,
                        &mut keyboard,
                    );
                }
            }
            // A click the phone made, waiting for the focus events it caused.
            let mut click: Option<Click> = None;
            while !stop.load(Ordering::Acquire) {
                while context.pending() {
                    context.iteration(false);
                }
                let now = std::time::Instant::now();
                // Before the focus it caused is looked at.
                if let Some(new) = clicked.lock().ok().and_then(|mut new| new.take()) {
                    keyboard.click = Some(new);
                    click = Some(new);
                }
                // Input method: follow it, and reconnect when it restarts.
                if ime.iter().any(ime_focus::ImeSource::closed) {
                    ime.retain(|source| !source.closed());
                    ime_state = ime_focus::ImeFocus::default();
                }
                if ime.is_empty() && now >= ime_retry {
                    ime = ime_focus::connect();
                    ime_retry = now + IME_RETRY;
                }
                for source in &ime {
                    for event in source.events.try_iter() {
                        debug_log!("[DeskLink] Text focus: {} {event:?}", source.name);
                        ime_state.apply(event, now);
                    }
                }
                if let Some((editable, generation)) = ime_state.settled(now) {
                    let element = format!("input-method#{generation}");
                    if editable {
                        keyboard.field(None, now);
                    }
                    if !cross_source_echo(reported.as_ref(), true, editable, now)
                        && should_report(reported.as_ref(), &element, editable, now)
                    {
                        if let Some(up) = keyboard.focus(editable, now) {
                            on_change(up);
                        }
                        reported = Some(Reported {
                            element,
                            sender: String::new(),
                            path: String::new(),
                            editable,
                            at: now,
                        });
                    }
                }
                let atspi_event = atspi
                    .as_ref()
                    .and_then(|atspi| atspi.events.try_iter().last());
                // Only the latest focus matters; a newer one replaces a retry.
                if let (Some(atspi), Some((sender, path))) = (&atspi, atspi_event) {
                    retry = look(
                        &atspi.bus,
                        &sender,
                        &path,
                        0,
                        !ime.is_empty(),
                        &mut reported,
                        &mut keyboard,
                    );
                } else if let Some(made) =
                    click.filter(|click| click.at.elapsed() >= CLICK_SETTLE && retry.is_none())
                {
                    click = None;
                    if let Some(last) = reported.as_mut().filter(|last| {
                        repeat_after_click(Some(last), made.at)
                            && if last.sender.is_empty() {
                                ime_state.editable()
                            } else {
                                atspi.as_ref().is_some_and(|atspi| {
                                    state_word(&atspi.bus, &last.sender, &last.path)
                                        & (1 << STATE_FOCUSED)
                                        != 0
                                })
                            }
                            && keyboard.in_field(made, ime_state.caret_moved_since(made.at))
                    }) {
                        debug_log!("[DeskLink] Text focus: clicked into {}", last.element);
                        on_change(true);
                        last.at = std::time::Instant::now();
                    }
                } else if let (Some(atspi), Some((sender, path, tries, at))) =
                    (&atspi, retry.take())
                {
                    if std::time::Instant::now() >= at {
                        retry = look(
                            &atspi.bus,
                            &sender,
                            &path,
                            tries,
                            !ime.is_empty(),
                            &mut reported,
                            &mut keyboard,
                            &mut keyboard,
                        );
                    } else {
                        retry = Some((sender, path, tries, at));
                    }
                }
                thread::sleep(Duration::from_millis(5));
            }
            Ok(())
        })
        .map_err(|error| error.to_string())?
}

/// How often a missing input method is looked for again (it may start after
/// DeskLink, or restart).
const IME_RETRY: Duration = Duration::from_secs(3);
/// Both sources see a GTK field: the second "typing" within this is the same
/// focus, told once.
const CROSS_SOURCE_ECHO: Duration = Duration::from_millis(400);

/// Is this report the other source's echo of the one just sent?
pub(crate) fn cross_source_echo(
    last: Option<&Reported>,
    from_ime: bool,
    editable: bool,
    now: std::time::Instant,
) -> bool {
    last.is_some_and(|last| {
        editable
            && last.editable
            && last.sender.is_empty() != from_ime
            && now.saturating_duration_since(last.at) < CROSS_SOURCE_ECHO
    })
}

/// The accessibility bus, subscribed to focus changes, holding accessibility
/// on while it lives.
struct AtSpi {
    bus: gio::DBusConnection,
    events: mpsc::Receiver<(String, String)>,
    subscription: Option<gio::SignalSubscriptionId>,
    _hold: HoldAccessibility,
}

impl AtSpi {
    fn connect() -> Result<Self, String> {
        let session = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>)
            .map_err(|error| error.to_string())?;
        static WATCHES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let holder = format!("watch-{}", WATCHES.fetch_add(1, Ordering::Relaxed));
        hold_accessibility(&holder, true);
        let hold = HoldAccessibility(holder);
        let address = session
            .call_sync(
                Some(A11Y_BUS),
                A11Y_BUS_PATH,
                A11Y_BUS,
                "GetAddress",
                None,
                None,
                gio::DBusCallFlags::NONE,
                2_000,
                None::<&gio::Cancellable>,
            )
            .map_err(|error| error.to_string())?
            .child_value(0)
            .get::<String>()
            .ok_or("the accessibility bus has no address")?;
        let bus = gio::DBusConnection::for_address_sync(
            &address,
            gio::DBusConnectionFlags::AUTHENTICATION_CLIENT
                | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
            None,
            None::<&gio::Cancellable>,
        )
        .map_err(|error| error.to_string())?;
        registry(&bus, "RegisterEvent").map_err(|error| error.to_string())?;
        let (focused, events) = mpsc::channel::<(String, String)>();
        let subscription = bus.signal_subscribe(
            None,
            Some("org.a11y.atspi.Event.Object"),
            Some("StateChanged"),
            None,
            Some("focused"),
            gio::DBusSignalFlags::NONE,
            move |_, sender, path, _, _, parameters| {
                if gained_focus(parameters) {
                    let _ = focused.send((sender.to_string(), path.to_string()));
                }
            },
        );
        Ok(Self {
            bus,
            events,
            subscription: Some(subscription),
            _hold: hold,
        })
    }
}

impl Drop for AtSpi {
    fn drop(&mut self) {
        if let Some(subscription) = self.subscription.take() {
            self.bus.signal_unsubscribe(subscription);
        }
        let _ = registry(&self.bus, "DeregisterEvent");
    }
}

fn registry(bus: &gio::DBusConnection, method: &str) -> Result<glib::Variant, glib::Error> {
    bus.call_sync(
        Some(REGISTRY),
        REGISTRY_PATH,
        REGISTRY,
        method,
        Some(&(FOCUS_EVENT, Vec::<String>::new(), "").to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        2_000,
        None::<&gio::Cancellable>,
    )
}

/// `ATSPI_STATE_ACTIVE` and `ATSPI_STATE_FOCUSED`, in `GetState`'s first word.
const STATE_ACTIVE: u32 = 1;
const STATE_FOCUSED: u32 = 12;
/// Upper bound on elements visited looking for the current focus, so a huge
/// tree (a long document, a big list) cannot stall the watcher.
const FOCUS_SEARCH_LIMIT: usize = 3_000;

/// The focused element of the active window, found by walking the
/// accessibility tree: AT-SPI has no call that returns it directly.
fn current_focus(a11y: &gio::DBusConnection) -> Option<(String, String)> {
    let root = (
        REGISTRY.to_string(),
        "/org/a11y/atspi/accessible/root".to_string(),
    );
    let windows: Vec<_> = children(a11y, &root.0, &root.1)
        .into_iter()
        .flat_map(|(app, path)| children(a11y, &app, &path))
        .filter(|(sender, path)| state_word(a11y, sender, path) & (1 << STATE_ACTIVE) != 0)
        .collect();
    let mut pending = windows;
    let mut visited = 0;
    while let Some((sender, path)) = pending.pop() {
        visited += 1;
        if visited > FOCUS_SEARCH_LIMIT {
            return None;
        }
        if state_word(a11y, &sender, &path) & (1 << STATE_FOCUSED) != 0 {
            return Some((sender, path));
        }
        pending.extend(children(a11y, &sender, &path));
    }
    None
}

fn children(a11y: &gio::DBusConnection, sender: &str, path: &str) -> Vec<(String, String)> {
    a11y.call_sync(
        Some(sender),
        path,
        "org.a11y.atspi.Accessible",
        "GetChildren",
        None,
        None,
        gio::DBusCallFlags::NONE,
        300,
        None::<&gio::Cancellable>,
    )
    .ok()
    .and_then(|reply| {
        reply
            .child_value(0)
            .get::<Vec<(String, glib::variant::ObjectPath)>>()
    })
    .map(|list| {
        list.into_iter()
            .map(|(sender, path)| (sender, path.as_str().to_string()))
            .collect()
    })
    .unwrap_or_default()
}

fn state_word(a11y: &gio::DBusConnection, sender: &str, path: &str) -> u32 {
    state_of(a11y, sender, path, 300).unwrap_or(0)
}

/// The last report sent to the phone: which element, what, when.
pub(crate) struct Reported {
    element: String,
    sender: String,
    path: String,
    editable: bool,
    at: std::time::Instant,
}

/// How long after a click its focus events are waited for, before the field
/// that kept focus is told again.
const CLICK_SETTLE: Duration = Duration::from_millis(300);

/// After a click at `clicked`, is the last report told again? Only a text
/// field reported before the click (one the click focused has just been
/// told); the caller also checks that it still has focus.
pub(crate) fn repeat_after_click(last: Option<&Reported>, clicked: std::time::Instant) -> bool {
    last.is_some_and(|last| last.editable && last.at <= clicked)
}

/// A burst of focus events for one element (a terminal sends three or four)
/// is told once; after this, the same field focused again is told again.
const SAME_FOCUS_WINDOW: Duration = Duration::from_secs(1);
/// Times an element whose query timed out is asked again, and how soon. An
/// application busy drawing (a terminal printing fast) let `GetRole` time
/// out, which used to read as "takes no typing".
const FOCUS_RETRIES: u32 = 2;
const FOCUS_RETRY_AFTER: Duration = Duration::from_millis(250);

/// Whether a focus on `element` (taking typing or not) is told to the phone.
/// Every text field that takes focus is told, even when the last report was
/// also "typing": the phone may have put its keyboard away itself (Back),
/// and it must come back for the next field. Only a burst of events for the
/// same element is told once, and "no typing" only when it changes.
pub(crate) fn should_report(
    last: Option<&Reported>,
    element: &str,
    editable: bool,
    now: std::time::Instant,
) -> bool {
    let Some(last) = last else {
        return true;
    };
    if !editable {
        return last.editable;
    }
    !last.editable
        || last.element != element
        || now.saturating_duration_since(last.at) >= SAME_FOCUS_WINDOW
}

/// How long the focused element itself may take to answer.
const ELEMENT_TIMEOUT_MS: i32 = 1_000;

fn state_of(a11y: &gio::DBusConnection, sender: &str, path: &str, timeout_ms: i32) -> Option<u32> {
    a11y.call_sync(
        Some(sender),
        path,
        "org.a11y.atspi.Accessible",
        "GetState",
        None,
        None,
        gio::DBusCallFlags::NONE,
        timeout_ms,
        None::<&gio::Cancellable>,
    )
    .ok()
    .and_then(|reply| reply.child_value(0).get::<Vec<u32>>())
    .and_then(|words| words.first().copied())
}

/// An element's width and height; zero when it does not say.
fn size_of(a11y: &gio::DBusConnection, sender: &str, path: &str) -> (f64, f64) {
    a11y.call_sync(
        Some(sender),
        path,
        "org.a11y.atspi.Component",
        "GetSize",
        None,
        None,
        gio::DBusCallFlags::NONE,
        300,
        None::<&gio::Cancellable>,
    )
    .ok()
    .and_then(|reply| reply.get::<(i32, i32)>())
    .map_or((0.0, 0.0), |(w, h)| (w.into(), h.into()))
}

/// Whether the element takes typing, and is a terminal; `None` when it did not answer.
fn element_takes_typing(
    a11y: &gio::DBusConnection,
    sender: &str,
    path: &str,
) -> Option<(bool, bool)> {
    let role = role(a11y, sender, path);
    let state = state_of(a11y, sender, path, ELEMENT_TIMEOUT_MS);
    let typing = role
        .zip(state)
        .map(|(role, state)| (takes_typing(role, state), role == TERMINAL));
    debug_log!("[DeskLink] Text focus: {sender}{path} role {role:?}, takes typing {typing:?}");
    typing
}

fn role(a11y: &gio::DBusConnection, sender: &str, path: &str) -> Option<u32> {
    a11y.call_sync(
        Some(sender),
        path,
        "org.a11y.atspi.Accessible",
        "GetRole",
        None,
        None,
        gio::DBusCallFlags::NONE,
        ELEMENT_TIMEOUT_MS,
        None::<&gio::Cancellable>,
    )
    .ok()
    .and_then(|reply| reply.child_value(0).get::<u32>())
}

/// Whether an AT-SPI `StateChanged("focused", 1, …)` says focus arrived. Any
/// process on the accessibility bus can send the signal, in any shape: a
/// short body is "no", never a panic (one here aborts DeskLink).
fn gained_focus(parameters: &glib::Variant) -> bool {
    parameters
        .try_child_value(1)
        .and_then(|value| value.get::<i32>())
        == Some(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Live, on a real session: prints every report the phone would get, for
    /// `DESKLINK_LIVE_FOCUS_SECS` seconds, each as `focus editable=<bool> at=<unix seconds>`.
    /// `DESKLINK_LIVE_FOCUS_SECS=20 cargo test live_text_focus -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_text_focus() {
        let secs: u64 = std::env::var("DESKLINK_LIVE_FOCUS_SECS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(15);
        let watcher = TextFocusWatcher::start(move |editable| {
            let at = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default();
            println!("focus editable={editable} at={:.3}", at.as_secs_f64());
        });
        thread::sleep(Duration::from_secs(secs));
        drop(watcher);
    }

    #[test]
    fn only_a_tap_in_a_text_field_raises_the_keyboard() {
        let t0 = std::time::Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let click = |ms: u64, x: f64, y: f64| Click {
            at: at(ms),
            spot: (x, y),
        };
        let mut keyboard = Keyboard::default();
        // Control begins with a field focused, or a page focuses its search box: nothing.
        keyboard.field(Some(((300.0, 40.0), false)), at(0));
        assert_eq!(keyboard.focus(true, at(0)), None);
        // A tap that focuses a field.
        keyboard.click = Some(click(5_000, 500.0, 100.0));
        keyboard.field(Some(((300.0, 40.0), false)), at(5_050));
        assert_eq!(keyboard.focus(true, at(5_050)), Some(true));
        // The field keeps its focus while other things are clicked: nothing. In the field again: up.
        assert!(!keyboard.in_field(click(9_000, 520.0, 700.0), false));
        assert!(!keyboard.in_field(click(9_500, 1_400.0, 100.0), false));
        assert!(keyboard.in_field(click(10_000, 600.0, 110.0), false));
        // Far away, but the caret went there: a long text.
        assert!(keyboard.in_field(click(11_000, 600.0, 900.0), true));
        // A button takes focus, and the page then focuses a field by itself: down, and it stays down.
        keyboard.click = Some(click(20_000, 900.0, 500.0));
        assert_eq!(keyboard.focus(false, at(20_050)), Some(false));
        assert_eq!(keyboard.focus(true, at(22_000)), None);
        // Enter in a form: focus is gone for a moment while the next page comes. Still typing: back up.
        keyboard.click = Some(click(30_000, 500.0, 100.0));
        assert_eq!(keyboard.focus(true, at(30_050)), Some(true));
        assert_eq!(keyboard.focus(false, at(40_000)), Some(false));
        assert_eq!(keyboard.focus(true, at(41_000)), Some(true));
    }

    #[test]
    fn a_terminal_is_one_big_field_whose_moving_caret_says_nothing() {
        let t0 = std::time::Instant::now();
        let click = |x: f64, y: f64| Click {
            at: t0,
            spot: (x, y),
        };
        let mut keyboard = Keyboard::default();
        keyboard.field(Some(((800.0, 600.0), true)), t0);
        assert!(
            keyboard.in_field(click(400.0, 300.0), false),
            "the first tap"
        );
        assert!(keyboard.in_field(click(700.0, 650.0), false));
        assert!(!keyboard.in_field(click(1_700.0, 650.0), true));
    }

    #[test]
    fn a_malformed_focus_signal_is_ignored() {
        use glib::prelude::ToVariant;
        assert!(!gained_focus(&("focused",).to_variant()));
        assert!(!gained_focus(&"focused".to_variant()));
        assert!(gained_focus(&("focused", 1i32, 0i32).to_variant()));
        assert!(!gained_focus(&("focused", 0i32, 0i32).to_variant()));
    }

    fn reported(element: &str, editable: bool, at: std::time::Instant) -> Reported {
        Reported {
            element: element.to_string(),
            sender: String::new(),
            path: element.to_string(),
            editable,
            at,
        }
    }

    /// The owner's case: GNOME Console already focused, keyboard put away,
    /// a click into the terminal moves no focus and AT-SPI says nothing. The
    /// field is told again after the click, but not a non-text focus, and not
    /// a field the click itself focused (already told).
    #[test]
    fn a_click_into_the_focused_text_field_tells_the_phone_again() {
        let t0 = std::time::Instant::now();
        let later = t0 + Duration::from_secs(5);
        assert!(repeat_after_click(
            Some(&reported("console/term", true, t0)),
            later
        ));
        assert!(!repeat_after_click(
            Some(&reported("files/grid", false, t0)),
            later
        ));
        assert!(!repeat_after_click(
            Some(&reported(
                "chrome/omnibox",
                true,
                later + Duration::from_millis(50)
            )),
            later
        ));
        assert!(!repeat_after_click(None, later));
    }

    #[test]
    fn accessibility_is_turned_on_once_and_put_back_as_it_was() {
        assert_eq!(accessibility_step(true, None), AccessibilityStep::TurnOn);
        assert_eq!(
            accessibility_step(true, Some(false)),
            AccessibilityStep::Nothing
        );
        assert_eq!(
            accessibility_step(false, Some(false)),
            AccessibilityStep::PutBack(false)
        );
        assert_eq!(
            accessibility_step(false, Some(true)),
            AccessibilityStep::PutBack(true)
        );
        assert_eq!(accessibility_step(false, None), AccessibilityStep::Nothing);
    }

    #[test]
    fn chromium_and_electron_processes_are_recognised() {
        for comm in ["chrome\n", "chromium", "brave", "code", "chrome-sandbox"] {
            assert!(is_chromium_family(comm), "{comm}");
        }
        for comm in [
            "kgx",
            "gnome-text-editor",
            "firefox",
            "codex",
            "chromedriverx",
        ] {
            assert!(!is_chromium_family(comm), "{comm}");
        }
    }

    #[test]
    fn every_text_field_that_takes_focus_raises_the_keyboard_again() {
        let t0 = std::time::Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let typing = |element: &str, ms: u64| reported(element, true, at(ms));
        assert!(should_report(None, "app/a", true, t0), "first focus");
        assert!(should_report(None, "app/a", false, t0), "first focus");
        // The phone may have put its keyboard away (Back): the next field
        // still raises it.
        assert!(should_report(
            Some(&typing("app/a", 0)),
            "app/b",
            true,
            at(100)
        ));
        // A terminal's burst of focus events for one element is told once ...
        assert!(!should_report(
            Some(&typing("app/a", 0)),
            "app/a",
            true,
            at(100)
        ));
        // ... but the same field focused again later is told again.
        assert!(should_report(
            Some(&typing("app/a", 0)),
            "app/a",
            true,
            at(1_500)
        ));
        // Leaving typing is told once.
        assert!(should_report(
            Some(&typing("app/a", 0)),
            "app/c",
            false,
            at(100)
        ));
        let away = reported("app/c", false, at(100));
        assert!(!should_report(Some(&away), "app/d", false, at(200)));
        assert!(should_report(Some(&away), "app/a", true, at(200)));
    }

    #[test]
    fn text_inputs_and_terminals_take_typing_and_controls_do_not() {
        // Roles as GTK 4 apps report them (measured: Text Editor 61, Console 60).
        assert!(takes_typing(79, 0), "entry");
        assert!(takes_typing(61, 0), "a GTK 4 \"text box\"");
        assert!(
            takes_typing(60, 0),
            "a terminal is not 'editable' but takes typing"
        );
        assert!(
            takes_typing(95, 1 << STATE_EDITABLE),
            "a contenteditable page"
        );
        assert!(!takes_typing(43, 0), "push button");
        assert!(!takes_typing(55, 0), "Files' grid");
        assert!(!takes_typing(23, 1 << 3), "window frame");
    }
}
