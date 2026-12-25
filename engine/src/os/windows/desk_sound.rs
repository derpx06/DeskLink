//! This computer's speakers, microphone and own sound on Windows (WASAPI).

use gst::prelude::*;

use crate::device_links::webrtc::audio::{Output, Source, SOUND_SOURCE};

const NO_MICROPHONE: &str =
    "Windows lets no app act as a microphone without a driver, so your device's microphone \
                             can be heard here but not picked in other apps.";

pub(crate) fn sink(output: Output, _phone: &str) -> Result<gst::Element, String> {
    if output == Output::Microphone {
        return Err(NO_MICROPHONE.into());
    }
    let sink = gst::ElementFactory::make("wasapi2sink")
        .property("low-latency", true)
        // The phone's clock is matched, not queued up, and joining never makes a playing pipeline wait (as on Linux).
        .property_from_str("slave-method", "resample")
        .property("provide-clock", false)
        .property("async", false)
        .build()
        .map_err(|error| format!("DeskLink sound needs GStreamer's wasapi2sink: {error}"))?;
    Ok(sink)
}

pub(crate) fn released(_output: Output) {}

pub(crate) fn source(source: Source) -> Result<gst::Element, String> {
    let element = gst::ElementFactory::make("wasapi2src")
        .name(format!("{SOUND_SOURCE}{}", uuid::Uuid::new_v4().simple()))
        .property("low-latency", true)
        .property("provide-clock", false)
        .property("do-timestamp", true)
        .build()
        .map_err(|error| format!("DeskLink sound needs GStreamer's wasapi2src: {error}"))?;
    if source == Source::System {
        element.set_property("loopback", true);
        // What the phone sends here must not go back to it; from Windows 10 build 20348 on.
        if element.has_property("loopback-mode", None) && super::checks::build() >= 20348 {
            element.set_property_from_str("loopback-mode", "exclude-process-tree");
            element.set_property("loopback-target-pid", std::process::id());
        }
    }
    Ok(element)
}
