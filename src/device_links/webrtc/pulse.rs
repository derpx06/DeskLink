//! Sound on a computer whose sound server is PulseAudio itself, for
//! [`super::audio`]. PipeWire may run beside it for screen capture only
//! (Ubuntu 22.04, Debian): a PipeWire stream plays into nothing there.

use std::process::Command;

use gst::prelude::*;

use super::audio::{Output, Source, MICROPHONE_NODE_DESCRIPTION};

/// The null sink the phone's microphone is played into, and the source made
/// of it that programs list as a microphone.
const SINK: &str = "desklink_microphone_in";
const MICROPHONE: &str = "desklink_microphone";
/// Microseconds PulseAudio may hold: it cannot promise PipeWire's 10 ms.
const BUFFER: i64 = 40_000;
const PERIOD: i64 = 10_000;

/// Whether PulseAudio itself serves the sound. `pipewire-pulse` listens on the
/// same socket, and socket activation hides who does, so the process decides.
pub(crate) fn serves_sound() -> bool {
    // A sandbox sees only its own processes: the computer is asked.
    if crate::device_links::pty::host::in_flatpak() {
        return Command::new("flatpak-spawn")
            .args(["--host", "pgrep", "-x", "pulseaudio"])
            .output()
            .is_ok_and(|found| found.status.success());
    }
    use std::os::unix::fs::MetadataExt;
    let uid = unsafe { libc::getuid() };
    std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| {
            entry.metadata().is_ok_and(|meta| meta.uid() == uid)
                && std::fs::read_to_string(entry.path().join("comm"))
                    .is_ok_and(|comm| comm.trim() == "pulseaudio")
        })
}

fn make(factory: &str, name: &str) -> Result<gst::Element, String> {
    gst::ElementFactory::make(factory)
        .property("client-name", "DeskLink")
        .property("buffer-time", BUFFER)
        .property("latency-time", PERIOD)
        // The connection's clock leads: a session joins a playing pipeline.
        .property("provide-clock", false)
        .property(
            "stream-properties",
            gst::Structure::builder("properties")
                .field("media.name", name)
                .build(),
        )
        .build()
        .map_err(|error| format!("DeskLink sound needs GStreamer's {factory}: {error}"))
}

pub(super) fn sink(output: Output, phone: &str) -> Result<gst::Element, String> {
    let sink = make("pulsesink", &format!("Sound from {phone}"))?;
    if output == Output::Microphone {
        add_microphone()?;
        sink.set_property("device", SINK);
    }
    // As PipeWire's speakers: the phone's clock is matched, not queued up.
    sink.set_property_from_str("slave-method", "resample");
    sink.set_property("sync", true);
    sink.set_property("async", false);
    Ok(sink)
}

pub(super) fn source(source: Source) -> Result<gst::Element, String> {
    let element = make("pulsesrc", "Sound to the device")?;
    if source == Source::System {
        element.set_property("device", "@DEFAULT_MONITOR@");
    }
    element.set_property("do-timestamp", true);
    Ok(element)
}

fn pactl(arguments: &[&str]) -> Result<String, String> {
    // The runtime of a Flatpak has no pactl; the computer's own is used.
    let mut command = if crate::device_links::pty::host::in_flatpak() {
        let mut command = Command::new("flatpak-spawn");
        command.args(["--host", "pactl"]);
        command
    } else {
        Command::new("pactl")
    };
    let output = command
        .args(arguments)
        .output()
        .map_err(|error| format!("The device as a microphone needs pactl: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "PulseAudio refused a microphone for the device: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn add_microphone() -> Result<(), String> {
    // One left by a run that did not end cleanly.
    remove_microphone();
    pactl(&[
        "load-module",
        "module-null-sink",
        &format!("sink_name={SINK}"),
        "sink_properties=device.description=DeskLink",
    ])?;
    let added = pactl(&[
        "load-module",
        "module-remap-source",
        &format!("master={SINK}.monitor"),
        &format!("source_name={MICROPHONE}"),
        &format!("source_properties=\"device.description='{MICROPHONE_NODE_DESCRIPTION}'\""),
    ]);
    if added.is_err() {
        remove_microphone();
    }
    added.map(|_| ())
}

/// Takes the microphone away again (nothing to do when there is none).
pub(crate) fn remove_microphone() {
    let Ok(modules) = pactl(&["list", "short", "modules"]) else {
        return;
    };
    for id in ours(&modules) {
        let _ = pactl(&["unload-module", id]);
    }
}

/// The ids of DeskLink's modules in `pactl list short modules`, the one that
/// uses the other first.
fn ours(modules: &str) -> Vec<&str> {
    let mut ids: Vec<&str> = modules
        .lines()
        .filter(|line| line.contains(SINK))
        .filter_map(|line| line.split_whitespace().next())
        .collect();
    ids.reverse();
    ids
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_desklinks_own_modules_are_removed_the_microphone_before_its_sink() {
        let list = "1\tmodule-alsa-card\tdevice_id=0\n\
                    21\tmodule-null-sink\tsink_name=desklink_microphone_in\n\
                    22\tmodule-remap-source\tmaster=desklink_microphone_in.monitor\n\
                    23\tmodule-null-sink\tsink_name=other\n";
        assert_eq!(ours(list), ["22", "21"]);
        assert!(ours("").is_empty());
    }

    /// Peak level (dB) of what `source` hears in two seconds while a tone plays
    /// into `sink`.
    fn heard(sink: gst::Element, source: gst::Element) -> f64 {
        let play = gst::Pipeline::new();
        let tone = gst::ElementFactory::make("audiotestsrc")
            .property("is-live", true)
            .build()
            .unwrap();
        let listen = gst::Pipeline::new();
        let level = gst::ElementFactory::make("level").build().unwrap();
        let end = gst::ElementFactory::make("fakesink").build().unwrap();
        play.add_many([&tone, &sink]).unwrap();
        gst::Element::link_many([&tone, &sink]).unwrap();
        listen.add_many([&source, &level, &end]).unwrap();
        gst::Element::link_many([&source, &level, &end]).unwrap();
        play.set_state(gst::State::Playing).unwrap();
        listen.set_state(gst::State::Playing).unwrap();
        let bus = listen.bus().unwrap();
        let until = std::time::Instant::now() + std::time::Duration::from_secs(3);
        let mut peak = f64::MIN;
        while std::time::Instant::now() < until {
            let Some(message) = bus.timed_pop(gst::ClockTime::from_mseconds(100)) else {
                continue;
            };
            if let gst::MessageView::Error(error) = message.view() {
                panic!("{error:?}");
            }
            if let Some(peaks) = message
                .structure()
                .and_then(|s| s.get::<gst::glib::ValueArray>("peak").ok())
            {
                peak = peak.max(peaks[0].get::<f64>().unwrap());
            }
        }
        play.set_state(gst::State::Null).unwrap();
        listen.set_state(gst::State::Null).unwrap();
        peak
    }

    /// Against a private PulseAudio with a null sink as its output.
    #[test]
    #[ignore = "needs a running PulseAudio"]
    fn live_sound_both_ways_and_the_phone_as_a_microphone() {
        gst::init().unwrap();
        assert!(serves_sound());
        let computer = heard(
            sink(Output::Speakers, "Pixel").unwrap(),
            source(Source::System).unwrap(),
        );
        assert!(computer > -30.0, "speakers: {computer} dB");
        let phone = sink(Output::Microphone, "Pixel").unwrap();
        let program = source(Source::Mic).unwrap();
        program.set_property("device", MICROPHONE);
        let microphone = heard(phone, program);
        assert!(microphone > -30.0, "microphone: {microphone} dB");
        remove_microphone();
        assert!(ours(&pactl(&["list", "short", "modules"]).unwrap()).is_empty());
    }
}
