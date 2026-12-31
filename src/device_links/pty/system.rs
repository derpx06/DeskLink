//! What shared terminals ask of Linux: the helper process, a session's
//! processes, and the terminal a desk window's client runs in. Another system
//! gives the same names in `engine/src/os/<system>/terminal.rs`.

use std::ffi::{OsStr, OsString};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use portable_pty::{CommandBuilder, MasterPty};

use super::launchers::{parse_probe, run_with_timeout, MARKER, PROBE_TIMEOUT};

pub(crate) use std::os::unix::net::{UnixListener, UnixStream};

type Master = Arc<Mutex<Box<dyn MasterPty + Send>>>;

// ---- the helper process ----------------------------------------------------

/// Whether `path` is a real (not linked) entry owned by this user.
pub(crate) fn owned_by_us(path: &std::path::Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    std::fs::symlink_metadata(path)
        .is_ok_and(|meta| !meta.file_type().is_symlink() && meta.uid() == unsafe { libc::getuid() })
}

/// The kernel's word on who connected: only this user may reach a shell.
pub(crate) fn same_user(stream: &UnixStream) -> bool {
    use std::os::fd::AsRawFd;
    let mut credentials = libc::ucred {
        pid: 0,
        uid: u32::MAX,
        gid: 0,
    };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    let ok = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut credentials as *mut libc::ucred).cast(),
            &mut len,
        )
    } == 0;
    ok && credentials.uid == unsafe { libc::getuid() }
}

/// The program that holds the sessions and shows one in a window: this one.
pub(crate) fn helper() -> PathBuf {
    super::host::own_executable(false)
}

/// Runs the starter `command`, which forks the real host and exits at once:
/// reaped here, so no zombie, and the host is nobody's child.
pub(crate) fn start_detached(command: &mut std::process::Command) -> std::io::Result<()> {
    let _ = command.spawn()?.wait();
    Ok(())
}

/// Forks into the background: the parent is `None` (and should exit), the
/// child becomes its own session with stdio on the log.
pub(crate) fn daemonize(log: Option<PathBuf>) -> bool {
    // SAFETY: called from `main` before any thread exists.
    match unsafe { libc::fork() } {
        -1 => true, // could not fork: serve from here
        0 => {
            unsafe { libc::setsid() };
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
                    use std::os::fd::AsRawFd;
                    unsafe {
                        libc::dup2(file.as_raw_fd(), 1);
                        libc::dup2(file.as_raw_fd(), 2);
                    }
                }
            }
            if let Ok(null) = std::fs::File::open("/dev/null") {
                use std::os::fd::AsRawFd;
                unsafe { libc::dup2(null.as_raw_fd(), 0) };
            }
            true
        }
        _ => false,
    }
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

/// Environment a phone-driven shell may inherit from DeskLink.
///
/// An allow-list, because the deny-list version of this is a leak waiting for
/// the next `DESKLINK_*` variable: DeskLink is started with TURN credentials
/// and other deployment inputs a terminal has no business reading. What is here
/// is what a login shell and GUI-launching tools need to behave normally.
const ALLOWED_ENVIRONMENT: &[&str] = &[
    "HOME",
    "USER",
    "LOGNAME",
    "SHELL",
    "PATH",
    "LANG",
    "DISPLAY",
    "WAYLAND_DISPLAY",
    "XAUTHORITY",
    "XDG_RUNTIME_DIR",
    "DBUS_SESSION_BUS_ADDRESS",
    // What GUI-launching tools and `xdg-open` read to find the desktop.
    "XDG_SESSION_TYPE",
    "XDG_SESSION_DESKTOP",
    "XDG_CURRENT_DESKTOP",
    "XDG_DATA_DIRS",
    "XDG_CONFIG_DIRS",
    "XDG_DATA_HOME",
    "XDG_CONFIG_HOME",
    "XDG_CACHE_HOME",
    "XDG_STATE_HOME",
];

/// Whether a phone's shell may see DeskLink's own variable `name`.
pub(crate) fn may_inherit(name: &str) -> bool {
    ALLOWED_ENVIRONMENT.contains(&name) || name.starts_with("LC_")
}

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

/// What opens a window with a terminal app: `program` with `args`.
pub(crate) fn window_command(program: &str, args: &[String]) -> std::process::Command {
    let mut command = std::process::Command::new(program);
    command.args(args);
    command
}

/// The window's terminal is this process's own already.
pub(crate) fn take_console() {}

/// The process group in the terminal's foreground.
pub(crate) fn foreground(master: &dyn MasterPty, _shell: Option<i32>) -> Option<i32> {
    master.process_group_leader()
}

/// Read from `/proc`. Unknown in a Flatpak: its sessions run on the host
/// through `flatpak-spawn`, whose processes the sandbox's `/proc` does not
/// show.
pub(crate) fn cwd(pid: i32) -> Option<PathBuf> {
    std::fs::read_link(format!("/proc/{pid}/cwd")).ok()
}

/// A process's name: `/proc/<pid>/comm`, else its argv[0]'s basename.
pub(crate) fn process_name(pid: i32) -> Option<String> {
    if let Ok(comm) = std::fs::read_to_string(format!("/proc/{pid}/comm")) {
        let comm = comm.trim();
        if !comm.is_empty() {
            return Some(comm.to_string());
        }
    }
    let cmdline = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let argv0 = cmdline.split(|byte| *byte == 0).next()?;
    let argv0 = String::from_utf8_lossy(argv0);
    let name = argv0.rsplit('/').next()?.trim_start_matches('-');
    (!name.is_empty()).then(|| name.to_string())
}

/// Whether process `pid` is stopped (`T`, e.g. by Ctrl-Z).
pub(crate) fn is_stopped(pid: i32) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/stat"))
        .ok()
        .and_then(|stat| {
            let state = stat.rsplit_once(')')?.1.trim_start().chars().next()?;
            Some(state == 'T' || state == 't')
        })
        .unwrap_or(false)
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

/// Live processes belonging to session `session_id`.
///
/// Linux only, via `/proc`; elsewhere the process-group signal above is all
/// there is. A session id cannot be reused as a pid while any process is still
/// in the session, so a match here is never somebody else's process. Zombies are
/// left out: they are already dead, and only waiting to be collected.
pub(crate) fn session_members(session_id: i32) -> Vec<i32> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    entries
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let pid: i32 = entry.file_name().to_str()?.parse().ok()?;
            let stat = std::fs::read_to_string(entry.path().join("stat")).ok()?;
            let (state, session) = parse_stat(&stat)?;
            (session == session_id && state != 'Z').then_some(pid)
        })
        .collect()
}

/// The state letter and session id in a `/proc/<pid>/stat` line.
///
/// The command name is in parentheses and may itself contain spaces and
/// parentheses, so fields are counted from the *last* `)`: after it come
/// state, ppid, pgrp, session.
pub(crate) fn parse_stat(stat: &str) -> Option<(char, i32)> {
    let after_name = &stat[stat.rfind(')')? + 1..];
    let mut fields = after_name.split_whitespace();
    let state = fields.next()?.chars().next()?;
    let session = fields.nth(2)?.parse().ok()?;
    Some((state, session))
}

// ---- finding programs ------------------------------------------------------

/// Terminal programs and how each is told to run a command: the arguments
/// that come before it (`{title}` is the window title). `x-terminal-emulator`
/// is Debian's alternatives link, the user's choice on Debian and Ubuntu.
pub(crate) const TERMINALS: &[(&str, &[&str])] = &[
    // The first seven are the original order, unchanged: a GNOME or KDE
    // machine picks exactly what it always did.
    ("kgx", &["--title", "{title}", "--"]),
    ("ptyxis", &["--new-window", "--"]),
    ("gnome-terminal", &["--title", "{title}", "--"]),
    ("konsole", &["-e"]),
    ("xdg-terminal-exec", &[]),
    // Other desktops' own terminals, before the general-purpose ones.
    ("xfce4-terminal", &["--title", "{title}", "-x"]),
    ("mate-terminal", &["--title", "{title}", "-x"]),
    ("lxterminal", &["--title={title}", "-e"]),
    ("qterminal", &["-e"]),
    // COSMIC's own: everything after `-e` is the program and its arguments (src/main.rs of
    // pop-os/cosmic-term); it has no title option. Ghostty: "`ghostty -e fish --with --custom
    // --args`" (ghostty.org/docs/config/reference, `command`). Neither run on a live desktop here.
    ("cosmic-term", &["-e"]),
    ("ghostty", &["-e"]),
    ("x-terminal-emulator", &["-e"]),
    ("kitty", &["--title", "{title}"]),
    ("alacritty", &["--title", "{title}", "-e"]),
    ("foot", &["--title", "{title}"]),
    ("wezterm", &["start", "--"]),
    ("terminator", &["--title", "{title}", "-x"]),
    ("urxvt", &["-title", "{title}", "-e"]),
    ("st", &["-t", "{title}", "-e"]),
    ("sakura", &["--title", "{title}", "-x"]),
    ("cool-retro-term", &["-e"]),
    ("xterm", &["-T", "{title}", "-e"]),
];
// Not listed: tilix, termite and deepin-terminal. Their `-e` takes one string
// to hand to a shell, not an argument list, so the attach command would need
// shell quoting that has not been checked against their documentation. Only
// the first five and xterm have been used on a live desktop; the rest follow
// each program's documented "run this command" flag and are unverified.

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

/// Tells when to look at the window's size again (on `SIGWINCH`).
pub(crate) struct SizeChanges(libc::sigset_t);

impl SizeChanges {
    /// Called before other threads exist, so they inherit the mask and the
    /// waiting thread receives the signal, without a handler.
    pub(crate) fn watch() -> Self {
        let set = winch_set();
        // SAFETY: a valid, initialised signal set; only this thread's mask changes.
        unsafe { libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut()) };
        Self(set)
    }

    /// Returns every few seconds anyway, in case another thread took it.
    pub(crate) fn wait(&self) {
        let timeout = libc::timespec {
            tv_sec: 5,
            tv_nsec: 0,
        };
        // SAFETY: valid set and timeout; no siginfo is wanted.
        unsafe { libc::sigtimedwait(&self.0, std::ptr::null_mut(), &timeout) };
    }
}

/// The set holding only `SIGWINCH`.
fn winch_set() -> libc::sigset_t {
    // SAFETY: `sigemptyset` initialises the set before `sigaddset` reads it.
    unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        libc::sigaddset(&mut set, libc::SIGWINCH);
        set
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
