//! The core of the desk app: logic that knows nothing of a UI toolkit or an
//! operating system, so a Windows or macOS app can reuse it as it is.
//!
//! Today this holds the wire packet type and its constants ([`packet`]), the
//! pairing QR payload, proof and parser ([`pairing_qr`]), and the signed
//! introductions between devices ([`introductions`]). They use std, serde,
//! base64 and openssl only; the guard test
//! `readiness_guards::pure_modules_import_no_ui_os_or_linux_paths` fails when
//! one of them (or any module in its `PURE` list) imports GTK, GStreamer,
//! D-Bus, logind or a Linux path. The old paths keep working: `device_links`
//! re-exports each module (`device_links::packet`, ...).
//!
//! Plan to make this a crate (`desklink-core`, a workspace member). The three
//! modules above can move as they are. The rest of the pure set still reaches
//! into its neighbours and needs these cuts first:
//!
//! * `webrtc/file_protocol.rs`, `webrtc/terminal_protocol.rs`: take
//!   `WebRtcWireBinding` (defined in `webrtc/mod.rs`) with them; the folder
//!   name constant from `notes` and `session_lock::MAX_PASSWORD_BYTES` become
//!   arguments or move to `core`.
//! * `permissions/{model,effective}`, `notes/{model,merge,wire}`,
//!   `folders/model`, `webrtc/remote_session/message`: parts of directory
//!   modules that use `super::*`; split the pure part out of each facade.
//! * `caps`: needs the feature registry lists passed in instead of read from
//!   `features::FeatureRegistry`, and its GStreamer probe is already behind
//!   `platform::Capture`.
//!
//! The crate split also needs `build.rs` and `meson.build` to build a workspace
//! (`cargo build` is wrapped by meson today) and the shared fixtures under
//! `testdata/` to be reachable from the core crate (they are `include_str!`
//! relative paths).
//!
//! May depend on: std and pure crates only (never `window`, `platform`,
//! `device_links` internals).

pub mod introductions;
pub mod packet;
pub mod pairing_qr;
