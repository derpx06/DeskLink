use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use super::state::push_error;
use super::DaemonWorker;
use crate::device_links::config::PeerPref;
use crate::device_links::features::is_webrtc_feature;
use crate::device_links::packet::{NetworkPacket, PACKET_TYPE_CLIPBOARD};
use crate::device_links::pairing::PairState;
use crate::device_links::transport::{should_surface_send_error, FeatureTransport};

static LAST_CLIPBOARD: std::sync::OnceLock<Mutex<String>> = std::sync::OnceLock::new();
static LAST_SENT_BY_DEVICE: std::sync::OnceLock<Mutex<std::collections::HashMap<String, String>>> =
    std::sync::OnceLock::new();

pub(super) fn get_last_clipboard() -> &'static Mutex<String> {
    LAST_CLIPBOARD.get_or_init(|| Mutex::new(String::new()))
}

/// How many clipboard items the Clipboard page lists. Memory only: the
/// history is never written to disk.
const HISTORY_LEN: usize = 20;

/// The MIME type password managers (KeePassXC, KDE's) add to a copied
/// secret. An item carrying it is neither sent nor listed.
const PASSWORD_HINT: &str = "x-kde-passwordManagerHint";

/// One shared clipboard item, for the Clipboard page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardItem {
    pub text: String,
    /// The phone it came from; `None` when it was copied here.
    pub from: Option<String>,
    /// That phone's id, so unpairing it takes its items out of the list.
    pub device: Option<String>,
    /// Unix seconds.
    pub at: u64,
}

static HISTORY: Mutex<std::collections::VecDeque<ClipboardItem>> =
    Mutex::new(std::collections::VecDeque::new());

/// The shared items, newest first.
pub fn history() -> Vec<ClipboardItem> {
    HISTORY
        .lock()
        .map(|history| history.iter().cloned().collect())
        .unwrap_or_default()
}

/// Debug builds only: lists an item, for screenshots without a phone.
#[cfg(debug_assertions)]
pub fn debug_remember(text: &str, from: Option<&str>) {
    remember(text, from, None);
}

/// Debug builds only: a phone's copied image arriving, for isolated tests.
#[cfg(debug_assertions)]
pub fn debug_receive_image(path: &str) {
    if let Ok(bytes) = std::fs::read(path) {
        image_from_phone(&bytes, false);
    }
}

/// Debug builds only: a phone's clipboard arriving, for isolated tests.
#[cfg(debug_assertions)]
pub fn debug_receive(text: &str) {
    let outcome = clipboard_from_phone(text, "Test phone", None);
    debug_log!("[Clipboard] test copy: {outcome}");
}

fn remember(text: &str, from: Option<&str>, device: Option<&str>) {
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    if let Ok(mut history) = HISTORY.lock() {
        push_history(
            &mut history,
            ClipboardItem {
                text: text.to_string(),
                from: from.map(str::to_string),
                device: device.map(str::to_string),
                at,
            },
        );
    }
}

/// Newest first, capped, and an item copied again moves to the top instead
/// of being listed twice.
fn push_history(history: &mut std::collections::VecDeque<ClipboardItem>, item: ClipboardItem) {
    if item.text.trim().is_empty() {
        return;
    }
    history.retain(|known| known.text != item.text);
    history.push_front(item);
    history.truncate(HISTORY_LEN);
}

fn is_password_hint(targets: &[String]) -> bool {
    targets.iter().any(|target| target == PASSWORD_HINT)
}

/// Whether password-manager hints can be read here: 0 not yet known, 1 yes,
/// 2 no (no X display to ask, so no XWayland either).
static DETECTION: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Whether this session can tell a copied password from other text; `None`
/// until it has been tried. Without it, the UI must not promise that
/// passwords stay on this computer.
pub fn password_detection() -> Option<bool> {
    match DETECTION.load(Ordering::Acquire) {
        1 => Some(true),
        2 => Some(false),
        _ => None,
    }
}

fn record_detection(available: bool) {
    DETECTION.store(if available { 1 } else { 2 }, Ordering::Release);
}

/// Whether the clipboard's owner marked its content as a password. Read
/// from the X11 CLIPBOARD selection's TARGETS, the same selection `arboard`
/// reads (GNOME mirrors Wayland's clipboard into it). An owner that does not
/// answer counts as a secret (see [`withhold`]); no display at all is recorded as detection
/// being unavailable (see [`password_detection`]). Runs on the clipboard
/// thread: the reply wait is bounded at 300 ms, never on the UI's thread.
pub(crate) fn clipboard_is_password() -> bool {
    clipboard_verdict().unwrap_or(true)
}

/// Whether the clipboard holds a password: `Some(answer)` when it could be
/// decided, `None` when the owner did not answer while the question can be
/// asked (no display to ask counts as decided: "not a password").
fn clipboard_verdict() -> Option<bool> {
    let targets = clipboard_targets();
    verdict_of(targets.as_deref(), password_detection())
}

/// [`clipboard_verdict`], asked once more after a second: a busy password
/// manager answers late, and one slow answer must not decide a copy for good.
fn clipboard_verdict_retrying() -> Option<bool> {
    clipboard_verdict().or_else(|| {
        thread::sleep(Duration::from_secs(1));
        clipboard_verdict()
    })
}

/// A copy that could not be checked is neither shared nor remembered as
/// checked (the next look asks again); this is the quiet note for the user.
static UNCHECKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn clipboard_unchecked() -> bool {
    UNCHECKED.load(Ordering::Relaxed)
}

/// What the targets say: `Some(true)` a password, `Some(false)` not, `None`
/// not decided (the owner did not answer while the question can be asked).
/// No display at all to ask is decided: not a password (the UI says
/// passwords cannot be recognised in this session).
fn verdict_of(targets: Option<&[String]>, detection: Option<bool>) -> Option<bool> {
    match targets {
        Some(targets) => Some(is_password_hint(targets)),
        None if detection == Some(false) => Some(false),
        None => None,
    }
}

fn clipboard_targets() -> Option<Vec<String>> {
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

/// When a phone's copy last arrived (Unix milliseconds; 0 never).
static REMOTE_AT: AtomicU64 = AtomicU64::new(0);

/// How long a phone's copy may take to land on this clipboard. Text first
/// seen here before that is older than the phone's copy and is never sent
/// back over it.
const SETTLE_MS: u64 = 1500;

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

/// Whether desk text first seen at `seen_ms` was replaced by a phone's copy
/// received at `remote_ms`: it is then not a new copy to share (the phone's
/// copy is the newer one, even while it is still landing or if it could not
/// be placed).
fn superseded(seen_ms: u64, remote_ms: u64) -> bool {
    remote_ms != 0 && seen_ms < remote_ms.saturating_add(SETTLE_MS)
}

/// Whether this computer's clipboard holds nothing at all (no text, no
/// image, nothing else); false whenever that cannot be told. What a phone's
/// `clipboard.connect` may fill.
#[cfg(not(test))]
fn clipboard_is_empty() -> bool {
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
    clipboard_targets().is_some_and(|targets| only_housekeeping_targets(&targets))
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

/// Tests: whether the clipboard counts as empty (never the real one).
#[cfg(test)]
static TEST_CLIPBOARD_EMPTY: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

#[cfg(test)]
fn clipboard_is_empty() -> bool {
    TEST_CLIPBOARD_EMPTY.load(Ordering::Acquire)
}

/// A phone's `desklink.clipboard` / `desklink.clipboard.connect` packet,
/// exactly as the incoming path reads it: what it did here, or why it is
/// not a clipboard packet.
pub(super) fn apply_phone_packet(
    packet: &NetworkPacket,
    device_name: &str,
    device_id: Option<&str>,
) -> Result<&'static str, String> {
    let content = packet
        .get_str("content")
        .ok_or_else(|| "DeskLink WebRTC clipboard packet has no content".to_string())?;
    let number = |key: &str| packet.body.get(key).and_then(serde_json::Value::as_u64);
    // `connect` (every connection) says when the phone's copy was made: its
    // `timestamp` (the same moment as `copiedAt`, which an older phone lacks).
    // A plain `clipboard` is a copy made at `copiedAt`, or now when absent.
    let connect = (packet.packet_type
        == crate::device_links::packet::PACKET_TYPE_CLIPBOARD_CONNECT)
        .then(|| number("timestamp").or_else(|| number("copiedAt")));
    Ok(clipboard_from_phone_at(
        content,
        device_name,
        connect,
        number("copiedAt"),
        device_id,
    ))
}

/// How long the clipboard poll rests: a second while sharing without the
/// owner watch; ten with it, which wakes the poll the moment the clipboard
/// changes (the rest is only a safety net, so an idle computer is not woken
/// every second to find the same clipboard); five with the switch off, when
/// a look only finds the switch still off.
fn poll_pause(sharing: bool, watched: bool) -> Duration {
    Duration::from_millis(match (sharing, watched) {
        (true, false) => 1000,
        (true, true) => 10_000,
        (false, _) => 5000,
    })
}

/// The clipboard poll's thread, woken by the owner watch.
static POLLER: std::sync::OnceLock<thread::Thread> = std::sync::OnceLock::new();

/// The clipboard changed owner, or the watch ended: the poll looks now.
pub(crate) fn wake_poller() {
    if let Some(poller) = POLLER.get() {
        poller.unpark();
    }
}

/// What a phone's clipboard packet did here, for the debug log.
#[cfg(any(test, debug_assertions))]
pub(super) fn clipboard_from_phone(
    content: &str,
    device_name: &str,
    connect_timestamp: Option<Option<u64>>,
) -> &'static str {
    clipboard_from_phone_at(content, device_name, connect_timestamp, None, None)
}

/// A phone's copy that reached us late (it queued while the phone slept)
/// must not replace a copy made here since. The phone's clock and this one
/// may differ a little: only a copy older by more than this loses.
const CLOCK_SKEW_MS: u64 = 10_000;

/// When this computer's clipboard last changed because of a copy made *here*
/// (not a placement from a phone): what a phone's `copiedAt` is ordered by.
static LOCAL_COPY_AT: AtomicU64 = AtomicU64::new(0);

/// DeskLink started at `now`: what the clipboard held then is as new as that
/// (its real time is unknown), so a phone's plain copy made before the start
/// never replaces it.
fn note_started(now: u64) {
    let _ = LOCAL_COPY_AT.compare_exchange(0, now, Ordering::AcqRel, Ordering::Acquire);
}

/// [`clipboard_from_phone`] with the phone's `copiedAt` (when it said): the
/// time the phone's copy was made, which orders it against the copies made
/// here. Absent (an older phone), a plain copy is news, as before.
pub(super) fn clipboard_from_phone_at(
    content: &str,
    device_name: &str,
    connect_timestamp: Option<Option<u64>>,
    copied_at: Option<u64>,
    device_id: Option<&str>,
) -> &'static str {
    // Whether *this* phone is shared with is the caller's check
    // (`packet_handler`); here it is whether anyone is.
    if !crate::device_links::config::app_settings().peer_pref_anywhere(PeerPref::Clipboard) {
        return "ignored: clipboard sync is off";
    }
    match connect_timestamp {
        // A copy made now is always news, even when it is the text the
        // phone sent last time and this computer has copied something else
        // since (it used to be dropped as "unchanged": compared with the
        // last text a *phone* placed, not with what the clipboard holds).
        // Only a duplicate delivery of the copy just placed is skipped.
        None => {
            if just_placed(content, now_ms()) {
                return "unchanged: just placed";
            }
            if copied_at.is_some_and(|at| {
                at > 0 && at.saturating_add(CLOCK_SKEW_MS) < LOCAL_COPY_AT.load(Ordering::Acquire)
            }) {
                return "ignored: older than a copy made at this computer";
            }
        }
        // The phone's clipboard as of connecting only ever fills an empty
        // clipboard here, whatever it says about its time: a desk that had
        // just started (no time of its own) and a phone that stamps the time
        // it read its clipboard (old development builds) put the phone's old copy
        // over the laptop's on every restart. A copy made on the phone while
        // the desk was off is sent again from the phone ("Send clipboard").
        Some(_) => {
            if current_text().is_some_and(|current| current == content) {
                return "unchanged";
            }
            if current_text().is_some_and(|current| !current.is_empty()) || !clipboard_is_empty() {
                return "ignored: this computer's clipboard is not empty";
            }
            // The probe can take seconds: a copy made here meanwhile (the poll
            // saw it) is not overwritten. ponytail: the probe still runs on
            // the packet path, once per connection (2 s at most).
            if current_text().is_some_and(|current| !current.is_empty()) {
                return "ignored: this computer's clipboard is not empty";
            }
        }
    }
    remember(content, Some(device_name), device_id);
    if let Some(device_id) = device_id {
        note_from_phone(content, device_id);
    }
    set_clipboard_text_from_remote(content);
    "placed on the clipboard"
}

/// The text the clipboard held when it was last looked at or set (what the
/// poll saw, or what a phone placed).
static CURRENT: Mutex<Option<String>> = Mutex::new(None);

fn current_text() -> Option<String> {
    CURRENT.lock().ok().and_then(|current| current.clone())
}

fn note_current(text: &str) {
    if let Ok(mut current) = CURRENT.lock() {
        *current = Some(text.to_string());
    }
}

/// The text last placed from a phone, and when.
static PLACED: Mutex<(String, u64)> = Mutex::new((String::new(), 0));
const DUPLICATE_WITHIN_MS: u64 = 2000;

/// Whether `content` is what was placed from a phone moments ago.
fn just_placed(content: &str, now: u64) -> bool {
    PLACED.lock().is_ok_and(|placed| {
        placed.0 == content && now.saturating_sub(placed.1) < DUPLICATE_WITHIN_MS
    })
}

/// The X11 clipboard context, kept for the life of the process: `arboard`
/// serves our selection from it, so it must outlive every paste. On GNOME
/// and KDE Wayland the compositor mirrors this X11 selection (through
/// XWayland) to every Wayland application.
static X11_CLIPBOARD: Mutex<Option<arboard::Clipboard>> = Mutex::new(None);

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

/// Text phones put on this computer's clipboard, newest first, with the
/// phone's id: none of it may follow the pointer to another phone. Kept past
/// unpairing, as the clipboard itself may still hold it.
static FROM_PHONE: Mutex<std::collections::VecDeque<(String, String)>> =
    Mutex::new(std::collections::VecDeque::new());

/// `device_id` is about to place `text` here.
pub(crate) fn note_from_phone(text: &str, device_id: &str) {
    if let Ok(mut placed) = FROM_PHONE.lock() {
        placed.retain(|(known, _)| known != text);
        placed.push_front((text.to_string(), device_id.to_string()));
        placed.truncate(HISTORY_LEN);
    }
}

/// Whether `text` was put here by a phone other than `device_id`.
pub(crate) fn from_another_phone(text: &str, device_id: &str) -> bool {
    FROM_PHONE.lock().map_or(true, |placed| {
        placed
            .iter()
            .any(|(known, owner)| known == text && owner != device_id)
    })
}

/// Forgets what was sent to `device_id` (it is no longer paired).
pub(crate) fn forget_sent_to(device_id: &str) {
    if let Ok(mut history) = HISTORY.lock() {
        history.retain(|item| item.device.as_deref() != Some(device_id));
    }
    if let Some(sent) = LAST_SENT_BY_DEVICE.get() {
        if let Ok(mut sent) = sent.lock() {
            sent.remove(device_id);
        }
    }
}

/// Forgets what was sent to each phone: the clipboard moved on (a phone's
/// copy arrived), so the same text copied again is news again.
pub(crate) fn forget_sent_texts() {
    if let Some(sent) = LAST_SENT_BY_DEVICE.get() {
        if let Ok(mut sent) = sent.lock() {
            sent.clear();
        }
    }
}

/// Whether the text last examined has to be examined again: it is what the
/// clipboard held when it was last looked at, and the clipboard has since
/// held something else (so a copy of it now is a new copy, not the old
/// one).
fn forget_examined(examined: &mut Option<(String, bool, u64)>, current: &str) {
    if examined.as_ref().is_some_and(|(text, ..)| text != current) {
        *examined = None;
    }
}

/// Publishes clipboard text received from a paired device.
///
/// Through X11 first. A Wayland client cannot do this: Mutter (and KWin)
/// accept a Wayland clipboard only from the focused window, and the phone's
/// copy arrives while DeskLink is hidden or in the background — GTK's
/// `Gdk.Clipboard` then claims it locally and nobody else ever sees it.
/// Verified on GNOME Shell 50: X11 text from an unfocused client pastes in
/// Wayland applications; GTK text from an unfocused (or windowless) client
/// does not. With no X display at all, GTK is the last resort: it works
/// while a DeskLink window has focus.
pub(crate) fn set_clipboard_text_from_remote(content: &str) {
    REMOTE_AT.store(now_ms(), Ordering::Release);
    if let Ok(mut placed) = PLACED.lock() {
        *placed = (content.to_string(), now_ms());
    }
    note_current(content);
    // What this desk sent before is no longer what the phone holds: copying
    // it again must send it again.
    forget_sent_texts();
    if let Ok(mut last) = get_last_clipboard().lock() {
        *last = content.to_string();
    }
    let content = content.to_string();
    // Off the packet thread: the first X11 connection can start XWayland.
    thread::spawn(move || {
        // A newer copy may have arrived meanwhile: only the latest is set.
        let latest = || {
            get_last_clipboard()
                .lock()
                .is_ok_and(|last| *last == content)
        };
        if !latest() {
            return;
        }
        // Where the Wayland clipboard is read (Plasma, sway, Hyprland...), it
        // is written first too: wlroots hands Xwayland's selection to Wayland
        // apps only while an X11 window has focus, so on sway a phone's copy
        // set through X11 never reached foot or any Wayland app.
        if !cfg!(test)
            && WAYLAND_READ.load(Ordering::Acquire)
            && pipe_to_copier("wl-copy", WL_COPY_ARGS, &content)
        {
            return;
        }
        if set_x11(&content, &latest) {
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
            && pipe_to_copier("wl-copy", WL_COPY_ARGS, &content)
        {
            return;
        }
        debug_log!("[Clipboard] No X11 clipboard here; placing it through GTK instead");
        gtk::glib::MainContext::default().invoke(move || {
            if let Some(display) = gtk::gdk::Display::default() {
                gtk::prelude::DisplayExt::clipboard(&display).set_text(&content);
            }
        });
    });
}

// ── Images (contract C3) ────────────────────────────────────────────────

/// PNG files start with these 8 bytes.
const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];

pub(crate) fn is_png(bytes: &[u8]) -> bool {
    bytes.starts_with(&PNG_SIGNATURE)
}

/// JPEG files start with an SOI marker and another marker (a phone's
/// photo or scan, F3).
pub(crate) fn is_jpeg(bytes: &[u8]) -> bool {
    bytes.len() > 3 && bytes[..3] == [0xff, 0xd8, 0xff]
}

/// The longest side of an image sent to a phone (as the phone does).
const MAX_IMAGE_SIDE: i32 = 4096;

/// Bumped each time the X11 CLIPBOARD changes owner (XFixes): an image is
/// read only after a change, never every second.
static OWNER_GEN: AtomicU64 = AtomicU64::new(0);
/// The owner watch is running, so "nothing changed" can be believed.
static OWNER_WATCHED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Watches CLIPBOARD owner changes on its own X11 connection. Without an X
/// display nothing is watched and images are not sent from here.
/// Marks the owner watch as running for as long as it lives.
struct Watching;

/// CLIPBOARD-5: each watcher thread is running (cleared when it ends), and a
/// watch has run at least once (a restart then bumps the owner generation).
static X_ALIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static WAYLAND_ALIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static EVER_WATCHED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Clears a "watcher is running" flag when its thread ends, however it ends.
struct Alive(&'static std::sync::atomic::AtomicBool);

impl Drop for Alive {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// Starts whichever watcher is not running. Called from the poll with a backoff.
fn revive_watchers() {
    if EVER_WATCHED.load(Ordering::Acquire) && !OWNER_WATCHED.load(Ordering::Acquire) {
        // The clipboard may have changed while nothing was watching.
        OWNER_GEN.fetch_add(1, Ordering::AcqRel);
    }
    if !X_ALIVE.swap(true, Ordering::AcqRel) {
        watch_owner_changes();
    }
    if !WAYLAND_ALIVE.swap(true, Ordering::AcqRel) {
        watch_wayland_changes();
    }
}

impl Watching {
    fn begin() -> Self {
        EVER_WATCHED.store(true, Ordering::Release);
        OWNER_WATCHED.store(true, Ordering::Release);
        Self
    }
}

impl Drop for Watching {
    fn drop(&mut self) {
        OWNER_WATCHED.store(false, Ordering::Release);
        wake_poller();
    }
}

/// Whether the poll reads the clipboard now: always while the owner is not
/// watched or a phone is connected; otherwise only after the owner changed.
/// The owner change "last read" after a copy that could not be checked:
/// one that matches no generation, so the next poll reads it again.
fn read_again() -> u64 {
    u64::MAX
}

fn should_read(watched: bool, generation: u64, read: u64, nobody: bool) -> bool {
    !(watched && nobody && generation == read)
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
                OWNER_GEN.fetch_add(1, Ordering::AcqRel);
                wake_poller();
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
                    OWNER_GEN.fetch_add(1, Ordering::AcqRel);
                    wake_poller();
                }
            }
        });
    if spawned.is_err() {
        X_ALIVE.store(false, Ordering::Release);
    }
}

/// RGBA pixels (tightly packed) from a PNG or JPEG, for `arboard`.
fn image_to_rgba(image: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    let format = if is_png(image) { "png" } else { "jpeg" };
    // A picture claiming more than a screenful is refused from its header.
    let pixbuf = crate::image_limits::decode(
        image,
        Some(format),
        crate::image_limits::MAX_CLIPBOARD_PIXELS,
    )?
    .add_alpha(false, 0, 0, 0)
    .ok()?;
    let (width, height) = (pixbuf.width() as usize, pixbuf.height() as usize);
    let stride = pixbuf.rowstride() as usize;
    let bytes = pixbuf.read_pixel_bytes();
    let mut rgba = Vec::with_capacity(width * height * 4);
    for row in 0..height {
        rgba.extend_from_slice(bytes.get(row * stride..row * stride + width * 4)?);
    }
    Some((width, height, rgba))
}

/// A PNG from RGBA pixels, its long side brought within [`MAX_IMAGE_SIDE`].
fn rgba_to_png(width: usize, height: usize, rgba: Vec<u8>) -> Option<Vec<u8>> {
    use gtk::gdk_pixbuf::{Colorspace, InterpType, Pixbuf};
    let (w, h) = (i32::try_from(width).ok()?, i32::try_from(height).ok()?);
    let mut pixbuf = Pixbuf::from_bytes(
        &gtk::glib::Bytes::from_owned(rgba),
        Colorspace::Rgb,
        true,
        8,
        w,
        h,
        w.checked_mul(4)?,
    );
    let long = w.max(h);
    if long > MAX_IMAGE_SIDE {
        let scale = f64::from(MAX_IMAGE_SIDE) / f64::from(long);
        let (sw, sh) = (
            ((f64::from(w) * scale).round() as i32).max(1),
            ((f64::from(h) * scale).round() as i32).max(1),
        );
        pixbuf = pixbuf.scale_simple(sw, sh, InterpType::Bilinear)?;
    }
    pixbuf.save_to_bufferv("png", &[]).ok()
}

/// A phone's copied image (C3), or a photo or scan asked for from here
/// (`asked`, F3, placed even with clipboard sync off): put on this
/// clipboard — X11 first (Mutter mirrors it to Wayland apps), GTK's texture
/// with no X display — and never saved or sent back. PNG or JPEG (a camera
/// photo as PNG is too large), told apart by their first bytes.
pub(crate) fn image_from_phone(png: &[u8], asked: bool) {
    if !asked
        && !crate::device_links::config::app_settings().peer_pref_anywhere(PeerPref::Clipboard)
    {
        debug_log!("[Clipboard] Image from the device ignored: clipboard sync is off");
        return;
    }
    if !is_png(png) && !is_jpeg(png) {
        debug_log!("[Clipboard] Image from the device ignored: neither PNG nor JPEG");
        return;
    }
    // Tests see it here instead: never the real clipboard of whoever runs them.
    #[cfg(test)]
    if let Ok(mut placed) = TEST_PLACED.lock() {
        placed.push(png.to_vec());
    }
    #[cfg(not(test))]
    place_image(png);
}

/// What tests' clipboard images were placed (instead of the clipboard).
#[cfg(test)]
pub(crate) static TEST_PLACED: Mutex<Vec<Vec<u8>>> = Mutex::new(Vec::new());

#[cfg(not(test))]
fn place_image(png: &[u8]) {
    REMOTE_AT.store(now_ms(), Ordering::Release);
    debug_log!("[Clipboard] Image from the device: {} bytes", png.len());
    let png = png.to_vec();
    thread::spawn(move || {
        // Decoded once, within the bound, here: a picture over it is refused
        // outright, never handed to GTK to decode unbounded on the main loop
        // (C1: a 50 MP photo froze the window, a crafted PNG risked an OOM).
        let Some((width, height, rgba)) = image_to_rgba(&png) else {
            debug_log!("[Clipboard] Image from the device refused: too large or undecodable");
            return;
        };
        // Wayland sessions that read the clipboard with wl-paste (Plasma, sway, COSMIC...) get it
        // from wl-copy too: arboard writes the X11 selection, which KWin shows only to X11 windows.
        if WAYLAND_READ.load(Ordering::Acquire)
            && pipe_to_copier("wl-copy", &["--type", "image/png"], &png)
        {
            // CLIPBOARD-10: stamped again once it is placed: a slow decode
            // must not let the poll read it back as the user's own copy.
            REMOTE_AT.store(now_ms(), Ordering::Release);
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
            REMOTE_AT.store(now_ms(), Ordering::Release);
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
            REMOTE_AT.store(now_ms(), Ordering::Release);
        });
    });
}

/// An image the user copied here, as a PNG file to send to the phones, when
/// it is new and not a password manager's. `None` otherwise.
fn copied_image(clipboard: &mut arboard::Clipboard) -> Option<std::path::PathBuf> {
    let targets = clipboard_targets()?;
    if is_password_hint(&targets) || !targets.iter().any(|target| target.starts_with("image/")) {
        return None;
    }
    let image = clipboard.get_image().ok()?;
    let png = rgba_to_png(image.width, image.height, image.bytes.into_owned())?;
    write_clipboard_png(&png)
}

/// An image on the Wayland clipboard (read with `wl-paste`), as a PNG file; `None` when there is
/// none, it is a password manager's, or it is over the size bound.
// ponytail: image/png only; a copy offered only as JPEG is not shared. Convert if it is seen.
fn wayland_image() -> Option<std::path::PathBuf> {
    let types = wl_paste(&["--list-types"]).filter(|output| output.status.success())?;
    let types: Vec<String> = String::from_utf8_lossy(&types.stdout)
        .lines()
        .map(str::to_string)
        .collect();
    if is_password_hint(&types) || !types.iter().any(|kind| kind == "image/png") {
        return None;
    }
    let png = wl_paste(&["--type", "image/png"]).filter(|output| output.status.success())?;
    write_clipboard_png(&png.stdout)
}

/// `png` as a private file to send, unless it is over the bound.
fn write_clipboard_png(png: &[u8]) -> Option<std::path::PathBuf> {
    if png.len() as u64 > crate::device_links::webrtc::transfer_manager::MAX_CLIPBOARD_IMAGE_BYTES {
        return None;
    }
    let dir = gtk::glib::user_cache_dir()
        .join("desklink")
        .join("clipboard")
        .join(uuid::Uuid::new_v4().simple().to_string());
    crate::device_links::private_fs::create_dir_all(&dir).ok()?;
    let path = dir.join("clipboard.png");
    debug_log!("[Clipboard] Image copied here: {} bytes of PNG", png.len());
    crate::device_links::private_fs::write(&path, png).ok()?;
    Some(path)
}

impl DaemonWorker {
    pub(super) fn start_clipboard_listener(&self) {
        if !is_webrtc_feature(PACKET_TYPE_CLIPBOARD) {
            return;
        }
        note_started(now_ms());
        let sessions = Arc::clone(&self.sessions);
        let shutdown = Arc::clone(&self.shutdown);
        let errors = Arc::clone(&self.errors);
        thread::spawn(move || {
            // The last local text looked at, whether it was a password (so
            // the selection is asked once per copy, not every second), and
            // when it was first seen.
            let mut examined: Option<(String, bool, u64)> = None;
            // Learn up front whether passwords can be recognised here, so the
            // Clipboard page can say so before anything is copied.
            record_detection(x11rb::connect(None).is_ok());
            revive_watchers();
            // CLIPBOARD-5: a watcher that ended is started again, after 5 s, then 10 s, ... 5 min.
            let mut revive_at = Instant::now() + Duration::from_secs(5);
            let mut revive_wait = Duration::from_secs(5);
            // The owner change last looked at for an image.
            let mut image_gen = OWNER_GEN.load(Ordering::Acquire);
            // Polls a not-ready phone is waited for (CLIPBOARD-11).
            let mut image_retries = 0u8;
            // One connection to the clipboard, kept (a new one every second
            // was most of what an idle DeskLink did), and the owner change
            // last read for text.
            let mut handle: Option<arboard::Clipboard> = None;
            let mut text_gen = u64::MAX;
            let _ = POLLER.set(thread::current());
            let mut pause = poll_pause(true, false);
            while !shutdown.load(Ordering::Acquire) {
                // Woken early by a copy (see `wake_poller`).
                thread::park_timeout(pause);
                if X_ALIVE.load(Ordering::Acquire) && WAYLAND_ALIVE.load(Ordering::Acquire) {
                    revive_wait = Duration::from_secs(5);
                } else if Instant::now() >= revive_at {
                    revive_watchers();
                    revive_at = Instant::now() + revive_wait;
                    revive_wait = (revive_wait * 2).min(Duration::from_secs(300));
                }
                let sharing = crate::device_links::config::app_settings()
                    .peer_pref_anywhere(PeerPref::Clipboard);
                // A copy that could not be checked is asked about again soon.
                let watched = OWNER_WATCHED.load(Ordering::Acquire) && text_gen != read_again();
                pause = poll_pause(sharing, watched);
                if !sharing {
                    handle = None;
                    continue;
                }
                // Nobody to share with and the owner has not changed: there
                // is nothing new to read (the history still records every
                // copy, since a change always passes here).
                let generation = OWNER_GEN.load(Ordering::Acquire);
                if !should_read(
                    OWNER_WATCHED.load(Ordering::Acquire),
                    generation,
                    text_gen,
                    sessions.current_bindings().is_empty(),
                ) {
                    continue;
                }
                text_gen = generation;
                let wayland = WAYLAND_READ.load(Ordering::Acquire);
                let current_text = if wayland {
                    wayland_text()
                } else {
                    if handle.is_none() {
                        handle = arboard::Clipboard::new().ok();
                    }
                    let Some(clipboard) = handle.as_mut() else {
                        continue;
                    };
                    match clipboard.get_text() {
                        Ok(text) => text,
                        Err(arboard::Error::ContentNotAvailable) => String::new(),
                        Err(_) => {
                            handle = None;
                            String::new()
                        }
                    }
                };
                note_current(&current_text);
                forget_examined(&mut examined, &current_text);
                if current_text.is_empty() {
                    // No text: perhaps an image, read once per copy.
                    let generation = OWNER_GEN.load(Ordering::Acquire);
                    if generation != image_gen {
                        image_gen = generation;
                        let seen = now_ms();
                        if !superseded(seen, REMOTE_AT.load(Ordering::Acquire)) {
                            // A Wayland reader's X11 selection may be an old copy: ask Wayland.
                            let path = if wayland {
                                wayland_image()
                            } else {
                                handle.as_mut().and_then(copied_image)
                            };
                            if let Some(path) = path {
                                if send_image(&sessions, &path) && image_retries < 15 {
                                    // A phone was not ready: read it again
                                    // next poll, not lost (CLIPBOARD-11);
                                    // 15 tries bound the re-encoding.
                                    image_retries += 1;
                                    image_gen = u64::MAX;
                                    text_gen = read_again();
                                } else {
                                    image_retries = 0;
                                }
                                if let Some(dir) = path.parent() {
                                    let _ = std::fs::remove_dir_all(dir);
                                }
                            }
                        }
                    }
                    continue;
                }

                let Ok(mut last) = get_last_clipboard().lock() else {
                    continue;
                };
                if *last == current_text {
                    // The clipboard holds what a phone put there: what was
                    // examined before is stale, a re-copy of it must be seen.
                    examined = None;
                    continue;
                }
                // CLIPBOARD-2: a copy made here replaces what the phone put
                // there, so the phone's text copied again later is news.
                last.clear();
                drop(last);
                if examined
                    .as_ref()
                    .is_none_or(|(text, ..)| *text != current_text)
                {
                    let Some(secret) = clipboard_verdict_retrying() else {
                        // Not cached: the next poll asks again, even with
                        // nobody to share with (which would otherwise skip
                        // an unchanged owner).
                        UNCHECKED.store(true, Ordering::Relaxed);
                        text_gen = read_again();
                        continue;
                    };
                    UNCHECKED.store(false, Ordering::Relaxed);
                    let seen = now_ms();
                    if !secret {
                        remember(&current_text, None, None);
                    }
                    if !superseded(seen, REMOTE_AT.load(Ordering::Acquire)) {
                        LOCAL_COPY_AT.store(seen, Ordering::Release);
                    }
                    examined = Some((current_text.clone(), secret, seen));
                }
                // A password, or the text a phone's newer copy replaced (still
                // landing, or it could not be placed): never sent.
                if examined.as_ref().is_some_and(|(_, secret, seen)| {
                    *secret || superseded(*seen, REMOTE_AT.load(Ordering::Acquire))
                }) {
                    continue;
                }

                let settings = crate::device_links::config::app_settings();
                for binding in sessions.current_bindings() {
                    // This phone's own switch (else the computer-wide one).
                    // CLIPBOARD-1: nor to a phone whose handover lacks the
                    // clipboard (its plugin is off): that send is an error.
                    if !settings.shares_clipboard_with(&binding.device_id)
                        || !crate::device_links::features::peer_accepts(
                            &binding.device_id,
                            PACKET_TYPE_CLIPBOARD,
                        )
                    {
                        continue;
                    }
                    let already_sent = LAST_SENT_BY_DEVICE
                        .get_or_init(|| Mutex::new(std::collections::HashMap::new()))
                        .lock()
                        .ok()
                        .and_then(|sent| sent.get(&binding.device_id).cloned())
                        .is_some_and(|sent| sent == current_text);
                    if already_sent {
                        continue;
                    }
                    let paired = sessions
                        .with_session(&binding, |session| {
                            session.pairing.state == PairState::Paired
                        })
                        .unwrap_or(false);
                    if !paired || !sessions.is_current(&binding) {
                        continue;
                    }
                    // Skip a device with no usable transport instead of
                    // retrying it every second. The send would fail on a closed
                    // socket, and because the attempt is only recorded on
                    // success the same text would be retried forever.
                    let has_transport = !binding.link.is_closed()
                        || sessions
                            .feature_transport_snapshot(&binding)
                            .map(|snapshot| snapshot.web_rtc_ready)
                            .unwrap_or(false);
                    if !has_transport {
                        continue;
                    }
                    // Sent only over a ready link, never queued: the copy is
                    // latest-wins, and one queued then dropped was marked sent
                    // and never retried.
                    let mut too_large = false;
                    let result =
                        FeatureTransport::for_binding(&sessions, &binding).and_then(|transport| {
                            if !transport.is_ready() {
                                return Ok(false);
                            }
                            let mut packet = NetworkPacket::new(PACKET_TYPE_CLIPBOARD);
                            packet.set("content", current_text.clone());
                            // Too large for one data-channel message: not
                            // shared, and taken as handled so it is not
                            // retried every second.
                            if !crate::device_links::webrtc::fits_on_wire(&packet) {
                                crate::device_links::limits::log_limited(
                                    "clipboard-size",
                                    "A copied text too large to share was not sent",
                                );
                                too_large = tell_too_large(&binding.device_id);
                                return Ok(true);
                            }
                            transport.send(&packet).map(|()| true)
                        });
                    if let Ok(mut sent) = LAST_SENT_BY_DEVICE
                        .get_or_init(|| Mutex::new(std::collections::HashMap::new()))
                        .lock()
                    {
                        remember_if_sent(&mut sent, &binding.device_id, &current_text, &result);
                    }
                    if too_large {
                        // Said once per copy (marked handled above): the
                        // phone would otherwise never get it, and nobody would know why.
                        push_error(&errors, too_large_words());
                    }
                    match result {
                            Ok(_) => {}
                            // A quiet link is retried on the next poll (nothing is
                            // remembered as sent); telling the person once a second
                            // for the seconds it lasts would be noise.
                            Err(error) if error == crate::device_links::transport::NOT_REACHABLE => {
                                eprintln!("[DeskLink] Clipboard synchronization waiting for the device: {error}");
                            }
                            Err(error) if should_surface_send_error(&error) => {
                                push_error(
                                    &errors,
                                    format!(
                                        "Could not synchronize clipboard over WebRTC: {error}"
                                    ),
                                );
                            }
                            Err(error) => eprintln!(
                                "[DeskLink] Clipboard synchronization waiting for WebRTC recovery: {error}"
                            ),
                        }
                }
            }
        });
    }
}

/// Whether a copy too big for one message is worth telling the person about
/// for this phone: only one that takes the clipboard (a phone with clipboard
/// sharing off is not meant to get anything, so nothing is lost for it).
fn tell_too_large(device_id: &str) -> bool {
    crate::device_links::features::peer_accepts(device_id, PACKET_TYPE_CLIPBOARD)
}

/// What the person is told when a copy is too big for one message.
fn too_large_words() -> String {
    "The text you copied is too large to share with your device, so it stays on this computer."
        .to_string()
}

/// The text on the clipboard now, read the way the poll reads it: Wayland's
/// on compositors where X11's is stale (CLIPBOARD-8). `Ok("")` when there is
/// none.
pub(crate) fn read_text_now() -> Result<String, arboard::Error> {
    if WAYLAND_READ.load(Ordering::Acquire) {
        return Ok(wayland_text());
    }
    match arboard::Clipboard::new().and_then(|mut clipboard| clipboard.get_text()) {
        Err(arboard::Error::ContentNotAvailable) => Ok(String::new()),
        other => other,
    }
}

/// Sends a copied image to every phone with a ready link (the transfer
/// keeps its own snapshot, so `path` may go right after).
///
/// Only to a phone that shares the clipboard and takes it (CLIPBOARD-3).
/// True when a paired, sharing phone was not ready: the copy is then looked
/// at again on the next poll (CLIPBOARD-11).
fn send_image(
    sessions: &Arc<crate::device_links::core::DeviceManager>,
    path: &std::path::Path,
) -> bool {
    let settings = crate::device_links::config::app_settings();
    let mut waiting = false;
    for binding in sessions.current_bindings() {
        let paired = sessions
            .with_session(&binding, |session| {
                session.pairing.state == PairState::Paired
            })
            .unwrap_or(false);
        if !paired
            || !sessions.is_current(&binding)
            || !settings.shares_clipboard_with(&binding.device_id)
            || !crate::device_links::features::peer_accepts(
                &binding.device_id,
                PACKET_TYPE_CLIPBOARD,
            )
        {
            continue;
        }
        let result = FeatureTransport::for_binding(sessions, &binding).and_then(|transport| {
            if transport.is_ready() {
                transport.send_clipboard_image(path)
            } else {
                waiting = true;
                Ok(())
            }
        });
        match result {
            Ok(()) => debug_log!("[Clipboard] Image sent to {}", binding.device_id),
            Err(error) => debug_log!(
                "[Clipboard] Image not sent to {}: {error}",
                binding.device_id
            ),
        }
    }
    waiting
}

/// Records `text` as sent to `device_id` only when it really went.
fn remember_if_sent(
    sent: &mut std::collections::HashMap<String, String>,
    device_id: &str,
    text: &str,
    result: &Result<bool, String>,
) {
    if matches!(result, Ok(true)) {
        sent.insert(device_id.to_string(), text.to_string());
    }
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
    fn a_phone_with_clipboard_sharing_off_is_not_told_about_a_copy_too_large() {
        use crate::device_links::features::{forget_peer_profile, record_peer_profile};
        let on = vec![
            PACKET_TYPE_CLIPBOARD.to_string(),
            "desklink.ping".to_string(),
        ];
        let without = vec!["desklink.ping".to_string()];
        record_peer_profile("clip-on-phone", &on, &on);
        record_peer_profile("clip-off-phone", &without, &without);
        assert!(tell_too_large("clip-on-phone"));
        assert!(!tell_too_large("clip-off-phone"));
        forget_peer_profile("clip-on-phone");
        forget_peer_profile("clip-off-phone");
    }

    /// CLIPBOARD-1/2/3: the poll and the image send both ask whether the
    /// phone takes the clipboard, and a copy made here clears what a phone
    /// put there.
    #[test]
    fn copies_go_only_to_phones_that_take_them_and_a_local_copy_clears_the_last() {
        let source = crate::source_scan::production(include_str!("clipboard.rs"));
        assert!(
            source.matches("peer_accepts(").count() >= 3,
            "text, image, too-large"
        );
        let image = source.split("fn send_image(").nth(1).unwrap();
        let image = image.split("\nfn ").next().unwrap();
        assert!(image.contains("shares_clipboard_with") && image.contains("peer_accepts"));
        assert!(source.contains("last.clear();"));
    }

    #[test]
    fn the_poll_rests_longer_with_sharing_off() {
        assert_eq!(poll_pause(true, false), Duration::from_secs(1));
        assert!(poll_pause(false, false) > poll_pause(true, false));
    }

    /// With the owner watch waking it on every copy, the poll's own pace is
    /// only a safety net: an idle computer is not woken every second.
    #[test]
    fn a_watched_clipboard_is_not_polled_every_second() {
        assert!(poll_pause(true, true) >= Duration::from_secs(10));
        assert!(poll_pause(false, true) > poll_pause(true, false));
    }

    #[test]
    fn a_copy_past_one_message_is_refused_with_words_the_person_sees() {
        let mut packet = NetworkPacket::new(PACKET_TYPE_CLIPBOARD);
        packet.set("content", "x".repeat(100_000));
        assert!(!crate::device_links::webrtc::fits_on_wire(&packet));
        assert!(too_large_words().contains("too large"));
    }

    #[test]
    fn a_dead_owner_watch_sends_the_poll_back_to_reading() {
        {
            let _watching = Watching::begin();
            assert!(OWNER_WATCHED.load(Ordering::Acquire));
            assert!(!should_read(true, 1, 1, true), "trusted while it runs");
        }
        // The watcher ended: nothing is believed any more.
        assert!(!OWNER_WATCHED.load(Ordering::Acquire));
        assert!(should_read(
            OWNER_WATCHED.load(Ordering::Acquire),
            1,
            1,
            true
        ));
        // A panicking watcher clears it too.
        let _ = std::panic::catch_unwind(|| {
            let _watching = Watching::begin();
            panic!("the watch fell over");
        });
        assert!(!OWNER_WATCHED.load(Ordering::Acquire));
    }

    #[test]
    fn an_idle_clipboard_is_not_read_until_it_changes() {
        // Watched, nobody to share with, no change: not read.
        assert!(!should_read(true, 4, 4, true));
        // A change, a phone, or no watch at all: read.
        assert!(should_read(true, 5, 4, true), "the owner changed");
        assert!(should_read(true, 4, 4, false), "a device is connected");
        assert!(should_read(false, 4, 4, true), "no owner watch to trust");
        assert!(should_read(true, 0, u64::MAX, true), "the first look");
    }

    #[test]
    fn a_copy_counts_as_sent_only_after_a_real_send() {
        let mut sent = std::collections::HashMap::new();
        remember_if_sent(&mut sent, "phone", "a", &Ok(false));
        assert!(sent.is_empty(), "not ready: tried again later");
        remember_if_sent(
            &mut sent,
            "phone",
            "a",
            &Err("Session link is closed".into()),
        );
        assert!(sent.is_empty(), "failed: tried again later");
        remember_if_sent(&mut sent, "phone", "a", &Ok(true));
        assert_eq!(sent.get("phone").map(String::as_str), Some("a"));
    }

    fn item(text: &str) -> ClipboardItem {
        ClipboardItem {
            text: text.into(),
            from: None,
            device: None,
            at: 0,
        }
    }

    #[test]
    fn unpairing_a_phone_takes_its_items_out_of_the_history() {
        let _globals = clipboard_globals();
        let id = format!("clip-12d-{}", std::process::id());
        remember(&format!("secret-{id}"), Some("Pixel"), Some(&id));
        remember(&format!("mine-{id}"), None, None);
        forget_sent_to(&id);
        let texts: Vec<String> = history().into_iter().map(|item| item.text).collect();
        assert!(!texts.contains(&format!("secret-{id}")));
        assert!(texts.contains(&format!("mine-{id}")));
    }

    #[test]
    fn the_history_keeps_the_newest_twenty_once_each() {
        let mut history = std::collections::VecDeque::new();
        for n in 0..25 {
            push_history(&mut history, item(&n.to_string()));
        }
        assert_eq!(history.len(), HISTORY_LEN);
        assert_eq!(history.front().unwrap().text, "24");
        assert_eq!(history.back().unwrap().text, "5");

        // Copied again: moved to the top, not listed twice.
        push_history(&mut history, item("10"));
        assert_eq!(history.len(), HISTORY_LEN);
        assert_eq!(history.front().unwrap().text, "10");
        assert_eq!(history.iter().filter(|known| known.text == "10").count(), 1);

        push_history(&mut history, item("  "));
        assert_eq!(
            history.front().unwrap().text,
            "10",
            "blank text is not listed"
        );
    }

    #[test]
    fn a_phone_copy_is_never_sent_back_over_by_older_desk_text() {
        // Desk text seen before the phone's copy arrived, or while it was
        // landing, is older: not sent (it would overwrite the phone's copy).
        assert!(superseded(1_000, 2_000));
        assert!(superseded(2_500, 2_000), "still landing");
        // Copied here after the phone's copy landed: a new copy to share.
        assert!(!superseded(2_000 + SETTLE_MS, 2_000));
        assert!(!superseded(5, 0), "no phone copy yet");
    }

    #[test]
    fn images_round_trip_through_png_and_large_ones_are_scaled() {
        let rgba: Vec<u8> = (0..4 * 3 * 2).map(|n| n as u8).collect();
        let png = rgba_to_png(3, 2, rgba.clone()).unwrap();
        assert!(is_png(&png));
        assert_eq!(image_to_rgba(&png), Some((3, 2, rgba)));
        assert!(!is_png(b"GIF89a"));
        let big = rgba_to_png(5000, 10, vec![255; 5000 * 10 * 4]).unwrap();
        let (width, height, _) = image_to_rgba(&big).unwrap();
        assert_eq!((width, height), (4096, 8), "long side capped, shape kept");
    }

    /// C1: a picture over the bound is refused, and nothing in this file hands
    /// the raw bytes to GTK to decode unbounded on the main loop.
    #[test]
    fn a_picture_over_the_bound_is_never_decoded() {
        // A PNG header claiming 6000 x 6000 (36 Mpx, over the 32 Mpx bound).
        let mut png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13];
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&6000u32.to_be_bytes());
        png.extend_from_slice(&6000u32.to_be_bytes());
        png.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(image_to_rgba(&png), None);
        let production = crate::source_scan::production(include_str!("clipboard.rs"));
        assert!(!production.contains("Texture::from_bytes"));
    }

    /// A phone's photo arrives as JPEG (F3): recognised and decoded too.
    #[test]
    fn a_jpeg_photo_is_recognised_and_decoded() {
        use gtk::gdk_pixbuf::{Colorspace, Pixbuf};
        let pixbuf = Pixbuf::new(Colorspace::Rgb, false, 8, 6, 4).unwrap();
        pixbuf.fill(0x3366_99ff);
        let jpeg = pixbuf.save_to_bufferv("jpeg", &[]).unwrap();
        assert!(is_jpeg(&jpeg) && !is_png(&jpeg));
        let (width, height, rgba) = image_to_rgba(&jpeg).unwrap();
        assert_eq!((width, height, rgba.len()), (6, 4, 6 * 4 * 4));
        assert!(!is_jpeg(b"\x89PNG"));
    }

    #[test]
    fn an_unanswered_question_withholds_the_clipboard_but_no_display_does_not() {
        let plain = vec!["text/plain".to_string()];
        let marked = vec![PASSWORD_HINT.to_string()];
        assert_eq!(verdict_of(Some(&plain), Some(true)), Some(false));
        assert_eq!(verdict_of(Some(&marked), Some(true)), Some(true));
        // Not decided: neither shared nor remembered as checked (the loop
        // asks again, after a second, and shows "couldn't check it").
        assert_eq!(verdict_of(None, Some(true)), None, "timeout");
        assert_eq!(verdict_of(None, None), None, "not yet known");
        assert_eq!(
            verdict_of(None, Some(false)),
            Some(false),
            "no display to ask"
        );
    }

    /// The tests that move the shared clipboard clocks take turns.
    fn clipboard_globals() -> std::sync::MutexGuard<'static, ()> {
        static TURN: Mutex<()> = Mutex::new(());
        TURN.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The owner's report: copying the same text on the phone a second time
    /// (after the computer's clipboard held something else) was dropped as
    /// "unchanged", because it was compared with the last text a phone placed.
    #[test]
    fn the_same_text_copied_again_on_the_phone_is_placed_again() {
        let _globals = clipboard_globals();
        let text = format!("copy-me-{}", uuid::Uuid::new_v4().simple());
        assert_eq!(
            clipboard_from_phone(&text, "Pixel", None),
            "placed on the clipboard"
        );
        // A duplicate delivery of that very copy is skipped...
        assert_eq!(
            clipboard_from_phone(&text, "Pixel", None),
            "unchanged: just placed"
        );
        // ...but, a few seconds later and after the computer copied
        // something else, the phone copying it again is news.
        note_current("something copied at this computer");
        if let Ok(mut placed) = PLACED.lock() {
            placed.1 = now_ms().saturating_sub(DUPLICATE_WITHIN_MS + 1000);
        }
        assert_eq!(
            clipboard_from_phone(&text, "Pixel", None),
            "placed on the clipboard"
        );
        // The history lists it once, newest first.
        let listed: Vec<_> = history()
            .into_iter()
            .filter(|item| item.text == text)
            .collect();
        assert_eq!(listed.len(), 1);
        assert_eq!(history()[0].text, text);
        assert_eq!(history()[0].from.as_deref(), Some("Pixel"));
    }

    /// `clipboard.connect` only fills an empty clipboard: it never replaces
    /// what the computer holds, however new it says it is (a desk that had
    /// just started put the owner's phone's old copy over the laptop's).
    #[test]
    fn a_connect_snapshot_only_fills_an_empty_clipboard() {
        let _globals = clipboard_globals();
        let text = format!("connect-{}", uuid::Uuid::new_v4().simple());
        note_current(&text);
        assert_eq!(
            clipboard_from_phone(&text, "Pixel", Some(Some(now_ms() + 10_000))),
            "unchanged",
            "already the clipboard"
        );
        // Different text, the desk holds something: never placed, even
        // stamped long after the desk's last change.
        note_current("something else");
        assert_eq!(
            clipboard_from_phone(&text, "Pixel", Some(Some(now_ms() + 60_000))),
            "ignored: this computer's clipboard is not empty"
        );
        // A desk just restarted (nothing seen yet) holding anything the
        // probe sees, and an old phone build stamping the time it read its
        // clipboard (after the restart): not placed.
        if let Ok(mut current) = CURRENT.lock() {
            *current = None;
        }
        TEST_CLIPBOARD_EMPTY.store(false, Ordering::Release);
        assert_eq!(
            clipboard_from_phone(&text, "Pixel", Some(Some(now_ms()))),
            "ignored: this computer's clipboard is not empty"
        );
        // Nothing at all on the clipboard: filled.
        TEST_CLIPBOARD_EMPTY.store(true, Ordering::Release);
        assert_eq!(
            clipboard_from_phone(&text, "Pixel", Some(None)),
            "placed on the clipboard"
        );
        TEST_CLIPBOARD_EMPTY.store(false, Ordering::Release);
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

    #[test]
    fn a_live_copy_is_placed_but_not_one_made_before_the_desk_started() {
        let _globals = clipboard_globals();
        note_current("what the desk holds");
        LOCAL_COPY_AT.store(0, Ordering::Release);
        let started = now_ms();
        note_started(started);
        assert_eq!(
            clipboard_from_phone_at(
                &format!("live-{}", uuid::Uuid::new_v4().simple()),
                "Pixel",
                None,
                Some(started + 1_000),
                None,
            ),
            "placed on the clipboard"
        );
        assert_eq!(
            clipboard_from_phone_at(
                &format!("before-{}", uuid::Uuid::new_v4().simple()),
                "Pixel",
                None,
                Some(started - 60_000),
                None,
            ),
            "ignored: older than a copy made at this computer"
        );
        LOCAL_COPY_AT.store(0, Ordering::Release);
    }

    /// W11: a plain copy that carries `copiedAt` is ordered by it against the
    /// copies made at this computer; without it, or close in time, it is news.
    #[test]
    fn a_late_copy_does_not_replace_a_newer_copy_made_here() {
        let _globals = clipboard_globals();
        let base = now_ms();
        LOCAL_COPY_AT.store(base, Ordering::Release);
        let text = |tag: &str| format!("{tag}-{}", uuid::Uuid::new_v4().simple());
        let (old, near, none) = (text("old"), text("near"), text("none"));
        assert_eq!(
            clipboard_from_phone_at(&old, "Pixel", None, Some(base - 60_000), None),
            "ignored: older than a copy made at this computer",
            "made a minute before the desk's copy"
        );
        assert_eq!(
            clipboard_from_phone_at(&near, "Pixel", None, Some(base - 2_000), None),
            "placed on the clipboard",
            "within the clock skew"
        );
        assert_eq!(
            clipboard_from_phone_at(&none, "Pixel", None, None, None),
            "placed on the clipboard",
            "an older phone says nothing: news"
        );
        let newer = text("newer");
        assert_eq!(
            clipboard_from_phone_at(&newer, "Pixel", None, Some(base + 5_000), None),
            "placed on the clipboard"
        );
        LOCAL_COPY_AT.store(0, Ordering::Release);
    }

    /// The desk never sends `clipboard.connect`, so it cannot claim a newer
    /// copy than it has: what it sends is a plain copy, with no time.
    #[test]
    fn the_desk_sends_plain_clipboard_packets_only() {
        let sources = [include_str!("clipboard.rs"), include_str!("commands.rs")];
        for source in sources {
            let production = &crate::source_scan::production(source);
            assert!(!production.contains("NetworkPacket::new(PACKET_TYPE_CLIPBOARD_CONNECT"));
            assert!(!production.contains(
                "NetworkPacket::new(crate::device_links::packet::PACKET_TYPE_CLIPBOARD_CONNECT"
            ));
        }
    }

    /// The phone's real bodies (`clipboard_bodies.json`, built by the phone's
    /// own code) through the real incoming path, ordered by `copiedAt` with
    /// the 10 s skew margin.
    #[test]
    fn the_phones_clipboard_bodies_are_ordered_by_when_they_were_copied() {
        let _globals = clipboard_globals();
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../../../testdata/clipboard_bodies.json")).unwrap();
        for case in fixture["cases"].as_array().unwrap() {
            let name = case["name"].as_str().unwrap();
            let now = now_ms();
            let kind = case["type"].as_str().unwrap();
            // The body as the phone builds it: only the expected keys.
            let mut packet = NetworkPacket::new(kind);
            let before = |key: &str| case[key].as_i64().map(|ms| (now as i64 - ms).max(0) as u64);
            for key in case["expectKeys"].as_array().unwrap() {
                match key.as_str().unwrap() {
                    "content" => packet.set("content", case["content"].as_str().unwrap()),
                    "copiedAt" => {
                        let at = before("copiedAtMsBeforeNow")
                            .or_else(|| before("timestampMsBeforeNow"))
                            .unwrap();
                        packet.set("copiedAt", at);
                    }
                    "timestamp" => packet.set("timestamp", before("timestampMsBeforeNow").unwrap()),
                    _ => {}
                }
            }
            if case["copiedAtEqualsTimestamp"].as_bool() == Some(true) {
                assert_eq!(
                    packet.get_i64("copiedAt"),
                    packet.get_i64("timestamp"),
                    "{name}"
                );
            }
            if kind == "desklink.share.request" {
                // An image offer: the contract is the key set; the desk reads
                // its `copiedAt` where the picture is placed.
                assert!(packet.body.contains_key("copiedAt"), "{name}");
                continue;
            }
            let content = case["content"].as_str().unwrap();
            let reset = |desk_copy_ago_ms: u64| {
                if let Ok(mut placed) = PLACED.lock() {
                    placed.1 = 0;
                }
                note_current("what the desk holds");
                LOCAL_COPY_AT.store(now.saturating_sub(desk_copy_ago_ms), Ordering::Release);
            };
            if kind == "desklink.clipboard.connect" {
                // Never over what the desk holds, however new; fills an empty one.
                reset(60_000);
                assert_eq!(
                    apply_phone_packet(&packet, "Pixel", None),
                    Ok("ignored: this computer's clipboard is not empty"),
                    "{name}: the desk holds something"
                );
                if let Ok(mut current) = CURRENT.lock() {
                    *current = None;
                }
                TEST_CLIPBOARD_EMPTY.store(true, Ordering::Release);
                assert_eq!(
                    apply_phone_packet(&packet, "Pixel", None),
                    Ok("placed on the clipboard"),
                    "{name}: an empty clipboard"
                );
                TEST_CLIPBOARD_EMPTY.store(false, Ordering::Release);
                continue;
            }
            // The desk copied just now: a phone copy made 5 s earlier is
            // within the skew margin and placed; one made 2 minutes earlier
            // lost, unless it was clamped to now.
            reset(0);
            let outcome = apply_phone_packet(&packet, "Pixel", None).unwrap();
            let age = case["copiedAtMsBeforeNow"].as_i64().unwrap().max(0) as u64;
            if age + 500 > CLOCK_SKEW_MS && age > 0 {
                assert_eq!(
                    outcome, "ignored: older than a copy made at this computer",
                    "{name}"
                );
            } else {
                assert_eq!(outcome, "placed on the clipboard", "{name}");
            }
            // The desk copied long before the phone: always placed.
            reset(600_000);
            assert_eq!(
                apply_phone_packet(&packet, "Pixel", None),
                Ok("placed on the clipboard"),
                "{name}: nothing newer at the desk"
            );
            assert!(history().iter().any(|item| item.text == content), "{name}");
        }
        LOCAL_COPY_AT.store(0, Ordering::Release);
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

    /// Packet arrival to the clipboard being set, over a real X11 display (a
    /// dedicated Xvfb named by `DESKLINK_TEST_DISPLAY`; never the real
    /// session). The test re-runs itself with `DISPLAY` set, because `arboard`
    /// reads it from the environment of the whole process. Prints the
    /// latencies (run with `--nocapture`).
    #[test]
    fn a_phones_copy_reaches_a_real_x11_clipboard_within_a_second() {
        const CHILD: &str = "DESKLINK_CLIPBOARD_LATENCY_CHILD";
        let name = "device_links::daemon::clipboard::tests::a_phones_copy_reaches_a_real_x11_clipboard_within_a_second";
        if std::env::var_os(CHILD).is_none() {
            let Some(display) = std::env::var_os("DESKLINK_TEST_DISPLAY") else {
                // A green run must mean it ran: only the explicit opt-out skips.
                assert!(
                    std::env::var_os("DESKLINK_TEST_NO_DISPLAY").is_some_and(|v| !v.is_empty()),
                    "{name}: DESKLINK_TEST_DISPLAY names no dedicated display (set \
                     DESKLINK_TEST_NO_DISPLAY=1 to skip this test on purpose)"
                );
                eprintln!("SKIPPED {name}: DESKLINK_TEST_NO_DISPLAY is set");
                return;
            };
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args([name, "--exact", "--nocapture", "--test-threads=1"])
                .env(CHILD, "1")
                .env("DISPLAY", display)
                .env_remove("WAYLAND_DISPLAY")
                .output()
                .unwrap();
            let text = String::from_utf8_lossy(&output.stdout);
            eprintln!("{text}");
            assert!(
                output.status.success(),
                "{text}\n{}",
                String::from_utf8_lossy(&output.stderr)
            );
            return;
        }
        let mut reader = arboard::Clipboard::new().expect("an X11 display");
        let mut latencies = Vec::new();
        for round in 0..5 {
            let text = format!("latency-{round}-{}", uuid::Uuid::new_v4().simple());
            // Move the clock past the duplicate window between rounds.
            if let Ok(mut placed) = PLACED.lock() {
                placed.1 = 0;
            }
            let started = std::time::Instant::now();
            assert_eq!(
                clipboard_from_phone(&text, "Pixel", None),
                "placed on the clipboard"
            );
            let in_history = started.elapsed();
            let landed = loop {
                if reader.get_text().is_ok_and(|now| now == text) {
                    break started.elapsed();
                }
                assert!(
                    started.elapsed() < std::time::Duration::from_secs(5),
                    "{text} never landed"
                );
                thread::sleep(Duration::from_millis(1));
            };
            println!(
                "round {round}: history {:.1} ms, clipboard {:.1} ms",
                in_history.as_secs_f64() * 1000.0,
                landed.as_secs_f64() * 1000.0
            );
            latencies.push(landed);
        }
        let worst = latencies.iter().max().copied().unwrap();
        assert!(worst < Duration::from_secs(1), "{worst:?}");
    }

    /// An undecided copy is looked at again at the next poll even with nobody
    /// connected and the owner unchanged.
    #[test]
    fn an_undecided_copy_is_read_again_with_nobody_connected() {
        let generation = 7;
        assert!(
            !should_read(true, generation, generation, true),
            "decided: idle"
        );
        assert!(
            should_read(true, generation, read_again(), true),
            "undecided: again"
        );
    }

    #[test]
    fn password_manager_items_are_recognised_by_their_hint() {
        let plain = vec!["TARGETS".to_string(), "UTF8_STRING".to_string()];
        assert!(!is_password_hint(&plain));
        let mut secret = plain.clone();
        secret.push(PASSWORD_HINT.to_string());
        assert!(is_password_hint(&secret));
    }

    /// Copy A (sent), a phone's copy B arrives, copy A again: the second A is
    /// a new copy and must be examined and sent again, not skipped for ever
    /// because the first one was.
    #[test]
    fn copying_the_same_text_again_after_a_phones_copy_is_sent_again() {
        let mut examined = Some(("A".to_string(), false, 100u64));
        // The clipboard now holds B (what a phone sent): A is forgotten.
        forget_examined(&mut examined, "B");
        assert!(examined.is_none());
        // The same text still on the clipboard keeps its verdict.
        let mut same = Some(("A".to_string(), false, 100u64));
        forget_examined(&mut same, "A");
        assert!(same.is_some());
        // And what was sent to each phone is cleared by a phone's copy.
        let sent = LAST_SENT_BY_DEVICE.get_or_init(|| Mutex::new(Default::default()));
        sent.lock().unwrap().insert("phone-x".into(), "A".into());
        forget_sent_texts();
        assert!(!sent.lock().unwrap().contains_key("phone-x"));
    }
}
