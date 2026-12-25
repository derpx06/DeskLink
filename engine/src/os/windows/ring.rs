//! "Find my computer": Windows' own ringtone, so nothing has to be shipped or installed.

use windows_sys::Win32::Media::Audio::{
    PlaySoundW, SND_ALIAS, SND_ASYNC, SND_FILENAME, SND_NODEFAULT,
};
use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
use windows_sys::Win32::UI::WindowsAndMessaging::MB_ICONEXCLAMATION;

/// Starts the ring, from its beginning when it is still going.
pub(super) fn ring() {
    let folder = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let play = |sound: &str, kind| {
        let sound: Vec<u16> = sound.encode_utf16().chain([0]).collect();
        // SAFETY: a NUL-terminated string; it is read before the call returns.
        unsafe {
            PlaySoundW(
                sound.as_ptr(),
                std::ptr::null_mut(),
                kind | SND_ASYNC | SND_NODEFAULT,
            ) != 0
        }
    };
    if !play(&format!(r"{folder}\Media\Ring01.wav"), SND_FILENAME)
        && !play("SystemExclamation", SND_ALIAS)
    {
        // SAFETY: no memory involved.
        unsafe { MessageBeep(MB_ICONEXCLAMATION) };
    }
}

pub(super) fn hush() {
    // SAFETY: no name: what is playing ends.
    unsafe { PlaySoundW(std::ptr::null(), std::ptr::null_mut(), 0) };
}
