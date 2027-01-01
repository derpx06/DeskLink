//! Knowing that a text field has the focus, so the phone brings its keyboard up, as for its own fields.
//!
//! Only a tap brings it up, so the focused element is looked at just after one, and then for as long as the keyboard is
//! up. At other times no program is asked anything.

use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use windows::core::{Interface, Result};
use windows::Win32::Foundation::POINT;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetGUIThreadInfo, GUITHREADINFO};

/// A page opened by the tap may take this long to focus its field.
const AFTER_TAP: Duration = Duration::from_millis(1500);
const LOOK_AGAIN: Duration = Duration::from_millis(120);
/// How often it is looked at while the keyboard is up.
const WHILE_UP: Duration = Duration::from_millis(350);
/// A keyboard that went down while the person typed (Enter opened the next page of a form) comes back for a field
/// focused within this.
const BACK_WITHIN: Duration = Duration::from_secs(10);
/// A program that hangs is not waited for longer.
const PATIENCE_MS: u32 = 700;

/// Watches until dropped.
pub(crate) struct TextFocusWatcher(Sender<(i32, i32)>);

impl TextFocusWatcher {
    /// Calls `on_change(true)` when a tap went into a text field, `on_change(false)` when that loses the focus.
    pub(crate) fn start(on_change: impl Fn(bool) + Send + 'static) -> Self {
        let (taps, tapped) = channel::<(i32, i32)>();
        std::thread::spawn(move || {
            crate::guard("text focus", (), || {
                let eyes = match Eyes::open() {
                    Ok(eyes) => eyes,
                    Err(error) => {
                        eprintln!("[DeskLink] Text fields cannot be recognised: {error}");
                        return;
                    }
                };
                let mut keyboard = Keyboard::default();
                // What has the focus already. It also has browsers describe their pages before the first tap.
                keyboard.look(eyes.focused(), Instant::now());
                loop {
                    let tap = match keyboard.wait(Instant::now()) {
                        Some(wait) => tapped.recv_timeout(wait),
                        None => tapped.recv().map_err(|_| RecvTimeoutError::Disconnected),
                    };
                    match tap {
                        Ok(at) => keyboard.tap(at, Instant::now()),
                        Err(RecvTimeoutError::Timeout) => {
                            if let Some(up) = keyboard.look(eyes.focused(), Instant::now()) {
                                debug_log!("[DeskLink] Text focus: keyboard {up}");
                                on_change(up);
                            }
                        }
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                }
            })
        });
        Self(taps)
    }

    /// The tap was made with the pointer, which is still there.
    pub(crate) fn clicked(&self, _spot: (f64, f64)) {
        let mut at = POINT::default();
        // SAFETY: a valid out pointer.
        if unsafe { GetCursorPos(&mut at) }.is_ok() {
            let _ = self.0.send((at.x, at.y));
        }
    }
}

pub(crate) fn hold_accessibility(_holder: &str, _wanted: bool) {}

/// Windows needs no program started again for this.
pub(crate) fn take_restart_hint() -> bool {
    false
}

/// What has the focus.
#[derive(Clone, Debug, Default, PartialEq)]
struct Focused {
    typing: bool,
    id: Vec<i32>,
    /// Left, top, right, bottom on the screen.
    place: (i32, i32, i32, i32),
    /// The search of the Start menu takes the focus by itself whenever the menu opens.
    start_menu: bool,
}

impl Focused {
    fn holds(&self, (x, y): (i32, i32)) -> bool {
        let (left, top, right, bottom) = self.place;
        (left..right).contains(&x) && (top..bottom).contains(&y)
    }
}

/// Whether the phone's keyboard should be up: only ever raised by a tap in a text field, or one that focused it.
#[derive(Default)]
struct Keyboard {
    up: bool,
    tap: Option<((i32, i32), Instant)>,
    lost: Option<Instant>,
    /// Looks in a row that found no text field: a menu that opens for a moment is no reason to go down.
    misses: u32,
    last: Vec<i32>,
}

impl Keyboard {
    fn tap(&mut self, at: (i32, i32), now: Instant) {
        self.tap = Some((at, now));
        self.lost = None;
        self.misses = 0;
    }

    /// How long until the next look; `None` when there is nothing to look for.
    fn wait(&self, now: Instant) -> Option<Duration> {
        if self.tap.is_some() {
            return Some(LOOK_AGAIN);
        }
        let back = self.lost.is_some_and(|lost| now - lost < BACK_WITHIN);
        (self.up || back).then_some(WHILE_UP)
    }

    /// What the phone is told, if anything. `None` is a program that did not answer.
    fn look(&mut self, seen: Option<Focused>, now: Instant) -> Option<bool> {
        let tap = self.tap;
        let late = tap.is_some_and(|(_, at)| now - at >= AFTER_TAP);
        if late {
            self.tap = None;
        }
        let seen = seen?;
        if let Some((at, _)) = tap {
            let moved = seen.id != self.last && !seen.start_menu;
            if seen.typing && (seen.holds(at) || moved) {
                self.tap = None;
                self.last = seen.id;
                self.up = true;
                return Some(true);
            }
            if late {
                self.last = seen.id;
            }
            if late && self.up && !seen.typing {
                self.up = false;
                return Some(false);
            }
            return None;
        }
        self.last = seen.id;
        if seen.typing {
            self.misses = 0;
            let back = self
                .lost
                .take()
                .is_some_and(|lost| now - lost < BACK_WITHIN);
            return (back && !std::mem::replace(&mut self.up, true)).then_some(true);
        }
        self.misses += 1;
        if self.up && self.misses >= 2 {
            self.up = false;
            self.lost = Some(now);
            return Some(false);
        }
        None
    }
}

/// UI Automation, which every kind of Windows program answers to.
struct Eyes(IUIAutomation);

impl Eyes {
    fn open() -> Result<Self> {
        // SAFETY: plain COM calls on a thread of our own, which ends with the watch.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            let eyes: IUIAutomation2 =
                CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
            eyes.SetConnectionTimeout(PATIENCE_MS)?;
            eyes.SetTransactionTimeout(PATIENCE_MS)?;
            Ok(Self(eyes.cast()?))
        }
    }

    fn focused(&self) -> Option<Focused> {
        // SAFETY: plain COM calls; Windows' own objects are released with their owners here.
        unsafe {
            let element = self.0.GetFocusedElement().ok()?;
            let kind = element.CurrentControlType().ok()?;
            let class = element.CurrentClassName().map(|name| name.to_string());
            let place = element.CurrentBoundingRectangle().unwrap_or_default();
            let id = element
                .GetRuntimeId()
                .map(|id| numbers(id))
                .unwrap_or_default();
            let typing = typing(&element, kind, &class.unwrap_or_default());
            let seen = Focused {
                typing,
                id,
                place: (place.left, place.top, place.right, place.bottom),
                start_menu: element
                    .CurrentProcessId()
                    .is_ok_and(|id| in_start_menu(id as u32)),
            };
            Some(seen)
        }
    }
}

/// An array of numbers from UI Automation, which is then let go.
unsafe fn numbers(array: *mut windows::Win32::System::Com::SAFEARRAY) -> Vec<i32> {
    use windows::Win32::System::Ole::{SafeArrayDestroy, SafeArrayGetElement, SafeArrayGetUBound};
    let mut found = Vec::new();
    for at in 0..=SafeArrayGetUBound(array, 1).unwrap_or(-1) {
        let mut number = 0i32;
        if SafeArrayGetElement(array, &at, (&raw mut number).cast()).is_ok() {
            found.push(number);
        }
    }
    let _ = SafeArrayDestroy(array);
    found
}

/// Whether what is typed goes into `element`.
unsafe fn typing(element: &IUIAutomationElement, kind: UIA_CONTROLTYPE_ID, class: &str) -> bool {
    if !element.CurrentIsEnabled().is_ok_and(|on| on.as_bool()) {
        return false;
    }
    // Terminals say "text" or "document" of themselves and never that they can be written in.
    if ["TermControl", "ConsoleWindowClass", "mintty"].contains(&class) {
        return true;
    }
    let value: Option<IUIAutomationValuePattern> =
        element.GetCurrentPatternAs(UIA_ValuePatternId).ok();
    let fixed = value
        .and_then(|value| value.CurrentIsReadOnly().ok())
        .map(|fixed| fixed.as_bool());
    if kind == UIA_EditControlTypeId {
        return fixed != Some(true);
    }
    // A page of a browser is a text too, one to read.
    let text: Option<IUIAutomationTextPattern> =
        element.GetCurrentPatternAs(UIA_TextPatternId).ok();
    let Some(text) = text else {
        // An old program with a field of its own making: it shows a caret at least.
        let plain = [
            UIA_PaneControlTypeId,
            UIA_WindowControlTypeId,
            UIA_CustomControlTypeId,
        ];
        return plain.contains(&kind) && caret();
    };
    if let Some(fixed) = fixed {
        return !fixed;
    }
    text.DocumentRange()
        .and_then(|range| range.GetAttributeValue(UIA_IsReadOnlyAttributeId))
        .ok()
        .and_then(|fixed| bool::try_from(&fixed).ok())
        .is_some_and(|fixed| !fixed)
}

fn caret() -> bool {
    let mut about = GUITHREADINFO {
        cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: a valid out pointer that says its size. Thread 0 is the one in front.
    unsafe { GetGUIThreadInfo(0, &mut about) }.is_ok() && !about.hwndCaret.is_invalid()
}

fn in_start_menu(process: u32) -> bool {
    super::terminal::process_file(process as i32).is_some_and(|program| {
        program.file_stem().is_some_and(|name| {
            [
                "SearchHost",
                "SearchApp",
                "SearchUI",
                "StartMenuExperienceHost",
            ]
            .iter()
            .any(|known| name.eq_ignore_ascii_case(known))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(id: i32, typing: bool, place: (i32, i32, i32, i32)) -> Option<Focused> {
        Some(Focused {
            typing,
            id: vec![id],
            place,
            start_menu: false,
        })
    }

    const FIELD: (i32, i32, i32, i32) = (100, 100, 300, 130);
    const ELSEWHERE: (i32, i32) = (900, 900);

    #[test]
    fn a_tap_in_a_field_brings_the_keyboard_up_every_time() {
        let now = Instant::now();
        let mut keyboard = Keyboard::default();
        assert_eq!(
            keyboard.look(seen(1, true, FIELD), now),
            None,
            "nobody tapped"
        );
        assert_eq!(keyboard.wait(now), None, "and nobody is asked again");
        for _ in 0..2 {
            // The second time the phone may have put its keyboard away itself.
            keyboard.tap((150, 110), now);
            assert_eq!(keyboard.look(seen(1, true, FIELD), now), Some(true));
        }
    }

    #[test]
    fn a_tap_beside_the_field_that_keeps_the_focus_does_not() {
        let now = Instant::now();
        let mut keyboard = Keyboard::default();
        keyboard.look(seen(1, true, FIELD), now);
        keyboard.tap(ELSEWHERE, now);
        assert_eq!(keyboard.look(seen(1, true, FIELD), now), None);
        assert_eq!(keyboard.look(seen(1, true, FIELD), now + AFTER_TAP), None);
        assert_eq!(keyboard.wait(now + AFTER_TAP), None);
    }

    #[test]
    fn a_tap_that_opens_a_field_elsewhere_does_but_not_the_start_menu() {
        let now = Instant::now();
        let mut keyboard = Keyboard::default();
        keyboard.look(seen(1, false, FIELD), now);
        // A new tab: its address is focused a moment later.
        keyboard.tap(ELSEWHERE, now);
        assert_eq!(keyboard.look(seen(1, false, FIELD), now), None);
        let soon = now + Duration::from_millis(600);
        assert_eq!(keyboard.look(None, soon), None, "a program that is busy");
        assert_eq!(keyboard.look(seen(2, true, FIELD), soon), Some(true));

        let start = |mut focused: Option<Focused>| {
            focused.as_mut().unwrap().start_menu = true;
            focused
        };
        let mut keyboard = Keyboard::default();
        keyboard.tap(ELSEWHERE, now);
        assert_eq!(keyboard.look(start(seen(3, true, FIELD)), now), None);
        keyboard.tap((150, 110), now);
        assert_eq!(keyboard.look(start(seen(3, true, FIELD)), now), Some(true));
    }

    #[test]
    fn it_goes_down_with_the_field_and_comes_back_for_the_next_one() {
        let now = Instant::now();
        let mut keyboard = Keyboard::default();
        keyboard.tap((150, 110), now);
        assert_eq!(keyboard.look(seen(1, true, FIELD), now), Some(true));
        assert_eq!(
            keyboard.look(seen(9, false, FIELD), now),
            None,
            "one look is chance"
        );
        assert_eq!(keyboard.look(seen(1, true, FIELD), now), None);
        assert_eq!(keyboard.look(seen(9, false, FIELD), now), None);
        assert_eq!(keyboard.look(seen(9, false, FIELD), now), Some(false));
        assert_eq!(
            keyboard.look(seen(2, true, FIELD), now),
            Some(true),
            "the next page"
        );
        // After a tap elsewhere it stays down.
        keyboard.tap(ELSEWHERE, now);
        assert_eq!(keyboard.look(seen(9, false, FIELD), now), None);
        let later = now + AFTER_TAP;
        assert_eq!(keyboard.look(seen(9, false, FIELD), later), Some(false));
        assert_eq!(keyboard.wait(later), None);
    }
}
