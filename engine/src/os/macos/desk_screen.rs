//! Opening this Mac's screen for a phone, and showing a phone's screen here.
//!
//! macOS asks once whether DeskLink may see the screen at all; which phone may is DeskLink's own question: a share
//! starts only after the person at this computer pressed Allow for that phone.

use std::sync::{Mutex, PoisonError};

use gst::prelude::*;
use gst_video::prelude::*;
use objc2::rc::Retained;
use objc2_av_foundation::{
    AVQueuedSampleBufferRendering, AVQueuedSampleBufferRenderingStatus, AVSampleBufferDisplayLayer,
};
use objc2_core_foundation::{
    CFBoolean, CFDictionary, CFMutableDictionary, CFRetained, CFString, CFType,
};
use objc2_core_graphics::{kCGColorSpaceSRGB, CGColorSpace, CGDirectDisplayID};
use objc2_core_media::{
    kCMSampleAttachmentKey_DisplayImmediately, kCMTimeInvalid, CMSampleBuffer, CMSampleTimingInfo,
    CMVideoFormatDescriptionCreateForImageBuffer,
};
use objc2_core_video::{
    kCVImageBufferCGColorSpaceKey, kCVPixelBufferIOSurfacePropertiesKey, kCVPixelFormatType_32BGRA,
    CVAttachmentMode, CVBuffer, CVPixelBuffer, CVPixelBufferCreate, CVPixelBufferGetBaseAddress,
    CVPixelBufferGetBytesPerRow, CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags,
    CVPixelBufferUnlockBaseAddress,
};

use super::capture;
use super::screens::{screens, MacDesktop, NO_SCREEN};
use crate::core::media::ScreenSource;
use crate::device_links::webrtc::coordinator::{
    approved_here, start_capture_retrying, Opened, Opening,
};
use crate::device_links::webrtc::desktop_session::{PortalStream, LOCKED_HERE};
use crate::device_links::webrtc::screen::Held;
use crate::device_links::webrtc::PeerBackend;

pub(super) use super::platform::NO_EXTEND;

/// Where the phone's pictures arrive. They are drawn by a layer of macOS' own, made here: GStreamer's elements for that
/// wait for the app's main thread while they start, which may be waiting for them.
pub(crate) const PICTURE_SINK: &str = "appsink";

pub(crate) struct OnTime;

/// Held while a screen is shown or shared: timers are exact here anyway (Windows needs to be asked).
pub(crate) fn on_time() -> OnTime {
    OnTime
}

const PICTURE: &str = "desklink-picture";

/// The phone's screen as this Mac shows it.
#[derive(Default)]
struct Picture {
    layer: Mutex<Option<Layer>>,
    /// Shown as soon as there is a layer: a still screen may send nothing for a while.
    last: Mutex<Option<gst::Sample>>,
}

struct Layer(Retained<AVSampleBufferDisplayLayer>);
// SAFETY: only its renderer is used off the main thread, which Apple made for that.
unsafe impl Send for Layer {}

/// Prepares the sink before it starts.
pub(crate) fn set_up_picture(sink: &gst::Element) {
    if !sink.has_property("emit-signals", None) {
        return; // a test's own
    }
    // SAFETY: a name used for this only, and always with this type.
    unsafe { sink.set_data(PICTURE, Picture::default()) };
    sink.set_property(
        "caps",
        gst::Caps::builder("video/x-raw")
            .field("format", "BGRA")
            .build(),
    );
    // The newest picture is the one worth showing.
    sink.set_property("max-buffers", 1u32);
    sink.set_property("drop", true);
    sink.set_property("emit-signals", true);
    sink.connect("new-sample", false, |values| {
        let sink = values[0].get::<gst::Element>().ok()?;
        crate::guard("the device's screen", (), || {
            if let (Some(sample), Some(picture)) = (
                sink.emit_by_name::<Option<gst::Sample>>("pull-sample", &[]),
                picture(&sink),
            ) {
                picture.show(sample);
            }
        });
        Some(gst::FlowReturn::Ok.to_value())
    });
}

fn picture(sink: &gst::Element) -> Option<&Picture> {
    // SAFETY: set with this type in `set_up_picture`, and never taken away while the sink lives.
    unsafe { sink.data::<Picture>(PICTURE).map(|at| at.as_ref()) }
}

impl Picture {
    fn show(&self, sample: gst::Sample) {
        if let Some(layer) = &*self.layer.lock().unwrap_or_else(PoisonError::into_inner) {
            objc2::rc::autoreleasepool(|_| draw(&layer.0, &sample));
        }
        *self.last.lock().unwrap_or_else(PoisonError::into_inner) = Some(sample);
    }
}

fn draw(layer: &AVSampleBufferDisplayLayer, sample: &gst::Sample) {
    let Some(frame) = pixels(sample).and_then(|pixels| at_once(&pixels)) else {
        return;
    };
    // SAFETY: plain calls on live objects.
    unsafe {
        let renderer = layer.sampleBufferRenderer();
        // After a sleep or a change of the graphics card nothing is drawn until it is told to go on.
        if renderer.status() == AVQueuedSampleBufferRenderingStatus::Failed
            || renderer.requiresFlushToResumeDecoding()
        {
            renderer.flush();
        }
        renderer.enqueueSampleBuffer(&frame);
    }
}

/// The picture in memory the graphics card reads, marked as sRGB, which is what a phone's screen is.
fn pixels(sample: &gst::Sample) -> Option<CFRetained<CVPixelBuffer>> {
    let info = gst_video::VideoInfo::from_caps(sample.caps()?).ok()?;
    let frame = gst_video::VideoFrameRef::from_buffer_ref_readable(sample.buffer()?, &info).ok()?;
    let (row, from_step) = (info.width() as usize * 4, *info.stride().first()? as usize);
    let from = frame.plane_data(0).ok()?;
    // SAFETY: constants of the frameworks, dictionaries of the types they document, and pixels written while they are
    // locked, each row within the length macOS gives for it.
    unsafe {
        let shared = CFDictionary::<CFString, CFDictionary<CFString, CFType>>::from_slices(
            &[kCVPixelBufferIOSurfacePropertiesKey],
            &[&CFDictionary::empty()],
        );
        let mut made = std::ptr::null_mut();
        CVPixelBufferCreate(
            None,
            info.width() as usize,
            info.height() as usize,
            kCVPixelFormatType_32BGRA,
            Some(shared.as_opaque()),
            std::ptr::NonNull::from(&mut made),
        );
        let made = CFRetained::from_raw(std::ptr::NonNull::new(made)?);
        if CVPixelBufferLockBaseAddress(&made, CVPixelBufferLockFlags(0)) != 0 {
            return None;
        }
        let to = CVPixelBufferGetBaseAddress(&made).cast::<u8>();
        let step = CVPixelBufferGetBytesPerRow(&made);
        if !to.is_null() && step >= row {
            for (at, line) in from
                .chunks(from_step.max(1))
                .take(info.height() as usize)
                .enumerate()
            {
                let line = &line[..row.min(line.len())];
                std::ptr::copy_nonoverlapping(line.as_ptr(), to.add(at * step), line.len());
            }
        }
        CVPixelBufferUnlockBaseAddress(&made, CVPixelBufferLockFlags(0));
        if let Some(srgb) = CGColorSpace::with_name(Some(kCGColorSpaceSRGB)) {
            CVBuffer::set_attachment(
                &made,
                kCVImageBufferCGColorSpaceKey,
                srgb.as_ref(),
                CVAttachmentMode::ShouldPropagate,
            );
        }
        Some(made)
    }
}

/// The picture as a sample that is shown the moment it arrives.
fn at_once(pixels: &CVPixelBuffer) -> Option<CFRetained<CMSampleBuffer>> {
    // SAFETY: valid places for what is made, and an attachment of the type its name documents.
    unsafe {
        let mut format = std::ptr::null();
        CMVideoFormatDescriptionCreateForImageBuffer(
            None,
            pixels,
            std::ptr::NonNull::from(&mut format),
        );
        let format = CFRetained::from_raw(std::ptr::NonNull::new(format.cast_mut())?);
        let mut timing = CMSampleTimingInfo {
            duration: kCMTimeInvalid,
            presentationTimeStamp: kCMTimeInvalid,
            decodeTimeStamp: kCMTimeInvalid,
        };
        let mut made = std::ptr::null_mut();
        CMSampleBuffer::create_ready_with_image_buffer(
            None,
            pixels,
            &format,
            std::ptr::NonNull::from(&mut timing),
            std::ptr::NonNull::from(&mut made),
        );
        let made = CFRetained::from_raw(std::ptr::NonNull::new(made)?);
        let marks = made.sample_attachments_array(true)?;
        if marks.count() > 0 {
            let first = marks.value_at_index(0).cast::<CFMutableDictionary>();
            CFMutableDictionary::set_value(
                first.as_ref(),
                std::ptr::from_ref(kCMSampleAttachmentKey_DisplayImmediately).cast(),
                std::ptr::from_ref(CFBoolean::new(true)).cast(),
            );
        }
        Some(made)
    }
}

/// The layer `sink` draws into (`AVSampleBufferDisplayLayer`), for the window to show. The caller owns what is returned
/// and has to release it.
pub(crate) fn picture_of(sink: &gst::Element) -> Option<usize> {
    let picture = picture(sink)?;
    let mut layer = picture.layer.lock().unwrap_or_else(PoisonError::into_inner);
    let first = layer.is_none();
    // SAFETY: a new layer that nothing shows yet.
    let layer = layer.get_or_insert_with(|| Layer(unsafe { AVSampleBufferDisplayLayer::new() }));
    if first {
        let last = picture.last.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(sample) = &*last {
            objc2::rc::autoreleasepool(|_| draw(&layer.0, sample));
        }
    }
    Some(Retained::into_raw(layer.0.clone()) as usize)
}

/// The layer follows its window by itself.
pub(crate) fn resize_picture(_sink: &gst::Element, _width: u32, _height: u32) {}

/// It comes with GStreamer here.
pub(crate) fn register_picture_sink() {}

/// Nothing outlives DeskLink here.
pub(crate) fn clear_dead_screens() {}

/// A share's picture source, ready to link.
pub(crate) struct Frames {
    pub(crate) element: gst::Element,
    pub(crate) held: Held,
    pub(crate) pinned: Option<(i32, i32)>,
}

/// The display to read, by macOS' number for it; `None` is the main one.
pub(crate) struct DesktopSource(Option<CGDirectDisplayID>);

impl TryFrom<ScreenSource> for DesktopSource {
    type Error = String;

    fn try_from(source: ScreenSource) -> Result<Self, String> {
        match source {
            ScreenSource::WholeScreen => Ok(Self(None)),
            ScreenSource::Approved { handle, .. } => handle
                .downcast::<CGDirectDisplayID>()
                .map(|display| Self(Some(*display)))
                .map_err(|_| "The screen stream was not opened by this backend".to_string()),
        }
    }
}

impl DesktopSource {
    pub(crate) fn open(self) -> Result<Frames, String> {
        let screens = screens();
        let screen = match self.0 {
            Some(id) => screens.iter().find(|screen| screen.id == id),
            None => screens.first(),
        }
        .ok_or(NO_SCREEN)?;
        let lit = super::power::display_on("Showing this screen on your device")
            .inspect_err(|error| eprintln!("[DeskLink] {error}"))
            .ok();
        let (element, running) = capture::pictures(Some(screen.id), screen.pixels)?;
        Ok(Frames {
            element,
            held: Some(Box::new((running, lit))),
            pinned: None,
        })
    }
}

/// Where a share's frames come from: the display being shown.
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
        // Read anew: a display may have been unplugged or have changed its resolution.
        let screen = *screens()
            .get(stream.node_id.saturating_sub(1) as usize)
            .ok_or(NO_SCREEN)?;
        Ok(ScreenSource::approved(
            screen.id,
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
    if crate::desktop_env::locked() {
        // Nobody can press Allow under the lock screen, and macOS lets nothing of ours capture it.
        return Err(LOCKED_HERE.into());
    }
    if let Err(why) = capture::allowed() {
        // macOS puts its own question up the first time.
        super::permissions::ask_to_see_screen();
        return Err(why);
    }
    approved_here(device_id, false, cancel)?;
    if !super::permissions::may_control() {
        super::permissions::ask_to_control();
    }
    let desk = MacDesktop::open()?;
    let screen = desk.screen().stream(0);
    // Right after a display change or a wake-up macOS may refuse for a moment.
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

    /// A picture goes through the sink into the layer, with its size kept.
    #[test]
    fn a_phone_picture_becomes_one_macos_can_show() {
        gst::init().unwrap();
        let caps = gst::Caps::builder("video/x-raw")
            .field("format", "BGRA")
            .field("width", 6i32)
            .field("height", 4i32)
            .field("framerate", gst::Fraction::new(30, 1))
            .build();
        let buffer = gst::Buffer::from_slice(vec![0x40u8; 6 * 4 * 4]);
        let sample = gst::Sample::builder().buffer(&buffer).caps(&caps).build();
        let made = pixels(&sample).expect("pixels");
        assert_eq!(
            (
                objc2_core_video::CVPixelBufferGetWidth(&made),
                objc2_core_video::CVPixelBufferGetHeight(&made)
            ),
            (6, 4)
        );
        assert!(at_once(&made).is_some());

        let sink = gst::ElementFactory::make(PICTURE_SINK).build().unwrap();
        set_up_picture(&sink);
        let layer = picture_of(&sink).expect("a layer");
        // SAFETY: ours by the contract of `picture_of`.
        drop(unsafe { Retained::from_raw(layer as *mut AVSampleBufferDisplayLayer) });
        picture(&sink).unwrap().show(sample);
    }
}
