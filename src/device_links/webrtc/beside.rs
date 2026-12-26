//! Files beside a shared screen: they take what the picture leaves of the line.
//!
//! A file fills the queue on the way, and the picture, which leaves no queue, gives way to it: beside a file on a
//! 2 Mbps line it stood still for two seconds at a time. So while a screen is shown, files leave at a set speed: half
//! as fast whenever the line is full, a little faster while it is not. The picture gives up far less each time, so
//! the line goes to it. Without a shared screen nothing is held back.
//!
//! ponytail: one speed for all devices. They mostly share one radio; a speed per device if that ever is not so.

use std::sync::Mutex;
use std::time::{Duration, Instant};

const SLOWEST: f64 = 100_000.0;
/// From here on nothing is held back.
const FREE: f64 = 600_000_000.0;
/// No word from a picture for so long: there is none.
const OVER: Duration = Duration::from_secs(2);
/// What is on its way needs a moment to run off before the line can be judged again.
const BETWEEN_CUTS: Duration = Duration::from_millis(600);
/// The most a single frame may hold the line for.
const ONE_FRAME: f64 = 0.02;

struct Files {
    bps: f64,
    /// The speed at which the line was last full: close to that, more is tried in small steps.
    was_full: Option<f64>,
    /// The last word from a picture.
    told: Option<Instant>,
    cut: Option<Instant>,
    /// When a file last sent, and from when on the next frame may go.
    sent: Option<Instant>,
    due: Option<Instant>,
}

static FILES: Mutex<Files> = Mutex::new(Files::new());

fn files() -> std::sync::MutexGuard<'static, Files> {
    FILES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// How the line stands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Queue {
    None,
    /// Something waits on the way: no more than now.
    Some,
    Full,
}

/// The picture's word, five times a second: what it takes the line to carry, and what waits on the way.
pub(super) fn picture_says(line_bps: f64, queue: Queue) {
    // One test's screen is not beside another test's files.
    if cfg!(test) {
        return;
    }
    files().picture_says(line_bps, queue, Instant::now());
}

/// The largest frame that may go now; `None`: none yet.
pub(super) fn frame_now(largest: usize) -> Option<usize> {
    files().frame_now(largest, Instant::now())
}

/// How long `bytes` take at the speed set, when one is.
pub(super) fn time_for(bytes: u64) -> Duration {
    let files = files();
    match files.held(Instant::now()) {
        true => Duration::from_secs_f64(bytes as f64 * 8.0 / files.bps),
        false => Duration::ZERO,
    }
}

impl Files {
    const fn new() -> Self {
        Self {
            bps: SLOWEST,
            was_full: None,
            told: None,
            cut: None,
            sent: None,
            due: None,
        }
    }

    fn picture_says(&mut self, line_bps: f64, queue: Queue, now: Instant) {
        let within = |at: Option<Instant>, span| at.is_some_and(|at| now - at < span);
        let known = within(self.told, OVER) && within(self.sent, OVER);
        self.told = Some(now);
        if !known {
            // A file that begins, or a picture beside one.
            self.bps = line_bps * 0.5;
            self.was_full = None;
        } else if queue == Queue::None {
            self.bps *= match self.was_full {
                // Most lines never are: twice as fast every second.
                None => 1.15,
                Some(full) if (full * 0.8..full * 1.25).contains(&self.bps) => 1.01,
                Some(_) => 1.05,
            };
        } else if queue == Queue::Full && !within(self.cut, BETWEEN_CUTS) {
            // Cut again at once, it was full at the speed before.
            if !within(self.cut, 3 * BETWEEN_CUTS) {
                self.was_full = Some(self.bps);
            }
            self.bps = self.bps.min(line_bps) * 0.5;
            self.cut = Some(now);
        }
        self.bps = self.bps.clamp(SLOWEST, FREE);
    }

    fn held(&self, now: Instant) -> bool {
        self.told.is_some_and(|at| now - at < OVER) && self.bps < FREE
    }

    fn frame_now(&mut self, largest: usize, now: Instant) -> Option<usize> {
        if !self.held(now) {
            self.sent = Some(now);
            return Some(largest);
        }
        // The file thread looks every 2 ms or so: what it was late by is not lost.
        let due = self.due.unwrap_or(now).max(now - Duration::from_millis(5));
        if due > now {
            return None;
        }
        let bytes = ((self.bps * ONE_FRAME / 8.0) as usize).clamp(1200.min(largest), largest);
        self.sent = Some(now);
        self.due = Some(due + Duration::from_secs_f64(bytes as f64 * 8.0 / self.bps));
        Some(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LARGEST: usize = 61_440;

    /// Bytes sent in `span`, looking every 2 ms, while the picture says that of the line.
    fn send(
        files: &mut Files,
        now: &mut Instant,
        span: Duration,
        says: Option<(f64, Queue)>,
    ) -> usize {
        let mut sent = 0;
        for tick in 0..span.as_millis() / 2 {
            if let (0, Some((line, queue))) = (tick % 100, says) {
                files.picture_says(line, queue, *now);
            }
            while let Some(bytes) = files.frame_now(LARGEST, *now) {
                sent += bytes;
                if !files.held(*now) {
                    break;
                }
            }
            *now += Duration::from_millis(2);
        }
        sent
    }

    #[test]
    fn a_file_alone_is_never_held() {
        let mut files = Files::new();
        let now = Instant::now();
        assert_eq!(files.frame_now(LARGEST, now), Some(LARGEST));
        assert_eq!(files.frame_now(LARGEST, now), Some(LARGEST));
    }

    #[test]
    fn beside_a_picture_it_starts_at_half_gives_way_and_comes_back() {
        let (mut files, mut now) = (Files::new(), Instant::now());
        let second = Duration::from_secs(1);
        let line = 2_000_000.0;
        let begin = send(&mut files, &mut now, second, Some((line, Queue::None))) * 8;
        assert!((900_000..2_000_000).contains(&begin), "{begin}");
        send(&mut files, &mut now, second, Some((line, Queue::Full)));
        let full = send(&mut files, &mut now, second, Some((line, Queue::Full))) * 8;
        assert!(full < begin / 3, "{full} of {begin}");
        send(&mut files, &mut now, 30 * second, Some((line, Queue::Full)));
        // Never nothing at all.
        let least = send(&mut files, &mut now, second, Some((line, Queue::Full))) * 8;
        assert!((80_000..130_000).contains(&least), "{least}");
        // The line got good: from the very bottom, past where it was full, in half a minute.
        send(
            &mut files,
            &mut now,
            30 * second,
            Some((60_000_000.0, Queue::None)),
        );
        let good = send(
            &mut files,
            &mut now,
            second,
            Some((60_000_000.0, Queue::None)),
        ) * 8;
        assert!(good > 20_000_000, "{good}");
        // The picture ended.
        now += OVER;
        assert_eq!(files.frame_now(LARGEST, now), Some(LARGEST));
        assert!(!files.held(now));
    }

    #[test]
    fn it_remembers_where_the_line_was_full() {
        let (mut files, mut now) = (Files::new(), Instant::now());
        let second = Duration::from_secs(1);
        let line = 4_000_000.0;
        send(&mut files, &mut now, second, Some((line, Queue::None)));
        let full_at = files.bps;
        send(&mut files, &mut now, second, Some((line, Queue::Full)));
        send(&mut files, &mut now, 10 * second, Some((line, Queue::None)));
        assert!((0.8..1.2).contains(&(files.bps / full_at)), "{}", files.bps);
        let before = files.bps;
        send(&mut files, &mut now, 5 * second, Some((line, Queue::Some)));
        assert_eq!(files.bps, before);
        // The line got better: soon it is past that.
        send(&mut files, &mut now, 40 * second, Some((line, Queue::None)));
        assert!(files.bps > 10.0 * full_at, "{}", files.bps);
    }

    #[test]
    fn no_frame_holds_a_slow_line_for_long() {
        let (mut files, now) = (Files::new(), Instant::now());
        files.picture_says(1_000_000.0, Queue::None, now);
        let bytes = files.frame_now(LARGEST, now).expect("the first goes");
        assert!(bytes < 2_000, "{bytes}");
        assert_eq!(files.frame_now(LARGEST, now), None);
    }
}
