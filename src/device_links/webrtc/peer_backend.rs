//! `PeerBackend`: the WebRTC peer the coordinator, the remote session, the
//! screen and the audio code talk to. `webrtcbin` ([`DesktopWebRtcPeer`]) is
//! the only implementation; a port to another OS supplies its own backend
//! (libwebrtc, a platform API) behind this trait and changes [`create_peer`].
//!
//! The trait is the call surface of today's peer, unchanged: negotiation,
//! ICE, the data channels, the selected path, and the screen and audio
//! tracks. Timing, threading and the latency contract (`RtpContinuity`, TWCC,
//! no `a=ssrc` in the video SDP, the colour rewrite) stay inside the
//! implementation. Every method is callable from any thread.
//!
//! The screen and audio calls take the neutral `core::media` types
//! ([`ScreenSource`], [`ScreenRequest`], [`AudioOutput`], [`AudioSource`]); the
//! webrtcbin implementation turns them into PipeWire/X11 sources and GStreamer
//! sinks at this boundary (`DesktopSource: TryFrom<ScreenSource>`).
//!
//! Sibling edges: `peer_connection` (the implementation), `ice`, `signaling`.

use std::sync::mpsc::Sender;

use super::ice::IceServerConfig;
use super::peer_connection::{DesktopWebRtcPeer, PathReading, PeerEvent, SelectedPair};
use super::signaling::SignalingMessageType;
use super::WebRtcChannel;
use crate::core::media::{AudioOutput, AudioSource, ScreenRequest, ScreenSource};

/// One WebRTC connection to one device.
pub trait PeerBackend: Send + Sync {
    /// Whether this side makes the offer (decided by device ids).
    fn is_initiator(&self) -> bool;
    /// Starts the offer; the SDP arrives as [`PeerEvent::LocalDescription`].
    /// `Err` on the answering side.
    fn create_offer(&self) -> Result<(), String>;
    /// Applies the peer's offer or answer; for an offer the answer follows as
    /// a local description.
    fn set_remote_description(
        &self,
        message_type: SignalingMessageType,
        sdp: &str,
    ) -> Result<(), String>;
    fn add_ice_candidate(&self, sdp_m_line_index: u32, candidate: &str) -> Result<(), String>;
    /// Tells the agent no more remote candidates come for this m-line.
    fn end_of_candidates(&self, sdp_m_line_index: u32);
    /// Bytes queued on `channel`; `u64::MAX` for an unknown or closed one.
    fn buffered_amount(&self, channel: WebRtcChannel) -> u64;
    fn send_text(&self, kind: WebRtcChannel, text: &str) -> Result<(), String>;
    fn channel_open(&self, kind: WebRtcChannel) -> bool;
    /// Connected, with every required channel open.
    fn media_ready(&self) -> bool;
    fn required_channels_open(&self) -> bool;
    /// `Ok(false)`: skipped because the liveness channel is backed up.
    fn send_heartbeat(&self, text: &str) -> Result<bool, String>;
    /// What to do when the file-data channel's buffer has drained.
    fn set_file_wake(&self, wake: Box<dyn Fn() + Send + Sync + 'static>);
    fn send_file_frame(&self, frame: Vec<u8>) -> Result<(), String>;
    /// Closes the connection; idempotent.
    fn close(&self);

    /// The selected path as the UI shows it; `None` until a pair is chosen.
    fn path(&self, via_relay: bool) -> Option<PathReading>;
    /// The peer's address on a LAN pair (where a fast lane may connect) and
    /// whether the pair goes through a relay.
    fn lane_address(&self) -> (Option<std::net::IpAddr>, bool);
    fn selected_pair_types(&self) -> Option<(Vec<String>, Option<u32>)>;
    fn selected_pair(&self) -> Option<SelectedPair>;

    /// Starts sharing this computer's screen for `owner`, replacing an earlier
    /// capture.
    fn start_desktop_screen_capture(
        &self,
        owner: u64,
        source: ScreenSource,
        width: i32,
        height: i32,
        request: ScreenRequest,
    ) -> Result<(), String>;
    /// [`Self::start_desktop_screen_capture`] for a retry: never takes a
    /// capture a newer share started meanwhile.
    fn retry_desktop_screen_capture(
        &self,
        owner: u64,
        source: ScreenSource,
        width: i32,
        height: i32,
        request: ScreenRequest,
    ) -> Result<(), String>;
    fn stop_desktop_screen_capture(&self);
    /// Stops the capture only when `owner` started it.
    fn stop_desktop_screen_capture_for(&self, owner: u64);
    fn desktop_screen_source_size(&self) -> Option<(i32, i32)>;
    fn desktop_screen_frames_sent(&self) -> u64;

    /// Whether the connection has a live audio section.
    fn audio_negotiated(&self) -> bool;
    fn start_audio_playback(&self, output: AudioOutput, phone: &str) -> Result<(), String>;
    fn set_audio_muted(&self, muted: bool);
    fn audio_muted(&self) -> bool;
    fn audio_playback(&self) -> Option<AudioOutput>;
    fn audio_received(&self) -> u64;
    fn stop_audio_playback(&self);
    fn start_audio_send(&self, source: AudioSource) -> Result<(), String>;
    fn audio_sending(&self) -> Option<AudioSource>;
    /// The name of what records it, as `PeerEvent::AudioSendFailed` says it.
    fn audio_send_source(&self) -> Option<String>;
    fn audio_sent(&self) -> u64;
    fn stop_audio_send(&self);
}

/// Makes a peer: the one place the backend is chosen (`webrtcbin`).
pub(crate) fn create_peer(
    initiator: bool,
    events: Sender<PeerEvent>,
    ice: &IceServerConfig,
    remote_device_id: &str,
) -> Result<Box<dyn PeerBackend>, String> {
    DesktopWebRtcPeer::new(initiator, events, ice).map(|peer| {
        peer.impair_for(remote_device_id); // debug builds with the test env only
        Box::new(peer) as Box<dyn PeerBackend>
    })
}

impl PeerBackend for DesktopWebRtcPeer {
    fn is_initiator(&self) -> bool {
        DesktopWebRtcPeer::is_initiator(self)
    }
    fn create_offer(&self) -> Result<(), String> {
        DesktopWebRtcPeer::create_offer(self)
    }
    fn set_remote_description(
        &self,
        message_type: SignalingMessageType,
        sdp: &str,
    ) -> Result<(), String> {
        DesktopWebRtcPeer::set_remote_description(self, message_type, sdp)
    }
    fn add_ice_candidate(&self, sdp_m_line_index: u32, candidate: &str) -> Result<(), String> {
        DesktopWebRtcPeer::add_ice_candidate(self, sdp_m_line_index, candidate)
    }
    fn end_of_candidates(&self, sdp_m_line_index: u32) {
        DesktopWebRtcPeer::end_of_candidates(self, sdp_m_line_index)
    }
    fn buffered_amount(&self, channel: WebRtcChannel) -> u64 {
        DesktopWebRtcPeer::buffered_amount(self, channel)
    }
    fn send_text(&self, kind: WebRtcChannel, text: &str) -> Result<(), String> {
        DesktopWebRtcPeer::send_text(self, kind, text)
    }
    fn channel_open(&self, kind: WebRtcChannel) -> bool {
        DesktopWebRtcPeer::channel_open(self, kind)
    }
    fn media_ready(&self) -> bool {
        DesktopWebRtcPeer::media_ready(self)
    }
    fn required_channels_open(&self) -> bool {
        DesktopWebRtcPeer::required_channels_open(self)
    }
    fn send_heartbeat(&self, text: &str) -> Result<bool, String> {
        DesktopWebRtcPeer::send_heartbeat(self, text)
    }
    fn set_file_wake(&self, wake: Box<dyn Fn() + Send + Sync + 'static>) {
        DesktopWebRtcPeer::set_file_wake(self, wake)
    }
    fn send_file_frame(&self, frame: Vec<u8>) -> Result<(), String> {
        DesktopWebRtcPeer::send_file_frame(self, frame)
    }
    fn close(&self) {
        DesktopWebRtcPeer::close(self)
    }
    fn path(&self, via_relay: bool) -> Option<PathReading> {
        DesktopWebRtcPeer::path(self, via_relay)
    }
    fn lane_address(&self) -> (Option<std::net::IpAddr>, bool) {
        DesktopWebRtcPeer::lane_address(self)
    }
    fn selected_pair_types(&self) -> Option<(Vec<String>, Option<u32>)> {
        DesktopWebRtcPeer::selected_pair_types(self)
    }
    fn selected_pair(&self) -> Option<SelectedPair> {
        DesktopWebRtcPeer::selected_pair(self)
    }
    fn start_desktop_screen_capture(
        &self,
        owner: u64,
        source: ScreenSource,
        width: i32,
        height: i32,
        request: ScreenRequest,
    ) -> Result<(), String> {
        DesktopWebRtcPeer::start_desktop_screen_capture(
            self,
            owner,
            source.try_into()?,
            width,
            height,
            request,
        )
    }
    fn retry_desktop_screen_capture(
        &self,
        owner: u64,
        source: ScreenSource,
        width: i32,
        height: i32,
        request: ScreenRequest,
    ) -> Result<(), String> {
        DesktopWebRtcPeer::retry_desktop_screen_capture(
            self,
            owner,
            source.try_into()?,
            width,
            height,
            request,
        )
    }
    fn stop_desktop_screen_capture(&self) {
        DesktopWebRtcPeer::stop_desktop_screen_capture(self)
    }
    fn stop_desktop_screen_capture_for(&self, owner: u64) {
        DesktopWebRtcPeer::stop_desktop_screen_capture_for(self, owner)
    }
    fn desktop_screen_source_size(&self) -> Option<(i32, i32)> {
        DesktopWebRtcPeer::desktop_screen_source_size(self)
    }
    fn desktop_screen_frames_sent(&self) -> u64 {
        DesktopWebRtcPeer::desktop_screen_frames_sent(self)
    }
    fn audio_negotiated(&self) -> bool {
        DesktopWebRtcPeer::audio_negotiated(self)
    }
    fn start_audio_playback(&self, output: AudioOutput, phone: &str) -> Result<(), String> {
        DesktopWebRtcPeer::start_audio_playback(self, output, phone)
    }
    fn set_audio_muted(&self, muted: bool) {
        DesktopWebRtcPeer::set_audio_muted(self, muted)
    }
    fn audio_muted(&self) -> bool {
        DesktopWebRtcPeer::audio_muted(self)
    }
    fn audio_playback(&self) -> Option<AudioOutput> {
        DesktopWebRtcPeer::audio_playback(self)
    }
    fn audio_received(&self) -> u64 {
        DesktopWebRtcPeer::audio_received(self)
    }
    fn stop_audio_playback(&self) {
        DesktopWebRtcPeer::stop_audio_playback(self)
    }
    fn start_audio_send(&self, source: AudioSource) -> Result<(), String> {
        DesktopWebRtcPeer::start_audio_send(self, source)
    }
    fn audio_sending(&self) -> Option<AudioSource> {
        DesktopWebRtcPeer::audio_sending(self)
    }
    fn audio_send_source(&self) -> Option<String> {
        DesktopWebRtcPeer::audio_send_source(self)
    }
    fn audio_sent(&self) -> u64 {
        DesktopWebRtcPeer::audio_sent(self)
    }
    fn stop_audio_send(&self) {
        DesktopWebRtcPeer::stop_audio_send(self)
    }
}
