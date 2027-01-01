//! One shared terminal open in the window: joined like a terminal window is, its screen kept here, drawn by the window.
//!
//! The window is told once that there is something new (`{"terminal": id}`) and then asks for it ([`Live::frame`]), so a
//! program that never stops writing cannot pile up work there.

use std::io::Write;
use std::net::Shutdown;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use vt100::Screen;

use super::frame::Drawn;
use super::keys::{self, Key, Mouse};
use super::sys::UnixStream;
use crate::device_links::pty::desk::{self, encode, read_frame};
use crate::device_links::pty::registry::registry;
use crate::present::terminals::{ended, Ended};

/// Lines kept above the screen.
const HISTORY: usize = 5_000;
/// Output is drawn once it pauses, or at the latest after this long: a screen half written is not shown.
const PAUSE: Duration = Duration::from_millis(5);
const AT_MOST: Duration = Duration::from_millis(30);
/// A program that says it is in the middle of a screen (`CSI ? 2026 h`) is waited for, but not for ever.
const FRAME_AT_MOST: Duration = Duration::from_millis(150);

/// How long a terminal that is left may take to pass on what was typed last.
const LAST_WORDS: Duration = Duration::from_millis(100);

/// Says that terminal `id` has something new to draw.
type Tell = Arc<dyn Fn(&str) + Send + Sync>;

/// What the screen model leaves to the terminal around it.
#[derive(Default)]
struct Around {
    /// In the middle of a screen.
    writing: bool,
    /// Answers owed to the program.
    replies: Vec<u8>,
    /// `CSI n SP q`: 0 to 2 a block, 3 and 4 a line under, 5 and 6 a bar.
    cursor: u16,
}

impl vt100::Callbacks for Around {
    fn unhandled_csi(
        &mut self,
        screen: &mut Screen,
        i1: Option<u8>,
        _: Option<u8>,
        params: &[&[u16]],
        c: char,
    ) {
        let first = params.first().and_then(|param| param.first()).copied();
        match (i1, c) {
            (Some(b'?'), 'h' | 'l') if params.iter().any(|param| *param == [2026]) => {
                self.writing = c == 'h';
            }
            (Some(b' '), 'q') => self.cursor = first.unwrap_or(0),
            // "What are you?" and "where is the cursor?".
            (None, 'c') => self.replies.extend_from_slice(b"\x1b[?62;22c"),
            (None, 'n') if first == Some(5) => self.replies.extend_from_slice(b"\x1b[0n"),
            (None, 'n') if first == Some(6) => {
                let (row, col) = screen.cursor_position();
                self.replies
                    .extend_from_slice(format!("\x1b[{};{}R", row + 1, col + 1).as_bytes());
            }
            _ => {}
        }
    }
}

struct Shown {
    parser: vt100::Parser<Around>,
    drawn: Drawn,
    ended: Option<Ended>,
}

/// What waits for the terminal's writer, in the order it was done.
enum Out {
    Frame(Vec<u8>),
    /// The person did something here: the size (rows, columns) is the window's again.
    Acted((u16, u16)),
    /// The terminal was left.
    End,
}

pub(super) struct Live {
    id: String,
    /// None: it could not be joined.
    stream: Option<UnixStream>,
    out: Sender<Out>,
    /// Closed once the writer has ended.
    writing: Receiver<()>,
    shown: Arc<Mutex<Shown>>,
    /// The window knows of something new and has not asked yet.
    told: Arc<AtomicBool>,
    /// Rows and columns the window has room for.
    room: (u16, u16),
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Live {
    pub(super) fn open(id: &str, rows: u16, cols: u16, tell: Tell) -> Self {
        let room = (rows.clamp(1, 1000), cols.clamp(1, 1000));
        let told = Arc::new(AtomicBool::new(false));
        let shown = Arc::new(Mutex::new(Shown {
            parser: vt100::Parser::new_with_callbacks(room.0, room.1, HISTORY, Around::default()),
            drawn: Drawn::default(),
            ended: None,
        }));
        let (out, waiting) = channel();
        let (writes, writing) = channel();
        let joined = desk::attach(id, room.0, room.1, true)
            .and_then(|stream| {
                let reader = stream.try_clone().map_err(|error| error.to_string())?;
                let writer = stream.try_clone().map_err(|error| error.to_string())?;
                start_writer(id, writer, waiting, writes)?;
                start(id, reader, out.clone(), &shown, &told, tell)?;
                Ok(stream)
            })
            .inspect_err(|reason| {
                eprintln!("[Terminal] Could not open one here: {reason}");
                lock(&shown).ended = Some(Ended::CouldNotStart);
            });
        Self {
            id: id.into(),
            stream: joined.ok(),
            out,
            writing,
            shown,
            told,
            room,
        }
    }

    fn send(&self, kind: u8, payload: &[u8]) {
        // Nobody takes it once the terminal has ended, which its reader says.
        let _ = self.out.send(Out::Frame(encode(kind, payload)));
    }

    /// Something the person did: it goes to the program, the screen is at its end again, and the size is the window's.
    fn act(&self, bytes: impl FnOnce(&Screen) -> Option<Vec<u8>>) -> bool {
        let bytes = {
            let mut shown = lock(&self.shown);
            let Some(bytes) = bytes(shown.parser.screen()) else {
                return false;
            };
            shown.parser.screen_mut().set_scrollback(0);
            bytes
        };
        let _ = self.out.send(Out::Acted(self.room));
        if !bytes.is_empty() {
            // Long pastes go in frames the host takes.
            for part in bytes.chunks(64 * 1024) {
                self.send(desk::INPUT, part);
            }
        }
        true
    }

    pub(super) fn type_in(&self, text: &str) {
        self.act(|_| Some(text.as_bytes().to_vec()));
    }

    pub(super) fn key(&self, key: &Key) -> bool {
        self.act(|screen| key.bytes(screen))
    }

    /// Pastes, or says what to ask first.
    pub(super) fn paste(&self, text: &str, sure: bool) -> Option<Value> {
        if !sure {
            let asked = keys::before_paste(text, lock(&self.shown).parser.screen());
            if asked.is_some() {
                return asked;
            }
        }
        self.act(|screen| Some(keys::paste(text, screen)));
        None
    }

    /// Whether the program took it; else the mouse is the window's own (choosing words, going back).
    pub(super) fn mouse(&self, mouse: &Mouse) -> bool {
        let bytes = mouse.bytes(lock(&self.shown).parser.screen());
        // A pointer passing over is not the person taking the size back.
        if let Some(bytes) = bytes.as_ref().filter(|bytes| !bytes.is_empty()) {
            self.send(desk::INPUT, bytes);
        }
        bytes.is_some()
    }

    /// The room in the window is another one.
    pub(super) fn resize(&mut self, rows: u16, cols: u16) {
        self.room = (rows.clamp(1, 1000), cols.clamp(1, 1000));
        self.send(desk::RESIZE, &desk::size_bytes(self.room));
    }

    /// The person wants the size to be this window's again.
    pub(super) fn take_size(&self) {
        desk::desk_acted(&self.id, self.room.0, self.room.1);
    }

    /// Goes `lines` back into what scrolled away, or (negative) towards the end.
    pub(super) fn scroll(&self, lines: i32) {
        let mut shown = lock(&self.shown);
        let screen = shown.parser.screen_mut();
        let at = screen.scrollback() as i64 + i64::from(lines);
        screen.set_scrollback(usize::try_from(at).unwrap_or(0));
    }

    /// The words from one cell to another, that one included. A line is counted from the oldest one kept.
    pub(super) fn words(&self, from: (usize, u16), to: (usize, u16)) -> String {
        words(lock(&self.shown).parser.screen_mut(), from, to)
    }

    /// What is new since the last one; `all` when the window has nothing yet.
    pub(super) fn frame(&self, all: bool) -> Value {
        self.told.store(false, Ordering::Release);
        let mut shown = lock(&self.shown);
        let (at, above) = scrolled(shown.parser.screen_mut());
        let Shown {
            parser,
            drawn,
            ended,
        } = &mut *shown;
        if all {
            *drawn = Drawn::default();
        }
        let screen = parser.screen();
        let (row, col) = screen.cursor_position();
        json!({
            "rows": screen.size().0,
            "cols": screen.size().1,
            "changed": drawn.changed(screen),
            "cursor": (at == 0 && !screen.hide_cursor() && ended.is_none()).then(|| json!([row, col, match parser.callbacks().cursor {
                3 | 4 => "under",
                5 | 6 => "bar",
                _ => "block",
            }])),
            "back": at,
            "above": above,
            "ended": ended.as_ref().map(|why| {
                let (title, words) = why.words();
                json!({ "title": title, "words": words })
            }),
        })
    }

    /// The text on the screen, for a screen reader.
    pub(super) fn text(&self) -> String {
        lock(&self.shown).parser.screen().contents()
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        let _ = self.out.send(Out::End);
        if let Some(stream) = &self.stream {
            // Normally at once; a program too busy to read a long paste is not waited for.
            let _ = self.writing.recv_timeout(LAST_WORDS);
            let _ = stream.shutdown(Shutdown::Both);
        }
    }
}

/// How far back the screen is, and how many lines there are above its end.
fn scrolled(screen: &mut Screen) -> (usize, usize) {
    let at = screen.scrollback();
    screen.set_scrollback(usize::MAX);
    let above = screen.scrollback();
    screen.set_scrollback(at);
    (at, above)
}

fn words(screen: &mut Screen, from: (usize, u16), to: (usize, u16)) -> String {
    let (at, above) = scrolled(screen);
    let (rows, cols) = screen.size();
    let last = (above + usize::from(rows) - 1).min(to.0);
    let mut out = String::new();
    for line in from.0..=last {
        screen.set_scrollback(above.saturating_sub(line));
        // The cast holds: what is not above is on the screen.
        let row = line.saturating_sub(above) as u16;
        let start = if line == from.0 { from.1.min(cols) } else { 0 };
        let end = if line == to.0 {
            (to.1 + 1).min(cols)
        } else {
            cols
        };
        out.push_str(&screen.contents_between(row, start, row, end));
        // A line that went on in the next row is one line.
        if line < last && !screen.row_wrapped(row) {
            out.truncate(out.trim_end_matches(' ').len());
            out.push('\n');
        }
    }
    screen.set_scrollback(at);
    out.truncate(out.trim_end_matches(' ').len());
    out
}

/// One thread writes: a program that does not read what it is given keeps that thread waiting, not the window. `writes`
/// is closed with it.
fn start_writer(
    id: &str,
    mut stream: UnixStream,
    waiting: Receiver<Out>,
    writes: Sender<()>,
) -> Result<(), String> {
    let id = id.to_string();
    std::thread::Builder::new()
        .name("terminal-write".into())
        .spawn(move || {
            let _writes = writes;
            let acted = |(rows, cols): (u16, u16)| desk::desk_acted(&id, rows, cols);
            if write_out(&waiting, &mut stream, &acted).is_err() {
                // The reader then finds the end too, and says it.
                let _ = stream.shutdown(Shutdown::Both);
            }
        })
        .map(drop)
        .map_err(|error| error.to_string())
}

/// Writes what comes, in order, until the terminal is left.
fn write_out(
    waiting: &Receiver<Out>,
    stream: &mut impl Write,
    acted: &dyn Fn((u16, u16)),
) -> std::io::Result<()> {
    for next in waiting {
        match next {
            Out::Frame(frame) => stream.write_all(&frame)?,
            Out::Acted(room) => acted(room),
            Out::End => break,
        }
    }
    Ok(())
}

/// Two threads: one reads, so that the pauses between what it reads can be told by the other.
fn start(
    id: &str,
    mut reader: UnixStream,
    out: Sender<Out>,
    shown: &Arc<Mutex<Shown>>,
    told: &Arc<AtomicBool>,
    tell: Tell,
) -> Result<(), String> {
    let (sender, parts) = channel();
    let thread = |name: &str| std::thread::Builder::new().name(name.into());
    thread("terminal-read")
        .spawn(move || {
            while let Ok(part) = read_frame(&mut reader) {
                if sender.send(part).is_err() {
                    break;
                }
            }
        })
        .map_err(|error| error.to_string())?;
    let (id, shown, told) = (id.to_string(), Arc::clone(shown), Arc::clone(told));
    thread("terminal-screen")
        .spawn(move || {
            let told = || {
                if !told.swap(true, Ordering::AcqRel) {
                    tell(&id);
                }
            };
            let answer = |frame| {
                let _ = out.send(Out::Frame(frame));
            };
            // Should the screen model fail, the terminal is said to be disconnected instead of standing still.
            let status = crate::guard("terminal screen", None, || {
                follow(&parts, &shown, &answer, &told)
            });
            let info = registry()
                .lock()
                .ok()
                .and_then(|registry| registry.list().into_iter().find(|info| info.id == id));
            lock(&shown).ended = Some(match status {
                Some(status) => Ended::Finished(Some(status)),
                None => ended(info.as_ref()),
            });
            told();
        })
        .map(drop)
        .map_err(|error| error.to_string())
}

/// Takes what comes until the end, and calls `told` when there is something whole to draw. The exit status, if the
/// program ended.
fn follow(
    parts: &Receiver<(u8, Vec<u8>)>,
    shown: &Mutex<Shown>,
    answer: &dyn Fn(Vec<u8>),
    told: &dyn Fn(),
) -> Option<u32> {
    // Since when something waits to be drawn.
    let mut since: Option<Instant> = None;
    loop {
        let part = match since {
            None => parts.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some(since) => {
                let writing = lock(shown).parser.callbacks().writing;
                let (pause, most) = if writing {
                    (FRAME_AT_MOST, FRAME_AT_MOST)
                } else {
                    (PAUSE, AT_MOST)
                };
                parts.recv_timeout(pause.min(most.saturating_sub(since.elapsed())))
            }
        };
        match part {
            Ok((desk::OUTPUT, bytes)) => {
                let replies = {
                    let mut shown = lock(shown);
                    shown.parser.process(&bytes);
                    std::mem::take(&mut shown.parser.callbacks_mut().replies)
                };
                if !replies.is_empty() {
                    answer(encode(desk::INPUT, &replies));
                }
                since.get_or_insert_with(Instant::now);
            }
            // The room here, or a phone's own size when it holds that.
            Ok((desk::SIZE, size)) => {
                if let Some((rows, cols)) = desk::size_from(&size) {
                    desk::resize_screen(&mut lock(shown).parser, rows, cols);
                    since.get_or_insert_with(Instant::now);
                }
            }
            Ok((desk::EXIT, status)) => {
                return Some(status.try_into().map_or(0, u32::from_be_bytes));
            }
            Ok(_) => {}
            Err(RecvTimeoutError::Timeout) => {
                // One that never ends its screen is drawn as it is from here on.
                lock(shown).parser.callbacks_mut().writing = false;
                since = None;
                told();
            }
            Err(RecvTimeoutError::Disconnected) => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::sync::atomic::AtomicUsize;

    fn screen() -> Mutex<Shown> {
        Mutex::new(Shown {
            parser: vt100::Parser::new_with_callbacks(4, 20, 50, Around::default()),
            drawn: Drawn::default(),
            ended: None,
        })
    }

    #[test]
    fn a_screen_in_the_middle_is_not_shown_and_questions_are_answered() {
        let (sender, parts) = channel();
        let (shown, tells) = (screen(), AtomicUsize::new(0));
        let answers = RefCell::new(Vec::new());
        let status = std::thread::scope(|scope| {
            // The sender goes with it: a check that fails ends the test instead of leaving `follow` waiting for ever.
            let tells = &tells;
            scope.spawn(move || {
                let from = Instant::now();
                let say = |text: &str| {
                    sender
                        .send((desk::OUTPUT, text.as_bytes().to_vec()))
                        .unwrap()
                };
                say("\x1b[?2026hhalf");
                std::thread::sleep(Duration::from_millis(60));
                let told = tells.load(Ordering::SeqCst);
                // A computer so busy that the wait itself ran out may draw it as it is: nothing to check then.
                assert!(
                    told == 0 || from.elapsed() >= FRAME_AT_MOST,
                    "still being written"
                );
                say(" whole\x1b[?2026l\x1b[6n\x1b[c\x1b[5 q");
                while tells.load(Ordering::SeqCst) == told {
                    std::thread::sleep(Duration::from_millis(1));
                }
                sender.send((desk::EXIT, vec![0, 0, 0, 3])).unwrap();
            });
            follow(
                &parts,
                &shown,
                &|frame| answers.borrow_mut().extend(frame),
                &|| {
                    tells.fetch_add(1, Ordering::SeqCst);
                },
            )
        });
        assert_eq!(status, Some(3));
        assert!(tells.load(Ordering::SeqCst) >= 1);
        let shown = lock(&shown);
        assert_eq!(shown.parser.screen().contents(), "half whole");
        assert_eq!(shown.parser.callbacks().cursor, 5);
        assert_eq!(
            answers.into_inner(),
            encode(desk::INPUT, b"\x1b[1;11R\x1b[?62;22c")
        );
    }

    #[test]
    fn what_was_done_goes_out_in_order_until_the_terminal_is_left() {
        let (out, waiting) = channel();
        let (mut written, acted) = (Vec::new(), RefCell::new(Vec::new()));
        for next in [
            Out::Acted((24, 80)),
            Out::Frame(b"one ".to_vec()),
            Out::Frame(b"two".to_vec()),
            Out::End,
            Out::Frame(b"late".to_vec()),
        ] {
            out.send(next).unwrap();
        }
        write_out(&waiting, &mut written, &|room| {
            acted.borrow_mut().push(room)
        })
        .unwrap();
        assert_eq!(written, b"one two");
        assert_eq!(acted.into_inner(), [(24, 80)]);
    }

    #[test]
    fn words_are_copied_from_what_scrolled_away_too() {
        let mut parser = vt100::Parser::new(2, 5, 50);
        parser.process(b"one\r\ntwo  \r\nlonger one\r\nend");
        let screen = parser.screen_mut();
        // one, two, longe, r one, end.
        assert_eq!(scrolled(screen), (0, 3));
        assert_eq!(words(screen, (0, 0), (4, 4)), "one\ntwo\nlonger one\nend");
        assert_eq!(words(screen, (0, 1), (1, 0)), "ne\nt");
        assert_eq!(words(screen, (2, 2), (3, 0)), "nger");
        assert_eq!(words(screen, (4, 0), (99, 4)), "end");
        assert_eq!(scrolled(screen).0, 0, "the view stays");
    }

    #[test]
    fn a_program_that_never_stops_is_still_drawn() {
        let (sender, parts) = channel();
        let (shown, tells) = (screen(), AtomicUsize::new(0));
        std::thread::scope(|scope| {
            scope.spawn(move || {
                let from = Instant::now();
                while from.elapsed() < Duration::from_millis(200) {
                    sender.send((desk::OUTPUT, b"y\r\n".to_vec())).unwrap();
                    std::thread::sleep(Duration::from_millis(1));
                }
            });
            follow(&parts, &shown, &|_| {}, &|| {
                tells.fetch_add(1, Ordering::SeqCst);
            });
        });
        assert!(tells.load(Ordering::SeqCst) >= 3);
    }
}
