//! The Linux clipboard: X11's selection (Mutter mirrors it to Wayland apps), and `wl-paste`/`wl-copy` on the
//! other Wayland compositors. What is shared, with whom and when is `clipboard.rs`; another system's file
//! (`engine/src/os/<system>/desk_clipboard.rs`) answers to the same names.
//!
//! Sibling edges: `clipboard` (the change counter, the password hint).

use std::sync::atomic::Ordering;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use super::clipboard::{changed, is_password_hint, record_detection, rgba_to_png, Watching};

/// Whether this session can tell a copied password from other text at all.
pub(crate) fn can_tell_passwords() -> bool {
    x11rb::connect(None).is_ok()
}

/// Starts whichever watcher is not running.
pub(crate) fn watch() {
    if !X_ALIVE.swap(true, Ordering::AcqRel) {
        watch_owner_changes();
    }
    if !WAYLAND_ALIVE.swap(true, Ordering::AcqRel) {
        watch_wayland_changes();
    }
}

/// Whether every watcher runs.
pub(crate) fn watching() -> bool {
    X_ALIVE.load(Ordering::Acquire) && WAYLAND_ALIVE.load(Ordering::Acquire)
}

/// The poll's own look at the clipboard: one connection, kept (a new one every second was most of what an
/// idle DeskLink did).
#[derive(Default)]
pub(crate) struct Reader {
    x11: Option<arboard::Clipboard>,
    wayland: bool,
}

impl Reader {
    /// The text now; empty when there is none, `None` when the clipboard cannot be reached.
    pub(crate) fn text(&mut self) -> Option<String> {
        self.wayland = WAYLAND_READ.load(Ordering::Acquire);
        if self.wayland {
            return Some(wayland_text());
        }
        if self.x11.is_none() {
            self.x11 = arboard::Clipboard::new().ok();
        }
        Some(match self.x11.as_mut()?.get_text() {
            Ok(text) => text,
            Err(arboard::Error::ContentNotAvailable) => String::new(),
            Err(_) => {
                self.x11 = None;
                String::new()
            }
        })
    }

    /// The picture copied here, as PNG, unless a password manager put it there. Read where [`Self::text`] read:
    /// a Wayland reader's X11 selection may be an old copy.
    pub(crate) fn image(&mut self) -> Option<Vec<u8>> {
        if self.wayland {
            wayland_image()
        } else {
            self.x11.as_mut().and_then(copied_image)
        }
    }
}

/// The text now, read once (CLIPBOARD-8); `Ok("")` when there is none.
pub(crate) fn text_now() -> Result<String, String> {
    if WAYLAND_READ.load(Ordering::Acquire) {
        return Ok(wayland_text());
    }
    match arboard::Clipboard::new().and_then(|mut clipboard| clipboard.get_text()) {
        Err(arboard::Error::ContentNotAvailable) => Ok(String::new()),
        other => other.map_err(|error| error.to_string()),
    }
}

/// Places a phone's text (on its own thread), unless `latest` says a newer one came.
pub(crate) fn place_text(content: &str, latest: &dyn Fn() -> bool) {
    // Where the Wayland clipboard is read (Plasma, sway, Hyprland...), it
    // is written first too: wlroots hands Xwayland's selection to Wayland
    // apps only while an X11 window has focus, so on sway a phone's copy
    // set through X11 never reached foot or any Wayland app.
    if !cfg!(test)
        && WAYLAND_READ.load(Ordering::Acquire)
        && pipe_to_copier("wl-copy", WL_COPY_ARGS, content)
    {
        return;
    }
    if set_x11(content, latest) {
        return;
    }
    // A Wayland-only compositor (no XWayland): wl-clipboard's `wl-copy`
    // owns the selection through the data-control protocol, which works
    // while no DeskLink window has focus. Not installed everywhere.
    // Only in a Wayland session the environment names (never a default
    // socket guessed at, and never from a test: it would take over the
    // real clipboard).
    if !cfg!(test)
        && std::env::var_os("WAYLAND_DISPLAY").is_some()
        && pipe_to_copier("wl-copy", WL_COPY_ARGS, content)
    {
        return;
    }
    debug_log!("[Clipboard] No X11 clipboard here; placing it through GTK instead");
    let content = content.to_string();
    gtk::glib::MainContext::default().invoke(move || {
        if let Some(display) = gtk::gdk::Display::default() {
            gtk::prelude::DisplayExt::clipboard(&display).set_text(&content);
        }
    });
}

/// Places a phone's picture (on its own thread); `landed` is called once it is there.
#[cfg(not(test))]
pub(crate) fn place_image(png: Vec<u8>, width: usize, height: usize, rgba: Vec<u8>, landed: fn()) {
    // Wayland sessions that read the clipboard with wl-paste (Plasma, sway, COSMIC...) get it
    // from wl-copy too: arboard writes the X11 selection, which KWin shows only to X11 windows.
    if WAYLAND_READ.load(Ordering::Acquire)
        && pipe_to_copier("wl-copy", &["--type", "image/png"], &png)
    {
        landed();
        return;
    }
    drop(png);
    let placed = X11_CLIPBOARD.lock().is_ok_and(|mut held| {
        if held.is_none() {
            *held = arboard::Clipboard::new().ok();
        }
        held.as_mut().is_some_and(|clipboard| {
            clipboard
                .set_image(arboard::ImageData {
                    width,
                    height,
                    bytes: rgba.as_slice().into(),
                })
                .is_ok()
        })
    });
    if placed {
        landed();
        return;
    }
    let (Ok(w), Ok(h)) = (i32::try_from(width), i32::try_from(height)) else {
        return;
    };
    gtk::glib::MainContext::default().invoke(move || {
        let texture = gtk::gdk::MemoryTexture::new(
            w,
            h,
            gtk::gdk::MemoryFormat::R8g8b8a8,
            &gtk::glib::Bytes::from_owned(rgba),
            width * 4,
        );
        if let Some(display) = gtk::gdk::Display::default() {
            gtk::prelude::DisplayExt::clipboard(&display).set_texture(&texture);
        }
        landed();
    });
}

/// Whether the clipboard holds nothing at all; false whenever that cannot be told.
#[cfg(not(test))]
pub(crate) fn is_empty() -> bool {
    if WAYLAND_READ.load(Ordering::Acquire) {
        let Ok(output) = std::process::Command::new("timeout")
            .args(["2", "wl-paste", "--list-types"])
            .stdin(std::process::Stdio::null())
            .output()
        else {
            return false;
        };
        return if output.status.success() {
            output.stdout.iter().all(u8::is_ascii_whitespace)
        } else {
            String::from_utf8_lossy(&output.stderr).contains("Nothing is copied")
        };
    }
    // X11: an empty clipboard has no owner, which the probe cannot tell
    // from a timeout (both `None`), so an unknown answer counts as not
    // empty and X11 sessions never fill: the safe side. Wayland fills.
    kinds().is_some_and(|targets| only_housekeeping_targets(&targets))
}

/// Whether `targets` hold nothing a person copied (only the selection
/// protocol's own entries).
fn only_housekeeping_targets(targets: &[String]) -> bool {
    targets.iter().all(|target| {
        matches!(
            target.as_str(),
            "TARGETS" | "TIMESTAMP" | "MULTIPLE" | "SAVE_TARGETS"
        )
    })
}

/// Clears a "watcher is running" flag when its thread ends, however it ends.
struct Alive(&'static std::sync::atomic::AtomicBool);

impl Drop for Alive {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

pub(crate) fn kinds() -> Option<Vec<String>> {
    if WAYLAND_READ.load(Ordering::Acquire) {
        record_detection(true);
        let output = wl_paste(&["--list-types"]).filter(|output| output.status.success())?;
        return Some(
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .map(str::to_string)
                .collect(),
        );
    }
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt, CreateWindowAux, WindowClass};
    use x11rb::protocol::Event;

    let connected = x11rb::connect(None).ok();
    record_detection(connected.is_some());
    let (conn, screen) = connected?;
    let root = conn.setup().roots.get(screen)?.root;
    let intern = |name: &[u8]| Some(conn.intern_atom(false, name).ok()?.reply().ok()?.atom);
    let clipboard = intern(b"CLIPBOARD")?;
    let targets = intern(b"TARGETS")?;
    let property = intern(b"DESKLINK_TARGETS")?;
    let window = conn.generate_id().ok()?;
    conn.create_window(
        0,
        window,
        root,
        0,
        0,
        1,
        1,
        0,
        WindowClass::INPUT_ONLY,
        0,
        &CreateWindowAux::new(),
    )
    .ok()?;
    conn.convert_selection(window, clipboard, targets, property, x11rb::CURRENT_TIME)
        .ok()?;
    conn.flush().ok()?;
    let deadline = std::time::Instant::now() + Duration::from_millis(300);
    while std::time::Instant::now() < deadline {
        match conn.poll_for_event().ok()? {
            Some(Event::SelectionNotify(notify)) if notify.requestor == window => {
                if notify.property == u32::from(AtomEnum::NONE) {
                    return None;
                }
                let reply = conn
                    .get_property(true, window, property, AtomEnum::ATOM, 0, 1024)
                    .ok()?
                    .reply()
                    .ok()?;
                let names = reply
                    .value32()?
                    .filter_map(|atom| conn.get_atom_name(atom).ok()?.reply().ok())
                    .map(|reply| String::from_utf8_lossy(&reply.name).into_owned())
                    .collect();
                return Some(names);
            }
            Some(_) => {}
            None => thread::sleep(Duration::from_millis(10)),
        }
    }
    None
}

/// What `wl-copy` is told: the text is plain UTF-8 (it would otherwise guess
/// the type from the bytes, and a short string can come out as anything).
const WL_COPY_ARGS: &[&str] = &["--type", "text/plain;charset=utf-8"];

/// Hands `text` to a clipboard program on its standard input (`wl-copy`
/// forks into the background to keep serving the selection and exits at
/// once). `false` when the program is missing or fails.
fn pipe_to_copier(program: &str, args: &[&str], data: impl AsRef<[u8]>) -> bool {
    use std::io::Write;
    let Ok(mut child) = std::process::Command::new(program)
        .args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
    else {
        return false;
    };
    let written = child
        .stdin
        .take()
        .is_some_and(|mut stdin| stdin.write_all(data.as_ref()).is_ok());
    child.wait().is_ok_and(|status| status.success()) && written
}

/// The X11 clipboard context, kept for the life of the process: `arboard`
/// serves our selection from it, so it must outlive every paste. On GNOME
/// and KDE Wayland the compositor mirrors this X11 selection (through
/// XWayland) to every Wayland application.
static X11_CLIPBOARD: Mutex<Option<arboard::Clipboard>> = Mutex::new(None);

fn set_x11(text: &str, still_latest: &dyn Fn() -> bool) -> bool {
    let Ok(mut held) = X11_CLIPBOARD.lock() else {
        return false;
    };
    // Checked under the lock that serialises every set: a slower thread
    // holding an older copy must not land after a newer one.
    if !still_latest() {
        return true;
    }
    // A second try with a fresh context: the first may be dead (XWayland
    // restarted), and a dead one would refuse every later copy.
    for _ in 0..2 {
        if held.is_none() {
            *held = arboard::Clipboard::new().ok();
        }
        let Some(clipboard) = held.as_mut() else {
            return false;
        };
        if clipboard.set_text(text.to_string()).is_ok() {
            return true;
        }
        *held = None;
    }
    false
}

/// Copies made in Wayland apps are read with wl-clipboard's `wl-paste`, on
/// compositors with the data-control protocol (Plasma, sway, Hyprland,
/// COSMIC...): KWin hands a Wayland app's copy to Xwayland only while an X11
/// window has focus, so the X11 selection alone missed nearly every copy made
/// on Plasma. Set while `wl-paste --watch` runs.
static WAYLAND_READ: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether to read the Wayland clipboard: a Wayland session that is not
/// GNOME Shell (Budgie and Flashback list `GNOME` too, but run other compositors). Mutter mirrors every copy into Xwayland and has no data-control
/// (`wl-paste` would open a window there to get the clipboard).
fn wayland_reader_wanted(wayland_display: bool, desktop: &str) -> bool {
    wayland_display && !crate::platform::is_gnome_shell(desktop)
}

/// `wl-paste` with `args`, given at most two seconds (a copying app that
/// never answers must not stall the clipboard thread). `None` when it could
/// not run or ran out of time.
fn wl_paste(args: &[&str]) -> Option<std::process::Output> {
    std::process::Command::new("timeout")
        .args(["2", "wl-paste"])
        .args(args)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()
        .filter(|output| output.status.code() != Some(124))
}

/// The Wayland clipboard's text; empty when it holds none.
fn wayland_text() -> String {
    wl_paste(&["--no-newline", "--type", "text"])
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
        .unwrap_or_default()
}

/// Watches the Wayland clipboard: every change bumps the owner generation and
/// wakes the poll, which then reads with `wl-paste`. Ends (and the poll goes
/// back to X11) when `wl-paste` is missing or the compositor has no
/// data-control.
fn watch_wayland_changes() {
    if !wayland_reader_wanted(
        std::env::var_os("WAYLAND_DISPLAY").is_some(),
        &std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default(),
    ) {
        WAYLAND_ALIVE.store(false, Ordering::Release);
        return;
    }
    let spawned = thread::Builder::new()
        .name("desklink-clip-wayland".into())
        .spawn(|| {
            let _alive = Alive(&WAYLAND_ALIVE);
            use std::io::BufRead;
            // One line per change; the command drains what it is handed.
            use std::os::unix::process::CommandExt;
            let mut command = std::process::Command::new("wl-paste");
            command
                .args(["--watch", "sh", "-c", "cat > /dev/null; echo"])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null());
            // SAFETY: prctl is async-signal-safe and touches nothing of ours. The watcher must
            // not outlive DeskLink (it would run on, and a restart would start a second one);
            // this thread lives as long as the watch, so the signal means the process is gone.
            unsafe {
                command.pre_exec(|| {
                    libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
                    Ok(())
                });
            }
            let Ok(mut child) = command.spawn() else {
                return;
            };
            let Some(changes) = child.stdout.take() else {
                let _ = child.kill();
                return;
            };
            WAYLAND_READ.store(true, Ordering::Release);
            let watching = Watching::begin();
            for _ in std::io::BufReader::new(changes).lines() {
                changed();
            }
            WAYLAND_READ.store(false, Ordering::Release);
            drop(watching);
            let _ = child.wait();
        });
    if spawned.is_err() {
        WAYLAND_ALIVE.store(false, Ordering::Release);
    }
}

fn watch_owner_changes() {
    let spawned = thread::Builder::new()
        .name("desklink-clip-owner".into())
        .spawn(|| {
            let _alive = Alive(&X_ALIVE);
            use x11rb::connection::Connection;
            use x11rb::protocol::xfixes::{ConnectionExt as _, SelectionEventMask};
            use x11rb::protocol::xproto::ConnectionExt as _;
            use x11rb::protocol::Event;
            let Ok((conn, screen)) = x11rb::connect(None) else {
                return;
            };
            let Some(root) = conn.setup().roots.get(screen).map(|screen| screen.root) else {
                return;
            };
            let watched = (|| {
                let clipboard = conn
                    .intern_atom(false, b"CLIPBOARD")
                    .ok()?
                    .reply()
                    .ok()?
                    .atom;
                conn.xfixes_query_version(5, 0).ok()?.reply().ok()?;
                conn.xfixes_select_selection_input(
                    root,
                    clipboard,
                    SelectionEventMask::SET_SELECTION_OWNER
                        | SelectionEventMask::SELECTION_WINDOW_DESTROY
                        | SelectionEventMask::SELECTION_CLIENT_CLOSE,
                )
                .ok()?;
                conn.flush().ok()
            })();
            if watched.is_none() {
                return;
            }
            // However the watch ends (a lost X connection, a panic), the poll
            // must not go on believing "nothing changed".
            let _watching = Watching::begin();
            while let Ok(event) = conn.wait_for_event() {
                if let Event::XfixesSelectionNotify(_) = event {
                    changed();
                }
            }
        });
    if spawned.is_err() {
        X_ALIVE.store(false, Ordering::Release);
    }
}

/// CLIPBOARD-5: each watcher thread is running (cleared when it ends), and a
/// watch has run at least once (a restart then bumps the owner generation).
static X_ALIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

static WAYLAND_ALIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// An image the user copied here, as a PNG file to send to the phones, when
/// it is new and not a password manager's. `None` otherwise.
fn copied_image(clipboard: &mut arboard::Clipboard) -> Option<Vec<u8>> {
    let targets = kinds()?;
    if is_password_hint(&targets) || !targets.iter().any(|target| target.starts_with("image/")) {
        return None;
    }
    let image = clipboard.get_image().ok()?;
    rgba_to_png(image.width, image.height, image.bytes.into_owned())
}

fn wayland_image() -> Option<Vec<u8>> {
    let types = wl_paste(&["--list-types"]).filter(|output| output.status.success())?;
    let types: Vec<String> = String::from_utf8_lossy(&types.stdout)
        .lines()
        .map(str::to_string)
        .collect();
    if is_password_hint(&types) || !types.iter().any(|kind| kind == "image/png") {
        return None;
    }
    let png = wl_paste(&["--type", "image/png"]).filter(|output| output.status.success())?;
    Some(png.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wayland_clipboard_is_read_on_every_wayland_desktop_but_gnome() {
        for desktop in ["KDE", "sway", "Hyprland", "COSMIC", "niri", ""] {
            assert!(wayland_reader_wanted(true, desktop), "{desktop}");
        }
        for desktop in ["GNOME", "ubuntu:GNOME", "Pop:GNOME", "gnome"] {
            assert!(!wayland_reader_wanted(true, desktop), "{desktop}");
        }
        // Budgie on labwc lists GNOME too but is not Mutter.
        assert!(wayland_reader_wanted(true, "Budgie:GNOME"));
        assert!(!wayland_reader_wanted(false, "KDE"), "an X11 session");
    }

    #[test]
    fn a_missing_wl_copy_is_a_quiet_false_and_a_working_one_is_true() {
        assert!(!pipe_to_copier(
            "desklink-no-such-clipboard-program",
            &[],
            "x"
        ));
        assert!(pipe_to_copier("cat", &[], "x"));
        assert!(!pipe_to_copier("false", &[], "x"));
        assert_eq!(WL_COPY_ARGS, ["--type", "text/plain;charset=utf-8"]);
    }

    /// Two copies arriving close together: the newest is what stays (the
    /// older setter, if slower, steps aside under the lock).
    #[test]
    fn a_slow_older_set_never_lands_after_a_newer_one() {
        let stale = || false;
        // Not the latest any more: nothing is set, and nothing is retried.
        assert!(set_x11("older", &stale));
    }

    /// A copy made on the phone while connected (a plain packet) is still
    /// placed over what the computer holds; one copied before DeskLink
    /// started is not.
    #[test]
    fn only_the_selection_protocols_own_targets_count_as_empty() {
        let names = |list: &[&str]| list.iter().map(|name| name.to_string()).collect::<Vec<_>>();
        assert!(only_housekeeping_targets(&names(&[])));
        assert!(only_housekeeping_targets(&names(&["TARGETS", "TIMESTAMP"])));
        assert!(!only_housekeeping_targets(&names(&[
            "TARGETS",
            "text/plain"
        ])));
        assert!(!only_housekeeping_targets(&names(&["image/png"])));
    }
}
