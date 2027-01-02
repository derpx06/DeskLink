//! Opening this computer's screen for a phone on Windows. Windows asks nobody, so DeskLink does: a share starts only
//! after the person at this computer pressed Allow for that phone.

use std::sync::atomic::{AtomicBool, Ordering};

use gst::prelude::*;
use windows::core::{IUnknown, Interface};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};

use super::screens::{screens, WindowsDesktop, NO_SCREEN};
use crate::core::media::ScreenSource;
use crate::device_links::webrtc::coordinator::{
    approved_here, start_capture_retrying, Opened, Opening,
};
use crate::device_links::webrtc::desktop_session::{
    plain_portal_error, PortalStream, CAPTURE_FAILED, LOCKED_HERE,
};
use crate::device_links::webrtc::screen::Held;
use crate::device_links::webrtc::PeerBackend;
use crate::platform::Platform;

/// The element that shows the phone's picture: it draws into a swap chain the window displays.
pub(crate) const PICTURE_SINK: &str = "d3d12swapchainsink";

/// The swap chain `sink` draws into, which the window puts in its own picture. It comes with a reference the window gives
/// back: the stream may end while the window still takes it.
pub(crate) fn picture_of(sink: &gst::Element) -> Option<usize> {
    let chain = sink.property::<gst::glib::Pointer>("swapchain") as usize;
    let raw = chain as *mut std::ffi::c_void;
    // SAFETY: the sink holds its swap chain while it is asked here, so it is alive to be counted once more.
    unsafe { IUnknown::from_raw_borrowed(&raw) }.map(|chain| chain.clone().into_raw() as usize)
}

/// The window's picture is now this many real pixels.
pub(crate) fn resize_picture(sink: &gst::Element, width: u32, height: u32) {
    sink.emit_by_name::<()>("resize", &[&width.max(1), &height.max(1)]);
}

pub(crate) use super::power::on_time;

/// It comes with GStreamer here.
pub(crate) fn register_picture_sink() {}

/// Nothing outlives DeskLink here.
pub(crate) fn clear_dead_screens() {}

pub(super) const NO_EXTEND: &str =
    "DeskLink for Windows cannot make your device a second display yet. Mirror the screen instead.";

/// A share's picture source, ready to link.
pub(crate) struct Frames {
    pub(crate) element: gst::Element,
    pub(crate) held: Held,
    pub(crate) pinned: Option<(i32, i32)>,
}

pub(crate) enum DesktopSource {
    /// The monitor to read; `None` is the main one.
    Monitor(Option<usize>),
    /// Windows' own screen in front of it, as the helper sees it for this device (`control`).
    Secure(String),
}

/// Read the screen the other way (Windows Graphics Capture): Desktop Duplication, the quicker one, would not start.
/// GStreamer changes over by itself only when Windows calls that one unsupported, not when too many programs use it.
static OTHER_WAY: AtomicBool = AtomicBool::new(false);

/// How many times Desktop Duplication is tried first: right after a wake-up it often needs a moment.
const FIRST_WAY_TRIES: u32 = 2;

/// Neither way worked. The usual cause a person can do something about.
const NO_WAY: &str = "The computer could not start sharing its screen. If it has two graphics chips: open Settings there, \
     then System, Display, Graphics, add DeskLink, choose Power saving in its options and restart DeskLink.";

/// What the person is told when the share did not start.
fn why_not(error: String, locked: bool) -> String {
    if !locked && plain_portal_error(&error) == CAPTURE_FAILED {
        eprintln!("[DeskLink] The screen could not be read either way: {error}");
        return NO_WAY.into();
    }
    error
}

/// The mark of [`DesktopSource::Secure`] on its way through the shared code.
struct ByHelper(String);

impl TryFrom<ScreenSource> for DesktopSource {
    type Error = String;

    fn try_from(source: ScreenSource) -> Result<Self, String> {
        match source {
            ScreenSource::WholeScreen => Ok(Self::Monitor(None)),
            ScreenSource::Approved { handle, .. } => match handle.downcast::<ByHelper>() {
                Ok(helper) => Ok(Self::Secure(helper.0)),
                Err(handle) => handle
                    .downcast::<usize>()
                    .map(|monitor| Self::Monitor(Some(*monitor)))
                    .map_err(|_| "The screen stream was not opened by this backend".to_string()),
            },
        }
    }
}

/// Whether the main screen is drawn by a graphics chip. A virtual machine often has none, nor a computer whose driver is
/// missing: Windows' own stand-in is then the first and only one.
fn graphics_chip() -> bool {
    /// Microsoft's "Basic Render Driver".
    const STAND_IN: (u32, u32) = (0x1414, 0x8c);
    // SAFETY: plain COM calls; the objects are released here.
    let first = unsafe {
        CreateDXGIFactory1::<IDXGIFactory1>()
            .and_then(|factory| factory.EnumAdapters1(0))
            .and_then(|adapter| adapter.GetDesc1())
    };
    first.is_ok_and(|first| (first.VendorId, first.DeviceId) != STAND_IN)
}

impl DesktopSource {
    pub(crate) fn open(self) -> Result<Frames, String> {
        let lit = super::power::display_on("Showing this screen on your device")
            .inspect_err(|error| eprintln!("[DeskLink] {error}"))
            .ok();
        let lit = (lit, on_time());
        let monitor = match self {
            Self::Secure(device) => {
                let (element, held) = super::control::pictures(&device)?;
                return Ok(Frames {
                    element,
                    held: Some(Box::new((held, lit))),
                    pinned: None,
                });
            }
            Self::Monitor(monitor) => monitor,
        };
        if !graphics_chip() {
            crate::device_links::webrtc::screen::no_graphics_chip();
        }
        let mut source = gst::ElementFactory::make("d3d11screencapturesrc")
            .property("show-cursor", true)
            .property("do-timestamp", true);
        if let Some(monitor) = monitor {
            source = source.property("monitor-handle", monitor as u64);
        }
        let element = source.build().map_err(|error| {
            format!("DeskLink screen capture needs GStreamer d3d11screencapturesrc: {error}")
        })?;
        // Not there on a Windows that has no such capture (before 10 1903).
        if OTHER_WAY.load(Ordering::Acquire) && element.has_property("capture-api", None) {
            element.set_property_from_str("capture-api", "wgc");
        }
        Ok(Frames {
            element,
            held: Some(Box::new(lit)),
            pinned: None,
        })
    }
}

/// Where a share's frames come from: the monitor being shown, for this device.
pub(crate) struct CaptureFrom(String);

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
        let helper = Platform::current().full_control;
        if helper.is_some_and(|helper| helper.secure(&self.0) == Some(true)) {
            let by_helper = ByHelper(self.0.clone());
            return Ok(ScreenSource::approved(
                by_helper,
                stream.node_id,
                None,
                None,
            ));
        }
        Ok(ScreenSource::approved(
            screen.handle,
            stream.node_id,
            None,
            None,
        ))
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
    // Turned on for this device with an administrator's approval: nobody needs to be here, and the lock screen opens too.
    let full = Platform::current()
        .full_control
        .filter(|helper| helper.allowed(device_id));
    if crate::desktop_env::locked()
        && !(full.as_ref()).is_some_and(|helper| helper.secure(device_id).is_some())
    {
        // Nobody can press Allow under the lock screen, and Windows lets nothing of ours capture it.
        return Err(LOCKED_HERE.into());
    }
    if full.is_none() {
        approved_here(device_id, false, cancel)?;
    }
    let from = CaptureFrom(device_id.to_string());
    let desk = WindowsDesktop::open()?;
    let screen = desk.screen().stream(0);
    // Right after a display change or a wake-up Windows refuses to duplicate the screen for a moment.
    OTHER_WAY.store(false, Ordering::Release);
    start_capture_retrying(cancel, std::thread::sleep, |attempt| {
        if attempt > FIRST_WAY_TRIES {
            OTHER_WAY.store(true, Ordering::Release);
        }
        let start = if attempt == 1 {
            <dyn PeerBackend>::start_desktop_screen_capture
        } else {
            <dyn PeerBackend>::retry_desktop_screen_capture
        };
        start(
            &**peer,
            id,
            from.source(screen, None)?,
            screen.width,
            screen.height,
            request,
        )
    })
    .map_err(|error| why_not(error, crate::desktop_env::locked()))?;
    Ok(Opened {
        portal: Box::new(desk),
        width: screen.width,
        height: screen.height,
        can_control: true,
        from,
        shown: Default::default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_display_is_refused_with_a_reason() {
        let stream = PortalStream {
            node_id: 1,
            width: 1,
            height: 1,
            pipewire_serial: None,
        };
        assert_eq!(
            CaptureFrom(String::new())
                .source(stream, Some((1080, 2400)))
                .err()
                .as_deref(),
            Some(NO_EXTEND)
        );
    }

    #[test]
    fn a_screen_that_cannot_be_read_is_told_with_what_to_do() {
        let failed = || "Failed to sync state with parent".to_string();
        assert_eq!(why_not(failed(), false), NO_WAY);
        // Not turned into the plain words again on its way to the device.
        assert_eq!(plain_portal_error(NO_WAY), NO_WAY);
        assert_eq!(why_not(failed(), true), failed(), "it waits for the lock");
        assert_eq!(why_not(NO_SCREEN.into(), false), NO_SCREEN);
    }

    /// Meanwhile `powercfg /requests`, as administrator, names this program under DISPLAY, and no longer afterwards.
    #[test]
    #[ignore = "by hand: ask Windows who keeps the display on"]
    fn the_display_stays_on_while_it_is_shared() {
        gst::init().unwrap();
        let frames = DesktopSource::Monitor(None).open().unwrap();
        std::thread::sleep(std::time::Duration::from_secs(12));
        drop(frames);
        std::thread::sleep(std::time::Duration::from_secs(12));
    }
}
