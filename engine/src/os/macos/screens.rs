//! This Mac's displays under the phone's hand: where each lies, and a tap or a key put there.
//!
//! A display has two sizes. The picture is in real pixels; macOS places the pointer in points, of which a Retina display
//! has half as many or fewer.

use std::cell::{Cell, RefCell};

use objc2_core_foundation::CGRect;
use objc2_core_graphics::{
    CGDirectDisplayID, CGDisplayBounds, CGDisplayCopyDisplayMode, CGDisplayMode, CGError,
    CGGetActiveDisplayList, CGMainDisplayID,
};

use super::capture::stopped_by_person;
use super::input::{inside, Input};
use crate::device_links::webrtc::desktop_session::{DesktopSession, PortalStream};

pub(super) const NO_SCREEN: &str = "macOS reports no screen to share";

/// One display: macOS' number for it, where it lies on the whole desktop in points, and its size in real pixels.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Screen {
    pub(super) id: CGDirectDisplayID,
    pub(super) area: CGRect,
    pub(super) pixels: (i32, i32),
}

impl Screen {
    pub(super) fn stream(&self, number: usize) -> PortalStream {
        PortalStream {
            node_id: number as u32 + 1,
            width: self.pixels.0,
            height: self.pixels.1,
            pipewire_serial: None,
        }
    }

    /// Points for one real pixel, across and down.
    fn scale(&self) -> (f64, f64) {
        (
            self.area.size.width / f64::from(self.pixels.0.max(1)),
            self.area.size.height / f64::from(self.pixels.1.max(1)),
        )
    }
}

/// Every display, the main one first.
pub(super) fn screens() -> Vec<Screen> {
    let (mut ids, mut count) = ([0 as CGDirectDisplayID; 32], 0u32);
    // SAFETY: an array and its length, and a valid place for the count.
    let asked = unsafe { CGGetActiveDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut count) };
    if asked != CGError::Success {
        return Vec::new();
    }
    let main = CGMainDisplayID();
    let mut found: Vec<Screen> = ids[..(count as usize).min(ids.len())]
        .iter()
        .map(|id| {
            let area = CGDisplayBounds(*id);
            let mode = CGDisplayCopyDisplayMode(*id);
            let real = |pixels: usize, points: f64| match pixels {
                0 => points as i32,
                pixels => pixels as i32,
            };
            Screen {
                id: *id,
                area,
                pixels: (
                    real(CGDisplayMode::pixel_width(mode.as_deref()), area.size.width),
                    real(
                        CGDisplayMode::pixel_height(mode.as_deref()),
                        area.size.height,
                    ),
                ),
            }
        })
        .filter(|screen| screen.pixels.0 > 0 && screen.pixels.1 > 0)
        .collect();
    let place = |screen: &Screen| (screen.area.origin.x as i64, screen.area.origin.y as i64);
    found.sort_by_key(|screen| (screen.id != main, place(screen)));
    found
}

/// Every display's place on the desktop, in points.
pub(crate) fn areas() -> Vec<CGRect> {
    screens().iter().map(|screen| screen.area).collect()
}

/// This Mac's screens under the phone's hand.
pub(super) struct MacDesktop {
    screens: RefCell<Vec<Screen>>,
    shown: Cell<usize>,
    input: Input,
    /// How often the person had stopped a capture in macOS' own menu when this began.
    stopped: u64,
}

impl MacDesktop {
    pub(super) fn open() -> Result<Self, String> {
        let screens = screens();
        if screens.is_empty() {
            return Err(NO_SCREEN.into());
        }
        Ok(Self {
            screens: RefCell::new(screens),
            shown: Cell::new(0),
            input: Input::new(),
            stopped: stopped_by_person(),
        })
    }

    pub(super) fn screen(&self) -> Screen {
        let screens = self.screens.borrow();
        screens[self.shown.get().min(screens.len() - 1)]
    }

    /// Whether the displays are not the ones this was opened with, so that the picture's size and the place of a tap
    /// are wrong. No display at all is a moment (a screen waking up), not a change.
    fn changed(&self) -> bool {
        let now = screens();
        !now.is_empty() && now != *self.screens.borrow()
    }
}

impl DesktopSession for MacDesktop {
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

    /// "Stop Sharing" in the menu bar ends it; else the capture would only be started once more.
    fn is_session_closed(&self) -> bool {
        self.stopped != stopped_by_person()
    }

    /// The phone's own pointer speed, in points: the same distance on every display, Retina or not.
    fn pointer_motion(&self, dx: f64, dy: f64) -> Result<(), String> {
        self.input.move_by(dx, dy, self.screen().area)
    }

    fn pointer_motion_absolute(&self, x: f64, y: f64) -> Result<(), String> {
        let screen = self.screen();
        let (across, down) = screen.scale();
        self.input.move_to(inside(
            screen.area,
            screen.area.origin.x + x * across,
            screen.area.origin.y + y * down,
        ))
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
    use objc2_core_foundation::{CGPoint, CGSize};

    fn at(x: f64, points: (f64, f64), pixels: (i32, i32)) -> Screen {
        Screen {
            id: 0,
            area: CGRect::new(
                CGPoint { x, y: 0.0 },
                CGSize {
                    width: points.0,
                    height: points.1,
                },
            ),
            pixels,
        }
    }

    #[test]
    fn a_pixel_of_a_retina_picture_is_part_of_a_point() {
        let retina = at(0.0, (1512.0, 982.0), (3024, 1964));
        assert_eq!(retina.scale(), (0.5, 0.5));
        assert_eq!(at(0.0, (1920.0, 1080.0), (1920, 1080)).scale(), (1.0, 1.0));
        assert_eq!(retina.stream(0).width, 3024);
    }

    #[test]
    fn every_display_found_has_a_size() {
        assert!(screens()
            .iter()
            .all(|screen| screen.pixels.0 > 0 && screen.area.size.width > 0.0));
    }

    #[test]
    fn a_display_that_went_is_a_change() {
        let desk = MacDesktop {
            screens: RefCell::new(screens()),
            shown: Cell::new(0),
            input: Input::new(),
            stopped: stopped_by_person(),
        };
        assert!(!desk.changed());
        desk.screens
            .borrow_mut()
            .push(at(90_000.0, (100.0, 100.0), (100, 100)));
        if !screens().is_empty() {
            assert_eq!(desk.active().node_id, PortalStream::SCREENS_CHANGED);
        }
    }
}
