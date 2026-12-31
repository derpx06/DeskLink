//! What shared terminals ask of Linux: the helper process, a session's
//! processes, and the terminal a desk window's client runs in. Another system
//! gives the same names in `engine/src/os/<system>/terminal.rs`.

use std::path::PathBuf;

pub(crate) use super::unix::*;

// ---- the helper process ----------------------------------------------------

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
            stdio_to(log);
            true
        }
        _ => false,
    }
}

// ---- one session -----------------------------------------------------------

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

/// What opens a window with a terminal app: `program` with `args`.
pub(crate) fn window_command(program: &str, args: &[String]) -> std::process::Command {
    let mut command = std::process::Command::new(program);
    command.args(args);
    command
}

// ---- the terminal of a desk window -------------------------------------------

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
