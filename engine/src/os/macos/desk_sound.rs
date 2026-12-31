//! This Mac's speakers, microphone and own sound.

use gst::prelude::*;
use objc2::msg_send;
use objc2::runtime::AnyClass;
use objc2_foundation::NSString;

use crate::device_links::webrtc::audio::{Output, Source, SOUND_SOURCE};

const NO_MICROPHONE: &str =
    "macOS lets no app act as a microphone without a driver, so your device's microphone can be heard here but not \
     picked in other apps.";
const MICROPHONE_OFF: &str =
    "The Mac does not let DeskLink hear its microphone. At the Mac, open System Settings, Privacy & Security, \
     Microphone, and turn on DeskLink.";
const MICROPHONE_ASKED: &str =
    "The Mac asks whether DeskLink may use its microphone. Allow it there, then try again.";

pub(crate) fn sink(output: Output, _phone: &str) -> Result<gst::Element, String> {
    if output == Output::Microphone {
        return Err(NO_MICROPHONE.into());
    }
    gst::ElementFactory::make("osxaudiosink")
        // The phone's clock is matched, not queued up, and joining never makes a playing pipeline wait (as on Linux).
        .property_from_str("slave-method", "resample")
        .property("provide-clock", false)
        .property("async", false)
        .build()
        .map_err(|error| format!("DeskLink sound needs GStreamer's osxaudiosink: {error}"))
}

pub(crate) fn released(_output: Output) {}

pub(crate) fn source(source: Source) -> Result<gst::Element, String> {
    let name = format!("{SOUND_SOURCE}{}", uuid::Uuid::new_v4().simple());
    if source == Source::System {
        return super::capture::sound(name);
    }
    may_hear()?;
    gst::ElementFactory::make("osxaudiosrc")
        .name(name)
        .property("provide-clock", false)
        .property("do-timestamp", true)
        .build()
        .map_err(|error| format!("DeskLink sound needs GStreamer's osxaudiosrc: {error}"))
}

#[link(name = "AVFoundation", kind = "framework")]
extern "C" {}

/// Without the person's leave macOS gives silence and says nothing, so it is looked at first.
fn may_hear() -> Result<(), String> {
    const NOT_ASKED: isize = 0;
    const ALLOWED: isize = 3;
    let Some(device) = AnyClass::get(c"AVCaptureDevice") else {
        return Ok(());
    };
    // `AVMediaTypeAudio`
    let sound = NSString::from_str("soun");
    // SAFETY: Apple's own signatures for these two.
    unsafe {
        let status: isize = msg_send![device, authorizationStatusForMediaType: &*sound];
        match status {
            ALLOWED => Ok(()),
            NOT_ASKED => {
                let answered = block2::RcBlock::new(|_: objc2::runtime::Bool| {});
                let _: () = msg_send![
                    device,
                    requestAccessForMediaType: &*sound,
                    completionHandler: &*answered
                ];
                Err(MICROPHONE_ASKED.into())
            }
            _ => Err(MICROPHONE_OFF.into()),
        }
    }
}
