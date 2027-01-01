//! Ends a connection's sleep the moment something is queued for it.

use std::io;
use std::net::TcpStream;
use std::time::Duration;

#[cfg(unix)]
mod system {
    use super::*;
    use std::io::{Read, Write};
    use std::os::fd::AsRawFd;
    use std::os::unix::net::UnixStream;
    use std::sync::Arc;

    #[derive(Clone)]
    pub struct Waker(Arc<UnixStream>);

    pub struct Sleeper(UnixStream);

    pub fn pair() -> io::Result<(Waker, Sleeper)> {
        let (wake, woken) = UnixStream::pair()?;
        wake.set_nonblocking(true)?;
        woken.set_nonblocking(true)?;
        Ok((Waker(Arc::new(wake)), Sleeper(woken)))
    }

    impl Waker {
        /// A full pipe already wakes the owner.
        pub fn wake(&self) {
            let _ = (&*self.0).write(&[1]);
        }
    }

    impl Sleeper {
        pub fn wait(&self, socket: &TcpStream, timeout: Duration) {
            let entry = |fd| libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            };
            let mut fds = [entry(socket.as_raw_fd()), entry(self.0.as_raw_fd())];
            let millis = timeout.as_millis().min(60_000) as libc::c_int + 1;
            // SAFETY: `fds` is a live array of the length given, and both
            // descriptors outlive the call. Any outcome is a reason to look again.
            unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, millis) };
            let mut bytes = [0u8; 64];
            while (&self.0).read(&mut bytes).is_ok_and(|read| read > 0) {}
        }
    }
}

/// The server runs on Linux; elsewhere (the Windows engine's tests) it only has to work.
// ponytail: looks every 10 ms, WSAPoll if a relay is ever hosted on Windows.
#[cfg(not(unix))]
mod system {
    use super::*;

    #[derive(Clone)]
    pub struct Waker;

    pub struct Sleeper;

    pub fn pair() -> io::Result<(Waker, Sleeper)> {
        Ok((Waker, Sleeper))
    }

    impl Waker {
        pub fn wake(&self) {}
    }

    impl Sleeper {
        pub fn wait(&self, _socket: &TcpStream, timeout: Duration) {
            std::thread::sleep(timeout.min(Duration::from_millis(10)));
        }
    }
}

pub use system::{pair, Sleeper, Waker};
