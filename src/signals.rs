//! SIGTERM, SIGINT and SIGHUP end DeskLink the way Quit does, with a way out
//! when that cannot happen.
//!
//! The handler only writes the signal's number to a pipe (all that is safe in
//! a handler). A thread started at startup reads it and asks the application
//! to quit on the main loop; if the main loop is wedged, or quitting hangs, the
//! process exits anyway after a grace period, and a second Ctrl-C (or any signal
//! after a few seconds) ends it at
//! once. GLib's own signal sources are not used: they run on the main loop, so
//! a wedged main thread could never be ended by `kill`.

use std::os::raw::c_int;
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::Duration;

/// How long quitting may take before the process is ended regardless.
pub(crate) const GRACE: Duration = Duration::from_secs(5);

/// The pipe's write end, for the handler.
static WRITE_FD: AtomicI32 = AtomicI32::new(-1);

extern "C" fn on_signal(signal: c_int) {
    let fd = WRITE_FD.load(Ordering::Relaxed);
    if fd >= 0 {
        let byte = signal as u8;
        // SAFETY: write(2) is async-signal-safe; the byte outlives the call;
        // errno is saved and restored, so the interrupted code does not see
        // this handler's failure (a full pipe: the byte is simply dropped,
        // the pipe is non-blocking).
        unsafe {
            let errno = libc::__errno_location();
            let saved = *errno;
            libc::write(fd, (&byte as *const u8).cast(), 1);
            *errno = saved;
        }
    }
}

/// What one wait on the pipe came to.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Wait {
    /// A byte is there to read.
    Ready,
    /// The deadline passed.
    Elapsed,
    /// The pipe is gone.
    Closed,
}

/// Waits for `fd` to be readable until `deadline` (`None`: for ever),
/// carrying on when a signal interrupts the wait.
fn wait_readable(fd: c_int, deadline: Option<std::time::Instant>) -> Wait {
    loop {
        let millis = match deadline {
            None => -1,
            Some(deadline) => {
                let left = deadline.saturating_duration_since(std::time::Instant::now());
                if left.is_zero() {
                    return Wait::Elapsed;
                }
                // Rounded up: never a spin of zero-length waits.
                left.as_millis().min(c_int::MAX as u128) as c_int + 1
            }
        };
        let mut poll = libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: one valid pollfd.
        let ready = unsafe { libc::poll(&mut poll, 1, millis) };
        match ready {
            0 => {
                // Timed out; the loop's deadline check decides (a wait of
                // `None` never times out).
                if deadline.is_none() {
                    continue;
                }
            }
            n if n > 0 => {
                return if poll.revents & libc::POLLIN != 0 {
                    Wait::Ready
                } else {
                    Wait::Closed
                }
            }
            _ => {
                if std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted {
                    return Wait::Closed;
                }
            }
        }
    }
}

/// Reads one byte, carrying on when a signal interrupts the read or the
/// non-blocking pipe has nothing yet.
fn read_byte(fd: c_int) -> Option<u8> {
    loop {
        let mut byte = 0u8;
        // SAFETY: reads one byte into a local.
        let got = unsafe { libc::read(fd, (&mut byte as *mut u8).cast(), 1) };
        if got == 1 {
            return Some(byte);
        }
        if got == 0 {
            return None;
        }
        match std::io::Error::last_os_error().kind() {
            std::io::ErrorKind::Interrupted => continue,
            // Non-blocking: wait for the next byte.
            std::io::ErrorKind::WouldBlock => {
                if wait_readable(fd, None) != Wait::Ready {
                    return None;
                }
            }
            _ => return None,
        }
    }
}

/// What a signal makes happen, apart from the process being left to quit:
/// told to the caller so it can be tested.
pub(crate) trait Actions: Send + 'static {
    /// Ask for a clean quit (on the main loop).
    fn quit(&self, signal: c_int);
    /// End the process now.
    fn exit(&self, signal: c_int);
}

/// The real thing: the application quits; `_exit` ends the process.
pub(crate) struct Real;

impl Actions for Real {
    fn quit(&self, _signal: c_int) {
        gtk::glib::MainContext::default().invoke(|| {
            use gtk::prelude::ApplicationExt;
            if let Some(app) = gtk::gio::Application::default() {
                app.quit();
            }
        });
    }

    fn exit(&self, signal: c_int) {
        // SAFETY: _exit ends the process without running anything else.
        unsafe { libc::_exit(128 + signal) }
    }
}

/// A second signal within this long of the first is taken for the same
/// request repeated (a session ending sends SIGHUP and SIGTERM together): the
/// clean quit is let run.
const REPEAT_IGNORED: Duration = Duration::from_secs(3);

/// Whether a second signal, `since` the first, ends the process at once. Only
/// the user's own repeated Ctrl-C does so inside [`REPEAT_IGNORED`]; any
/// signal after it does.
fn second_signal_ends_it(first: c_int, second: c_int, since: Duration) -> bool {
    (first == libc::SIGINT && second == libc::SIGINT) || since >= REPEAT_IGNORED
}

/// Handles `signals`: the first asks `actions` to quit and starts the grace
/// period; the end of it, a second Ctrl-C, or any signal after
/// [`REPEAT_IGNORED`], exits.
pub(crate) fn watch(
    signals: &[c_int],
    grace: Duration,
    actions: impl Actions,
) -> std::io::Result<()> {
    let mut fds = [0 as c_int; 2];
    // SAFETY: `fds` has room for the two descriptors pipe2 writes.
    if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    let [read_fd, write_fd] = fds;
    if WRITE_FD
        .compare_exchange(-1, write_fd, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        // SAFETY: both descriptors were just made here.
        unsafe {
            libc::close(read_fd);
            libc::close(write_fd);
        }
        return Err(std::io::Error::other("signals are already watched"));
    }
    std::thread::Builder::new()
        .name("desklink-signals".into())
        .spawn(move || {
            // The signal that asked for a quit, and when the grace ends.
            let mut asked: Option<(c_int, std::time::Instant)> = None;
            loop {
                let wait = wait_readable(read_fd, asked.map(|(_, deadline)| deadline));
                if wait == Wait::Elapsed {
                    actions.exit(asked.map_or(0, |(signal, _)| signal));
                    return;
                }
                if wait == Wait::Closed {
                    return;
                }
                let Some(byte) = read_byte(read_fd) else {
                    return;
                };
                let signal = c_int::from(byte);
                if let Some((first, deadline)) = asked {
                    let since = grace.saturating_sub(
                        deadline.saturating_duration_since(std::time::Instant::now()),
                    );
                    if second_signal_ends_it(first, signal, since) {
                        actions.exit(signal);
                        return;
                    }
                    // A repeated hang-up or terminate while the clean quit
                    // runs: the grace goes on.
                    continue;
                }
                asked = Some((signal, std::time::Instant::now() + grace));
                actions.quit(signal);
            }
        })?;
    for signal in signals {
        // SAFETY: a plain handler that only calls write(2).
        unsafe {
            // Ignored by whoever started it (`nohup desklink &`): left so.
            let mut before: libc::sigaction = std::mem::zeroed();
            libc::sigaction(*signal, std::ptr::null(), &mut before);
            if before.sa_sigaction == libc::SIG_IGN {
                continue;
            }
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = on_signal as extern "C" fn(c_int) as usize;
            action.sa_flags = libc::SA_RESTART;
            libc::sigemptyset(&mut action.sa_mask);
            libc::sigaction(*signal, &action, std::ptr::null_mut());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{channel, Sender};
    use std::time::Instant;

    struct Record(Sender<(&'static str, c_int)>);

    impl Actions for Record {
        fn quit(&self, signal: c_int) {
            let _ = self.0.send(("quit", signal));
        }
        fn exit(&self, signal: c_int) {
            let _ = self.0.send(("exit", signal));
        }
    }

    /// A signal asks for a quit; with the main loop not answering, the
    /// process is ended after the grace, and a second signal ends it at once.
    /// (SIGUSR1 stands in: nothing else in the tests uses it.)
    #[test]
    fn a_signal_quits_and_a_wedged_quit_is_ended_after_the_grace() {
        let (events, seen) = channel();
        watch(&[libc::SIGUSR1], Duration::from_millis(300), Record(events)).unwrap();
        // SAFETY: raise is safe; the handler is installed.
        unsafe { libc::raise(libc::SIGUSR1) };
        assert_eq!(
            seen.recv_timeout(Duration::from_secs(2)),
            Ok(("quit", libc::SIGUSR1))
        );
        // Nothing quits the "process": the grace runs out.
        assert_eq!(
            seen.recv_timeout(Duration::from_secs(2)),
            Ok(("exit", libc::SIGUSR1))
        );
        // Watching twice is refused (one handler for the process).
        let (other, _) = channel();
        assert!(watch(&[libc::SIGUSR1], GRACE, Record(other)).is_err());
    }

    #[test]
    fn a_repeated_hangup_or_terminate_lets_the_clean_quit_run() {
        let soon = Duration::from_millis(500);
        assert!(!second_signal_ends_it(libc::SIGHUP, libc::SIGTERM, soon));
        assert!(!second_signal_ends_it(libc::SIGTERM, libc::SIGHUP, soon));
        assert!(!second_signal_ends_it(libc::SIGINT, libc::SIGTERM, soon));
        assert!(
            second_signal_ends_it(libc::SIGINT, libc::SIGINT, soon),
            "Ctrl-C twice"
        );
        assert!(second_signal_ends_it(
            libc::SIGHUP,
            libc::SIGTERM,
            REPEAT_IGNORED
        ));
    }

    extern "C" fn nothing(_: c_int) {}

    /// A signal arriving while the thread is waiting (the pipe's poll, or
    /// its read) is not the end of the wait: the deadline is.
    #[test]
    fn an_interrupted_wait_goes_on_until_its_deadline() {
        // SIGUSR2 with a handler that does nothing and no SA_RESTART, so poll
        // returns EINTR.
        unsafe {
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = nothing as extern "C" fn(c_int) as usize;
            libc::sigemptyset(&mut action.sa_mask);
            libc::sigaction(libc::SIGUSR2, &action, std::ptr::null_mut());
        }
        let mut fds = [0 as c_int; 2];
        assert_eq!(
            unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) },
            0
        );
        let [read_fd, write_fd] = fds;
        let (thread, ready) = channel();
        let waiter = std::thread::spawn(move || {
            let _ = thread.send(unsafe { libc::pthread_self() } as usize);
            let started = Instant::now();
            let waited = wait_readable(read_fd, Some(started + Duration::from_millis(600)));
            (waited, started.elapsed())
        });
        let target = ready.recv().unwrap() as libc::pthread_t;
        // Interrupt it several times while it waits.
        for _ in 0..5 {
            std::thread::sleep(Duration::from_millis(40));
            unsafe { libc::pthread_kill(target, libc::SIGUSR2) };
        }
        let (waited, took) = waiter.join().unwrap();
        assert_eq!(waited, Wait::Elapsed, "only the deadline ends it");
        assert!(took >= Duration::from_millis(590), "{took:?}");
        // And a byte that comes while being interrupted is still read.
        let reader = std::thread::spawn(move || read_byte(read_fd));
        std::thread::sleep(Duration::from_millis(60));
        let byte = 7u8;
        unsafe { libc::write(write_fd, (&byte as *const u8).cast(), 1) };
        assert_eq!(reader.join().unwrap(), Some(7));
        unsafe {
            libc::close(read_fd);
            libc::close(write_fd);
        }
    }
}
