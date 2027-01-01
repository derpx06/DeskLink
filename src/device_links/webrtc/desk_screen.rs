//! Opening this computer's screen for a phone on Linux: the desktop's portal, the X11 screen itself, or an extra
//! display. The share worker (`coordinator::share_worker`) runs the share; only how the screen is opened is here, so
//! another system brings its own file with the same two names, [`CaptureFrom`] and [`open_screen`].

use std::os::fd::{AsRawFd, OwnedFd};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use gst::prelude::*;

use super::coordinator::{
    approved_here, start_capture_retrying, AwaitingApproval, Opened, Opening,
};
use super::remote_desktop_portal::{DesktopSession, RemoteDesktopPortal};
use super::PeerBackend;
use crate::core::media::ScreenSource;

/// A copy of the portal's PipeWire connection for one capture attempt.
fn dup_pipewire_fd(fd: &OwnedFd) -> Result<OwnedFd, String> {
    fd.try_clone()
        .map_err(|error| format!("Could not keep the PipeWire connection: {error}"))
}

/// Whether this share is a copy of the X11 screen: not when the device asked to be a second display.
fn copies_the_x11_screen(extend: Option<(i32, i32)>, x11: impl FnOnce() -> bool) -> bool {
    extend.is_none() && x11()
}

/// Where a share's frames come from, kept to read them again: after a stall,
/// or for the next shared screen.
pub(crate) enum CaptureFrom {
    /// The portal's PipeWire connection.
    PipeWire(OwnedFd),
    /// The whole X11 screen (a mirror without a portal).
    X11Screen,
    /// A device's own area of the X screen (`x11_extend`).
    X11Area(i32, i32, i32, i32),
    /// A device's own output on sway or Hyprland (`wlr_extend`).
    WlrOutput(String),
}

impl CaptureFrom {
    pub(crate) fn source(
        &self,
        stream: crate::device_links::webrtc::remote_desktop_portal::PortalStream,
        extend: Option<(i32, i32)>,
    ) -> Result<ScreenSource, String> {
        Ok(match self {
            Self::PipeWire(fd) => ScreenSource::approved(
                dup_pipewire_fd(fd)?,
                stream.node_id,
                stream.pipewire_serial,
                extend,
            ),
            Self::X11Screen => ScreenSource::WholeScreen,
            Self::X11Area(x, y, width, height) => ScreenSource::approved(
                crate::device_links::webrtc::x11_extend::X11Region {
                    x: *x,
                    y: *y,
                    width: *width,
                    height: *height,
                },
                0,
                None,
                None,
            ),
            Self::WlrOutput(name) => ScreenSource::approved(
                crate::device_links::webrtc::screen::wlr_capture::WlrOutputSource {
                    name: name.clone(),
                },
                0,
                None,
                None,
            ),
        })
    }
}

/// The phone as a second display (F2): a virtual monitor of `pixels`, its
/// scale set so it is readable, input through EIS. Returns what the share
/// worker needs, with the monitor's logical size (what the phone maps its
/// taps into).
fn start_extended_display(
    device_id: &str,
    id: u64,
    cancel: &std::sync::atomic::AtomicBool,
    peer: &Arc<dyn PeerBackend>,
    request: crate::device_links::webrtc::screen::ScreenRequest,
    pixels: (i32, i32),
) -> Result<Opened, String> {
    use super::virtual_display::{self, VirtualDisplay};
    use crate::device_links::webrtc::{wlr_extend, x11_extend};
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
    let wlr = wayland && wlr_extend::supported();
    // sway, Hyprland, X11: nothing asks when the screen is added, so the
    // device must already be approved for control here: at the desk
    // (Approve…) or through the portal's dialog where one exists.
    // On X11 only the desk's own approval counts, as for a mirror: a token left by a portal
    // in another session says nothing about this one.
    if wlr || !wayland {
        approved_here(device_id, wayland, cancel)?;
    }
    if !wayland {
        let extend = x11_extend::X11Extend::start(pixels)?;
        let area = extend.region();
        let from = CaptureFrom::X11Area(area.x, area.y, area.width, area.height);
        let source = from.source(extend.active(), request.extend)?;
        peer.start_desktop_screen_capture(id, source, pixels.0, pixels.1, request)?;
        return Ok(Opened {
            portal: Box::new(extend),
            width: area.width,
            height: area.height,
            can_control: true,
            from,
            shown: Default::default(),
        });
    }
    if wlr {
        let extend = wlr_extend::WlrExtend::start(pixels)?;
        let from = CaptureFrom::WlrOutput(extend.output_name().to_string());
        let source = from.source(extend.active(), request.extend)?;
        peer.start_desktop_screen_capture(id, source, pixels.0, pixels.1, request)?;
        let (width, height) = extend.logical_size();
        return Ok(Opened {
            portal: Box::new(extend),
            width,
            height,
            can_control: true,
            from,
            shown: Default::default(),
        });
    }
    // Its own remembered grant: a mirror's would select a monitor.
    let key = crate::device_links::config::extend_token_key(device_id);
    let stored = crate::device_links::config::remote_desktop_token(&key);
    let (display, source) = match VirtualDisplay::start(cancel, stored.as_deref(), pixels) {
        // Only a grant the portal could not use is forgotten: a cancel or a
        // D-Bus blip keeps it (forgetting costs another GNOME dialog).
        Err(error)
            if stored.is_some()
                && error
                    == crate::device_links::webrtc::remote_desktop_portal::NO_SCREEN_STREAM
                && !cancel.load(std::sync::atomic::Ordering::Acquire) =>
        {
            debug_log!(
                "[DeskLink] Remembered extended-display grant failed ({error}); asking again"
            );
            crate::device_links::config::set_remote_desktop_token(&key, None);
            VirtualDisplay::start(cancel, None, pixels)?
        }
        started => started?,
    };
    crate::device_links::config::set_remote_desktop_token(&key, source.token_to_remember());
    if cancel.load(std::sync::atomic::Ordering::Acquire) {
        return Err("The desktop share was cancelled".to_string());
    }
    let switch_fd = source
        .fd
        .try_clone()
        .map_err(|error| format!("Could not keep the PipeWire connection: {error}"))?;
    let before = virtual_display::connectors();
    start_capture_retrying(cancel, std::thread::sleep, |attempt| {
        let start = if attempt == 1 {
            <dyn PeerBackend>::start_desktop_screen_capture
        } else {
            <dyn PeerBackend>::retry_desktop_screen_capture
        };
        start(
            &**peer,
            id,
            ScreenSource::approved(
                dup_pipewire_fd(&source.fd)?,
                source.node_id,
                source.pipewire_serial,
                Some(pixels),
            ),
            pixels.0,
            pixels.1,
            request,
        )
    })?;
    // The monitor appears once the capture has negotiated its size.
    let scale = virtual_display::apply_scale(&before, pixels, cancel);
    let logical = virtual_display::logical_size(pixels, scale);
    display.settle(logical);
    if cancel.load(std::sync::atomic::Ordering::Acquire) {
        return Err("The desktop share was cancelled".to_string());
    }
    debug_log!(
        "[DeskLink] Extended display {}x{} px at scale {scale} ({}x{} logical) for {device_id}",
        pixels.0,
        pixels.1,
        logical.0,
        logical.1
    );
    let can_control = display.can_control();
    Ok(Opened {
        portal: Box::new(display),
        width: logical.0,
        height: logical.1,
        can_control,
        from: CaptureFrom::PipeWire(switch_fd),
        shown: Default::default(),
    })
}

/// Where a desktop share's frames come from.
pub(crate) enum DesktopSource {
    /// A portal-approved PipeWire stream.
    PipeWire {
        fd: OwnedFd,
        node_id: u32,
        serial: Option<u64>,
        /// An extended display (F2): the pixel size pinned on PipeWire,
        /// which is what creates the virtual monitor at that size.
        virtual_size: Option<(i32, i32)>,
    },
    /// The X11 root window, for desktops without a portal (`x11_desktop`).
    X11,
    /// One wlroots output read directly (an extended display on sway or
    /// Hyprland, `wlr_extend`).
    WlrOutput(String),
    /// An area of the X screen (an extended display on X11, `x11_extend`).
    X11Region(i32, i32, i32, i32),
}

/// The webrtcbin backend's reading of a neutral [`ScreenSource`]: the opaque
/// handle of an approved stream is the PipeWire file descriptor this
/// backend's capture put there.
impl TryFrom<crate::core::media::ScreenSource> for DesktopSource {
    type Error = String;

    fn try_from(source: crate::core::media::ScreenSource) -> Result<Self, String> {
        use crate::core::media::ScreenSource;
        match source {
            ScreenSource::WholeScreen => Ok(Self::X11),
            ScreenSource::Approved {
                handle,
                stream_id,
                serial,
                virtual_size,
            } => {
                let handle = match handle.downcast::<super::screen::wlr_capture::WlrOutputSource>()
                {
                    Ok(output) => return Ok(Self::WlrOutput(output.name)),
                    Err(other) => other,
                };
                let handle = match handle.downcast::<super::x11_extend::X11Region>() {
                    Ok(area) => {
                        return Ok(Self::X11Region(area.x, area.y, area.width, area.height))
                    }
                    Err(other) => other,
                };
                let fd = handle
                    .downcast::<OwnedFd>()
                    .map_err(|_| "The screen stream was not opened by this backend".to_string())?;
                Ok(Self::PipeWire {
                    fd: *fd,
                    node_id: stream_id,
                    serial,
                    virtual_size,
                })
            }
        }
    }
}

/// A share's picture source, ready to link.
pub(crate) struct Frames {
    pub(crate) element: gst::Element,
    /// PipeWire's connection: closed only once the source has stopped.
    pub(crate) held: super::screen::Held,
    /// An extended display's size, pinned on the source's caps.
    pub(crate) pinned: Option<(i32, i32)>,
}

impl DesktopSource {
    pub(crate) fn open(self) -> Result<Frames, String> {
        let plain = |element| Frames {
            element,
            held: None,
            pinned: None,
        };
        Ok(match self {
            Self::PipeWire { node_id: 0, .. } => {
                return Err(
                    "The desktop portal returned invalid screen stream metadata".to_string()
                );
            }
            Self::PipeWire {
                fd,
                node_id,
                serial,
                virtual_size,
            } => Frames {
                element: pipewire_source(&fd, node_id, serial)?,
                held: Some(Box::new(fd)),
                pinned: virtual_size,
            },
            Self::X11 => plain(x11_source()?),
            Self::X11Region(x, y, width, height) => {
                let source = x11_source()?;
                // ximagesrc's end coordinates are inclusive.
                source.set_property("startx", x.max(0) as u32);
                source.set_property("starty", y.max(0) as u32);
                source.set_property("endx", (x + width - 1).max(0) as u32);
                source.set_property("endy", (y + height - 1).max(0) as u32);
                plain(source)
            }
            Self::WlrOutput(name) => plain(super::screen::wlr_capture::wlr_output_source(&name)?),
        })
    }
}

/// The PipeWire frame source for a portal-approved stream.
pub(crate) fn pipewire_source(
    pipewire_fd: &OwnedFd,
    node_id: u32,
    pipewire_serial: Option<u64>,
) -> Result<gst::Element, String> {
    // Unnamed: a fixed name collided with the previous share's source while
    // it was still being removed, and every reopen failed to add the chain.
    let source = gst::ElementFactory::make("pipewiresrc")
        .build()
        .map_err(|error| format!("DeskLink screen capture needs GStreamer pipewiresrc: {error}"))?;
    if !source.has_property("fd", None) {
        return Err("GStreamer pipewiresrc lacks portal FD support".to_string());
    }
    source.set_property("client-name", "DeskLink");
    source.set_property("fd", pipewire_fd.as_raw_fd());
    // Portal v6 stream serials are never reused; older portals only return the
    // node id, which we pass through pipewiresrc's deprecated path.
    if let Some(serial) = pipewire_serial.filter(|_| source.has_property("target-object", None)) {
        source.set_property("target-object", serial.to_string());
    } else if source.has_property("path", None) {
        source.set_property("path", node_id.to_string());
    } else {
        return Err("GStreamer pipewiresrc cannot target a portal screen stream".to_string());
    }
    source.set_property("do-timestamp", true);
    // A compositor sends a frame only when something changes, so a static
    // desktop would produce no frames at all: nothing to encode, no keyframe to
    // answer a viewer's request with, a black picture. Re-send the last frame.
    // A still screen is resent every 200 ms, so the encoder keeps refining
    // it (top-off) rather than leaving the first, coarse version up.
    super::screen::set_if_present(&source, "keepalive-time", "200");
    Ok(source)
}

/// The X11 root window as a frame source. Damage tracking is off: it costs
/// a round trip per damaged rectangle and the encoder wants whole frames.
fn x11_source() -> Result<gst::Element, String> {
    gst::ElementFactory::make("ximagesrc")
        .property("use-damage", false)
        .property("show-pointer", true)
        .build()
        .map_err(|error| {
            format!("DeskLink screen capture on X11 needs GStreamer ximagesrc (gst-plugins-good): {error}")
        })
}

/// The phone's picture is shown through `gtk4paintablesink`, which some
/// distributions (Ubuntu 24.04) do not package. The distro's own build is
/// preferred when present; otherwise the copy compiled into DeskLink is
/// registered so the viewer works everywhere.
pub(crate) fn register_picture_sink() {
    if gst::ElementFactory::find(PICTURE_SINK).is_some() {
        return;
    }
    if let Err(error) = gstgtk4::plugin_register_static() {
        eprintln!("DeskLink could not register its bundled gtk4paintablesink: {error}");
    }
}

/// The element that shows the phone's picture.
pub(crate) const PICTURE_SINK: &str = "gtk4paintablesink";

pub(crate) struct OnTime;

/// Held while a screen is shown or shared: timers are exact here anyway (Windows needs to be asked).
pub(crate) fn on_time() -> OnTime {
    OnTime
}

/// Opens the screen `opening` asks for, asking the person at this computer first where nothing remembers their answer.
pub(crate) fn open_screen(opening: &Opening) -> Result<Opened, String> {
    let Opening {
        device_id,
        id,
        cancel,
        peer,
        request,
        token,
    } = *opening;
    // Extend has its own X11 path below (`x11_extend`): this one shows a copy of the screen.
    if copies_the_x11_screen(
        request.extend,
        crate::device_links::webrtc::x11_desktop::wanted,
    ) {
        // No portal, so no dialog here: DeskLink asks itself.
        approved_here(device_id, false, cancel)?;
        let desk = crate::device_links::webrtc::x11_desktop::X11Desktop::connect()?;
        let screen = desk.active();
        peer.start_desktop_screen_capture(
            id,
            ScreenSource::WholeScreen,
            screen.width,
            screen.height,
            request,
        )?;
        let can_control = desk.can_control();
        return Ok(Opened {
            portal: Box::new(desk),
            width: screen.width,
            height: screen.height,
            can_control,
            from: CaptureFrom::X11Screen,
            shown: Default::default(),
        });
    }
    // From here the portal may put its dialog up at this computer.
    let _awaiting = AwaitingApproval::begin(device_id, id);
    if let Some(pixels) = request.extend {
        return start_extended_display(device_id, id, cancel, peer, request, pixels);
    }
    let stored_grant = crate::device_links::config::remote_desktop_token(device_id);
    // Approved at this desk for a wlroots compositor's own input: no
    // portal grant to resume, and the approval is kept as it is.
    let desk_approved =
        stored_grant.as_deref() == Some(crate::device_links::webrtc::x11_desktop::DESK_APPROVAL);
    let stored_grant = stored_grant
        .filter(|_| !desk_approved)
        .or_else(|| token.borrow_mut().take());
    let keep = crate::device_links::config::keeps_screen_approval(device_id);
    let (portal, source) =
        match RemoteDesktopPortal::start("", cancel, stored_grant.as_deref(), keep) {
            // A remembered grant for screens that changed: forget it
            // and ask once more without it (GNOME shows its dialog).
            Err(error)
                if stored_grant.is_some()
                    && error
                        == crate::device_links::webrtc::remote_desktop_portal::NO_SCREEN_STREAM =>
            {
                debug_log!("[DeskLink] Remembered screen grant gave no screen; asking again");
                crate::device_links::config::set_remote_desktop_token(device_id, None);
                RemoteDesktopPortal::start("", cancel, None, keep)?
            }
            started => started?,
        };
    token.replace(source.token_for_this_share());
    let portal_controls = source.granted_device_types & 3 == 3;
    // wlroots: the portal only shows the screen; a phone approved at
    // this desk controls it through the compositor's virtual input.
    let wlr =
        (!portal_controls && desk_approved && crate::device_links::webrtc::wlr_input::wanted())
            .then(crate::device_links::webrtc::wlr_input::WlrInput::connect)
            .and_then(|input| input.map_err(|error| eprintln!("[DeskLink] {error}")).ok());
    if !desk_approved {
        // Tokens are single-use: keep the fresh one (if it carries control).
        crate::device_links::config::set_remote_desktop_token(
            device_id,
            source.token_to_remember(),
        );
    }
    let can_control = portal_controls || wlr.is_some();
    if cancel.load(Ordering::Acquire) {
        // Approved in the instant the share was released or replaced.
        return Err("The desktop share was cancelled".to_string());
    }
    // One PipeWire connection serves every shared screen; a copy is kept
    // for switching between them.
    let switch_fd = source
        .fd
        .try_clone()
        .map_err(|error| format!("Could not keep the PipeWire connection: {error}"))?;
    start_capture_retrying(cancel, std::thread::sleep, |attempt| {
        let start = if attempt == 1 {
            <dyn PeerBackend>::start_desktop_screen_capture
        } else {
            <dyn PeerBackend>::retry_desktop_screen_capture
        };
        start(
            &**peer,
            id,
            ScreenSource::approved(
                dup_pipewire_fd(&source.fd)?,
                source.node_id,
                source.pipewire_serial,
                None,
            ),
            source.width,
            source.height,
            request,
        )
    })?;
    let session: Box<dyn DesktopSession> = match wlr {
        Some(input) => Box::new(crate::device_links::webrtc::wlr_input::WlrDesktop {
            screen: portal,
            input,
        }),
        None => Box::new(portal),
    };
    Ok(Opened {
        portal: session,
        width: source.width,
        height: source.height,
        can_control,
        from: CaptureFrom::PipeWire(switch_fd),
        shown: Default::default(),
    })
}

/// Takes away the screen a DeskLink that died while a device was a second
/// display left on this desktop. Run once when DeskLink starts.
pub(crate) fn clear_dead_screens() {
    if std::env::var_os("WAYLAND_DISPLAY").is_some_and(|display| !display.is_empty()) {
        super::wlr_extend::clear_leftovers();
    } else {
        super::x11_extend::clear_dead();
    }
}

/// Debug builds: the real desktop-share path without a phone — GNOME portal
/// (resuming `device_id`'s remembered grant, or asking at the desktop),
/// PipeWire capture of this screen, the exact encoder chain the phone gets,
/// and one pointer nudge through the portal. Blocks for a few seconds.
#[cfg(debug_assertions)]
pub(crate) fn desktop_share_selftest(device_id: &str) -> Result<String, String> {
    use super::screen::{encoder_chain, ScreenRequest};
    gst::init().map_err(|error| error.to_string())?;
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let stored = crate::device_links::config::remote_desktop_token(device_id);
    let resumed = stored.is_some();
    let started = std::time::Instant::now();
    let (portal, source) = RemoteDesktopPortal::start(
        "",
        &cancel,
        stored.as_deref(),
        crate::device_links::config::keeps_screen_approval(device_id),
    )?;
    let consent = started.elapsed();
    crate::device_links::config::set_remote_desktop_token(device_id, source.token_to_remember());
    let remembered = source.restore_token.is_some();

    let pipeline = gst::Pipeline::new();
    let capture = pipewire_source(&source.fd, source.node_id, source.pipewire_serial)?;
    let (scale, convert, rate, filter, queue, encoder, payloader) =
        encoder_chain(source.width, source.height, ScreenRequest::FALLBACK)?;
    let sink = gst::ElementFactory::make("fakesink")
        .property("sync", false)
        .build()
        .map_err(|error| error.to_string())?;
    let system_memory = gst::ElementFactory::make("capsfilter")
        .property("caps", gst::Caps::new_empty_simple("video/x-raw"))
        .build()
        .map_err(|error| error.to_string())?;
    let chain = [
        capture,
        system_memory,
        rate,
        scale,
        convert,
        filter,
        queue,
        encoder,
        payloader.clone(),
        sink,
    ];
    pipeline
        .add_many(chain.iter())
        .map_err(|error| error.to_string())?;
    gst::Element::link_many(chain.iter()).map_err(|error| error.to_string())?;
    let packets = Arc::new(AtomicU64::new(0));
    let counter = Arc::clone(&packets);
    payloader
        .static_pad("src")
        .ok_or("payloader has no src pad")?
        .add_probe(
            gst::PadProbeType::BUFFER | gst::PadProbeType::BUFFER_LIST,
            move |_, _| {
                counter.fetch_add(1, Ordering::Relaxed);
                gst::PadProbeReturn::Ok
            },
        );
    pipeline
        .set_state(gst::State::Playing)
        .map_err(|error| format!("capture pipeline would not start: {error}"))?;
    let mut first_packet = None;
    let mut bus_error = None;
    let bus = pipeline.bus().ok_or("pipeline has no bus")?;
    while started.elapsed() < consent + std::time::Duration::from_secs(4) {
        if first_packet.is_none() && packets.load(Ordering::Relaxed) > 0 {
            first_packet = Some(started.elapsed() - consent);
        }
        if let Some(message) = bus.timed_pop_filtered(
            gst::ClockTime::from_mseconds(50),
            &[gst::MessageType::Error],
        ) {
            if let gst::MessageView::Error(error) = message.view() {
                bus_error = Some(format!("{} ({:?})", error.error(), error.debug()));
                break;
            }
        }
    }
    let total = packets.load(Ordering::Relaxed);
    let _ = pipeline.set_state(gst::State::Null);
    let input = portal
        .pointer_motion(1.0, 0.0)
        .and_then(|_| portal.pointer_motion(-1.0, 0.0));
    drop(portal);
    if let Some(error) = bus_error {
        return Err(format!("capture failed after {total} packets: {error}"));
    }
    Ok(format!(
        "screen {}x{}, devices granted={} (3 = keyboard+pointer), grant {} in {:.1}s, \
         remembered={remembered}, first RTP after {:?}, {total} RTP packet groups in 4s, input={}",
        source.width,
        source.height,
        source.granted_device_types,
        if resumed { "resumed" } else { "asked" },
        consent.as_secs_f32(),
        first_packet,
        input
            .map(|_| "ok".to_string())
            .unwrap_or_else(|error| error),
    ))
}

#[cfg(test)]
mod tests {
    use super::copies_the_x11_screen;

    #[test]
    fn extend_on_x11_is_a_second_display_not_a_copy() {
        assert!(copies_the_x11_screen(None, || true));
        assert!(!copies_the_x11_screen(Some((1080, 2400)), || true));
        assert!(!copies_the_x11_screen(None, || false));
    }
}
