//! Opening this computer's screen for a phone on Windows. Windows asks nobody, so DeskLink does: a share starts only
//! after the person at this computer pressed Allow for that phone.

use std::cell::{Cell, RefCell};

use gst::prelude::*;
use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
};
use windows_sys::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;

use super::input::Input;
use crate::core::media::ScreenSource;
use crate::device_links::webrtc::coordinator::{
    approved_here, start_capture_retrying, Opened, Opening,
};
use crate::device_links::webrtc::desktop_session::{DesktopSession, PortalStream, LOCKED_HERE};
use crate::device_links::webrtc::screen::Held;
use crate::device_links::webrtc::PeerBackend;

/// The element that shows the phone's picture: it draws into a swap chain the window displays.
pub(crate) const PICTURE_SINK: &str = "d3d12swapchainsink";

/// The swap chain `sink` draws into, which the window puts in its own picture. It lives as long as the stream.
pub(crate) fn picture_of(sink: &gst::Element) -> Option<usize> {
    let chain = sink.property::<gst::glib::Pointer>("swapchain") as usize;
    (chain != 0).then_some(chain)
}

/// The window's picture is now this many real pixels.
pub(crate) fn resize_picture(sink: &gst::Element, width: u32, height: u32) {
    sink.emit_by_name::<()>("resize", &[&width.max(1), &height.max(1)]);
}

/// It comes with GStreamer here.
pub(crate) fn register_picture_sink() {}

/// Nothing outlives DeskLink here.
pub(crate) fn clear_dead_screens() {}

pub(super) const NO_EXTEND: &str =
    "DeskLink for Windows cannot make your device a second display yet. Mirror the screen instead.";
const NO_SCREEN: &str = "Windows reports no screen to share";

/// One monitor: Windows' handle for it and where it lies on the whole desktop, in real pixels.
#[derive(Clone, Copy)]
struct Screen {
    handle: usize,
    area: RECT,
    primary: bool,
}

impl Screen {
    fn stream(&self, number: usize) -> PortalStream {
        PortalStream {
            node_id: number as u32 + 1,
            width: self.area.right - self.area.left,
            height: self.area.bottom - self.area.top,
            pipewire_serial: None,
        }
    }
}

/// Every monitor, the main one first.
fn screens() -> Vec<Screen> {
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

/// A share's picture source, ready to link.
pub(crate) struct Frames {
    pub(crate) element: gst::Element,
    pub(crate) held: Held,
    pub(crate) pinned: Option<(i32, i32)>,
}

/// The monitor to read; `None` is the main one.
pub(crate) struct DesktopSource(Option<usize>);

impl TryFrom<ScreenSource> for DesktopSource {
    type Error = String;

    fn try_from(source: ScreenSource) -> Result<Self, String> {
        match source {
            ScreenSource::WholeScreen => Ok(Self(None)),
            ScreenSource::Approved { handle, .. } => handle
                .downcast::<usize>()
                .map(|monitor| Self(Some(*monitor)))
                .map_err(|_| "The screen stream was not opened by this backend".to_string()),
        }
    }
}

impl DesktopSource {
    pub(crate) fn open(self) -> Result<Frames, String> {
        let mut source = gst::ElementFactory::make("d3d11screencapturesrc")
            .property("show-cursor", true)
            .property("do-timestamp", true);
        if let Some(monitor) = self.0 {
            source = source.property("monitor-handle", monitor as u64);
        }
        let element = source.build().map_err(|error| {
            format!("DeskLink screen capture needs GStreamer d3d11screencapturesrc: {error}")
        })?;
        Ok(Frames {
            element,
            held: None,
            pinned: None,
        })
    }
}

/// Where a share's frames come from: the monitor being shown.
pub(crate) struct CaptureFrom;

impl CaptureFrom {
    pub(crate) fn source(
        &self,
        stream: PortalStream,
        extend: Option<(i32, i32)>,
    ) -> Result<ScreenSource, String> {
        if extend.is_some() {
            return Err(NO_EXTEND.into());
        }
        // Read anew: a handle does not survive a monitor being unplugged or its resolution changing.
        let screen = *screens()
            .get(stream.node_id.saturating_sub(1) as usize)
            .ok_or(NO_SCREEN)?;
        Ok(ScreenSource::approved(
            screen.handle,
            stream.node_id,
            None,
            None,
        ))
    }
}

/// This computer's screens under the phone's hand.
struct WindowsDesktop {
    screens: RefCell<Vec<Screen>>,
    shown: Cell<usize>,
    input: Input,
    /// Parts of a pixel a slow finger has moved.
    motion_rest: Cell<(f64, f64)>,
}

impl WindowsDesktop {
    fn open() -> Result<Self, String> {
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

    fn screen(&self) -> Screen {
        let screens = self.screens.borrow();
        screens[self.shown.get().min(screens.len() - 1)]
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
            stream.node_id = Opened::SCREENS_CHANGED;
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

/// Opens the screen `opening` asks for, asking the person at this computer first unless they allowed this phone before.
pub(crate) fn open_screen(opening: &Opening) -> Result<Opened, String> {
    let Opening {
        device_id,
        id,
        cancel,
        peer,
        request,
        ..
    } = *opening;
    if request.extend.is_some() {
        return Err(NO_EXTEND.into());
    }
    // Nobody can press Allow under the lock screen, and Windows lets nothing capture it.
    if crate::desktop_env::locked() {
        return Err(LOCKED_HERE.into());
    }
    approved_here(device_id, false, cancel)?;
    let desk = WindowsDesktop::open()?;
    let screen = desk.screen().stream(0);
    // Right after a display change or a wake-up Windows refuses to duplicate the screen for a moment.
    start_capture_retrying(cancel, std::thread::sleep, |attempt| {
        let start = if attempt == 1 {
            <dyn PeerBackend>::start_desktop_screen_capture
        } else {
            <dyn PeerBackend>::retry_desktop_screen_capture
        };
        start(
            &**peer,
            id,
            CaptureFrom.source(screen, None)?,
            screen.width,
            screen.height,
            request,
        )
    })?;
    Ok(Opened {
        portal: Box::new(desk),
        width: screen.width,
        height: screen.height,
        can_control: true,
        from: CaptureFrom,
        shown: Default::default(),
    })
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
            assert_eq!(desk.active().node_id, Opened::SCREENS_CHANGED);
        }
    }

    #[test]
    fn a_second_display_is_refused_with_a_reason() {
        let stream = PortalStream {
            node_id: 1,
            width: 1,
            height: 1,
            pipewire_serial: None,
        };
        assert_eq!(
            CaptureFrom
                .source(stream, Some((1080, 2400)))
                .err()
                .as_deref(),
            Some(NO_EXTEND)
        );
    }
}
