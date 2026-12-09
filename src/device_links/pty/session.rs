//! One PTY session: a real shell on this machine, outliving any one client.
//!
//! A session is deliberately **not** tied to a phone connection. The reader
//! thread keeps draining the PTY whether or not anyone is attached, because the
//! entire point of the feature is that a build keeps building while the phone
//! is in a pocket.
//!
//! Two consumers of every byte, both fed on every read:
//!
//! * an [`OutputRing`] — byte-exact replay for a short absence, so a client
//!   that blinked keeps its scrollback;
//! * a [`vt100::Parser`] — a screen model, so a client that was away for
//!   twenty minutes gets the *current screen* immediately instead of a
//!   megabyte of replay it would have to render to catch up.
//!
//! The snapshot path costs O(screen), not O(absence). That is the whole reason
//! the parser is here.
//!
//! Input goes the other way through a bounded queue and a writer thread of its
//! own, so a program that is not reading its terminal can never stall the
//! caller — see [`PtySession::write_input`].

use std::ffi::OsString;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{sync_channel, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use portable_pty::{Child, CommandBuilder, MasterPty, PtySize};
use uuid::Uuid;

use super::launchers;
use super::ring::{OutputRing, RING_BYTES};

/// Bytes taken from the PTY per read. Matches what sshx and RustDesk use; large
/// enough that a flood is not a syscall storm, small enough to stay responsive.
const READ_CHUNK: usize = 4 * 1024;

/// Clamp for client-supplied geometry. A terminal cannot be zero-sized, and an
/// absurd one would make the screen model allocate without bound — dimensions
/// arrive from the network and are not trusted. Two, not one: vt100 panics
/// drawing a wide character (CJK, emoji) on a one-column screen.
const MIN_DIMENSION: u16 = 2;
const MAX_DIMENSION: u16 = 1000;

/// Input chunks that may wait for the writer thread. Each is at most one wire
/// frame (16 KiB), so this bounds a stuck session at about 1 MiB of queued
/// keystrokes; beyond that input is refused rather than buffered without limit.
const INPUT_QUEUE_CHUNKS: usize = 64;

/// How long a finished shell's output may still be in flight before the
/// session counts as finished anyway. Normally the reader sees EOF as soon as
/// the last process holding the slave exits; a background job that outlives the
/// shell keeps the slave open, and the phone should not wait for it.
const EXIT_DRAIN_GRACE: Duration = Duration::from_millis(300);

/// Grace between hanging a closing session up and killing what ignored it.
const CLOSE_GRACE: Duration = Duration::from_millis(300);

/// How long a closing session's leader is waited for after `SIGKILL`.
const REAP_PATIENCE: Duration = Duration::from_secs(2);

/// Longest session title. The title is derived from a client-supplied argv[0]
/// and is repeated in every session list, so it must not be a way to inflate one.
pub(crate) const MAX_TITLE_CHARS: usize = 64;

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

/// The ssh agent's socket: unlocked keys, so a phone's shell gets it only
/// when a session password guards the terminals (see [`with_agent`]).
const AGENT_VARIABLE: &str = "SSH_AUTH_SOCK";

thread_local! {
    static WITH_AGENT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `run` (which starts a session on this thread) with the ssh agent
/// passed through to the shell when `agent` is true.
pub(crate) fn with_agent<R>(agent: bool, run: impl FnOnce() -> R) -> R {
    let before = WITH_AGENT.with(|cell| cell.replace(agent));
    let result = run();
    WITH_AGENT.with(|cell| cell.set(before));
    result
}

const FALLBACK_PATH: &str = "/usr/local/bin:/usr/bin:/bin";

/// Bumped whenever a session has new output, ends, or changes size (and by
/// the phone bridge when a request touches it): the threads that stream
/// output wait on this instead of polling the ring (an idle desk terminal
/// window was 80 wakeups a second, an attached phone 125).
static CHANGED: (Mutex<u64>, std::sync::Condvar) = (Mutex::new(0), std::sync::Condvar::new());

/// Something a terminal pump may want to send happened: wakes every waiting one.
pub(crate) fn changed() {
    if let Ok(mut generation) = CHANGED.0.lock() {
        *generation = generation.wrapping_add(1);
        CHANGED.1.notify_all();
    }
}

/// The change counter now; read it *before* looking for work and hand it to
/// [`wait_for_change`], so a change in between is not lost.
pub(crate) fn change_generation() -> u64 {
    CHANGED.0.lock().map_or(0, |generation| *generation)
}

/// Sleeps until something changed after `seen`, or `timeout` passes.
pub(crate) fn wait_for_change(seen: u64, timeout: Duration) {
    if let Ok(generation) = CHANGED.0.lock() {
        let _ = CHANGED
            .1
            .wait_timeout_while(generation, timeout, |generation| *generation == seen);
    }
}

/// What a client needs to render after attaching.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Resync {
    /// The client's offset is still in the ring: exact bytes, scrollback intact.
    Bytes { from: u64, data: Vec<u8> },
    /// Too much happened: reset and repaint from the screen model.
    Snapshot { at: u64, data: Vec<u8> },
}

/// Output state shared between the reader thread and every client.
///
/// No `Debug`: `vt100::Parser` does not implement it, and a screen model is
/// not something to dump into a log anyway — it is terminal contents.
struct Output {
    ring: OutputRing,
    parser: vt100::Parser,
    /// What the parser is fed through (the ring keeps the bytes as written).
    counts: CountClamp,
    /// Last time anything happened to this session — output, or a client
    /// attaching, typing or leaving. The idle reaper reads it.
    last_activity: Instant,
}

impl Output {
    /// Escape codes that reproduce the current screen on a fresh client.
    ///
    /// `\x1bc` (RIS) first, so we are not painting onto whatever the client had
    /// before — a reattach must not inherit a half-finished screen.
    ///
    /// The `?1049h` wrapper is ours, not `vt100`'s: `state_formatted` writes
    /// only the *active* grid and never announces that it is the alternate one.
    /// Without this, attaching while `vim` is open paints vim's screen into the
    /// client's normal buffer, and quitting vim then emits `?1049l` and drops
    /// the client into a buffer that never had the shell in it.
    fn snapshot(&self) -> Vec<u8> {
        snapshot_bytes(&self.parser)
    }
}

/// What a client attaching now is sent (see [`Output::snapshot`]); also what the
/// conformance corpus pins, so the test cannot drift from the product.
pub(crate) fn snapshot_bytes(parser: &vt100::Parser) -> Vec<u8> {
    let screen = parser.screen();
    let mut out = Vec::from(&b"\x1bc"[..]);
    if screen.alternate_screen() {
        out.extend_from_slice(b"\x1b[?1049h");
    }
    out.extend_from_slice(&screen.state_formatted());
    out
}

/// The desk windows open on a session, each with the size it last reported
/// (`None` before its first); the last one reported or typed last.
type DeskWindows = Vec<(u64, Option<(u16, u16)>)>;

pub(crate) struct LocalSession {
    id: String,
    title: String,
    /// Behind a lock like the child: `MasterPty` is `Send` but not `Sync`, and
    /// the registry hands out `Arc<LocalSession>` to several clients.
    master: Mutex<Box<dyn MasterPty + Send>>,
    /// Keystrokes waiting for the writer thread. Bounded, and only ever
    /// `try_send`: the caller is the peer worker thread.
    input: SyncSender<Vec<u8>>,
    child: Arc<Mutex<Box<dyn Child + Send + Sync>>>,
    /// Pid of the session leader, which is also the session and process-group id
    /// because the child called `setsid`.
    pid: Option<u32>,
    output: Arc<Mutex<Output>>,
    /// `ring.head()` published lock-free, so a pump that finds nothing new can
    /// say so without taking the output lock.
    head: Arc<AtomicU64>,
    /// The reader thread has seen EOF: every byte the program wrote is in the
    /// ring.
    eof: Arc<AtomicBool>,
    /// Set once by [`Self::close`]; a deliberate end, as opposed to the shell
    /// exiting on its own.
    closed: AtomicBool,
    exited_seen: OnceLock<Instant>,
    size: Mutex<(u16, u16)>,
    /// Terminal windows open on it at the desk, each with the size it last
    /// reported; the last entry is the window that reported or typed last.
    /// While there is one, it alone sets the size: a phone's keyboard or
    /// layout changing kept squeezing the desk window to the phone's shape.
    /// When one of two closes, the other's size is put back (F40).
    desk_windows: Mutex<DeskWindows>,
    next_desk_window: AtomicU64,
    /// The phone that holds an explicit claim on the size (it created the
    /// session, or the person tapped "Phone size"). While it does, a desk
    /// window shows the program top-left instead of setting the size, until
    /// the desk takes it back by being resized or typed in.
    phone_claim: Mutex<Option<String>>,
    /// When it was started, for the desk's terminal details.
    started: std::time::SystemTime,
}

impl std::fmt::Debug for LocalSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LocalSession")
            .field("id", &self.id)
            .field("title", &self.title)
            .finish_non_exhaustive()
    }
}

impl LocalSession {
    /// Spawns `command` on a new PTY. Pass `None` for the user's login shell.
    ///
    /// Either way the program runs with the allow-listed environment and starts
    /// in `$HOME`; see [`restricted`].
    #[cfg(test)]
    pub(crate) fn spawn(
        command: Option<CommandBuilder>,
        rows: u16,
        cols: u16,
    ) -> Result<Self, String> {
        Self::spawn_in(command, rows, cols, None, None)
    }

    /// [`Self::spawn`] starting in `cwd` (already checked to be a readable
    /// directory) and listed as `title`, when given.
    pub(crate) fn spawn_in(
        command: Option<CommandBuilder>,
        rows: u16,
        cols: u16,
        cwd: Option<&std::path::Path>,
        title: Option<&str>,
    ) -> Result<Self, String> {
        let (rows, cols) = clamp_size(rows, cols);
        let pair = portable_pty::native_pty_system()
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|error| format!("Could not open a DeskLink terminal: {error}"))?;

        // `new_default_prog` resolves the login shell the way a terminal
        // emulator does: $SHELL if it is executable, else the password
        // database, with `-basename` as argv[0] so profile scripts run and the
        // user's PATH additions actually exist.
        let mut command = restricted(command.unwrap_or_else(CommandBuilder::new_default_prog));

        let title = title.map_or_else(
            || describe(&command),
            |title| title.chars().take(MAX_TITLE_CHARS).collect(),
        );
        if let Some(cwd) = cwd {
            command.cwd(cwd);
        }
        // In a Flatpak, the shell and any program run on the host instead.
        if super::host::in_flatpak() {
            let argv = if command.is_default_prog() {
                super::host::host_login_shell()
            } else {
                super::host::host_command(command.get_argv())
            };
            let env: Vec<(OsString, OsString)> = command
                .iter_full_env_as_str()
                .map(|(key, value)| (key.into(), value.into()))
                .collect();
            let mut argv = argv;
            // `flatpak-spawn --host` starts in the host's $HOME otherwise.
            if let Some(cwd) = cwd {
                argv.insert(2, format!("--directory={}", cwd.display()).into());
            }
            command = CommandBuilder::from_argv(argv);
            for (key, value) in env {
                command.env(key, value);
            }
        } else if !command.is_default_prog() {
            // A bare name ("claude") runs from the login shell's PATH, and the
            // program gets that PATH too, so it can find its own helpers.
            let program = command.get_argv().first().cloned().unwrap_or_default();
            if let (Some(resolved), Some(path)) =
                (launchers::resolve(&program), launchers::login_path())
            {
                command.get_argv_mut()[0] = resolved.into_os_string();
                command.env("PATH", path);
            }
        }
        let child = pair
            .slave
            .spawn_command(command)
            .map_err(|error| format!("Could not start the DeskLink terminal: {error}"))?;
        let pid = child.process_id();
        // The slave is the child's now. Holding our copy would keep the master
        // readable forever after the shell exits, so the reader thread would
        // never see EOF and the session would never be reaped.
        drop(pair.slave);

        let master_fd = pair.master.as_raw_fd();
        let reader = pair
            .master
            .try_clone_reader()
            .map_err(|error| format!("Could not read the DeskLink terminal: {error}"))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|error| format!("Could not write to the DeskLink terminal: {error}"))?;

        let output = Arc::new(Mutex::new(Output {
            ring: OutputRing::new(RING_BYTES),
            parser: vt100::Parser::new(rows, cols, 0),
            counts: CountClamp::default(),
            last_activity: Instant::now(),
        }));
        let head = Arc::new(AtomicU64::new(0));
        let eof = Arc::new(AtomicBool::new(false));
        let session = Self {
            id: Uuid::new_v4().to_string(),
            title,
            master: Mutex::new(pair.master),
            input: spawn_writer(writer),
            child: Arc::new(Mutex::new(child)),
            pid,
            output: Arc::clone(&output),
            head: Arc::clone(&head),
            eof: Arc::clone(&eof),
            closed: AtomicBool::new(false),
            exited_seen: OnceLock::new(),
            size: Mutex::new((rows, cols)),
            desk_windows: Mutex::new(Vec::new()),
            next_desk_window: AtomicU64::new(0),
            phone_claim: Mutex::new(None),
            started: std::time::SystemTime::now(),
        };
        // SAFETY: dup of the master fd for the reader's own poll; the reader closes it.
        let poll_fd = master_fd
            .map(|fd| unsafe { libc::dup(fd) })
            .filter(|fd| *fd >= 0);
        spawn_reader(reader, output, head, eof, session.input.clone(), poll_fd);
        Ok(session)
    }

    pub(crate) fn id(&self) -> &str {
        &self.id
    }

    pub(crate) fn title(&self) -> &str {
        &self.title
    }

    pub(crate) fn started(&self) -> std::time::SystemTime {
        self.started
    }

    /// The shell's (session leader's) pid.
    pub(crate) fn shell_pid(&self) -> Option<i32> {
        self.pid.and_then(|pid| i32::try_from(pid).ok())
    }

    /// The process group in the terminal's foreground: the shell itself at a
    /// prompt, a job while one runs.
    pub(crate) fn foreground_pgrp(&self) -> Option<i32> {
        self.master.lock().ok()?.process_group_leader()
    }

    /// The foreground process's current directory (the shell's at a prompt),
    /// read from `/proc`. Unknown in a Flatpak: its sessions run on the host
    /// through `flatpak-spawn`, whose processes the sandbox's `/proc` does not
    /// show.
    pub(crate) fn cwd(&self) -> Option<std::path::PathBuf> {
        let pid = self.foreground_pgrp().or(self.shell_pid())?;
        std::fs::read_link(format!("/proc/{pid}/cwd")).ok()
    }

    /// The shell's program name ("bash", "zsh").
    pub(crate) fn shell_name(&self) -> Option<String> {
        process_name(self.shell_pid()?)
    }

    /// The phone's size claim. A panic while it was held does not make every
    /// later caller panic too: the claim is a plain value, still usable.
    fn claim(&self) -> std::sync::MutexGuard<'_, Option<String>> {
        self.phone_claim
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn desk_lock(&self) -> std::sync::MutexGuard<'_, DeskWindows> {
        self.desk_windows
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The size of the desk window that reported or typed last.
    fn desk_size(&self) -> Option<(u16, u16)> {
        self.desk_lock().last().and_then(|(_, size)| *size)
    }

    /// A desk window opened; the returned token names it to
    /// [`Self::desk_window_resized`] and [`Self::desk_window_closed`].
    pub(crate) fn desk_window_opened(&self) -> u64 {
        let window = self.next_desk_window.fetch_add(1, Ordering::AcqRel) + 1;
        self.desk_lock().push((window, None));
        changed();
        window
    }

    /// A desk window closed. If it was the one that set the size and another
    /// is still open, that one's size is put back (it showed the program at
    /// the closed window's shape until it was typed in). A phone's claim
    /// stays: a window closing (or the DeskLink window hiding its terminal) is
    /// not the person acting at the desk. The phone lets go by detaching.
    pub(crate) fn desk_window_closed(&self, window: u64) {
        // The claim first, held across the window list and the resize (the
        // order every other path takes): a resize of the remaining window
        // between the two could otherwise be undone by a stale size.
        let claim = self.claim();
        let back = {
            let mut windows = self.desk_lock();
            let was_last = windows.last().is_some_and(|(id, _)| *id == window);
            windows.retain(|(id, _)| *id != window);
            windows
                .last()
                .and_then(|(_, size)| *size)
                .filter(|_| was_last)
        };
        if let Some((rows, cols)) = back {
            if claim.is_none() && self.size() != (rows, cols) {
                let _ = self.resize(rows, cols);
            }
        }
        drop(claim);
        changed();
    }

    /// Whether a terminal window at the desk shows this session. That window's
    /// terminal answers the program's queries, so the phone must not.
    pub(crate) fn has_desk_window(&self) -> bool {
        !self.desk_lock().is_empty()
    }

    /// Whether a desk window owns the size; a phone then views it as it is.
    #[cfg(test)]
    pub(crate) fn desk_sets_size(&self) -> bool {
        self.has_desk_window() && !self.phone_sets_size()
    }

    /// Whether a phone holds the size claim.
    pub(crate) fn phone_sets_size(&self) -> bool {
        self.claim().is_some()
    }

    /// The device holding the size claim, if any.
    pub(crate) fn claim_holder(&self) -> Option<String> {
        self.claim().clone()
    }

    /// `device_id` takes the size and sets it to `rows` x `cols`.
    pub(crate) fn claim_for_phone(
        &self,
        device_id: &str,
        rows: u16,
        cols: u16,
    ) -> Result<(), String> {
        // The claim stays locked through the resize, so nobody sees it taken
        // while the size is still the old one.
        let mut claim = self.claim();
        *claim = Some(device_id.to_string());
        self.resize(rows, cols)
    }

    /// Resizes for `device_id` unless a desk window owns the size or another
    /// phone holds the claim: the check and the resize are one step under the
    /// claim lock, so a window opening or a claim landing in between cannot be
    /// resized over. With `only_if_changed` an unchanged size is left alone.
    /// `Ok(false)`: held back.
    pub(crate) fn resize_unless_held(
        &self,
        device_id: &str,
        rows: u16,
        cols: u16,
        only_if_changed: bool,
    ) -> Result<bool, String> {
        let claim = self.claim();
        let desk_owns = self.has_desk_window() && claim.is_none();
        let other_phone = claim.as_deref().is_some_and(|holder| holder != device_id);
        if desk_owns || other_phone {
            return Ok(false);
        }
        let (rows, cols) = clamp_size(rows, cols);
        if only_if_changed && self.size() == (rows, cols) {
            return Ok(true);
        }
        self.resize(rows, cols).map(|()| true)
    }

    /// Ends `device_id`'s claim (it let go, detached or went away) and puts a
    /// desk window back to the size it last reported.
    pub(crate) fn release_phone_claim(&self, device_id: &str) {
        // The claim stays locked until the desk's size is back: anyone who sees
        // it gone sees the size already changed (see `desk_window_size`).
        let mut claim = self.claim();
        if claim.as_deref() != Some(device_id) {
            return;
        }
        *claim = None;
        if let Some((rows, cols)) = self.desk_size() {
            let _ = self.resize(rows, cols);
        }
    }

    /// A desk window attached or was resized. It sets the size unless a phone
    /// holds the claim; `typed` is the person acting at the desk, which takes
    /// the claim back. Without a window token (the DeskLink window's own
    /// terminal, which says only its size) it is the open window of that size,
    /// else the last one.
    ///
    /// The claim lock is held across the resize: `phone_sets_size` therefore
    /// never reads "released" while the size is still the phone's (a reader
    /// that waits for the release and then reads the size used to catch the
    /// gap between the two).
    pub(crate) fn desk_window_size(&self, rows: u16, cols: u16, acted: bool) {
        let (rows, cols) = clamp_size(rows, cols);
        let window = {
            let windows = self.desk_lock();
            windows
                .iter()
                .rposition(|(_, size)| *size == Some((rows, cols)))
                .or(windows.len().checked_sub(1))
                .map(|index| windows[index].0)
        };
        self.desk_window_resized(window.unwrap_or(0), rows, cols, acted);
    }

    /// Desk window `window` reported `rows` x `cols` (it attached, was resized
    /// or typed in): it becomes the window that sets the size.
    pub(crate) fn desk_window_resized(&self, window: u64, rows: u16, cols: u16, acted: bool) {
        let (rows, cols) = clamp_size(rows, cols);
        // The claim first, as in `desk_window_closed`.
        let mut claim = self.claim();
        {
            let mut windows = self.desk_lock();
            if let Some(index) = windows.iter().position(|(id, _)| *id == window) {
                windows.remove(index);
                windows.push((window, Some((rows, cols))));
            }
        }
        if acted {
            *claim = None;
        }
        if claim.is_none() && self.size() != (rows, cols) {
            let _ = self.resize(rows, cols);
        }
    }

    pub(crate) fn size(&self) -> (u16, u16) {
        *self.size.lock().expect("DeskLink terminal size lock")
    }

    /// Queues client keystrokes for the PTY. **Never blocks.**
    ///
    /// A program that is not reading its terminal — a build, a `sleep`, a hung
    /// process — fills the kernel's input buffer after a few KiB, and a direct
    /// `write` then blocks. This runs on the peer worker thread with the bridge
    /// and registry locks held, so blocking here used to stall SDP, ICE, files
    /// and the handover for the whole peer. The bytes go to a writer thread
    /// through a bounded queue; when it is full the input is refused with an
    /// error the client can show, not buffered without limit.
    ///
    /// Control characters are written through untouched: `0x03` reaches the
    /// line discipline, which raises `SIGINT` in the *foreground process group*
    /// exactly as a physical terminal would. Nothing here interprets input —
    /// synthesising a signal ourselves would target the shell rather than
    /// whatever it is currently running.
    pub(crate) fn write_input(&self, bytes: &[u8]) -> Result<(), String> {
        match self.input.try_send(bytes.to_vec()) {
            Ok(()) => {
                self.touch();
                Ok(())
            }
            Err(TrySendError::Full(_)) => Err(
                "The program is not reading its input; DeskLink dropped what you typed".to_string(),
            ),
            Err(TrySendError::Disconnected(_)) => {
                Err("The DeskLink terminal is no longer accepting input".to_string())
            }
        }
    }

    /// Resizes the PTY and the screen model together.
    ///
    /// `resize` raises `SIGWINCH` for us; the parser must be told separately or
    /// the next snapshot would describe a screen of the old shape.
    pub(crate) fn resize(&self, rows: u16, cols: u16) -> Result<(), String> {
        let (rows, cols) = clamp_size(rows, cols);
        self.master
            .lock()
            .map_err(|_| "DeskLink terminal master lock poisoned".to_string())?
            .resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|error| format!("Could not resize the DeskLink terminal: {error}"))?;
        self.output
            .lock()
            .map_err(|_| "DeskLink terminal output lock poisoned".to_string())?
            .parser
            .screen_mut()
            .set_size(rows, cols);
        *self
            .size
            .lock()
            .map_err(|_| "DeskLink terminal size lock poisoned".to_string())? = (rows, cols);
        changed();
        Ok(())
    }

    /// Nudges full-screen programs into repainting after a snapshot.
    ///
    /// The snapshot carries only what `vt100` models; images, hyperlinks and
    /// exotic underlines are not in it. `SIGWINCH` to the foreground process
    /// group makes `vim`/`htop`/`tmux`/Ink/Ratatui redraw from their own state,
    /// and, unlike the width round trip this replaced, never lets a program
    /// draw a frame one column wider than the client's screen (every line of
    /// which wrapped, and Ink's relative erase then hit the wrong rows).
    pub(crate) fn nudge_redraw(&self) {
        if let Some(pgrp) = self.foreground_pgrp().filter(|pgrp| *pgrp > 1) {
            // SAFETY: killpg only sends a signal.
            unsafe { libc::killpg(pgrp, libc::SIGWINCH) };
        }
    }

    /// One past the last output byte, without taking the output lock.
    pub(crate) fn head(&self) -> u64 {
        self.head.load(Ordering::Acquire)
    }

    /// What to send a client attaching at `last_offset`.
    ///
    /// An offset the ring still holds gives at most `limit` bytes from it; the
    /// caller loops, advancing its offset, until it is level with
    /// [`Self::head`]. Anything the ring no longer holds gives a snapshot,
    /// which ignores `limit` — it is the whole screen or nothing.
    pub(crate) fn resync(&self, last_offset: Option<u64>, limit: usize) -> Result<Resync, String> {
        let output = self
            .output
            .lock()
            .map_err(|_| "DeskLink terminal output lock poisoned".to_string())?;
        if let Some(offset) = last_offset {
            if let Some(data) = output.ring.since(offset, limit) {
                return Ok(Resync::Bytes { from: offset, data });
            }
        }
        Ok(Resync::Snapshot {
            at: output.ring.head(),
            data: output.snapshot(),
        })
    }

    /// Records that a client did something with this session, so the idle
    /// reaper does not close one somebody is using.
    pub(crate) fn touch(&self) {
        if let Ok(mut output) = self.output.lock() {
            output.last_activity = Instant::now();
        }
    }

    /// Time since output, or a client last touched this session.
    pub(crate) fn idle_for(&self) -> Duration {
        self.output
            .lock()
            .map(|output| output.last_activity.elapsed())
            .unwrap_or_default()
    }

    /// Has the shell exited?
    pub(crate) fn exit_status(&self) -> Option<u32> {
        let status = self
            .child
            .lock()
            .ok()?
            .try_wait()
            .ok()
            .flatten()
            .map(|status| status.exit_code())?;
        self.exited_seen.get_or_init(Instant::now);
        Some(status)
    }

    /// The exit status, once the program has exited **and** everything it wrote
    /// has been read into the ring.
    ///
    /// Reporting an exit while the reader thread still has output in flight
    /// would have the client told the session ended before it saw the last
    /// line. Callers must read [`Self::head`] *after* this returns `Some`: the
    /// value is then final.
    pub(crate) fn finished(&self) -> Option<u32> {
        let status = self.exit_status()?;
        let seen = self.exited_seen.get().copied().unwrap_or_else(Instant::now);
        (self.eof.load(Ordering::Acquire) || seen.elapsed() >= EXIT_DRAIN_GRACE).then_some(status)
    }

    /// Whether [`Self::close`] has been called.
    pub(crate) fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }

    /// Ends the session deliberately, and everything the shell started with it.
    ///
    /// Hangs up the whole session first — a shell forwards `SIGHUP` to its jobs
    /// and a full-screen program saves its state — then kills whatever ignored
    /// it. The child is `setsid`, so its pid is the session id, and signalling
    /// by session catches background jobs a shell put in their own process
    /// group: killing only the direct child left them running, orphaned.
    ///
    /// Returns immediately; the escalation happens on a short-lived thread so
    /// a hung program cannot make the caller — usually holding the registry
    /// lock — wait.
    pub(crate) fn close(&self) {
        if self.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        changed();
        let Some(session_id) = self.pid.and_then(|pid| i32::try_from(pid).ok()) else {
            if let Ok(mut child) = self.child.lock() {
                let _ = child.kill();
            }
            return;
        };
        // Only while the leader is unreaped is its pid certainly still ours.
        // Once its exit has been collected the number is free to be reused, and
        // signalling "its" session could hit an unrelated process. A shell that
        // exited on its own leaves its background jobs running, exactly as a
        // terminal emulator's `exit` would.
        if self.exited_seen.get().is_some() {
            return;
        }
        signal_session(session_id, libc::SIGHUP);
        let child = Arc::clone(&self.child);
        thread::spawn(move || {
            let deadline = Instant::now() + CLOSE_GRACE;
            while Instant::now() < deadline && !session_members(session_id).is_empty() {
                thread::sleep(Duration::from_millis(20));
            }
            signal_session(session_id, libc::SIGKILL);
            // Collect the leader, but never sit on the child lock indefinitely
            // for a process stuck in the kernel.
            let give_up = Instant::now() + REAP_PATIENCE;
            while Instant::now() < give_up {
                let reaped = child
                    .lock()
                    .map_or(true, |mut child| !matches!(child.try_wait(), Ok(None)));
                if reaped {
                    break;
                }
                thread::sleep(Duration::from_millis(20));
            }
        });
    }
}

impl Drop for LocalSession {
    fn drop(&mut self) {
        self.close();
    }
}

/// A terminal session as the rest of DeskLink sees it: either owned by this
/// process (the terminal host itself, and tests) or held in the terminal host,
/// a separate process that outlives the app ([`super::remote`]). Every caller
/// holds an `Arc<PtySession>` and cannot tell which.
pub(crate) enum PtySession {
    Local(LocalSession),
    Remote(super::remote::RemoteSession),
}

macro_rules! delegate {
    ($( $(#[$meta:meta])* fn $name:ident(&self $(, $arg:ident: $ty:ty)*) $(-> $ret:ty)?; )*) => {
        impl PtySession {
            $( $(#[$meta])*
            pub(crate) fn $name(&self $(, $arg: $ty)*) $(-> $ret)? {
                match self {
                    Self::Local(session) => session.$name($($arg),*),
                    Self::Remote(session) => session.$name($($arg),*),
                }
            } )*
        }
    };
}

delegate! {
    fn id(&self) -> &str;
    fn title(&self) -> &str;
    fn started(&self) -> std::time::SystemTime;
    fn shell_pid(&self) -> Option<i32>;
    fn foreground_pgrp(&self) -> Option<i32>;
    fn cwd(&self) -> Option<std::path::PathBuf>;
    fn shell_name(&self) -> Option<String>;
    fn desk_window_opened(&self) -> u64;
    fn desk_window_closed(&self, window: u64);
    fn has_desk_window(&self) -> bool;
    #[cfg(test)]
    fn desk_sets_size(&self) -> bool;
    fn phone_sets_size(&self) -> bool;
    fn claim_holder(&self) -> Option<String>;
    fn claim_for_phone(&self, device_id: &str, rows: u16, cols: u16) -> Result<(), String>;
    fn resize_unless_held(&self, device_id: &str, rows: u16, cols: u16, only_if_changed: bool) -> Result<bool, String>;
    fn release_phone_claim(&self, device_id: &str);
    fn desk_window_size(&self, rows: u16, cols: u16, acted: bool);
    fn desk_window_resized(&self, window: u64, rows: u16, cols: u16, acted: bool);
    fn size(&self) -> (u16, u16);
    fn write_input(&self, bytes: &[u8]) -> Result<(), String>;
    fn resize(&self, rows: u16, cols: u16) -> Result<(), String>;
    fn nudge_redraw(&self);
    fn head(&self) -> u64;
    fn resync(&self, last_offset: Option<u64>, limit: usize) -> Result<Resync, String>;
    fn touch(&self);
    fn idle_for(&self) -> Duration;
    fn exit_status(&self) -> Option<u32>;
    fn finished(&self) -> Option<u32>;
    fn is_closed(&self) -> bool;
    fn close(&self);
}

impl std::fmt::Debug for PtySession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PtySession")
            .field("id", &self.id())
            .field("title", &self.title())
            .finish_non_exhaustive()
    }
}

impl PtySession {
    pub(crate) fn spawn_in(
        command: Option<CommandBuilder>,
        rows: u16,
        cols: u16,
        cwd: Option<&std::path::Path>,
        title: Option<&str>,
    ) -> Result<Self, String> {
        LocalSession::spawn_in(command, rows, cols, cwd, title).map(Self::Local)
    }
}

/// Feeds queued keystrokes to the PTY on a thread of its own.
///
/// This is the only place a write to the master may block, and blocking here
/// only parks this thread. It ends when the session is dropped (the queue
/// closes) or the PTY refuses the write (the program is gone).
fn spawn_writer(mut writer: Box<dyn Write + Send>) -> SyncSender<Vec<u8>> {
    let (queue, incoming) = sync_channel::<Vec<u8>>(INPUT_QUEUE_CHUNKS);
    thread::spawn(move || {
        while let Ok(bytes) = incoming.recv() {
            if writer
                .write_all(&bytes)
                .and_then(|()| writer.flush())
                .is_err()
            {
                break;
            }
        }
    });
    queue
}

/// `CSI ? 2026 $ p`: "do you support synchronized output?". Claude Code, neovim, helix and
/// zellij ask it at start-up and draw each frame between `CSI ? 2026 h` and `l` only if told yes;
/// asked of nothing that answers, they repaint in the open and a phone shows every half-erased
/// frame as flicker. DeskLink answers it, once, whatever terminal (a desk window, a phone, none)
/// is attached: every viewer either holds the frame (the phone does) or ignores the unknown mode.
///
/// It is answered wherever it appears in the output while the PTY is open, as a real terminal
/// does: `cat` of a file that contains it gets the reply typed into the shell, like xterm or
/// kitty would. Nothing is answered after EOF (the reader has stopped).
const SYNC_QUERY: &[u8] = b"\x1b[?2026$p";

/// `CSI ? 2026 ; 2 $ y`: supported, currently reset.
const SYNC_SUPPORTED_REPLY: &[u8] = b"\x1b[?2026;2$y";

/// How long the head of a query cut by a read boundary waits for the rest before it is shown
/// as it is: a program that goes quiet after `ESC [` still shows its last bytes.
const HELD_PREFIX_WAIT: Duration = Duration::from_millis(50);

/// Replies waiting for a full input queue (the program is not reading its input) on threads of
/// their own. Beyond this many, a probe-spamming program that never reads loses the extra ones.
const MAX_WAITING_REPLIES: usize = 4;

/// Takes [`SYNC_QUERY`] out of the output, so that exactly one party answers it: a desk window's
/// terminal would answer too (or answer "unknown" first), and two replies are one stray keystroke
/// sequence for the program. A query cut by the read boundary is held until the rest arrives, or
/// [`HELD_PREFIX_WAIT`] passes, or the PTY closes.
#[derive(Default)]
struct SyncQueryFilter {
    held: Vec<u8>,
}

impl SyncQueryFilter {
    /// The bytes to show, and how many queries were removed.
    fn filter(&mut self, input: &[u8]) -> (Vec<u8>, usize) {
        let mut data = std::mem::take(&mut self.held);
        data.extend_from_slice(input);
        let mut out = Vec::with_capacity(data.len());
        let mut found = 0;
        let mut i = 0;
        while i < data.len() {
            if data[i] != 0x1b {
                out.push(data[i]);
                i += 1;
                continue;
            }
            let rest = &data[i..];
            if rest.starts_with(SYNC_QUERY) {
                found += 1;
                i += SYNC_QUERY.len();
            } else if rest.len() < SYNC_QUERY.len() && SYNC_QUERY.starts_with(rest) {
                self.held = rest.to_vec();
                break;
            } else {
                out.push(0x1b);
                i += 1;
            }
        }
        (out, found)
    }

    fn holding(&self) -> bool {
        !self.held.is_empty()
    }

    /// The held head of a query, to be shown as output after all.
    fn release(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.held)
    }
}

/// Bytes of an unfinished `CSI` held for the next read; longer is not a real sequence.
const CSI_HELD_MAX: usize = 256;

/// Clamps the counts of plain (non-private) `CSI` sequences to [`MAX_DIMENSION`] before the
/// screen model sees them. vt100 0.16 runs `CSI n @` (insert characters), `CSI n L` (insert
/// lines) and `CSI n T` (scroll down) as `n` single steps without a clamp: one `ESC[65535@`
/// was ~2e9 cell moves under the output lock, which the pump thread and the window's
/// terminal previews wait on. No grid is larger than [`MAX_DIMENSION`], so a larger count
/// does nothing more; private modes (`?2026`) are left alone. An unfinished sequence waits
/// for its rest, as the parser itself would; one longer than [`CSI_HELD_MAX`] is dropped.
/// Unlike [`SyncQueryFilter`] nothing held is flushed on a timer: the parser keeps an unfinished
/// sequence just the same (it shows nothing until the rest), and one released early would let
/// its rest (`5@` after `ESC[6553`) reach the parser unclamped.
#[derive(Default)]
struct CountClamp {
    held: Vec<u8>,
}

impl CountClamp {
    fn filter(&mut self, input: &[u8]) -> Vec<u8> {
        let mut data = std::mem::take(&mut self.held);
        data.extend_from_slice(input);
        let mut out = Vec::with_capacity(data.len());
        let mut i = 0;
        while i < data.len() {
            if data[i] != 0x1b || data.get(i + 1).is_some_and(|&next| next != b'[') {
                out.push(data[i]);
                i += 1;
                continue;
            }
            let params = i + 2;
            let end = data[params.min(data.len())..]
                .iter()
                .position(|b| !matches!(b, b'0'..=b'9' | b';' | b':'))
                .map(|at| params + at);
            match end {
                None if data.len() - i <= CSI_HELD_MAX => {
                    self.held = data[i..].to_vec();
                    break;
                }
                // Not a real sequence (the parser keeps 32 parameters): dropped.
                None => i = data.len(),
                Some(end) => {
                    out.extend_from_slice(b"\x1b[");
                    let mut count: Option<u16> = None;
                    for &byte in &data[params..end] {
                        if byte.is_ascii_digit() {
                            let digit = u16::from(byte - b'0');
                            count = Some((count.unwrap_or(0) * 10 + digit).min(MAX_DIMENSION));
                        } else {
                            push_count(&mut out, count.take());
                            out.push(byte);
                        }
                    }
                    push_count(&mut out, count);
                    i = end;
                }
            }
        }
        out
    }
}

fn push_count(out: &mut Vec<u8>, count: Option<u16>) {
    if let Some(count) = count {
        out.extend_from_slice(count.to_string().as_bytes());
    }
}

/// Queues [`SYNC_SUPPORTED_REPLY`] as input. A full queue (the program has not read its input
/// for a while) must not lose it, and must not stop the reader either - the program may be
/// blocked writing output - so the reply waits for room on a thread of its own.
fn send_sync_reply(replies: &SyncSender<Vec<u8>>, waiting: &Arc<std::sync::atomic::AtomicUsize>) {
    let Err(TrySendError::Full(reply)) = replies.try_send(SYNC_SUPPORTED_REPLY.to_vec()) else {
        return;
    };
    if waiting.fetch_add(1, Ordering::AcqRel) >= MAX_WAITING_REPLIES {
        waiting.fetch_sub(1, Ordering::AcqRel);
        return;
    }
    let replies = replies.clone();
    let waiting = Arc::clone(waiting);
    thread::spawn(move || {
        // Err: the writer is gone with the program; nothing left to answer.
        let _ = replies.send(reply);
        waiting.fetch_sub(1, Ordering::AcqRel);
    });
}

/// Whether `fd` has something to read within `wait` (or cannot be polled: then the caller's
/// blocking read decides).
fn readable_within(fd: Option<i32>, wait: Duration) -> bool {
    let Some(fd) = fd else {
        return true;
    };
    let mut poll = libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    };
    let millis = i32::try_from(wait.as_millis()).unwrap_or(i32::MAX);
    // SAFETY: one valid pollfd on our own stack; the fd is the reader's own dup.
    unsafe { libc::poll(&mut poll, 1, millis) != 0 }
}

/// Drains the PTY forever, feeding both the ring and the screen model.
///
/// Deliberately a plain OS thread with a blocking read: this codebase has no
/// async runtime, sessions number in the single digits, and a blocking read is
/// both smaller and the shape `portable-pty` is built for — its master fd is
/// never set non-blocking. `poll_fd` (a dup of the master the reader owns and
/// closes) is only used to time out a held query head.
fn spawn_reader(
    mut reader: Box<dyn Read + Send>,
    output: Arc<Mutex<Output>>,
    head: Arc<AtomicU64>,
    eof: Arc<AtomicBool>,
    replies: SyncSender<Vec<u8>>,
    poll_fd: Option<i32>,
) {
    thread::spawn(move || {
        let mut buffer = [0u8; READ_CHUNK];
        let mut queries = SyncQueryFilter::default();
        let waiting = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let show = |bytes: &[u8]| -> bool {
            if bytes.is_empty() {
                return true;
            }
            let Ok(mut output) = output.lock() else {
                return false;
            };
            let output = &mut *output;
            output.parser.process(&output.counts.filter(bytes));
            output.ring.push(bytes);
            output.last_activity = Instant::now();
            head.store(output.ring.head(), Ordering::Release);
            changed();
            true
        };
        loop {
            // The head of a query is waiting for the rest: not for long.
            if queries.holding() && !readable_within(poll_fd, HELD_PREFIX_WAIT) {
                if !show(&queries.release()) {
                    break;
                }
                continue;
            }
            match reader.read(&mut buffer) {
                // `portable-pty` maps the slave-closed `EIO` to a clean EOF, so
                // this is the normal end of a session, not an error.
                Ok(0) => break,
                Ok(count) => {
                    let (bytes, asked) = queries.filter(&buffer[..count]);
                    for _ in 0..asked {
                        send_sync_reply(&replies, &waiting);
                    }
                    if !show(&bytes) {
                        break;
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
        // A held head is output like any other; it is not answered.
        show(&queries.release());
        if let Some(fd) = poll_fd {
            // SAFETY: our own dup, closed once.
            unsafe {
                libc::close(fd);
            }
        }
        eof.store(true, Ordering::Release);
        changed();
    });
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
fn session_members(session_id: i32) -> Vec<i32> {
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
fn parse_stat(stat: &str) -> Option<(char, i32)> {
    let after_name = &stat[stat.rfind(')')? + 1..];
    let mut fields = after_name.split_whitespace();
    let state = fields.next()?.chars().next()?;
    let session = fields.nth(2)?.parse().ok()?;
    Some((state, session))
}

/// The variables a phone-driven shell may inherit, from `vars`.
fn allowed_environment(
    vars: impl IntoIterator<Item = (OsString, OsString)>,
) -> Vec<(OsString, OsString)> {
    vars.into_iter()
        .filter(|(name, _)| {
            name.to_str().is_some_and(|name| {
                ALLOWED_ENVIRONMENT.contains(&name)
                    || name.starts_with("LC_")
                    || (name == AGENT_VARIABLE && WITH_AGENT.with(std::cell::Cell::get))
            })
        })
        .collect()
}

/// `command` with DeskLink's own environment replaced by the allow-list.
///
/// `CommandBuilder` starts from a copy of this process's environment, which
/// includes whatever DeskLink was launched with. The shell is started in
/// `$HOME` (falling back to the passwd entry, which `portable-pty` also
/// consults) exactly as a terminal emulator would, and argv is untouched: it
/// is never a shell string.
fn restricted(mut command: CommandBuilder) -> CommandBuilder {
    command.env_clear();
    let mut have_home = false;
    let mut have_path = false;
    for (name, value) in allowed_environment(std::env::vars_os()) {
        have_home |= name == "HOME";
        have_path |= name == "PATH";
        command.env(name, value);
    }
    if !have_home {
        if let Some(home) = dirs::home_dir() {
            command.env("HOME", home);
        }
    }
    if !have_path {
        command.env("PATH", FALLBACK_PATH);
    }
    command.env("TERM", "xterm-256color");
    command.env("COLORTERM", "truecolor");
    let var = |name: &str| {
        command
            .get_env(name)
            .map(|v| v.to_string_lossy().into_owned())
    };
    let fix = utf8_fix(var("LC_ALL"), var("LC_CTYPE"), var("LANG"));
    if let Some((name, value)) = fix {
        command.env(name, value);
    }
    command
}

/// The UTF-8 locale a session needs. Box drawing, wide characters and every
/// program that honours the locale (readline, less, vim, tmux) are wrong in a
/// `C`/POSIX or Latin-1 one, and a DeskLink started by D-Bus or systemd may have
/// no `LANG` at all. `None` when the inherited locale already is UTF-8.
fn utf8_fix(
    lc_all: Option<String>,
    lc_ctype: Option<String>,
    lang: Option<String>,
) -> Option<(&'static str, &'static str)> {
    const FIX: &str = "C.UTF-8";
    let utf8 = |v: &str| {
        let v = v.to_ascii_lowercase();
        v.contains("utf-8") || v.contains("utf8")
    };
    let set = |v: &Option<String>| v.as_deref().filter(|v| !v.is_empty()).map(str::to_owned);
    if let Some(all) = set(&lc_all) {
        return (!utf8(&all)).then_some(("LC_ALL", FIX));
    }
    if let Some(ctype) = set(&lc_ctype) {
        return (!utf8(&ctype)).then_some(("LC_CTYPE", FIX));
    }
    match set(&lang) {
        Some(lang) if utf8(&lang) => None,
        // `en_IN` and friends are UTF-8 in glibc without saying so, but only
        // the name tells: ask the C library what the locale really is.
        Some(lang) if locale_is_utf8(&lang) => None,
        _ => Some(("LANG", FIX)),
    }
}

/// Whether glibc's locale `name` uses UTF-8 (it can be installed without
/// `.UTF-8` in its name).
fn locale_is_utf8(name: &str) -> bool {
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

fn clamp_size(rows: u16, cols: u16) -> (u16, u16) {
    (
        rows.clamp(MIN_DIMENSION, MAX_DIMENSION),
        cols.clamp(MIN_DIMENSION, MAX_DIMENSION),
    )
}

/// A short human label for the session list.
fn describe(command: &CommandBuilder) -> String {
    if command.is_default_prog() {
        return "Shell".to_string();
    }
    command
        .get_argv()
        .first()
        .map(|arg| {
            arg.to_string_lossy()
                .chars()
                .take(MAX_TITLE_CHARS)
                .collect()
        })
        .unwrap_or_else(|| "Terminal".to_string())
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// Waits for the reader thread to observe at least `wanted` bytes.
    ///
    /// The reader is a real thread reading a real PTY, so there is no virtual
    /// clock to step here the way `test_link` does — poll with a ceiling rather
    /// than sleeping a fixed amount and hoping.
    fn wait_for_output(session: &LocalSession, wanted: u64) -> bool {
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            if session.head() >= wanted {
                return true;
            }
            thread::sleep(Duration::from_millis(20));
        }
        false
    }

    fn wait_for_contents(session: &LocalSession, needle: &str) -> bool {
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            if let Ok(output) = session.output.lock() {
                if output.parser.screen().contents().contains(needle) {
                    return true;
                }
            }
            thread::sleep(Duration::from_millis(20));
        }
        false
    }

    fn echo_session(text: &str) -> LocalSession {
        let mut command = CommandBuilder::new("/bin/sh");
        command.args(["-c", &format!("printf '{text}'")]);
        LocalSession::spawn(Some(command), 24, 80).expect("spawn echo session")
    }

    #[test]
    fn a_spawned_program_reaches_both_the_ring_and_the_screen() {
        let session = echo_session("desklink-terminal");
        assert!(wait_for_output(&session, 1), "no output was read");
        assert!(
            wait_for_contents(&session, "desklink-terminal"),
            "screen model never saw the output"
        );
        match session.resync(Some(0), usize::MAX).unwrap() {
            Resync::Bytes { from, data } => {
                assert_eq!(from, 0);
                assert!(String::from_utf8_lossy(&data).contains("desklink-terminal"));
            }
            other => panic!("expected exact replay, got {other:?}"),
        }
    }

    /// The pumps sleep on the change signal instead of polling the ring, so
    /// output must end their wait at once (a 30 s wait here would fail the
    /// test long before it timed out on its own).
    #[test]
    fn output_wakes_a_waiting_pump() {
        let seen = change_generation();
        let session = echo_session("wake");
        let started = Instant::now();
        while session.head() == 0 && started.elapsed() < Duration::from_secs(5) {
            wait_for_change(seen, Duration::from_secs(30));
        }
        assert!(session.head() > 0, "no output was read");
        assert!(started.elapsed() < Duration::from_secs(5));
        assert_ne!(change_generation(), seen);
    }

    /// The reattach contract: an offset the ring still holds replays exactly,
    /// and anything older falls back to a snapshot rather than a corrupt
    /// stream that starts mid-escape-sequence.
    #[test]
    fn an_unknown_offset_falls_back_to_a_snapshot() {
        let session = echo_session("hello");
        assert!(wait_for_output(&session, 1));
        let head = session.head();
        match session.resync(Some(head + 9_999), usize::MAX).unwrap() {
            Resync::Snapshot { at, data } => {
                assert_eq!(at, head);
                assert!(data.starts_with(b"\x1bc"), "snapshot must reset first");
            }
            other => panic!("expected a snapshot, got {other:?}"),
        }
    }

    /// A first-time attach has no offset at all and must still get a paintable
    /// screen rather than an empty stream.
    #[test]
    fn a_first_attach_gets_a_snapshot() {
        let session = echo_session("hi");
        assert!(wait_for_output(&session, 1));
        assert!(matches!(
            session.resync(None, usize::MAX).unwrap(),
            Resync::Snapshot { .. }
        ));
    }

    #[test]
    fn a_resize_is_held_back_by_a_desk_window_or_another_phones_claim_in_one_step() {
        let session = LocalSession::spawn(None, 24, 80).expect("spawn shell");
        // Nobody owns it: the phone sizes it (and an unchanged size is left).
        assert_eq!(session.resize_unless_held("a", 30, 100, true), Ok(true));
        assert_eq!(session.size(), (30, 100));
        assert_eq!(session.resize_unless_held("a", 30, 100, true), Ok(true));
        // A desk window owns the size: held back.
        let window = session.desk_window_opened();
        assert_eq!(session.resize_unless_held("a", 50, 90, false), Ok(false));
        assert_eq!(session.size(), (30, 100));
        // Phone `a` claims it: `a` resizes, `b` is held back, the desk window
        // no longer owns it.
        session.claim_for_phone("a", 33, 77).unwrap();
        assert_eq!(session.resize_unless_held("a", 34, 78, false), Ok(true));
        assert_eq!(session.size(), (34, 78));
        assert_eq!(session.resize_unless_held("b", 60, 60, false), Ok(false));
        assert_eq!(session.size(), (34, 78));
        // The claim goes: the desk window owns it again.
        session.release_phone_claim("a");
        assert_eq!(session.resize_unless_held("a", 40, 40, false), Ok(false));
        session.desk_window_closed(window);
        assert_eq!(session.resize_unless_held("b", 40, 41, false), Ok(true));
        assert_eq!(session.size(), (40, 41));
    }

    #[test]
    fn closing_one_of_two_desk_windows_gives_the_size_to_the_other() {
        let session = LocalSession::spawn(None, 24, 80).expect("spawn shell");
        let a = session.desk_window_opened();
        session.desk_window_resized(a, 40, 120, false);
        let b = session.desk_window_opened();
        session.desk_window_resized(b, 30, 90, false);
        assert_eq!(session.size(), (30, 90));
        session.desk_window_closed(b);
        assert_eq!(
            session.size(),
            (40, 120),
            "the window left sets the size again"
        );
        // Closing a window that did not set the size changes nothing.
        let c = session.desk_window_opened();
        session.desk_window_resized(c, 20, 70, false);
        session.desk_window_resized(a, 41, 121, true);
        session.desk_window_closed(c);
        assert_eq!(session.size(), (41, 121));
        session.desk_window_closed(a);
        assert!(!session.has_desk_window());
    }

    /// A panic while the claim was held must not make every later caller panic.
    #[test]
    fn a_poisoned_claim_lock_does_not_panic_later_callers() {
        let session = Arc::new(LocalSession::spawn(None, 24, 80).expect("spawn shell"));
        let poisoner = Arc::clone(&session);
        let _ = std::thread::spawn(move || {
            let _held = poisoner.phone_claim.lock().unwrap();
            panic!("a caller died holding the claim");
        })
        .join();
        assert!(session.phone_claim.is_poisoned());
        assert!(!session.phone_sets_size());
        session.claim_for_phone("a", 30, 50).unwrap();
        assert_eq!(session.claim_holder().as_deref(), Some("a"));
        session.desk_window_size(40, 120, true);
        assert!(!session.phone_sets_size());
        assert_eq!(session.size(), (40, 120));
        session.release_phone_claim("a");
    }

    #[test]
    fn resize_moves_the_pty_and_the_screen_model_together() {
        let session = LocalSession::spawn(None, 24, 80).expect("spawn shell");
        session.resize(40, 100).expect("resize");
        assert_eq!(session.size(), (40, 100));
        let output = session.output.lock().unwrap();
        assert_eq!(output.parser.screen().size(), (40, 100));
    }

    /// Dimensions arrive from the network. Zero would be rejected by the
    /// kernel and an absurd value would make the screen model allocate without
    /// bound, so both ends are clamped before they reach either.
    #[test]
    fn hostile_dimensions_are_clamped() {
        assert_eq!(clamp_size(0, 0), (MIN_DIMENSION, MIN_DIMENSION));
        assert_eq!(
            clamp_size(u16::MAX, u16::MAX),
            (MAX_DIMENSION, MAX_DIMENSION)
        );
        let session = LocalSession::spawn(None, 0, 0).expect("spawn shell");
        assert_eq!(session.size(), (MIN_DIMENSION, MIN_DIMENSION));
    }

    #[test]
    fn a_wide_character_on_the_narrowest_screen_does_not_panic() {
        let (rows, cols) = clamp_size(0, 0);
        let mut parser = vt100::Parser::new(rows, cols, 0);
        parser.process("界😀a界".as_bytes());
        parser.screen_mut().set_size(rows, cols);
        parser.process("界".as_bytes());
    }

    #[test]
    fn huge_csi_counts_are_clamped_however_the_read_is_cut() {
        let stream = b"a\x1b[65535@b\x1b[2;99999T\x1b[?2026h\x1b[38;5;200m\x1b[1000L\x1b[0001;x";
        let want = b"a\x1b[1000@b\x1b[2;1000T\x1b[?2026h\x1b[38;5;200m\x1b[1000L\x1b[1;x";
        for cut in 0..=stream.len() {
            let mut counts = CountClamp::default();
            let mut shown = counts.filter(&stream[..cut]);
            shown.extend(counts.filter(&stream[cut..]));
            assert_eq!(shown, want, "cut at {cut}");
        }
        // A runaway parameter list is not held without bound.
        let mut counts = CountClamp::default();
        let mut runaway = b"\x1b[".to_vec();
        runaway.extend(std::iter::repeat_n(b'9', 1000));
        assert!(counts.filter(&runaway).is_empty());
        assert_eq!(counts.filter(b"@x"), b"@x");
    }

    /// `ESC[65535@` went to vt100 as 65535 single-cell inserts on a growing
    /// row: seconds of memmove with the output lock held.
    #[test]
    fn a_huge_insert_count_reaches_the_screen_model_quickly() {
        let mut parser = vt100::Parser::new(24, 80, 0);
        let mut counts = CountClamp::default();
        let started = Instant::now();
        for _ in 0..20 {
            parser.process(&counts.filter(b"abc\r\x1b[65535@\x1b[65535L\x1b[65535T"));
        }
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "{:?}",
            started.elapsed()
        );
    }

    #[test]
    fn the_sync_query_is_taken_out_and_counted_however_the_read_is_cut() {
        let stream = b"ab\x1b[?2026$pcd\x1b[?25l\x1b[?2026$pef";
        for cut in 0..=stream.len() {
            let mut filter = SyncQueryFilter::default();
            let (mut shown, mut asked) = filter.filter(&stream[..cut]);
            let (rest, more) = filter.filter(&stream[cut..]);
            shown.extend(rest);
            asked += more;
            assert_eq!(asked, 2, "cut at {cut}");
            assert_eq!(shown, b"abcd\x1b[?25lef", "cut at {cut}");
        }
        // Other sequences, and a lone ESC, pass through untouched.
        let mut filter = SyncQueryFilter::default();
        let (shown, asked) = filter.filter(b"\x1b[?2026h\x1b[?2026l\x1b\x1b[1m\x1b[?2026$y");
        assert_eq!(asked, 0);
        assert_eq!(shown, b"\x1b[?2026h\x1b[?2026l\x1b\x1b[1m\x1b[?2026$y");
        // A head that never gets its rest is released as it was.
        let mut filter = SyncQueryFilter::default();
        assert_eq!(filter.filter(b"x\x1b[?20"), (b"x".to_vec(), 0));
        assert!(filter.holding());
        assert_eq!(filter.release(), b"\x1b[?20");
        assert!(!filter.holding());
    }

    /// Every byte the program wrote so far, from the ring.
    fn ring_bytes(session: &LocalSession) -> Vec<u8> {
        match session.resync(Some(0), usize::MAX) {
            Ok(Resync::Bytes { data, .. }) => data,
            _ => Vec::new(),
        }
    }

    fn wait_for_bytes(session: &LocalSession, needle: &[u8]) -> bool {
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            if ring_bytes(session)
                .windows(needle.len())
                .any(|w| w == needle)
            {
                return true;
            }
            thread::sleep(Duration::from_millis(20));
        }
        false
    }

    /// The line discipline echoes what DeskLink types into the PTY, control characters as `^[`:
    /// so the reply is read back through the PTY itself.
    const ECHOED_REPLY: &[u8] = b"^[[?2026;2$y";

    /// Claude Code asks `CSI ? 2026 $ p` at start-up and only wraps its frames in synchronized output
    /// if something answers. Nothing did, so a phone showed every half-erased repaint.
    #[test]
    fn a_program_asking_for_synchronized_output_is_told_it_is_supported() {
        let mut command = CommandBuilder::new("/bin/sh");
        command.args(["-c", "printf 'ask:\\033[?2026$p:'; sleep 5"]);
        let session = LocalSession::spawn(Some(command), 24, 80).expect("spawn sync probe");
        assert!(
            wait_for_bytes(&session, ECHOED_REPLY),
            "the program got no answer: {:?}",
            String::from_utf8_lossy(&ring_bytes(&session))
        );
        let output = ring_bytes(&session);
        assert!(
            output.windows(5).any(|w| w == b"ask::"),
            "the query reached the output"
        );
        session.close();
    }

    /// A program that has not read its input for a while (the queue is full) still gets its answer
    /// once it reads, behind what was already queued, and the reader is not blocked meanwhile.
    #[test]
    fn the_reply_waits_for_a_full_input_queue_instead_of_being_lost() {
        let (queue, incoming) = sync_channel::<Vec<u8>>(1);
        queue.send(b"typed".to_vec()).unwrap();
        let waiting = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let started = Instant::now();
        send_sync_reply(&queue, &waiting);
        assert!(
            started.elapsed() < Duration::from_millis(500),
            "the reader was blocked"
        );
        assert_eq!(incoming.recv().unwrap(), b"typed");
        assert_eq!(
            incoming.recv_timeout(Duration::from_secs(5)).unwrap(),
            SYNC_SUPPORTED_REPLY
        );
    }

    /// The head of a query held back at a read boundary is still output: after a moment when the
    /// program goes quiet, and when the PTY closes.
    #[test]
    fn a_held_query_head_is_shown_when_the_program_goes_quiet_or_ends() {
        let mut command = CommandBuilder::new("/bin/sh");
        command.args(["-c", "printf 'quiet\\033['; sleep 5"]);
        let quiet = LocalSession::spawn(Some(command), 24, 80).expect("spawn quiet program");
        assert!(
            wait_for_bytes(&quiet, b"quiet\x1b["),
            "the last bytes never showed"
        );
        quiet.close();

        let mut command = CommandBuilder::new("/bin/sh");
        command.args(["-c", "printf 'ends\\033[?'"]);
        let ends = LocalSession::spawn(Some(command), 24, 80).expect("spawn ending program");
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline && !ends.eof.load(Ordering::Acquire) {
            thread::sleep(Duration::from_millis(20));
        }
        assert!(ends.eof.load(Ordering::Acquire), "never saw EOF");
        let output = ring_bytes(&ends);
        assert!(
            output.windows(7).any(|w| w == b"ends\x1b[?"),
            "lost at EOF: {:?}",
            String::from_utf8_lossy(&output)
        );
    }

    #[test]
    fn input_reaches_the_program() {
        let mut command = CommandBuilder::new("/bin/sh");
        command.args(["-c", "read line; printf 'got:%s' \"$line\""]);
        let session = LocalSession::spawn(Some(command), 24, 80).expect("spawn reader");
        session.write_input(b"ping\n").expect("write input");
        assert!(
            wait_for_contents(&session, "got:ping"),
            "the program never saw the input"
        );
    }

    #[test]
    fn a_finished_program_reports_its_exit_status() {
        let mut command = CommandBuilder::new("/bin/sh");
        command.args(["-c", "exit 3"]);
        let session = LocalSession::spawn(Some(command), 24, 80).expect("spawn exiting program");
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline && session.exit_status().is_none() {
            thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(session.exit_status(), Some(3));
    }

    /// A program that is not reading stdin fills the PTY's tiny input buffer
    /// after a few KiB. The write used to block in `write_all` on the caller's
    /// thread — the peer worker, holding the bridge and registry locks — so a
    /// large paste stalled SDP, ICE, files and the handover for the whole peer.
    #[test]
    fn writing_to_a_program_that_is_not_reading_never_blocks_the_caller() {
        // Raw mode: in canonical mode the line discipline quietly discards
        // overflow instead of pushing back on the writer.
        let mut command = CommandBuilder::new("/bin/sh");
        command.args(["-c", "stty raw -echo; echo ready; sleep 30"]);
        let session = LocalSession::spawn(Some(command), 24, 80).expect("spawn sleeper");
        assert!(wait_for_contents(&session, "ready"), "stty never ran");

        let (done, finished) = std::sync::mpsc::channel();
        let writer = thread::spawn(move || {
            let chunk = vec![b'x'; 16 * 1024];
            let mut refused = 0;
            for _ in 0..512 {
                if session.write_input(&chunk).is_err() {
                    refused += 1;
                }
            }
            let _ = done.send(refused);
            session.close();
        });
        let refused = finished
            .recv_timeout(Duration::from_secs(5))
            .expect("write_input blocked on a program that is not reading");
        assert!(refused > 0, "8 MiB of input must overflow a bounded queue");
        writer.join().unwrap();
    }

    /// Everything DeskLink itself was started with — TURN credentials, the
    /// DESKLINK_* knobs — must not be readable by a phone-driven shell.
    #[test]
    fn the_child_does_not_inherit_desklink_environment() {
        std::env::set_var("DESKLINK_TURN_SERVERS_TEST_LEAK", "turn:secret@example");
        std::env::set_var("SOME_OTHER_PARENT_SECRET", "hunter2");
        let mut command = CommandBuilder::new("/bin/sh");
        command.args([
            "-c",
            "printf 'leak=[%s][%s] term=[%s] color=[%s] pwd=[%s] home=[%s]' \
             \"${DESKLINK_TURN_SERVERS_TEST_LEAK-unset}\" \"${SOME_OTHER_PARENT_SECRET-unset}\" \
             \"$TERM\" \"$COLORTERM\" \"$(pwd)\" \"$HOME\"; sleep 5",
        ]);
        let session = LocalSession::spawn(Some(command), 24, 200).expect("spawn env probe");
        assert!(wait_for_contents(&session, "home=["), "no output");
        let screen = session.output.lock().unwrap().parser.screen().contents();
        assert!(screen.contains("leak=[unset][unset]"), "leaked: {screen}");
        assert!(screen.contains("term=[xterm-256color]"), "{screen}");
        assert!(screen.contains("color=[truecolor]"), "{screen}");
        let home = std::env::var("HOME").unwrap();
        assert!(screen.contains(&format!("pwd=[{home}]")), "{screen}");
        session.close();
    }

    #[test]
    fn a_session_always_gets_a_utf8_locale() {
        let some = |v: &str| Some(v.to_string());
        // Nothing set (D-Bus or systemd activation): fix it.
        assert_eq!(utf8_fix(None, None, None), Some(("LANG", "C.UTF-8")));
        assert_eq!(utf8_fix(None, None, some("")), Some(("LANG", "C.UTF-8")));
        assert_eq!(utf8_fix(None, None, some("C")), Some(("LANG", "C.UTF-8")));
        assert_eq!(
            utf8_fix(None, None, some("POSIX")),
            Some(("LANG", "C.UTF-8"))
        );
        // musl reports UTF-8 for every locale name (its only charset), so only glibc can tell
        // an ISO-8859-1 locale apart.
        #[cfg(target_env = "gnu")]
        assert_eq!(
            utf8_fix(None, None, some("en_GB.ISO-8859-1")),
            Some(("LANG", "C.UTF-8"))
        );
        // Already UTF-8: leave the person's locale alone.
        assert_eq!(utf8_fix(None, None, some("en_GB.UTF-8")), None);
        assert_eq!(utf8_fix(None, None, some("de_DE.utf8")), None);
        assert_eq!(utf8_fix(None, some("en_US.UTF-8"), some("C")), None);
        // LC_ALL beats everything, so that is what must be replaced.
        assert_eq!(
            utf8_fix(some("C"), None, some("en_GB.UTF-8")),
            Some(("LC_ALL", "C.UTF-8"))
        );
        assert_eq!(utf8_fix(some("en_GB.UTF-8"), some("C"), some("C")), None);
        assert_eq!(
            utf8_fix(None, some("C"), some("en_GB.UTF-8")),
            Some(("LC_CTYPE", "C.UTF-8"))
        );
    }

    #[test]
    fn the_shell_environment_is_utf8_even_when_the_parent_is_not() {
        // The probe asks `locale charmap`; musl systems (Alpine) ship no `locale` program.
        let has_locale = std::process::Command::new("/bin/sh")
            .args(["-c", "command -v locale"])
            .output()
            .is_ok_and(|out| out.status.success());
        if !has_locale {
            return;
        }
        let mut command = CommandBuilder::new("/bin/sh");
        command.args(["-c", "printf 'cs=[%s]' \"$(locale charmap)\"; sleep 5"]);
        std::env::set_var("LC_ALL", "C");
        let session = LocalSession::spawn(Some(command), 24, 80).expect("spawn locale probe");
        std::env::remove_var("LC_ALL");
        assert!(wait_for_contents(&session, "cs=["), "no output");
        let screen = session.output.lock().unwrap().parser.screen().contents();
        assert!(screen.contains("cs=[UTF-8]"), "{screen}");
        session.close();
    }

    /// The redraw nudge must not change the size: a program that drew one
    /// column too wide for the phone's screen wrapped every line of the frame.
    #[test]
    fn nudging_a_redraw_keeps_the_size_and_wakes_the_program() {
        let mut command = CommandBuilder::new("/bin/sh");
        command.args([
            "-c",
            "trap 'echo winch=$(stty size)' WINCH; echo ready; while :; do sleep 0.1; done",
        ]);
        let session = LocalSession::spawn(Some(command), 24, 80).expect("spawn winch probe");
        assert!(wait_for_contents(&session, "ready"), "shell never started");
        session.nudge_redraw();
        assert!(wait_for_contents(&session, "winch=24 80"), "no SIGWINCH");
        assert_eq!(session.size(), (24, 80));
        session.close();
    }

    #[test]
    fn only_allow_listed_variables_survive() {
        let vars = [
            ("HOME", "/home/u"),
            ("PATH", "/usr/bin"),
            ("LANG", "en_GB.UTF-8"),
            ("LC_ALL", "C"),
            ("WAYLAND_DISPLAY", "wayland-0"),
            ("XDG_CURRENT_DESKTOP", "GNOME"),
            ("SSH_AUTH_SOCK", "/run/agent"),
            ("DESKLINK_STUN_SERVERS", "stun:x"),
            ("DESKLINK_TURN_SERVERS", "turn:x"),
            ("AWS_SECRET_ACCESS_KEY", "s"),
        ]
        .map(|(k, v)| (std::ffi::OsString::from(k), std::ffi::OsString::from(v)));
        let kept: Vec<String> = allowed_environment(vars)
            .into_iter()
            .map(|(k, _)| k.to_string_lossy().into_owned())
            .collect();
        // TERMINALS-5: the XDG variables always, the ssh agent only behind a
        // session password.
        assert_eq!(
            kept,
            [
                "HOME",
                "PATH",
                "LANG",
                "LC_ALL",
                "WAYLAND_DISPLAY",
                "XDG_CURRENT_DESKTOP"
            ]
        );
        let with_agent: Vec<String> = with_agent(true, || {
            allowed_environment(
                [("SSH_AUTH_SOCK", "/run/agent")].map(|(k, v)| (k.into(), v.into())),
            )
        })
        .into_iter()
        .map(|(k, _)| k.to_string_lossy().into_owned())
        .collect();
        assert_eq!(with_agent, ["SSH_AUTH_SOCK"]);
    }

    /// `close` used to kill only the direct child. A background job in its own
    /// process group — what an interactive shell makes of `cmd &` — survived
    /// the session that started it.
    #[test]
    fn closing_a_session_kills_its_background_jobs() {
        let mut command = CommandBuilder::new("/bin/sh");
        command.args(["-c", "set -m; sleep 300 & echo job=$! end; wait"]);
        let session = LocalSession::spawn(Some(command), 24, 80).expect("spawn job runner");
        assert!(wait_for_contents(&session, " end"), "job never started");
        let screen = session.output.lock().unwrap().parser.screen().contents();
        let pid: i32 = screen
            .split("job=")
            .nth(1)
            .and_then(|rest| rest.split_whitespace().next())
            .and_then(|pid| pid.parse().ok())
            .expect("job pid");
        // Waited for " end": the reader hands over output in chunks, and "job=12"
        // of "job=12345" was read as a pid that was some other running process.
        assert!(process_alive(pid), "the job should be running");

        session.close();

        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline && process_alive(pid) {
            thread::sleep(Duration::from_millis(20));
        }
        assert!(!process_alive(pid), "background job outlived its session");
    }

    /// A program that ignores `SIGHUP` must still die: the hang-up is a courtesy,
    /// the kill after it is the guarantee.
    #[test]
    fn a_program_that_ignores_hangup_is_killed_anyway() {
        let mut command = CommandBuilder::new("/bin/sh");
        command.args([
            "-c",
            "trap '' HUP; set -m; sleep 300 & echo job=$! end; while :; do sleep 1; done",
        ]);
        let session = LocalSession::spawn(Some(command), 24, 80).expect("spawn stubborn shell");
        assert!(wait_for_contents(&session, " end"), "job never started");
        let screen = session.output.lock().unwrap().parser.screen().contents();
        let pid: i32 = screen
            .split("job=")
            .nth(1)
            .and_then(|rest| rest.split_whitespace().next())
            .and_then(|pid| pid.parse().ok())
            .expect("job pid");
        // Waited for " end": the reader hands over output in chunks, and "job=12"
        // of "job=12345" was read as a pid that was some other running process.

        session.close();

        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline && (process_alive(pid) || session.exit_status().is_none()) {
            thread::sleep(Duration::from_millis(20));
        }
        assert!(!process_alive(pid), "the job survived SIGKILL escalation");
        assert!(session.exit_status().is_some(), "the shell survived");
    }

    #[test]
    fn stat_lines_are_parsed_from_the_last_parenthesis() {
        assert_eq!(parse_stat("42 (bash) S 1 42 42 34816 42"), Some(('S', 42)));
        assert_eq!(parse_stat("7 (a) b (c)) Z 1 9 8 0 0"), Some(('Z', 8)));
        assert_eq!(parse_stat("garbage"), None);
    }

    fn process_alive(pid: i32) -> bool {
        // A killed-but-unreaped process is a zombie: gone as far as we care.
        std::fs::read_to_string(format!("/proc/{pid}/stat"))
            .map(|stat| !stat.contains(") Z "))
            .unwrap_or(false)
    }

    #[test]
    fn a_session_titles_are_bounded() {
        let long = "x".repeat(4000);
        assert!(describe(&CommandBuilder::new(long)).chars().count() <= MAX_TITLE_CHARS);
    }

    #[test]
    fn the_default_session_is_labelled_as_a_shell() {
        assert_eq!(describe(&CommandBuilder::new_default_prog()), "Shell");
        assert_eq!(describe(&CommandBuilder::new("tmux")), "tmux");
    }
}
