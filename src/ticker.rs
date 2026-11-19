//! The main loop's periodic look at the daemon, at the pace the moment needs:
//! every second while a window shows, every three while a phone is reachable
//! but nothing is shown, every five when there is nobody to talk to. A change in
//! who is reachable wakes the window at once (see `daemon::state::wake_ui`),
//! so the slow tick is only a safety net.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::time::Duration;

use gtk::glib;

use crate::device_links::daemon::tick_seconds;

struct Ticker {
    /// Seconds between looks (the daemon's pace; a test gives its own).
    pace: fn() -> u32,
    run: RefCell<Box<dyn FnMut() -> glib::ControlFlow>>,
    /// The wait now pending (`None` while it is running).
    waiting: RefCell<Option<glib::SourceId>>,
}

thread_local! {
    static TICKERS: RefCell<Vec<Weak<Ticker>>> = const { RefCell::new(Vec::new()) };
    /// Other main-loop timers with their own pace, told to look now.
    static HOOKS: RefCell<Vec<Box<dyn Fn()>>> = const { RefCell::new(Vec::new()) };
}

/// Runs `run` on the main loop at the daemon's pace until it says
/// [`glib::ControlFlow::Break`].
pub(crate) fn every_tick(run: impl FnMut() -> glib::ControlFlow + 'static) {
    every_tick_at(tick_seconds, run);
}

/// [`every_tick`] at a pace of the caller's (seconds between looks).
pub(crate) fn every_tick_at(pace: fn() -> u32, run: impl FnMut() -> glib::ControlFlow + 'static) {
    let ticker = Rc::new(Ticker {
        pace,
        run: RefCell::new(Box::new(run)),
        waiting: RefCell::new(None),
    });
    TICKERS.with(|tickers| tickers.borrow_mut().push(Rc::downgrade(&ticker)));
    arm(&ticker, Duration::from_secs(u64::from(pace())));
}

fn arm(ticker: &Rc<Ticker>, after: Duration) {
    let this = Rc::clone(ticker);
    let run = move || {
        this.waiting.take();
        let flow = (this.run.borrow_mut())();
        if flow == glib::ControlFlow::Continue {
            arm(&this, Duration::from_secs(u64::from((this.pace)())));
        }
    };
    // Whole-second waits use GLib's seconds timers, which all fire on the
    // same tick of the second: every ticker (and other such timers) shares one
    // wakeup instead of each waking the computer on its own.
    let id = match u32::try_from(after.as_secs()) {
        Ok(seconds) if seconds > 0 => glib::timeout_add_seconds_local_once(seconds, run),
        _ => glib::timeout_add_local_once(after, run),
    };
    ticker.waiting.replace(Some(id));
}

/// Something else that keeps its own time (the Bucket's sampler) says what to
/// do when the tickers are told to look now.
pub(crate) fn on_nudge(hook: impl Fn() + 'static) {
    HOOKS.with(|hooks| hooks.borrow_mut().push(Box::new(hook)));
}

/// Every ticker looks now instead of when its wait ends, and waits again at
/// the pace of the moment: who is reachable changed, or a window was shown.
/// Main thread only.
pub(crate) fn nudge_all() {
    let live: Vec<Rc<Ticker>> = TICKERS.with(|tickers| {
        let mut tickers = tickers.borrow_mut();
        tickers.retain(|ticker| ticker.strong_count() > 0);
        tickers.iter().filter_map(Weak::upgrade).collect()
    });
    for ticker in live {
        // One that is running now is looking already.
        if let Some(id) = ticker.waiting.take() {
            id.remove();
            arm(&ticker, Duration::ZERO);
        }
    }
    HOOKS.with(|hooks| hooks.borrow().iter().for_each(|hook| hook()));
}

#[cfg(test)]
mod tests {
    use crate::device_links::daemon::{tick_for, IDLE_TICK_SECONDS};

    /// A nudge (who is reachable changed, or a window was shown) makes every
    /// ticker look now, not when its slow wait ends.
    #[test]
    fn a_nudge_runs_a_slow_ticker_at_once() {
        use super::{every_tick_at, nudge_all, on_nudge};
        use std::cell::Cell;
        use std::rc::Rc;
        // The timers attach to the default context: this test owns it.
        let context = gtk::glib::MainContext::default();
        // Another test's GTK thread holds the default context for the length of
        // each of its iterations (the widget tests pump it): wait for a free
        // moment instead of failing the gate on the first busy one.
        let started = std::time::Instant::now();
        let _owner = loop {
            if let Some(owner) = context.acquire() {
                break owner;
            }
            assert!(
                started.elapsed() < std::time::Duration::from_secs(30),
                "the test never got the main context"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        let looked = Rc::new(Cell::new(0));
        let hooked = Rc::new(Cell::new(0));
        {
            let looked = Rc::clone(&looked);
            // An hour between looks, whatever other tests did to the daemon's
            // pace and however slow the machine is.
            every_tick_at(
                || 3600,
                move || {
                    looked.set(looked.get() + 1);
                    gtk::glib::ControlFlow::Continue
                },
            );
            let hooked = Rc::clone(&hooked);
            on_nudge(move || hooked.set(hooked.get() + 1));
        }
        // Another test's daemon can nudge every ticker through this default
        // context (`nudge_tickers`), so a look is counted against the nudges
        // (the hook sees each one), never against zero: that flaked the gate.
        // Nothing yet without a nudge: the wait is long.
        while context.iteration(false) {}
        assert!(looked.get() <= hooked.get(), "never looks unnudged");
        let (before, nudges) = (looked.get(), hooked.get());
        nudge_all();
        std::thread::sleep(std::time::Duration::from_millis(20));
        while context.iteration(false) {}
        assert!(looked.get() > before, "looked at once");
        assert!(hooked.get() > nudges, "the other timers were told");
        assert!(looked.get() <= hooked.get(), "once per nudge at most");
        // And waits again: a second nudge looks again.
        let before = looked.get();
        nudge_all();
        std::thread::sleep(std::time::Duration::from_millis(20));
        while context.iteration(false) {}
        assert!(looked.get() > before);
    }

    #[test]
    fn the_tick_is_slow_only_with_nothing_shown_and_nobody_reachable() {
        assert_eq!(tick_for(true, true), 1);
        assert_eq!(tick_for(true, false), 1, "a window shows its clock");
        assert_eq!(
            tick_for(false, true),
            crate::device_links::daemon::LIVE_HIDDEN_TICK_SECONDS,
            "a phone is live, nothing shown: not a 1 Hz poll"
        );
        assert_eq!(tick_for(false, false), IDLE_TICK_SECONDS);
        const { assert!(IDLE_TICK_SECONDS > 1) };
    }
}
