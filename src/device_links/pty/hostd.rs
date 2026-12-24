//! The terminal host: a small detached process (`desklink --terminal-host`)
//! that owns the PTYs, the session registry and every session's output ring,
//! so terminals keep running when DeskLink quits, updates or crashes.
//!
//! It serves the private socket `$XDG_RUNTIME_DIR/desklink/terminal.sock`
//! (0600 in a 0700 folder; every peer's uid is checked): desk terminal windows
//! attach with `ATTACH` as before, the app talks to it as a [`super::remote`]
//! client (`CONTROL`, `NOTIFY`). It is started on demand by the app or by a
//! desk window that finds none, is its own session (`setsid`, no controlling
//! terminal, not the app's child), and is single: a lock file next to the
//! socket admits one host.
//!
//! It ends only when: the person ends every terminal (`EndAll`); nothing has
//! been running in it for [`IDLE_EXIT`]; the user session ends (its runtime
//! folder is gone, or SIGTERM/SIGHUP/SIGINT); or it is killed. A logout ends
//! it: terminals last while the person is logged in, not past it.
//!
//! Security: the host never listens on TCP, refuses another uid, and has no
//! phone logic: Terminal Access and the session password are enforced in the
//! app before a phone's request becomes a [`Req`] here.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use portable_pty::CommandBuilder;

use super::registry::{registry, SessionInfo, TerminalRegistry};
use super::remote::{b64, unb64, Req, Resp, WireInfo, WireState, MAX_LINE, MIN_CLIENT, PROTOCOL};
use super::session::{change_generation, wait_for_change, PtySession, Resync};

/// The host leaves this long after its last running session ended.
pub(crate) const IDLE_EXIT: Duration = Duration::from_secs(60);

/// A session that ended stays listed this long, so a client can say why.
const FINISHED_KEEP: Duration = Duration::from_secs(60);

/// What a host owns and answers for. The process's own is [`process_host`];
/// tests make their own.
pub(crate) struct Host {
    pub(crate) registry: &'static Mutex<TerminalRegistry>,
    /// "End all terminals" was asked.
    end: AtomicBool,
}

impl Host {
    pub(crate) fn new(registry: &'static Mutex<TerminalRegistry>) -> Self {
        Self {
            registry,
            end: AtomicBool::new(false),
        }
    }
}

pub(crate) fn process_host() -> &'static Host {
    static HOST: OnceLock<Host> = OnceLock::new();
    HOST.get_or_init(|| Host::new(registry()))
}

/// Where the sessions are served: under the user's runtime directory, else the
/// user's own cache directory. Never a shared place such as `/tmp`, where
/// another user could have made the directory first.
pub(crate) fn socket_path() -> Option<PathBuf> {
    let base = super::host::runtime_dir().or_else(dirs::cache_dir)?;
    Some(base.join("desklink").join("terminal.sock"))
}

fn lock_path() -> Option<PathBuf> {
    Some(socket_path()?.with_file_name("terminal.lock"))
}

fn log_path() -> Option<PathBuf> {
    Some(
        dirs::state_dir()
            .or_else(dirs::cache_dir)?
            .join("desklink")
            .join("terminal-host.log"),
    )
}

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

/// The private folder for the socket and lock, created 0700 and ours.
fn private_dir() -> Option<PathBuf> {
    let dir = socket_path()?.parent()?.to_path_buf();
    (std::fs::create_dir_all(&dir).is_ok()
        && owned_by_us(&dir)
        && std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).is_ok())
    .then_some(dir)
}

/// Binds the socket at `path` (0600). A socket nobody answers on is left over
/// from a crash and replaced; one somebody answers on belongs to a host.
fn bind(path: &std::path::Path) -> Result<UnixListener, String> {
    if UnixStream::connect(path).is_ok() {
        return Err("another terminal host answers there".into());
    }
    let _ = std::fs::remove_file(path);
    let listener = UnixListener::bind(path).map_err(|e| e.to_string())?;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    Ok(listener)
}

/// Accepts clients of `host` on `listener`, one thread each.
pub(crate) fn accept_loop(host: &'static Host, listener: UnixListener) {
    let _ = std::thread::Builder::new()
        .name("desklink-terminal-accept".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                if !same_user(&stream) {
                    continue;
                }
                let Some(slot) = super::desk::ClientSlot::claim() else {
                    continue; // dropped: closes the connection
                };
                let _ = std::thread::Builder::new()
                    .name("desklink-terminal-client".into())
                    .spawn(move || {
                        let _slot = slot;
                        if let Err(error) = super::desk::serve(stream, host) {
                            eprintln!("[DeskLink] Terminal client ended: {error}");
                        }
                    });
            }
        });
}

// ---- starting --------------------------------------------------------------

/// Starts a host that outlives this process (`desklink --terminal-host`: it
/// forks away and is its own session). Returns once the starter has exited.
pub(crate) fn spawn_detached() -> Result<(), String> {
    if cfg!(test) {
        return Err("no terminal host is started from tests".into());
    }
    let exe = super::host::own_executable(false);
    let mut command = std::process::Command::new(exe);
    if let Some(path) = super::launchers::probed_login_path() {
        let path = path.cloned().unwrap_or_default();
        command.env(super::launchers::LOGIN_PATH_VARIABLE, path);
    }
    let mut child = command
        .arg("--terminal-host")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("Could not start the terminal host: {e}"))?;
    // The starter forks the real host and exits at once: reaped here, so no
    // zombie, and the host is nobody's child.
    let _ = child.wait();
    Ok(())
}

/// Forks into the background: the parent is `None` (and should exit), the
/// child becomes its own session with stdio on the log.
fn daemonize() -> bool {
    // SAFETY: called from `main` before any thread exists.
    match unsafe { libc::fork() } {
        -1 => true, // could not fork: serve from here
        0 => {
            unsafe { libc::setsid() };
            if let Some(log) = log_path() {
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

/// `desklink --terminal-host [--foreground]`: runs the host until it ends.
pub(crate) fn run(foreground: bool) -> i32 {
    if !foreground && !daemonize() {
        return 0;
    }
    let Some(dir) = private_dir() else {
        eprintln!("[DeskLink] Terminal host: no private runtime directory");
        return 1;
    };
    // One host: the lock is held for as long as this process lives.
    let lock = lock_path().and_then(|path| {
        std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path)
            .ok()
    });
    let Some(lock) = lock else {
        return 1;
    };
    {
        use std::os::fd::AsRawFd;
        if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            return 0; // another host runs
        }
    }
    let path = dir.join("terminal.sock");
    let listener = match bind(&path) {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("[DeskLink] Terminal host could not listen: {error}");
            return 1;
        }
    };
    for signal in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
        unsafe { libc::signal(signal, on_stop as *const () as usize) };
    }
    eprintln!("[DeskLink] Terminal host {} started", std::process::id());
    let host = process_host();
    // The login-shell probe can take a moment; pay it now, not in the first
    // session a phone asks for.
    let _ = std::thread::Builder::new()
        .name("desklink-login-path".into())
        .spawn(|| {
            super::launchers::login_path();
        });
    accept_loop(host, listener);

    let mut watch = Watch::default();
    let status = loop {
        std::thread::sleep(Duration::from_millis(250));
        if STOP.load(Ordering::SeqCst) || host.end.load(Ordering::SeqCst) {
            break 0;
        }
        match watch.sweep(host, Instant::now(), &path, super::registry::idle_timeout()) {
            Sweep::Continue => {}
            Sweep::Rebind => {
                if let Ok(listener) = bind(&path) {
                    accept_loop(host, listener);
                }
            }
            Sweep::Exit(why) => {
                eprintln!("[DeskLink] Terminal host ends: {why}");
                break 0;
            }
        }
    };
    end_everything(host);
    let _ = std::fs::remove_file(&path);
    status
}

/// Hangs up every session and gives the escalation time to finish.
fn end_everything(host: &Host) {
    if let Ok(mut registry) = host.registry.lock() {
        let ids: Vec<String> = registry.list().into_iter().map(|info| info.id).collect();
        for id in ids {
            registry.close(&id);
        }
    }
    std::thread::sleep(Duration::from_millis(500));
}

// ---- the rules for staying and leaving ------------------------------------------

/// The idle rule: no running session for `linger`.
pub(crate) fn idle_exit(running: usize, empty_since: Option<Instant>, now: Instant) -> bool {
    running == 0 && empty_since.is_some_and(|since| now.duration_since(since) >= IDLE_EXIT)
}

pub(crate) enum Sweep {
    Continue,
    /// The socket file is gone but the user's folder is not: listen again.
    Rebind,
    Exit(&'static str),
}

#[derive(Default)]
pub(crate) struct Watch {
    empty_since: Option<Instant>,
    finished_at: HashMap<String, Instant>,
    last: Option<Instant>,
}

impl Watch {
    /// One look, about every second: forgets long-finished sessions, closes
    /// ones nobody has touched for a day, and says whether the host stays.
    pub(crate) fn sweep(
        &mut self,
        host: &Host,
        now: Instant,
        socket: &std::path::Path,
        idle: Duration,
    ) -> Sweep {
        if self
            .last
            .is_some_and(|last| now.duration_since(last) < Duration::from_secs(1))
        {
            return Sweep::Continue;
        }
        self.last = Some(now);
        // The user's session ended: its runtime folder went with it.
        let dir_gone = socket.parent().is_none_or(|dir| !dir.exists());
        if dir_gone {
            return Sweep::Exit("the user's session ended");
        }
        let mut running = 0;
        if let Ok(mut registry) = host.registry.lock() {
            // Unattended and untouched for a day (the app is not here to be
            // attached, and no desk window is open on these).
            registry.reap_idle(&Default::default(), idle);
            let listed = registry.list();
            let live: std::collections::HashSet<&str> =
                listed.iter().map(|info| info.id.as_str()).collect();
            self.finished_at.retain(|id, _| live.contains(id.as_str()));
            for info in &listed {
                if info.exit_status.is_none() {
                    running += 1;
                    continue;
                }
                let since = *self.finished_at.entry(info.id.clone()).or_insert(now);
                if now.duration_since(since) >= FINISHED_KEEP {
                    registry.close(&info.id);
                }
            }
        }
        if running > 0 {
            self.empty_since = None;
        } else if self.empty_since.is_none() {
            self.empty_since = Some(now);
        }
        if idle_exit(running, self.empty_since, now) {
            return Sweep::Exit("no terminal has been running for a minute");
        }
        if !socket.exists() {
            return Sweep::Rebind;
        }
        Sweep::Continue
    }
}

// ---- serving the app ------------------------------------------------------------

/// `NOTIFY`: a byte whenever something changed, until the client leaves.
pub(crate) fn notify(mut stream: UnixStream) -> Result<(), String> {
    loop {
        let seen = change_generation();
        wait_for_change(seen, Duration::from_millis(500));
        if change_generation() != seen && stream.write_all(&[1]).is_err() {
            return Ok(());
        }
        // A keep-alive write notices a client that left while all was quiet.
        if stream.write_all(&[0]).is_err() {
            return Ok(());
        }
    }
}

fn info_of(registry: &TerminalRegistry, info: &SessionInfo) -> WireInfo {
    WireInfo {
        id: info.id.clone(),
        title: info.title.clone(),
        owner: registry.owner_of(&info.id).unwrap_or_default().to_string(),
        started_at: info.started_at,
        shell_pid: registry
            .get(&info.id)
            .and_then(|session| session.shell_pid()),
        rows: info.rows,
        cols: info.cols,
    }
}

fn state_of(session: &PtySession) -> WireState {
    // The exit, then the head: what the program wrote is in the ring by then.
    let finished = session.finished();
    let (rows, cols) = session.size();
    WireState {
        rows,
        cols,
        exit_status: session.exit_status(),
        finished,
        desk_window: session.has_desk_window(),
        claim: session.claim_holder(),
        cwd: session.cwd().map(|cwd| cwd.display().to_string()),
        shell: session.shell_name(),
        fg_pgrp: session.foreground_pgrp(),
        head: session.head(),
        idle_ms: session.idle_for().as_millis().min(u128::from(u64::MAX)) as u64,
    }
}

/// Runs one request against `host`.
pub(crate) fn execute(host: &Host, request: Req) -> Resp {
    let err = |message: String| Resp::Err { message };
    let session_of = |id: &str| host.registry.lock().ok().and_then(|r| r.get(id));
    macro_rules! session {
        ($id:expr) => {
            match session_of(&$id) {
                Some(session) => session,
                None => return Resp::Gone,
            }
        };
    }
    match request {
        Req::Create {
            rows,
            cols,
            owner,
            cwd,
            title,
            argv,
            agent,
        } => {
            let command = argv
                .filter(|argv| !argv.is_empty())
                .map(|argv| CommandBuilder::from_argv(argv.into_iter().map(Into::into).collect()));
            let cwd = cwd.map(PathBuf::from).filter(|cwd| cwd.is_dir());
            let owner: String = owner.chars().take(128).collect();
            // Waited for here, not under the registry's lock: the other sessions go
            // on. The login shell itself needs no PATH from us.
            if command.is_some() {
                super::launchers::login_path();
            }
            let Ok(mut registry) = host.registry.lock() else {
                return err("terminal registry lock poisoned".into());
            };
            match super::session::with_agent(agent, || {
                registry.create_in(
                    command,
                    rows,
                    cols,
                    &owner,
                    cwd.as_deref(),
                    title.as_deref(),
                )
            }) {
                Ok(info) => Resp::Created {
                    info: info_of(&registry, &info),
                },
                Err(message) => err(message),
            }
        }
        Req::List => {
            let Ok(registry) = host.registry.lock() else {
                return err("terminal registry lock poisoned".into());
            };
            Resp::Sessions {
                list: registry
                    .list()
                    .iter()
                    .map(|info| info_of(&registry, info))
                    .collect(),
            }
        }
        Req::State { id } => Resp::State {
            state: state_of(&*session!(id)),
        },
        Req::Input { id, data } => {
            let bytes = unb64(&data);
            match session!(id).write_input(&bytes) {
                Ok(()) => Resp::Ok,
                Err(message) => err(message),
            }
        }
        Req::Resize { id, rows, cols } => match session!(id).resize(rows, cols) {
            Ok(()) => Resp::Ok,
            Err(message) => err(message),
        },
        Req::Claim {
            id,
            device,
            rows,
            cols,
        } => match session!(id).claim_for_phone(&device, rows, cols) {
            Ok(()) => Resp::Ok,
            Err(message) => err(message),
        },
        Req::ResizeUnlessHeld {
            id,
            device,
            rows,
            cols,
            only_if_changed,
        } => match session!(id).resize_unless_held(&device, rows, cols, only_if_changed) {
            Ok(value) => Resp::Flag { value },
            Err(message) => err(message),
        },
        Req::Release { id, device } => {
            session!(id).release_phone_claim(&device);
            Resp::Ok
        }
        Req::DeskSize {
            id,
            rows,
            cols,
            acted,
        } => {
            session!(id).desk_window_size(rows, cols, acted);
            Resp::Ok
        }
        Req::Touch { id } => {
            session!(id).touch();
            Resp::Ok
        }
        Req::Nudge { id } => {
            session!(id).nudge_redraw();
            Resp::Ok
        }
        Req::Resync { id, offset, limit } => {
            match session!(id).resync(offset, usize::try_from(limit).unwrap_or(usize::MAX)) {
                Ok(Resync::Snapshot { at, data }) => Resp::Bytes {
                    snapshot: true,
                    at,
                    data: b64(&data),
                },
                Ok(Resync::Bytes { from, data }) => Resp::Bytes {
                    snapshot: false,
                    at: from,
                    data: b64(&data),
                },
                Err(message) => err(message),
            }
        }
        Req::Close { id } => {
            if let Ok(mut registry) = host.registry.lock() {
                registry.close(&id);
            }
            Resp::Ok
        }
        Req::EndAll => {
            if let Ok(mut registry) = host.registry.lock() {
                let ids: Vec<String> = registry.list().into_iter().map(|info| info.id).collect();
                for id in ids {
                    registry.close(&id);
                }
            }
            host.end.store(true, Ordering::SeqCst);
            Resp::Ok
        }
    }
}

/// `CONTROL <proto>`: the handshake, then one reply per request line.
pub(crate) fn control(
    host: &'static Host,
    mut stream: UnixStream,
    mut reader: BufReader<UnixStream>,
) -> Result<(), String> {
    let sessions = host
        .registry
        .lock()
        .map_or(0, |registry| registry.list().len());
    stream
        .write_all(
            format!(
                "READY {PROTOCOL} {MIN_CLIENT} {} {sessions}\n",
                std::process::id()
            )
            .as_bytes(),
        )
        .map_err(|e| e.to_string())?;
    loop {
        let mut line = String::new();
        let n = Read::by_ref(&mut reader)
            .take(MAX_LINE)
            .read_line(&mut line)
            .map_err(|e| e.to_string())?;
        if n == 0 {
            return Ok(());
        }
        let resp = match serde_json::from_str::<Req>(&line) {
            Ok(request) => execute(host, request),
            Err(error) => Resp::Err {
                message: format!("unknown terminal request: {error}"),
            },
        };
        let mut out = serde_json::to_string(&resp).map_err(|e| e.to_string())?;
        out.push('\n');
        stream
            .write_all(out.as_bytes())
            .map_err(|e| e.to_string())?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufRead;

    #[test]
    fn the_host_leaves_a_minute_after_its_last_running_terminal() {
        let t0 = Instant::now();
        let minute = IDLE_EXIT;
        assert!(!idle_exit(0, None, t0), "nothing seen empty yet");
        assert!(!idle_exit(
            0,
            Some(t0),
            t0 + minute - Duration::from_secs(1)
        ));
        assert!(idle_exit(0, Some(t0), t0 + minute));
        assert!(
            !idle_exit(1, Some(t0), t0 + minute * 10),
            "a running terminal keeps it"
        );
    }

    // ---- the host, in this process, on a temp socket ---------------------------

    use super::super::remote::{compat, Compat, ConnectError, HostClient};

    fn socket_dir(name: &str) -> PathBuf {
        PathBuf::from(format!(
            "/tmp/dlh-{name}-{}",
            &uuid::Uuid::new_v4().simple().to_string()[..8]
        ))
    }

    fn test_host(name: &str) -> (&'static Host, PathBuf) {
        // Short: a socket path is limited to about 100 bytes, and the tests'
        // own temp folder is long.
        let dir = socket_dir(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        let path = dir.join("terminal.sock");
        let registry: &'static Mutex<TerminalRegistry> =
            Box::leak(Box::new(Mutex::new(TerminalRegistry::new())));
        let host: &'static Host = Box::leak(Box::new(Host::new(registry)));
        accept_loop(host, bind(&path).expect("bind"));
        (host, path)
    }

    fn sh(script: &str) -> Req {
        Req::Create {
            rows: 24,
            cols: 80,
            owner: "phone-1".into(),
            cwd: None,
            title: None,
            argv: Some(vec!["/bin/sh".into(), "-c".into(), script.into()]),
            agent: false,
        }
    }

    fn eventually(done: impl Fn() -> bool) -> bool {
        let until = Instant::now() + Duration::from_secs(5);
        while !done() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        done()
    }

    fn alive(pid: i32) -> bool {
        unsafe { libc::kill(pid, 0) == 0 }
    }

    /// The point of the host: the app goes away (its connection drops), a new
    /// app connects, and the session is there with its output, its size, its
    /// owner and its process.
    #[test]
    fn a_session_outlives_the_app_that_made_it() {
        let (_host, path) = test_host("survive");
        let first = HostClient::connect(&path).ok().expect("connect");
        let session = first
            .create(sh("echo kept-output; sleep 30"))
            .expect("create");
        let id = session.id().to_string();
        let pid = session.shell_pid().expect("pid");
        session.claim_for_phone("phone-1", 30, 50).unwrap();
        assert!(eventually(|| {
            matches!(session.resync(None, 0), Ok(Resync::Snapshot { data, .. })
                if String::from_utf8_lossy(&data).contains("kept-output"))
        }));
        // The app quits: every handle and its connection are gone.
        drop(session);
        drop(first);

        let second = HostClient::connect(&path).ok().expect("reconnect");
        let list = second.list().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, id);
        assert_eq!(list[0].owner, "phone-1");
        let again = second.session(&list[0]);
        assert_eq!(again.size(), (30, 50), "the size the device claimed");
        assert_eq!(again.claim_holder().as_deref(), Some("phone-1"));
        match again.resync(Some(0), 1 << 20).unwrap() {
            Resync::Bytes { data, .. } | Resync::Snapshot { data, .. } => {
                assert!(String::from_utf8_lossy(&data).contains("kept-output"));
            }
        }
        assert!(alive(pid), "the shell kept running");
        assert_eq!(again.exit_status(), None);
        // Typing still reaches it, and the output waiters are woken by the host.
        again.write_input(b"\x03").unwrap();
        again.close();
        assert!(eventually(|| second.list().unwrap().is_empty()));
        assert!(eventually(|| !alive(pid)), "closing ended the program");
    }

    #[test]
    fn end_all_ends_every_session_and_asks_the_host_to_leave() {
        let (host, path) = test_host("endall");
        let client = HostClient::connect(&path).ok().expect("connect");
        let a = client.create(sh("sleep 30")).unwrap();
        let b = client.create(sh("sleep 30")).unwrap();
        let (pa, pb) = (a.shell_pid().unwrap(), b.shell_pid().unwrap());
        assert!(!host.end.load(Ordering::SeqCst));
        assert!(matches!(execute(host, Req::EndAll), Resp::Ok));
        assert!(host.end.load(Ordering::SeqCst));
        assert!(client.list().unwrap().is_empty());
        assert!(eventually(|| !alive(pa) && !alive(pb)));
    }

    #[test]
    fn a_host_of_another_version_is_refused_not_used() {
        for (reply, expected) in [
            ("READY 9 9 1 0\n", Compat::HostTooNew),
            ("READY 0 0 1 0\n", Compat::HostTooOld),
        ] {
            let dir = socket_dir("ver");
            std::fs::create_dir_all(&dir).unwrap();
            let path = dir.join("terminal.sock");
            let listener = UnixListener::bind(&path).unwrap();
            let reply = reply.to_string();
            std::thread::spawn(move || {
                if let Ok((mut stream, _)) = listener.accept() {
                    let mut line = String::new();
                    let _ = BufReader::new(stream.try_clone().unwrap()).read_line(&mut line);
                    let _ = stream.write_all(reply.as_bytes());
                    std::thread::sleep(Duration::from_millis(300));
                }
            });
            match HostClient::connect(&path) {
                Err(ConnectError::Incompatible(why)) => assert_eq!(why, expected),
                _ => panic!("must be refused as {expected:?}"),
            }
        }
        assert_eq!(compat(1, 1), Compat::Use);
    }

    #[test]
    fn only_this_users_peers_are_served() {
        let (a, _b) = UnixStream::pair().unwrap();
        assert!(same_user(&a), "our own uid passes the kernel's check");
        // The check is the kernel's SO_PEERCRED uid against ours, applied
        // before any byte is read from a client.
        let source = include_str!("hostd.rs");
        let accept = source.split("pub(crate) fn accept_loop").nth(1).unwrap();
        assert!(accept
            .split("pub(crate) fn spawn_detached")
            .next()
            .unwrap()
            .contains("!same_user(&stream)"));
    }

    /// The sweeper: a day-old unattended session goes (an hour-old one stays),
    /// the host stays while one runs, leaves a minute after the last one, and
    /// leaves when the user's folder is gone.
    #[test]
    fn the_sweeper_reaps_idle_sessions_and_ends_an_idle_host() {
        let (host, path) = test_host("sweep");
        let client = HostClient::connect(&path).ok().expect("connect");
        let session = client.create(sh("sleep 30")).unwrap();
        let id = session.id().to_string();
        let mut watch = Watch::default();
        let t0 = Instant::now();
        let day = Duration::from_secs(24 * 3600);
        assert!(matches!(watch.sweep(host, t0, &path, day), Sweep::Continue));
        assert_eq!(host.registry.lock().unwrap().list().len(), 1, "fresh: kept");
        // Quiet for a day (the clock is the session's own: idle limit zero).
        assert!(matches!(
            watch.sweep(host, t0 + Duration::from_secs(2), &path, Duration::ZERO),
            Sweep::Continue
        ));
        assert!(host.registry.lock().unwrap().get(&id).is_none(), "reaped");
        // Nothing runs now: gone a minute later, not before.
        assert!(matches!(
            watch.sweep(host, t0 + Duration::from_secs(4), &path, day),
            Sweep::Continue
        ));
        assert!(matches!(
            watch.sweep(host, t0 + Duration::from_secs(4) + IDLE_EXIT, &path, day),
            Sweep::Exit(_)
        ));
        // The user's session ended: the folder is gone.
        let gone = std::env::temp_dir().join("desklink-no-such-dir/terminal.sock");
        let mut fresh = Watch::default();
        assert!(matches!(
            fresh.sweep(host, t0, &gone, day),
            Sweep::Exit("the user's session ended")
        ));
    }

    /// TERMINALS-1: a host that idle-exited cannot have run a create, so the
    /// client marks itself lost (the registry then starts a fresh host)
    /// instead of failing every later create the same way.
    #[test]
    fn a_create_after_the_host_left_marks_the_client_lost() {
        use std::io::Write;
        let dir = socket_dir("gone");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("terminal.sock");
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let hello = format!(
            "READY {} {} 1 0\n",
            super::super::remote::PROTOCOL,
            super::super::remote::PROTOCOL
        );
        let (connected, wait) = std::sync::mpsc::channel::<()>();
        let talker = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream.write_all(hello.as_bytes()).unwrap();
            // Hold the stream until the client has its hello (closing at once
            // raced the handshake); then listener and stream drop: host gone.
            let _ = wait.recv();
        });
        let client = HostClient::connect(&path).ok().expect("connect");
        connected.send(()).unwrap();
        talker.join().unwrap();
        std::fs::remove_file(&path).unwrap();
        assert!(client.create(sh("true")).is_err());
        assert!(client.is_lost());
    }
}
