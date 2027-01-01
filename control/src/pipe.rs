//! A named pipe that can be read and written at the same time. A plain one cannot: Windows makes a write wait for the
//! read that is waiting on the same handle. The app compiles this file too.

#![allow(dead_code)] // each program uses its own end

use std::io::{Error, ErrorKind, Read, Result, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_BROKEN_PIPE, ERROR_IO_PENDING, ERROR_PIPE_CONNECTED, HANDLE,
    INVALID_HANDLE_VALUE, WAIT_TIMEOUT,
};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, ReadFile, WriteFile, FILE_FLAG_OVERLAPPED, OPEN_EXISTING, PIPE_ACCESS_DUPLEX,
    SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT,
};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
    PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject, INFINITE};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};

/// Reading and writing, and not one right more: `GENERIC_WRITE` would also let a program make pipes of the helper's name.
pub(crate) const TALK: u32 = 0x0012_019b;

/// How long the other end may leave a piece of at most a megabyte unread, in milliseconds. One that reads nothing (hung, or
/// paused by a debugger) would otherwise hold the writer, and whatever waits for it, for ever.
const UNREAD: u32 = 2_000;

/// Ends of one name at a time: the helper serves 16 apps, keeps one it turned away and listens on one more.
const ENDS: u32 = 18;

struct Owned(HANDLE);

struct End {
    pipe: Owned,
    stopped: AtomicBool,
}

// SAFETY: a pipe handle may be used from any thread; every call has its own OVERLAPPED.
unsafe impl Send for Owned {}
unsafe impl Sync for Owned {}

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: our own handle, closed once.
        unsafe { CloseHandle(self.0) };
    }
}

/// One end of a pipe. Its copies are the same end.
#[derive(Clone)]
pub(crate) struct Pipe(Arc<End>);

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Runs one call that finishes later, and waits for it, `limit` milliseconds at most.
fn finish(end: &End, limit: u32, start: impl FnOnce(*mut OVERLAPPED) -> i32) -> Result<usize> {
    let pipe = end.pipe.0;
    // SAFETY: the event and the OVERLAPPED live until the call has finished: `GetOverlappedResult` waits for it.
    unsafe {
        let event = Owned(CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()));
        if event.0.is_null() {
            return Err(Error::last_os_error());
        }
        let mut later: OVERLAPPED = std::mem::zeroed();
        later.hEvent = event.0;
        if start(&mut later) == 0 {
            let error = Error::last_os_error();
            match error.raw_os_error().unwrap_or(0) as u32 {
                // Stopped after `check` and before the call: nothing else would end it.
                ERROR_IO_PENDING if end.stopped.load(Ordering::Acquire) => {
                    CancelIoEx(pipe, &later);
                }
                ERROR_IO_PENDING => {}
                ERROR_PIPE_CONNECTED => return Ok(0),
                _ => return Err(error),
            }
        }
        let late = limit != INFINITE && WaitForSingleObject(event.0, limit) == WAIT_TIMEOUT;
        if late {
            CancelIoEx(pipe, &later);
        }
        let mut moved = 0;
        // Also after that: until the call has ended Windows may still write to `later`.
        if GetOverlappedResult(pipe, &later, &mut moved, 1) == 0 {
            if late {
                return Err(ErrorKind::TimedOut.into());
            }
            return Err(Error::last_os_error());
        }
        Ok(moved as usize)
    }
}

impl Pipe {
    fn of(handle: HANDLE) -> Self {
        Self(Arc::new(End {
            pipe: Owned(handle),
            stopped: AtomicBool::new(false),
        }))
    }

    fn check(&self) -> Result<()> {
        match self.0.stopped.load(Ordering::Acquire) {
            true => Err(ErrorKind::ConnectionAborted.into()),
            false => Ok(()),
        }
    }

    /// A new end that waits for one client. `first`: nobody may have a pipe of this name yet.
    pub(crate) fn listen(name: &str, access: &SECURITY_ATTRIBUTES, first: bool) -> Result<Self> {
        use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_FIRST_PIPE_INSTANCE;
        let first = if first {
            FILE_FLAG_FIRST_PIPE_INSTANCE
        } else {
            0
        };
        // SAFETY: a NUL-terminated name and a valid security descriptor.
        let handle = unsafe {
            CreateNamedPipeW(
                wide(name).as_ptr(),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | first,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                ENDS,
                1 << 20,
                1 << 16,
                0,
                access,
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(Error::last_os_error());
        }
        Ok(Self::of(handle))
    }

    pub(crate) fn wait_for_client(&self) -> Result<()> {
        let pipe = self.0.pipe.0;
        // SAFETY: a live pipe and OVERLAPPED.
        finish(&self.0, INFINITE, |later| unsafe {
            ConnectNamedPipe(pipe, later)
        })
        .map(drop)
    }

    pub(crate) fn connect(name: &str) -> Result<Self> {
        // SAFETY: a NUL-terminated name.
        let handle = unsafe {
            CreateFileW(
                wide(name).as_ptr(),
                TALK,
                0,
                std::ptr::null(),
                OPEN_EXISTING,
                // Whoever answers may learn who we are, not act as us.
                FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                std::ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(Error::last_os_error());
        }
        Ok(Self::of(handle))
    }

    /// Ends what every copy of this end is waiting for.
    pub(crate) fn stop(&self) {
        self.0.stopped.store(true, Ordering::Release);
        // SAFETY: a live handle; null means every call on it.
        unsafe { CancelIoEx(self.0.pipe.0, std::ptr::null()) };
    }

    pub(crate) fn handle(&self) -> HANDLE {
        self.0.pipe.0
    }
}

impl Read for Pipe {
    fn read(&mut self, buffer: &mut [u8]) -> Result<usize> {
        self.check()?;
        let (pipe, size) = (self.0.pipe.0, buffer.len().min(1 << 20) as u32);
        // SAFETY: a buffer of the size given that outlives the call, which `finish` waits for.
        match finish(&self.0, INFINITE, |later| unsafe {
            ReadFile(pipe, buffer.as_mut_ptr(), size, std::ptr::null_mut(), later)
        }) {
            Err(error) if error.raw_os_error() == Some(ERROR_BROKEN_PIPE as i32) => Ok(0),
            other => other,
        }
    }
}

impl Write for Pipe {
    fn write(&mut self, buffer: &[u8]) -> Result<usize> {
        self.check()?;
        let (pipe, size) = (self.0.pipe.0, buffer.len().min(1 << 20) as u32);
        // SAFETY: as in `read`.
        match finish(&self.0, UNREAD, |later| unsafe {
            WriteFile(pipe, buffer.as_ptr(), size, std::ptr::null_mut(), later)
        }) {
            Ok(0) if !buffer.is_empty() => Err(ErrorKind::WriteZero.into()),
            // A part of it may have gone: what came next would be read as nonsense.
            Err(error) if error.kind() == ErrorKind::TimedOut => {
                self.stop();
                Err(error)
            }
            other => other,
        }
    }

    fn flush(&mut self) -> Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn both(name: &str) -> (Pipe, Pipe) {
        let name = format!(r"\\.\pipe\desklink-test-{name}-{}", std::process::id());
        // SAFETY: all zero is a valid one: no descriptor, the usual rights.
        let mut access: SECURITY_ATTRIBUTES = unsafe { std::mem::zeroed() };
        access.nLength = std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32;
        let ours = Pipe::listen(&name, &access, true).unwrap();
        let theirs = Pipe::connect(&name).unwrap();
        ours.wait_for_client().unwrap();
        (ours, theirs)
    }

    #[test]
    fn a_writer_does_not_wait_for_ever_for_an_end_that_reads_nothing() {
        let (mut ours, _theirs) = both("deaf");
        let began = Instant::now();
        assert!(ours.write_all(&vec![7; 8 << 20]).is_err());
        assert!(began.elapsed() < Duration::from_secs(10));
        assert!(ours.write(b"more").is_err(), "it is over");
    }

    #[test]
    fn what_is_read_arrives_whole_and_a_reader_may_wait_longer_than_a_writer() {
        let (mut ours, mut theirs) = both("whole");
        let reading = std::thread::spawn(move || {
            let mut all = vec![0; 8 << 20];
            theirs.read_exact(&mut all).map(|()| all)
        });
        std::thread::sleep(Duration::from_millis(u64::from(UNREAD) + 300));
        ours.write_all(&vec![7; 8 << 20]).unwrap();
        assert!(reading
            .join()
            .unwrap()
            .unwrap()
            .iter()
            .all(|byte| *byte == 7));
    }
}
