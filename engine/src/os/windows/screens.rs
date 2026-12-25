//! This computer's monitors under the phone's hand: where each lies, and a tap or a key put there. The helper for full
//! control (`control/`) compiles this file too, so a tap lands on the same place whichever of the two presses it.

use std::cell::{Cell, RefCell};

use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
};
use windows_sys::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;

use super::input::Input;
use crate::device_links::webrtc::desktop_session::{DesktopSession, PortalStream};

pub(super) const NO_SCREEN: &str = "Windows reports no screen to share";

/// One monitor: Windows' handle for it and where it lies on the whole desktop, in real pixels.
#[derive(Clone, Copy)]
pub(super) struct Screen {
    pub(super) handle: usize,
    pub(super) area: RECT,
    primary: bool,
}

impl Screen {
    pub(super) fn stream(&self, number: usize) -> PortalStream {
        PortalStream {
            node_id: number as u32 + 1,
            width: self.area.right - self.area.left,
            height: self.area.bottom - self.area.top,
            pipewire_serial: None,
        }
    }
}

/// Every monitor, the main one first.
pub(super) fn screens() -> Vec<Screen> {
    unsafe extern "system" fn found(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut info) != 0 {
            (*(list as *mut Vec<Screen>)).push(Screen {
                handle: monitor as usize,
                area: info.rcMonitor,
                primary: info.dwFlags & MONITORINFOF_PRIMARY != 0,
            });
        }
        1
    }
    let mut list: Vec<Screen> = Vec::new();
    // SAFETY: the callback runs inside this call only, with the pointer given here.
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(found),
            std::ptr::from_mut(&mut list) as LPARAM,
        )
    };
    list.sort_by_key(|screen| (!screen.primary, screen.area.left, screen.area.top));
    list
}

/// Every monitor's place on the desktop, in real pixels.
pub(crate) fn areas() -> Vec<RECT> {
    screens().iter().map(|screen| screen.area).collect()
}

/// Whether two lists of monitors lie the same. Their handles do not count: Windows may give the same one a new handle.
fn same_places(a: &[RECT], b: &[RECT]) -> bool {
    let place = |area: &RECT| (area.left, area.top, area.right, area.bottom);
    a.iter().map(place).eq(b.iter().map(place))
}

/// This computer's screens under the phone's hand.
pub(super) struct WindowsDesktop {
    screens: RefCell<Vec<Screen>>,
    shown: Cell<usize>,
    input: Input,
    /// Parts of a pixel a slow finger has moved.
    motion_rest: Cell<(f64, f64)>,
}

impl WindowsDesktop {
    pub(super) fn open() -> Result<Self, String> {
        let screens = screens();
        if screens.is_empty() {
            return Err(NO_SCREEN.into());
        }
        Ok(Self {
            screens: RefCell::new(screens),
            shown: Cell::new(0),
            input: Input::new(),
            motion_rest: Cell::new((0.0, 0.0)),
        })
    }

    pub(super) fn screen(&self) -> Screen {
        let screens = self.screens.borrow();
        screens[self.shown.get().min(screens.len() - 1)]
    }

    /// Shows the monitor of this number, as [`screens`] has them now.
    #[allow(dead_code)]
    pub(super) fn show(&self, number: usize) {
        let now = screens();
        if !now.is_empty() {
            self.shown.set(number.min(now.len() - 1));
            *self.screens.borrow_mut() = now;
        }
    }

    /// Whether the monitors are not the ones this was opened with, so that the picture's size and the place of a tap
    /// are wrong. No monitor at all is a moment (a screen waking up), not a change.
    fn changed(&self) -> bool {
        let now = areas();
        let known: Vec<RECT> = self.screens.borrow().iter().map(|one| one.area).collect();
        !now.is_empty() && !same_places(&now, &known)
    }
}

impl DesktopSession for WindowsDesktop {
    fn active(&self) -> PortalStream {
        let mut stream = self.screen().stream(self.shown.get());
        if self.changed() {
            stream.node_id = PortalStream::SCREENS_CHANGED;
        }
        stream
    }

    fn stream_count(&self) -> usize {
        self.screens.borrow().len()
    }

    fn next_stream(&self) -> PortalStream {
        let now = screens();
        if !now.is_empty() {
            *self.screens.borrow_mut() = now;
        }
        self.shown.set((self.shown.get() + 1) % self.stream_count());
        self.active()
    }

    fn knows_active_pixels(&self) -> bool {
        true
    }

    fn set_active_pixels(&self, _: (i32, i32)) {}

    fn is_session_closed(&self) -> bool {
        false
    }

    fn pointer_motion(&self, dx: f64, dy: f64) -> Result<(), String> {
        let rest = self.motion_rest.get();
        let (x, y) = (rest.0 + dx, rest.1 + dy);
        self.motion_rest.set((x.fract(), y.fract()));
        self.input
            .move_by(x.trunc() as i32, y.trunc() as i32, self.screen().area)
    }

    fn pointer_motion_absolute(&self, x: f64, y: f64) -> Result<(), String> {
        let area = self.screen().area;
        let place = |at: f64, from: i32, to: i32| {
            (from + at.round() as i32).clamp(from, (to - 1).max(from))
        };
        self.input.move_to(
            place(x, area.left, area.right),
            place(y, area.top, area.bottom),
        )
    }

    fn pointer_button(&self, button: i32, pressed: bool) -> Result<(), String> {
        self.input.button(button, pressed)
    }

    fn pointer_axis(&self, dx: f64, dy: f64, finish: bool) -> Result<(), String> {
        let scrolled = self.input.scroll(dx, dy);
        if finish {
            self.input.scroll_ended();
        }
        scrolled
    }

    fn keyboard_keysym(&self, keysym: i32, pressed: bool) -> Result<(), String> {
        self.input.keysym(keysym, pressed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_main_screen_comes_first_and_has_a_size() {
        let found = screens();
        assert!(found.first().is_none_or(|screen| screen.primary));
        assert!(found
            .iter()
            .enumerate()
            .all(|(n, screen)| screen.stream(n).width > 0 && screen.stream(n).height > 0));
    }

    #[test]
    fn a_monitor_that_went_or_moved_is_a_change() {
        let at = |left, right| RECT {
            left,
            top: 0,
            right,
            bottom: 1080,
        };
        let two = [at(0, 1920), at(1920, 3840)];
        assert!(same_places(&two, &two));
        assert!(!same_places(&two, &two[..1]));
        assert!(!same_places(&two, &[at(0, 1920), at(-1920, 0)]));

        let desk = WindowsDesktop {
            screens: RefCell::new(screens()),
            shown: Cell::new(0),
            input: Input::new(),
            motion_rest: Cell::new((0.0, 0.0)),
        };
        assert!(!desk.changed());
        // One more than there is: it was unplugged.
        desk.screens.borrow_mut().push(Screen {
            handle: 0,
            area: at(90_000, 91_920),
            primary: false,
        });
        if !screens().is_empty() {
            assert_eq!(desk.active().node_id, PortalStream::SCREENS_CHANGED);
        }
    }
}
