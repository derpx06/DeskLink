//! The core of the desk app: logic that knows nothing of a UI toolkit or an
//! operating system, so a Windows or macOS app can reuse it as it is.
//!
//! This is the `desklink-core` crate. It uses std, serde, serde_json, base64,
//! openssl, uuid and qrcode only, and cannot name the app: the guard test
//! `readiness_guards::pure_modules_import_no_ui_os_or_linux_paths` also fails
//! when a module imports GTK, GStreamer, D-Bus, logind or a Linux path. The
//! app aliases it as `crate::core` and `device_links` re-exports the old paths
//! (`device_links::packet`, `webrtc::file_protocol`, ...).
//!
//! The crate is standalone like `desklink-relay` (own `[workspace]` and
//! `Cargo.lock`, a path dependency of the app): a root workspace would absorb
//! `relay`, which declares its own. Build and test it with
//! `cargo test --manifest-path core/Cargo.toml`; `core/tests/shared_fixtures.rs`
//! runs the shared QR, notes-merge and caps fixtures against it alone. The
//! fixtures are `../testdata/*.json`, reached by `include_str!` paths that start
//! `../../testdata/`. The app's tests use a few helpers behind the
//! `test-support` feature. `meson.build`, `build.rs` and the binary name are
//! untouched: `cargo build --locked` builds this as a path dependency.
//!
//! Modules: [`packet`], [`pairing_qr`], [`introductions`], [`wire`] (binding
//! and limits), [`media`] (neutral screen and audio requests), [`caps`],
//! [`sync`], [`limits`], [`permissions`], [`remote_message`], [`file_protocol`],
//! [`terminal_protocol`], [`folders_model`], [`notes`] and [`source_scan`].
//!
//! What stays in the app on purpose: the sealed notes store, relaying and
//! edits (`device_links::notes`), the folder worker, scanner and disk code
//! (`device_links::folders`), the per-peer caps registry and `DeviceInfo`
//! (`device_links::caps`: global state and the identity type), the permission
//! stores and rows, the envelope and channel types (`webrtc/mod.rs`, which use
//! the data-channel limits), and everything that talks to an OS.
//!
//! # The modules
//!
//! **`packet`** (`NetworkPacket`, `PACKET_TYPE_*`, `PROTOCOL_VERSION`). In: a
//! JSON line from a link or a body built by a feature. Out: a typed packet with
//! `get`/`set` accessors and `serialize`. The strings mirror
//! `DeskLinkProtocol.kt` and are pinned by `testdata/packet_types.json`.
//!
//! ```text
//! let mut packet = NetworkPacket::new(PACKET_TYPE_PING);
//! packet.set("message", "hello");
//! let wire = packet.serialize();            // one JSON object
//! ```
//!
//! **`pairing_qr`** (`parse_payload`, `proof`, `fingerprint`). In: the text of a
//! `desklink://pair?...` code (v1 or v2), a certificate DER, both device ids.
//! Out: the parsed payload (shower, optional scanner, fingerprint, secret,
//! addresses) and the HMAC proof the scanner sends. Pinned by
//! `testdata/qr_payload.json` and `qr_proof.json`.
//!
//! ```text
//! let payload = pairing_qr::parse_payload(text)?;
//! let proof = pairing_qr::proof(&secret, desktop_id, phone_id, &desktop_fp, &phone_fp)?;
//! ```
//!
//! **`introductions`** (`packet`, `verify`, the in-memory book). In: a device
//! id, the introduced device's name, fingerprint and a nonce, and a signing key.
//! Out: a signed `desklink.introduce` packet; on the receiving side an offer
//! the person accepts or declines, after which the normal pinned handshake runs.
//! An introduction alone grants nothing. Pinned by `testdata/introduce.json`.
//!
//! ```text
//! let packet = introductions::packet(&key, introducer_id, recipient_id, &intro)?;
//! let intro = introductions::verify(&introducer_pem, introducer_id, recipient_id, &packet)?;
//! ```
//!
//! Every other pure module documents itself the same way in its own `//!`
//! header (what it does, inputs, outputs); `docs/ADDING-A-PLATFORM.md` lists
//! them.
//!
//! May depend on: std and pure crates only (the app is not a dependency).

/// Diagnostics: always in debug builds, and in release builds only with
/// `DESKLINK_DEBUG=1` (the app's `debug_log!`, the same rule).
macro_rules! debug_log {
    ($($arg:tt)*) => {
        if $crate::debug_logging() {
            eprintln!($($arg)*);
        }
    };
}

pub fn debug_logging() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        cfg!(debug_assertions) || std::env::var("DESKLINK_DEBUG").as_deref() == Ok("1")
    })
}

pub mod caps;
pub mod file_protocol;
pub mod folders_model;
pub mod introductions;
pub mod limits;
pub mod media;
pub mod notes;
pub mod packet;
pub mod pairing_qr;
pub mod permissions;
pub mod remote_message;
pub mod source_scan;
pub mod sync;
pub mod terminal_protocol;
pub mod wire;
