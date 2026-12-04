//! Test-only "click everything" harness.
//!
//! For a built view it walks the widget tree, activates every visible,
//! sensitive, mapped control for real (clicks, toggles, menu items, rows,
//! drop-down choices, typed text, spin and scale values, click gestures), runs
//! the main loop after each so handlers and idle callbacks run, and reports:
//!
//! - a GLib/Gtk/Adwaita CRITICAL, WARNING or ERROR raised while it ran;
//! - a click that held the main thread for more than [`BLOCKED`];
//! - a "dead control": sensitive, visible, but nothing is connected to it (no
//!   `clicked`/`toggled`/`activate`/`notify` handler, no action), or bound to
//!   an action that does not exist (the button stays insensitive);
//! - an icon-only button with neither a tooltip nor a label;
//! - controls that were never sensitive in any view.
//!
//! A panic inside a handler aborts the process (a panic cannot unwind through
//! GTK's C frames), so every click is announced on stderr first: the last
//! `TAP click` line is the culprit.
//!
//! Safety: the harness runs only in a child process of its own test binary
//! (see [`sandboxed`]) with no session bus, no desktop files and stub openers,
//! so nothing a click launches can reach the person's session.

use super::*;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// A click that holds the main thread longer than this fails.
const BLOCKED: Duration = Duration::from_secs(2);
/// Most activations in one view.
const MAX_CLICKS: usize = 700;
/// Popovers inside popovers (sub-menus) are walked this deep.
const MAX_DEPTH: usize = 6;

/// Known harmless warnings: (substring, why). Nothing here hides an app bug.
const ALLOWED: &[(&str, &str)] = &[(
    "Unable to acquire session bus",
    "the sandbox has no session bus on purpose, so no click can reach the person's session",
)];

static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn log_lines() -> Vec<String> {
    std::mem::take(&mut *LOG.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Starts collecting every GLib log at warning level or above.
fn capture_logs() {
    glib::log_set_default_handler(|domain, level, message| {
        let serious = matches!(
            level,
            glib::LogLevel::Warning | glib::LogLevel::Critical | glib::LogLevel::Error
        );
        let line = format!("{}-{level:?}: {message}", domain.unwrap_or("default"));
        if serious {
            LOG.lock().unwrap_or_else(|e| e.into_inner()).push(line);
        } else {
            eprintln!("[tap log] {line}");
        }
    });
}

/// Runs the main loop for about `ms` milliseconds.
pub(super) fn pump(ms: u64) {
    let context = glib::MainContext::default();
    let end = Instant::now() + Duration::from_millis(ms);
    loop {
        while context.iteration(false) {}
        if Instant::now() >= end {
            break;
        }
        std::thread::sleep(Duration::from_millis(4));
    }
}

fn children(widget: &gtk::Widget) -> Vec<gtk::Widget> {
    let mut found = Vec::new();
    let mut child = widget.first_child();
    while let Some(next) = child {
        child = next.next_sibling();
        found.push(next);
    }
    found
}

fn type_name(widget: &gtk::Widget) -> String {
    widget.type_().name().to_string()
}

fn has_ancestor(widget: &gtk::Widget, depth: usize, test: impl Fn(&gtk::Widget) -> bool) -> bool {
    let mut up = widget.parent();
    for _ in 0..depth {
        let Some(parent) = up else { return false };
        if test(&parent) {
            return true;
        }
        up = parent.parent();
    }
    false
}

/// The text that names `widget` to a person.
fn label_of(widget: &gtk::Widget) -> String {
    let mut parts = Vec::new();
    if let Some(button) = widget.downcast_ref::<gtk::Button>() {
        if let Some(label) = button.label() {
            parts.push(label.to_string());
        }
        if let Some(icon) = button.icon_name() {
            parts.push(format!("icon:{icon}"));
        }
    }
    if let Some(button) = widget.downcast_ref::<gtk::MenuButton>() {
        if let Some(label) = button.label() {
            parts.push(label.to_string());
        }
        if let Some(icon) = button.icon_name() {
            parts.push(format!("icon:{icon}"));
        }
    }
    if let Some(button) = widget.downcast_ref::<gtk::CheckButton>() {
        if let Some(label) = button.label() {
            parts.push(label.to_string());
        }
    }
    if let Some(row) = widget.downcast_ref::<adw::PreferencesRow>() {
        parts.push(row.title().to_string());
    }
    if parts.is_empty() {
        for node in descendants(widget).into_iter().take(40) {
            if let Some(label) = node.downcast_ref::<gtk::Label>() {
                if !label.text().is_empty() {
                    parts.push(label.text().to_string());
                    break;
                }
            }
            if let Some(image) = node.downcast_ref::<gtk::Image>() {
                if let Some(name) = image.icon_name() {
                    parts.push(format!("icon:{name}"));
                    break;
                }
            }
        }
    }
    if let Some(tip) = widget.tooltip_text() {
        parts.push(format!("tip:{tip}"));
    }
    if let Some(actionable) = widget.dynamic_cast_ref::<gtk::Actionable>() {
        if let Some(name) = actionable.action_name() {
            parts.push(format!("action:{name}"));
        }
    }
    if parts.is_empty() {
        let classes: Vec<String> = widget.css_classes().iter().map(|c| c.to_string()).collect();
        parts.push(format!("css:{}", classes.join(".")));
        if let Some(parent) = widget.parent() {
            parts.push(format!("in:{}", type_name(&parent)));
        }
    }
    let name = widget.widget_name();
    if name != type_name(widget) {
        parts.push(format!("name:{name}"));
    }
    parts.join(" ")
}

/// Child indices from the scope root to `widget`: stable across a rebuild that
/// builds the same tree again, so a rebuilt control is not clicked twice.
fn path_of(widget: &gtk::Widget) -> String {
    let mut path = Vec::new();
    let mut at = widget.clone();
    while let Some(parent) = at.parent() {
        let mut index = 0;
        let mut previous = at.prev_sibling();
        while let Some(before) = previous {
            index += 1;
            previous = before.prev_sibling();
        }
        path.push(index.to_string());
        at = parent;
    }
    path.reverse();
    path.join("/")
}

fn descendants(root: &gtk::Widget) -> Vec<gtk::Widget> {
    let mut found = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(widget) = stack.pop() {
        let mut kids = children(&widget);
        kids.reverse();
        stack.extend(kids);
        found.push(widget);
    }
    found
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Button,
    Toggle,
    Check,
    Switch,
    Menu,
    Spin,
    Drop,
    Combo,
    Entry,
    Text,
    Scale,
    Row,
    Expander,
    FlowChild,
    Gesture,
    ModelButton,
}

/// Whether `widget` is a part GTK built inside another control (a menu
/// button's toggle, a drop-down's button, a spin button's arrows).
fn is_internal(widget: &gtk::Widget) -> bool {
    has_ancestor(widget, 4, |parent| {
        parent.is::<gtk::MenuButton>()
            || parent.is::<gtk::DropDown>()
            || parent.is::<gtk::SpinButton>()
            || parent.is::<gtk::ColorDialogButton>()
            || parent.is::<gtk::FontDialogButton>()
            || parent.is::<gtk::Calendar>()
            || parent.is::<gtk::Expander>()
            || parent.is::<adw::ComboRow>()
    }) && !widget.is::<gtk::Popover>()
}

fn classify(widget: &gtk::Widget) -> Option<Kind> {
    let name = type_name(widget);
    if name == "GtkModelButton" {
        return Some(Kind::ModelButton);
    }
    if widget.is::<gtk::MenuButton>() {
        return Some(Kind::Menu);
    }
    if widget.is::<gtk::Switch>() {
        return Some(Kind::Switch);
    }
    if widget.is::<gtk::SpinButton>() {
        return Some(Kind::Spin);
    }
    if widget.is::<gtk::DropDown>() {
        return Some(Kind::Drop);
    }
    if widget.is::<adw::ComboRow>() {
        return Some(Kind::Combo);
    }
    if widget.is::<adw::ExpanderRow>() || widget.is::<gtk::Expander>() {
        return Some(Kind::Expander);
    }
    if widget.is::<gtk::Scale>() {
        return Some(Kind::Scale);
    }
    if widget.is::<gtk::CheckButton>() {
        return Some(Kind::Check);
    }
    if is_internal(widget) {
        return None;
    }
    if widget.is::<gtk::ToggleButton>() {
        return Some(Kind::Toggle);
    }
    if widget.is::<gtk::Button>() {
        return Some(Kind::Button);
    }
    if widget.is::<adw::EntryRow>()
        || widget.is::<adw::PasswordEntryRow>()
        || widget.is::<gtk::Entry>()
        || widget.is::<gtk::SearchEntry>()
        || widget.is::<gtk::PasswordEntry>()
    {
        return Some(Kind::Entry);
    }
    if widget.is::<gtk::TextView>() {
        return Some(Kind::Text);
    }
    if widget.is::<gtk::Text>() {
        // The inner text of an entry is the entry's.
        return (!has_ancestor(widget, 6, |p| p.is::<gtk::Editable>())).then_some(Kind::Entry);
    }
    if let Some(row) = widget.downcast_ref::<gtk::ListBoxRow>() {
        return (row.is_activatable() || row.is_selectable()).then_some(Kind::Row);
    }
    if widget.is::<gtk::FlowBoxChild>() {
        return Some(Kind::FlowChild);
    }
    if clickable_by_gesture(widget) {
        return Some(Kind::Gesture);
    }
    None
}

fn click_gesture(widget: &gtk::Widget) -> Option<gtk::GestureClick> {
    let controllers = widget.observe_controllers();
    (0..controllers.n_items())
        .filter_map(|i| controllers.item(i))
        .filter_map(|c| c.downcast::<gtk::GestureClick>().ok())
        .find(|g| g.propagation_phase() != gtk::PropagationPhase::None)
}

/// A plain container or picture with its own click gesture (a card): the
/// stock controls (buttons, rows, labels, entries) carry gestures of their own
/// that are not the application's.
fn clickable_by_gesture(widget: &gtk::Widget) -> bool {
    let plain = widget.is::<gtk::Box>()
        || widget.is::<adw::Bin>()
        || widget.is::<gtk::Overlay>()
        || widget.is::<gtk::Picture>()
        || widget.is::<gtk::Image>()
        || widget.is::<gtk::CenterBox>()
        || widget.is::<gtk::Grid>()
        || widget.is::<gtk::Frame>()
        || widget.is::<gtk::DrawingArea>();
    plain
        && widget.width() > 0
        && widget.height() > 0
        && !widget.is::<gtk::Popover>()
        && click_gesture(widget).is_some()
}

/// What each view reports; one per test.
#[derive(Default)]
pub(super) struct Tap {
    pub views: Vec<(String, usize)>,
    pub problems: Vec<String>,
    /// key without path -> was it ever sensitive.
    sensitive: BTreeMap<String, bool>,
    dead: BTreeSet<String>,
    unnamed: BTreeSet<String>,
    visited: HashSet<String>,
    /// Keeps the widgets alive so their addresses are never reused.
    kept: Vec<gtk::Widget>,
    clicks: usize,
    context: String,
    /// How long the last menu button took to open.
    menu_open: Duration,
}

impl Tap {
    pub fn new() -> Self {
        capture_logs();
        Self::default()
    }

    fn problem(&mut self, what: String) {
        let line = format!("[{}] {what}", self.context);
        eprintln!("TAP PROBLEM {line}");
        self.problems.push(line);
    }

    /// Records the logs raised since the last call against `after`.
    fn drain_logs(&mut self, after: &str) {
        for line in log_lines() {
            if ALLOWED.iter().any(|(needle, _)| line.contains(needle)) {
                continue;
            }
            self.problem(format!("{line} (after {after})"));
        }
    }

    fn note_state(&mut self, widget: &gtk::Widget, kind: Kind) {
        let key = format!("{kind:?}|{}|{}", type_name(widget), label_of(widget));
        let seen = self.sensitive.entry(key).or_insert(false);
        *seen |= widget.is_sensitive();
    }

    /// Candidates of `scope`, in tree order, not yet visited.
    fn next_in(&mut self, scope: &gtk::Widget) -> Option<(gtk::Widget, Kind, String)> {
        let mut stack = vec![scope.clone()];
        let mut found = None;
        while let Some(widget) = stack.pop() {
            if !widget.is_mapped() || !widget.is_visible() {
                continue;
            }
            let mut kids = children(&widget);
            kids.reverse();
            stack.extend(kids);
            let Some(kind) = classify(&widget) else {
                continue;
            };
            self.note_state(&widget, kind);
            if !widget.is_sensitive() {
                continue;
            }
            // The window's own minimise, maximise and close are the window
            // manager's; closing the main window is tested in `close_tests`.
            if widget
                .dynamic_cast_ref::<gtk::Actionable>()
                .and_then(|a| a.action_name())
                .is_some_and(|a| a.starts_with("window."))
            {
                continue;
            }
            let key = format!(
                "{}|{}|{kind:?}|{}",
                path_of(&widget),
                type_name(&widget),
                label_of(&widget)
            );
            if self.visited.contains(&key) {
                continue;
            }
            if found.is_none() {
                found = Some((widget, kind, key));
            }
        }
        found
    }

    /// The window, dialog or popover the next click belongs to: the newest
    /// other window, else a dialog over the main window, else the window.
    fn scope(main: &gtk::Window) -> (gtk::Widget, Option<gtk::Widget>) {
        let others: Vec<gtk::Window> = gtk::Window::list_toplevels()
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Window>().ok())
            .filter(|w| w != main && w.is_visible() && w.is_mapped())
            .collect();
        let window: gtk::Window = others.last().cloned().unwrap_or_else(|| main.clone());
        let dialog = visible_dialog(&window);
        match dialog {
            Some(dialog) => (dialog.clone(), Some(dialog)),
            None => (window.upcast(), None),
        }
    }

    /// Clicks everything reachable in `main` (and whatever it opens).
    pub fn view(&mut self, name: &str, main: &gtk::Window) {
        self.context = name.to_string();
        self.visited.clear();
        self.clicks = 0;
        main.present();
        pump(300);
        self.drain_logs("opening the view");
        let mut idle_rounds = 0;
        while self.clicks < MAX_CLICKS {
            if !main.is_visible() {
                main.present();
                pump(50);
            }
            let (scope, dialog) = Self::scope(main);
            match self.next_in(&scope) {
                Some((widget, kind, key)) => {
                    self.visited.insert(key);
                    self.kept.push(widget.clone());
                    self.click(&widget, kind, 0);
                    idle_rounds = 0;
                }
                None => {
                    // Nothing left in this scope: close it, or finish.
                    let closed = if let Some(dialog) = dialog {
                        close_dialog(&dialog);
                        true
                    } else if scope != main.clone().upcast::<gtk::Widget>() {
                        if let Ok(window) = scope.downcast::<gtk::Window>() {
                            close_window(&window);
                        }
                        true
                    } else {
                        false
                    };
                    pump(60);
                    self.drain_logs("closing a window or dialog");
                    idle_rounds += 1;
                    if !closed || idle_rounds > 12 {
                        break;
                    }
                }
            }
        }
        // Whatever is still open goes before the next view.
        for _ in 0..8 {
            let (scope, dialog) = Self::scope(main);
            if let Some(dialog) = dialog {
                close_dialog(&dialog);
            } else if let Ok(window) = scope.downcast::<gtk::Window>() {
                if &window == main {
                    break;
                }
                close_window(&window);
            }
            pump(40);
        }
        self.drain_logs("closing everything");
        eprintln!("TAP view={name} clicks={}", self.clicks);
        self.views.push((name.to_string(), self.clicks));
    }

    fn click(&mut self, widget: &gtk::Widget, kind: Kind, depth: usize) {
        let label = format!(
            "{} {kind:?} {} {}",
            self.context,
            type_name(widget),
            label_of(widget)
        );
        eprintln!("TAP click {label}");
        self.clicks += 1;
        log_lines();
        self.check_control(widget, kind);
        let started = Instant::now();
        self.activate(widget, kind, depth);
        // The handlers' own idle work counts as part of the click.
        let context = glib::MainContext::default();
        while context.iteration(false) {}
        // A menu's time is its items' (each is timed as a click of its own).
        let took = if kind == Kind::Menu {
            self.menu_open
        } else {
            started.elapsed()
        };
        if took > Duration::from_millis(600) {
            eprintln!("TAP slow {took:?} {label}");
        }
        if took > BLOCKED {
            self.problem(format!("{label} held the main thread for {took:?}"));
        }
        pump(20);
        self.drain_logs(&label);
    }

    /// Dead-control and accessible-name checks.
    fn check_control(&mut self, widget: &gtk::Widget, kind: Kind) {
        let label = format!("{} {}", type_name(widget), label_of(widget));
        let action = widget
            .dynamic_cast_ref::<gtk::Actionable>()
            .and_then(|a| a.action_name());
        let pending = |signal: &str, detail: Option<&str>| {
            glib::subclass::SignalId::lookup(signal, widget.type_())
                .map(|id| {
                    glib::signal::signal_has_handler_pending(
                        widget,
                        id,
                        detail.map(glib::Quark::from_str),
                        true,
                    )
                })
                .unwrap_or(false)
        };
        let handled = match kind {
            Kind::Button | Kind::ModelButton => {
                action.is_some() || pending("clicked", None)
            }
            Kind::Toggle | Kind::Check => {
                action.is_some()
                    || pending("toggled", None)
                    || pending("clicked", None)
                    || pending("notify", Some("active"))
            }
            Kind::Switch => {
                pending("state-set", None)
                    || pending("notify", Some("active"))
                    || action.is_some()
            }
            Kind::Spin | Kind::Scale => {
                pending("value-changed", None)
                    || pending("notify", Some("value"))
                    || adjustment_handled(widget)
            }
            Kind::Drop | Kind::Combo => {
                pending("notify", Some("selected")) || pending("notify", Some("selected-item"))
            }
            // Entries are inputs: reading them later is a handler of its own.
            Kind::Entry | Kind::Text | Kind::Row | Kind::Expander | Kind::FlowChild => true,
            Kind::Menu | Kind::Gesture => true,
        };
        if !handled {
            let key = format!("{kind:?} {label}");
            if self.dead.insert(key.clone()) {
                self.problem(format!("dead control (nothing connected): {key}"));
            }
        }
        if let Some(name) = &action {
            let missing = !widget.is_sensitive();
            if missing {
                self.problem(format!("{label} is bound to action {name} but is insensitive"));
            }
        }
        // The window's own buttons (close, minimise) and a dialog's close
        // button are drawn by GTK and Adwaita with their own names.
        let stock = action
            .as_deref()
            .is_some_and(|a| a.starts_with("window.") || a.starts_with("sheet."));
        if !stock && matches!(kind, Kind::Button | Kind::Toggle | Kind::Menu) {
            let icon_only = if let Some(button) = widget.downcast_ref::<gtk::Button>() {
                button.label().is_none()
                    && (button.icon_name().is_some()
                        || button.child().is_some_and(|c| c.is::<gtk::Image>()))
            } else if let Some(menu) = widget.downcast_ref::<gtk::MenuButton>() {
                menu.label().is_none() && menu.child().is_none()
            } else {
                false
            };
            let named = widget.tooltip_text().is_some_and(|t| !t.is_empty());
            if icon_only && !named && self.unnamed.insert(label.clone()) {
                self.problem(format!(
                    "icon-only control without a tooltip or label: {label}"
                ));
            }
        }
    }

    fn activate(&mut self, widget: &gtk::Widget, kind: Kind, depth: usize) {
        match kind {
            Kind::Button => {
                if let Some(button) = widget.downcast_ref::<gtk::Button>() {
                    button.emit_clicked();
                }
            }
            Kind::Toggle => {
                if let Some(button) = widget.downcast_ref::<gtk::ToggleButton>() {
                    button.emit_clicked();
                    pump(15);
                    button.emit_clicked();
                }
            }
            Kind::ModelButton => {
                widget.emit_by_name::<()>("clicked", &[]);
            }
            Kind::Check => {
                if let Some(check) = widget.downcast_ref::<gtk::CheckButton>() {
                    let was = check.is_active();
                    check.set_active(!was);
                    pump(15);
                    check.set_active(was);
                }
            }
            Kind::Switch => {
                if let Some(switch) = widget.downcast_ref::<gtk::Switch>() {
                    let was = switch.is_active();
                    switch.set_active(!was);
                    pump(15);
                    switch.set_active(was);
                }
            }
            Kind::Spin => {
                if let Some(spin) = widget.downcast_ref::<gtk::SpinButton>() {
                    let (min, max) = spin.range();
                    let was = spin.value();
                    for value in [min, max, was] {
                        spin.set_value(value);
                        pump(10);
                    }
                    spin.emit_by_name::<()>("activate", &[]);
                }
            }
            Kind::Scale => {
                if let Some(range) = widget.downcast_ref::<gtk::Range>() {
                    let adjustment = range.adjustment();
                    let was = range.value();
                    for value in [adjustment.lower(), adjustment.upper(), was] {
                        range.set_value(value);
                        pump(10);
                    }
                }
            }
            Kind::Drop => {
                if let Some(drop) = widget.downcast_ref::<gtk::DropDown>() {
                    let was = drop.selected();
                    let count = drop.model().map_or(0, |m| m.n_items()).min(12);
                    for index in 0..count {
                        drop.set_selected(index);
                        pump(10);
                    }
                    drop.set_selected(was);
                }
            }
            Kind::Combo => {
                if let Some(combo) = widget.downcast_ref::<adw::ComboRow>() {
                    let was = combo.selected();
                    let count = combo.model().map_or(0, |m| m.n_items()).min(12);
                    for index in 0..count {
                        combo.set_selected(index);
                        pump(10);
                    }
                    combo.set_selected(was);
                }
            }
            Kind::Entry => type_into(widget),
            Kind::Text => {
                if let Some(view) = widget.downcast_ref::<gtk::TextView>() {
                    if view.is_editable() {
                        let buffer = view.buffer();
                        let before = buffer.text(&buffer.start_iter(), &buffer.end_iter(), true);
                        buffer.insert_at_cursor("tap");
                        pump(15);
                        buffer.set_text(&before);
                    }
                }
            }
            Kind::Row => {
                if let Some(row) = widget.downcast_ref::<gtk::ListBoxRow>() {
                    if row.is_selectable() {
                        if let Some(list) = row.parent().and_downcast::<gtk::ListBox>() {
                            list.select_row(Some(row));
                            pump(10);
                        }
                    }
                    if row.is_activatable() {
                        row.emit_by_name::<()>("activate", &[]);
                    }
                }
            }
            Kind::Expander => {
                if let Some(row) = widget.downcast_ref::<adw::ExpanderRow>() {
                    row.set_expanded(!row.is_expanded());
                } else if let Some(expander) = widget.downcast_ref::<gtk::Expander>() {
                    expander.set_expanded(!expander.is_expanded());
                }
            }
            Kind::FlowChild => {
                if let Some(child) = widget.downcast_ref::<gtk::FlowBoxChild>() {
                    if let Some(flow) = child.parent().and_downcast::<gtk::FlowBox>() {
                        flow.select_child(child);
                    }
                    child.emit_by_name::<()>("activate", &[]);
                }
            }
            Kind::Gesture => {
                if let Some(gesture) = click_gesture(widget) {
                    let (x, y) = (
                        f64::from(widget.width()) / 2.0,
                        f64::from(widget.height()) / 2.0,
                    );
                    gesture.emit_by_name::<()>("pressed", &[&1i32, &x, &y]);
                    gesture.emit_by_name::<()>("released", &[&1i32, &x, &y]);
                }
            }
            Kind::Menu => {
                if let Some(menu) = widget.downcast_ref::<gtk::MenuButton>() {
                    self.walk_menu(menu, depth);
                }
            }
        }
    }

    /// Opens a menu button and clicks every item in its popover.
    fn walk_menu(&mut self, menu: &gtk::MenuButton, depth: usize) {
        let started = Instant::now();
        menu.popup();
        let context = glib::MainContext::default();
        while context.iteration(false) {}
        self.menu_open = started.elapsed();
        pump(60);
        self.drain_logs("opening a menu");
        let Some(popover) = menu.popover() else {
            return;
        };
        if depth >= MAX_DEPTH {
            menu.popdown();
            return;
        }
        let scope: gtk::Widget = popover.clone().upcast();
        let mut guard = 0;
        while guard < 120 && self.clicks < MAX_CLICKS {
            guard += 1;
            if !popover.is_visible() {
                menu.popup();
                pump(50);
            }
            let Some((widget, kind, key)) = self.next_in(&scope) else {
                break;
            };
            self.visited.insert(key);
            self.kept.push(widget.clone());
            self.click(&widget, kind, depth + 1);
        }
        menu.popdown();
        pump(30);
    }
}

fn adjustment_handled(widget: &gtk::Widget) -> bool {
    let adjustment = if let Some(spin) = widget.downcast_ref::<gtk::SpinButton>() {
        Some(spin.adjustment())
    } else {
        widget
            .downcast_ref::<gtk::Range>()
            .map(|range| range.adjustment())
    };
    adjustment.is_some_and(|adjustment| {
        glib::subclass::SignalId::lookup("value-changed", adjustment.type_())
            .map(|id| {
                glib::signal::signal_has_handler_pending(&adjustment, id, None, true)
            })
            .unwrap_or(false)
    })
}

/// Types into an entry and activates it, then puts it back.
fn type_into(widget: &gtk::Widget) {
    let Some(editable) = widget.dynamic_cast_ref::<gtk::Editable>() else {
        return;
    };
    let before = editable.text();
    editable.set_text("tap test");
    pump(25);
    if let Some(row) = widget.downcast_ref::<adw::EntryRow>() {
        row.emit_by_name::<()>("entry-activated", &[]);
        if row.shows_apply_button() {
            row.emit_by_name::<()>("apply", &[]);
        }
    } else if widget.is::<adw::PasswordEntryRow>() {
        widget.emit_by_name::<()>("entry-activated", &[]);
    } else if widget.is::<gtk::SearchEntry>() || widget.is::<gtk::Entry>() {
        widget.emit_by_name::<()>("activate", &[]);
    } else if let Some(entry) = widget.downcast_ref::<gtk::PasswordEntry>() {
        entry.emit_by_name::<()>("activate", &[]);
    }
    pump(25);
    editable.set_text(&before);
}

/// The dialog shown over `window`, if it is an Adwaita window.
fn visible_dialog(window: &gtk::Window) -> Option<gtk::Widget> {
    let dialog = if let Some(w) = window.downcast_ref::<adw::ApplicationWindow>() {
        w.visible_dialog()
    } else if let Some(w) = window.downcast_ref::<adw::Window>() {
        w.visible_dialog()
    } else {
        None
    };
    dialog.map(|d| d.upcast())
}

/// Closes a window; one that refuses to close is destroyed.
fn close_window(window: &gtk::Window) {
    window.close();
    if window.is_visible() {
        window.destroy();
    }
}

fn close_dialog(dialog: &gtk::Widget) {
    if let Some(dialog) = dialog.downcast_ref::<adw::Dialog>() {
        if !dialog.close() {
            dialog.force_close();
        }
    }
}

/// The part of the run that is not about clicking: what must be true for a
/// click to be safe and what each test reports.
impl Tap {
    /// Controls that were visible but never sensitive in any view.
    pub fn never_sensitive(&self) -> Vec<String> {
        self.sensitive
            .iter()
            .filter(|(_, seen)| !**seen)
            .map(|(key, _)| key.clone())
            .collect()
    }

    /// Ends a test: lists what was never sensitive, fails on any problem.
    pub fn finish(&self) {
        for key in self.never_sensitive() {
            eprintln!("TAP never-sensitive {key}");
        }
        assert!(
            self.problems.is_empty(),
            "{} problem(s):\n{}",
            self.problems.len(),
            self.problems.join("\n")
        );
    }

    pub fn total_clicks(&self) -> usize {
        self.views.iter().map(|(_, n)| n).sum()
    }
}

// --- the sandbox ------------------------------------------------------------

const INNER: &str = "DESKLINK_TAP_INNER";

/// Runs `inner` in a child process of this test binary with an environment in
/// which a click cannot reach the person's session: no session bus, no desktop
/// files (so no application can be launched), no portals, stub `xdg-open`.
/// The child's output is printed, and its `TAP view=` lines are returned.
pub(super) fn sandboxed(test_path: &str) -> Vec<String> {
    let exe = std::env::current_exe().expect("the test binary");
    let root = std::env::temp_dir().join(format!("desklink-tap-{}", std::process::id()));
    let data = root.join("share");
    let bin = root.join("bin");
    let _ = std::fs::create_dir_all(&data);
    let _ = std::fs::create_dir_all(&bin);
    for name in ["xdg-open", "gio", "xdg-email", "kde-open", "gtk-launch", "exo-open"] {
        let path = bin.join(name);
        let _ = std::fs::write(&path, "#!/bin/sh\nexit 0\n");
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755));
    }
    // Only what GTK needs from the system data dirs: never `applications`.
    for dir in ["glib-2.0", "icons", "themes", "mime", "locale", "gtk-4.0", "fonts"] {
        let real = std::path::Path::new("/usr/share").join(dir);
        let link = data.join(dir);
        if real.exists() && !link.exists() {
            let _ = std::os::unix::fs::symlink(&real, &link);
        }
    }
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    // The child's stderr goes to a file that can be followed while it runs.
    let log_path = std::env::temp_dir().join(format!(
        "desklink-tap-{}.log",
        test_path.replace("::", "-")
    ));
    let log = std::fs::File::create(&log_path).expect("the click log");
    let output = std::process::Command::new(exe)
        .args(["--exact", test_path, "--nocapture", "--test-threads=1"])
        .env(INNER, "1")
        .env("PATH", path)
        .env("XDG_DATA_DIRS", &data)
        .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent/desklink-tap")
        .env_remove("DBUS_SYSTEM_BUS_ADDRESS")
        .env("GTK_USE_PORTAL", "0")
        .env("GSETTINGS_BACKEND", "memory")
        .env("NO_AT_BRIDGE", "1")
        .stderr(log)
        .output()
        .expect("the sandboxed child");
    let err = std::fs::read_to_string(&log_path).unwrap_or_default();
    let out = String::from_utf8_lossy(&output.stdout).to_string();
    let lines: Vec<String> = err.lines().chain(out.lines()).map(str::to_string).collect();
    let summary: Vec<String> = lines
        .iter()
        .filter(|l| l.starts_with("TAP "))
        .filter(|l| !l.starts_with("TAP click"))
        .cloned()
        .collect();
    if !output.status.success() {
        for line in lines.iter().filter(|l| l.starts_with("TAP PROBLEM")) {
            eprintln!("{line}");
        }
        let tail: Vec<&String> = lines.iter().rev().take(60).collect();
        let tail: Vec<&str> = tail.iter().rev().map(|s| s.as_str()).collect();
        panic!(
            "the click run failed ({:?}); last output:\n{}",
            output.status,
            tail.join("\n")
        );
    }
    let _ = std::fs::remove_dir_all(&root);
    summary
}

/// Whether this process is the sandboxed child.
pub(super) fn is_inner() -> bool {
    std::env::var_os(INNER).is_some()
}

/// Refuses to click anywhere a launch could escape.
pub(super) fn assert_sandbox() {
    assert!(
        std::env::var("DBUS_SESSION_BUS_ADDRESS")
            .unwrap_or_default()
            .contains("/nonexistent/"),
        "the click harness runs only in its sandbox"
    );
    assert!(
        gio::AppInfo::default_for_uri_scheme("https").is_none(),
        "a default browser is visible: the sandbox leaks"
    );
}
