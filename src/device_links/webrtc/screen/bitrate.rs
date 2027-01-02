//! The desktop share's bitrate and frame-rate controller: the link report from
//! the phone's receiver reports and the next bitrate and fps it gives.
//!
//! Sibling edges: `encoder` (start bitrate, setting the encoder's bitrate).

use super::super::beside::{self, Queue};
use super::load::{Load, Rate, Steady};
use super::pace::{arrivals, Line, Pace, EVERY};
use super::*;

/// Encoder bitrate bounds for the desktop screen.
pub(super) const MIN_BITRATE: u32 = 150_000;
pub(super) const MAX_BITRATE: u32 = 12_000_000;

/// What the phone's receiver reports say about the link, once a second.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct LinkReport {
    /// 0..1.
    pub(crate) loss: f64,
    pub(crate) rtt_ms: Option<f64>,
    pub(crate) jitter_ms: Option<f64>,
}

/// The stream's counts so far, ours and (`lost`) the far side's.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct Totals {
    pub(super) bytes: u64,
    pub(super) packets: u64,
    pub(super) lost: i64,
}

impl Totals {
    /// The share lost since `before`. The report's own fraction is only about the time since the report before it:
    /// with one every 20 ms it said 0 % while a thousand packets went missing.
    pub(super) fn loss_since(&self, before: &Self) -> Option<f64> {
        let sent = self
            .packets
            .checked_sub(before.packets)
            .filter(|sent| *sent > 0)?;
        Some(((self.lost - before.lost).max(0) as f64 / sent as f64).min(1.0))
    }
}

/// Rate control on loss *and* delay: a queue building up (round trip above
/// the link's own baseline, or jitter) backs off before packets are lost.
/// Steps are small and smooth, except under real loss. `baseline_ms` is the
/// lowest round trip seen lately.
pub(super) fn next_bitrate(current: u32, report: &LinkReport, baseline_ms: f64) -> u32 {
    let queueing = report
        .rtt_ms
        .is_some_and(|rtt| rtt > baseline_ms * 1.5 + 20.0)
        || report
            .jitter_ms
            .is_some_and(|jitter| jitter > JITTER_QUEUE_MS);
    let factor = if report.loss > 0.10 {
        0.75
    } else if report.loss > 0.02 {
        0.92
    } else if queueing {
        0.90
    } else if report.rtt_ms.is_some_and(|rtt| rtt < 20.0) {
        // A clean link a LAN away: up to 8 Mbps in ~8 s, not ~25 s. At 5% a
        // second the phone's view stayed soft for its first half minute
        // (measured: target 2.0 to 5.0 Mbps over 20 s at 5-15 ms rtt).
        1.15
    } else {
        1.05
    };
    ((f64::from(current) * factor) as u32).clamp(MIN_BITRATE, MAX_BITRATE)
}

/// The receiver's jitter figure for video is inflated by how a frame's packets are paced (20-70 ms on a clean Wi-Fi
/// at 2 Mbps): only a real queue, over this, backs the rate off.
pub(super) const JITTER_QUEUE_MS: f64 = 120.0;

/// Jitter is only a congestion signal while real traffic flows. On a mostly still desktop a few packets a
/// second make the receiver's jitter figure swing 20-70 ms on a clean LAN; read as queueing it dragged the
/// target to 150-400 kbps with no loss at all (a blurry picture, and with the size governor a tiny one).
pub(super) const JITTER_TRUST_BPS: u64 = 1_000_000;

pub(super) fn trusted_report(mut report: LinkReport, sent_bps: u64) -> LinkReport {
    if sent_bps < JITTER_TRUST_BPS {
        report.jitter_ms = None;
    }
    report
}

/// Where a share starts when its first receiver report shows a clean link a
/// LAN away (round trip under 20 ms, nothing lost): the LAN start the phone's
/// own share uses, instead of climbing 2.5 to 8 Mbps over ~8 s of soft picture.
/// Any other first report keeps the cautious start. Once, from the first report.
pub(super) const LAN_START_BITRATE: u32 = 8_000_000;

/// S3: where a share starts when the ICE pair already says the phone is on the
/// local network (host/prflx on an attached subnet, as for a fast lane): the LAN
/// start at once, not 2.5 Mbps until the first report a second in.
pub(super) fn seeded_start_bitrate(current: u32, on_lan: bool) -> u32 {
    if on_lan {
        current.clamp(LAN_START_BITRATE, MAX_BITRATE)
    } else {
        current
    }
}

pub(super) fn first_report_bitrate(current: u32, report: &LinkReport) -> u32 {
    let clean_lan = report.loss < 0.005
        && report.rtt_ms.is_some_and(|rtt| rtt < 20.0)
        && report.jitter_ms.is_none_or(|jitter| jitter < 10.0);
    if clean_lan {
        current.clamp(LAN_START_BITRATE, MAX_BITRATE)
    } else {
        current
    }
}

/// What the last real loss taught about the link: the rate it delivered then.
/// Severe loss (over 25 %) jumps the target to 85 % of what got through (not 0.75x a second
/// for ten seconds down from a 12 Mbps target on a 1 Mbps link: measured, six
/// freezes and 50 % loss), and the climb back creeps near that ceiling (3 % a
/// second, not 15 %) instead of overshooting it again and again. The ceiling
/// is forgotten after 20 clean seconds and relaxes after that. Real traffic (400 kbps or more) must
/// have been flowing: a nearly silent stream says the *screen* was still, not that the link was
/// full, so then the plain step stands.
#[derive(Debug, Default)]
pub(super) struct LossMemory {
    pub(super) ceiling: Option<u32>,
    clean: u32,
}

pub(super) const CEILING_FORGET_SECONDS: u32 = 20;

impl LossMemory {
    pub(super) fn apply(
        &mut self,
        current: u32,
        proposed: u32,
        report: &LinkReport,
        sent_bps: u64,
    ) -> u32 {
        if report.loss > 0.02 {
            self.clean = 0;
            let delivered = (sent_bps as f64 * (1.0 - report.loss)) as u32;
            if sent_bps >= u64::from(MIN_BITRATE) && delivered >= MIN_BITRATE / 2 {
                let ceiling = delivered.clamp(MIN_BITRATE, MAX_BITRATE);
                self.ceiling = Some(ceiling);
                if report.loss > 0.10 {
                    return proposed
                        .min((f64::from(ceiling) * 0.85) as u32)
                        .max(MIN_BITRATE);
                }
            }
            return proposed;
        }
        self.clean += 1;
        let Some(ceiling) = self.ceiling else {
            return proposed;
        };
        if self.clean >= CEILING_FORGET_SECONDS {
            self.ceiling = None;
            return proposed;
        }
        if proposed > current && proposed > ceiling {
            return ((f64::from(current) * 1.03) as u32)
                .max(current)
                .min(proposed);
        }
        proposed
    }
}

/// How big and how fast the picture may be for the bitrate it has. A full
/// 1920x1080 frame cannot be coded in 400 kbps: measured on a 300 kbps link
/// the encoder sent 700-1200 kbps against that target, 50-75 % of it was
/// lost and the viewer's jitter buffer ran to 4.7 s. So the long side steps
/// down (100/75/50 %, never smaller: the minimum sharpness, text must stay legible) and the frame rate is capped as the target falls,
/// by pixels per second the rate can pay for ([`BITS_PER_PIXEL`]). A step down
/// is at once; a step up waits [`GOVERNOR_UP_SECONDS`] of room, one rung at a
/// time, so it never flaps. Nothing here names a device or a network.
#[derive(Debug)]
pub(super) struct Governor {
    level: usize,
}

pub(super) const SCALE_LEVELS: [f64; 3] = [1.0, 0.75, 0.5];
pub(super) const BITS_PER_PIXEL: f64 = 0.035;
pub(super) const GOVERNOR_UP_SECONDS: u32 = 5;

/// The frame rate cap the bitrate can carry: 8 below 300 kbps, 15 below 600 kbps, 30 below 1.5 Mbps.
pub(super) fn fps_cap_for(bitrate: u32, full_fps: i32) -> i32 {
    // Frames go before sharpness: a weak link gets fewer frames of a legible picture.
    let cap = if bitrate < 300_000 {
        8
    } else if bitrate < 600_000 {
        15
    } else if bitrate < 1_500_000 {
        30
    } else {
        full_fps
    };
    cap.clamp(1, full_fps.max(1))
}

/// The size at a rung: even numbers, the aspect ratio kept.
pub(super) fn scaled_size(width: i32, height: i32, level: usize) -> (i32, i32) {
    let scale = SCALE_LEVELS[level.min(SCALE_LEVELS.len() - 1)];
    let even = |value: i32| (((f64::from(value) * scale).round() as i32).max(2)) & !1;
    (even(width), even(height))
}

impl Governor {
    pub(super) fn new() -> Self {
        Self { level: 0 }
    }

    /// The best rung the bitrate pays for at `full` size and fps.
    fn wanted(bitrate: u32, width: i32, height: i32, full_fps: i32) -> usize {
        // Desktop content seldom changes more than 30 times a second whatever the cap: counting 60 halved
        // the picture of a healthy 2.5 Mbps link from the first second (text went soft).
        let fps = f64::from(fps_cap_for(bitrate, full_fps).min(30));
        (0..SCALE_LEVELS.len())
            .find(|level| {
                let (w, h) = scaled_size(width, height, *level);
                f64::from(w) * f64::from(h) * fps * BITS_PER_PIXEL <= f64::from(bitrate)
            })
            .unwrap_or(SCALE_LEVELS.len() - 1)
    }

    /// One call a second: the new size when the rung changed.
    pub(super) fn step(
        &mut self,
        bitrate: u32,
        width: i32,
        height: i32,
        full_fps: i32,
        up_streak: &mut u32,
    ) -> Option<(i32, i32)> {
        let wanted = Self::wanted(bitrate, width, height, full_fps);
        if wanted > self.level {
            self.level = wanted;
            *up_streak = 0;
        } else if wanted < self.level {
            *up_streak += 1;
            if *up_streak < GOVERNOR_UP_SECONDS {
                return None;
            }
            self.level -= 1;
            *up_streak = 0;
        } else {
            *up_streak = 0;
            return None;
        }
        Some(scaled_size(width, height, self.level))
    }
}

/// The quantizer ceiling for a target: 50 keeps screen text clean; a weak link may go a little coarser (56), and only
/// one that would need most of a second for a single picture all the way: a still screen sharpens again.
pub(super) fn max_quantizer_for(bitrate: u32) -> u32 {
    if bitrate >= 1_000_000 {
        50
    } else if bitrate >= 500_000 {
        56
    } else {
        63
    }
}

/// Seconds of a condition before the frame rate changes, so it never flaps.
pub(super) const FPS_HOLD_SECONDS: u32 = 5;

/// The second rung after bitrate: when even the lowest bitrate still loses
/// packets, fewer frames give each one more bits (text stays sharp, motion
/// gets choppier); when the link is clean again with room to spare, the full
/// rate (`full`, what the phone asked for) returns. Counts consecutive
/// seconds of each condition in `streak`.
pub(super) fn next_fps(
    current: i32,
    full: i32,
    bitrate: u32,
    fraction_lost: f64,
    streak: &mut u32,
) -> i32 {
    let reduced = (full / 2).max(10).min(full);
    let wants_lower = current == full && bitrate == MIN_BITRATE && fraction_lost > 0.02;
    let wants_higher = current == reduced
        && current != full
        && bitrate >= START_BITRATE / 2
        && fraction_lost < 0.02;
    if wants_lower || wants_higher {
        *streak += 1;
    } else {
        *streak = 0;
    }
    if *streak < FPS_HOLD_SECONDS {
        return current;
    }
    *streak = 0;
    if wants_lower {
        reduced
    } else {
        full
    }
}

/// A far side that reports arrivals does it many times a second: this long without one, the line is choked.
const SILENCE: std::time::Duration = std::time::Duration::from_millis(600);

/// Once a second, reads the phone's receiver reports from `webrtcbin` stats
/// and steers the encoder's bitrate, then the frame rate through
/// [`Rate`] (no caps pin the rate, so nothing has to
/// renegotiate). Debug builds log a stats line every 2 s. Holds only weak
/// references, so it ends with the pipeline; the returned flag ends it with
/// the capture.
#[allow(clippy::too_many_arguments)]
pub(super) fn spawn_bitrate_controller(
    webrtcbin: &gst::Element,
    encoder: &gst::Element,
    rate: Arc<Rate>,
    filter: &gst::Element,
    full_fps: i32,
    chain_stats: ChainStats,
    ssrc: Option<u32>,
    on_lan: Arc<AtomicBool>,
    pace: Arc<Pace>,
) -> Arc<AtomicBool> {
    let stop = Arc::new(AtomicBool::new(false));
    let load = Load::default();
    load.watch(encoder);
    let (webrtcbin, encoder, filter, flag) = (
        webrtcbin.downgrade(),
        encoder.downgrade(),
        filter.downgrade(),
        Arc::clone(&stop),
    );
    let spawned = std::thread::Builder::new()
        .name("desklink-screen-rate".to_string())
        .spawn(move || {
            let mut bitrate = START_BITRATE;
            let mut fps = full_fps;
            let mut streak = 0;
            let mut steady = Steady::new(full_fps);
            let mut held = full_fps;
            let mut baseline_ms = f64::MAX;
            let mut tick = 0u64;
            let mut last_bytes = None;
            let mut silent_logged = false;
            let mut full_size: Option<(i32, i32)> = None;
            let mut first_report = true;
            let mut memory = LossMemory::default();
            let mut governor = Governor::new();
            let mut up_streak = 0u32;
            let mut quantizer = max_quantizer_for(START_BITRATE);
            let mut before: Option<Totals> = None;
            let mut line = Line::new(START_BITRATE);
            let mut last_arrivals = None;
            let mut repairs_held = false;
            let mut heard = (std::time::Instant::now(), 0);
            // The round trip, once a second: a still picture's few packets show no queue.
            let mut waits = Queue::None;
            pace.set(line.send_at());
            while !flag.load(Ordering::Relaxed) {
                // The line is read five times a second, the rest is judged once.
                for reading in 0..5 {
                    std::thread::sleep(EVERY);
                    if tick == 0 && reading == 0 && on_lan.load(Ordering::Relaxed) {
                        line = Line::on_lan(seeded_start_bitrate(START_BITRATE, true));
                        pace.set(line.send_at());
                    }
                    let (Some(webrtcbin), Some(_)) = (webrtcbin.upgrade(), encoder.upgrade())
                    else {
                        return;
                    };
                    repairs_held = repairs_held || pace.hold_repairs(&webrtcbin);
                    // Without new packets the last reading stands there unchanged.
                    let queue = match arrivals(&webrtcbin).filter(|now| last_arrivals != Some(*now)) {
                        Some(now) => {
                            last_arrivals = Some(now);
                            heard = (std::time::Instant::now(), pace.left());
                            let queue = line.read(&now);
                            debug_log!("[DeskLink] screen-line: {line:?} from {now:?}");
                            queue
                        }
                        None if last_arrivals.is_some()
                            && heard.0.elapsed() > SILENCE
                            && pace.left() > heard.1 + 15 =>
                        {
                            heard = (std::time::Instant::now(), pace.left());
                            line.silent();
                            debug_log!("[DeskLink] screen-line: {line:?}, nothing heard");
                            Queue::Full
                        }
                        None => {
                            beside::picture_says(line.bps(), waits);
                            continue;
                        }
                    };
                    beside::picture_says(line.bps(), if waits == Queue::Full { waits } else { queue });
                    pace.set(line.send_at());
                    let next = line.for_the_encoder();
                    if next.abs_diff(bitrate) > bitrate / 20 {
                        bitrate = next;
                        pace.encode_at(bitrate);
                    }
                }
                tick += 1;
                let even = steady.step(load.take());
                // S3: the capture was told the phone is on the LAN (the encoder already
                // runs at the seeded rate); the controller's own state follows.
                if tick == 1 && last_arrivals.is_none() && on_lan.load(Ordering::Relaxed) {
                    bitrate = seeded_start_bitrate(bitrate, true);
                    quantizer = max_quantizer_for(bitrate);
                }
                let (Some(webrtcbin), Some(encoder)) = (webrtcbin.upgrade(), encoder.upgrade())
                else {
                    break;
                };
                let (mut report, totals) = match link_report(&webrtcbin, ssrc) {
                    Ok(report) => report,
                    Err(why) => {
                        // Once per share: reopened shares on a phone logged
                        // no stats at all, and nothing said why (F8 follow-up).
                        if !silent_logged && tick >= 5 {
                            silent_logged = true;
                            debug_log!("[DeskLink] screen-stats: none yet, {why}");
                        }
                        continue;
                    }
                };
                if let Some(rtt) = report.rtt_ms {
                    // The baseline follows a link that got slower for good.
                    baseline_ms = (baseline_ms * 1.01).min(rtt);
                    waits = if rtt > baseline_ms + 60.0 { Queue::Full } else { Queue::None };
                }
                let bytes_sent = totals.bytes;
                let since = before.replace(totals).unwrap_or(totals);
                let sent_bps = bytes_sent.saturating_sub(since.bytes) * 8;
                report.loss = totals.loss_since(&since).unwrap_or(report.loss);
                let report = trusted_report(report, sent_bps);
                // A far side that reports no arrivals: loss and delay, once a second, have to do.
                if last_arrivals.is_none() {
                    let next = if std::mem::take(&mut first_report) {
                        first_report_bitrate(bitrate, &report)
                    } else {
                        next_bitrate(bitrate, &report, baseline_ms)
                    };
                    let next = memory.apply(bitrate, next, &report, sent_bps);
                    if next != bitrate {
                        bitrate = next;
                        pace.encode_at(bitrate);
                    }
                    pace.set(f64::from(bitrate) * 2.5);
                }
                let next = next_fps(fps, full_fps, bitrate, report.loss, &mut streak);
                fps = next;
                let hold = next.min(fps_cap_for(bitrate, full_fps)).min(even);
                if hold != held {
                    held = hold;
                    rate.set(held);
                }
                let wanted_quantizer = max_quantizer_for(bitrate);
                if wanted_quantizer != quantizer {
                    quantizer = wanted_quantizer;
                    set_if_present(&encoder, "max-quantizer", &quantizer.to_string());
                }
                if let Some(filter) = filter.upgrade() {
                    resize_if_needed(&filter, &mut governor, bitrate, full_fps, &mut up_streak, &mut full_size);
                }
                if crate::debug_logging() && tick % 2 == 0 {
                    // The byte count is the stream's, not this share's: the
                    // first line of a second share counted the first one too.
                    let kbps = bytes_sent.saturating_sub(last_bytes.unwrap_or(bytes_sent)) * 8 / 2 / 1000;
                    debug_log!(
                        "[DeskLink] screen-stats: sent {kbps} kbps, target {} kbps, fps cap {held}, loss {:.1}%, rtt {} ms, jitter {} ms, {}",
                        bitrate / 1000,
                        report.loss * 100.0,
                        report.rtt_ms.map_or("?".to_string(), |rtt| format!("{rtt:.1}")),
                        report.jitter_ms.map_or("?".to_string(), |jitter| format!("{jitter:.0}")),
                        chain_stats.line()
                    );
                }
                if tick % 2 == 0 || last_bytes.is_none() {
                    last_bytes = Some(bytes_sent);
                }
            }
        });
    if let Err(error) = spawned {
        eprintln!("[DeskLink] Screen bitrate control unavailable: {error}");
    }
    stop
}

/// Applies the governor's rung to the encoder's caps filter: its width and
/// height, the format and the rest kept. The first call reads the full size
/// from the filter itself; a filter with no size (nothing to scale) is left alone.
fn resize_if_needed(
    filter: &gst::Element,
    governor: &mut Governor,
    bitrate: u32,
    full_fps: i32,
    up_streak: &mut u32,
    full_size: &mut Option<(i32, i32)>,
) {
    let Some(caps) = filter.property::<Option<gst::Caps>>("caps") else {
        return;
    };
    let Some(structure) = caps.structure(0) else {
        return;
    };
    let (Ok(width), Ok(height)) = (
        structure.get::<i32>("width"),
        structure.get::<i32>("height"),
    ) else {
        return;
    };
    let (full_w, full_h) = *full_size.get_or_insert((width, height));
    if let Some((new_w, new_h)) = governor.step(bitrate, full_w, full_h, full_fps, up_streak) {
        let mut caps = caps.copy();
        if let Some(structure) = caps.make_mut().structure_mut(0) {
            structure.set("width", new_w);
            structure.set("height", new_h);
        }
        filter.set_property("caps", &caps);
        debug_log!(
            "[DeskLink] screen size {full_w}x{full_h} -> {new_w}x{new_h} for {} kbps",
            bitrate / 1000
        );
    }
}

/// The phone's receiver reports (the worst of them) and the bytes sent so
/// far, from `webrtcbin` stats; otherwise why there are none. Waits at most
/// [`STATS_WAIT`], like the peer's own stats read: an unanswered request
/// used to hold the controller for the rest of the share.
fn link_report(
    webrtcbin: &gst::Element,
    ssrc: Option<u32>,
) -> Result<(LinkReport, Totals), &'static str> {
    let (sender, receiver) = std::sync::mpsc::channel();
    let promise = gst::Promise::with_change_func(move |reply| {
        let _ = sender.send(reply.ok().flatten().map(|stats| stats.to_owned()));
    });
    webrtcbin.emit_by_name::<()>("get-stats", &[&None::<gst::Pad>, &promise]);
    let reply = match receiver.recv_timeout(STATS_WAIT) {
        Ok(Some(reply)) => reply,
        Ok(None) => return Err("webrtcbin answered the stats request with nothing"),
        Err(_) => return Err("webrtcbin did not answer the stats request"),
    };
    let mut report = LinkReport::default();
    let mut totals = Totals::default();
    let mut any = false;
    for stats in reply
        .iter()
        .filter_map(|(_, value)| value.get::<gst::Structure>().ok())
    {
        match stats.name().as_str() {
            "remote-inbound-rtp" => {
                any = true;
                if let Ok(lost) = stats.get::<f64>("fraction-lost") {
                    report.loss = report.loss.max(lost);
                }
                totals.lost += stats.get::<i64>("packets-lost").unwrap_or(0);
                if let Ok(rtt) = stats.get::<f64>("round-trip-time") {
                    let ms = rtt * 1000.0;
                    report.rtt_ms = Some(report.rtt_ms.map_or(ms, |known: f64| known.max(ms)));
                }
                if let Ok(jitter) = stats.get::<f64>("jitter") {
                    let ms = jitter * 1000.0;
                    report.jitter_ms =
                        Some(report.jitter_ms.map_or(ms, |known: f64| known.max(ms)));
                }
            }
            "outbound-rtp" => {
                totals.bytes += stats.get::<u64>("bytes-sent").unwrap_or(0);
                totals.packets += stats.get::<u64>("packets-sent").unwrap_or(0);
            }
            _ => {}
        }
    }
    if any {
        return Ok((report, totals));
    }
    // webrtcbin finds a sender by its SSRC map, and drops the entry when the
    // sender times out between two shares; a reused `screen_ssrc` is never
    // added back, so every share after the first had no stats at all (F12).
    // rtpbin's own session still holds the source and the phone's reports.
    ssrc.and_then(|ssrc| session_report(webrtcbin, ssrc))
        .ok_or("no receiver report from the phone for the screen stream")
}

/// The phone's last report about `ssrc`, from `webrtcbin`'s rtpbin session.
fn session_report(webrtcbin: &gst::Element, ssrc: u32) -> Option<(LinkReport, Totals)> {
    let rtpbin = webrtcbin.downcast_ref::<gst::Bin>()?.by_name("rtpbin")?;
    // Max-bundle: every section is session 0.
    let session =
        rtpbin.emit_by_name::<Option<gst::glib::Object>>("get-internal-session", &[&0u32])?;
    let stats = session.property::<gst::Structure>("stats");
    let sources = stats.get::<gst::glib::ValueArray>("source-stats").ok()?;
    report_for_source(
        sources
            .iter()
            .filter_map(|value| value.get::<gst::Structure>().ok()),
        ssrc,
    )
}

/// An rtpbin source-stats entry for our own `ssrc` turned into a report,
/// once the phone has sent one (`have-rb`). GStreamer 1.24 keeps that report
/// on the phone's source instead (`rb-ssrc` naming ours), so that is read
/// when ours has none.
pub(super) fn report_for_source(
    sources: impl Iterator<Item = gst::Structure>,
    ssrc: u32,
) -> Option<(LinkReport, Totals)> {
    let sources: Vec<gst::Structure> = sources.collect();
    let source = sources.iter().find(|source| {
        source.get::<u32>("ssrc").ok() == Some(ssrc)
            && source.get::<bool>("internal").unwrap_or(false)
    })?;
    let about_ours = sources.iter().filter(|other| {
        !other.get::<bool>("internal").unwrap_or(true)
            && other.get::<u32>("rb-ssrc").ok() == Some(ssrc)
    });
    let rb = std::iter::once(source)
        .chain(about_ours)
        .find(|source| source.get::<bool>("have-rb").unwrap_or(false))?;
    let clock_rate = source
        .get::<i32>("clock-rate")
        .ok()
        .filter(|rate| *rate > 0)
        .unwrap_or(90_000);
    let report = LinkReport {
        loss: f64::from(rb.get::<u32>("rb-fractionlost").unwrap_or(0)) / 256.0,
        // NTP short format: 1/65536 s.
        rtt_ms: rb
            .get::<u32>("rb-round-trip")
            .ok()
            .filter(|rtt| *rtt > 0)
            .map(|rtt| f64::from(rtt) * 1000.0 / 65536.0),
        jitter_ms: rb
            .get::<u32>("rb-jitter")
            .ok()
            .map(|jitter| f64::from(jitter) * 1000.0 / f64::from(clock_rate)),
    };
    let totals = Totals {
        bytes: source.get::<u64>("octets-sent").unwrap_or(0),
        packets: source.get::<u64>("packets-sent").unwrap_or(0),
        lost: i64::from(rb.get::<i32>("rb-packetslost").unwrap_or(0)),
    };
    Some((report, totals))
}

/// Longest the rate controller waits for `webrtcbin`'s stats.
const STATS_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

/// Debug logging only: what the encoder is handed, makes and is asked for,
/// so a choppy or frozen picture on the phone can be traced to its stage.
#[derive(Clone, Default)]
pub(super) struct ChainStats {
    /// Frames offered to the encoder's queue (more than `encoded`: the
    /// one-frame leaky queue dropped the rest).
    offered: Arc<AtomicU64>,
    encoded: Arc<AtomicU64>,
    pub(super) keyframes: Arc<AtomicU64>,
    /// `GstForceKeyUnit` requests (the phone's PLI/FIR) reaching the encoder.
    pub(super) key_requests: Arc<AtomicU64>,
    /// Since the last line, per frame: from its capture to the encoder, in the encoder, sending the one before
    /// (µs each), and its bytes. Uneven steps are what the phone's jitter buffer has to wait out.
    steps: Arc<Mutex<[Step; 4]>>,
    /// The time between two pictures as captured, as offered to the queue and as encoded: where they become uneven.
    beats: Arc<Mutex<[Beat; 3]>>,
}

/// When the last one was (µs), how many gaps there were, their sum and the sum of their squares (ms).
#[derive(Clone, Copy, Default)]
struct Beat(Option<u64>, f64, f64, f64);

impl Beat {
    fn add(&mut self, at: u64) {
        if let Some(last) = self.0.replace(at) {
            let gap = at.saturating_sub(last) as f64 / 1000.0;
            *self = Self(self.0, self.1 + 1.0, self.2 + gap, self.3 + gap * gap);
        }
    }

    /// How far the gaps are from being even, in ms.
    fn spread(self) -> f64 {
        let (n, mean) = (self.1.max(1.0), self.2 / self.1.max(1.0));
        (self.3 / n - mean * mean).max(0.0).sqrt()
    }
}

/// How many, their sum and the largest.
#[derive(Clone, Copy, Default)]
struct Step(u64, u64, u64);

impl Step {
    fn add(&mut self, value: u64) {
        *self = Self(self.0 + 1, self.1 + value, self.2.max(value));
    }

    /// Average and largest, in thousands.
    fn line(self) -> String {
        format!("{}/{}", self.1 / self.0.max(1) / 1000, self.2 / 1000)
    }
}

impl ChainStats {
    pub(super) fn watch(
        &self,
        queue_sink: &Option<gst::Pad>,
        encoder: &gst::Element,
        pace: &Arc<Pace>,
    ) {
        let entered = Arc::new(Mutex::new(std::time::Instant::now()));
        if let Some(pad) = encoder.static_pad("sink") {
            let (steps, entered) = (Arc::clone(&self.steps), Arc::clone(&entered));
            let (clock, pace) = (encoder.downgrade(), Arc::clone(pace));
            pad.add_probe(gst::PadProbeType::BUFFER, move |_, info| {
                let captured = info.buffer().and_then(|buffer| buffer.pts());
                let now = clock
                    .upgrade()
                    .and_then(|encoder| encoder.current_running_time());
                if let (Some(captured), Some(now), Ok(mut steps)) = (captured, now, steps.lock()) {
                    steps[0].add(now.saturating_sub(captured).useconds());
                    steps[2].add(pace.took() * 1000);
                }
                if let Ok(mut entered) = entered.lock() {
                    *entered = std::time::Instant::now();
                }
                gst::PadProbeReturn::Ok
            });
        }
        let start = std::time::Instant::now();
        if let Some(pad) = queue_sink {
            let (offered, beats) = (Arc::clone(&self.offered), Arc::clone(&self.beats));
            pad.add_probe(gst::PadProbeType::BUFFER, move |_, info| {
                offered.fetch_add(1, Ordering::Relaxed);
                let captured = info.buffer().and_then(|buffer| buffer.pts());
                if let (Ok(mut beats), Some(captured)) = (beats.lock(), captured) {
                    beats[0].add(captured.useconds());
                    beats[1].add(start.elapsed().as_micros() as u64);
                }
                gst::PadProbeReturn::Ok
            });
        }
        let Some(pad) = encoder.static_pad("src") else {
            return;
        };
        let (encoded, keyframes) = (Arc::clone(&self.encoded), Arc::clone(&self.keyframes));
        let (steps, beats) = (Arc::clone(&self.steps), Arc::clone(&self.beats));
        pad.add_probe(gst::PadProbeType::BUFFER, move |_, info| {
            if let Some(gst::PadProbeData::Buffer(buffer)) = &info.data {
                encoded.fetch_add(1, Ordering::Relaxed);
                if let Ok(mut beats) = beats.lock() {
                    beats[2].add(start.elapsed().as_micros() as u64);
                }
                if let (Ok(entered), Ok(mut steps)) = (entered.lock(), steps.lock()) {
                    steps[1].add(entered.elapsed().as_micros() as u64);
                    steps[3].add(buffer.size() as u64);
                }
                if !buffer.flags().contains(gst::BufferFlags::DELTA_UNIT) {
                    keyframes.fetch_add(1, Ordering::Relaxed);
                }
            }
            gst::PadProbeReturn::Ok
        });
        let requests = Arc::clone(&self.key_requests);
        pad.add_probe(gst::PadProbeType::EVENT_UPSTREAM, move |_, info| {
            if let Some(gst::PadProbeData::Event(event)) = &info.data {
                if event
                    .structure()
                    .is_some_and(|s| s.name() == "GstForceKeyUnit")
                {
                    requests.fetch_add(1, Ordering::Relaxed);
                }
            }
            gst::PadProbeReturn::Ok
        });
    }

    fn line(&self) -> String {
        let [wait, encode, send, size] = self
            .steps
            .lock()
            .map(|mut steps| std::mem::take(&mut *steps))
            .unwrap_or_default();
        let beats = self
            .beats
            .lock()
            .map(|mut beats| {
                let now = *beats;
                beats
                    .iter_mut()
                    .for_each(|beat| *beat = Beat(beat.0, 0.0, 0.0, 0.0));
                now
            })
            .unwrap_or_default();
        let [captured, offered, encoded] = beats.map(Beat::spread);
        format!(
            "wait {} encode {} send {} ms, uneven {captured:.0}/{offered:.0}/{encoded:.0} ms, {} KB, offered {} encoded {} keyframes {} key requests {}",
            wait.line(),
            encode.line(),
            send.line(),
            size.line(),
            self.offered.load(Ordering::Relaxed),
            self.encoded.load(Ordering::Relaxed),
            self.keyframes.load(Ordering::Relaxed),
            self.key_requests.load(Ordering::Relaxed)
        )
    }
}
