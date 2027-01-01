//! The app's side of the terminal host.
//!
//! Terminal sessions are owned by a small detached process, the terminal host
//! (`desklink --terminal-host`, [`super::hostd`]), so they survive DeskLink
//! quitting, updating or crashing. The app is a client of it: a
//! [`RemoteSession`] stands in for a session, speaking to the host over the
//! private socket one JSON line per request. State that is read often (size,
//! exit, output head...) is fetched in one request and cached until the host
//! says something changed or a second passes.
//!
//! Wire: the first line of a control connection is `CONTROL <proto>\n`; the
//! host answers `READY <proto> <min-client> <pid> <sessions>\n`. After that,
//! one [`Req`] line gets one [`Resp`] line. A second connection that starts
//! `NOTIFY\n` receives a byte whenever something in the host changed, which
//! wakes the same waiters an in-process change would.
//!
//! Trust: the socket is 0600 in a 0700 directory and the host refuses any peer
//! of another uid; a same-uid client is the user. What a *phone* may ask is
//! decided in the app (Terminal Access, the session password) before any
//! request reaches here; the host runs only what an authenticated local
//! client asks.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use base64::Engine;
use serde::{Deserialize, Serialize};

use super::session::{change_generation, changed, Resync};
use super::system::UnixStream;

/// What this build speaks, and the oldest host and client it will still talk to.
pub(crate) const PROTOCOL: u32 = 1;
pub(crate) const MIN_HOST: u32 = 1;
pub(crate) const MIN_CLIENT: u32 = 1;

/// A reply (a whole ring as base64) is one line this long at most.
pub(crate) const MAX_LINE: u64 = 2 * 1024 * 1024;

/// How long the host may take to answer before it counts as gone.
const CALL_TIMEOUT: Duration = Duration::from_secs(3);

/// ...and to start a program: it first asks the login shell for its PATH, which
/// a slow profile holds up (`launchers::PROBE_TIMEOUT`, 5 s).
const CREATE_TIMEOUT: Duration = Duration::from_secs(10);

/// Typing whose reply never came: it may have been typed. Sent again it could
/// run a command twice, so the person is told instead.
pub(crate) const INPUT_UNSURE: &str =
    "The terminal did not answer in time. Check what it shows before you type that again";

/// A session whose host stopped reads as ended with this status.
pub(crate) const HOST_GONE_STATUS: u32 = 255;

/// The cached state of a session is used for at most this long.
const STATE_FRESH: Duration = Duration::from_secs(1);

pub(crate) fn b64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

pub(crate) fn unb64(text: &str) -> Vec<u8> {
    base64::engine::general_purpose::STANDARD
        .decode(text)
        .unwrap_or_default()
}

// ---- the wire --------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct WireInfo {
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) owner: String,
    pub(crate) started_at: u64,
    pub(crate) shell_pid: Option<i32>,
    pub(crate) rows: u16,
    pub(crate) cols: u16,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct WireState {
    pub(crate) rows: u16,
    pub(crate) cols: u16,
    pub(crate) exit_status: Option<u32>,
    pub(crate) finished: Option<u32>,
    pub(crate) desk_window: bool,
    pub(crate) claim: Option<String>,
    pub(crate) cwd: Option<String>,
    pub(crate) shell: Option<String>,
    pub(crate) fg_pgrp: Option<i32>,
    pub(crate) head: u64,
    pub(crate) idle_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub(crate) enum Req {
    Create {
        rows: u16,
        cols: u16,
        owner: String,
        cwd: Option<String>,
        title: Option<String>,
        argv: Option<Vec<String>>,
        /// Pass the ssh agent to the shell (a session password is set).
        #[serde(default)]
        agent: bool,
    },
    List,
    State {
        id: String,
    },
    Input {
        id: String,
        data: String,
    },
    Resize {
        id: String,
        rows: u16,
        cols: u16,
    },
    Claim {
        id: String,
        device: String,
        rows: u16,
        cols: u16,
    },
    ResizeUnlessHeld {
        id: String,
        device: String,
        rows: u16,
        cols: u16,
        only_if_changed: bool,
    },
    Release {
        id: String,
        device: String,
    },
    DeskSize {
        id: String,
        rows: u16,
        cols: u16,
        acted: bool,
    },
    Touch {
        id: String,
    },
    Nudge {
        id: String,
    },
    Resync {
        id: String,
        offset: Option<u64>,
        limit: u64,
    },
    Close {
        id: String,
    },
    /// Ends every session and then the host itself.
    EndAll,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "re", rename_all = "snake_case")]
pub(crate) enum Resp {
    Ok,
    Err {
        message: String,
    },
    /// No such session (it ended and was forgotten).
    Gone,
    Created {
        info: WireInfo,
    },
    Sessions {
        list: Vec<WireInfo>,
    },
    State {
        state: WireState,
    },
    Flag {
        value: bool,
    },
    Bytes {
        snapshot: bool,
        at: u64,
        data: String,
    },
}

// ---- version and link rules -------------------------------------------------

/// Whether this app may speak to a host of `host` (which serves clients down to
/// `host_min`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Compat {
    Use,
    HostTooOld,
    HostTooNew,
}

pub(crate) fn compat(host: u32, host_min: u32) -> Compat {
    if host < MIN_HOST {
        Compat::HostTooOld
    } else if PROTOCOL < host_min {
        Compat::HostTooNew
    } else {
        Compat::Use
    }
}

/// What the app knows of its host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Link {
    /// Nothing asked yet, or no host running (one starts with the first terminal).
    Idle,
    Connected,
    /// A host of another version is running sessions: left alone until they end.
    Deferred(Compat),
    /// The host went away with `ended` sessions in it.
    Lost {
        ended: usize,
    },
}

pub(crate) enum LinkEvent {
    Hello(Compat),
    NoHost,
    IoFailed { reconnected: bool, live: usize },
}

/// The link after an event. A broken connection that reopens changes nothing;
/// one that cannot is `Lost` (and keeps what was first counted); a host of
/// another version is `Deferred`; a working hello wins over any earlier state.
pub(crate) fn next_link(link: &Link, event: LinkEvent) -> Link {
    match event {
        LinkEvent::Hello(Compat::Use) => Link::Connected,
        LinkEvent::Hello(other) => Link::Deferred(other),
        LinkEvent::NoHost => match link {
            Link::Lost { .. } => link.clone(),
            _ => Link::Idle,
        },
        LinkEvent::IoFailed {
            reconnected: true, ..
        } => Link::Connected,
        LinkEvent::IoFailed {
            reconnected: false,
            live,
        } => match link {
            Link::Lost { .. } => link.clone(),
            _ => Link::Lost { ended: live },
        },
    }
}

// ---- the connection ----------------------------------------------------------

struct Conn {
    stream: UnixStream,
    reader: BufReader<UnixStream>,
}

pub(crate) enum ConnectError {
    /// Nothing listens (or what listens is not ours).
    Down,
    Incompatible(Compat),
}

fn open(path: &std::path::Path) -> Result<Conn, ConnectError> {
    let stream = UnixStream::connect(path).map_err(|_| ConnectError::Down)?;
    stream
        .set_read_timeout(Some(CALL_TIMEOUT))
        .and_then(|()| stream.set_write_timeout(Some(CALL_TIMEOUT)))
        .map_err(|_| ConnectError::Down)?;
    let mut writer = stream.try_clone().map_err(|_| ConnectError::Down)?;
    writer
        .write_all(format!("CONTROL {PROTOCOL}\n").as_bytes())
        .map_err(|_| ConnectError::Down)?;
    let mut reader = BufReader::new(stream.try_clone().map_err(|_| ConnectError::Down)?);
    let mut line = String::new();
    reader
        .by_ref()
        .take(256)
        .read_line(&mut line)
        .map_err(|_| ConnectError::Down)?;
    let parts: Vec<&str> = line.split_whitespace().collect();
    // READY <proto> <min-client> <pid> <sessions>
    let (host, min) = match parts[..] {
        ["READY", host, min, _pid, _sessions] => (
            host.parse::<u32>().map_err(|_| ConnectError::Down)?,
            min.parse::<u32>().map_err(|_| ConnectError::Down)?,
        ),
        _ => return Err(ConnectError::Down),
    };
    match compat(host, min) {
        Compat::Use => Ok(Conn { stream, reader }),
        other => Err(ConnectError::Incompatible(other)),
    }
}

/// One live connection to the host. Requests are serialised.
pub(crate) struct HostClient {
    path: PathBuf,
    conn: Mutex<Option<Conn>>,
    lost: AtomicBool,
    /// Sessions of this host the app knows and has not seen end.
    known: Mutex<std::collections::HashSet<String>>,
}

impl HostClient {
    pub(crate) fn connect(path: &std::path::Path) -> Result<Arc<Self>, ConnectError> {
        let conn = open(path)?;
        let client = Arc::new(Self {
            path: path.to_path_buf(),
            conn: Mutex::new(Some(conn)),
            lost: AtomicBool::new(false),
            known: Mutex::new(Default::default()),
        });
        client.start_notifications();
        Ok(client)
    }

    pub(crate) fn is_lost(&self) -> bool {
        self.lost.load(Ordering::Acquire)
    }

    /// Wakes this process's waiters whenever the host says something changed.
    fn start_notifications(self: &Arc<Self>) {
        let path = self.path.clone();
        let weak = Arc::downgrade(self);
        let _ = std::thread::Builder::new()
            .name("desklink-terminal-notify".into())
            .spawn(move || {
                let Ok(mut stream) = UnixStream::connect(&path) else {
                    return;
                };
                if stream.write_all(b"NOTIFY\n").is_err() {
                    return;
                }
                let mut byte = [0u8; 64];
                // No timeout: the host sends only when something changed.
                while let Ok(n) = stream.read(&mut byte) {
                    if n == 0 || weak.upgrade().is_none_or(|client| client.is_lost()) {
                        break;
                    }
                    changed();
                }
            });
    }

    fn mark_lost(&self) {
        if self.lost.swap(true, Ordering::AcqRel) {
            return;
        }
        let live = self.known.lock().map_or(0, |known| known.len());
        record_link(LinkEvent::IoFailed {
            reconnected: false,
            live,
        });
        changed();
    }

    fn exchange(conn: &mut Conn, request: &str) -> Result<Resp, String> {
        conn.stream
            .write_all(request.as_bytes())
            .map_err(|e| e.to_string())?;
        let mut line = String::new();
        let n = std::io::Read::by_ref(&mut conn.reader)
            .take(MAX_LINE)
            .read_line(&mut line)
            .map_err(|e| e.to_string())?;
        if n == 0 || !line.ends_with('\n') {
            return Err("the terminal host closed the connection".into());
        }
        serde_json::from_str(&line).map_err(|e| e.to_string())
    }

    /// One request, one reply. A broken connection is reopened once (the host
    /// may only have dropped us); if the host does not answer then, it is gone.
    /// Typing is never sent a second time ([`INPUT_UNSURE`]).
    pub(crate) fn call(&self, request: &Req) -> Result<Resp, String> {
        if self.is_lost() {
            return Err("The terminal host stopped".into());
        }
        let mut text = serde_json::to_string(request).map_err(|e| e.to_string())?;
        text.push('\n');
        // A creation goes over a connection of its own: it may take a while, and
        // the other sessions are asked about meanwhile. It is never sent twice.
        // Where nothing listens (a host that idle-exited) it cannot have run: lost,
        // and the caller starts a fresh host.
        if matches!(request, Req::Create { .. }) {
            let Ok(mut conn) = open(&self.path) else {
                self.mark_lost();
                return Err("The terminal host stopped".into());
            };
            let _ = conn.stream.set_read_timeout(Some(CREATE_TIMEOUT));
            return Self::exchange(&mut conn, &text)
                .map_err(|_| "The terminal host did not answer".into());
        }
        let mut guard = self
            .conn
            .lock()
            .map_err(|_| "terminal host lock poisoned".to_string())?;
        let mut sent = false;
        if let Some(conn) = guard.as_mut() {
            if let Ok(resp) = Self::exchange(conn, &text) {
                return Ok(resp);
            }
            sent = true;
        }
        *guard = None;
        match open(&self.path) {
            Ok(conn) if sent && matches!(request, Req::Input { .. }) => {
                *guard = Some(conn);
                Err(INPUT_UNSURE.into())
            }
            Ok(mut conn) => {
                let resp = Self::exchange(&mut conn, &text);
                if resp.is_ok() {
                    *guard = Some(conn);
                    return resp;
                }
                drop(guard);
                self.mark_lost();
                resp
            }
            Err(_) => {
                drop(guard);
                self.mark_lost();
                Err("The terminal host stopped".into())
            }
        }
    }

    fn remember(&self, id: &str) {
        if let Ok(mut known) = self.known.lock() {
            known.insert(id.to_string());
        }
    }

    fn forget(&self, id: &str) {
        if let Ok(mut known) = self.known.lock() {
            known.remove(id);
        }
    }

    /// Starts a session in the host.
    pub(crate) fn create(
        self: &Arc<Self>,
        request: Req,
    ) -> Result<super::session::PtySession, String> {
        match self.call(&request)? {
            Resp::Created { info } => Ok(self.session(&info)),
            Resp::Err { message } => Err(message),
            other => Err(format!("unexpected terminal host reply: {other:?}")),
        }
    }

    pub(crate) fn session(self: &Arc<Self>, info: &WireInfo) -> super::session::PtySession {
        self.remember(&info.id);
        super::session::PtySession::Remote(RemoteSession::new(Arc::clone(self), info))
    }

    /// Every session the host holds, with who owns each.
    pub(crate) fn list(self: &Arc<Self>) -> Result<Vec<WireInfo>, String> {
        match self.call(&Req::List)? {
            Resp::Sessions { list } => Ok(list),
            other => Err(format!("unexpected terminal host reply: {other:?}")),
        }
    }
}

// ---- one session ---------------------------------------------------------------

struct Cached {
    valid: bool,
    generation: u64,
    at: Instant,
    state: WireState,
}

pub(crate) struct RemoteSession {
    client: Arc<HostClient>,
    id: String,
    title: String,
    started: SystemTime,
    shell_pid: Option<i32>,
    cached: Mutex<Cached>,
    closed: AtomicBool,
}

impl RemoteSession {
    fn new(client: Arc<HostClient>, info: &WireInfo) -> Self {
        Self {
            client,
            id: info.id.clone(),
            title: info.title.clone(),
            started: SystemTime::UNIX_EPOCH + Duration::from_secs(info.started_at),
            shell_pid: info.shell_pid,
            cached: Mutex::new(Cached {
                valid: false,
                generation: 0,
                at: Instant::now(),
                state: WireState {
                    rows: info.rows,
                    cols: info.cols,
                    ..Default::default()
                },
            }),
            closed: AtomicBool::new(false),
        }
    }

    fn ended(&self, last: &WireState) -> WireState {
        let status = last.exit_status.unwrap_or(HOST_GONE_STATUS);
        self.client.forget(&self.id);
        WireState {
            exit_status: Some(status),
            finished: Some(status),
            ..last.clone()
        }
    }

    fn state(&self) -> WireState {
        let Ok(mut cached) = self.cached.lock() else {
            return WireState::default();
        };
        let generation = change_generation();
        if cached.valid && cached.generation == generation && cached.at.elapsed() < STATE_FRESH {
            return cached.state.clone();
        }
        let fetched = match self.client.call(&Req::State {
            id: self.id.clone(),
        }) {
            Ok(Resp::State { state }) => {
                // It ended by itself: the host leaving later loses nothing.
                if state.exit_status.is_some() {
                    self.client.forget(&self.id);
                }
                state
            }
            // Forgotten by the host, or the host is gone: it ended.
            _ => self.ended(&cached.state),
        };
        cached.state = fetched.clone();
        cached.valid = true;
        cached.generation = generation;
        cached.at = Instant::now();
        fetched
    }

    fn changed_state(&self) {
        if let Ok(mut cached) = self.cached.lock() {
            cached.valid = false;
        }
    }

    fn fire(&self, request: Req) -> Result<Resp, String> {
        let resp = self.client.call(&request);
        self.changed_state();
        match resp? {
            Resp::Err { message } => Err(message),
            other => Ok(other),
        }
    }

    pub(crate) fn id(&self) -> &str {
        &self.id
    }
    pub(crate) fn title(&self) -> &str {
        &self.title
    }
    pub(crate) fn started(&self) -> SystemTime {
        self.started
    }
    pub(crate) fn shell_pid(&self) -> Option<i32> {
        self.shell_pid
    }
    pub(crate) fn foreground_pgrp(&self) -> Option<i32> {
        self.state().fg_pgrp
    }
    pub(crate) fn cwd(&self) -> Option<PathBuf> {
        self.state().cwd.map(PathBuf::from)
    }
    pub(crate) fn shell_name(&self) -> Option<String> {
        self.state().shell
    }
    // Desk windows attach to the host directly, never through the app.
    pub(crate) fn desk_window_opened(&self) -> u64 {
        0
    }
    pub(crate) fn desk_window_closed(&self, _window: u64) {}
    pub(crate) fn desk_window_resized(&self, _window: u64, rows: u16, cols: u16, acted: bool) {
        self.desk_window_size(rows, cols, acted);
    }
    pub(crate) fn has_desk_window(&self) -> bool {
        self.state().desk_window
    }
    #[cfg(test)]
    pub(crate) fn desk_sets_size(&self) -> bool {
        let state = self.state();
        state.desk_window && state.claim.is_none()
    }
    pub(crate) fn phone_sets_size(&self) -> bool {
        self.state().claim.is_some()
    }
    pub(crate) fn claim_holder(&self) -> Option<String> {
        self.state().claim
    }
    pub(crate) fn claim_for_phone(
        &self,
        device_id: &str,
        rows: u16,
        cols: u16,
    ) -> Result<(), String> {
        self.fire(Req::Claim {
            id: self.id.clone(),
            device: device_id.into(),
            rows,
            cols,
        })
        .map(|_| ())
    }
    pub(crate) fn resize_unless_held(
        &self,
        device_id: &str,
        rows: u16,
        cols: u16,
        only_if_changed: bool,
    ) -> Result<bool, String> {
        match self.fire(Req::ResizeUnlessHeld {
            id: self.id.clone(),
            device: device_id.into(),
            rows,
            cols,
            only_if_changed,
        })? {
            Resp::Flag { value } => Ok(value),
            _ => Ok(false),
        }
    }
    pub(crate) fn release_phone_claim(&self, device_id: &str) {
        let _ = self.fire(Req::Release {
            id: self.id.clone(),
            device: device_id.into(),
        });
    }
    pub(crate) fn desk_window_size(&self, rows: u16, cols: u16, acted: bool) {
        let _ = self.fire(Req::DeskSize {
            id: self.id.clone(),
            rows,
            cols,
            acted,
        });
    }
    pub(crate) fn size(&self) -> (u16, u16) {
        let state = self.state();
        (state.rows, state.cols)
    }
    pub(crate) fn write_input(&self, bytes: &[u8]) -> Result<(), String> {
        // Not `fire`: typing must not throw away the cached state each key.
        match self.client.call(&Req::Input {
            id: self.id.clone(),
            data: b64(bytes),
        })? {
            Resp::Err { message } => Err(message),
            Resp::Gone => Err("The DeskLink terminal is no longer accepting input".into()),
            _ => Ok(()),
        }
    }
    pub(crate) fn resize(&self, rows: u16, cols: u16) -> Result<(), String> {
        self.fire(Req::Resize {
            id: self.id.clone(),
            rows,
            cols,
        })
        .map(|_| ())
    }
    pub(crate) fn nudge_redraw(&self) {
        let _ = self.client.call(&Req::Nudge {
            id: self.id.clone(),
        });
    }
    pub(crate) fn head(&self) -> u64 {
        self.state().head
    }
    pub(crate) fn resync(&self, last_offset: Option<u64>, limit: usize) -> Result<Resync, String> {
        match self.client.call(&Req::Resync {
            id: self.id.clone(),
            offset: last_offset,
            limit: limit as u64,
        })? {
            Resp::Bytes {
                snapshot: true,
                at,
                data,
            } => Ok(Resync::Snapshot {
                at,
                data: unb64(&data),
            }),
            Resp::Bytes { at, data, .. } => Ok(Resync::Bytes {
                from: at,
                data: unb64(&data),
            }),
            Resp::Err { message } => Err(message),
            _ => Err("The DeskLink terminal ended".into()),
        }
    }
    pub(crate) fn touch(&self) {
        let _ = self.client.call(&Req::Touch {
            id: self.id.clone(),
        });
    }
    pub(crate) fn idle_for(&self) -> Duration {
        let Ok(cached) = self.cached.lock() else {
            return Duration::ZERO;
        };
        Duration::from_millis(cached.state.idle_ms) + cached.at.elapsed()
    }
    pub(crate) fn exit_status(&self) -> Option<u32> {
        self.state().exit_status
    }
    pub(crate) fn finished(&self) -> Option<u32> {
        self.state().finished
    }
    pub(crate) fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }
    /// Ends the session in the host. Dropping the handle never does: sessions
    /// outlive the app.
    pub(crate) fn close(&self) {
        if self.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        let _ = self.client.call(&Req::Close {
            id: self.id.clone(),
        });
        self.client.forget(&self.id);
        self.changed_state();
        changed();
    }
}

// ---- finding, starting and ending the host --------------------------------------

struct Global {
    client: Option<Arc<HostClient>>,
    link: Link,
    told_lost: bool,
}

fn global() -> &'static Mutex<Global> {
    static GLOBAL: OnceLock<Mutex<Global>> = OnceLock::new();
    GLOBAL.get_or_init(|| {
        Mutex::new(Global {
            client: None,
            link: Link::Idle,
            told_lost: false,
        })
    })
}

fn record_link(event: LinkEvent) {
    if let Ok(mut global) = global().lock() {
        global.link = next_link(&global.link, event);
    }
}

#[allow(dead_code)]
pub(crate) fn link() -> Link {
    global()
        .lock()
        .map_or(Link::Idle, |global| global.link.clone())
}

/// Said once, in plain words, when the host stopped under live terminals.
pub(crate) fn lost_notice() -> Option<String> {
    // Asked from the window's own thread: never waits for a host that is starting.
    let mut global = global().try_lock().ok()?;
    // A host that left with nothing running (idle exit) lost nothing.
    let Link::Lost { ended: ended @ 1.. } = global.link else {
        return None;
    };
    if global.told_lost {
        return None;
    }
    global.told_lost = true;
    Some(match ended {
        0 | 1 => "The terminal host stopped: 1 terminal ended.".to_string(),
        n => format!("The terminal host stopped: {n} terminals ended."),
    })
}

/// The running host, connected to; with `start`, one is started when none is.
/// `Err` says why there is none, in words a person can read.
pub(crate) fn host(start: bool) -> Result<Arc<HostClient>, String> {
    let mut global = global()
        .lock()
        .map_err(|_| "terminal host lock poisoned".to_string())?;
    if let Some(client) = global.client.as_ref().filter(|client| !client.is_lost()) {
        return Ok(Arc::clone(client));
    }
    let Some(path) = super::hostd::socket_path() else {
        return Err("Terminals are unavailable: no private folder to keep them in".into());
    };
    let mut attempt = HostClient::connect(&path);
    if matches!(attempt, Err(ConnectError::Down)) && start {
        super::hostd::spawn_detached()?;
        let until = Instant::now() + Duration::from_secs(4);
        while matches!(attempt, Err(ConnectError::Down)) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
            attempt = HostClient::connect(&path);
        }
    }
    match attempt {
        Ok(client) => {
            global.link = next_link(&global.link, LinkEvent::Hello(Compat::Use));
            global.told_lost = false;
            global.client = Some(Arc::clone(&client));
            Ok(client)
        }
        Err(ConnectError::Incompatible(why)) => {
            global.link = next_link(&global.link, LinkEvent::Hello(why));
            Err(
                "Terminals from an earlier DeskLink are still running. New ones can start \
                 when those end."
                    .into(),
            )
        }
        Err(ConnectError::Down) => {
            if !start {
                global.link = next_link(&global.link, LinkEvent::NoHost);
            }
            Err("The terminal host could not be started".into())
        }
    }
}

/// Before a terminal is made, and before the registry is locked for it (the
/// window reads the list under that lock): the host is started and, for a named
/// program, the login shell's `PATH` is known.
pub(crate) fn prepare(program: bool) {
    if program {
        super::launchers::login_path();
    }
    let hosted = super::registry::registry()
        .lock()
        .is_ok_and(|registry| registry.uses_host());
    if hosted {
        // One that left on its own (idle) is noticed only when it is spoken to.
        // What cannot start says so when the terminal is made.
        if let Ok(client) = host(true) {
            if client.call(&Req::List).is_err() && client.is_lost() {
                let _ = host(true);
            }
        }
    }
}

/// App start: reconnects to a host that kept running, and makes the registry
/// use the host from now on (one starts with the first terminal).
pub(crate) fn start() {
    // The login-shell probe can take a moment; pay it now, not in the first
    // session list the phone asks for.
    let _ = std::thread::Builder::new()
        .name("desklink-login-path".into())
        .spawn(|| {
            super::launchers::login_path();
            super::launchers::installed();
        });
    if let Ok(mut registry) = super::registry::registry().lock() {
        registry.use_host();
    }
    let _ = std::thread::Builder::new()
        .name("desklink-terminal-adopt".into())
        .spawn(|| {
            if let Ok(client) = host(false) {
                if let Ok(mut registry) = super::registry::registry().lock() {
                    let adopted = registry.adopt(&client);
                    if adopted > 0 {
                        eprintln!("[DeskLink] {adopted} terminals kept running; reconnected");
                    }
                }
            }
        });
}

/// How many terminals are running right now (the app's view).
pub(crate) fn running_terminals() -> usize {
    let Ok(registry) = super::registry::registry().lock() else {
        return 0;
    };
    registry
        .list()
        .iter()
        .filter(|info| info.exit_status.is_none())
        .count()
}

/// The plain sentence for the quit notice and the Terminals page.
pub(crate) fn keep_running_text(count: usize) -> String {
    match count {
        1 => "1 terminal keeps running in the background. Open DeskLink to see it.".into(),
        n => format!("{n} terminals keep running in the background. Open DeskLink to see them."),
    }
}

/// "End all terminals": every session, then the host itself.
pub(crate) fn end_all() {
    if let Ok(client) = host(false) {
        let _ = client.call(&Req::EndAll);
        client.lost.store(true, Ordering::Release);
    }
    if let Ok(mut global) = global().lock() {
        global.client = None;
        global.link = Link::Idle;
    }
    if let Ok(mut registry) = super::registry::registry().lock() {
        registry.forget_all();
    }
    changed();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_host_of_this_version_is_used_and_others_are_left_alone() {
        assert_eq!(compat(1, 1), Compat::Use);
        assert_eq!(
            compat(2, 1),
            Compat::Use,
            "a newer host that still serves us"
        );
        assert_eq!(
            compat(0, 0),
            Compat::HostTooOld,
            "older than we will speak to"
        );
        assert_eq!(
            compat(2, 2),
            Compat::HostTooNew,
            "a host that dropped our version"
        );
    }

    #[test]
    fn the_link_walks_connected_lost_and_back() {
        let mut link = Link::Idle;
        link = next_link(&link, LinkEvent::Hello(Compat::Use));
        assert_eq!(link, Link::Connected);
        link = next_link(
            &link,
            LinkEvent::IoFailed {
                reconnected: true,
                live: 3,
            },
        );
        assert_eq!(link, Link::Connected, "a blip that reopened");
        link = next_link(
            &link,
            LinkEvent::IoFailed {
                reconnected: false,
                live: 3,
            },
        );
        assert_eq!(link, Link::Lost { ended: 3 });
        link = next_link(
            &link,
            LinkEvent::IoFailed {
                reconnected: false,
                live: 0,
            },
        );
        assert_eq!(
            link,
            Link::Lost { ended: 3 },
            "a second failure keeps the count"
        );
        link = next_link(&link, LinkEvent::Hello(Compat::Use));
        assert_eq!(link, Link::Connected, "a new host");
        assert_eq!(next_link(&Link::Idle, LinkEvent::NoHost), Link::Idle);
        assert_eq!(
            next_link(&Link::Idle, LinkEvent::Hello(Compat::HostTooNew)),
            Link::Deferred(Compat::HostTooNew)
        );
    }

    /// A host that got the typing and dropped us before answering.
    #[cfg(target_os = "linux")]
    #[test]
    fn typing_is_never_sent_twice() {
        use std::sync::atomic::AtomicUsize;
        let dir = std::env::temp_dir().join(format!("dl-input-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("host.sock");
        let _ = std::fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let typed = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&typed);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let count = Arc::clone(&count);
                std::thread::spawn(move || {
                    let mut out = stream.try_clone().unwrap();
                    for line in BufReader::new(stream).lines().map_while(Result::ok) {
                        if line.starts_with("CONTROL") {
                            let hello = format!("READY {PROTOCOL} {MIN_CLIENT} 1 0\n");
                            out.write_all(hello.as_bytes()).unwrap();
                        } else if line.contains(r#""op":"input""#) {
                            count.fetch_add(1, Ordering::SeqCst);
                            return;
                        } else if line.starts_with('{') {
                            out.write_all(b"{\"re\":\"ok\"}\n").unwrap();
                        }
                    }
                });
            }
        });
        let Ok(client) = HostClient::connect(&path) else {
            panic!("the host answers");
        };
        let input = Req::Input {
            id: "a".into(),
            data: b64(b"rm x\n"),
        };
        assert_eq!(client.call(&input).unwrap_err(), INPUT_UNSURE);
        assert_eq!(typed.load(Ordering::SeqCst), 1);
        // The link itself is back.
        assert!(!client.is_lost());
        assert!(matches!(client.call(&Req::List), Ok(Resp::Ok)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_keep_running_sentence_is_plain() {
        assert_eq!(
            keep_running_text(1),
            "1 terminal keeps running in the background. Open DeskLink to see it."
        );
        assert_eq!(
            keep_running_text(3),
            "3 terminals keep running in the background. Open DeskLink to see them."
        );
    }

    #[test]
    fn the_wire_requests_have_literal_shapes() {
        let line = serde_json::to_string(&Req::Release {
            id: "a".into(),
            device: "p".into(),
        })
        .unwrap();
        assert_eq!(line, r#"{"op":"release","id":"a","device":"p"}"#);
        assert_eq!(
            serde_json::to_string(&Req::EndAll).unwrap(),
            r#"{"op":"end_all"}"#
        );
        assert_eq!(
            serde_json::to_string(&Resp::Gone).unwrap(),
            r#"{"re":"gone"}"#
        );
    }
}
