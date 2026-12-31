//! `desklink-control.exe`: full control on Windows, in its own small program because it runs as the system itself and the
//! app must not (docs/FULL-CONTROL.md). Elsewhere it is only its tests.
#![cfg_attr(windows, windows_subsystem = "windows")]
#![cfg_attr(not(windows), allow(dead_code))]

#[allow(dead_code)] // The app's file: not all of it is used here.
#[path = "../../src/device_links/relay_link/crypto.rs"]
mod crypto;
mod link;
#[cfg(windows)]
mod os;
#[cfg(windows)]
mod pipe;
#[cfg(all(test, windows))]
mod standin;
mod wire;

// The app's own files this program uses as they are, and below the names they know each other by.
#[allow(dead_code)]
#[path = "../../src/device_links/webrtc/desktop_session.rs"]
mod desktop_session;

mod screen {
    /// The same as the app's.
    pub const MAX_SCREEN_SIDE: i32 = 16_384;
}

mod device_links {
    pub mod packet {
        pub use desklink_core::packet::*;
    }
    pub mod webrtc {
        pub(crate) use crate::desktop_session;
    }
}

#[cfg(windows)]
const NO_LOAD_CONFIG: u64 = 0x80;

#[cfg(windows)]
extern "C" {
    fn OPENSSL_init_crypto(options: u64, settings: *const core::ffi::c_void) -> i32;
}

#[cfg(windows)]
fn main() {
    // Before anything else uses OpenSSL: its settings file may be named by a variable that any program of the person can
    // set, and can load more code. This program runs as an administrator and as the system.
    // SAFETY: a plain call; null means no settings.
    unsafe { OPENSSL_init_crypto(NO_LOAD_CONFIG, std::ptr::null()) };
    std::process::exit(os::main());
}

#[cfg(not(windows))]
fn main() {}
