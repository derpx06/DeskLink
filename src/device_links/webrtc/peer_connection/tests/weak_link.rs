//! This computer's screen over a weak link, measured. Run by hand, in a network of its own, by
//! `docs/WEAK-LINK.md`: the kernel's `netem` shapes the loopback there, so the picture, its repairs, the
//! data channels and ICE all share one slow line, as they do on a phone's hotspot.
//!
//! `DESKLINK_WEAK` is the line over time: `<second>=<netem words>`, separated by `;`.

use super::*;
use std::collections::HashMap;
use std::time::{Duration, Instant};

const W: usize = 1920;
const H: usize = 1080;
const TALL: usize = H * 3;
const BLOCK: usize = 48;
const BITS: usize = 16;
const FPS: usize = 30;

/// A long page: `DESKLINK_WEAK_PAGE` (a grey PGM, 1920x3240), or text-sized strokes at random, which take four times
/// the bits of a page of code: the worst case.
fn page() -> Vec<u8> {
    if let Ok(path) = std::env::var("DESKLINK_WEAK_PAGE") {
        let file = std::fs::read(path).unwrap();
        return file[file.len() - W * TALL..].to_vec();
    }
    let mut seed = 0x2545_f491u32;
    let mut rand = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as usize
    };
    let mut page = vec![235u8; W * TALL];
    for row in (BLOCK + 8..TALL - 28).step_by(28) {
        for col in (16..W - 28).step_by(12) {
            if rand() % 6 == 0 {
                continue;
            }
            for _ in 0..3 {
                let r = rand();
                let (x, y, len) = (col + r % 8, row + (r >> 3) % 14, 3 + (r >> 7) % 8);
                for step in 0..len {
                    let (x, y) = if r & 0x1000 != 0 {
                        (x + step, y)
                    } else {
                        (x, y + step)
                    };
                    page[y * W + x] = 30;
                    page[(y + 1) * W + x + 1] = 30;
                }
            }
        }
    }
    page
}

/// Three seconds of scrolling (720 px/s), one second still. The scroll goes down the page and back up.
fn frame(page: &[u8], n: usize) -> Vec<u8> {
    let (round, at) = (n / (4 * FPS), n % (4 * FPS));
    let moved = (round * 3 * FPS + at.min(3 * FPS)) * (720 / FPS);
    let span = TALL - H;
    let offset = span - (moved % (2 * span)).abs_diff(span);
    let mut data = page[offset * W..(offset + H) * W].to_vec();
    for bit in 0..BITS {
        let value = if n >> bit & 1 == 1 { 235 } else { 16 };
        for y in 0..BLOCK {
            data[y * W + bit * BLOCK..y * W + (bit + 1) * BLOCK].fill(value);
        }
    }
    data.resize(W * H * 3 / 2, 128);
    data
}

/// The way to the far screen gets `words`; the way back only its delay. Two bands, told apart by the far port.
fn shape(far_port: u32, words: &str, first: bool) {
    let tc = |words: String| {
        let done = std::process::Command::new("tc")
            .args(words.split_whitespace())
            .status();
        assert!(done.is_ok_and(|status| status.success()), "tc {words}");
    };
    if first {
        tc(format!(
            "qdisc add dev lo root handle 1: prio bands 3 priomap{}",
            " 1".repeat(16)
        ));
        tc(format!(
            "filter add dev lo parent 1: protocol ip u32 match ip dport {far_port} 0xffff flowid 1:1"
        ));
    }
    let delay = words
        .split_whitespace()
        .skip_while(|word| *word != "delay")
        .nth(1)
        .unwrap_or("1ms");
    tc(format!("qdisc replace dev lo parent 1:1 netem {words}"));
    tc(format!(
        "qdisc replace dev lo parent 1:2 netem delay {delay}"
    ));
}

fn spread(label: &str, mut ms: Vec<f64>) {
    ms.sort_by(f64::total_cmp);
    let at = |q: f64| {
        ms.get(((ms.len().max(1) - 1) as f64 * q) as usize)
            .copied()
            .unwrap_or(f64::NAN)
    };
    let (half, most, worst) = (at(0.5), at(0.95), at(1.0));
    eprintln!(
        "WEAK {label}: {} median {half:.0} ms, p95 {most:.0} ms, max {worst:.0} ms",
        ms.len()
    );
}

#[test]
#[ignore = "a measurement: docs/WEAK-LINK.md"]
fn this_computers_screen_over_a_weak_link() {
    let plan: Vec<(u64, String)> = std::env::var("DESKLINK_WEAK")
        .expect("DESKLINK_WEAK")
        .split(';')
        .map(|part| {
            let (at, words) = part.split_once('=').expect("<second>=<netem words>");
            (at.trim().parse().unwrap(), words.trim().to_string())
        })
        .collect();
    let seconds: usize = std::env::var("DESKLINK_WEAK_SECONDS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(40);
    let pair = loopback();
    wait_for_channel(&pair.offerer_events, WebRtcChannel::InputReliable);
    wait_for_channel(&pair.answerer_events, WebRtcChannel::InputReliable);
    let far_port = webrtcbin_stats(&pair.offerer.webrtcbin)
        .unwrap()
        .iter()
        .filter(|stats| stats.name().contains("local-candidate"))
        .find_map(|stats| stats.get::<u32>("port").ok())
        .expect("the far side's port");
    shape(far_port, &plan[0].1, true);

    let source = gst::ElementFactory::make("appsrc")
        .property(
            "caps",
            gst::Caps::builder("video/x-raw")
                .field("format", "I420")
                .field("width", W as i32)
                .field("height", H as i32)
                .field("framerate", gst::Fraction::new(FPS as i32, 1))
                .build(),
        )
        .property("is-live", true)
        .property("do-timestamp", true)
        .property("format", gst::Format::Time)
        .build()
        .unwrap();
    let capture = super::super::super::screen::DesktopScreenCapture::attach_source(
        &pair.answerer.pipeline,
        &pair.answerer.webrtcbin,
        source.clone(),
        None,
        W as i32,
        H as i32,
        super::super::super::screen::ScreenRequest::FALLBACK,
        Some(pair.answerer.screen_continuity()),
    )
    .unwrap();

    let start = Instant::now();
    let end = start + Duration::from_secs(seconds as u64);
    let sent: Arc<Mutex<HashMap<usize, Instant>>> = Default::default();
    let pusher = {
        let sent = Arc::clone(&sent);
        std::thread::spawn(move || {
            let page = page();
            for n in 0..seconds * FPS {
                // A still screen is handed over again every 200 ms, as PipeWire does it.
                if n % (4 * FPS) > 3 * FPS && n % (FPS / 5) != 0 {
                    continue;
                }
                let data = frame(&page, n);
                let due = start + Duration::from_millis((n * 1000 / FPS) as u64);
                std::thread::sleep(due.saturating_duration_since(Instant::now()));
                sent.lock().unwrap().insert(n, Instant::now());
                let buffer = gst::Buffer::from_mut_slice(data);
                let _ = source.emit_by_name::<gst::FlowReturn>("push-buffer", &[&buffer]);
            }
        })
    };
    let line = std::thread::spawn(move || {
        for (at, words) in plan.into_iter().skip(1) {
            let due = start + Duration::from_secs(at);
            std::thread::sleep(due.saturating_duration_since(Instant::now()));
            eprintln!("WEAK {at} s: the line is now {words}");
            shape(far_port, &words, false);
        }
    });
    // What a finger on the far screen would send.
    let hand = {
        let far = Arc::clone(&pair.offerer);
        std::thread::spawn(move || {
            while Instant::now() < end {
                let at = start.elapsed().as_millis().to_string();
                let _ = far.send_text(WebRtcChannel::InputReliable, &at);
                std::thread::sleep(Duration::from_millis(100));
            }
        })
    };

    let Loopback {
        offerer,
        answerer,
        offerer_events,
        answerer_events,
        _watchdog,
    } = pair;
    let touches = std::thread::spawn(move || {
        let mut touches = Vec::new();
        while Instant::now() < end {
            if let Ok(PeerEvent::Envelope { bytes, channel, .. }) =
                answerer_events.recv_timeout(Duration::from_millis(100))
            {
                if channel == WebRtcChannel::InputReliable {
                    let at: f64 = String::from_utf8_lossy(&bytes).parse().unwrap();
                    touches.push(start.elapsed().as_secs_f64() * 1e3 - at);
                }
            }
        }
        touches
    });
    let stream = loop {
        match offerer_events.recv_timeout(Duration::from_secs(60)) {
            Ok(PeerEvent::ScreenStream(stream)) => break stream,
            Ok(_) => {}
            Err(_) => panic!("no picture track"),
        }
    };
    type Shown = Vec<(usize, Instant, i32)>;
    let shown: Arc<Mutex<Shown>> = Default::default();
    {
        let shown = Arc::clone(&shown);
        let pad = stream.sink_pad().unwrap();
        pad.add_probe(gst::PadProbeType::BUFFER, move |pad, info| {
            let now = Instant::now();
            let Some(gst::PadProbeData::Buffer(buffer)) = &info.data else {
                return gst::PadProbeReturn::Ok;
            };
            let format = pad
                .current_caps()
                .and_then(|caps| gst_video::VideoInfo::from_caps(&caps).ok());
            let Some(format) = format else {
                return gst::PadProbeReturn::Ok;
            };
            let Ok(picture) = gst_video::VideoFrameRef::from_buffer_ref_readable(buffer, &format)
            else {
                return gst::PadProbeReturn::Ok;
            };
            use gst_video::prelude::*;
            let (stride, plane) = (picture.plane_stride()[0] as usize, picture.plane_data(0));
            let width = format.width() as usize;
            let at = |x: usize| (x * width) / W;
            let n = (0..BITS)
                .filter(|bit| {
                    let (x, y) = (at(bit * BLOCK + BLOCK / 2), at(BLOCK / 2));
                    plane
                        .as_ref()
                        .is_ok_and(|plane| plane[y * stride + x] > 128)
                })
                .fold(0usize, |n, bit| n | 1 << bit);
            shown.lock().unwrap().push((n, now, width as i32));
            gst::PadProbeReturn::Ok
        });
    }

    let mut rates = Vec::new();
    while Instant::now() < end {
        std::thread::sleep(Duration::from_millis(50));
        if start.elapsed().as_secs() as usize >= rates.len() {
            rates.push(capture.encoder_bitrate().unwrap_or(0) / 1000);
        }
    }
    let touches = touches.join().unwrap();
    pusher.join().unwrap();
    line.join().unwrap();
    hand.join().unwrap();
    let (sent, shown) = (sent.lock().unwrap().clone(), shown.lock().unwrap().clone());
    let delay = |(n, at, _): &(usize, Instant, i32)| {
        Some(at.duration_since(*sent.get(n)?).as_secs_f64() * 1e3)
    };
    for second in 0..seconds {
        let here: Vec<_> = shown
            .iter()
            .filter(|(_, at, _)| at.duration_since(start).as_secs() as usize == second)
            .collect();
        let slowest = here.iter().filter_map(|f| delay(f)).fold(0.0, f64::max);
        eprintln!(
            "WEAK {second:>3} s  {:>2} frames  {:>4} wide  oldest {slowest:>5.0} ms  asked {:>5} kbps",
            here.len(),
            here.last().map_or(0, |f| f.2),
            rates.get(second).copied().unwrap_or(0),
        );
    }
    let gaps: Vec<f64> = shown
        .windows(2)
        .map(|two| two[1].1.duration_since(two[0].1).as_secs_f64() * 1e3)
        .collect();
    let frozen = gaps.iter().filter(|gap| **gap > 1000.0);
    eprintln!(
        "WEAK first picture {} ms; {} frames shown of {}; {} freezes over 1 s, {:.1} s in all",
        shown
            .first()
            .map_or(0, |(_, at, _)| at.duration_since(start).as_millis()),
        shown.len(),
        sent.len(),
        frozen.clone().count(),
        frozen.sum::<f64>() / 1000.0
    );
    spread(
        "age of the picture",
        shown.iter().filter_map(delay).collect(),
    );
    spread("between two pictures", gaps);
    spread("a touch reaches this computer", touches);
    let _ = capture.stop();
    offerer.close();
    answerer.close();
}
