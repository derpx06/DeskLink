//! The phone's pointer and keys, typed into Windows with `SendInput`.
//!
//! Windows drops input for a window that runs as administrator and for the lock and permission screens. The first is
//! silent, so the phone is told of it (`InputInjector::blocked`); the second is an error.

use std::cell::Cell;

use windows_sys::Win32::Foundation::{POINT, RECT};
use windows_sys::Win32::System::Shutdown::LockWorkStation;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
    SM_YVIRTUALSCREEN, WHEEL_DELTA,
};

/// One wheel click in the phone's smooth-scroll units (as on Linux).
const SCROLL_STEP: f64 = 10.0;

pub(super) struct Input {
    /// Which of Ctrl, Alt and the Windows key the phone holds: with one down a letter is a shortcut's key, not text.
    held: Cell<u8>,
    scroll_rest: Cell<(f64, f64)>,
}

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
        send(&[mouse(0, 0, data, if pressed { down } else { up })])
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
        let up = if pressed { 0 } else { KEYEVENTF_KEYUP };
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
            return self.code(code, up);
        }
        if self.held.get() == WIN && matches!(u8::try_from(keysym), Ok(b'l' | b'L')) {
            if !pressed {
                return Ok(());
            }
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
                // SAFETY: a plain query of the current layout.
                let found = unsafe { VkKeyScanW(unit) };
                if found != -1 {
                    return self.code((found & 0xff) as u16, up);
                }
                // Russian, Greek and others have no key for it, but every keyboard has the place shortcuts go by.
                if character.is_ascii_alphanumeric() {
                    return self.code(character.to_ascii_uppercase() as u16, up);
                }
            }
        }
        // As text: right in every layout and language, whatever keys it has.
        let mut units = [0u16; 2];
        let events: Vec<INPUT> = character
            .encode_utf16(&mut units)
            .iter()
            .map(|unit| key(0, *unit, KEYEVENTF_UNICODE | up))
            .collect();
        send(&events)
    }

    fn code(&self, code: VIRTUAL_KEY, up: KEYBD_EVENT_FLAGS) -> Result<(), String> {
        // Programs that read the scan code (games, remote desktops, terminals) need it too.
        // SAFETY: a plain query.
        let scan = unsafe { MapVirtualKeyW(u32::from(code), MAPVK_VK_TO_VSC) } as u16;
        let grey = if extended(code) {
            KEYEVENTF_EXTENDEDKEY
        } else {
            0
        };
        send(&[key(code, scan, up | grey)])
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
