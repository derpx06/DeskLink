//! The lock screen: locking it and knowing it is up. Windows lets no program unlock it from outside; that takes a
//! signed-in credential provider, so an unlock is refused with its reason.

use windows_sys::Win32::System::RemoteDesktop::{
    WTSFreeMemory, WTSQuerySessionInformationW, WTSSessionInfoEx, WTSINFOEXW,
    WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION,
};
use windows_sys::Win32::System::Shutdown::LockWorkStation;

/// `WTSINFOEX_LEVEL1.SessionFlags` while the lock screen is up.
const LOCKED: i32 = 0;

/// How the lock screen would be taken down.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Route {
    Cannot(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum UnlockError {
    Unsupported(String),
    Failed(String),
}

pub(crate) fn running_lockers() -> Vec<(i32, String)> {
    Vec::new()
}

pub(crate) fn route(_running: &[(i32, String)]) -> Route {
    Route::Cannot("The Windows sign-in screen".into())
}

pub(crate) fn unlock() -> Result<Route, UnlockError> {
    let Route::Cannot(name) = route(&[]);
    Err(UnlockError::Unsupported(name))
}

pub(crate) fn unlockable_cached() -> bool {
    false
}

/// `None` when Windows does not say.
pub(super) fn session_locked() -> Option<bool> {
    let mut data: *mut u16 = std::ptr::null_mut();
    let mut bytes = 0u32;
    // SAFETY: valid out pointers; the answer is freed below and read only when it is the size asked for.
    unsafe {
        if WTSQuerySessionInformationW(
            WTS_CURRENT_SERVER_HANDLE,
            WTS_CURRENT_SESSION,
            WTSSessionInfoEx,
            &mut data,
            &mut bytes,
        ) == 0
        {
            return None;
        }
        let info = data.cast::<WTSINFOEXW>();
        let flags = (bytes as usize >= std::mem::size_of::<WTSINFOEXW>() && (*info).Level == 1)
            .then(|| (*info).Data.WTSInfoExLevel1.SessionFlags);
        WTSFreeMemory(data.cast());
        flags.map(|flags| flags == LOCKED)
    }
}

pub(crate) fn locked() -> bool {
    session_locked() == Some(true)
}

/// Reading it costs microseconds here, so there is no sample to keep.
pub(crate) fn locked_sampled() -> Option<bool> {
    session_locked()
}

pub(crate) fn refresh_locked_soon() {}

/// The accent colour Windows is set to, as `#rrggbb`.
pub(crate) fn accent() -> Option<String> {
    let [r, g, b, _] =
        super::registry::user_number(r"Software\Microsoft\Windows\DWM", "AccentColor")?
            .to_le_bytes();
    Some(format!("#{r:02x}{g:02x}{b:02x}"))
}

/// Whether the clock has 12 hours: as the person's region (or their own choice in Settings) has it.
pub(crate) fn clock_12h() -> bool {
    super::registry::user_text(r"Control Panel\International", "sShortTime")
        .is_some_and(|short| twelve_hours(&short))
}

/// Whether a time written as `short` has 12 hours (`h`, not `H`). Words in it are quoted, as in `HH 'h' mm`.
fn twelve_hours(short: &str) -> bool {
    short.split('\'').step_by(2).any(|part| part.contains('h'))
}

/// How the time of day is written here, for `DateTime::format`.
pub(crate) fn clock_format() -> &'static str {
    if clock_12h() {
        "%-I:%M %p"
    } else {
        "%H:%M"
    }
}

pub(crate) fn lock() {
    // The lock screen keeps the keys: a pointer still on the phone would leave this computer without any afterwards.
    crate::device_links::glide::take_back_now();
    // SAFETY: no arguments; it only asks for the lock screen.
    if unsafe { LockWorkStation() } == 0 {
        let message = super::last_error("Windows did not lock this computer");
        eprintln!("[DeskLink] {message}");
        crate::device_links::webrtc::capture::notify(
            crate::device_links::daemon::handle::DaemonEvent::DeskNotice { message },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quoted_h_is_a_word_not_the_hour() {
        assert!(twelve_hours("h:mm tt") && twelve_hours("tt h 'h' mm"));
        assert!(!twelve_hours("HH:mm") && !twelve_hours("HH 'h' mm"));
    }

    #[test]
    fn an_unlock_is_refused_with_its_reason() {
        assert_eq!(
            unlock(),
            Err(UnlockError::Unsupported(
                "The Windows sign-in screen".into()
            ))
        );
        assert!(!unlockable_cached());
    }
}
