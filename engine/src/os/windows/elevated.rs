//! Windows that run as administrator. Windows keeps an ordinary program's input, and its hooks, away from them, and says
//! nothing about it: `SendInput` answers that all went well.

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HWND, POINT};
use windows_sys::Win32::Security::{
    GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetForegroundWindow, GetWindowThreadProcessId, WindowFromPoint,
};

/// `None`: Windows does not let us ask, which it does only for what stands above us.
fn runs_elevated(process: HANDLE) -> Option<bool> {
    let mut token = std::ptr::null_mut();
    let mut answer = TOKEN_ELEVATION { TokenIsElevated: 0 };
    let mut size = std::mem::size_of::<TOKEN_ELEVATION>() as u32;
    // SAFETY: valid out pointers of the size given; the token is closed.
    unsafe {
        if OpenProcessToken(process, TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let told = GetTokenInformation(
            token,
            TokenElevation,
            (&raw mut answer).cast(),
            size,
            &mut size,
        );
        CloseHandle(token);
        (told != 0).then_some(answer.TokenIsElevated != 0)
    }
}

/// Whether Windows shows a permission prompt, on the screen of its own: no ordinary program may open that one.
pub(super) fn asked() -> bool {
    use windows_sys::Win32::System::StationsAndDesktops::{
        CloseDesktop, OpenInputDesktop, DESKTOP_READOBJECTS,
    };
    // SAFETY: a plain request; what it gave is closed.
    unsafe {
        let front = OpenInputDesktop(0, 0, DESKTOP_READOBJECTS);
        if front.is_null() {
            return true;
        }
        CloseDesktop(front);
    }
    false
}

/// Whether `window` belongs to a program our input does not reach.
pub(super) fn out_of_reach(window: HWND) -> bool {
    static WE_ARE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    // SAFETY: a handle that needs no closing.
    if *WE_ARE.get_or_init(|| runs_elevated(unsafe { GetCurrentProcess() }) == Some(true)) {
        return false;
    }
    let mut id = 0;
    // SAFETY: a valid out pointer; the process handle is closed.
    unsafe {
        if window.is_null() || GetWindowThreadProcessId(window, &mut id) == 0 {
            return false;
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
        if process.is_null() {
            // Gone meanwhile, or above us.
            return std::io::Error::last_os_error().kind() == std::io::ErrorKind::PermissionDenied;
        }
        let answer = runs_elevated(process) != Some(false);
        CloseHandle(process);
        answer
    }
}

/// Whether the window that has the keyboard is such a one.
pub(crate) fn in_front() -> bool {
    // SAFETY: no arguments.
    out_of_reach(unsafe { GetForegroundWindow() })
}

/// What the device is told when it clicked on such a window.
pub(crate) const CLICKED: &str =
    "That window on your computer runs as administrator, and Windows takes no clicks on it from here. Turn on Full control \
     in DeskLink's settings on the computer.";

/// Whether the window under the pointer is such a one: a click on it does nothing, whichever window has the keyboard.
pub(crate) fn under_pointer() -> bool {
    let mut at = POINT { x: 0, y: 0 };
    // SAFETY: a valid out pointer; the window is only asked about.
    unsafe { GetCursorPos(&mut at) != 0 && out_of_reach(WindowFromPoint(at)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_we_started_ourselves_is_within_reach() {
        // SAFETY: a handle that needs no closing.
        assert!(runs_elevated(unsafe { GetCurrentProcess() }).is_some());
        assert!(!out_of_reach(std::ptr::null_mut()));
    }
}
