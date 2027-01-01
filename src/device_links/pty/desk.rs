//! A DeskLink terminal session shown at the desk as well as on the phone.
//!
//! When the phone starts a session, a terminal window opens on this computer
//! running `desklink --attach-terminal <id>`: a small client that joins the
//! *same* live session through a private local socket. Both screens show it,
//! and either keyboard types into it, so work carries on at the desk and back.
//! Nothing extra is installed; DeskLink hosts the sessions itself, so they last
//! while DeskLink runs.
//!
//! The socket lives in the user's runtime directory with owner-only
//! permissions, and every connection's peer credentials must be this user —
//! another account on the machine cannot reach a shell through it.
//!
//! Wire format, both directions: `[kind: u8][len: u32 BE][payload]`.
//! Client → host: `INPUT` bytes, `RESIZE` (rows u16, cols u16).
//! Host → client: `OUTPUT` bytes, `EXIT` (status u32), `SIZE` (rows u16, cols
//! u16) ahead of the first output written for that size.
//! The client's first line is `ATTACH <id> <rows> <cols>[ embedded]\n`.
//!
//! `embedded` is the DeskLink window's own terminal (the Terminals page). Its
//! size follows the page's layout, and VTE answers queries and reports focus
//! by itself, so neither its resizes nor its input count as the person acting
//! at the desk: the window calls [`desk_acted`] on a real key press instead.

use std::io::{BufRead, BufReader, Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use super::session::{PtySession, Resync};

pub(crate) const INPUT: u8 = 0;
pub(crate) const RESIZE: u8 = 1;
pub(crate) const OUTPUT: u8 = 2;
pub(crate) const EXIT: u8 = 3;
pub(crate) const SIZE: u8 = 4;
/// Largest frame either side accepts.
const MAX_FRAME: usize = 256 * 1024;

use super::hostd::{socket_path, Host};
use super::system::{self, owned_by_us, UnixStream, TERMINALS};

/// Desk clients served at once; a window per session is a handful, never this many.
const MAX_CLIENTS: usize = 32;
/// The attach line is short; the peer has this long to send it.
const ATTACH_LINE_MAX: u64 = 256;
const ATTACH_LINE_WITHIN: Duration = Duration::from_secs(5);
static CLIENTS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub(super) struct ClientSlot(&'static std::sync::atomic::AtomicUsize);

impl ClientSlot {
    pub(super) fn claim() -> Option<Self> {
        Self::claim_of(&CLIENTS)
    }

    fn claim_of(clients: &'static std::sync::atomic::AtomicUsize) -> Option<Self> {
        use std::sync::atomic::Ordering;
        if clients.fetch_add(1, Ordering::AcqRel) < MAX_CLIENTS {
            Some(Self(clients))
        } else {
            clients.fetch_sub(1, Ordering::AcqRel);
            None
        }
    }
}

impl Drop for ClientSlot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
    }
}

pub(crate) fn encode(kind: u8, payload: &[u8]) -> Vec<u8> {
    let mut frame = Vec::with_capacity(5 + payload.len());
    frame.push(kind);
    frame.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    frame.extend_from_slice(payload);
    frame
}

pub(crate) fn size_bytes((rows, cols): (u16, u16)) -> [u8; 4] {
    let ([a, b], [c, d]) = (rows.to_be_bytes(), cols.to_be_bytes());
    [a, b, c, d]
}

/// Rows and columns of a `RESIZE` or `SIZE`.
pub(crate) fn size_from(payload: &[u8]) -> Option<(u16, u16)> {
    let [a, b, c, d] = *payload else { return None };
    let (rows, cols) = (u16::from_be_bytes([a, b]), u16::from_be_bytes([c, d]));
    Some((rows.clamp(1, 1000), cols.clamp(1, 1000)))
}

pub(crate) fn read_frame(reader: &mut impl Read) -> std::io::Result<(u8, Vec<u8>)> {
    let mut header = [0u8; 5];
    reader.read_exact(&mut header)?;
    let len = u32::from_be_bytes([header[1], header[2], header[3], header[4]]) as usize;
    if len > MAX_FRAME {
        return Err(std::io::Error::other("DeskLink terminal frame too large"));
    }
    let mut payload = vec![0u8; len];
    reader.read_exact(&mut payload)?;
    Ok((header[0], payload))
}

/// Gives a screen model another size. vt100 0.16 cuts a row where it is told to: a character two cells wide loses its
/// second half there, and the next erase of that row panics. So such a character is blanked first, on both screens (a
/// full-screen program has one of its own). Cursor, colours and what the program saved stay as they were.
pub(crate) fn resize_screen<C: vt100::Callbacks>(
    parser: &mut vt100::Parser<C>,
    rows: u16,
    cols: u16,
) {
    if cols < parser.screen().size().1 {
        // Through a parser of its own: the program's may be in the middle of a sequence.
        let mut own = vt100::Parser::new(1, 1, 0);
        std::mem::swap(own.screen_mut(), parser.screen_mut());
        let (here, other) = if own.screen().alternate_screen() {
            ("\x1b[?47h", "\x1b[?47l")
        } else {
            ("\x1b[?47l", "\x1b[?47h")
        };
        let back = own.screen().scrollback();
        own.screen_mut().set_scrollback(0);
        blank_cut(&mut own, cols);
        own.process(other.as_bytes());
        blank_cut(&mut own, cols);
        own.process(here.as_bytes());
        own.screen_mut().set_scrollback(back);
        std::mem::swap(own.screen_mut(), parser.screen_mut());
    }
    parser.screen_mut().set_size(rows, cols);
}

/// Blanks the wide characters that start in column `cols` (from 1) of the screen shown. The cursor goes by `d` and `G`,
/// which, unlike `H`, do not count from the program's scroll region.
fn blank_cut(parser: &mut vt100::Parser, cols: u16) {
    let screen = parser.screen();
    let (row, col) = screen.cursor_position();
    let mut keys: String = (0..screen.size().0)
        .filter(|row| {
            screen
                .cell(*row, cols.saturating_sub(1))
                .is_some_and(vt100::Cell::is_wide)
        })
        .map(|row| format!("\x1b[{}d\x1b[{cols}G\x1b[X", row + 1))
        .collect();
    if !keys.is_empty() {
        keys += &format!("\x1b[{}d\x1b[{}G", row + 1, col + 1);
        parser.process(keys.as_bytes());
    }
}

/// `ATTACH <id> <rows> <cols>[ embedded]` → the parts, bounded like the
/// phone protocol.
pub(crate) fn parse_attach(line: &str) -> Option<(String, u16, u16, bool)> {
    let mut parts = line.trim_end().split(' ');
    if parts.next()? != "ATTACH" {
        return None;
    }
    let id = parts.next()?;
    if id.is_empty()
        || id.len() > 128
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return None;
    }
    let rows = parts.next()?.parse::<u16>().ok()?.clamp(1, 1000);
    let cols = parts.next()?.parse::<u16>().ok()?.clamp(1, 1000);
    let embedded = match parts.next() {
        None => false,
        Some("embedded") => true,
        Some(_) => return None,
    };
    parts
        .next()
        .is_none()
        .then(|| (id.to_string(), rows, cols, embedded))
}

/// `desklink --attach-terminal <id> [--embedded]` → the id and whether it is
/// the DeskLink window's own terminal.
pub(crate) fn attach_args(args: &[String]) -> Option<(&str, bool)> {
    match args {
        [_, flag, id] if flag == "--attach-terminal" => Some((id, false)),
        [_, flag, id, embedded] if flag == "--attach-terminal" && embedded == "--embedded" => {
            Some((id, true))
        }
        _ => None,
    }
}

/// The person typed or pasted into the DeskLink window's own terminal for
/// session `id`, which shows `rows` x `cols`: that takes the size back, as
/// typing in any desk window does.
#[cfg_attr(not(feature = "vte"), allow(dead_code))]
pub(crate) fn desk_acted(id: &str, rows: u16, cols: u16) {
    let session = super::registry::registry()
        .lock()
        .ok()
        .and_then(|registry| registry.get(id));
    if let Some(session) = session.filter(|session| session.has_desk_window()) {
        session.desk_window_size(rows, cols, true);
    }
}

// ---- serving a client (inside the terminal host) ----------------------------

pub(super) fn serve(stream: UnixStream, host: &'static Host) -> Result<(), String> {
    let mut reader = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?);
    let mut line = String::new();
    // The request is one short line, sent at once: a client that does not send
    // it (or never ends it) is not kept waiting. The timeout is lifted for the
    // session itself, which is idle for as long as nobody types.
    stream
        .set_read_timeout(Some(ATTACH_LINE_WITHIN))
        .map_err(|e| e.to_string())?;
    std::io::Read::by_ref(&mut reader)
        .take(ATTACH_LINE_MAX)
        .read_line(&mut line)
        .map_err(|e| e.to_string())?;
    stream.set_read_timeout(None).map_err(|e| e.to_string())?;
    if line.trim_end() == "NOTIFY" {
        return super::hostd::notify(stream);
    }
    if line.starts_with("CONTROL ") {
        return super::hostd::control(host, stream, reader);
    }
    let (id, rows, cols, embedded) = parse_attach(&line).ok_or("malformed attach request")?;
    let session = host
        .registry
        .lock()
        .map_err(|_| "terminal registry lock poisoned")?
        .get(&id)
        .ok_or("no such DeskLink terminal")?;
    // A desk window sets the size while it is open, unless the phone that made
    // the session (or the person, on the phone) claimed it: then the window
    // shows the program top-left until the desk is resized or typed in. With
    // several windows, the last one to resize or type wins.
    let mut desk_size = Some((rows, cols));
    session.touch();
    let window = session.desk_window_opened();
    session.desk_window_resized(window, rows, cols, false);
    struct Closed<'a>(&'a PtySession, u64);
    impl Drop for Closed<'_> {
        fn drop(&mut self) {
            self.0.desk_window_closed(self.1);
        }
    }
    let _closed = Closed(&session, window);

    // The pump only notices a closed socket when it writes, which an idle
    // shell never makes it do: it is told to stop instead.
    let stop = Arc::new(AtomicBool::new(false));
    let output = {
        let session = Arc::clone(&session);
        let stream = stream.try_clone().map_err(|e| e.to_string())?;
        let stop = Arc::clone(&stop);
        std::thread::Builder::new()
            .name("desklink-desk-terminal-out".into())
            .spawn(move || pump_output(&session, stream, &stop))
            .map_err(|e| e.to_string())?
    };
    // Input from the desk's keyboard. The desk is this computer's own user,
    // so it types without the phone's single-writer lease.
    loop {
        match read_frame(&mut reader) {
            Ok((INPUT, bytes)) => {
                session.touch();
                // Typing at the desk takes the size back from the phone. (The
                // embedded terminal's input may be VTE's own replies: the
                // window says when the person typed, `desk_acted`.)
                if let Some((rows, cols)) = desk_size.filter(|_| !embedded) {
                    session.desk_window_resized(window, rows, cols, true);
                }
                if !write_from_desk(&session, &bytes) {
                    break;
                }
            }
            Ok((RESIZE, payload)) => {
                if let Some((rows, cols)) = size_from(&payload) {
                    desk_size = Some((rows, cols));
                    // A terminal window resized is the person acting; the
                    // embedded one resizes with the page's layout.
                    session.desk_window_resized(window, rows, cols, !embedded);
                }
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }
    stop.store(true, Ordering::Release);
    let _ = stream.shutdown(std::net::Shutdown::Both);
    let _ = output.join();
    Ok(())
}

/// Hands the desk's keystrokes to the session; false once it no longer
/// takes input. A full queue (a large paste while the program is busy) is
/// waited out for as long as the session lives: it used to close the desk
/// window, and then to drop the chunk after 2 s, so a paste could run a
/// command with its middle missing. This thread serves only this window, so
/// the wait blocks nobody else.
fn write_from_desk(session: &PtySession, bytes: &[u8]) -> bool {
    keep_writing(
        || match session.write_input(bytes) {
            // It may have been typed: never again (the window shows what arrived).
            Err(error) if error == super::remote::INPUT_UNSURE => {
                eprintln!("[DeskLink] {error}");
                Ok(())
            }
            other => other,
        },
        || session.finished().is_none() && !session.is_closed(),
    )
}

/// [`write_from_desk`]'s loop: tries `write` until it takes the bytes (true)
/// or `alive` says the session ended (false). Never gives up on a live one.
fn keep_writing(mut write: impl FnMut() -> Result<(), String>, alive: impl Fn() -> bool) -> bool {
    loop {
        if write().is_ok() {
            return true;
        }
        if !alive() {
            return false;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

fn pump_output(session: &PtySession, mut stream: UnixStream, stop: &AtomicBool) {
    let mut offset = None;
    let mut told = None;
    while !stop.load(Ordering::Acquire) {
        // Read before looking, so output landing in between ends the wait.
        let seen = super::session::change_generation();
        // Read before the output too: finished after an empty read could be
        // a reader that pushed the last line and hit the end in between, and
        // that line was never sent.
        let finished = session.finished();
        let Ok(resync) = session.resync(offset, 64 * 1024) else {
            return;
        };
        let (next, data) = match resync {
            Resync::Snapshot { at, data } => (at, data),
            Resync::Bytes { from, data } => (from + data.len() as u64, data),
        };
        offset = Some(next);
        // Read after the output: that way none goes ahead of its size.
        let size = session.size();
        if told != Some(size) {
            told = Some(size);
            if stream.write_all(&encode(SIZE, &size_bytes(size))).is_err() {
                return;
            }
        }
        if !data.is_empty() {
            if stream.write_all(&encode(OUTPUT, &data)).is_err() {
                return;
            }
            continue;
        }
        if let Some(status) = finished {
            let _ = stream.write_all(&encode(EXIT, &status.to_be_bytes()));
            return;
        }
        // Woken by new output; the timeout only bounds noticing `stop`.
        super::session::wait_for_change(seen, Duration::from_millis(500));
    }
}

/// Starts a session at the desk and opens its window. Private to this
/// computer until it is made public.
pub(crate) fn new_desk_session() -> Result<String, String> {
    new_session_for(DESK_OWNER)
}

/// [`new_desk_session`] owned by `owner`: a phone's id makes it that phone's
/// too (Hand off starts one to carry on in).
pub(crate) fn new_session_for(owner: &str) -> Result<String, String> {
    let id = start_session(owner, None)?;
    open_on_desktop(&id);
    Ok(id)
}

/// [`new_desk_session`] in `folder` (`~/api`, `/srv`), which must be an
/// existing readable directory.
pub(crate) fn new_desk_session_in(folder: &str) -> Result<String, String> {
    let id = start_session(DESK_OWNER, Some(folder))?;
    open_on_desktop(&id);
    Ok(id)
}

/// Starts a session, in `folder` when there is one, and opens no window for it.
pub(crate) fn start_session(owner: &str, folder: Option<&str>) -> Result<String, String> {
    let cwd = match folder {
        Some(folder) => {
            let home = dirs::home_dir().ok_or("No home folder")?;
            let cwd = super::registry::resolve_cwd(folder, &home);
            Some(cwd.ok_or("That folder is not available")?)
        }
        None => None,
    };
    super::remote::prepare(false);
    let info = super::registry::registry()
        .lock()
        .map_err(|_| "terminal registry lock poisoned".to_string())?
        .create_in(None, 24, 80, owner, cwd.as_deref(), None)?;
    Ok(info.id)
}

/// The registry owner of sessions started at this computer.
pub(crate) const DESK_OWNER: &str = "desk";

/// Opens a window on this desktop showing session `id`. Trying terminals
/// waits on each (a failed one exits at once), so it runs off the caller's
/// thread, which is often the UI's.
pub(crate) fn open_on_desktop(id: &str) {
    let id = id.to_string();
    let _ = thread::Builder::new()
        .name("desklink-terminal-open".into())
        .spawn(move || open_blocking(&id));
}

fn open_blocking(id: &str) {
    let exe = system::helper().to_string_lossy().into_owned();
    let title = "DeskLink terminal";
    let client = super::host::attach_client(&exe, id);
    let in_flatpak = super::host::in_flatpak();
    let attempts = terminal_attempts(&client, title, std::env::var("TERMINAL").ok().as_deref());
    for (program, args) in attempts {
        // Inside a Flatpak the terminal app is the host's. `flatpak-spawn`
        // itself always starts, so a missing host program shows up as a quick
        // failing exit instead of a spawn error.
        let mut command = if in_flatpak {
            let mut command = std::process::Command::new("flatpak-spawn");
            command.args(["--host", &program]).args(&args);
            command
        } else {
            system::window_command(&program, &args)
        };
        if let Ok(mut child) = command
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
        {
            // A program that starts and at once exits with an error did not
            // open a window (a broken `$TERMINAL`, a missing host program in
            // a Flatpak, a terminal that cannot reach its server): try the
            // next one. Exiting cleanly is a launcher that handed over.
            if exits_with_error_soon(&mut child, STARTED_WITHIN) {
                continue;
            }
            let _ = std::thread::Builder::new()
                .name("desklink-terminal-window".into())
                .spawn(move || {
                    let _ = child.wait();
                });
            return;
        }
    }
    eprintln!("[DeskLink] No terminal app found to show the shared session on the desktop");
    crate::device_links::webrtc::capture::notify(
        crate::device_links::daemon::DaemonEvent::DeskNotice {
            message: "No terminal app found. Install one".into(),
        },
    );
}

/// Whether some terminal app is installed to show a session in (always `true` in a Flatpak,
/// where the host's cannot be listed).
pub(crate) fn terminal_app_available() -> bool {
    if super::host::in_flatpak() {
        return true;
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    let found =
        |program: &str| system::find_program(std::ffi::OsStr::new(program), &path).is_some();
    TERMINALS.iter().any(|(program, _)| found(program))
        || std::env::var("TERMINAL").is_ok_and(|program| !program.is_empty() && found(&program))
}

/// The commands to try, in order, to show the session in a window: the
/// user's `$TERMINAL` first (as `terminal -e command`, the common convention),
/// then [`TERMINALS`]. Each is `(program, arguments)` with `client` last.
fn terminal_attempts(
    client: &[String],
    title: &str,
    preferred: Option<&str>,
) -> Vec<(String, Vec<String>)> {
    let mut attempts = Vec::new();
    if let Some(program) = preferred.filter(|name| {
        // A bare program name only: `$TERMINAL` is never run through a shell.
        !name.is_empty() && !name.contains(char::is_whitespace) && !name.contains('/')
    }) {
        if !TERMINALS.iter().any(|(known, _)| *known == program) {
            attempts.push((
                program.to_string(),
                ["-e".to_string()]
                    .into_iter()
                    .chain(client.iter().cloned())
                    .collect(),
            ));
        }
    }
    for &(program, before) in TERMINALS {
        let mut args: Vec<String> = before
            .iter()
            .map(|arg| arg.replace("{title}", title))
            .collect();
        args.extend(client.iter().cloned());
        let entry = (program.to_string(), args);
        // The user's own choice, when it is one we know, goes first.
        if preferred == Some(program) {
            attempts.insert(0, entry);
        } else {
            attempts.push(entry);
        }
    }
    attempts
}

/// How long a terminal has to stay up (or exit cleanly) to count as opened.
const STARTED_WITHIN: Duration = Duration::from_millis(800);

/// Waits up to `within` for `child`; `true` when it exited with a failure in
/// that time. Still running, or exited successfully, is `false`.
fn exits_with_error_soon(child: &mut std::process::Child, within: Duration) -> bool {
    let deadline = std::time::Instant::now() + within;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return !status.success(),
            Ok(None) if std::time::Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(25));
            }
            _ => return false,
        }
    }
}

/// The terminal programs found on `PATH` (for the system check).
pub(crate) fn installed_terminals() -> std::collections::BTreeSet<String> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    TERMINALS
        .iter()
        .map(|(program, _)| *program)
        .filter(|program| system::find_program(std::ffi::OsStr::new(program), &path).is_some())
        .map(str::to_string)
        .collect()
}

// ---- client (`desklink --attach-terminal <id>`, inside the desk window) -----

/// Joins session `id` through the private socket: its output and end come out ([`read_frame`]), keys and sizes go in
/// ([`encode`]). Starts the terminal host when none answers.
pub(crate) fn attach(id: &str, rows: u16, cols: u16, embedded: bool) -> Result<UnixStream, String> {
    let path = socket_path().ok_or("DeskLink is not running.")?;
    // No host answering: start one (it holds terminals while it runs).
    if UnixStream::connect(&path).is_err() {
        let _ = super::hostd::spawn_detached();
        for _ in 0..40 {
            if UnixStream::connect(&path).is_ok() {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
    }
    // A socket that is not ours (or a link to one) is not a DeskLink to type into.
    if !owned_by_us(&path) {
        return Err("DeskLink is not running.".into());
    }
    let mut stream =
        UnixStream::connect(path).map_err(|error| format!("DeskLink is not running ({error})."))?;
    let embedded = if embedded { " embedded" } else { "" };
    stream
        .write_all(format!("ATTACH {id} {rows} {cols}{embedded}\n").as_bytes())
        .map_err(|error| format!("DeskLink is not running ({error})."))?;
    Ok(stream)
}

/// Runs the desk client until the session ends or the window closes.
pub(crate) fn run_client(id: &str, embedded: bool) -> i32 {
    system::take_console();
    let (rows, cols) = system::window_size();
    let mut stream = match attach(id, rows, cols, embedded) {
        Ok(stream) => stream,
        Err(reason) => {
            eprintln!("{reason}");
            return 1;
        }
    };
    let raw = system::RawMode::enable();
    // Before the threads below exist: on Linux they inherit the signal mask.
    let sizes = system::SizeChanges::watch();

    // Keyboard → session, and window size changes (on SIGWINCH, without a
    // handler: the resize thread waits for the signal itself, and looks
    // every few seconds anyway in case another thread took it).
    let mut writer = match stream.try_clone() {
        Ok(writer) => writer,
        Err(_) => return 1,
    };
    let _ = std::thread::Builder::new()
        .name("desk-in".into())
        .spawn(move || {
            let mut keys = system::Keys::new();
            while let Ok(bytes) = keys.read() {
                if bytes.is_empty() || writer.write_all(&encode(INPUT, &bytes)).is_err() {
                    break;
                }
            }
        });
    if let Ok(mut resizer) = stream.try_clone() {
        let _ = std::thread::Builder::new()
            .name("desk-size".into())
            .spawn(move || {
                let mut last = system::window_size();
                loop {
                    sizes.wait();
                    let now = system::window_size();
                    if now != last {
                        last = now;
                        if resizer
                            .write_all(&encode(RESIZE, &size_bytes(now)))
                            .is_err()
                        {
                            break;
                        }
                    }
                }
            });
    }

    // Session → screen.
    let mut stdout = std::io::stdout();
    let status = loop {
        match read_frame(&mut stream) {
            Ok((OUTPUT, bytes)) => {
                let _ = stdout.write_all(&bytes);
                let _ = stdout.flush();
            }
            Ok((EXIT, payload)) if payload.len() == 4 => {
                break u32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]) as i32;
            }
            Ok(_) => {}
            Err(_) => break 0,
        }
    };
    drop(raw);
    println!("\r\n[DeskLink terminal session ended]");
    status
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_grid_made_narrower_through_an_emoji_can_still_be_erased() {
        let mut parser = vt100::Parser::new(3, 6, 10);
        // The emoji is in the fourth and fifth of six columns, on both screens; then half a colour.
        parser.process("abc😀\x1b[?1049habc😀\x1b[3".as_bytes());
        super::resize_screen(&mut parser, 3, 4);
        assert_eq!(parser.screen().size(), (3, 4));
        assert_eq!(parser.screen().contents(), "abc");
        assert_eq!(parser.screen().cursor_position(), (0, 3));
        parser.process(b"1m\x1b[2;1Hx\x1b[1;1H\x1b[K");
        assert_eq!(parser.screen().contents(), "\nx", "the colour is whole");
        assert_eq!(parser.screen().fgcolor(), vt100::Color::Idx(1));
        parser.process(b"\x1b[?1049l");
        assert_eq!(parser.screen().contents(), "abc");
        parser.process(b"\x1b[1;1H\x1b[K");
        assert_eq!(parser.screen().contents(), "");
        // A character that still fits stays.
        parser.process("\x1b[1;1Ha😀".as_bytes());
        super::resize_screen(&mut parser, 3, 3);
        assert_eq!(parser.screen().contents(), "a😀");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn every_terminal_gets_the_attach_command_last_and_a_titled_window() {
        let client: Vec<String> = ["/usr/bin/desklink", "--attach-terminal", "7"]
            .map(String::from)
            .to_vec();
        let attempts = super::terminal_attempts(&client, "DeskLink terminal", None);
        assert_eq!(attempts.len(), super::TERMINALS.len());
        for (program, args) in &attempts {
            assert!(args.ends_with(&client), "{program}: {args:?}");
            assert!(!args.iter().any(|arg| arg.contains("{title}")), "{program}");
        }
        // The terminals the common desktops ship are all there.
        for program in [
            "kgx",
            "konsole",
            "xfce4-terminal",
            "mate-terminal",
            "x-terminal-emulator",
            "foot",
            "alacritty",
            "kitty",
            "xterm",
        ] {
            assert!(
                attempts.iter().any(|(name, _)| name == program),
                "{program}"
            );
        }
        let xfce = attempts
            .iter()
            .find(|(name, _)| name == "xfce4-terminal")
            .unwrap();
        assert_eq!(xfce.1[..3], ["--title", "DeskLink terminal", "-x"]);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_original_terminals_keep_their_order_and_gnome_still_starts_with_kgx() {
        let client = vec!["desklink".to_string()];
        let order: Vec<String> = super::terminal_attempts(&client, "t", None)
            .into_iter()
            .map(|(program, _)| program)
            .collect();
        let at = |name: &str| order.iter().position(|p| p == name).unwrap();
        let original = [
            "kgx",
            "ptyxis",
            "gnome-terminal",
            "konsole",
            "xdg-terminal-exec",
            "kitty",
            "xterm",
        ];
        for pair in original.windows(2) {
            assert!(at(pair[0]) < at(pair[1]), "{pair:?}");
        }
        assert_eq!(&order[..5], &original[..5]);
        // Shells' one-string `-e` terminals are not in the list.
        for left_out in ["tilix", "termite", "deepin-terminal"] {
            assert!(!order.iter().any(|p| p == left_out), "{left_out}");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn cosmic_and_ghostty_run_the_attach_command_after_dash_e() {
        let client = vec!["desklink".to_string(), "--attach-terminal".to_string()];
        let attempts = super::terminal_attempts(&client, "t", None);
        for name in ["cosmic-term", "ghostty"] {
            let (_, args) = attempts.iter().find(|(p, _)| p == name).expect(name);
            assert_eq!(args, &["-e", "desklink", "--attach-terminal"], "{name}");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_terminal_that_exits_with_an_error_at_once_counts_as_failed() {
        let start = |script: &str| {
            std::process::Command::new("sh")
                .args(["-c", script])
                .spawn()
                .unwrap()
        };
        let within = std::time::Duration::from_millis(800);
        assert!(super::exits_with_error_soon(&mut start("exit 3"), within));
        assert!(!super::exits_with_error_soon(&mut start("exit 0"), within));
        let mut running = start("sleep 5");
        assert!(!super::exits_with_error_soon(
            &mut running,
            std::time::Duration::from_millis(100)
        ));
        let _ = running.kill();
        let _ = running.wait();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_users_terminal_is_tried_first_and_never_through_a_shell() {
        let client = vec!["desklink".to_string(), "--attach-terminal".to_string()];
        let first = |preferred| {
            super::terminal_attempts(&client, "t", preferred)
                .into_iter()
                .next()
                .map(|(program, _)| program)
        };
        assert_eq!(first(Some("foot")).as_deref(), Some("foot"));
        assert_eq!(first(Some("wezterm")).as_deref(), Some("wezterm"));
        assert_eq!(first(Some("someterm")).as_deref(), Some("someterm"));
        assert_eq!(first(None).as_deref(), Some("kgx"));
        for hostile in ["", "rm -rf ~", "/tmp/x", "a b"] {
            assert_eq!(first(Some(hostile)).as_deref(), Some("kgx"), "{hostile:?}");
        }
        let unknown = super::terminal_attempts(&client, "t", Some("someterm"));
        assert_eq!(unknown[0].1[0], "-e");
    }

    use super::*;

    /// A program not reading for longer than the old 2 s give-up still gets
    /// every chunk of a paste, in order; a session that ended stops the wait.
    #[test]
    fn a_full_input_queue_is_waited_out_never_dropped() {
        let mut attempts = 0;
        // Full for about 2.5 s, then the program reads again.
        assert!(keep_writing(
            || {
                attempts += 1;
                if attempts > 250 {
                    Ok(())
                } else {
                    Err("full".into())
                }
            },
            || true,
        ));
        assert_eq!(attempts, 251, "the chunk was kept until it was taken");
        assert!(!keep_writing(|| Err("full".into()), || false));
    }

    #[test]
    fn the_socket_is_never_under_a_shared_directory() {
        assert!(socket_path().is_some(), "a runtime or cache directory");
        let source = &crate::source_scan::production(include_str!("desk.rs"));
        assert!(
            !source.contains("temp_dir()"),
            "no fallback to a world-writable directory"
        );
    }

    #[cfg(unix)]
    #[test]
    fn only_a_real_entry_of_ours_is_trusted() {
        let dir =
            std::env::temp_dir().join(format!("desklink-own-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(owned_by_us(&dir));
        let link = dir.join("link");
        std::os::unix::fs::symlink(&dir, &link).unwrap();
        assert!(!owned_by_us(&link), "a link is not the entry itself");
        assert!(!owned_by_us(&dir.join("missing")));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn clients_are_capped_and_the_slot_comes_back() {
        // Its own count: the tests beside this one connect through the real one.
        static CLIENTS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let held: Vec<_> = (0..MAX_CLIENTS)
            .map(|_| ClientSlot::claim_of(&CLIENTS).expect("free"))
            .collect();
        assert!(ClientSlot::claim_of(&CLIENTS).is_none(), "the cap is firm");
        assert!(
            ClientSlot::claim_of(&CLIENTS).is_none(),
            "and a refusal does not leak a count"
        );
        drop(held);
        assert!(
            ClientSlot::claim_of(&CLIENTS).is_some(),
            "free again once they end"
        );
    }

    /// A quiet shell never makes the pump write, so only a stop flag ends it:
    /// the window count must fall when the desk window closes.
    #[test]
    fn closing_the_window_of_a_quiet_session_ends_the_attachment() {
        let mut command = portable_pty::CommandBuilder::new(system::TEST_SHELL);
        command.args(["-c", "sleep 30"]);
        let info = super::super::registry::registry()
            .lock()
            .unwrap()
            .create(Some(command), 24, 80, "desk-test")
            .expect("quiet session");
        let session = super::super::registry::registry()
            .lock()
            .unwrap()
            .get(&info.id)
            .unwrap();
        let (mut client, server) = UnixStream::pair().unwrap();
        let served = std::thread::spawn(move || serve(server, super::super::hostd::process_host()));
        client
            .write_all(format!("ATTACH {} 30 100\n", info.id).as_bytes())
            .unwrap();
        let until = std::time::Instant::now() + Duration::from_secs(5);
        while !session.desk_sets_size() && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(session.desk_sets_size(), "the window attached");
        drop(client);
        let until = std::time::Instant::now() + Duration::from_secs(3);
        while !served.is_finished() && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(served.is_finished(), "serve must return on a quiet session");
        assert!(!session.desk_sets_size(), "the desk window count falls");
    }

    /// The phone that made a session keeps its size when the desk window opens
    /// for it; the first thing typed at the desk takes the size back.
    #[test]
    fn a_window_opening_over_a_phones_claim_leaves_its_size_until_typed_in() {
        let mut command = portable_pty::CommandBuilder::new(system::TEST_SHELL);
        command.args(["-c", "sleep 30"]);
        let info = super::super::registry::registry()
            .lock()
            .unwrap()
            .create(Some(command), 24, 80, "desk-test")
            .expect("quiet session");
        let session = super::super::registry::registry()
            .lock()
            .unwrap()
            .get(&info.id)
            .unwrap();
        session.claim_for_phone("phone-1", 30, 50).unwrap();
        let (mut client, server) = UnixStream::pair().unwrap();
        let served = std::thread::spawn(move || serve(server, super::super::hostd::process_host()));
        client
            .write_all(format!("ATTACH {} 40 120\n", info.id).as_bytes())
            .unwrap();
        let until = std::time::Instant::now() + Duration::from_secs(5);
        while !session.has_desk_window() && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(session.has_desk_window());
        assert_eq!(session.size(), (30, 50), "the window did not squeeze it");
        assert!(!session.desk_sets_size() && session.phone_sets_size());
        // The window is told, before anything drawn for that size.
        assert_eq!(read_frame(&mut client).unwrap(), (SIZE, vec![0, 30, 0, 50]));

        client.write_all(&encode(INPUT, b"x")).unwrap();
        let until = std::time::Instant::now() + Duration::from_secs(5);
        while session.phone_sets_size() && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(session.size(), (40, 120), "typing at the desk took it back");
        while read_frame(&mut client).unwrap() != (SIZE, vec![0, 40, 0, 120]) {}
        assert!(session.desk_sets_size());
        drop(client);
        let _ = served.join();
        assert!(!session.has_desk_window());
    }

    /// Waits up to five seconds for `done`.
    fn eventually(done: impl Fn() -> bool) -> bool {
        let until = std::time::Instant::now() + Duration::from_secs(5);
        while !done() && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        done()
    }

    fn quiet_session() -> (String, Arc<PtySession>) {
        let mut command = portable_pty::CommandBuilder::new(system::TEST_SHELL);
        command.args(["-c", "sleep 30"]);
        let info = super::super::registry::registry()
            .lock()
            .unwrap()
            .create(Some(command), 24, 80, "desk-test")
            .expect("quiet session");
        let session = super::super::registry::registry()
            .lock()
            .unwrap()
            .get(&info.id)
            .unwrap();
        (info.id, session)
    }

    /// Hiding the DeskLink window (another page, the tray) ends its client;
    /// showing it again attaches anew. Neither is the person acting at the
    /// desk, so the phone's claim and its size survive both.
    #[test]
    fn a_phones_claim_survives_the_desk_window_closing_and_opening_again() {
        let (id, session) = quiet_session();
        session.claim_for_phone("phone-1", 30, 50).unwrap();
        for _ in 0..2 {
            let (mut client, server) = UnixStream::pair().unwrap();
            let served =
                std::thread::spawn(move || serve(server, super::super::hostd::process_host()));
            client
                .write_all(format!("ATTACH {id} 40 120\n").as_bytes())
                .unwrap();
            assert!(eventually(|| session.has_desk_window()));
            assert_eq!(session.size(), (30, 50), "showing it took nothing");
            drop(client);
            let _ = served.join();
            assert!(!session.has_desk_window());
            assert!(session.phone_sets_size(), "hiding it took nothing");
        }
        session.release_phone_claim("phone-1");
        super::super::registry::registry()
            .lock()
            .unwrap()
            .close(&id);
    }

    /// The DeskLink window's own terminal: its layout resizes and VTE's own
    /// input (focus reports, answers to queries) leave the phone's claim; the
    /// person typing there (`desk_acted`) takes it back.
    #[test]
    fn the_embedded_terminal_takes_the_size_only_when_the_person_acts() {
        let (id, session) = quiet_session();
        session.claim_for_phone("phone-1", 30, 50).unwrap();
        let (mut client, server) = UnixStream::pair().unwrap();
        let served = std::thread::spawn(move || serve(server, super::super::hostd::process_host()));
        client
            .write_all(format!("ATTACH {id} 40 120 embedded\n").as_bytes())
            .unwrap();
        assert!(eventually(|| session.has_desk_window()));
        client.write_all(&encode(INPUT, b"\x1b[I")).unwrap();
        let mut payload = 41u16.to_be_bytes().to_vec();
        payload.extend_from_slice(&121u16.to_be_bytes());
        client.write_all(&encode(RESIZE, &payload)).unwrap();
        client.write_all(&encode(INPUT, b"\x1b[O")).unwrap();
        // The frames are handled in order; once this one is in, all are.
        std::thread::sleep(Duration::from_millis(300));
        assert!(session.phone_sets_size(), "neither layout nor VTE acted");
        assert_eq!(session.size(), (30, 50));
        desk_acted(&id, 41, 121);
        assert!(!session.phone_sets_size());
        assert_eq!(session.size(), (41, 121), "typing there took it back");
        drop(client);
        let _ = served.join();
        super::super::registry::registry()
            .lock()
            .unwrap()
            .close(&id);
    }

    #[test]
    fn the_attach_command_line_is_strict() {
        let args = |list: &[&str]| list.iter().map(|arg| arg.to_string()).collect::<Vec<_>>();
        assert_eq!(
            attach_args(&args(&["desklink", "--attach-terminal", "7"])),
            Some(("7", false))
        );
        assert_eq!(
            attach_args(&args(&["desklink", "--attach-terminal", "7", "--embedded"])),
            Some(("7", true))
        );
        assert_eq!(
            attach_args(&args(&["desklink", "--attach-terminal", "7", "x"])),
            None
        );
        assert_eq!(attach_args(&args(&["desklink", "--attach-terminal"])), None);
        assert_eq!(attach_args(&args(&["desklink", "--check", "7"])), None);
    }

    /// The desk taking the size back is one step: whoever sees the phone's
    /// claim gone sees the desk's size already in place. (The claim used to be
    /// cleared first and the PTY resized after, so a reader that waited for
    /// the release and then read the size could catch the old one.)
    #[test]
    fn the_claim_is_never_seen_released_before_the_size_is_back() {
        let mut command = portable_pty::CommandBuilder::new(system::TEST_SHELL);
        command.args(["-c", "sleep 30"]);
        let info = super::super::registry::registry()
            .lock()
            .unwrap()
            .create(Some(command), 24, 80, "desk-test")
            .expect("quiet session");
        let session = super::super::registry::registry()
            .lock()
            .unwrap()
            .get(&info.id)
            .unwrap();
        for round in 0..300 {
            session.claim_for_phone("phone-1", 30, 50).unwrap();
            assert_eq!(session.size(), (30, 50));
            // The watcher spins on the claim before the desk acts, so it is
            // always watching when the claim goes.
            let spinning = Arc::new(AtomicBool::new(false));
            let watcher = {
                let session = Arc::clone(&session);
                let spinning = Arc::clone(&spinning);
                std::thread::spawn(move || {
                    assert!(session.phone_sets_size(), "the claim is held");
                    spinning.store(true, Ordering::Release);
                    while session.phone_sets_size() {
                        std::thread::yield_now();
                    }
                    session.size()
                })
            };
            while !spinning.load(Ordering::Acquire) {
                std::thread::yield_now();
            }
            session.desk_window_size(40, 120, true);
            assert_eq!(
                watcher.join().unwrap(),
                (40, 120),
                "round {round}: the claim was seen released with the device's size"
            );
        }
    }

    #[test]
    fn an_attach_line_that_never_ends_is_cut_not_buffered() {
        let (client, server) = UnixStream::pair().unwrap();
        let writer = std::thread::spawn(move || {
            let mut client = client;
            // Far more than the line bound, and no newline.
            let _ = client.write_all(&[b'A'; 64 * 1024]);
            client
        });
        let result = serve(server, super::super::hostd::process_host());
        assert!(
            result.is_err(),
            "a line past its bound is a malformed request"
        );
        let _ = writer.join();
    }

    #[test]
    fn attach_requests_are_strictly_parsed() {
        assert_eq!(
            parse_attach("ATTACH abc-1 40 120\n"),
            Some(("abc-1".into(), 40, 120, false))
        );
        assert_eq!(
            parse_attach("ATTACH abc 0 5000"),
            Some(("abc".into(), 1, 1000, false))
        );
        assert_eq!(
            parse_attach("ATTACH abc 40 120 embedded\n"),
            Some(("abc".into(), 40, 120, true))
        );
        assert_eq!(parse_attach("ATTACH abc 40 120 embedded extra"), None);
        assert_eq!(parse_attach("ATTACH ../x 40 120"), None);
        assert_eq!(parse_attach("ATTACH abc 40"), None);
        assert_eq!(parse_attach("ATTACH abc 40 120 extra"), None);
        assert_eq!(parse_attach("DETACH abc 40 120"), None);
    }

    #[test]
    fn frames_round_trip_and_oversized_frames_are_refused() {
        let frame = encode(INPUT, b"ls\r");
        assert_eq!(
            read_frame(&mut frame.as_slice()).unwrap(),
            (INPUT, b"ls\r".to_vec())
        );
        let mut huge = vec![OUTPUT];
        huge.extend_from_slice(&(MAX_FRAME as u32 + 1).to_be_bytes());
        assert!(read_frame(&mut huge.as_slice()).is_err());
    }
}
