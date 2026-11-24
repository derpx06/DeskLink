//! Small wire values the pure protocol modules share: the binding of a
//! WebRTC wire to one device pair and attempt ([`WebRtcWireBinding`]), the
//! password length limit and the notes attachment folder name that the file,
//! terminal and remote-session messages check, and the lane token shape.
//!
//! Inputs: device ids and an attempt UUID. Outputs: a binding with a stable
//! session id. The engine re-exports each item at its old path.
//!
//! May depend on: std, uuid.

use uuid::Uuid;

/// The longest session password a control message may carry (bytes).
pub const MAX_PASSWORD_BYTES: usize = 256;

/// What one feature packet may weigh once enveloped (bytes).
pub const MAX_FEATURE_PACKET_BYTES: usize = 40 * 1024;

/// The `folder` name file transfers use for notes attachments.
pub const ATT_FOLDER: &str = "notes-att";

/// 32 lowercase hex characters (128 random bits): a file-lane token.
pub fn token_is_well_formed(token: &str) -> bool {
    token.len() == 32
        && token
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebRtcWireBinding {
    pub sender_device_id: String,
    pub peer_device_id: String,
    pub session_id: u64,
    pub generation: u64,
}

impl WebRtcWireBinding {
    pub fn from_attempt(
        sender_device_id: impl Into<String>,
        peer_device_id: impl Into<String>,
        attempt_id: &str,
    ) -> Result<Self, String> {
        let session_id = Self::session_id_from_attempt(attempt_id)?;
        Ok(Self {
            sender_device_id: sender_device_id.into(),
            peer_device_id: peer_device_id.into(),
            session_id,
            generation: 1,
        })
    }

    pub fn session_id_from_attempt(attempt_id: &str) -> Result<u64, String> {
        let parsed = Uuid::parse_str(attempt_id)
            .map_err(|_| "WebRTC session attempt ID must be a UUID".to_string())?;
        let compact = parsed.simple().to_string();
        u64::from_str_radix(&compact[..15], 16)
            .map_err(|_| "WebRTC session attempt ID could not be converted".to_string())
    }
}
