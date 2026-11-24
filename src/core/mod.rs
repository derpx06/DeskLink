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
//! May depend on: std and pure crates only (never `window`, `platform`,
//! `device_links` internals).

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
pub mod sync;
pub mod terminal_protocol;
pub mod wire;
