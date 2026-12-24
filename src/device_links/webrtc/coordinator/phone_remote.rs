//! Viewing and controlling the phone from the desk: requests, the input lease
//! and its heartbeat, expired requests, denials, and the audio and capture
//! control messages.
//!
//! Sibling edges: `desktop_share` (one session per device serves both
//! directions). Outside: `remote_session`, `screen`, `capture`,
//! `audio`, `audio_session`, `config`, `daemon` (events, clipboard).

use super::*;

/// Refuses to view the phone while this desktop's own screen is being shared to
/// it. One session per device serves both directions, so starting would
/// overwrite the live share's session id while its capture keeps streaming.
pub(super) fn ensure_phone_view_allowed(device_id: &str) -> Result<(), String> {
    let sharing = desktop_portal_services()
        .lock()
        .map(|services| services.contains_key(device_id))
        .unwrap_or(false);
    if sharing {
        Err("The device is viewing this desktop. Stop that before viewing the device".to_string())
    } else {
        Ok(())
    }
}

/// What to do about a request that expired without an answer.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum ExpiredRequest {
    /// The phone asked to see this desktop and our consent dialog is still open.
    CancelDesktopShare,
    /// We asked to see the phone's screen and it never answered.
    ReleasePhoneView,
    Nothing,
}

pub(super) fn expired_request_action(
    previous: remote_session::SessionState,
    direction: Option<remote_session::ScreenDirection>,
) -> ExpiredRequest {
    match (previous, direction) {
        (
            remote_session::SessionState::RequestingView,
            Some(remote_session::ScreenDirection::DesktopToPhone),
        ) => ExpiredRequest::CancelDesktopShare,
        (
            remote_session::SessionState::RequestingView | remote_session::SessionState::Viewing,
            Some(remote_session::ScreenDirection::PhoneToDesktop),
        ) => ExpiredRequest::ReleasePhoneView,
        _ => ExpiredRequest::Nothing,
    }
}

/// Ends any remote-session request that has waited too long, so nothing stays
/// "requesting" forever on either side.
pub(super) fn expire_remote_requests(
    binding: &SessionBinding,
    attempt_id: &str,
    wire: &WebRtcWireBinding,
    sessions: &Arc<DeviceManager>,
) {
    let expired = remote_session::sessions().lock().ok().and_then(|mut open| {
        open.get_mut(&wire.peer_device_id).map(|session| {
            let direction = session.direction();
            let id = session.remote_session_id().map(str::to_string);
            (
                session.expire_pending(std::time::Instant::now()),
                direction,
                id,
            )
        })
    });
    let Some((Some(previous), direction, id)) = expired else {
        return;
    };
    debug_log!("[DeskLink] Remote-session request timed out while {previous:?}");
    match expired_request_action(previous, direction) {
        ExpiredRequest::CancelDesktopShare => {
            stop_desktop_portal_session(&wire.peer_device_id, None);
            crate::device_links::webrtc::screen::clear_stream(&wire.peer_device_id);
        }
        ExpiredRequest::ReleasePhoneView => {
            let (Some(id), Ok(peer)) = (id, sessions.active_webrtc_peer(binding, attempt_id))
            else {
                return;
            };
            let release = remote_session::ControlMessage::new(
                remote_session::ControlKind::Release,
                attempt_id,
                wire,
                &id,
                remote_session::sessions()
                    .lock()
                    .ok()
                    .and_then(|open| open.get(&wire.peer_device_id).map(|s| s.next_sequence()))
                    .unwrap_or(1),
                now_millis(),
            );
            let _ = send_remote_session_message(&*peer, wire, &release);
            end_screen_sound(&*peer, wire, attempt_id);
        }
        ExpiredRequest::Nothing => {}
    }
}

/// Begins a view of a peer's screen (a phone's or another computer's): ask for
/// it first, and request an input lease only after its capture reports
/// `screen-ready`. Refused with a reason when this build or the peer cannot
/// do it, instead of a tile that never shows anything.
///
/// Begins a desktop-driven phone session: request the phone's screen first,
/// then request an input lease only after its capture reports `screen-ready`.
pub(crate) fn start_phone_remote_control(
    sessions: &Arc<DeviceManager>,
    transport: &FeatureTransportSnapshot,
) -> Result<(), String> {
    if !transport.web_rtc_ready || !sessions.is_current(&transport.binding) {
        return Err("DeskLink remote control needs a ready WebRTC session".to_string());
    }
    let wire = transport
        .web_rtc_wire
        .as_ref()
        .ok_or_else(|| "DeskLink remote control has no authenticated wire binding".to_string())?;
    ensure_phone_view_allowed(&wire.peer_device_id)?;
    if let Some(reason) = crate::device_links::caps::screen_unsupported(&wire.peer_device_id, true)
    {
        return Err(reason);
    }
    let attempt_id = sessions
        .active_webrtc_attempt(&transport.binding)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "DeskLink remote control has no active WebRTC attempt".to_string())?;
    let (session_id, sequence) = {
        let mut open = remote_session::sessions()
            .lock()
            .map_err(|_| "DeskLink remote-session lock poisoned".to_string())?;
        let session = open.entry(wire.peer_device_id.clone()).or_default();
        let id = session.begin_view(remote_session::ScreenDirection::PhoneToDesktop);
        // Control comes with the view whenever the phone allows it: asked here, once.
        session.want_control_with_view();
        (id, session.next_sequence())
    };
    let mut message = remote_session::ControlMessage::new(
        remote_session::ControlKind::RequestView,
        &attempt_id,
        wire,
        &session_id,
        sequence,
        now_millis(),
    );
    message.set_screen(
        remote_session::ScreenDirection::PhoneToDesktop,
        crate::device_links::caps::legacy_peer(&wire.peer_device_id),
    );
    message.want_control = Some(true);
    let peer = transport
        .web_rtc_peer
        .as_ref()
        .ok_or_else(|| "DeskLink remote control has no active WebRTC peer".to_string())?;
    message.max_kbps = lan_ceiling_for(&**peer);
    if let Err(error) = send_remote_session_message(&**peer, wire, &message) {
        if let Ok(mut open) = remote_session::sessions().lock() {
            if let Some(session) = open.get_mut(&wire.peer_device_id) {
                session.stop();
            }
        }
        return Err(error);
    }
    Ok(())
}

/// A video stream that just arrived from `device_id` (`pad-added`): shown
/// while this computer views that device's screen; otherwise parked at once,
/// so the next view shows it again (`resume_parked`) with a keyframe.
///
/// The phone's first RTP can land after the view ended (the window closed
/// while its person tapped Allow). Published regardless, it stayed in the
/// registry: the next Phone Screen window showed its frozen last frame at once
/// as the live picture, over "tap Allow there", and never timed out the ask.
/// This computer could not attach the phone's picture: end the view, tell the
/// phone, and let the window say so (it otherwise blames the phone after 60 s).
pub(super) fn fail_phone_view(
    binding: &SessionBinding,
    attempt_id: &str,
    wire: &WebRtcWireBinding,
    sessions: &Arc<DeviceManager>,
    detail: &str,
) {
    let reason = "This computer could not show the picture";
    debug_log!("[DeskLink] {reason}: {detail}");
    let release = remote_session::sessions().lock().ok().and_then(|mut open| {
        let session = open.get_mut(&wire.peer_device_id)?;
        if session.direction() != Some(remote_session::ScreenDirection::PhoneToDesktop) {
            return None;
        }
        let id = session.remote_session_id().map(str::to_string);
        let sequence = session.next_sequence();
        session.fail_viewing(reason);
        id.map(|id| {
            let mut release = remote_session::ControlMessage::new(
                remote_session::ControlKind::Release,
                attempt_id,
                wire,
                &id,
                sequence,
                now_millis(),
            );
            release.reason = Some(reason.to_string());
            release
        })
    });
    crate::device_links::webrtc::screen::clear_stream(&wire.peer_device_id);
    if let (Some(release), Ok(peer)) = (release, sessions.active_webrtc_peer(binding, attempt_id)) {
        let _ = send_remote_session_message(&*peer, wire, &release);
        end_screen_sound(&*peer, wire, attempt_id);
    }
}

pub(super) fn show_phone_stream(
    device_id: &str,
    stream: crate::device_links::webrtc::screen::ScreenStream,
) {
    crate::device_links::webrtc::screen::publish_stream(device_id, stream);
    // Read after publishing: a stop that ran meanwhile has either cleared
    // this stream already, or is seen here.
    let wanted = remote_session::sessions()
        .lock()
        .ok()
        .and_then(|open| open.get(device_id).map(|session| session.viewing_peer()))
        .unwrap_or(false);
    if !wanted {
        crate::device_links::webrtc::screen::clear_stream(device_id);
    }
}

/// The phone offered its own screen unasked: adopt its id and answer with an
/// ordinary `request-view` (the phone has its consent already), and open the
/// Phone Screen window; or `view-denied`, reason `busy`, while any session is
/// under way.
pub(super) fn take_up_phone_offer(
    binding: &SessionBinding,
    attempt_id: &str,
    wire: &WebRtcWireBinding,
    offer: &remote_session::ControlMessage,
    sessions: &Arc<DeviceManager>,
    events: &Arc<Mutex<Vec<DaemonEvent>>>,
) -> Result<(), String> {
    if offer.local_direction() != Some(remote_session::ScreenDirection::PhoneToDesktop) {
        return Err("A screen offer must be the sender's own screen".to_string());
    }
    if crate::device_links::caps::screen_unsupported(&wire.peer_device_id, true).is_some() {
        return Err("This build cannot show another screen".to_string());
    }
    let busy = desktop_portal_services()
        .lock()
        .is_ok_and(|services| services.contains_key(&wire.peer_device_id));
    let (adopted, sequence) = {
        let mut open = remote_session::sessions()
            .lock()
            .map_err(|_| "DeskLink remote-session lock poisoned".to_string())?;
        let session = open.entry(wire.peer_device_id.clone()).or_default();
        let adopted = if busy {
            Err("busy".to_string())
        } else {
            session.adopt_offer(&offer.remote_session_id)
        };
        (adopted, session.next_sequence())
    };
    if adopted.as_ref().is_err_and(|reason| reason == "stale") {
        // Not asked for now: no request-view, and no denial either.
        return Ok(());
    }
    let peer = sessions
        .active_webrtc_peer(binding, attempt_id)
        .map_err(|error| error.to_string())?;
    let reply = match adopted {
        Ok(()) => {
            let mut request = remote_session::ControlMessage::new(
                remote_session::ControlKind::RequestView,
                attempt_id,
                wire,
                &offer.remote_session_id,
                sequence,
                now_millis(),
            );
            request.set_screen(
                remote_session::ScreenDirection::PhoneToDesktop,
                crate::device_links::caps::legacy_peer(&wire.peer_device_id),
            );
            request.want_control = Some(true);
            request.max_kbps = lan_ceiling_for(&*peer);
            if let Ok(mut open) = remote_session::sessions().lock() {
                if let Some(session) = open.get_mut(&wire.peer_device_id) {
                    session.want_control_with_view();
                }
            }
            crate::device_links::daemon::push_event(
                events,
                DaemonEvent::PhoneScreenOffered {
                    device_id: wire.peer_device_id.clone(),
                },
            );
            request
        }
        Err(reason) => {
            let mut denied = remote_session::ControlMessage::new(
                remote_session::ControlKind::ViewDenied,
                attempt_id,
                wire,
                &offer.remote_session_id,
                sequence,
                now_millis(),
            );
            denied.reason = Some(reason);
            denied
        }
    };
    send_remote_session_message(&*peer, wire, &reply)
}

/// Asks the phone for control again while its screen is being viewed. The
/// phone refuses while its accessibility service is not running, and control
/// used to be asked for only once (at screen-ready): enabling the service
/// afterwards changed nothing and the window sat on "requesting control".
pub(crate) fn request_phone_control(
    sessions: &Arc<DeviceManager>,
    transport: &FeatureTransportSnapshot,
) -> Result<(), String> {
    if !transport.web_rtc_ready || !sessions.is_current(&transport.binding) {
        return Err("DeskLink remote control needs a ready WebRTC session".to_string());
    }
    let wire = transport
        .web_rtc_wire
        .as_ref()
        .ok_or_else(|| "DeskLink remote control has no authenticated wire binding".to_string())?;
    let attempt_id = sessions
        .active_webrtc_attempt(&transport.binding)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "DeskLink remote control has no active WebRTC attempt".to_string())?;
    let message = {
        let mut open = remote_session::sessions()
            .lock()
            .map_err(|_| "DeskLink remote-session lock poisoned".to_string())?;
        let Some(session) = open.get_mut(&wire.peer_device_id) else {
            return Ok(());
        };
        if session.state() != remote_session::SessionState::Viewing
            || session.direction() != Some(remote_session::ScreenDirection::PhoneToDesktop)
        {
            return Ok(());
        }
        // The phone answers `wantControl` right after screen-ready, and a refusal
        // for good (not allowed, cannot be controlled) is not asked again.
        if session.control_pending_push() || session.control_refused_for_good() {
            return Ok(());
        }
        let Some(session_id) = session.remote_session_id().map(str::to_string) else {
            return Ok(());
        };
        session.begin_control()?;
        remote_session::ControlMessage::new(
            remote_session::ControlKind::RequestControl,
            &attempt_id,
            wire,
            &session_id,
            session.next_sequence(),
            now_millis(),
        )
    };
    let peer = transport
        .web_rtc_peer
        .as_ref()
        .ok_or_else(|| "DeskLink remote control has no active WebRTC peer".to_string())?;
    send_remote_session_message(&**peer, wire, &message)
}

pub(crate) fn stamp_remote_input(
    device_id: &str,
    packet: &mut NetworkPacket,
) -> Result<(), String> {
    let mut open = remote_session::sessions()
        .lock()
        .map_err(|_| "DeskLink remote-session lock poisoned".to_string())?;
    open.get_mut(device_id)
        .ok_or_else(|| "DeskLink remote-control session has not started".to_string())?
        .stamp_input(packet)
}

pub(crate) fn has_remote_control_lease(device_id: &str) -> bool {
    remote_session::sessions()
        .lock()
        .ok()
        .and_then(|sessions| {
            sessions
                .get(device_id)
                .map(|session| session.heartbeat_lease(now_millis()).is_some())
        })
        .unwrap_or(false)
}

pub(super) fn send_remote_heartbeat(
    binding: &SessionBinding,
    attempt_id: &str,
    wire: &WebRtcWireBinding,
    sessions: &Arc<DeviceManager>,
) -> Result<(), String> {
    let now = now_millis();
    let message = {
        let mut open = remote_session::sessions()
            .lock()
            .map_err(|_| "DeskLink remote-session lock poisoned".to_string())?;
        let Some(session) = open.get_mut(&wire.peer_device_id) else {
            return Ok(());
        };
        let Some(lease) = session.heartbeat_lease(now).cloned() else {
            return Ok(());
        };
        let session_id = session
            .remote_session_id()
            .ok_or_else(|| "DeskLink remote-control session has no id".to_string())?
            .to_string();
        let mut message = remote_session::ControlMessage::new(
            remote_session::ControlKind::Heartbeat,
            attempt_id,
            wire,
            &session_id,
            session.next_sequence(),
            now,
        );
        message.lease_id = Some(lease.id);
        message.owner_device_id = Some(wire.sender_device_id.clone());
        message
    };
    let peer = sessions
        .active_webrtc_peer(binding, attempt_id)
        .map_err(|error| error.to_string())?;
    send_remote_session_message(&*peer, wire, &message)?;
    if let Ok(mut open) = remote_session::sessions().lock() {
        if let Some(session) = open.get_mut(&wire.peer_device_id) {
            session.accept(&message, now)?;
        }
    }
    Ok(())
}

pub(crate) fn stop_phone_remote_control(
    sessions: &Arc<DeviceManager>,
    transport: &FeatureTransportSnapshot,
) -> Result<(), String> {
    let Some(wire) = transport.web_rtc_wire.as_ref() else {
        return Ok(());
    };
    let Some(attempt_id) = sessions
        .active_webrtc_attempt(&transport.binding)
        .map_err(|error| error.to_string())?
    else {
        return Ok(());
    };
    let message = {
        let mut open = remote_session::sessions()
            .lock()
            .map_err(|_| "DeskLink remote-session lock poisoned".to_string())?;
        let Some(session) = open.get_mut(&wire.peer_device_id) else {
            return Ok(());
        };
        // This ends the desktop's view of the *phone*. When the session is the
        // phone viewing this desktop, releasing it here would end that share's
        // session state while its portal capture kept streaming.
        if session.direction() == Some(remote_session::ScreenDirection::DesktopToPhone) {
            return Ok(());
        }
        let Some(session_id) = session.remote_session_id().map(str::to_string) else {
            session.stop();
            return Ok(());
        };
        remote_session::ControlMessage::new(
            remote_session::ControlKind::Release,
            &attempt_id,
            wire,
            &session_id,
            session.next_sequence(),
            now_millis(),
        )
    };
    let send_result = if transport.web_rtc_ready {
        if let Some(peer) = &transport.web_rtc_peer {
            send_remote_session_message(&**peer, wire, &message)
        } else {
            Ok(())
        }
    } else {
        Ok(())
    };
    if let Ok(mut open) = remote_session::sessions().lock() {
        if let Some(session) = open.get_mut(&wire.peer_device_id) {
            session.stop_viewing();
        }
    }
    crate::device_links::webrtc::screen::clear_stream(&wire.peer_device_id);
    if let Some(peer) = &transport.web_rtc_peer {
        end_screen_sound(&**peer, wire, &attempt_id);
    }
    send_result
}

/// Sound with a screen share, viewer side: asks the holder for its system
/// sound once its screen is live, to be played once here. Not asked while
/// this computer sends its own system sound to the same peer (its monitor
/// would hear what plays here: a loop), nor when one is already asked.
pub(super) fn ask_screen_sound(
    peer: &dyn PeerBackend,
    wire: &WebRtcWireBinding,
    attempt_id: &str,
) -> Result<(), String> {
    use crate::device_links::webrtc::audio::Source;
    use crate::device_links::webrtc::audio_session;
    let device_id = &wire.peer_device_id;
    audio_session::begin_screen(device_id);
    if !peer.audio_negotiated()
        || audio_session::sending_system(device_id)
        || audio_session::status(device_id).1.is_some()
    {
        return Ok(());
    }
    let build = |kind, id: &str, sequence| {
        remote_session::ControlMessage::new(kind, attempt_id, wire, id, sequence, now_millis())
    };
    for message in audio_session::ask_phone(device_id, Source::System, true, &build) {
        send_remote_session_message(peer, wire, &message)?;
    }
    Ok(())
}

/// Said after every start and stop: what is recorded is what the session
/// says. Two threads start and stop it (a switch here, a message from the
/// phone), and whichever is last puts it right; without it a microphone could
/// go on with every switch off, or in place of the computer's sound.
pub(super) fn settle_sending(peer: &dyn PeerBackend, device_id: &str) {
    use crate::device_links::webrtc::audio_session;
    loop {
        // One not live yet is left to its own start, which ends here too.
        let wanted = match audio_session::status(device_id).0 {
            Some(session) if !session.live => return,
            session => session.map(|session| session.source),
        };
        match wanted {
            now if now == peer.audio_sending() => return,
            None => peer.stop_audio_send(),
            Some(source) => {
                if peer.start_audio_send(source).is_err() {
                    return peer.stop_audio_send();
                }
            }
        }
    }
}

/// Sound with a screen share, holder side. A peer that reads an unasked
/// `audio-ready` (a phone) is offered this computer's system sound as the
/// share goes live; a computer viewer asks for it itself (`ask_screen_sound`)
/// and is answered by `handle_audio_message`. One audio path per share: a
/// live system sound to the peer is the share's already, and nothing is
/// offered while this computer plays that peer's sound (a loop).
pub(super) fn offer_screen_sound(
    peer: &dyn PeerBackend,
    wire: &WebRtcWireBinding,
    attempt_id: &str,
) -> Result<(), String> {
    use crate::device_links::webrtc::audio::Source;
    use crate::device_links::webrtc::audio_session;
    let device_id = &wire.peer_device_id;
    audio_session::begin_screen(device_id);
    if !crate::device_links::caps::legacy_peer(device_id)
        || !peer.audio_negotiated()
        || audio_session::hearing_system(device_id)
        || audio_session::sending_system(device_id)
    {
        return Ok(());
    }
    let build = |kind, id: &str, sequence| {
        remote_session::ControlMessage::new(kind, attempt_id, wire, id, sequence, now_millis())
    };
    let (id, replaced) = audio_session::offer_desk_sound(device_id, true, &build);
    if let Some(stop) = replaced {
        send_remote_session_message(peer, wire, &stop)?;
    }
    if let Err(error) = peer.start_audio_send(Source::System) {
        audio_session::stop(device_id, true, &build);
        settle_sending(peer, device_id);
        // No sound is not a failed share.
        debug_log!("[DeskLink] No sound with the screen share: {error}");
        return Ok(());
    }
    let ready = audio_session::sending_started(device_id, &id, &build);
    settle_sending(peer, device_id);
    match ready {
        Some(ready) => send_remote_session_message(peer, wire, &ready),
        None => Ok(()),
    }
}

/// The share ended: the sound that went with it ends too (the capture or the
/// playback stops, the peer is told), and nothing else.
pub(super) fn end_screen_sound(peer: &dyn PeerBackend, wire: &WebRtcWireBinding, attempt_id: &str) {
    use crate::device_links::webrtc::audio_session;
    let build = |kind, id: &str, sequence| {
        remote_session::ControlMessage::new(kind, attempt_id, wire, id, sequence, now_millis())
    };
    let ended = audio_session::end_screen(&wire.peer_device_id, &build);
    if ended.sending {
        settle_sending(peer, &wire.peer_device_id);
    }
    if ended.hearing {
        peer.stop_audio_playback();
    }
    for message in &ended.messages {
        let _ = send_remote_session_message(peer, wire, message);
    }
}

/// Refuses a `request-view` and ends this side's session for it, so a denied
/// request does not linger as `RequestingView` until it times out.
pub(super) fn deny_view(
    peer: &dyn PeerBackend,
    wire: &WebRtcWireBinding,
    attempt_id: &str,
    remote_session_id: &str,
    sequence: i64,
    reason: String,
) -> Result<(), String> {
    let mut denied = remote_session::ControlMessage::new(
        remote_session::ControlKind::ViewDenied,
        attempt_id,
        wire,
        remote_session_id,
        sequence,
        now_millis(),
    );
    denied.reason = Some(reason);
    apply_own_denial(&wire.peer_device_id, &denied);
    send_remote_session_message(peer, wire, &denied)
}

/// Applies a denial this side sent to its own copy of the session.
pub(super) fn apply_own_denial(device_id: &str, denial: &remote_session::ControlMessage) {
    if let Ok(mut open) = remote_session::sessions().lock() {
        if let Some(session) = open.get_mut(device_id) {
            let _ = session.accept(denial, now_millis());
        }
    }
}

/// Sends the control message `make` builds (from a kind, session id and
/// sequence) to the phone over its ready link.
fn send_control_message(
    sessions: &Arc<DeviceManager>,
    transport: &FeatureTransportSnapshot,
    make: impl FnOnce(
        &dyn Fn(remote_session::ControlKind, &str, i64) -> remote_session::ControlMessage,
    ) -> Option<remote_session::ControlMessage>,
) -> Result<(), String> {
    if !transport.web_rtc_ready || !sessions.is_current(&transport.binding) {
        return Err("The device is not connected".to_string());
    }
    let wire = transport
        .web_rtc_wire
        .as_ref()
        .ok_or_else(|| "The device is not connected".to_string())?;
    let attempt_id = sessions
        .active_webrtc_attempt(&transport.binding)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "The device is not connected".to_string())?;
    let build = |kind, id: &str, sequence| {
        remote_session::ControlMessage::new(kind, &attempt_id, wire, id, sequence, now_millis())
    };
    let Some(message) = make(&build) else {
        return Ok(());
    };
    let peer = transport
        .web_rtc_peer
        .as_ref()
        .ok_or_else(|| "The device is not connected".to_string())?;
    send_remote_session_message(&**peer, wire, &message)
}

/// The phone's sound reached this computer but could not be played: the phone
/// is told to stop sending and the person is told why nothing is heard.
pub(super) fn audio_playback_failed(
    binding: &SessionBinding,
    attempt_id: &str,
    wire: &WebRtcWireBinding,
    sessions: &Arc<DeviceManager>,
    events: &Arc<Mutex<Vec<DaemonEvent>>>,
    detail: &str,
) {
    use crate::device_links::webrtc::audio_session;
    let device_id = &wire.peer_device_id;
    let phone = &binding.link.info.name;
    eprintln!("[DeskLink] Could not play {phone}'s sound: {detail}");
    let mic = audio_session::status(device_id)
        .1
        .is_some_and(|session| session.source == crate::device_links::webrtc::audio::Source::Mic);
    let build = |kind, id: &str, sequence| {
        remote_session::ControlMessage::new(kind, attempt_id, wire, id, sequence, now_millis())
    };
    let news = audio_session::failure_is_news(device_id);
    let Some(stop) = audio_session::stop_because(device_id, false, "unavailable", &build) else {
        return;
    };
    if let Ok(peer) = sessions.active_webrtc_peer(binding, attempt_id) {
        peer.stop_audio_playback();
        let _ = send_remote_session_message(&*peer, wire, &stop);
    }
    if !news {
        return;
    }
    crate::device_links::daemon::push_event(
        events,
        DaemonEvent::SoundNotice {
            device_id: device_id.clone(),
            message: audio_session::reason_words(phone, "unavailable", mic),
        },
    );
}

/// This computer's sound (or microphone) stopped under way: the phone and the
/// person are told, so no switch says "on" over silence.
pub(super) fn audio_send_failed(
    binding: &SessionBinding,
    attempt_id: &str,
    wire: &WebRtcWireBinding,
    sessions: &Arc<DeviceManager>,
    events: &Arc<Mutex<Vec<DaemonEvent>>>,
    source: &str,
    detail: &str,
) {
    use crate::device_links::webrtc::audio_session;
    let device_id = &wire.peer_device_id;
    // The last word of a recording already replaced: the one running is fine.
    if (sessions.active_webrtc_peer(binding, attempt_id))
        .is_ok_and(|peer| peer.audio_send_source().is_some_and(|now| now != source))
    {
        return;
    }
    eprintln!("[DeskLink] Sound to {device_id} stopped: {detail}");
    let build = |kind, id: &str, sequence| {
        remote_session::ControlMessage::new(kind, attempt_id, wire, id, sequence, now_millis())
    };
    let Some(stop) = audio_session::stop_because(device_id, true, "unavailable", &build) else {
        return;
    };
    if let Ok(peer) = sessions.active_webrtc_peer(binding, attempt_id) {
        peer.stop_audio_send();
        let _ = send_remote_session_message(&*peer, wire, &stop);
    }
    crate::device_links::daemon::push_event(
        events,
        DaemonEvent::SoundNotice {
            device_id: device_id.clone(),
            message: format!(
                "The sound to {} stopped: this computer could not record its sound. Turn it on again.",
                binding.link.info.name
            ),
        },
    );
}

/// A phone's `audio-*` message (F1 A2): start or stop sending this
/// computer's sound, or play the phone's.
pub(super) fn handle_audio_message(
    binding: &SessionBinding,
    attempt_id: &str,
    wire: &WebRtcWireBinding,
    message: &remote_session::ControlMessage,
    sessions: &Arc<DeviceManager>,
    events: &Arc<Mutex<Vec<DaemonEvent>>>,
) -> Result<(), String> {
    use crate::device_links::webrtc::audio_session::{self, Step};
    let device_id = &wire.peer_device_id;
    let phone = &binding.link.info.name;
    let peer = sessions
        .active_webrtc_peer(binding, attempt_id)
        .map_err(|error| error.to_string())?;
    let build = |kind, id: &str, sequence| {
        remote_session::ControlMessage::new(kind, attempt_id, wire, id, sequence, now_millis())
    };
    let mic_allowed = crate::device_links::config::app_settings().lets_hear_microphone(device_id);
    let notice = |text: String| {
        crate::device_links::daemon::push_event(
            events,
            DaemonEvent::SoundNotice {
                device_id: device_id.clone(),
                message: text,
            },
        );
    };
    // What was being heard, for the words of a refusal.
    let hearing_mic = audio_session::status(device_id)
        .1
        .is_some_and(|session| session.source == crate::device_links::webrtc::audio::Source::Mic);
    match audio_session::handle(device_id, message, mic_allowed, &build) {
        Step::Send { id, source, .. } => match peer.start_audio_send(source) {
            Ok(()) => {
                let ready = audio_session::sending_started(device_id, &id, &build);
                settle_sending(&*peer, device_id);
                if let Some(ready) = ready {
                    send_remote_session_message(&*peer, wire, &ready)?;
                }
            }
            Err(error) => {
                eprintln!("[DeskLink] Could not send sound to {phone}: {error}");
                peer.stop_audio_send();
                let denied = audio_session::sending_failed(device_id, &id, &build);
                settle_sending(&*peer, device_id);
                send_remote_session_message(&*peer, wire, &denied)?;
            }
        },
        Step::Deny(denied) => send_remote_session_message(&*peer, wire, &denied)?,
        Step::Ask(source) => ask_for_phone_sound(&*peer, device_id, wire, source, &build)?,
        Step::Hear(source) => {
            let output = if source == crate::device_links::webrtc::audio::Source::Mic {
                crate::device_links::webrtc::audio::Output::Microphone
            } else {
                crate::device_links::webrtc::audio::Output::Speakers
            };
            // Playing failed (no PipeWire, a missing plugin): the phone is told
            // and stops sending, the person is told why nothing is heard.
            if let Err(error) = peer.start_audio_playback(output, phone) {
                eprintln!("[DeskLink] Could not play {phone}'s sound: {error}");
                peer.stop_audio_playback();
                let news = audio_session::failure_is_news(device_id);
                if let Some(stop) =
                    audio_session::stop_because(device_id, false, "unavailable", &build)
                {
                    send_remote_session_message(&*peer, wire, &stop)?;
                }
                if news {
                    notice(audio_session::reason_words(
                        phone,
                        "unavailable",
                        hearing_mic,
                    ));
                }
            }
        }
        Step::StopSending(reason) => {
            settle_sending(&*peer, device_id);
            if let Some(reason) = reason {
                notice(audio_session::not_played_words(phone, &reason));
            }
        }
        Step::StopHearing(reason) => {
            peer.stop_audio_playback();
            if let Some(reason) = reason {
                // From the phone, "unavailable" is about the phone.
                let reason = if reason == "unavailable" {
                    "not_started"
                } else {
                    &reason
                };
                notice(audio_session::reason_words(phone, reason, hearing_mic));
            }
        }
        Step::Ignored => {}
    }
    Ok(())
}

/// A phone's `capture-*` message (F3): text goes on the clipboard (a Wi-Fi
/// QR code also offers to join), a file is awaited, an end is said.
pub(super) fn handle_capture_message(
    device_id: &str,
    phone: &str,
    message: &remote_session::ControlMessage,
) {
    use crate::device_links::daemon::handle::DaemonEvent;
    use crate::device_links::webrtc::capture::{self, Outcome};
    match capture::handle(device_id, phone, message) {
        Outcome::Text { kind, text } => {
            crate::device_links::daemon::clipboard::note_from_phone(&text, device_id);
            crate::platform::Platform::current()
                .clipboard
                .set_text_from_peer(&text);
            let wifi = (kind == "qr").then(|| capture::wifi(&text)).flatten();
            let event = match wifi {
                Some(network) => DaemonEvent::WifiFromPhone {
                    device_id: device_id.to_string(),
                    network,
                },
                None => DaemonEvent::CaptureNotice {
                    device_id: device_id.to_string(),
                    message: if kind == "qr" {
                        format!("QR code from {phone} copied")
                    } else {
                        format!("Text from {phone} copied — paste it anywhere")
                    },
                },
            };
            capture::notify(event);
        }
        Outcome::Ended(Some(words)) => capture::notify(DaemonEvent::CaptureNotice {
            device_id: device_id.to_string(),
            message: words,
        }),
        Outcome::AwaitFile | Outcome::Ended(None) | Outcome::Ignored => {}
    }
}

/// Asks the phone for a photo, scan, text or QR code (F3), or (`kind`
/// "cancel") cancels the open one.
pub(crate) fn capture_request(
    sessions: &Arc<DeviceManager>,
    transport: &FeatureTransportSnapshot,
    kind: &str,
    target: &str,
) -> Result<(), String> {
    let device_id = transport.binding.device_id.clone();
    send_control_message(sessions, transport, |build| {
        if kind == "cancel" {
            crate::device_links::webrtc::capture::cancel(&device_id, build)
        } else if crate::device_links::webrtc::capture::KINDS.contains(&kind) {
            Some(crate::device_links::webrtc::capture::begin(
                &device_id, kind, target, build,
            ))
        } else {
            None
        }
    })
}

/// What the desk's sound switches do (F1): `desk-sound` sends this
/// computer's sound to the phone, `phone-sound` / `phone-mic` play the
/// phone's sound here or publish its microphone as "DeskLink Microphone".
pub(crate) fn audio_switch(
    sessions: &Arc<DeviceManager>,
    transport: &FeatureTransportSnapshot,
    what: &str,
    on: bool,
) -> Result<(), String> {
    use crate::device_links::webrtc::audio::Source;
    use crate::device_links::webrtc::audio_session;
    let not_connected = || "The device is not connected".to_string();
    // The screen share's mute button: silences the received sound, ends nothing.
    if what == "screen-mute" {
        audio_session::set_muted(&transport.binding.device_id, on);
        if let Some(peer) = &transport.web_rtc_peer {
            peer.set_audio_muted(on);
        }
        return Ok(());
    }
    if !transport.web_rtc_ready || !sessions.is_current(&transport.binding) {
        return Err(not_connected());
    }
    let wire = transport.web_rtc_wire.as_ref().ok_or_else(not_connected)?;
    let peer = transport.web_rtc_peer.as_ref().ok_or_else(not_connected)?;
    let attempt_id = sessions
        .active_webrtc_attempt(&transport.binding)
        .map_err(|error| error.to_string())?
        .ok_or_else(not_connected)?;
    let device_id = &transport.binding.device_id;
    let build = |kind, id: &str, sequence| {
        remote_session::ControlMessage::new(kind, &attempt_id, wire, id, sequence, now_millis())
    };
    let sending = what == "desk-sound";
    // Sound both ways at once would loop through each side's capture: the
    // newer switch wins, and the other one stops.
    if on && sending && audio_session::hearing_system(device_id) {
        peer.stop_audio_playback();
        if let Some(stop) = audio_session::stop(device_id, false, &build) {
            send_remote_session_message(&**peer, wire, &stop)?;
        }
    }
    if !on {
        let stopped = audio_session::stop(device_id, sending, &build);
        if sending {
            settle_sending(&**peer, device_id);
        } else {
            peer.stop_audio_playback();
        }
        return match stopped {
            Some(stop) => send_remote_session_message(&**peer, wire, &stop),
            None => Ok(()),
        };
    }
    if sending {
        // The phone asked for it already: that session goes on.
        if audio_session::sending_system(device_id) {
            return Ok(());
        }
        let (id, replaced) = audio_session::offer_desk_sound(device_id, false, &build);
        if let Some(stop) = replaced {
            send_remote_session_message(&**peer, wire, &stop)?;
        }
        if let Err(error) = peer.start_audio_send(Source::System) {
            audio_session::stop(device_id, true, &build);
            settle_sending(&**peer, device_id);
            return Err(error);
        }
        let ready = audio_session::sending_started(device_id, &id, &build);
        settle_sending(&**peer, device_id);
        return match ready {
            Some(ready) => send_remote_session_message(&**peer, wire, &ready),
            None => Ok(()),
        };
    }
    let source = if what == "phone-mic" {
        Source::Mic
    } else {
        Source::System
    };
    ask_for_phone_sound(&**peer, device_id, wire, source, &build)
}

/// Asks the phone for its sound or microphone, from the switch here or from
/// the phone's own ("hear me").
fn ask_for_phone_sound(
    peer: &dyn PeerBackend,
    device_id: &str,
    wire: &WebRtcWireBinding,
    source: crate::device_links::webrtc::audio::Source,
    build: crate::device_links::webrtc::audio_session::Build,
) -> Result<(), String> {
    use crate::device_links::webrtc::audio::Source;
    use crate::device_links::webrtc::audio_session;
    if !peer.audio_negotiated() {
        return Err("This device's DeskLink cannot send sound yet (update it)".to_string());
    }
    // Sound both ways at once would loop: the newer one wins.
    if source == Source::System && audio_session::sending_system(device_id) {
        let stopped = audio_session::stop(device_id, true, build);
        settle_sending(peer, device_id);
        if let Some(stop) = stopped {
            send_remote_session_message(peer, wire, &stop)?;
        }
    }
    // A replaced session's sound stops here; the new one plays on `audio-ready`.
    peer.stop_audio_playback();
    for message in audio_session::ask_phone(device_id, source, false, build) {
        send_remote_session_message(peer, wire, &message)?;
    }
    Ok(())
}

pub(super) fn send_remote_session_message(
    peer: &dyn PeerBackend,
    wire: &WebRtcWireBinding,
    message: &remote_session::ControlMessage,
) -> Result<(), String> {
    let payload = message.to_json();
    let envelope = WebRtcEnvelope::create(
        wire,
        WebRtcChannel::Control,
        remote_session::MESSAGE_TYPE,
        &payload,
        now_millis(),
    )?;
    let text = String::from_utf8(envelope.to_json()?)
        .map_err(|_| "DeskLink remote-session envelope was not UTF-8".to_string())?;
    peer.send_text(WebRtcChannel::Control, &text)
}

/// Why the phone may not control this screen when the session and password
/// allowed it: the control session lapsed, the desktop can only show its
/// screen (sway, Hyprland, COSMIC: ScreenCast without RemoteDesktop, so
/// there is no switch to turn on), or the picture alone was approved.
pub(super) fn control_denied_reason(can_control: bool, view_only_desktop: bool) -> String {
    if can_control {
        "Control on the computer stopped. Ask again.".to_string()
    } else if view_only_desktop {
        "This computer's desktop lets the device watch its screen but not control it. Only \
         GNOME and KDE Plasma allow control."
            .to_string()
    } else {
        "The computer shared its screen without control. Reopen the screen and, on the \
         computer, turn on \"Allow remote interaction\" before sharing."
            .to_string()
    }
}

/// The LAN bitrate ceiling to tell the phone: only on a host/prflx pair and only when the kernel's grant
/// was read back; anything else is `None` and the phone keeps its 24 Mbps.
fn lan_ceiling_for(peer: &dyn PeerBackend) -> Option<i64> {
    peer.lane_address().0?;
    crate::device_links::webrtc::peer_connection::granted_lan_ceiling_kbps()
}
