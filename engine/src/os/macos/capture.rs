//! This Mac's screen and its sound as GStreamer sources, by ScreenCaptureKit.
//!
//! GStreamer has a screen source of its own for macOS (`avfvideosrc`), but it goes by an interface Apple has given up,
//! cannot give the computer's sound, and does not say why it got no picture.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchRetained};
use gst::prelude::*;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{define_class, msg_send, AllocAnyThread, DefinedClass};
use objc2_core_graphics::{kCGColorSpaceSRGB, CGDirectDisplayID};
use objc2_core_media::{CMAudioFormatDescriptionGetStreamBasicDescription, CMSampleBuffer, CMTime};
use objc2_core_video::{
    kCVPixelFormatType_32BGRA, CVPixelBuffer, CVPixelBufferGetBaseAddress,
    CVPixelBufferGetBytesPerRow, CVPixelBufferGetHeight, CVPixelBufferGetWidth,
    CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress,
};
use objc2_foundation::{NSArray, NSError, NSObject, NSObjectProtocol};
use objc2_screen_capture_kit::*;

use super::permissions::NO_SCREEN_RECORDING;

/// Frames a second at most: what a phone is sent at most too.
const FPS: i32 = 60;
/// The longest side of the pictures taken. A phone is sent fewer pixels still, and a 5K screen copied whole sixty times
/// a second would cost a processor for nothing.
const LONGEST: f64 = 2560.0;
/// macOS sends no picture while nothing changes. The last one is sent again this often: the encoder needs it to bring a
/// still screen to full quality, and its absence means a broken capture to the rest of DeskLink.
const STILL_EVERY: Duration = Duration::from_millis(200);
/// How long macOS may take to answer.
const ANSWER_WITHIN: Duration = Duration::from_secs(10);
const SOUND_RATE: i32 = 48_000;

/// Counts how often the person ended a capture in macOS' own menu.
static STOPPED_BY_PERSON: AtomicU64 = AtomicU64::new(0);

pub(super) fn stopped_by_person() -> u64 {
    STOPPED_BY_PERSON.load(Ordering::Acquire)
}

/// What came out of macOS, on its way to another thread.
struct Carried<T>(T);
// SAFETY: only used for ScreenCaptureKit's own objects, which it hands from its queues to whoever asked.
unsafe impl<T> Send for Carried<T> {}
unsafe impl<T> Sync for Carried<T> {}

fn why(error: &NSError) -> String {
    match SCStreamErrorCode(error.code()) {
        SCStreamErrorCode::UserDeclined => NO_SCREEN_RECORDING.into(),
        _ => format!(
            "The Mac did not start the capture: {}",
            error.localizedDescription()
        ),
    }
}

/// What there is to capture. An error says that DeskLink may not, or why else not.
fn content() -> Result<Retained<SCShareableContent>, String> {
    let (tell, answer) = mpsc::channel();
    let told = RcBlock::new(
        move |content: *mut SCShareableContent, error: *mut NSError| {
            // SAFETY: macOS gives the one or the other, alive for this call.
            let result = unsafe {
                Retained::retain(content).ok_or_else(|| {
                    error.as_ref().map_or_else(
                        || "The Mac did not say which screens it has".to_string(),
                        why,
                    )
                })
            };
            let _ = tell.send(Carried(result));
        },
    );
    // SAFETY: the block takes what it documents.
    unsafe {
        SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(
            false, true, &told,
        );
    }
    answer
        .recv_timeout(ANSWER_WITHIN)
        .map_err(|_| "The Mac did not answer about its screens".to_string())?
        .0
}

/// Whether DeskLink may capture now. Asked of macOS itself: its shorter way to ask is out of date until DeskLink is
/// started again.
pub(super) fn allowed() -> Result<(), String> {
    objc2::rc::autoreleasepool(|_| content().map(drop))
}

type Sample = Box<dyn Fn(&CMSampleBuffer) + Send + Sync>;

struct Listening {
    sample: Sample,
    stopped: Arc<AtomicBool>,
}

define_class!(
    // SAFETY: NSObject asks nothing of its subclasses, and this one has no Drop.
    #[unsafe(super(NSObject))]
    #[name = "DeskLinkCapture"]
    #[ivars = Listening]
    struct Listener;

    unsafe impl NSObjectProtocol for Listener {}

    unsafe impl SCStreamOutput for Listener {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        fn output(&self, _: &SCStream, sample: &CMSampleBuffer, _: SCStreamOutputType) {
            crate::guard("capture", (), || (self.ivars().sample)(sample));
        }
    }

    unsafe impl SCStreamDelegate for Listener {
        #[unsafe(method(stream:didStopWithError:))]
        fn stopped(&self, _: &SCStream, error: &NSError) {
            crate::guard("capture", (), || {
                self.ivars().stopped.store(true, Ordering::Release);
                if SCStreamErrorCode(error.code()) == SCStreamErrorCode::UserStopped {
                    STOPPED_BY_PERSON.fetch_add(1, Ordering::AcqRel);
                }
                eprintln!(
                    "[DeskLink] The screen capture ended: {}",
                    error.localizedDescription()
                );
            });
        }
    }
);

impl Listener {
    fn new(sample: Sample, stopped: Arc<AtomicBool>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(Listening { sample, stopped });
        // SAFETY: NSObject's own init.
        unsafe { msg_send![super(this), init] }
    }
}

/// A running capture; dropping it ends it.
struct Running {
    stream: Carried<Retained<SCStream>>,
    /// macOS does not keep it alive.
    _listener: Carried<Retained<Listener>>,
    _queue: DispatchRetained<DispatchQueue>,
    stopped: Arc<AtomicBool>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Release);
        // SAFETY: a live stream; one that ended already only answers with an error.
        unsafe { self.stream.0.stopCaptureWithCompletionHandler(None) };
    }
}

fn run(
    display: Option<CGDirectDisplayID>,
    kind: SCStreamOutputType,
    set: impl FnOnce(&SCStreamConfiguration),
    sample: Sample,
) -> Result<Running, String> {
    let content = content()?;
    // SAFETY: plain calls on live objects; the blocks take what they document.
    unsafe {
        let displays = content.displays().to_vec();
        let display = displays
            .iter()
            .find(|one| display.is_none_or(|wanted| one.displayID() == wanted))
            .ok_or(super::screens::NO_SCREEN)?;
        let filter = SCContentFilter::initWithDisplay_excludingWindows(
            SCContentFilter::alloc(),
            display,
            &NSArray::new(),
        );
        let configuration = SCStreamConfiguration::new();
        set(&configuration);
        let stopped = Arc::new(AtomicBool::new(false));
        let listener = Listener::new(sample, stopped.clone());
        let stream = SCStream::initWithFilter_configuration_delegate(
            SCStream::alloc(),
            &filter,
            &configuration,
            Some(ProtocolObject::from_ref(&*listener)),
        );
        let queue = DispatchQueue::new("com.derpx06.desklink.capture", None);
        stream
            .addStreamOutput_type_sampleHandlerQueue_error(
                ProtocolObject::from_ref(&*listener),
                kind,
                Some(&queue),
            )
            .map_err(|error| why(&error))?;
        let (tell, answer) = mpsc::channel();
        let started = RcBlock::new(move |error: *mut NSError| {
            let _ = tell.send(error.as_ref().map(why));
        });
        stream.startCaptureWithCompletionHandler(Some(&started));
        let running = Running {
            stream: Carried(stream),
            _listener: Carried(listener),
            _queue: queue,
            stopped,
        };
        match answer.recv_timeout(ANSWER_WITHIN) {
            Ok(None) => Ok(running),
            Ok(Some(error)) => Err(error),
            Err(_) => Err("The Mac did not start the capture in time".into()),
        }
    }
}

/// A live source DeskLink fills itself.
fn source(name: Option<String>, caps: &gst::Caps, room: u64) -> Result<gst::Element, String> {
    let mut source = gst::ElementFactory::make("appsrc")
        .property("caps", caps)
        .property("is-live", true)
        .property("do-timestamp", true)
        .property("format", gst::Format::Time)
        .property("max-buffers", room)
        .property("max-bytes", 0u64)
        .property("max-time", 0u64)
        // Late is worse than missing.
        .property_from_str("leaky-type", "downstream");
    if let Some(name) = name {
        source = source.name(name);
    }
    source
        .build()
        .map_err(|error| format!("DeskLink screen capture needs GStreamer's appsrc: {error}"))
}

fn push(element: &gst::Element, buffer: &gst::Buffer) {
    let _: gst::FlowReturn = element.emit_by_name("push-buffer", &[buffer]);
}

/// The size the pictures are taken in: the screen's own, or smaller in its shape, in even numbers.
fn taken_size(width: i32, height: i32) -> (i32, i32) {
    let less = (LONGEST / f64::from(width.max(height).max(1))).min(1.0);
    let even = |side: i32| ((f64::from(side) * less / 2.0).round() as i32 * 2).max(2);
    (even(width), even(height))
}

type Last = Arc<Mutex<Option<(gst::Buffer, Instant)>>>;

/// The pictures of `display` (the main one without), which is so many real pixels large. They come for as long as what
/// is returned beside them lives.
pub(super) fn pictures(
    display: Option<CGDirectDisplayID>,
    (width, height): (i32, i32),
) -> Result<(gst::Element, impl std::any::Any + Send), String> {
    objc2::rc::autoreleasepool(|_| {
        let (width, height) = taken_size(width, height);
        let caps = gst::Caps::builder("video/x-raw")
            .field("format", "BGRA")
            .field("width", width)
            .field("height", height)
            .field("framerate", gst::Fraction::new(0, 1))
            .field("colorimetry", "sRGB")
            .build();
        let element = source(None, &caps, 2)?;
        let last: Last = Default::default();
        let (to, kept) = (element.downgrade(), last.clone());
        let running = run(
            display,
            SCStreamOutputType::Screen,
            |set| {
                // SAFETY: plain settings, and a constant of the framework.
                unsafe {
                    set.setWidth(width as usize);
                    set.setHeight(height as usize);
                    set.setMinimumFrameInterval(CMTime::new(1, FPS));
                    set.setPixelFormat(kCVPixelFormatType_32BGRA);
                    set.setColorSpaceName(kCGColorSpaceSRGB);
                    set.setShowsCursor(true);
                }
            },
            Box::new(move |sample| {
                // SAFETY: a live sample. Without a picture it only says that nothing changed.
                let Some(picture) = (unsafe { sample.image_buffer() }) else {
                    return;
                };
                let (Some(buffer), Some(to)) = (
                    copied(&picture, width as usize, height as usize),
                    to.upgrade(),
                ) else {
                    return;
                };
                *kept.lock().unwrap_or_else(PoisonError::into_inner) =
                    Some((buffer.clone(), Instant::now()));
                push(&to, &buffer);
            }),
        )?;
        repeat_still(&element, last, running.stopped.clone());
        Ok((element, running))
    })
}

/// The pixels, row after row.
fn copied(picture: &CVPixelBuffer, width: usize, height: usize) -> Option<gst::Buffer> {
    // After the screen changed size a picture of the old size may still come.
    if (
        CVPixelBufferGetWidth(picture),
        CVPixelBufferGetHeight(picture),
    ) != (width, height)
    {
        return None;
    }
    let row = width * 4;
    let mut buffer = gst::Buffer::with_size(row * height).ok()?;
    // SAFETY: the pixels are read while they are locked, each row within the length macOS gives for it.
    unsafe {
        if CVPixelBufferLockBaseAddress(picture, CVPixelBufferLockFlags::ReadOnly) != 0 {
            return None;
        }
        let from = CVPixelBufferGetBaseAddress(picture).cast::<u8>();
        let step = CVPixelBufferGetBytesPerRow(picture);
        let copied = !from.is_null() && step >= row && {
            let mut to = buffer.get_mut()?.map_writable().ok()?;
            for (at, line) in to.chunks_exact_mut(row).enumerate() {
                line.copy_from_slice(std::slice::from_raw_parts(from.add(at * step), row));
            }
            true
        };
        CVPixelBufferUnlockBaseAddress(picture, CVPixelBufferLockFlags::ReadOnly);
        copied.then_some(buffer)
    }
}

/// Sends the last picture again while macOS has nothing new to show.
fn repeat_still(element: &gst::Element, last: Last, stopped: Arc<AtomicBool>) {
    let to = element.downgrade();
    let _ = std::thread::Builder::new()
        .name("desklink-still".into())
        .spawn(move || {
            while !stopped.load(Ordering::Acquire) {
                std::thread::sleep(STILL_EVERY / 4);
                let Some(to) = to.upgrade() else {
                    return;
                };
                let mut last = last.lock().unwrap_or_else(PoisonError::into_inner);
                if let Some((buffer, at)) =
                    last.as_mut().filter(|(_, at)| at.elapsed() >= STILL_EVERY)
                {
                    // Another buffer around the same pixels: this one gets a time of its own.
                    push(&to, &buffer.copy());
                    *at = Instant::now();
                }
            }
        });
}

/// What this Mac plays, but for what DeskLink itself plays: the phone's sound must not go back to it.
pub(super) fn sound(name: String) -> Result<gst::Element, String> {
    objc2::rc::autoreleasepool(|_| {
        let caps = gst::Caps::builder("audio/x-raw")
            .field("format", "F32LE")
            .field("layout", "interleaved")
            .field("rate", SOUND_RATE)
            .field("channels", 2i32)
            .build();
        let element = source(Some(name), &caps, 20)?;
        let to = element.downgrade();
        let running = run(
            None,
            SCStreamOutputType::Audio,
            |set| {
                // SAFETY: plain settings. The pictures are not asked for, so they are as few and small as can be.
                unsafe {
                    set.setWidth(2);
                    set.setHeight(2);
                    set.setMinimumFrameInterval(CMTime::new(1, 1));
                    set.setCapturesAudio(true);
                    set.setExcludesCurrentProcessAudio(true);
                    set.setSampleRate(SOUND_RATE as isize);
                    set.setChannelCount(2);
                }
            },
            Box::new(move |sample| {
                let (Some(samples), Some(to)) = (heard(sample), to.upgrade()) else {
                    return;
                };
                push(&to, &gst::Buffer::from_slice(samples));
            }),
        )?;
        // SAFETY: a name used for this only, and always with this type.
        unsafe { element.set_data("desklink-capture", running) };
        Ok(element)
    })
}

/// The samples of both sides, one of each in turn.
fn heard(sample: &CMSampleBuffer) -> Option<Vec<u8>> {
    /// `kAudioFormatFlagIsNonInterleaved`
    const APART: u32 = 1 << 5;
    // SAFETY: a live sample; its bytes are copied within their length.
    unsafe {
        let format = sample.format_description()?;
        let format = CMAudioFormatDescriptionGetStreamBasicDescription(&format).as_ref()?;
        let block = sample.data_buffer()?;
        let mut bytes = vec![0u8; block.data_length()];
        let to = std::ptr::NonNull::new(bytes.as_mut_ptr())?.cast();
        if bytes.is_empty() || block.copy_data_bytes(0, bytes.len(), to) != 0 {
            return None;
        }
        Some(in_turn(
            &bytes,
            format.mChannelsPerFrame as usize,
            format.mFormatFlags & APART != 0,
        ))
    }
}

/// `bytes` of `channels` channels of 4-byte samples, as two channels in turn. `apart`: one channel after the other.
fn in_turn(bytes: &[u8], channels: usize, apart: bool) -> Vec<u8> {
    let channels = channels.max(1);
    let frames = bytes.len() / 4 / channels;
    let mut out = Vec::with_capacity(frames * 8);
    for frame in 0..frames {
        for side in [0, 1.min(channels - 1)] {
            let at = if apart {
                side * frames + frame
            } else {
                frame * channels + side
            };
            out.extend_from_slice(&bytes[at * 4..at * 4 + 4]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_large_screen_is_taken_smaller_in_its_own_shape() {
        assert_eq!(taken_size(1920, 1080), (1920, 1080));
        assert_eq!(taken_size(5120, 2880), (2560, 1440));
        assert_eq!(taken_size(3024, 1964), (2560, 1662));
        assert_eq!(taken_size(1440, 5120), (720, 2560));
        assert_eq!(taken_size(1, 1), (2, 2));
    }

    #[test]
    fn both_sides_of_the_sound_come_in_turn() {
        let sample = |value: u8| [value; 4];
        let apart = [sample(1), sample(2), sample(8), sample(9)].concat();
        assert_eq!(
            in_turn(&apart, 2, true),
            [sample(1), sample(8), sample(2), sample(9)].concat()
        );
        let together = [sample(1), sample(8), sample(2), sample(9)].concat();
        assert_eq!(in_turn(&together, 2, false), together);
        let one = [sample(1), sample(2)].concat();
        assert_eq!(
            in_turn(&one, 1, true),
            [sample(1), sample(1), sample(2), sample(2)].concat()
        );
    }
}
