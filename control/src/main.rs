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
    /// The app's way to the phone. The helper has none: it tells the app (`refused`).
    pub mod desk_features {
        pub(crate) fn send(_: &str, _: &super::packet::NetworkPacket) {}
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

#[cfg(test)]
mod tests {
    /// Every file this program is made of, whoever else uses it.
    const MADE_OF: [&str; 15] = [
        include_str!("main.rs"),
        include_str!("link.rs"),
        include_str!("pipe.rs"),
        include_str!("wire.rs"),
        include_str!("os/mod.rs"),
        include_str!("os/desktops.rs"),
        include_str!("os/helper.rs"),
        include_str!("os/lid.rs"),
        include_str!("os/service.rs"),
        include_str!("os/setup.rs"),
        include_str!("os/store.rs"),
        include_str!("../../engine/src/os/windows/input.rs"),
        include_str!("../../engine/src/os/windows/screens.rs"),
        include_str!("../../src/device_links/relay_link/crypto.rs"),
        include_str!("../../src/device_links/webrtc/desktop_session.rs"),
    ];

    const HELPER_3: &str = "5e0ea9a38549776fd0e9537b68be468f6c86d8c24365cb7972fdbcc8ae856314";

    /// A changed helper with the old number would never reach a computer that has one: nobody would be asked to renew it.
    #[test]
    fn a_changed_helper_has_a_new_number() {
        let mut all = String::new();
        for file in MADE_OF {
            let file = file.replace("\r\n", "\n");
            // The tests are not in it.
            all += file.split("\n#[cfg(test)]\nmod ").next().unwrap_or(&file);
        }
        let now: String = openssl::sha::sha256(all.as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(
            now, HELPER_3,
            "the helper has changed: raise HELPER in wire.rs if the one with this number was released, then pin {now} here"
        );
    }
}
