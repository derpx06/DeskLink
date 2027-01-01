//! The phone's pointer and keys, typed into Windows with `SendInput`.
//!
//! Windows drops input for a window that runs as administrator and for the lock and permission screens. The first is
//! silent, so the phone is told of it (`InputInjector::blocked`); the second is an error.

use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{POINT, RECT};
use windows_sys::Win32::System::Shutdown::LockWorkStation;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetForegroundWindow, GetSystemMetrics, GetWindowThreadProcessId,
    SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, WHEEL_DELTA,
};

/// One wheel click in the phone's smooth-scroll units (as on Linux).
const SCROLL_STEP: f64 = 10.0;

pub(super) struct Input {
    /// Which of Ctrl, Alt and the Windows key the phone holds: with one down a letter is a shortcut's key, not text.
    held: Cell<u8>,
    scroll_rest: Cell<(f64, f64)>,
    /// What we pressed and have not let go of. Nothing else is ever let go: the person at the computer may be holding it.
    down: RefCell<Vec<Down>>,
    /// Keys we let go of a moment ago.
    lifted: RefCell<Vec<(VIRTUAL_KEY, Instant)>>,
}

/// One key or button that is down because we pressed it.
#[derive(Clone, Copy)]
struct Down {
    /// As the device names it: whether it is a key, and its keysym or button.
    name: (bool, i32),
    /// The key it went down as: with Ctrl let go first, a letter would come up as text and the key stay down. 0: as text.
    code: VIRTUAL_KEY,
    /// Shift was pressed around it, for a character that needs it.
    shift: bool,
}

/// Windows may take a moment to say that a key is up again.
const LIFTED_FOR: Duration = Duration::from_millis(500);

fn send(events: &[INPUT]) -> Result<(), String> {
    // SAFETY: a slice of plain structs and their size.
    let sent = unsafe {
        SendInput(
            events.len() as u32,
            events.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        )
    };
    if sent as usize == events.len() {
        Ok(())
    } else {
        Err(super::last_error("Windows did not take the device's input"))
    }
}

fn mouse(dx: i32, dy: i32, data: i32, flags: MOUSE_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: data as u32,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn key(code: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: code,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// `pixel` of a desktop that starts at `origin` and is `size` long, in `SendInput`'s 0..=65535. The middle of the
/// pixel, so the system's own rounding lands on it.
fn absolute(pixel: i32, origin: i32, size: i32) -> i32 {
    let size = i64::from(size.max(1));
    let from = (i64::from(pixel) - i64::from(origin)).clamp(0, size - 1);
    ((from * 65536 + 32768) / size) as i32
}

/// A key that is not a character, by the name (X keysym) the phone's keys are translated to.
fn special(keysym: i32) -> Option<VIRTUAL_KEY> {
    Some(match keysym {
        0xff08 => VK_BACK,
        0xff09 => VK_TAB,
        0xff0d => VK_RETURN,
        0xff14 => VK_SCROLL,
        0xff1b => VK_ESCAPE,
        0xff50 => VK_HOME,
        0xff51 => VK_LEFT,
        0xff52 => VK_UP,
        0xff53 => VK_RIGHT,
        0xff54 => VK_DOWN,
        0xff55 => VK_PRIOR,
        0xff56 => VK_NEXT,
        0xff57 => VK_END,
        0xff61 => VK_SNAPSHOT,
        0xff63 => VK_INSERT,
        0xff7f => VK_NUMLOCK,
        0xffbe..=0xffc9 => VK_F1 + (keysym - 0xffbe) as u16,
        0xffe1 => VK_SHIFT,
        0xffe3 => VK_CONTROL,
        0xffe5 => VK_CAPITAL,
        0xffe9 => VK_MENU,
        0xffeb => VK_LWIN,
        0xffff => VK_DELETE,
        _ => return None,
    })
}

const CTRL: u8 = 1;
const ALT: u8 = 2;
const WIN: u8 = 4;

/// The bit of [`Input::held`] for a key that makes a shortcut of a letter.
fn shortcut_bit(code: VIRTUAL_KEY) -> u8 {
    match code {
        VK_CONTROL => CTRL,
        VK_MENU => ALT,
        VK_LWIN => WIN,
        _ => 0,
    }
}

/// Keys on the grey block and the arrows carry the "extended" mark; without it they are the number pad's.
fn extended(code: VIRTUAL_KEY) -> bool {
    matches!(
        code,
        VK_PRIOR
            | VK_NEXT
            | VK_END
            | VK_HOME
            | VK_LEFT
            | VK_UP
            | VK_RIGHT
            | VK_DOWN
            | VK_INSERT
            | VK_DELETE
            | VK_SNAPSHOT
            | VK_NUMLOCK
            | VK_LWIN
    )
}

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
        Self {
            held: Cell::new(0),
            scroll_rest: Cell::new((0.0, 0.0)),
            down: RefCell::default(),
            lifted: RefCell::default(),
        }
    }

    /// Puts the pointer at a pixel of the whole desktop (all screens).
    pub(super) fn move_to(&self, x: i32, y: i32) -> Result<(), String> {
        // SAFETY: plain queries.
        let metric = |which| unsafe { GetSystemMetrics(which) };
        send(&[mouse(
            absolute(x, metric(SM_XVIRTUALSCREEN), metric(SM_CXVIRTUALSCREEN)),
            absolute(y, metric(SM_YVIRTUALSCREEN), metric(SM_CYVIRTUALSCREEN)),
            0,
            MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
        )])
    }

    /// Moves the pointer, inside `screen`, by whole pixels. As a place, not a nudge: Windows speeds nudges up by its
    /// own mouse settings, and the phone has already done that.
    pub(super) fn move_by(&self, dx: i32, dy: i32, screen: RECT) -> Result<(), String> {
        let mut at = POINT { x: 0, y: 0 };
        // SAFETY: a valid out pointer.
        if unsafe { GetCursorPos(&mut at) } == 0 {
            return Err(super::last_error(
                "Windows did not say where the pointer is",
            ));
        }
        self.move_to(
            (at.x + dx).clamp(screen.left, (screen.right - 1).max(screen.left)),
            (at.y + dy).clamp(screen.top, (screen.bottom - 1).max(screen.top)),
        )
    }

    /// `button` as Linux numbers them (`BTN_LEFT`…), which is what the shared code speaks.
    pub(super) fn button(&self, button: i32, pressed: bool) -> Result<(), String> {
        const XBUTTON1: i32 = 1;
        const XBUTTON2: i32 = 2;
        let (down, up, data) = match button {
            0x110 => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0),
            0x111 => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 0),
            0x112 => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0),
            0x113 => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, XBUTTON1),
            0x114 => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, XBUTTON2),
            _ => return Err(format!("This computer does not know mouse button {button}")),
        };
        // The person may have made the right button the main one: `SendInput` presses the physical one.
        // SAFETY: a plain query.
        let swapped =
            unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetSystemMetrics(SM_SWAPBUTTON) }
                != 0;
        let (down, up) = match (swapped, button) {
            (true, 0x110) => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
            (true, 0x111) => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
            _ => (down, up),
        };
        let name = (false, button);
        if !pressed && self.pressed(name).is_none() {
            return Ok(());
        }
        send(&[mouse(0, 0, data, if pressed { down } else { up })])?;
        if pressed {
            self.went_down(name, 0, false);
        } else {
            self.down.borrow_mut().retain(|one| one.name != name);
        }
        Ok(())
    }

    fn pressed(&self, name: (bool, i32)) -> Option<Down> {
        self.down
            .borrow()
            .iter()
            .find(|one| one.name == name)
            .copied()
    }

    pub(super) fn scroll(&self, dx: f64, dy: f64) -> Result<(), String> {
        let (x, x_rest) = wheel(self.scroll_rest.get().0 + dx);
        let (y, y_rest) = wheel(self.scroll_rest.get().1 + dy);
        self.scroll_rest.set((x_rest, y_rest));
        let mut events = Vec::with_capacity(2);
        if y != 0 {
            // Windows counts away from the person, the phone towards.
            events.push(mouse(0, 0, -y, MOUSEEVENTF_WHEEL));
        }
        if x != 0 {
            events.push(mouse(0, 0, x, MOUSEEVENTF_HWHEEL));
        }
        if events.is_empty() {
            return Ok(());
        }
        send(&events)
    }

    pub(super) fn scroll_ended(&self) {
        self.scroll_rest.set((0.0, 0.0));
    }

    pub(super) fn keysym(&self, keysym: i32, pressed: bool) -> Result<(), String> {
        if let Some(code) = special(keysym) {
            let bit = shortcut_bit(code);
            self.held.set(if pressed {
                self.held.get() | bit
            } else {
                self.held.get() & !bit
            });
            // From a program Windows takes neither this nor the next one as keys.
            if code == VK_DELETE && self.held.get() == CTRL | ALT {
                return if pressed {
                    super::ctrl_alt_del()
                } else {
                    Ok(())
                };
            }
            return if pressed {
                self.press(keysym, code, false)
            } else {
                self.release(keysym)
            };
        }
        if !pressed {
            return self.release(keysym);
        }
        if self.held.get() == WIN && matches!(u8::try_from(keysym), Ok(b'l' | b'L')) {
            // Any other key between: the Windows key alone would open Start as it is let go.
            self.code(VK_CONTROL, 0)
                .and(self.code(VK_CONTROL, KEYEVENTF_KEYUP))?;
            // SAFETY: no arguments; it only asks for the lock screen.
            return match unsafe { LockWorkStation() } {
                0 => Err(super::last_error("Windows did not lock this computer")),
                _ => Ok(()),
            };
        }
        let Some(character) = character(keysym) else {
            return Err(format!(
                "{} {keysym:#x}",
                crate::device_links::webrtc::desktop_session::NO_KEY_TYPES
            ));
        };
        if self.held.get() != 0 {
            let mut units = [0u16; 2];
            if let [unit] = *character.encode_utf16(&mut units) {
                // SAFETY: a plain query of that layout.
                let found = unsafe { VkKeyScanExW(unit, layout()) };
                if let Some((code, shift)) = shortcut_key(character, found) {
                    return self.press(keysym, code, shift);
                }
            }
        }
        // As text: right in every layout and language, whatever keys it has.
        self.text(character, 0)?;
        self.went_down((true, keysym), 0, false);
        Ok(())
    }

    fn text(&self, character: char, up: KEYBD_EVENT_FLAGS) -> Result<(), String> {
        let mut units = [0u16; 2];
        let events: Vec<INPUT> = character
            .encode_utf16(&mut units)
            .iter()
            .map(|unit| key(0, *unit, KEYEVENTF_UNICODE | up))
            .collect();
        send(&events)
    }

    fn went_down(&self, name: (bool, i32), code: VIRTUAL_KEY, shift: bool) {
        let mut down = self.down.borrow_mut();
        down.retain(|one| one.name != name);
        down.push(Down { name, code, shift });
    }

    /// Whether the person at the computer holds this key: it is down, and not because of us.
    fn is_theirs(&self, code: VIRTUAL_KEY) -> bool {
        let ours = |one: &Down| one.code == code || (one.shift && code == VK_SHIFT);
        self.lifted
            .borrow_mut()
            .retain(|(_, at)| at.elapsed() < LIFTED_FOR);
        !self.down.borrow().iter().any(ours)
            && !self.lifted.borrow().iter().any(|(key, _)| *key == code)
            // SAFETY: a plain query.
            && unsafe { GetAsyncKeyState(i32::from(code)) } < 0
    }

    fn press(&self, keysym: i32, code: VIRTUAL_KEY, shift: bool) -> Result<(), String> {
        let name = (true, keysym);
        // As it went down the first time, should it repeat.
        let code = match self.pressed(name) {
            Some(one) if one.code != 0 => return self.code(one.code, 0),
            _ => code,
        };
        let theirs = self.is_theirs(code);
        let held = |code: VIRTUAL_KEY| self.down.borrow().iter().any(|one| one.code == code);
        let shift = shift && !held(VK_SHIFT) && !self.is_theirs(VK_SHIFT);
        if shift {
            self.code(VK_SHIFT, 0)?;
        }
        if let Err(error) = self.code(code, 0) {
            if shift {
                let _ = self.code(VK_SHIFT, KEYEVENTF_KEYUP);
            }
            return Err(error);
        }
        if !theirs {
            self.went_down(name, code, shift);
        } else if shift {
            self.code(VK_SHIFT, KEYEVENTF_KEYUP)?;
        }
        Ok(())
    }

    fn release(&self, keysym: i32) -> Result<(), String> {
        let name = (true, keysym);
        let Some(one) = self.pressed(name) else {
            return Ok(());
        };
        if one.code != 0 {
            self.code(one.code, KEYEVENTF_KEYUP)?;
            self.lifted.borrow_mut().push((one.code, Instant::now()));
            if one.shift {
                self.code(VK_SHIFT, KEYEVENTF_KEYUP)?;
                self.lifted.borrow_mut().push((VK_SHIFT, Instant::now()));
            }
        } else if let Some(character) = character(keysym) {
            self.text(character, KEYEVENTF_KEYUP)?;
        }
        self.down.borrow_mut().retain(|one| one.name != name);
        Ok(())
    }

    fn code(&self, code: VIRTUAL_KEY, up: KEYBD_EVENT_FLAGS) -> Result<(), String> {
        // Programs that read the scan code (games, remote desktops, terminals) need it too.
        // SAFETY: a plain query.
        let scan = unsafe { MapVirtualKeyExW(u32::from(code), MAPVK_VK_TO_VSC, layout()) } as u16;
        let grey = if extended(code) {
            KEYEVENTF_EXTENDEDKEY
        } else {
            0
        };
        send(&[key(code, scan, up | grey)])
    }
}

impl Drop for Input {
    /// The last chance for what Windows did not take before.
    fn drop(&mut self) {
        for one in self.down.take().iter().rev() {
            self.down.borrow_mut().push(*one);
            let _ = match one.name {
                (true, keysym) => self.release(keysym),
                (false, button) => self.button(button, false),
            };
        }
    }
}

/// The keyboard layout of the window in front, which is where the keys go. Each window has its own.
fn layout() -> HKL {
    // SAFETY: plain queries; without a window it is our own.
    unsafe {
        GetKeyboardLayout(GetWindowThreadProcessId(
            GetForegroundWindow(),
            std::ptr::null_mut(),
        ))
    }
}

/// The key that `character` is in a shortcut, and whether Shift belongs to it: `/` is Shift+7 on a German keyboard.
/// `found` is what `VkKeyScanEx` says: the key, and above it what must be held (1 Shift, 2 Ctrl, 4 Alt).
fn shortcut_key(character: char, found: i16) -> Option<(VIRTUAL_KEY, bool)> {
    let (code, holds) = (found as u16 & 0xff, found as u16 >> 8);
    match holds {
        // Ctrl+C is meant, whichever way the letter was typed; and Ctrl+1 where digits need Shift.
        _ if found != -1 && holds <= 1 && character.is_alphanumeric() => Some((code, false)),
        0 => Some((code, false)),
        1 => Some((code, true)),
        // Russian, Greek and others have no key for it, but every keyboard has the place shortcuts go by.
        _ if character.is_ascii_alphanumeric() => {
            Some((character.to_ascii_uppercase() as u16, false))
        }
        // Behind AltGr: with Ctrl it would be another shortcut (Ctrl+Q for @).
        _ => None,
    }
}

const SM_SWAPBUTTON: i32 = 23;

/// Wheel units for a scroll of `total`, and what is left over: Windows takes parts of a click, but only whole units.
fn wheel(total: f64) -> (i32, f64) {
    let unit = SCROLL_STEP / f64::from(WHEEL_DELTA);
    let units = (total / unit).trunc();
    (units as i32, total - units * unit)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What Windows does with the number: `position * size / 65536`.
    fn landed(value: i32, origin: i32, size: i32) -> i32 {
        origin + ((i64::from(value) * i64::from(size)) >> 16) as i32
    }

    #[test]
    fn every_pixel_of_every_screen_is_reached_exactly() {
        for (origin, size) in [
            (0, 1366),
            (0, 1920),
            (-1920, 4480),
            (-2560, 6400),
            (0, 7680),
        ] {
            for pixel in origin..origin + size {
                assert_eq!(landed(absolute(pixel, origin, size), origin, size), pixel);
            }
        }
        assert_eq!(landed(absolute(99_999, 0, 1920), 0, 1920), 1919);
    }

    #[test]
    fn a_slow_scroll_adds_up_and_a_click_is_a_click() {
        assert_eq!(wheel(10.0).0, 120);
        let (mut rest, mut moved) = (0.0, 0);
        for _ in 0..100 {
            let (units, left) = wheel(rest + 0.1);
            (rest, moved) = (left, moved + units);
        }
        assert!((119..=120).contains(&moved), "{moved}");
    }

    #[test]
    fn a_shortcut_is_the_key_of_the_layout_in_front() {
        let key = |code: u16, holds: u16| (holds << 8 | code) as i16;
        assert_eq!(shortcut_key('c', key(0x43, 0)), Some((0x43, false)));
        assert_eq!(shortcut_key('C', key(0x43, 1)), Some((0x43, false)));
        assert_eq!(shortcut_key('1', key(0x31, 1)), Some((0x31, false)));
        assert_eq!(shortcut_key('/', key(0x37, 1)), Some((0x37, true)));
        assert_eq!(shortcut_key('@', key(0x51, 6)), None);
        assert_eq!(shortcut_key('c', -1), Some((0x43, false)));
        assert_eq!(shortcut_key('é', -1), None);
    }

    #[test]
    fn what_we_did_not_press_is_not_let_go() {
        let input = Input::new();
        // Nothing is sent for either, so this is safe on a computer in use.
        assert!(input.keysym(0xffe3, false).is_ok() && input.button(0x110, false).is_ok());
        assert!(input.keysym('a' as i32, false).is_ok());
        assert!(input.down.borrow().is_empty());
        input.went_down((true, 'c' as i32), 0x43, false);
        input.went_down((true, 'c' as i32), 0x43, false);
        assert_eq!(input.down.take().len(), 1);
    }

    #[test]
    fn characters_and_keys_are_told_apart() {
        assert_eq!(character('a' as i32), Some('a'));
        assert_eq!(character(0xe9), Some('é'));
        assert_eq!(character(0x0100_0928), Some('न'));
        assert_eq!(character(0xff0d), None);
        assert_eq!(special(0xffc9), Some(VK_F12));
        assert_eq!(special('a' as i32), None);
        assert!(extended(VK_LEFT) && !extended(VK_RETURN));
    }
}
