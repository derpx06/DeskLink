//! The Windows clipboard. What is shared, with whom and when is `daemon/clipboard.rs`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::System::DataExchange::{
    AddClipboardFormatListener, CloseClipboard, CountClipboardFormats, GetClipboardData,
    IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW,
};
use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DispatchMessageW, GetMessageW, KillTimer, SetTimer, HWND_MESSAGE, MSG,
    WM_CLIPBOARDUPDATE, WM_TIMER,
};

use super::wide;
use crate::device_links::daemon::clipboard::{
    changed, is_password_hint, record_detection, rgba_to_png, unread, Watching, PASSWORD_HINT,
};

/// Formats an app adds to keep a copy out of clipboard tools: there at all, or there with the value 0.
const KEEP_OUT: [&str; 2] = [
    "ExcludeClipboardContentFromMonitorProcessing",
    "Clipboard Viewer Ignore",
];
const KEEP_OUT_WHEN_ZERO: [&str; 2] = ["CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"];
const CF_DIB: u32 = 8;
const CF_DIBV5: u32 = 17;

/// Another app may hold the clipboard for a moment.
const TRIES: u32 = 10;
const TRY_AGAIN: Duration = Duration::from_millis(20);
/// A copy is read this long after the last word about it. An app copies in steps, each of them told: read in between, the
/// clipboard is closed to it, and Windows PowerShell could not copy more than 1 MB at all.
const SETTLED_MS: u32 = 200;

fn format(name: &str) -> u32 {
    // SAFETY: a NUL-terminated name.
    unsafe { RegisterClipboardFormatW(wide(name).as_ptr()) }
}

fn has(format: u32) -> bool {
    // SAFETY: a plain query.
    format != 0 && unsafe { IsClipboardFormatAvailable(format) } != 0
}

/// Runs `body` with the clipboard open.
fn opened<T>(body: impl FnOnce() -> T) -> Option<T> {
    for _ in 0..TRIES {
        // SAFETY: opened for this thread and closed below.
        if unsafe { OpenClipboard(std::ptr::null_mut()) } != 0 {
            let out = body();
            unsafe { CloseClipboard() };
            return Some(out);
        }
        std::thread::sleep(TRY_AGAIN);
    }
    None
}

/// The first four bytes of a format on the open clipboard.
fn number(format: u32) -> Option<u32> {
    // SAFETY: the clipboard is open; its memory is read while locked, within its size.
    unsafe {
        let data: HANDLE = GetClipboardData(format);
        if data.is_null() || GlobalSize(data) < 4 {
            return None;
        }
        let at = GlobalLock(data);
        if at.is_null() {
            return None;
        }
        let value = at.cast::<u32>().read_unaligned();
        GlobalUnlock(data);
        Some(value)
    }
}

pub(crate) fn can_tell_passwords() -> bool {
    true
}

/// What is on the clipboard, in the names the shared rules know; `None` while another app holds it.
pub(crate) fn kinds() -> Option<Vec<String>> {
    record_detection(true);
    let secret = KEEP_OUT.iter().any(|name| has(format(name)))
        || match KEEP_OUT_WHEN_ZERO
            .map(format)
            .into_iter()
            .filter(|format| has(*format))
            .collect::<Vec<_>>()
        {
            marks if marks.is_empty() => false,
            marks => opened(|| marks.into_iter().any(|mark| number(mark) == Some(0)))?,
        };
    let mut kinds = Vec::new();
    if secret {
        kinds.push(PASSWORD_HINT.to_string());
    }
    if has(CF_DIB) || has(CF_DIBV5) || has(format("PNG")) {
        kinds.push("image/png".to_string());
    }
    Some(kinds)
}

pub(crate) fn is_empty() -> bool {
    // SAFETY: a plain query.
    unsafe { CountClipboardFormats() == 0 }
}

static WATCHED: AtomicBool = AtomicBool::new(false);

pub(crate) fn watching() -> bool {
    WATCHED.load(Ordering::Acquire)
}

/// Starts the watcher when it is not running: Windows tells a hidden window about every copy.
pub(crate) fn watch() {
    if WATCHED.swap(true, Ordering::AcqRel) {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("desklink-clip-watch".into())
        .spawn(|| {
            struct Ended;
            impl Drop for Ended {
                fn drop(&mut self) {
                    WATCHED.store(false, Ordering::Release);
                }
            }
            let _ended = Ended;
            // SAFETY: a message-only window of a system class, used on this thread only.
            unsafe {
                let window = CreateWindowExW(
                    0,
                    wide("STATIC").as_ptr(),
                    std::ptr::null(),
                    0,
                    0,
                    0,
                    0,
                    0,
                    HWND_MESSAGE,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                );
                if window.is_null() || AddClipboardFormatListener(window) == 0 {
                    eprintln!(
                        "[DeskLink] {}",
                        super::last_error("The clipboard cannot be watched; it is polled instead")
                    );
                    return;
                }
                let _watching = Watching::begin();
                let mut message: MSG = std::mem::zeroed();
                while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
                    match message.message {
                        // Set again, the timer starts anew.
                        WM_CLIPBOARDUPDATE if SetTimer(window, 1, SETTLED_MS, None) == 0 => {
                            changed();
                        }
                        WM_TIMER => {
                            KillTimer(window, 1);
                            changed();
                        }
                        _ => {}
                    }
                    DispatchMessageW(&message);
                }
            }
        });
    if spawned.is_err() {
        WATCHED.store(false, Ordering::Release);
    }
}

/// Reads with `get`, trying again while another app holds the clipboard. When it holds it to the end, the poll is told
/// that this copy is still to be read.
fn read<T>(
    mut get: impl FnMut(&mut arboard::Clipboard) -> Result<T, arboard::Error>,
) -> Result<T, arboard::Error> {
    for _ in 0..TRIES {
        match arboard::Clipboard::new().and_then(|mut clipboard| get(&mut clipboard)) {
            Err(arboard::Error::ClipboardOccupied) => std::thread::sleep(TRY_AGAIN),
            other => return other,
        }
    }
    unread();
    Err(arboard::Error::ClipboardOccupied)
}

#[derive(Default)]
pub(crate) struct Reader;

impl Reader {
    pub(crate) fn text(&mut self) -> Option<String> {
        match read(|clipboard| clipboard.get_text()) {
            Err(arboard::Error::ContentNotAvailable) => Some(String::new()),
            other => other.ok(),
        }
    }

    pub(crate) fn image(&mut self) -> Option<Vec<u8>> {
        let Some(kinds) = kinds() else {
            unread();
            return None;
        };
        if is_password_hint(&kinds) || !kinds.iter().any(|kind| kind.starts_with("image/")) {
            return None;
        }
        let image = read(|clipboard| clipboard.get_image()).ok()?;
        rgba_to_png(image.width, image.height, image.bytes.into_owned())
    }
}

pub(crate) fn text_now() -> Result<String, String> {
    match arboard::Clipboard::new().and_then(|mut clipboard| clipboard.get_text()) {
        Err(arboard::Error::ContentNotAvailable) => Ok(String::new()),
        other => other.map_err(|error| error.to_string()),
    }
}

/// Tries `set` until the clipboard is free, or `wanted` says it is no longer needed.
fn place(
    wanted: &dyn Fn() -> bool,
    mut set: impl FnMut(&mut arboard::Clipboard) -> Result<(), arboard::Error>,
) -> bool {
    for _ in 0..TRIES {
        if !wanted() {
            return false;
        }
        match arboard::Clipboard::new().and_then(|mut clipboard| set(&mut clipboard)) {
            Ok(()) => return true,
            Err(error) => debug_log!("[Clipboard] Not placed yet: {error}"),
        }
        std::thread::sleep(TRY_AGAIN);
    }
    let message = "Another app is using the clipboard, so what your device copied is not on it. Copy it again there, or \
                   take it from the clipboard history here."
        .to_string();
    eprintln!("[DeskLink] {message}");
    crate::device_links::webrtc::capture::notify(
        crate::device_links::daemon::DaemonEvent::DeskNotice { message },
    );
    false
}

pub(crate) fn place_text(content: &str, latest: &dyn Fn() -> bool) {
    place(latest, |clipboard| clipboard.set_text(content));
}

pub(crate) fn place_image(_png: Vec<u8>, width: usize, height: usize, rgba: Vec<u8>, landed: fn()) {
    let image = || arboard::ImageData {
        width,
        height,
        bytes: rgba.as_slice().into(),
    };
    if place(&|| true, |clipboard| clipboard.set_image(image())) {
        landed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clipboard_held_for_a_moment_is_read_after_all() {
        let mut tries = 0;
        let got = read(|_| {
            tries += 1;
            if tries < 3 {
                Err(arboard::Error::ClipboardOccupied)
            } else {
                Ok(tries)
            }
        });
        assert_eq!(got.ok(), Some(3));
    }
}
