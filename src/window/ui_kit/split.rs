//! A draggable divider for a two-pane page (a list or side column next to a
//! detail pane). One helper for every split: Notes and Contacts
//! ([`attach`], over an `adw::NavigationSplitView`) and Settings
//! ([`inline`], between two boxes). The main window's sidebar is not one of
//! them and gets no handle.
//!
//! The width is kept per page as a local preference (`layout-v1.json`, key
//! `notes_split` ...; not synced, sanitised on load), clamped to the page's
//! limits so neither pane can be crushed, and re-clamped when the window
//! resizes. A collapsed (single-pane) split has no handle.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{glib, graphene};

/// One page's split: its key, its label for screen readers and its limits.
pub(crate) struct Spec {
    pub key: &'static str,
    pub label: &'static str,
    /// The width until the person drags it (px).
    pub default: i32,
    /// Narrowest side column (px).
    pub min: i32,
    /// Narrowest the other pane may be made (px).
    pub other_min: i32,
}

pub(crate) const NOTES: Spec = Spec {
    key: "notes_split",
    label: "Resize the notes list",
    default: 320,
    min: 220,
    other_min: 360,
};
pub(crate) const CONTACTS: Spec = Spec {
    key: "contacts_split",
    label: "Resize the contacts list",
    default: 320,
    min: 220,
    other_min: 360,
};
pub(crate) const SETTINGS: Spec = Spec {
    key: "settings_split",
    label: "Resize the settings list",
    default: 260,
    min: 200,
    other_min: 420,
};

/// The side column is at most this share of the split.
const MAX_SHARE_PERCENT: i32 = 50;
/// Arrow key and Shift+arrow steps (px).
const STEP: i32 = 16;
const BIG_STEP: i32 = 64;
/// The grab zone (px).
const HIT: i32 = 8;
/// What a saved width may be at all; anything else is ignored.
const SAVED: std::ops::RangeInclusive<i64> = 100..=4000;

/// A change of width asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Move {
    /// Wider by this much (negative: narrower).
    By(i32),
    Min,
    Max,
    Reset,
}

/// The narrowest and widest the side column may be in a split `available` px
/// wide: at most half of it and never leaving the other pane under its
/// minimum, but never under the column's own minimum.
pub(crate) fn limits(spec: &Spec, available: i32) -> (i32, i32) {
    let max = (available * MAX_SHARE_PERCENT / 100)
        .min(available - spec.other_min)
        .max(spec.min);
    (spec.min, max)
}

/// `width` as shown in a split `available` px wide (before the split has a
/// size, as it is).
pub(crate) fn shown(spec: &Spec, width: i32, available: i32) -> i32 {
    if available <= 0 {
        return width.max(spec.min);
    }
    let (lo, hi) = limits(spec, available);
    width.clamp(lo, hi)
}

/// The width after `movement` from `current`.
pub(crate) fn moved(spec: &Spec, current: i32, available: i32, movement: Move) -> i32 {
    let (lo, hi) = limits(spec, available.max(0));
    match movement {
        Move::By(delta) => shown(spec, current.saturating_add(delta), available),
        Move::Min => lo,
        Move::Max => shown(spec, hi, available),
        Move::Reset => shown(spec, spec.default, available),
    }
}

/// A saved width read back: a sane number or nothing.
pub(crate) fn sanitise(raw: &serde_json::Value) -> Option<i32> {
    raw.as_i64()
        .filter(|width| SAVED.contains(width))
        .map(|width| width as i32)
}

/// The saved widths in `text`, the unusable ones left out.
pub(crate) fn parse_store(text: &str) -> BTreeMap<String, i32> {
    let Ok(serde_json::Value::Object(map)) = serde_json::from_str(text) else {
        return BTreeMap::new();
    };
    map.iter()
        .filter_map(|(key, value)| Some((key.clone(), sanitise(value)?)))
        .collect()
}

fn store_path() -> std::path::PathBuf {
    glib::user_config_dir()
        .join("desklink")
        .join("layout-v1.json")
}

fn load(key: &str) -> Option<i32> {
    parse_store(&std::fs::read_to_string(store_path()).ok()?).remove(key)
}

fn save(key: &str, width: i32) {
    // Test windows leave the person's own layout alone (the test home is
    // private anyway; this keeps one test from reading another's).
    let path = store_path();
    let mut all = std::fs::read_to_string(&path)
        .map(|text| parse_store(&text))
        .unwrap_or_default();
    all.insert(key.to_string(), width);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(text) = serde_json::to_string(&all) {
        // Atomic (a temporary file, then a rename): a crash or a power cut mid-save left an empty file, and every divider
        // then silently went back to its default width.
        if let Err(error) = crate::device_links::config::write_private(&path, text.as_bytes()) {
            eprintln!("[UI] Could not save the layout: {error}");
        }
    }
}

/// The handle and the width it keeps.
pub(crate) struct Divider {
    handle: glib::WeakRef<gtk::Box>,
    spec: &'static Spec,
    /// What the person chose (kept even while a small window shows less).
    chosen: Cell<i32>,
    /// A handle laid over the split's edge (it follows the width itself).
    overlay: bool,
    available: Box<dyn Fn() -> i32>,
    apply: Box<dyn Fn(i32)>,
}

impl Divider {
    fn new(
        spec: &'static Spec,
        overlay: bool,
        available: impl Fn() -> i32 + 'static,
        apply: impl Fn(i32) + 'static,
    ) -> (Rc<Self>, gtk::Box) {
        let line = gtk::Box::builder()
            .css_classes(["dl-split-line"])
            .halign(gtk::Align::Center)
            .vexpand(true)
            .build();
        let grip = gtk::Box::builder()
            .css_classes(["dl-split-grip"])
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .build();
        let handle = gtk::Box::builder()
            .css_classes(["dl-split-handle"])
            .width_request(HIT)
            .focusable(true)
            .accessible_role(gtk::AccessibleRole::Separator)
            .build();
        let marks = gtk::Overlay::builder().child(&line).build();
        marks.add_overlay(&grip);
        handle.append(&marks);
        handle.set_cursor_from_name(Some("col-resize"));
        handle.set_widget_name(spec.key);
        let this = Rc::new(Self {
            handle: handle.downgrade(),
            spec,
            chosen: Cell::new(load(spec.key).unwrap_or(spec.default)),
            overlay,
            available: Box::new(available),
            apply: Box::new(apply),
        });
        this.wire(&handle);
        (this, handle)
    }

    fn width(&self) -> i32 {
        shown(self.spec, self.chosen.get(), (self.available)())
    }

    /// Puts the column at its width and tells a screen reader.
    fn refresh(&self) {
        let width = self.width();
        (self.apply)(width);
        let Some(handle) = self.handle.upgrade() else {
            return;
        };
        if self.overlay {
            handle.set_margin_start((width - HIT / 2).max(0));
        }
        let (lo, hi) = limits(self.spec, (self.available)().max(0));
        handle.update_property(&[
            gtk::accessible::Property::Label(self.spec.label),
            gtk::accessible::Property::ValueMin(f64::from(lo)),
            gtk::accessible::Property::ValueMax(f64::from(hi.max(width))),
            gtk::accessible::Property::ValueNow(f64::from(width)),
            gtk::accessible::Property::ValueText(&format!("{width} pixels")),
        ]);
    }

    fn set(&self, width: i32, keep: bool) {
        self.chosen.set(shown(self.spec, width, (self.available)()));
        self.refresh();
        if keep {
            save(self.spec.key, self.chosen.get());
        }
    }

    fn go(&self, movement: Move) {
        let width = moved(self.spec, self.width(), (self.available)(), movement);
        self.set(width, true);
    }

    fn wire(self: &Rc<Self>, handle: &gtk::Box) {
        // Drag, with the mouse or a finger. The handle moves as the column
        // grows, so the pointer's place is taken in the window's coordinates.
        let drag = gtk::GestureDrag::new();
        let start = Rc::new(Cell::new((0.0_f64, 0)));
        let at_root = |handle: &gtk::Box, x: f64| -> f64 {
            handle
                .root()
                .and_then(|root| handle.compute_point(&root, &graphene::Point::new(x as f32, 0.0)))
                .map_or(x, |point| f64::from(point.x()))
        };
        {
            let (this, handle, start) = (self.clone(), handle.clone(), start.clone());
            drag.connect_drag_begin(move |_, x, _| {
                handle.add_css_class("dragging");
                handle.grab_focus();
                start.set((at_root(&handle, x), this.width()));
            });
        }
        {
            let (this, handle, start) = (self.clone(), handle.clone(), start.clone());
            drag.connect_drag_update(move |gesture, dx, _| {
                let Some((x, _)) = gesture.start_point() else {
                    return;
                };
                let (from, width) = start.get();
                // Where the pointer is now, in the window.
                let now = at_root(&handle, x + dx);
                let sign = if handle.direction() == gtk::TextDirection::Rtl {
                    -1.0
                } else {
                    1.0
                };
                this.set(width + (sign * (now - from)).round() as i32, false);
            });
        }
        {
            let (this, handle) = (self.clone(), handle.clone());
            drag.connect_drag_end(move |_, _, _| {
                handle.remove_css_class("dragging");
                save(this.spec.key, this.chosen.get());
            });
        }
        handle.add_controller(drag);

        // Double-click resets.
        let click = gtk::GestureClick::new();
        {
            let this = self.clone();
            click.connect_pressed(move |_, presses, _, _| {
                if presses == 2 {
                    this.go(Move::Reset);
                }
            });
        }
        handle.add_controller(click);

        // Keys while the divider has focus.
        let keys = gtk::EventControllerKey::new();
        {
            let (this, handle) = (self.clone(), handle.clone());
            keys.connect_key_pressed(move |_, key, _, state| {
                use gtk::gdk::Key;
                let step = if state.contains(gtk::gdk::ModifierType::SHIFT_MASK) {
                    BIG_STEP
                } else {
                    STEP
                };
                // Right moves the handle right: wider in a left-to-right
                // page, narrower when the column is on the right.
                let rtl = if handle.direction() == gtk::TextDirection::Rtl {
                    -1
                } else {
                    1
                };
                let movement = match key {
                    Key::Right | Key::KP_Right => Move::By(step * rtl),
                    Key::Left | Key::KP_Left => Move::By(-step * rtl),
                    Key::Home | Key::KP_Home => Move::Min,
                    Key::End | Key::KP_End => Move::Max,
                    Key::Return | Key::KP_Enter | Key::ISO_Enter => Move::Reset,
                    _ => return glib::Propagation::Proceed,
                };
                this.go(movement);
                glib::Propagation::Stop
            });
        }
        handle.add_controller(keys);

        // A resized window re-clamps; high contrast gets the 2 px line.
        {
            let (this, last) = (self.clone(), Cell::new(i32::MIN));
            handle.add_tick_callback(move |_, _| {
                let available = (this.available)();
                if available != last.replace(available) {
                    this.refresh();
                }
                glib::ControlFlow::Continue
            });
        }
        let manager = adw::StyleManager::default();
        let weak = handle.downgrade();
        let paint = move |manager: &adw::StyleManager| {
            if let Some(handle) = weak.upgrade() {
                if manager.is_high_contrast() {
                    handle.add_css_class("dl-hc");
                } else {
                    handle.remove_css_class("dl-hc");
                }
            }
        };
        paint(&manager);
        let id = manager.connect_high_contrast_notify(paint);
        let id = Cell::new(Some(id));
        handle.connect_destroy(move |_| {
            if let Some(id) = id.take() {
                manager.disconnect(id);
            }
        });
        self.refresh();
    }
}

/// Gives a `NavigationSplitView` a draggable edge. Returns the widget to put
/// where the split was (the split inside an overlay). The handle shows only
/// while the split shows both panes.
pub(crate) fn attach(split: &adw::NavigationSplitView, spec: &'static Spec) -> gtk::Overlay {
    // The limits and the divider are in px; the default unit grows with the text and leaves the divider behind.
    split.set_sidebar_width_unit(adw::LengthUnit::Px);
    let (weak, weak_apply) = (split.downgrade(), split.downgrade());
    let (divider, handle) = Divider::new(
        spec,
        true,
        move || weak.upgrade().map_or(0, |split| split.width()),
        move |width| {
            if let Some(split) = weak_apply.upgrade() {
                // Equal bounds: the sidebar is exactly this wide.
                split.set_min_sidebar_width(f64::from(width));
                split.set_max_sidebar_width(f64::from(width));
            }
        },
    );
    let overlay = gtk::Overlay::builder()
        .child(split)
        .hexpand(true)
        .vexpand(true)
        .build();
    handle.set_halign(gtk::Align::Start);
    handle.set_valign(gtk::Align::Fill);
    split
        .bind_property("collapsed", &handle, "visible")
        .invert_boolean()
        .sync_create()
        .build();
    overlay.add_overlay(&handle);
    // The overlay owns the handle, the handle's controllers the divider.
    divider.refresh();
    overlay
}

/// A divider for a split made of two boxes: returns the handle to append
/// between `side` and the page. `apply` is given each width (set the side's
/// width request there); `available` is the split's width. The handle shows
/// when `side` does.
pub(crate) fn inline(
    spec: &'static Spec,
    side: &impl IsA<gtk::Widget>,
    available: impl Fn() -> i32 + 'static,
    apply: impl Fn(i32) + 'static,
) -> gtk::Box {
    let (_divider, handle) = Divider::new(spec, false, available, apply);
    side.bind_property("visible", &handle, "visible")
        .sync_create()
        .build();
    handle
}

/// Debug e2e (`split KEY ACTION`): presses Left, Right, Home, End or Return
/// on the divider named `key` (shift-Right and shift-Left for the big step),
/// or shows it hovered (`hover`) or focused (`focus`), for a shot.
#[cfg(debug_assertions)]
pub(crate) fn debug(root: &gtk::Widget, key: &str, action: &str) {
    fn find(widget: &gtk::Widget, key: &str) -> Option<gtk::Widget> {
        if widget.has_css_class("dl-split-handle") && widget.widget_name() == key {
            return Some(widget.clone());
        }
        let mut child = widget.first_child();
        while let Some(next) = child {
            if let Some(found) = find(&next, key) {
                return Some(found);
            }
            child = next.next_sibling();
        }
        None
    }
    let Some(handle) = find(root, key) else {
        return;
    };
    match action {
        "hover" => handle.set_state_flags(gtk::StateFlags::PRELIGHT, false),
        "focus" => {
            handle.grab_focus();
        }
        _ => {
            use gtk::gdk::Key;
            let (pressed, shift) = match action {
                "left" => (Key::Left, false),
                "right" => (Key::Right, false),
                "shift-left" => (Key::Left, true),
                "shift-right" => (Key::Right, true),
                "home" => (Key::Home, false),
                "end" => (Key::End, false),
                _ => (Key::Return, false),
            };
            let state = if shift {
                gtk::gdk::ModifierType::SHIFT_MASK
            } else {
                gtk::gdk::ModifierType::empty()
            };
            for controller in handle.observe_controllers().into_iter().flatten() {
                if let Ok(keys) = controller.downcast::<gtk::EventControllerKey>() {
                    let _ = keys.emit_by_name::<bool>("key-pressed", &[&pressed, &0u32, &state]);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
