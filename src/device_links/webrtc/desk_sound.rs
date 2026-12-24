//! This computer's speakers, microphone and own sound on Linux: PipeWire, or PulseAudio where it serves the sound
//! ([`super::pulse`]). Another system brings a file with the same three functions.

use gst::prelude::*;

use super::audio::{Output, Source, MICROPHONE_NODE_DESCRIPTION, SOUND_SOURCE};
use super::pulse;

/// A 10 ms PipeWire quantum: small buffers, low latency.
const NODE_LATENCY: &str = "480/48000";

/// Where the phone's sound is played.
pub(crate) fn sink(output: Output, phone: &str) -> Result<gst::Element, String> {
    if pulse::serves_sound() {
        return pulse::sink(output, phone);
    }
    let sink = gst::ElementFactory::make("pipewiresink")
        .build()
        .map_err(|error| format!("DeskLink sound needs GStreamer's pipewiresink: {error}"))?;
    configure_sink(&sink, output, phone);
    Ok(sink)
}

/// `output` is no longer played into.
pub(crate) fn released(output: Output) {
    if output == Output::Microphone && !cfg!(test) && pulse::serves_sound() {
        pulse::remove_microphone();
    }
}

/// What goes to the phone: this computer's sound or its microphone.
pub(crate) fn source(source: Source) -> Result<gst::Element, String> {
    if pulse::serves_sound() {
        return pulse::source(source);
    }
    let element = gst::ElementFactory::make("pipewiresrc")
        .name(format!("{SOUND_SOURCE}{}", uuid::Uuid::new_v4().simple()))
        .build()
        .map_err(|error| format!("DeskLink sound needs GStreamer's pipewiresrc: {error}"))?;
    let properties = match source {
        // The default output's monitor: what this computer plays.
        Source::System => gst::Structure::builder("properties")
            .field("stream.capture.sink", true)
            .field("node.name", "desklink-sound-to-phone")
            .field("node.description", "DeskLink: this computer's sound")
            .field("node.latency", NODE_LATENCY)
            .build(),
        Source::Mic => gst::Structure::builder("properties")
            .field("media.role", "Communication")
            .field("node.name", "desklink-mic-to-phone")
            .field("node.description", "DeskLink: microphone to the phone")
            .field("node.latency", NODE_LATENCY)
            .build(),
    };
    element.set_property("client-name", "DeskLink");
    element.set_property("stream-properties", properties);
    element.set_property("do-timestamp", true);
    Ok(element)
}

fn configure_sink(sink: &gst::Element, output: Output, phone: &str) {
    let properties = match output {
        Output::Speakers => gst::Structure::builder("properties")
            .field("media.role", "Music")
            .field("node.name", "desklink-phone-sound")
            .field("node.description", format!("Sound from {phone}"))
            .field("node.latency", NODE_LATENCY)
            .build(),
        Output::Microphone => {
            sink.set_property_from_str("mode", "provide");
            gst::Structure::builder("properties")
                .field("media.class", "Audio/Source")
                .field("node.name", "desklink-microphone")
                .field("node.description", MICROPHONE_NODE_DESCRIPTION)
                .field("node.latency", NODE_LATENCY)
                .build()
        }
    };
    sink.set_property("client-name", "DeskLink");
    sink.set_property("stream-properties", properties);
    // The phone's sample clock and this computer's differ by tens to hundreds
    // of ppm. Unsynced, the sink has no way to absorb that, so its backlog only
    // grows (measured, 1 % fast source: 7 ms -> 210 ms in 20 s, no ceiling) and
    // every network burst stays in it. `slave-method=resample` with `sync=true`
    // matches the rate to the graph clock (same run: flat 7 ms), and a session
    // joining a PLAYING pipeline still starts (measured, late join). Only the
    // speakers: a provided `Audio/Source` stalls under it, and without it its
    // backlog stayed flat for 60 s (a consumer pulls it). Older plugins without
    // the property keep the unsynced sink.
    let match_rate = output == Output::Speakers && sink.find_property("slave-method").is_some();
    if match_rate {
        sink.set_property_from_str("slave-method", "resample");
    }
    sink.set_property("sync", match_rate);
    // Joining a playing pipeline must not preroll: an async sink makes the
    // pipeline lose and regain PLAYING, with a new base time that left live
    // sources already running waiting on the clock for good.
    sink.set_property("async", false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speakers_match_the_graph_rate_and_the_microphone_does_not() {
        gst::init().unwrap();
        let Ok(sink) = gst::ElementFactory::make("pipewiresink").build() else {
            return; // no PipeWire plugin on this machine
        };
        let has = sink.find_property("slave-method").is_some();
        configure_sink(&sink, Output::Speakers, "Phone");
        assert_eq!(sink.property::<bool>("sync"), has);
        assert!(!sink.property::<bool>("async"));
        if has {
            let nick = sink.property_value("slave-method");
            let (_, value) = gst::glib::EnumValue::from_value(&nick).unwrap();
            assert_eq!(value.nick(), "resample");
        }
        let mic = gst::ElementFactory::make("pipewiresink").build().unwrap();
        configure_sink(&mic, Output::Microphone, "Phone");
        assert!(!mic.property::<bool>("sync"));
    }
}
