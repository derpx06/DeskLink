use serde::{Deserialize, Serialize};

use super::device_info::DeviceInfo;
use super::pairing::PairState;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum DeviceStatus {
    Discovered,
    Connected,
    PairRequested,
    PairRequestedByPeer,
    Paired,
    Unreachable,
}

impl DeviceStatus {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Discovered => "Discovered",
            Self::Connected => "Connected",
            Self::PairRequested => "Pairing requested",
            Self::PairRequestedByPeer => "Pair request",
            Self::Paired => "Paired",
            Self::Unreachable => "Unreachable",
        }
    }
}

/// The phone player's `canPlay`/`canPause`/`canGoNext`/`canGoPrevious`; `None` = not told.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct MediaControls {
    pub play: Option<bool>,
    pub pause: Option<bool>,
    pub next: Option<bool>,
    pub previous: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaStatus {
    pub player: String,
    pub player_list: Vec<String>,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub is_playing: bool,
    pub volume: Option<i64>,
    pub position: Option<i64>,
    pub length: Option<i64>,
    pub can_seek: bool,
    /// What the player allows (MEDIA-7); unknown means "yes", as before.
    #[serde(default)]
    pub controls: MediaControls,
    /// When `position` was reported: the bar moves on from there while playing.
    #[serde(skip)]
    pub position_at: Option<std::time::Instant>,
    /// A seek just made: reports of the old position are ignored for a moment.
    #[serde(skip)]
    pub seek_hold: Option<crate::device_links::media_seek::Hold>,
    pub album_art_url: Option<String>,
    /// The phone's cover, from `albumArtData`.
    #[serde(skip)]
    pub album_art: Option<crate::device_links::media_art::PhoneArt>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BatteryStatus {
    pub current_charge: i64,
    pub is_charging: bool,
    pub battery_quantity: Option<i64>,
    pub threshold_event: Option<i64>,
    /// Milliseconds until full, while charging and when the phone knows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub charge_time_remaining: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DeviceNotification {
    pub id: String,
    pub app_name: String,
    pub title: String,
    pub text: String,
    pub ticker: String,
    pub is_clearable: bool,
    pub request_reply_id: Option<String>,
    pub actions: Vec<String>,
    /// Sent again on a resync (`silent: true`): shown in the list, never
    /// popped up.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub silent: bool,
    /// The phone's post time (ms since the epoch; 0 when it sent none): the
    /// list is newest first by it, arrival only breaking ties (F21).
    #[serde(default)]
    pub time: i64,
    /// The app's icon (`appIconHash`), when this desk holds it
    /// (`app_icons`); `None` shows the glyph for the app's kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_icon: Option<String>,
}

/// A capture asked of the phone (F3), while open.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CaptureUse {
    /// photo / scan / text / qr.
    pub kind: String,
    /// The result said its file is on the way.
    pub receiving: bool,
}

/// Sound between this computer and the phone (F1).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SoundUse {
    /// This computer's "system" sound or "mic" goes to the phone (live).
    pub sending: Option<String>,
    /// The phone's "system" sound or "mic" comes here; `hearing_live` once
    /// it flows (else asked, waiting for the phone).
    pub hearing: Option<String>,
    pub hearing_live: bool,
    /// The viewer's mute button for the sound that comes with a shared
    /// screen: silenced, still flowing.
    #[serde(default)]
    pub muted: bool,
}

/// The viewer states of a peer's shared screen (`docs/ANY-TO-ANY.md` 4).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ScreenViewStatus {
    /// `Requesting`, `WaitingForApproval`, `Live`, `Declined`, `TimedOut`
    /// or `Stopped`.
    pub state: String,
    /// Why it was declined or stopped, in the peer's words.
    pub reason: Option<String>,
}

/// One call on the phone, as its last snapshot said (T1).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PhoneCall {
    pub call_id: String,
    pub state: CallState,
    /// Sent only when the phone's "Show caller" is on (T3).
    pub contact_name: Option<String>,
    pub number: Option<String>,
    /// When it was answered or dialled (Unix milliseconds), for the timer.
    pub started_at: Option<i64>,
    pub incoming: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum CallState {
    Ringing,
    Dialing,
    Talking,
    Held,
}

/// The phone's calls right now. Phone-owned and never stale: it is dropped
/// when the feature link goes, as a ringing call cannot be answered without
/// it (and would ring here forever).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CallStatus {
    /// Never empty: no call is `None` on the device.
    pub calls: Vec<PhoneCall>,
    pub muted: bool,
    pub silenced: bool,
}

impl CallStatus {
    /// The call to show and act on: one ringing here first, then the live one.
    pub fn primary(&self) -> &PhoneCall {
        let rank = |call: &PhoneCall| match call.state {
            CallState::Ringing if call.incoming => 0,
            CallState::Talking => 1,
            CallState::Dialing => 2,
            CallState::Ringing => 3,
            CallState::Held => 4,
        };
        self.calls
            .iter()
            .min_by_key(|call| rank(call))
            .expect("a call status always has a call")
    }

    /// The incoming call ringing now, if one is.
    pub fn ringing(&self) -> Option<&PhoneCall> {
        self.calls
            .iter()
            .find(|call| call.incoming && call.state == CallState::Ringing)
    }
}

impl PhoneCall {
    /// "Alice", "+1 555 0100", or "Incoming call" when the phone keeps the
    /// caller private.
    pub fn caller(&self) -> String {
        self.contact_name
            .clone()
            .or_else(|| self.number.clone())
            .unwrap_or_else(|| {
                if self.incoming {
                    "Incoming call".to_string()
                } else {
                    "Call".to_string()
                }
            })
    }
}

/// A phone's use of this computer's screen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DesktopSession {
    #[default]
    None,
    Viewing,
    Controlling,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceView {
    pub id: String,
    pub name: String,
    pub device_type: String,
    pub address: String,
    pub protocol_version: i64,
    pub incoming_capabilities: Vec<String>,
    pub outgoing_capabilities: Vec<String>,
    pub status: DeviceStatus,
    pub trusted: bool,
    /// True only while an authenticated WebRTC feature transport is installed.
    /// `status` answers "is this device reachable at all"; this answers "is the
    /// paired feature path fully negotiated", which the two used to conflate.
    pub feature_transport_ready: bool,
    /// Ready, but the link has been silent for a few seconds (or the phone
    /// said it is leaving): the UI says "Checking connection…" and greys what
    /// needs the phone until anything arrives. Derived once a second by the
    /// reconciler, cleared by any inbound packet, never on the wire.
    #[serde(default)]
    pub quiet: bool,
    /// The user's "Allow terminal access" choice for this device. Filled in from
    /// the persisted setting each time the daemon hands out views, never cached
    /// here, so what the switch shows is what is enforced.
    #[serde(default)]
    pub terminal_access: bool,
    /// How many terminals this device is watching right now.
    #[serde(default)]
    pub terminal_sessions_attached: usize,
    /// What this device is doing with this computer's screen right now.
    #[serde(default)]
    pub desktop_session: DesktopSession,
    /// The phone shows this desk as a second display (F2), not a mirror.
    #[serde(default)]
    pub desktop_extended: bool,
    /// What the device's build can do (`caps`), once its handover has said;
    /// empty before that. See [`DeviceView::lacks`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub peer_caps: Vec<String>,
    /// The device says its screen is off and its OS has frozen it (the
    /// `dozing` report): its last round trip is stale, not a reading.
    #[serde(default)]
    pub dozing: bool,
    /// This computer viewing the device's screen: Requesting ->
    /// WaitingForApproval -> Live, or how it ended. `None` when not viewing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen_view: Option<ScreenViewStatus>,
    /// Why this computer cannot show the device's screen on this build
    /// (a missing capability), `None` when it can.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen_view_unsupported: Option<String>,
    /// Why this computer cannot share its screen to the device.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen_share_unsupported: Option<String>,
    /// How the WebRTC connection reaches the device: `"lan"`, `"direct"`
    /// (over the internet) or `"turn"`; `None` while not connected.
    #[serde(default)]
    pub connection_path: Option<String>,
    /// The connection is on the local network proper: a private or
    /// link-local pair on a subnet this computer is attached to (not a
    /// routed or global path that merely used host candidates).
    #[serde(default)]
    pub connection_nearby: bool,
    /// The selected ICE pair's round-trip time, in milliseconds, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rtt_ms: Option<u32>,
    /// When the feature link was last lost (Unix seconds), while it stays
    /// lost: the phone-owned caches (battery, media, notifications) are then
    /// stale — kept, shown as "last seen", never acted on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_seen: Option<u64>,
    /// A paired phone that was reset or reinstalled: another identity of the
    /// same name and kind (this one) proved itself at the address it was last
    /// seen on, while it was away. Its redials stop; any sign of this pairing's
    /// own identity clears it; pairing the new one replaces it. In memory only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reinstalled_as: Option<String>,
    pub verification_key: Option<String>,
    /// This computer asked, and its person said the codes match: waiting for the device.
    pub pair_confirmed: bool,
    pub last_error: Option<String>,
    pub media_status: Option<MediaStatus>,
    pub battery_status: Option<BatteryStatus>,
    pub notifications: Vec<DeviceNotification>,
    /// The phone's calls; `None` when it has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call_status: Option<CallStatus>,
    /// Insert from the phone (F3), while a capture is open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capture: Option<CaptureUse>,
    /// Sound both ways (F1), while any flows or is asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<SoundUse>,
    /// Whether Android lets the phone read notifications at all, from the
    /// last snapshot; `None` from an older phone (J11).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notification_access: Option<bool>,
    /// The product version the phone said it runs (identity `appVersion`),
    /// from an authenticated link; `None` until then or from an older build.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_version: Option<String>,
    /// The phone's ongoing items (W13), from its last snapshot; shown only
    /// while it is ready. In memory only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activity: Option<crate::device_links::activity::ActivitySnapshot>,
    /// Whether the phone says the desk may set its Do Not Disturb (W14);
    /// `None` until it reports one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dnd_can_set: Option<bool>,
    /// What this peer lets this computer do (any-to-any, the effective view:
    /// negotiated, the peer's grant, this computer's OS). Filled in each time
    /// the daemon hands out views, never cached; empty until then.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub permissions: Vec<crate::device_links::permissions::PermissionRow>,
    /// What the peer reports it needs (`req`), filled in with the views.
    #[serde(skip)]
    pub peer_req: Vec<crate::core::permissions::health::Reported>,
    /// The first blocker of each feature that cannot work with this peer
    /// (`evaluate`), filled in with the views.
    #[serde(skip)]
    pub blockers: Vec<(
        crate::device_links::permissions::Key,
        crate::core::permissions::health::Blocker,
    )>,
}

impl DeviceView {
    /// A paired phone whose old identity is gone: see `reinstalled_as`.
    pub(crate) fn was_reinstalled(&self) -> bool {
        self.trusted && self.reinstalled_as.is_some() && !self.feature_transport_ready
    }

    /// The reconnect ladder ran out ("Can't reach … · Try again") and no
    /// feature link is up: whatever the LAN socket says, the phone is not
    /// connecting, it is away.
    pub(crate) fn gave_up(&self) -> bool {
        !self.feature_transport_ready
            && self
                .last_error
                .as_deref()
                .is_some_and(crate::device_links::webrtc::coordinator::is_unavailable)
    }

    /// The effective state of `key` for this peer, if views were filled in.
    pub fn permission(
        &self,
        key: crate::device_links::permissions::Key,
    ) -> Option<crate::device_links::permissions::Effective> {
        self.permissions
            .iter()
            .find(|row| row.key == key)
            .map(|row| row.effective)
    }
}

/// Whether two product versions differ in major or minor ("1.3.0" and
/// "1.4.1" do; "1.3.0" and "1.3.2" do not). Unreadable versions never skew.
pub fn versions_skew(ours: &str, theirs: &str) -> bool {
    let major_minor = |version: &str| {
        let mut parts = version.split('.');
        Some((
            parts.next()?.parse::<u32>().ok()?,
            parts.next()?.parse::<u32>().ok()?,
        ))
    };
    match (major_minor(ours), major_minor(theirs)) {
        (Some(ours), Some(theirs)) => ours != theirs,
        _ => false,
    }
}

/// The user-facing words for a `connection_path`, the one mapping every
/// surface uses (device page, history, remote-control header; the GNOME
/// Shell extension mirrors it). `None` for an unknown path.
pub fn connection_path_label(path: &str) -> Option<&'static str> {
    match shown_path(path) {
        "lan" => Some("Local network"),
        "direct" => Some("Over the internet"),
        "turn" => Some("Through a relay server"),
        _ => None,
    }
}

/// `path` as a surface may show it. With the relay compiled out
/// (`relay_link::RELAY_ENABLED`) every link began on the LAN, so nothing is
/// named the internet or a relay: anything but `"lan"` reads as unknown (`""`).
pub fn shown_path(path: &str) -> &str {
    if super::relay_link::RELAY_ENABLED || path == "lan" {
        path
    } else {
        ""
    }
}

impl DeviceView {
    pub fn from_info(info: &DeviceInfo, address: String, paired: bool) -> Self {
        Self {
            id: info.id.clone(),
            name: info.name.clone(),
            device_type: info.device_type.clone(),
            address,
            protocol_version: info.protocol_version,
            incoming_capabilities: info.incoming_capabilities.clone(),
            outgoing_capabilities: info.outgoing_capabilities.clone(),
            trusted: paired,
            // Discovery proves the device exists, never that it is connected.
            // Reachability is reconciled from the session manager, which is the
            // only component that knows whether a link is actually alive.
            status: DeviceStatus::Discovered,
            feature_transport_ready: false,
            quiet: false,
            terminal_access: false,
            terminal_sessions_attached: 0,
            desktop_session: DesktopSession::None,
            desktop_extended: false,
            peer_caps: Vec::new(),
            dozing: false,
            screen_view: None,
            screen_view_unsupported: None,
            screen_share_unsupported: None,
            connection_path: None,
            connection_nearby: false,
            rtt_ms: None,
            last_seen: None,
            reinstalled_as: None,
            verification_key: None,
            pair_confirmed: false,
            last_error: None,
            media_status: None,
            battery_status: None,
            notifications: Vec::new(),
            call_status: None,
            notification_access: None,
            app_version: None,
            activity: None,
            dnd_can_set: None,
            permissions: Vec::new(),
            peer_req: Vec::new(),
            blockers: Vec::new(),
            sound: None,
            capture: None,
        }
    }

    /// Whether the device is known not to have `cap` (a screen shows the
    /// feature greyed out with "Not available on <name>"). Not known while its
    /// handover has not said what it can do.
    pub fn lacks(&self, cap: &str) -> bool {
        !self.peer_caps.is_empty() && !self.peer_caps.iter().any(|known| known == cap)
    }

    /// This computer asked and there is a code, but its person has not yet
    /// said that the device shows the same one.
    pub fn needs_code_check(&self) -> bool {
        self.status == DeviceStatus::PairRequested
            && self.verification_key.is_some()
            && !self.pair_confirmed
    }

    pub fn apply_pair_state(&mut self, state: PairState) {
        self.trusted = state == PairState::Paired;
        self.status = match state {
            PairState::NotPaired => DeviceStatus::Connected,
            PairState::Requested => DeviceStatus::PairRequested,
            PairState::RequestedByPeer => DeviceStatus::PairRequestedByPeer,
            PairState::Paired => DeviceStatus::Paired,
        };
    }
}
