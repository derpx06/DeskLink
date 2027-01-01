//! The speed of the line to the other device, and sending the picture no faster than that.
//!
//! The far side reports when each packet arrived (transport-wide congestion control). Packets that arrive slower than
//! they left stand in a queue on the way, and the speed they arrive at is the line's own ([`Line`]). The picture's
//! packets then leave at about that speed ([`Pace`]) instead of a frame at a time: on a 1 Mbps line a full picture of
//! text overflowed the queue, every overflow cost a new full picture, and 12 of 950 frames were seen.
//!
//! The wait is on the encoder's own thread. While it waits, the one-frame queue before the encoder keeps only the
//! newest picture, so nothing old is ever encoded and no queue grows here.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gst::prelude::*;

use super::super::beside::Queue;

/// Under this a picture is no use any more; over [`FREE`] nothing is held back.
const SLOWEST: f64 = 120_000.0;
const FREE: f64 = 40_000_000.0;
/// A change on the same network leaves at this until the line shows it carries less: at the speed the picture *needs*
/// (12 Mbps on a line that was hardly used), a window switch of 150 KB took 100 ms to leave.
const LAN_BURST: f64 = 36_000_000.0;
/// What the encoder may use of the line: the rest is for touches, sound, files and repairs.
const FOR_THE_PICTURE: f64 = 0.8;

/// How often the line is read.
pub(super) const EVERY: Duration = Duration::from_millis(200);

/// One reading of the far side's arrival reports, over the last fraction of a second.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Arrivals {
    pub(super) sent_bps: f64,
    pub(super) arrived_bps: f64,
    pub(super) packets: u32,
    /// 0..1.
    pub(super) lost: f64,
}

/// What the line carries, learnt from [`Arrivals`].
#[derive(Debug)]
pub(super) struct Line {
    bps: f64,
    /// What stands in the queue on the way, in ms: grows while packets arrive slower than they left.
    queued: f64,
    /// Readings in a row that said "full".
    full: u32,
    /// Nothing was heard from the line yet.
    unknown: bool,
    /// What it carried when it was last full: close to that, more is tried in small steps.
    carried: Option<f64>,
    /// On one network with the other device: the speed the picture starts at there; 0 elsewhere.
    lan: f64,
}

impl Line {
    pub(super) fn new(encoder_bps: u32) -> Self {
        Self {
            bps: f64::from(encoder_bps) / FOR_THE_PICTURE,
            queued: 0.0,
            full: 0,
            unknown: true,
            carried: None,
            lan: 0.0,
        }
    }

    pub(super) fn on_lan(encoder_bps: u32) -> Self {
        let line = Self::new(encoder_bps);
        Self {
            lan: line.bps,
            ..line
        }
    }

    /// One reading, [`EVERY`].
    pub(super) fn read(&mut self, now: &Arrivals) -> Queue {
        // Lost at random (a weak radio) is not a full line: what did arrive came as fast as it left.
        let slower = now.sent_bps * (1.0 - now.lost) / now.arrived_bps.max(1.0);
        // A few packets say nothing about a line. The count is no measure of it: it is the last report's alone, and a phone
        // reports every 50 ms, so under a megabit nothing it said was believed and the picture stayed as it was.
        let telling = now.arrived_bps > SLOWEST / 2.0;
        // Arriving as fast as sent, the queue shrinks by what the line carries beyond that.
        let fills = match self.carried {
            Some(carried) if !telling => (now.sent_bps / carried).min(1.0),
            Some(carried) if slower < 1.05 => (now.sent_bps / carried).min(slower),
            _ if telling => slower,
            _ => 1.0,
        };
        self.queued = (self.queued + (fills - 1.0) * EVERY.as_secs_f64() * 1e3).clamp(0.0, 2000.0);
        // (Not on the same network: a still screen's few packets tell nothing for its first second, and it was halved.)
        if self.unknown && now.arrived_bps == 0.0 && self.lan == 0.0 {
            // Packets arrive, too few yet to tell how fast: a good line has told by its second reading. At the full
            // starting speed the queue of a slow one held seconds by the time it did.
            self.full += 1;
            if self.full > 1 {
                self.bps = (self.bps * 0.5).max(SLOWEST);
            }
        }
        // On the same network a bad moment passes, but a still screen sends too little to show it: the picture stayed small
        // and soft until something moved. Back, in some seconds, to where it started, and no further.
        if self.bps < self.lan && self.queued < 30.0 && slower < 1.05 && now.lost < 0.05 {
            self.bps = (self.bps * 1.05).min(self.lan);
        }
        if !telling {
            return Queue::None;
        }
        self.unknown = false;
        // More arrives, and as fast as it left, than the line carried when it was full: it got better.
        if slower < 1.05
            && self
                .carried
                .is_some_and(|carried| now.arrived_bps > carried * 1.15)
        {
            self.carried = None;
            self.queued = 0.0;
        }
        // One late or lost packet of a still screen's few is not a full line; a real one shows as a queue at once.
        let used = now.sent_bps > self.bps * 0.3;
        let full =
            (used && (slower > 1.25 || now.lost > 0.15)) || (self.queued > 100.0 && slower > 1.05);
        if full {
            self.full += 1;
            // Under its speed, so the queue runs empty. A single reading may be a hiccup of the radio, and in one next
            // to nothing arrives.
            let least = self.bps * if self.full < 2 { 0.6 } else { 0.35 };
            self.carried = Some(now.arrived_bps.max(least));
            self.bps = self.bps.min((now.arrived_bps * 0.85).max(least));
        } else if self.queued < 30.0 {
            self.full = 0;
            // Only a line that was used has shown that it carries more.
            if now.sent_bps > self.bps * 0.6 {
                let near = |carried| (carried * 0.9..carried * 1.25).contains(&self.bps);
                self.bps *= if self.carried.is_some_and(near) {
                    1.02
                } else {
                    1.12
                };
            }
        }
        self.bps = self.bps.clamp(SLOWEST, FREE * 1.5);
        match self.queued {
            _ if full => Queue::Full,
            ..30.0 => Queue::None,
            _ => Queue::Some,
        }
    }

    pub(super) fn bps(&self) -> f64 {
        self.bps
    }

    /// Packets went out and nothing was heard of them.
    pub(super) fn silent(&mut self) {
        self.full += 1;
        self.bps = (self.bps * 0.7).max(SLOWEST);
    }

    pub(super) fn for_the_encoder(&self) -> u32 {
        ((self.bps * FOR_THE_PICTURE) as u32).clamp(super::MIN_BITRATE, super::MAX_BITRATE)
    }

    /// A little over the line's speed: a line that carries more than was thought shows it. Not while it is full.
    /// The very first picture goes quickly: a good line shows it at once, and it fits the queue of a slow one.
    pub(super) fn send_at(&self) -> f64 {
        let over = match self {
            Self { full: 1.., .. } => 1.0,
            Self { unknown: true, .. } => 3.0,
            _ => 1.2,
        };
        let burst = match self.carried {
            _ if self.lan == 0.0 || self.full > 0 => 0.0,
            Some(carried) => (carried * 0.85).min(LAN_BURST),
            None => LAN_BURST,
        };
        (self.bps * over).max(burst)
    }
}

/// Lets the picture's packets go at a set speed.
#[derive(Debug, Default)]
pub(super) struct Pace {
    /// Bits a second; 0 is as fast as they come.
    bps: AtomicU64,
    ended: AtomicBool,
    /// A picture is being handed on, packet by packet.
    sending: AtomicBool,
    /// Packets that left.
    left: AtomicU64,
    /// What the encoder should make, in bits a second.
    encode_at: AtomicU64,
    /// How long the last picture took to leave, in ms.
    took: AtomicU64,
    /// Bytes sent again since the last packet: they take the picture's time.
    repaired: AtomicU64,
    /// When the last full picture had gone out, and whether one is wanted since.
    full_picture: Mutex<Option<Instant>>,
}

impl Pace {
    pub(super) fn set(&self, bps: f64) {
        let bps = if bps >= FREE { 0 } else { bps as u64 };
        self.bps.store(bps, Ordering::Relaxed);
    }

    /// The share ends: nothing waits any more.
    pub(super) fn end(&self) {
        self.ended.store(true, Ordering::Relaxed);
    }

    /// Waits until no picture is being handed on. [`Self::hold`] does that inside a probe, and GStreamer calls a pad
    /// idle meanwhile: an ending share then shut down elements whose thread was still parked in a stalled connection,
    /// and hung. Only for a pad already unlinked: the next picture finds no way on and leaves at once.
    pub(super) fn wait_until_sent(&self, until: Instant) -> bool {
        while self.sending.load(Ordering::SeqCst) {
            if Instant::now() >= until {
                return false;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        true
    }

    pub(super) fn encode_at(&self, bps: u32) {
        self.encode_at.store(u64::from(bps), Ordering::Relaxed);
    }

    /// The rate that keeps the next picture small enough to leave in [`ONE_PICTURE`]. An encoder that had to wait
    /// counts the time as saved up, and makes a picture as large as the wait was long: each then held up the next one,
    /// at 150 KB and two seconds a piece on a 1 Mbps line.
    fn next_picture(&self) -> u32 {
        let rate = self.encode_at.load(Ordering::Relaxed) as f64;
        let took = Duration::from_millis(self.took.load(Ordering::Relaxed)).max(ONE_PICTURE);
        ((rate * ONE_PICTURE.as_secs_f64() / took.as_secs_f64()) as u32).max(30_000)
    }

    /// Gives `encoder` its rate, before each picture.
    pub(super) fn steer(self: &Arc<Self>, encoder: &gst::Element) {
        let Some(pad) = encoder.static_pad("sink") else {
            return;
        };
        let pace = Arc::clone(self);
        let (encoder, given) = (encoder.downgrade(), AtomicU64::new(0));
        let rough = AtomicBool::new(false);
        pad.add_probe(gst::PadProbeType::BUFFER, move |_, _| {
            let (next, before) = (pace.next_picture(), given.load(Ordering::Relaxed) as u32);
            if pace.encode_at.load(Ordering::Relaxed) > 0 && next.abs_diff(before) > before / 20 {
                if let Some(encoder) = encoder.upgrade() {
                    super::set_encoder_bitrate(&encoder, next);
                    given.store(u64::from(next), Ordering::Relaxed);
                }
            }
            // After a long wait everything has moved and the picture has to be drawn anew: roughly, so the wait is not
            // passed on to the next one. It sharpens as soon as pictures are quick again.
            let late = pace.took.load(Ordering::Relaxed) > 2 * ONE_PICTURE.as_millis() as u64;
            if rough.swap(late, Ordering::Relaxed) != late {
                if let Some(encoder) = encoder.upgrade() {
                    let least = if late {
                        63
                    } else {
                        super::max_quantizer_for(pace.encode_at.load(Ordering::Relaxed) as u32)
                    };
                    super::set_if_present(&encoder, "max-quantizer", &least.to_string());
                }
            }
            gst::PadProbeReturn::Ok
        });
    }

    pub(super) fn took(&self) -> u64 {
        self.took.load(Ordering::Relaxed)
    }

    pub(super) fn left(&self) -> u64 {
        self.left.load(Ordering::Relaxed)
    }

    fn wait(&self, due: &mut Instant, bytes: usize) {
        self.left.fetch_add(1, Ordering::Relaxed);
        let bps = self.bps.load(Ordering::Relaxed);
        if bps == 0 || self.ended.load(Ordering::Relaxed) {
            return;
        }
        // Up to 5 ms worth goes at once: sleeping per packet is not exact enough.
        let now = Instant::now();
        *due = (*due).max(now - Duration::from_millis(5));
        if *due > now {
            // In short naps, so an ending share is not held up.
            std::thread::sleep((*due - now).min(Duration::from_millis(100)));
        }
        let bytes = bytes as u64 + self.repaired.swap(0, Ordering::Relaxed);
        *due += Duration::from_secs_f64(bytes as f64 * 8.0 / bps as f64);
    }

    /// Lost packets are sent again behind [`Self::hold`], as fast as they are asked for. On a full line that is the
    /// queue's overflow asking for itself: 7.5 Mbps of repairs went into a 300 kbps line and nothing else came through.
    /// They get [`FOR_REPAIRS`] of the line; what is refused is asked for again or drawn anew. False: nothing sends
    /// repairs yet.
    pub(super) fn hold_repairs(self: &Arc<Self>, webrtcbin: &gst::Element) -> bool {
        let Some(bin) = webrtcbin.downcast_ref::<gst::Bin>() else {
            return true;
        };
        let mut found = false;
        for repairs in bin
            .iterate_all_by_element_factory_name("rtprtxsend")
            .into_iter()
            .flatten()
        {
            let Some(pad) = repairs.static_pad("src") else {
                continue;
            };
            found = true;
            let pace = Arc::clone(self);
            let budget = Mutex::new(Budget::new(Instant::now()));
            pad.add_probe(gst::PadProbeType::EVENT_UPSTREAM, move |_, info| {
                // The peer outlives its shares.
                if pace.ended.load(Ordering::Relaxed) {
                    return gst::PadProbeReturn::Remove;
                }
                let asked = matches!(&info.data, Some(gst::PadProbeData::Event(event))
                    if event.structure().is_some_and(|s| s.name() == "GstRTPRetransmissionRequest"));
                let bps = pace.bps.load(Ordering::Relaxed);
                if !asked || bps == 0 {
                    return gst::PadProbeReturn::Ok;
                }
                let mut budget = budget.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                if !budget.take(bps as f64 * FOR_REPAIRS, Instant::now()) {
                    return gst::PadProbeReturn::Drop;
                }
                pace.repaired.fetch_add(ONE_PACKET, Ordering::Relaxed);
                gst::PadProbeReturn::Ok
            });
        }
        found
    }

    /// Everything that leaves `payloader` leaves at this pace.
    pub(super) fn hold(self: &Arc<Self>, payloader: &gst::Pad) {
        let pace = Arc::clone(self);
        let due = Mutex::new(Instant::now());
        let kinds = gst::PadProbeType::BUFFER | gst::PadProbeType::BUFFER_LIST;
        payloader.add_probe(kinds, move |pad, info| {
            let mut due = due.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            match info.data.take() {
                Some(gst::PadProbeData::BufferList(list)) => {
                    // As one list the whole frame would leave at once.
                    let start = Instant::now();
                    pace.sending.store(true, Ordering::SeqCst);
                    info.flow_res = Ok(gst::FlowSuccess::Ok);
                    for packet in list.iter_owned() {
                        pace.wait(&mut due, packet.size());
                        let Some(next) = pad.peer() else {
                            info.flow_res = Err(gst::FlowError::NotLinked);
                            break;
                        };
                        if let Err(error) = next.chain(packet) {
                            info.flow_res = Err(error);
                            break;
                        }
                    }
                    pace.sending.store(false, Ordering::SeqCst);
                    let took = start.elapsed().as_millis() as u64;
                    pace.took.store(took, Ordering::Relaxed);
                    gst::PadProbeReturn::Handled
                }
                other => {
                    if let Some(gst::PadProbeData::Buffer(packet)) = &other {
                        pace.wait(&mut due, packet.size());
                    }
                    info.data = other;
                    gst::PadProbeReturn::Ok
                }
            }
        });
    }

    /// Answers the far side's calls for a full picture, but not one after the other: on a slow line the second call
    /// came while the first answer was still on its way, and was answered with another.
    pub(super) fn one_full_picture_at_a_time(self: &Arc<Self>, encoder: &gst::Element) {
        let Some(pad) = encoder.static_pad("src") else {
            return;
        };
        let pace = Arc::clone(self);
        pad.add_probe(gst::PadProbeType::BUFFER, move |_, info| {
            if let Some(gst::PadProbeData::Buffer(frame)) = &info.data {
                if !frame.flags().contains(gst::BufferFlags::DELTA_UNIT) {
                    let gone = pace.time_for(frame.size());
                    *pace.last() = Some(Instant::now() + gone);
                }
            }
            gst::PadProbeReturn::Ok
        });
        let pace = Arc::clone(self);
        pad.add_probe(gst::PadProbeType::EVENT_UPSTREAM, move |_, info| {
            let asked = matches!(&info.data, Some(gst::PadProbeData::Event(event))
                if event.structure().is_some_and(|s| s.name() == "GstForceKeyUnit"));
            let early = pace
                .last()
                .is_some_and(|gone| Instant::now() < gone + ANSWER_ARRIVES);
            if asked && early {
                gst::PadProbeReturn::Drop
            } else {
                gst::PadProbeReturn::Ok
            }
        });
    }

    fn last(&self) -> std::sync::MutexGuard<'_, Option<Instant>> {
        self.full_picture
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn time_for(&self, bytes: usize) -> Duration {
        match self.bps.load(Ordering::Relaxed) {
            0 => Duration::ZERO,
            bps => Duration::from_secs_f64(bytes as f64 * 8.0 / bps as f64),
        }
    }
}

/// What repairs may use of the line, and what one costs in bytes.
const FOR_REPAIRS: f64 = 0.25;
const ONE_PACKET: u64 = 1200;

/// So many packets a second, and up to half a second's worth at once: losses come in bursts.
#[derive(Debug)]
struct Budget {
    bits: f64,
    at: Instant,
}

impl Budget {
    fn new(at: Instant) -> Self {
        Self { bits: f64::MAX, at }
    }

    fn take(&mut self, bps: f64, now: Instant) -> bool {
        let one = ONE_PACKET as f64 * 8.0;
        let saved = bps * now.saturating_duration_since(self.at).as_secs_f64();
        self.bits = (self.bits + saved).min((bps * 0.5).max(one));
        self.at = now;
        let enough = self.bits >= one;
        if enough {
            self.bits -= one;
        }
        enough
    }
}

/// The most of the line's time one picture may take.
const ONE_PICTURE: Duration = Duration::from_millis(100);

/// How long after a full picture went out a call for one is still about the time before it.
const ANSWER_ARRIVES: Duration = Duration::from_millis(300);

/// The far side's newest arrival reports; `None` from one that sends none.
pub(super) fn arrivals(webrtcbin: &gst::Element) -> Option<Arrivals> {
    let rtpbin = webrtcbin.downcast_ref::<gst::Bin>()?.by_name("rtpbin")?;
    // Max-bundle: every section is session 0.
    let session = rtpbin.emit_by_name::<Option<gst::Element>>("get-session", &[&0u32])?;
    session.find_property("twcc-stats")?;
    let stats = session.property::<Option<gst::Structure>>("twcc-stats")?;
    Some(Arrivals {
        sent_bps: f64::from(stats.get::<u32>("bitrate-sent").ok()?),
        arrived_bps: f64::from(stats.get::<u32>("bitrate-recv").ok()?),
        packets: stats.get::<u32>("packets-recv").ok()?,
        lost: (stats.get::<f64>("packet-loss-pct").ok()? / 100.0).clamp(0.0, 1.0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A line of `carries` bits a second with a queue before it, fed at the pace [`Line`] asks for.
    struct Fake {
        carries: f64,
        queue: f64,
        holds: f64,
    }

    impl Fake {
        fn turn(&mut self, line: &mut Line, used: f64, noise: f64) {
            self.turn_of(line, used, noise, 20);
        }

        fn turn_of(&mut self, line: &mut Line, used: f64, noise: f64, packets: u32) {
            let every = EVERY.as_secs_f64();
            let sent = line.send_at() * used;
            let waiting = self.queue + sent * every;
            let out = waiting.min(self.carries * every);
            let kept = (waiting - out).min(self.holds);
            let lost = (waiting - out - kept) / (sent * every).max(1.0);
            let arrived = if waiting > self.carries * every {
                self.carries
            } else {
                sent
            };
            self.queue = kept;
            line.read(&Arrivals {
                sent_bps: sent,
                arrived_bps: arrived * noise,
                packets,
                lost: lost.clamp(0.0, 1.0),
            });
        }
    }

    fn run(line: &mut Line, fake: &mut Fake, seconds: usize) -> Vec<f64> {
        let turn = |at: usize| {
            fake.turn(line, 0.85, [1.0, 0.97, 1.03, 0.99, 1.02][at % 5]);
            line.bps
        };
        (0..seconds * 5).map(turn).collect()
    }

    /// A picture that took four times as long as one may: the next is asked for at a quarter of the rate.
    #[test]
    fn a_change_on_the_same_network_leaves_at_once_and_a_weak_one_is_not_flooded() {
        // Hardly used, as a desktop is: the first change still leaves at the network's speed, not at the picture's.
        let quiet = Arrivals {
            sent_bps: 2e6,
            arrived_bps: 2e6,
            packets: 60,
            lost: 0.0,
        };
        let (mut near, mut far) = (Line::on_lan(8_000_000), Line::new(8_000_000));
        near.read(&quiet);
        far.read(&quiet);
        assert!(near.send_at() >= 30e6, "{near:?}");
        assert!(far.send_at() <= 12.1e6, "elsewhere as before: {far:?}");
        // Wi-Fi that carries less says so, and is then sent what it carries.
        for carries in [5e6, 20e6] {
            let mut line = Line::on_lan(8_000_000);
            let mut fake = Fake {
                carries,
                queue: 0.0,
                holds: 2e6,
            };
            let speeds = run(&mut line, &mut fake, 20);
            let late = &speeds[speeds.len() - 25..];
            assert!(
                late.iter().all(|bps| *bps < carries * 1.6),
                "{carries}: {late:?}"
            );
            assert!(line.send_at() < carries * 1.6, "{carries}: {line:?}");
        }
    }

    #[test]
    fn a_still_picture_on_the_same_network_gets_sharp_again_by_itself() {
        let mut line = Line::on_lan(8_000_000);
        // Nothing told yet: a still screen's first second. Not taken for a slow line.
        let nothing = Arrivals {
            sent_bps: 0.0,
            arrived_bps: 0.0,
            packets: 2,
            lost: 0.0,
        };
        for _ in 0..5 {
            line.read(&nothing);
        }
        assert!(line.bps() >= 10e6 * 0.99, "{line:?}");
        let bad = Arrivals {
            sent_bps: 10e6,
            arrived_bps: 1e6,
            packets: 200,
            lost: 0.0,
        };
        for _ in 0..5 {
            line.read(&bad);
        }
        assert!(line.bps() < 3e6, "{line:?}");
        let still = Arrivals {
            sent_bps: 2e5,
            arrived_bps: 2e5,
            packets: 8,
            lost: 0.0,
        };
        for _ in 0..100 {
            line.read(&still);
        }
        assert!((9.9e6..=10.1e6).contains(&line.bps()), "{line:?}");
    }

    #[test]
    fn a_late_picture_makes_the_next_one_smaller() {
        let pace = Pace::default();
        pace.encode_at(1_000_000);
        assert_eq!(pace.next_picture(), 1_000_000);
        let one = ONE_PICTURE.as_millis() as u64;
        pace.took.store(one / 2, Ordering::Relaxed);
        assert_eq!(pace.next_picture(), 1_000_000, "an early one earns nothing");
        pace.took.store(one * 4, Ordering::Relaxed);
        assert_eq!(pace.next_picture(), 250_000);
        pace.took.store(one * 1000, Ordering::Relaxed);
        assert_eq!(pace.next_picture(), 30_000);
    }

    #[test]
    fn it_finds_what_a_line_carries_and_stays_there() {
        for carries in [300_000.0, 1_000_000.0, 8_000_000.0] {
            let mut line = Line::new(2_500_000);
            let mut fake = Fake {
                carries,
                queue: 0.0,
                holds: carries,
            };
            run(&mut line, &mut fake, 15);
            let later = run(&mut line, &mut fake, 60);
            let mean = later.iter().sum::<f64>() / later.len() as f64;
            assert!((0.7..1.25).contains(&(mean / carries)), "{carries}: {mean}");
            let least = later.iter().copied().fold(f64::MAX, f64::min);
            assert!(least > carries * 0.5, "{carries}: down to {least}");
        }
    }

    #[test]
    fn it_follows_a_line_that_gets_worse_and_better_again() {
        let mut line = Line::new(8_000_000);
        let mut fake = Fake {
            carries: 8e6,
            queue: 0.0,
            holds: 1e6,
        };
        run(&mut line, &mut fake, 10);
        fake.carries = 500_000.0;
        run(&mut line, &mut fake, 3);
        assert!(line.bps < 700_000.0, "{}", line.bps);
        run(&mut line, &mut fake, 10);
        fake.carries = 8e6;
        run(&mut line, &mut fake, 12);
        assert!(line.bps > 5e6, "{}", line.bps);
    }

    #[test]
    fn a_line_slow_to_tell_its_speed_is_taken_for_a_slow_one() {
        let nothing_yet = Arrivals {
            sent_bps: 0.0,
            arrived_bps: 0.0,
            packets: 9,
            lost: 0.0,
        };
        let mut line = Line::new(2_500_000);
        let start = line.bps;
        line.read(&nothing_yet);
        assert_eq!(line.bps, start);
        line.read(&nothing_yet);
        line.read(&nothing_yet);
        assert!(line.bps < start / 3.0);
    }

    #[test]
    fn repairs_stay_within_their_share() {
        let start = Instant::now();
        let mut budget = Budget::new(start);
        let asked = |ms: u64| budget.take(75_000.0, start + Duration::from_millis(ms));
        let sent = (0..10_000).map(asked).filter(|sent| *sent).count();
        // Ten seconds at 75 kbps, and the half second at the start.
        assert!((75..=83).contains(&sent), "{sent}");
    }

    #[test]
    fn packets_lost_at_random_do_not_slow_it_down() {
        let mut line = Line::new(8_000_000);
        for _ in 0..100 {
            let sent = line.send_at() * 0.8;
            line.read(&Arrivals {
                sent_bps: sent,
                arrived_bps: sent * 0.95,
                packets: 40,
                lost: 0.05,
            });
        }
        assert!(line.for_the_encoder() >= 8_000_000);
    }

    /// What a phone reports of a line under a megabit: two or three packets at a time.
    #[test]
    fn a_phones_small_reports_count_too() {
        let mut line = Line::new(2_500_000);
        let mut fake = Fake {
            carries: 400_000.0,
            queue: 0.0,
            holds: 4e5,
        };
        let turn = |line: &mut Line, fake: &mut Fake| {
            fake.turn_of(line, 0.85, 1.0, 2);
        };
        (0..75).for_each(|_| turn(&mut line, &mut fake));
        assert!(line.bps < 600_000.0, "{}", line.bps);
        fake.carries = 8e6;
        (0..100).for_each(|_| turn(&mut line, &mut fake));
        assert!(line.bps > 4e6, "{}", line.bps);
    }

    #[test]
    fn a_hiccup_while_little_is_sent_does_not_slow_a_good_line() {
        let mut line = Line::new(8_000_000);
        let before = line.bps;
        for _ in 0..3 {
            line.read(&Arrivals {
                sent_bps: 250_000.0,
                arrived_bps: 190_000.0,
                packets: 6,
                lost: 0.2,
            });
        }
        assert_eq!(line.bps, before);
    }

    #[test]
    fn a_still_screen_says_nothing_about_the_line() {
        let mut line = Line::new(8_000_000);
        let before = line.bps;
        for _ in 0..100 {
            line.read(&Arrivals {
                sent_bps: 40_000.0,
                arrived_bps: 40_000.0,
                packets: 6,
                lost: 0.0,
            });
        }
        assert_eq!(line.bps, before);
    }
}
