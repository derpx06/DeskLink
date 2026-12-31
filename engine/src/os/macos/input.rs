//! The phone's pointer and keys, posted as events of this Mac's own.
//!
//! macOS drops them without a word while DeskLink may not control the computer (Accessibility), so that is looked at
//! before each and said.

use std::cell::Cell;
use std::time::{Duration, Instant};

use objc2_app_kit::NSEvent;
use objc2_core_foundation::{CFRetained, CGPoint, CGRect};
use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventTapLocation,
    CGEventType, CGMouseButton, CGScrollEventUnit,
};

use super::{layout, permissions};

/// Marks what DeskLink itself posts, so that Glide does not take it for the person's hand.
const OURS: i64 = 0x4465_736b;

const MAY_NOT: &str =
    "The Mac does not let DeskLink move the pointer or type yet. At the Mac, open System Settings, Privacy & Security, \
     Accessibility, and turn on DeskLink.";

/// Points for one of the phone's smooth-scroll units: ten of them are a click of a wheel, about three lines.
// ponytail: chosen to match the feel on Windows; tune it with a phone and a real Mac side by side.
const SCROLL_POINTS: f64 = 4.0;

pub(super) struct Input {
    held: Cell<u64>,
    /// The mouse button that is down, for a drag.
    pressed: Cell<Option<Button>>,
    clicks: Cell<Clicks>,
    /// Where the pointer was put last: macOS says so a moment later only.
    put: Cell<Option<(CGPoint, Instant)>>,
    scroll_rest: Cell<(f64, f64)>,
}

/// The last press of a button, to know a double click.
#[derive(Clone, Copy)]
struct Clicks {
    button: u32,
    at: Option<Instant>,
    place: (f64, f64),
    count: i64,
}

impl Clicks {
    /// The same after a press now: macOS leaves counting to whoever posts the event.
    fn pressed(self, button: u32, place: (f64, f64), now: Instant, within: Duration) -> Self {
        let near = |a: f64, b: f64| (a - b).abs() <= 5.0;
        let again = self.button == button
            && self.at.is_some_and(|at| now.duration_since(at) <= within)
            && near(self.place.0, place.0)
            && near(self.place.1, place.1);
        Self {
            button,
            at: Some(now),
            place,
            count: if again { self.count + 1 } else { 1 },
        }
    }
}

/// A mouse button, and the events macOS has for it.
#[derive(Clone, Copy)]
struct Button {
    number: u32,
    down: CGEventType,
    up: CGEventType,
    drag: CGEventType,
}

/// `button` as Linux numbers them (`BTN_LEFT`…), which is what the shared code speaks.
fn button(button: i32) -> Option<Button> {
    let number = u32::try_from(button.checked_sub(0x110)?)
        .ok()
        .filter(|number| *number < 5)?;
    let (down, up, drag) = match number {
        0 => (
            CGEventType::LeftMouseDown,
            CGEventType::LeftMouseUp,
            CGEventType::LeftMouseDragged,
        ),
        1 => (
            CGEventType::RightMouseDown,
            CGEventType::RightMouseUp,
            CGEventType::RightMouseDragged,
        ),
        _ => (
            CGEventType::OtherMouseDown,
            CGEventType::OtherMouseUp,
            CGEventType::OtherMouseDragged,
        ),
    };
    Some(Button {
        number,
        down,
        up,
        drag,
    })
}

fn source() -> Option<CFRetained<CGEventSource>> {
    let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState)?;
    CGEventSource::set_user_data(Some(&source), OURS);
    // The person's own mouse keeps working right after a movement of ours.
    CGEventSource::set_local_events_suppression_interval(Some(&source), 0.0);
    Some(source)
}

fn allowed() -> Result<(), String> {
    if permissions::may_control() {
        Ok(())
    } else {
        Err(MAY_NOT.into())
    }
}

fn post(event: Option<CFRetained<CGEvent>>) -> Result<(), String> {
    let event = event.ok_or("macOS did not take the device's input")?;
    CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&event));
    Ok(())
}

/// Whether DeskLink posted `event`.
pub(crate) fn is_ours(event: &CGEvent) -> bool {
    CGEvent::integer_value_field(Some(event), CGEventField::EventSourceUserData) == OURS
}

/// A key that is not a character, by the name (X keysym) the phone's keys are translated to.
fn special(keysym: i32) -> Option<u16> {
    const FUNCTION_KEYS: [u16; 12] = [122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111];
    Some(match keysym {
        0xff08 => 51,
        0xff09 => 48,
        0xff0d => 36,
        0xff1b => 53,
        0xff50 => 115,
        0xff51 => 123,
        0xff52 => 126,
        0xff53 => 124,
        0xff54 => 125,
        0xff55 => 116,
        0xff56 => 121,
        0xff57 => 119,
        0xff63 => 114,
        0xffbe..=0xffc9 => FUNCTION_KEYS[(keysym - 0xffbe) as usize],
        0xffe1 => 56,
        0xffe3 => 59,
        0xffe5 => 57,
        0xffe9 => 58,
        0xffeb => 55,
        0xffff => 117,
        _ => return None,
    })
}

const CAPS_LOCK: u16 = 57;

/// The mark a held key leaves on every event after it.
fn modifier(code: u16) -> CGEventFlags {
    match code {
        56 => CGEventFlags::MaskShift,
        59 => CGEventFlags::MaskControl,
        58 => CGEventFlags::MaskAlternate,
        55 => CGEventFlags::MaskCommand,
        _ => CGEventFlags::empty(),
    }
}

/// With one of these held a letter is a shortcut's key, not text.
const SHORTCUT: CGEventFlags = CGEventFlags::MaskControl
    .union(CGEventFlags::MaskAlternate)
    .union(CGEventFlags::MaskCommand);

/// The character of a keysym: Latin-1 as it is, the rest as `0x01000000 + code point`.
fn character(keysym: i32) -> Option<char> {
    match keysym {
        0x20..=0x7e | 0xa0..=0xff => char::from_u32(keysym as u32),
        0x0100_0100..=0x0110_ffff => char::from_u32(keysym as u32 - 0x0100_0000),
        _ => None,
    }
}

impl Input {
    pub(super) fn new() -> Self {
        layout::start();
        Self {
            held: Cell::new(0),
            pressed: Cell::new(None),
            clicks: Cell::new(Clicks {
                button: 0,
                at: None,
                place: (0.0, 0.0),
                count: 0,
            }),
            put: Cell::new(None),
            scroll_rest: Cell::new((0.0, 0.0)),
        }
    }

    fn held(&self) -> CGEventFlags {
        CGEventFlags::from_bits_retain(self.held.get())
    }

    fn pointer(&self) -> CGPoint {
        match self.put.get() {
            Some((place, at)) if at.elapsed() < Duration::from_millis(100) => place,
            _ => CGEvent::location(CGEvent::new(None).as_deref()),
        }
    }

    /// Puts the pointer at a place of the whole desktop, in points.
    pub(super) fn move_to(&self, place: CGPoint) -> Result<(), String> {
        allowed()?;
        // With a button down macOS wants a drag, or windows and selections do not follow.
        let (kind, number) = match self.pressed.get() {
            Some(button) => (button.drag, button.number),
            None => (CGEventType::MouseMoved, 0),
        };
        let from = self.pointer();
        let event =
            CGEvent::new_mouse_event(source().as_deref(), kind, place, CGMouseButton(number));
        if let Some(event) = event.as_deref() {
            CGEvent::set_flags(Some(event), self.held());
            // Games and 3D programs read how far it moved, not where it is.
            for (field, by) in [
                (CGEventField::MouseEventDeltaX, place.x - from.x),
                (CGEventField::MouseEventDeltaY, place.y - from.y),
            ] {
                CGEvent::set_integer_value_field(Some(event), field, by.round() as i64);
            }
        }
        post(event)?;
        self.put.set(Some((place, Instant::now())));
        Ok(())
    }

    /// Moves the pointer, inside `screen`, by points.
    pub(super) fn move_by(&self, dx: f64, dy: f64, screen: CGRect) -> Result<(), String> {
        let from = self.pointer();
        self.move_to(inside(screen, from.x + dx, from.y + dy))
    }

    pub(super) fn button(&self, which: i32, pressed: bool) -> Result<(), String> {
        allowed()?;
        let button = button(which)
            .ok_or_else(|| format!("This computer does not know mouse button {which}"))?;
        let place = self.pointer();
        if pressed {
            let within = Duration::from_secs_f64(NSEvent::doubleClickInterval().clamp(0.1, 5.0));
            let clicks = self.clicks.get();
            self.clicks.set(clicks.pressed(
                button.number,
                (place.x, place.y),
                Instant::now(),
                within,
            ));
        }
        self.pressed.set(pressed.then_some(button));
        let kind = if pressed { button.down } else { button.up };
        let event = CGEvent::new_mouse_event(
            source().as_deref(),
            kind,
            place,
            CGMouseButton(button.number),
        );
        if let Some(event) = event.as_deref() {
            CGEvent::set_flags(Some(event), self.held());
            CGEvent::set_integer_value_field(
                Some(event),
                CGEventField::MouseEventClickState,
                self.clicks.get().count,
            );
        }
        post(event)
    }

    pub(super) fn scroll(&self, dx: f64, dy: f64) -> Result<(), String> {
        let rest = self.scroll_rest.get();
        let (x, y) = (rest.0 + dx * SCROLL_POINTS, rest.1 + dy * SCROLL_POINTS);
        self.scroll_rest.set((x.fract(), y.fract()));
        let (x, y) = (x.trunc() as i32, y.trunc() as i32);
        if (x, y) == (0, 0) {
            return Ok(());
        }
        allowed()?;
        // macOS counts towards the start of the page, the phone towards its end.
        let event = CGEvent::new_scroll_wheel_event2(
            source().as_deref(),
            CGScrollEventUnit::Pixel,
            2,
            -y,
            -x,
            0,
        );
        CGEvent::set_flags(event.as_deref(), self.held());
        post(event)
    }

    pub(super) fn scroll_ended(&self) {
        self.scroll_rest.set((0.0, 0.0));
    }

    pub(super) fn keysym(&self, keysym: i32, pressed: bool) -> Result<(), String> {
        if let Some(code) = special(keysym) {
            allowed()?;
            if code == CAPS_LOCK {
                // It is switched, not held, and macOS switches it for its own keyboard only.
                return if pressed {
                    Err(format!(
                        "{}: Caps Lock",
                        crate::device_links::webrtc::desktop_session::NO_KEY_TYPES
                    ))
                } else {
                    Ok(())
                };
            }
            let mark = modifier(code).bits();
            self.held.set(if pressed {
                self.held.get() | mark
            } else {
                self.held.get() & !mark
            });
            return post(self.key(code, pressed));
        }
        let Some(character) = character(keysym) else {
            return Err(format!(
                "{} {keysym:#x}",
                crate::device_links::webrtc::desktop_session::NO_KEY_TYPES
            ));
        };
        allowed()?;
        let code = layout::key_for(character);
        if self.held().intersects(SHORTCUT) {
            if let Some(code) = code {
                return post(self.key(code, pressed));
            }
        }
        // As text: right in every layout and language, whatever keys it has.
        let event = self.key(code.unwrap_or(0), pressed);
        let mut units = [0u16; 2];
        let units = character.encode_utf16(&mut units);
        // SAFETY: the pointer and the length of one array.
        unsafe {
            CGEvent::keyboard_set_unicode_string(
                event.as_deref(),
                units.len() as _,
                units.as_ptr(),
            );
        }
        post(event)
    }

    fn key(&self, code: u16, pressed: bool) -> Option<CFRetained<CGEvent>> {
        let event = CGEvent::new_keyboard_event(source().as_deref(), code, pressed)?;
        // The marks that belong to the key itself (arrows, the number pad) stay.
        let others = SHORTCUT.union(CGEventFlags::MaskShift);
        let own = CGEvent::flags(Some(&event)).difference(others);
        CGEvent::set_flags(Some(&event), own.union(self.held()));
        Some(event)
    }
}

/// The place inside `area` nearest to `(x, y)`.
pub(super) fn inside(area: CGRect, x: f64, y: f64) -> CGPoint {
    let within = |at: f64, from: f64, long: f64| at.clamp(from, from + (long - 1.0).max(0.0));
    CGPoint {
        x: within(x, area.origin.x, area.size.width),
        y: within(y, area.origin.y, area.size.height),
    }
}

/// Control-Command-Q, macOS' own keys for its lock screen.
pub(super) fn press_lock_keys() -> Result<(), String> {
    let keys = Input::new();
    let (control, command) = (0xffe3, 0xffeb);
    let q = i32::from(b'q');
    let pressed = [
        keys.keysym(control, true),
        keys.keysym(command, true),
        keys.keysym(q, true),
    ]
    .into_iter()
    .collect::<Result<(), _>>();
    // Let go of whatever happened: a held Command would stay with the person.
    for key in [q, command, control] {
        let _ = keys.keysym(key, false);
    }
    pressed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn characters_and_keys_are_told_apart() {
        assert_eq!(character('a' as i32), Some('a'));
        assert_eq!(character(0x0100_0928), Some('न'));
        assert_eq!(character(0xff0d), None);
        assert_eq!(special(0xffc9), Some(111), "F12");
        assert_eq!(special('a' as i32), None);
        assert!(button(0x110).is_some_and(|button| button.number == 0));
        assert!(button(0x115).is_none() && button(0).is_none());
    }

    #[test]
    fn two_quick_presses_in_one_place_are_a_double_click() {
        let within = Duration::from_millis(500);
        let now = Instant::now();
        let none = Clicks {
            button: 0,
            at: None,
            place: (0.0, 0.0),
            count: 0,
        };
        let first = none.pressed(0, (10.0, 10.0), now, within);
        assert_eq!(first.count, 1);
        let soon = now + Duration::from_millis(200);
        assert_eq!(first.pressed(0, (12.0, 10.0), soon, within).count, 2);
        assert_eq!(first.pressed(1, (10.0, 10.0), soon, within).count, 1);
        assert_eq!(first.pressed(0, (60.0, 10.0), soon, within).count, 1);
        let late = now + Duration::from_secs(2);
        assert_eq!(first.pressed(0, (10.0, 10.0), late, within).count, 1);
    }

    #[test]
    fn the_pointer_stays_on_the_screen_it_is_on() {
        let left = CGRect::new(
            CGPoint { x: -1440.0, y: 0.0 },
            objc2_core_foundation::CGSize {
                width: 1440.0,
                height: 900.0,
            },
        );
        assert_eq!(inside(left, 50.0, 2000.0), CGPoint { x: -1.0, y: 899.0 });
        assert_eq!(inside(left, -9999.0, -5.0), CGPoint { x: -1440.0, y: 0.0 });
    }
}
