//! Which desktop has the keyboard: the person's own, or one of Windows' (the lock screen, a permission prompt). A thread
//! can press keys on, and see, only the desktop it is attached to.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{GENERIC_ALL, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, GetDC,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT, DIB_RGB_COLORS,
    HBITMAP, HDC, SRCCOPY,
};
use windows_sys::Win32::System::RemoteDesktop::{
    WTSFreeMemory, WTSQuerySessionInformationW, WTSSessionInfoEx, WTSINFOEXW, WTS_CURRENT_SESSION,
    WTS_SESSIONSTATE_LOCK,
};
use windows_sys::Win32::System::StationsAndDesktops::{
    CloseDesktop, GetThreadDesktop, GetUserObjectInformationW, OpenInputDesktop, SetThreadDesktop,
    HDESK, UOI_NAME,
};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DrawIconEx, GetCursorInfo, GetIconInfo, CURSORINFO, CURSOR_SHOWING, DI_NORMAL, ICONINFO,
};

/// A press this soon after another desktop came up was meant for what was there before.
const SETTLE: Duration = Duration::from_millis(600);

/// No word from the watching thread for this long: what is in front may have changed unseen.
const STALE: Duration = Duration::from_millis(250);

struct Front {
    name: String,
    since: Instant,
    /// How many desktops have been in front.
    number: u64,
    looked: Instant,
}

/// The desktop in front, as the threads of one connection last saw it.
#[derive(Clone)]
pub(super) struct InFront(Arc<Mutex<Front>>);

impl InFront {
    pub(super) fn new() -> Self {
        let long_ago = Instant::now()
            .checked_sub(SETTLE)
            .unwrap_or_else(Instant::now);
        Self(Arc::new(Mutex::new(Front {
            name: PERSONS.to_string(),
            since: long_ago,
            number: 1,
            looked: long_ago,
        })))
    }

    fn saw(&self, name: &str) {
        if let Ok(mut front) = self.0.lock() {
            if front.name != name {
                front.name = name.to_string();
                front.since = Instant::now();
                front.number += 1;
            }
        }
    }

    /// The watching thread knows what is in front now.
    pub(super) fn looked(&self) {
        if let Ok(mut front) = self.0.lock() {
            front.looked = Instant::now();
        }
    }

    /// Which desktop it is, counted, and whether it is one of Windows' own.
    pub(super) fn now(&self) -> (u64, bool) {
        self.0
            .lock()
            .map_or((0, true), |front| (front.number, front.name != PERSONS))
    }

    pub(super) fn is_clock(&self) -> bool {
        self.0.lock().is_ok_and(|front| front.name == CLOCK)
    }

    /// Whether a press can have been meant for what is in front: that has been there a moment, and a person who saw one of
    /// Windows' own screens (`seen`) saw this one.
    pub(super) fn may_press(&self, seen: Option<u64>) -> bool {
        self.0.lock().is_ok_and(|front| {
            front.since.elapsed() >= SETTLE
                && front.looked.elapsed() < STALE
                && (front.name == PERSONS || seen == Some(front.number))
        })
    }
}

const PERSONS: &str = "Default";

/// The lock screen's clock. It lies on the person's desktop, and only the page behind it, with the password, on Windows' own.
const CLOCK: &str = "Default, locked";

static LOCKED: AtomicBool = AtomicBool::new(false);

/// Asks whether the person in front has locked the computer.
pub(super) fn look_at_lock() {
    let (mut about, mut size): (*mut WTSINFOEXW, u32) = (std::ptr::null_mut(), 0);
    // SAFETY: valid out pointers; what Windows gave is of the size it says and freed once.
    unsafe {
        let out = (&raw mut about).cast();
        if WTSQuerySessionInformationW(
            std::ptr::null_mut(),
            WTS_CURRENT_SESSION,
            WTSSessionInfoEx,
            out,
            &mut size,
        ) == 0
        {
            return;
        }
        if size as usize >= std::mem::size_of::<WTSINFOEXW>() && (*about).Level == 1 {
            let flags = (*about).Data.WTSInfoExLevel1.SessionFlags;
            LOCKED.store(flags == WTS_SESSIONSTATE_LOCK as i32, Ordering::Release);
        }
        WTSFreeMemory(about.cast());
    }
}

/// What is in front there, by the desktop's name.
fn in_front(desktop: &str) -> &str {
    if desktop == PERSONS && LOCKED.load(Ordering::Acquire) {
        CLOCK
    } else {
        desktop
    }
}

/// This thread's place on the desktop in front. The thread must own no window.
pub(super) struct Seat {
    /// Where the thread was before: it cannot leave a desktop to be closed otherwise.
    first: HDESK,
    desktop: HDESK,
    name: String,
    front: InFront,
}

impl Seat {
    pub(super) fn new(front: &InFront) -> Self {
        Self {
            // SAFETY: a plain request about this thread; the handle is Windows' own and never closed.
            first: unsafe { GetThreadDesktop(GetCurrentThreadId()) },
            desktop: std::ptr::null_mut(),
            name: String::new(),
            front: front.clone(),
        }
    }

    /// Moves this thread to the desktop in front. False while Windows is between two.
    pub(super) fn follow(&mut self) -> bool {
        // SAFETY: each desktop we open is closed once: at once when it is the one we have, else after we left it.
        unsafe {
            let now = OpenInputDesktop(0, 0, GENERIC_ALL);
            if now.is_null() {
                return false;
            }
            let name = name_of(now);
            if name == self.name && !self.desktop.is_null() {
                CloseDesktop(now);
                self.front.saw(in_front(&name));
                return true;
            }
            if SetThreadDesktop(now) == 0 {
                CloseDesktop(now);
                return false;
            }
            if !self.desktop.is_null() {
                CloseDesktop(self.desktop);
            }
            self.desktop = now;
            self.front.saw(in_front(&name));
            self.name = name;
        }
        true
    }

    /// Whether one of Windows' own screens is in front, which no ordinary program sees or presses.
    pub(super) fn secure(&self) -> bool {
        in_front(&self.name) != PERSONS
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        if !self.desktop.is_null() {
            // SAFETY: opened by `follow`, and closed once, after the thread left it.
            unsafe {
                SetThreadDesktop(self.first);
                CloseDesktop(self.desktop);
            }
        }
    }
}

unsafe fn name_of(desktop: HDESK) -> String {
    let mut units = [0u16; 64];
    let mut size = 0;
    let bytes = std::mem::size_of_val(&units) as u32;
    if GetUserObjectInformationW(
        desktop,
        UOI_NAME,
        units.as_mut_ptr().cast(),
        bytes,
        &mut size,
    ) == 0
    {
        return String::new();
    }
    String::from_utf16_lossy(&units[..(size as usize / 2).saturating_sub(1).min(units.len())])
}

/// Pictures of one monitor, whichever desktop is on it. By GDI: it needs no graphics card and works on every desktop.
pub(super) struct Camera {
    area: RECT,
    memory: HDC,
    bitmap: HBITMAP,
    pixels: *mut u8,
}

impl Camera {
    pub(super) fn of(area: RECT) -> Option<Self> {
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        if width <= 0 || height <= 0 {
            return None;
        }
        // SAFETY: a header of the size it states; what is made here is freed in `drop`.
        unsafe {
            let memory = CreateCompatibleDC(std::ptr::null_mut());
            let mut about: BITMAPINFO = std::mem::zeroed();
            about.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height, // the top row first
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..std::mem::zeroed()
            };
            let mut pixels = std::ptr::null_mut();
            let bitmap = CreateDIBSection(
                memory,
                &about,
                DIB_RGB_COLORS,
                &mut pixels,
                std::ptr::null_mut(),
                0,
            );
            if memory.is_null() || bitmap.is_null() || pixels.is_null() {
                DeleteObject(bitmap);
                DeleteDC(memory);
                return None;
            }
            SelectObject(memory, bitmap);
            Some(Self {
                area,
                memory,
                bitmap,
                pixels: pixels.cast(),
            })
        }
    }

    pub(super) fn size(&self) -> (u32, u32) {
        (
            (self.area.right - self.area.left) as u32,
            (self.area.bottom - self.area.top) as u32,
        )
    }

    pub(super) fn shows(&self, area: &RECT) -> bool {
        (
            self.area.left,
            self.area.top,
            self.area.right,
            self.area.bottom,
        ) == (area.left, area.top, area.right, area.bottom)
    }

    /// Takes the picture into `into`. `None` when Windows gave none; else whether it differs from what was there.
    pub(super) fn take(&mut self, into: &mut Vec<u8>) -> Option<bool> {
        let (width, height) = self.size();
        // SAFETY: our own DC and bitmap, whose pixels are read after GDI has finished with them.
        let now = unsafe {
            // Anew each time: one belongs to the desktop it was got on.
            let screen = GetDC(std::ptr::null_mut());
            if screen.is_null() {
                return None;
            }
            let copied = BitBlt(
                self.memory,
                0,
                0,
                width as i32,
                height as i32,
                screen,
                self.area.left,
                self.area.top,
                SRCCOPY | CAPTUREBLT,
            );
            ReleaseDC(std::ptr::null_mut(), screen);
            if copied == 0 {
                return None;
            }
            self.pointer();
            GdiFlush();
            std::slice::from_raw_parts(self.pixels, width as usize * height as usize * 4)
        };
        if into.as_slice() == now {
            return Some(false);
        }
        into.clear();
        into.extend_from_slice(now);
        Some(true)
    }

    unsafe fn pointer(&self) {
        let mut about: CURSORINFO = std::mem::zeroed();
        about.cbSize = std::mem::size_of::<CURSORINFO>() as u32;
        if GetCursorInfo(&mut about) == 0 || about.flags != CURSOR_SHOWING {
            return;
        }
        let mut icon: ICONINFO = std::mem::zeroed();
        if GetIconInfo(about.hCursor, &mut icon) == 0 {
            return;
        }
        DeleteObject(icon.hbmMask);
        DeleteObject(icon.hbmColor);
        DrawIconEx(
            self.memory,
            about.ptScreenPos.x - self.area.left - icon.xHotspot as i32,
            about.ptScreenPos.y - self.area.top - icon.yHotspot as i32,
            about.hCursor,
            0,
            0,
            0,
            std::ptr::null_mut(),
            DI_NORMAL,
        );
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        // SAFETY: made in `of`, freed once.
        unsafe {
            DeleteDC(self.memory);
            DeleteObject(self.bitmap);
        }
    }
}
