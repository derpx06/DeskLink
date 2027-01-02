//! Whether this computer keeps up with the picture rate it was asked for.
//!
//! The one-frame queue before the encoder keeps the newest picture. When the encoder needs longer than the time between
//! two pictures, which of them survive is chance: 681 pictures of a window being moved came out as 558 at uneven times,
//! which looks worse than an even 30 a second. So a rate the encoder cannot hold is not asked for.

use std::sync::atomic::{AtomicI32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gst::prelude::*;

/// What the encoder spent, since it was last asked.
#[derive(Clone, Default)]
pub(super) struct Load(Arc<Spent>);

#[derive(Default)]
struct Spent {
    micros: AtomicU64,
    pictures: AtomicU64,
}

impl Load {
    /// Fewer pictures than this in a second say nothing about motion: a still screen's are cheap.
    const ENOUGH: u64 = 12;

    /// The encoder hands its picture on from the call that gave it one, so the time between the two is its work.
    pub(super) fn watch(&self, encoder: &gst::Element) {
        let (Some(sink), Some(src)) = (encoder.static_pad("sink"), encoder.static_pad("src"))
        else {
            return;
        };
        let begun = Arc::new(Mutex::new(None::<Instant>));
        let began = Arc::clone(&begun);
        sink.add_probe(gst::PadProbeType::BUFFER, move |_, _| {
            if let Ok(mut began) = began.lock() {
                *began = Some(Instant::now());
            }
            gst::PadProbeReturn::Ok
        });
        let spent = Arc::clone(&self.0);
        src.add_probe(gst::PadProbeType::BUFFER, move |_, _| {
            if let Some(began) = begun.lock().ok().and_then(|mut begun| begun.take()) {
                let micros = began.elapsed().as_micros() as u64;
                spent.micros.fetch_add(micros, Ordering::Relaxed);
                spent.pictures.fetch_add(1, Ordering::Relaxed);
            }
            gst::PadProbeReturn::Ok
        });
    }

    /// Milliseconds a picture took on average since the last call; `None` when there were too few.
    pub(super) fn take(&self) -> Option<f64> {
        let micros = self.0.micros.swap(0, Ordering::Relaxed);
        let pictures = self.0.pictures.swap(0, Ordering::Relaxed);
        (pictures >= Self::ENOUGH).then_some(micros as f64 / pictures as f64 / 1000.0)
    }
}

/// The cap on the pictures a second. It only ever drops: nothing is repeated or held back.
pub(super) struct Rate {
    full: i32,
    cap: AtomicI32,
}

impl Rate {
    /// Drops what comes out of `element` above the cap, which is `full` until it is set.
    pub(super) fn hold(element: &gst::Element, full: i32) -> Arc<Self> {
        let rate = Arc::new(Self {
            full,
            cap: AtomicI32::new(full),
        });
        if let Some(pad) = element.static_pad("src") {
            let (held, due) = (Arc::clone(&rate), Mutex::new(None));
            pad.add_probe(gst::PadProbeType::BUFFER, move |_, _| {
                let wanted = due
                    .lock()
                    .map_or(true, |mut due| held.wants(&mut due, Instant::now()));
                if wanted {
                    gst::PadProbeReturn::Ok
                } else {
                    gst::PadProbeReturn::Drop
                }
            });
        }
        rate
    }

    pub(super) fn set(&self, cap: i32) {
        self.cap.store(cap.max(1), Ordering::Relaxed);
    }

    /// Whether a picture at `now` goes on. `due` is when the next one is, on an even beat.
    fn wants(&self, due: &mut Option<Instant>, now: Instant) -> bool {
        let cap = self.cap.load(Ordering::Relaxed);
        let beat = Duration::from_secs(1) / cap as u32;
        // No capture is on time to the millisecond. At the full rate every picture is wanted, at half of it only every
        // other one, and the one between must not pass for an early one.
        let early = if cap == self.full { beat / 2 } else { beat / 4 };
        let next = due.unwrap_or(now);
        if now + early < next {
            return false;
        }
        *due = Some(if now > next + beat { now } else { next } + beat);
        true
    }
}

/// The picture rate this computer holds evenly. Down at once, up only after a while of room, and more slowly each time
/// that proved wrong.
pub(super) struct Steady {
    full: i32,
    cap: i32,
    room: u32,
    patience: u32,
}

impl Steady {
    const PATIENCE: u32 = 10;
    const MOST_PATIENCE: u32 = 160;

    pub(super) fn new(full: i32) -> Self {
        Self {
            full,
            cap: full,
            room: 0,
            patience: Self::PATIENCE,
        }
    }

    /// The rates there are, fastest first. Each is an even part of a 60 Hz screen.
    fn rates(&self) -> impl DoubleEndedIterator<Item = i32> {
        let full = self.full;
        [full, 30, 20]
            .into_iter()
            .enumerate()
            .filter(move |(at, rate)| *at == 0 || *rate < full)
            .map(|(_, rate)| rate)
    }

    /// One call a second with [`Load::take`]: the rate to cap the pictures at.
    pub(super) fn step(&mut self, took: Option<f64>) -> i32 {
        let Some(took) = took else {
            return self.cap;
        };
        let share = |rate: i32| took * f64::from(rate) / 1000.0;
        if share(self.cap) > 0.75 {
            if let Some(slower) = self.rates().find(|rate| *rate < self.cap) {
                if self.cap == self.full && self.room == 0 {
                    self.patience = (self.patience * 2).min(Self::MOST_PATIENCE);
                }
                self.cap = slower;
            }
            self.room = 0;
            return self.cap;
        }
        let faster = self.rates().rev().find(|rate| *rate > self.cap);
        match faster.filter(|rate| share(*rate) < 0.5) {
            Some(faster) => {
                self.room += 1;
                if self.room >= self.patience {
                    self.cap = faster;
                    self.room = 0;
                }
            }
            None => self.room = 0,
        }
        self.cap
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_computer_that_cannot_hold_60_gets_an_even_30() {
        let mut steady = Steady::new(60);
        assert_eq!(steady.step(Some(7.0)), 60, "it keeps up");
        // Measured: full HD on four busy cores.
        assert_eq!(steady.step(Some(20.0)), 30);
        assert_eq!(steady.step(Some(20.0)), 30, "and holds that");
        assert_eq!(steady.step(Some(40.0)), 20);
        assert_eq!(steady.step(Some(90.0)), 20, "there is nothing below");
        assert_eq!(steady.step(None), 20, "a still screen says nothing");
    }

    #[test]
    fn it_goes_up_again_after_a_while_and_more_slowly_when_that_was_wrong() {
        let mut steady = Steady::new(60);
        let climb = |steady: &mut Steady| {
            assert_eq!(steady.step(Some(20.0)), 30);
            (1..).find(|_| steady.step(Some(5.0)) == 60).unwrap()
        };
        let first = climb(&mut steady);
        let second = climb(&mut steady);
        assert!(second > first, "{first} then {second} seconds");
        for _ in 0..8 {
            climb(&mut steady);
        }
        assert_eq!(climb(&mut steady), Steady::MOST_PATIENCE);
    }

    /// The pictures of a 60 Hz screen that pass a cap of `cap`, as milliseconds between them.
    fn gaps(cap: i32, full: i32) -> Vec<u128> {
        let rate = Rate {
            full,
            cap: AtomicI32::new(cap),
        };
        let (start, mut due) = (Instant::now(), None);
        let passed: Vec<Instant> = (0..240u64)
            // Each up to 4 ms late.
            .map(|at| start + Duration::from_micros(at * 16_667 + at * 7 % 5 * 1_000))
            .filter(|now| rate.wants(&mut due, *now))
            .collect();
        passed
            .windows(2)
            .map(|pair| (pair[1] - pair[0]).as_millis())
            .collect()
    }

    #[test]
    fn a_capped_picture_moves_at_an_even_beat() {
        assert_eq!(gaps(60, 60).len(), 239, "nothing is lost at the full rate");
        let half = gaps(30, 60);
        assert_eq!(half.len(), 119);
        assert!(half.iter().all(|gap| (28..=38).contains(gap)), "{half:?}");
        let third = gaps(20, 60);
        assert!(third.iter().all(|gap| (45..=55).contains(gap)), "{third:?}");
    }

    /// PipeWire's and Windows' captures say no rate of their own; the old limiter then let everything through.
    #[test]
    fn a_cap_set_while_it_runs_holds_for_a_capture_without_a_rate() {
        gst::init().unwrap();
        let pipeline = gst::parse::launch(
            "videotestsrc is-live=true ! video/x-raw,width=16,height=16,framerate=60/1 ! \
             identity name=rate ! fakesink name=sink sync=false",
        )
        .unwrap();
        let bin = pipeline.clone().downcast::<gst::Bin>().unwrap();
        let rate = Rate::hold(&bin.by_name("rate").unwrap(), 60);
        let came = Arc::new(AtomicU64::new(0));
        let count = Arc::clone(&came);
        let sink = bin.by_name("sink").unwrap().static_pad("sink").unwrap();
        sink.add_probe(gst::PadProbeType::BUFFER, move |_, _| {
            count.fetch_add(1, Ordering::Relaxed);
            gst::PadProbeReturn::Ok
        });
        rate.set(15);
        pipeline.set_state(gst::State::Playing).unwrap();
        std::thread::sleep(Duration::from_secs(2));
        pipeline.set_state(gst::State::Null).unwrap();
        let came = came.load(Ordering::Relaxed);
        assert!((15..=32).contains(&came), "{came} pictures in two seconds");
    }

    #[test]
    fn a_rate_that_was_asked_for_is_never_exceeded() {
        let mut steady = Steady::new(30);
        for _ in 0..50 {
            assert_eq!(steady.step(Some(1.0)), 30);
        }
        assert_eq!(steady.step(Some(33.0)), 20);
        let mut slow = Steady::new(10);
        assert_eq!(slow.step(Some(500.0)), 10);
    }
}
