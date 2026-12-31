//! What shared terminals ask of any Unix. What the systems do differently is in `system.rs` (Linux) and in
//! `engine/src/os/macos/terminal.rs`; both give all of this on under their own name.

use std::ffi::{OsStr, OsString};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use portable_pty::{CommandBuilder, MasterPty};

use super::launchers::{parse_probe, run_with_timeout, MARKER, PROBE_TIMEOUT};
use super::system::session_members;

pub(crate) use std::os::unix::net::{UnixListener, UnixStream};

type Master = Arc<Mutex<Box<dyn MasterPty + Send>>>;

// ---- the helper process ----------------------------------------------------

/// Whether `path` is a real (not linked) entry owned by this user.
pub(crate) fn owned_by_us(path: &std::path::Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    std::fs::symlink_metadata(path)
        .is_ok_and(|meta| !meta.file_type().is_symlink() && meta.uid() == unsafe { libc::getuid() })
}

static STOP: AtomicBool = AtomicBool::new(false);

extern "C" fn on_stop(_: libc::c_int) {
    STOP.store(true, Ordering::SeqCst);
}

/// Locks `file` for as long as it is open; false when another process has it.
pub(crate) fn lock_alone(file: &std::fs::File) -> bool {
    use std::os::fd::AsRawFd;
    // SAFETY: an open descriptor.
    unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) == 0 }
}

pub(crate) fn stop_on_signals() {
    for signal in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
        // SAFETY: the handler only sets a flag.
        unsafe { libc::signal(signal, on_stop as *const () as usize) };
    }
}

pub(crate) fn stop_asked() -> bool {
    STOP.load(Ordering::SeqCst)
}

// ---- one session -----------------------------------------------------------

/// What a new terminal is told before it asks, and its question: only
/// Windows' pseudo console has one.
pub(crate) const GREETING: &[u8] = b"";
pub(crate) const GREETING_ASKED: &[u8] = b"";

/// Whether glibc's locale `name` uses UTF-8 (it can be installed without
/// `.UTF-8` in its name).
pub(crate) fn locale_is_utf8(name: &str) -> bool {
    let Ok(name) = std::ffi::CString::new(name) else {
        return false;
    };
    // `newlocale` does not touch the process locale, so this is thread safe.
    unsafe {
        let loc = libc::newlocale(libc::LC_CTYPE_MASK, name.as_ptr(), std::ptr::null_mut());
        if loc.is_null() {
            return false;
        }
        let old = libc::uselocale(loc);
        let codeset = libc::nl_langinfo(libc::CODESET);
        let utf8 = !codeset.is_null()
            && std::ffi::CStr::from_ptr(codeset)
                .to_bytes()
                .eq_ignore_ascii_case(b"UTF-8");
        libc::uselocale(old);
        libc::freelocale(loc);
        utf8
    }
}

/// The login shell, the way a terminal emulator resolves it: $SHELL if it is
/// executable, else the password database, with `-basename` as argv[0] so
/// profile scripts run and the user's PATH additions actually exist.
pub(crate) fn login_shell() -> CommandBuilder {
    CommandBuilder::new_default_prog()
}

/// Times a read of the session's output: a dup of the master's descriptor.
pub(crate) struct Readable(Option<i32>);

impl Readable {
    pub(crate) fn of(master: &dyn MasterPty) -> Self {
        // SAFETY: a dup of an open descriptor, closed once on drop.
        let dup = master.as_raw_fd().map(|fd| unsafe { libc::dup(fd) });
        Self(dup.filter(|fd| *fd >= 0))
    }

    /// Whether there is something to read within `wait` (or it cannot be
    /// polled: then the caller's blocking read decides).
    pub(crate) fn within(&self, wait: Duration) -> bool {
        self.0.is_none_or(|fd| crate::sys::wait_readable(fd, wait))
    }
}

impl Drop for Readable {
    fn drop(&mut self) {
        if let Some(fd) = self.0 {
            // SAFETY: our own dup, closed once.
            unsafe { libc::close(fd) };
        }
    }
}

/// The output ends by itself with the last program that holds the terminal.
pub(crate) fn end_with_shell(_pid: Option<u32>, _master: &Master) {}

/// What a program is sent for what was typed: the same here.
pub(crate) fn typed(bytes: Vec<u8>, _cut: &mut Vec<u8>) -> Vec<u8> {
    bytes
}

pub(crate) fn hang_up(session: i32, _master: &Master) {
    signal_session(session, libc::SIGHUP);
}

pub(crate) fn kill_session(session: i32) {
    signal_session(session, libc::SIGKILL);
}

/// Runs `-c <script>`.
#[cfg(test)]
pub(crate) const TEST_SHELL: &str = "/bin/sh";

#[cfg(test)]
pub(crate) fn alive(pid: i32) -> bool {
    // SAFETY: signal 0 only asks.
    unsafe { libc::kill(pid, 0) == 0 }
}

/// `SIGWINCH` to process group `group`.
pub(crate) fn ask_redraw(group: i32) {
    // SAFETY: killpg only sends a signal.
    unsafe { libc::killpg(group, libc::SIGWINCH) };
}

/// Writes this process's words to `log` (begun anew past a megabyte), and gives it no input.
pub(crate) fn stdio_to(log: Option<PathBuf>) {
    use std::os::fd::AsRawFd;
    if let Some(log) = log {
        if let Some(dir) = log.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if std::fs::metadata(&log).is_ok_and(|meta| meta.len() > 1024 * 1024) {
            let _ = std::fs::remove_file(&log);
        }
        if let Ok(file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log)
        {
            // SAFETY: descriptors of this process.
            unsafe {
                libc::dup2(file.as_raw_fd(), 1);
                libc::dup2(file.as_raw_fd(), 2);
            }
        }
    }
    if let Ok(null) = std::fs::File::open("/dev/null") {
        // SAFETY: as above.
        unsafe { libc::dup2(null.as_raw_fd(), 0) };
    }
}

/// The window's terminal is this process's own already.
pub(crate) fn take_console() {}

/// The process group in the terminal's foreground.
pub(crate) fn foreground(master: &dyn MasterPty, _shell: Option<i32>) -> Option<i32> {
    master.process_group_leader()
}

/// Signals every process in session `session_id`, and its process group.
///
/// The group is signalled first and atomically, so a job that forks while the
/// member list is being read is still caught; the walk then reaches background
/// jobs an interactive shell moved into groups of their own.
fn signal_session(session_id: i32, signal: i32) {
    // `kill(-1, …)` is every process the user owns, and 0/1 are not sessions
    // this code created. Refuse rather than trust the caller.
    if session_id <= 1 {
        return;
    }
    // SAFETY: plain signal-sending syscalls on ids; no memory is involved.
    unsafe {
        libc::kill(-session_id, signal);
    }
    for pid in session_members(session_id) {
        // SAFETY: as above.
        unsafe {
            libc::kill(pid, signal);
        }
    }
}

// ---- finding programs ------------------------------------------------------

pub(crate) fn find_program(program: &OsStr, path: &OsStr) -> Option<PathBuf> {
    std::env::split_paths(path)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(program))
        .find(|candidate| is_executable(candidate))
}

fn is_executable(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

/// Runs `$SHELL -lic` with a constant script that prints `PATH` between
/// markers. Interactive *and* login, because people put `PATH` edits in
/// either `.profile` or `.bashrc`/`.zshrc`; the markers skip anything a
/// profile prints.
pub(crate) fn probe_login_path() -> Option<OsString> {
    let shell = std::env::var_os("SHELL").filter(|shell| !shell.is_empty())?;
    let script = format!("printf '\\n{MARKER}%s{MARKER}\\n' \"$PATH\"");
    let argv: Vec<OsString> =
        [shell, "-l".into(), "-i".into(), "-c".into(), script.into()].to_vec();
    parse_probe(&run_with_timeout(&argv, PROBE_TIMEOUT)?)
}

// ---- the terminal of a desk window -------------------------------------------

/// Puts the controlling terminal back as it was, however the client ends.
pub(crate) struct RawMode(libc::termios);

impl RawMode {
    pub(crate) fn enable() -> Option<Self> {
        let mut original: libc::termios = unsafe { std::mem::zeroed() };
        if unsafe { libc::tcgetattr(libc::STDIN_FILENO, &mut original) } != 0 {
            return None;
        }
        let mut raw = original;
        unsafe { libc::cfmakeraw(&mut raw) };
        unsafe { libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &raw) };
        Some(Self(original))
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        unsafe { libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &self.0) };
    }
}

/// The keys typed in the window, as its terminal sends them.
pub(crate) struct Keys;

impl Keys {
    pub(crate) fn new() -> Self {
        Self
    }

    pub(crate) fn read(&mut self) -> std::io::Result<Vec<u8>> {
        use std::io::Read;
        let mut buffer = [0u8; 4096];
        let read = std::io::stdin().read(&mut buffer)?;
        Ok(buffer[..read].to_vec())
    }
}

pub(crate) fn window_size() -> (u16, u16) {
    let mut size: libc::winsize = unsafe { std::mem::zeroed() };
    if unsafe { libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &mut size) } == 0
        && size.ws_row > 0
    {
        (size.ws_row, size.ws_col)
    } else {
        (24, 80)
    }
}
