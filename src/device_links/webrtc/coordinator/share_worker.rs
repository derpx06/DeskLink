//! The share worker: one thread per shared screen that starts the portal
//! session (with retries and the extended display), forwards the phone's
//! input, watches the capture's health and cleans up however it ends.
//!
//! Sibling edges: `desktop_share` (the service registry, approvals, failure
//! notices), `phone_remote` (`send_remote_session_message`), and the parent's
//! helpers (`now_millis`). Outside: `remote_desktop_portal`, `screen`,
//! `remote_session`, `text_focus`, `virtual_display`, `config` (the remembered
//! grant), `daemon::state`.

use super::*;

/// Runs when a portal worker ends, **however** it ends: every early return and
/// an unwinding panic included. The scattered per-return cleanup it replaces
/// missed the paths that left the registry entry behind, after which every later
/// share for the device failed as "already active".
struct PortalWorkerCleanup {
    device_id: String,
    id: u64,
    peer: Arc<dyn PeerBackend>,
    /// Dropped last of all: tells a share waiting to replace this one.
    _done: mpsc::Sender<()>,
}

/// Declared right after the portal, so it runs *before* the portal closes:
/// the capture is stopped (pipeline to NULL) while its PipeWire node still
/// exists. The other way round, `Session.Close` removed the node under a
/// PLAYING `pipewiresrc` (`not-negotiated`, `not-linked`).
struct StopCaptureFirst {
    id: u64,
    peer: Arc<dyn PeerBackend>,
}

impl Drop for StopCaptureFirst {
    fn drop(&mut self) {
        self.peer.stop_desktop_screen_capture_for(self.id);
    }
}

impl Drop for PortalWorkerCleanup {
    fn drop(&mut self) {
        remove_service_if_current(&self.device_id, self.id);
        self.peer.stop_desktop_screen_capture_for(self.id);
    }
}

/// How often the holder restates `view-granted` while its person answers the
/// prompt (a third of the viewer's 30 s wait).
pub(super) const GRANTED_RESTATE: std::time::Duration = std::time::Duration::from_secs(10);

/// A share whose capture produces nothing for this long is rebuilt. The
/// source re-sends its last frame every 200 ms even on a still desktop, so
/// silence means the stream died (PipeWire errors, a failed negotiation) and
/// the phone would otherwise wait for a picture forever.
pub(super) const CAPTURE_STALL: std::time::Duration = std::time::Duration::from_secs(3);
/// Rebuilds in a row without steady video before the share is reported
/// failed to the phone (`screen-stopped`, "not producing any video"): about
/// 15 s, which outlasts a WirePlumber restart (measured: back within ~1 s,
/// and it crashed several times in a minute when bluetoothd did).
pub(super) const CAPTURE_RESTARTS: u32 = 5;

/// Why a share ended when its capture never came back.
const STOPPED_SENDING: &str = "The computer stopped sending its screen. Try again; if it keeps happening, restart DeskLink on the computer.";

/// What the capture watchdog does on one look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CaptureCheck {
    /// Video moved; `reset` clears the rebuild count (it kept flowing long
    /// enough after the last rebuild).
    Flowing { reset: bool },
    /// Quiet, not for long enough to act on.
    Wait,
    /// Quiet because the link is not ready (connecting, a blip, the phone
    /// dozing): `webrtcbin` holds the capture's thread until it is, so the
    /// silence says nothing about the capture. The stall clock stops.
    Hold,
    /// Rebuild the capture on the same portal stream (no dialog, same SSRC).
    Rebuild,
    /// Rebuilt enough times: tell the phone this share is not working.
    GiveUp,
}

/// The watchdog's decision. Pure: `progressed` is whether frames were sent
/// since the last look, `quiet_for` how long since they last were,
/// `since_rebuild` how long since the last rebuild (if any).
pub(super) fn capture_check(
    progressed: bool,
    link_ready: bool,
    quiet_for: std::time::Duration,
    since_rebuild: Option<std::time::Duration>,
    restarts: u32,
) -> CaptureCheck {
    if progressed {
        // Only video that keeps flowing clears the count: a rebuilt chain
        // that let a few packets out and then died reset it every time,
        // and the share rebuilt every 4 s for as long as the phone looked.
        CaptureCheck::Flowing {
            reset: since_rebuild.is_none_or(|since| since >= CAPTURE_HEALTHY_AFTER),
        }
    } else if !link_ready {
        CaptureCheck::Hold
    } else if quiet_for < CAPTURE_STALL {
        CaptureCheck::Wait
    } else if restarts >= CAPTURE_RESTARTS {
        CaptureCheck::GiveUp
    } else {
        CaptureCheck::Rebuild
    }
}
/// How long a rebuilt capture must keep sending before the rebuild count
/// starts over.
const CAPTURE_HEALTHY_AFTER: std::time::Duration = std::time::Duration::from_secs(10);
/// Scroll steps closer together than this are one gesture.
const SCROLL_FINISH_AFTER: std::time::Duration = std::time::Duration::from_millis(150);

pub(super) fn desktop_capture_needed(direction: remote_session::ScreenDirection) -> bool {
    direction == remote_session::ScreenDirection::DesktopToPhone
}

/// Attempts at starting a capture, and the pause between them.
pub(super) const CAPTURE_START_ATTEMPTS: u32 = 4;
const CAPTURE_START_PAUSE: std::time::Duration = std::time::Duration::from_millis(1500);

/// Starts a capture, trying again a few times. Measured on this laptop: a
/// crashing bluetoothd takes WirePlumber down with it, and a share started
/// while WirePlumber restarts (about a second) found its PipeWire stream
/// unlinked: no frames, or "Failed to sync state with parent". Stops early
/// when the share is cancelled; the last error is returned.
/// `start(attempt)` is called with 1 first; later attempts must use the
/// owner-checked start, so a stale retry never takes a newer share's capture.
pub(super) fn start_capture_retrying(
    cancel: &std::sync::atomic::AtomicBool,
    pause: impl Fn(std::time::Duration),
    mut start: impl FnMut(u32) -> Result<(), String>,
) -> Result<(), String> {
    let cancelled = || cancel.load(std::sync::atomic::Ordering::Acquire);
    let mut attempt = 1;
    loop {
        match start(attempt) {
            Ok(()) => return Ok(()),
            Err(error) if attempt < CAPTURE_START_ATTEMPTS && !cancelled() => {
                eprintln!(
                    "[DeskLink] Screen capture did not start ({error}); trying again ({attempt} of {CAPTURE_START_ATTEMPTS})"
                );
                pause(CAPTURE_START_PAUSE);
                // Released or replaced during the pause: no more attempts.
                if cancelled() {
                    return Err(error);
                }
                attempt += 1;
            }
            Err(error) => return Err(error),
        }
    }
}

/// A copy of the portal's PipeWire connection for one capture attempt.
fn dup_pipewire_fd(fd: &std::os::fd::OwnedFd) -> Result<std::os::fd::OwnedFd, String> {
    fd.try_clone()
        .map_err(|error| format!("Could not keep the PipeWire connection: {error}"))
}

/// Whether this share is a copy of the X11 screen: not when the device asked to be a second display.
fn copies_the_x11_screen(extend: Option<(i32, i32)>, x11: impl FnOnce() -> bool) -> bool {
    extend.is_none() && x11()
}

/// The phone as a second display (F2): a virtual monitor of `pixels`, its
/// scale set so it is readable, input through EIS. Returns what the share
/// worker needs, with the monitor's logical size (what the phone maps its
/// taps into).
#[allow(clippy::type_complexity)]
fn start_extended_display(
    device_id: &str,
    id: u64,
    cancel: &std::sync::atomic::AtomicBool,
    peer: &Arc<dyn PeerBackend>,
    request: crate::device_links::webrtc::screen::ScreenRequest,
    pixels: (i32, i32),
) -> Result<
    (
        Box<dyn DesktopSession>,
        i32,
        i32,
        bool,
        Option<std::os::fd::OwnedFd>,
    ),
    String,
> {
    use crate::device_links::webrtc::virtual_display::{self, VirtualDisplay};
    use crate::device_links::webrtc::{wlr_extend, x11_extend};
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
    let wlr = wayland && wlr_extend::supported();
    // sway, Hyprland, X11: nothing asks when the screen is added, so the
    // device must already be approved for control here: at the desk
    // (Approve…) or through the portal's dialog where one exists.
    let approval = crate::device_links::config::remote_desktop_token(device_id);
    // On X11 only the desk's own approval counts, as for a mirror: a token left by a portal
    // in another session says nothing about this one.
    let approved = if wayland {
        approval.is_some()
    } else {
        approval.as_deref() == Some(crate::device_links::webrtc::x11_desktop::DESK_APPROVAL)
    };
    if (wlr || !wayland) && !approved {
        return Err(
            "This desktop has no screen-sharing dialog to ask permission with. \
             Approve this phone in DeskLink on the computer first \
             (device page → Remote Control → Approve…)"
                .to_string(),
        );
    }
    if !wayland {
        let extend = x11_extend::X11Extend::start(pixels)?;
        let area = extend.region();
        let (width, height) = (area.width, area.height);
        peer.start_desktop_screen_capture(
            id,
            ScreenSource::approved(area, 0, None, None),
            pixels.0,
            pixels.1,
            request,
        )?;
        return Ok((Box::new(extend), width, height, true, None));
    }
    if wlr {
        let extend = wlr_extend::WlrExtend::start(pixels)?;
        peer.start_desktop_screen_capture(
            id,
            ScreenSource::approved(
                crate::device_links::webrtc::screen::wlr_capture::WlrOutputSource {
                    name: extend.output_name().to_string(),
                },
                0,
                None,
                None,
            ),
            pixels.0,
            pixels.1,
            request,
        )?;
        let (width, height) = extend.logical_size();
        return Ok((Box::new(extend), width, height, true, None));
    }
    // Its own remembered grant: a mirror's would select a monitor.
    let key = format!("{device_id}:extend");
    let stored = crate::device_links::config::remote_desktop_token(&key);
    let (display, source) = match VirtualDisplay::start(cancel, stored.as_deref(), pixels) {
        // Only a grant the portal could not use is forgotten: a cancel or a
        // D-Bus blip keeps it (forgetting costs another GNOME dialog).
        Err(error)
            if stored.is_some()
                && error
                    == crate::device_links::webrtc::remote_desktop_portal::NO_SCREEN_STREAM
                && !cancel.load(std::sync::atomic::Ordering::Acquire) =>
        {
            debug_log!(
                "[DeskLink] Remembered extended-display grant failed ({error}); asking again"
            );
            crate::device_links::config::set_remote_desktop_token(&key, None);
            VirtualDisplay::start(cancel, None, pixels)?
        }
        started => started?,
    };
    crate::device_links::config::set_remote_desktop_token(&key, source.token_to_remember());
    if cancel.load(std::sync::atomic::Ordering::Acquire) {
        return Err("The desktop share was cancelled".to_string());
    }
    let switch_fd = source
        .fd
        .try_clone()
        .map_err(|error| format!("Could not keep the PipeWire connection: {error}"))?;
    let before = virtual_display::connectors();
    start_capture_retrying(cancel, std::thread::sleep, |attempt| {
        let start = if attempt == 1 {
            <dyn PeerBackend>::start_desktop_screen_capture
        } else {
            <dyn PeerBackend>::retry_desktop_screen_capture
        };
        start(
            &**peer,
            id,
            ScreenSource::approved(
                dup_pipewire_fd(&source.fd)?,
                source.node_id,
                source.pipewire_serial,
                Some(pixels),
            ),
            pixels.0,
            pixels.1,
            request,
        )
    })?;
    // The monitor appears once the capture has negotiated its size.
    let scale = virtual_display::apply_scale(&before, pixels, cancel);
    let logical = virtual_display::logical_size(pixels, scale);
    display.settle(logical);
    if cancel.load(std::sync::atomic::Ordering::Acquire) {
        return Err("The desktop share was cancelled".to_string());
    }
    debug_log!(
        "[DeskLink] Extended display {}x{} px at scale {scale} ({}x{} logical) for {device_id}",
        pixels.0,
        pixels.1,
        logical.0,
        logical.1
    );
    let can_control = display.can_control();
    Ok((
        Box::new(display),
        logical.0,
        logical.1,
        can_control,
        Some(switch_fd),
    ))
}

pub(super) fn start_desktop_portal_session(
    device_id: String,
    session_id: String,
    attempt_id: String,
    wire: WebRtcWireBinding,
    peer: Arc<dyn PeerBackend>,
    request: crate::device_links::webrtc::screen::ScreenRequest,
    want_control: bool,
) -> Result<(), String> {
    use std::sync::atomic::Ordering;

    let id = NEXT_PORTAL_SERVICE_ID.fetch_add(1, Ordering::Relaxed);
    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stopped = Arc::new(Mutex::new(None::<String>));
    let (sender, receiver) = mpsc::sync_channel(PORTAL_QUEUE);
    let (done_sender, done) = mpsc::channel();
    let previous_done = {
        let mut services = desktop_portal_services()
            .lock()
            .map_err(|_| "Desktop portal service registry lock poisoned".to_string())?;
        // A newer request supersedes an earlier share for this phone — a retry,
        // or an older phone build that never released the previous one. Refusing
        // it as "already active" left every later request denied.
        let previous = services.remove(&device_id).map(|previous| {
            previous.cancel.store(true, Ordering::Release);
            let _ = previous.sender.try_send(DesktopPortalCommand::Stop(None));
            previous.done
        });
        services.insert(
            device_id.clone(),
            DesktopPortalService {
                id,
                sender,
                can_control: false,
                extended: request.extend.is_some(),
                cancel: Arc::clone(&cancel),
                stopped: Arc::clone(&stopped),
                done,
            },
        );
        // Else one released a moment ago may still be closing.
        previous.or_else(|| {
            retiring()
                .lock()
                .ok()
                .and_then(|mut retiring| retiring.remove(&device_id))
        })
    };
    let worker_device_id = device_id.clone();
    let spawned = thread::Builder::new()
        .name(format!("desklink-portal-{device_id}"))
        .spawn(move || {
            run_desktop_portal_worker(
                worker_device_id,
                id,
                session_id,
                attempt_id,
                wire,
                peer,
                (cancel, stopped),
                receiver,
                (done_sender, previous_done),
                request,
                want_control,
            )
        });
    if let Err(error) = spawned {
        remove_service_if_current(&device_id, id);
        return Err(format!(
            "Could not start the desktop portal worker: {error}"
        ));
    }
    Ok(())
}

/// The control answer pushed right after `screen-ready` for a `request-view{wantControl}`
/// (`core::remote_message::control_decision`): this computer has no DeskLink prompt of its
/// own, its portal dialog is the prompt (`grant` ask, `allowed` = keyboard and pointer were
/// granted), and a desktop that can only show its screen is `not_supported`.
fn push_control_answer(
    device_id: &str,
    session_id: &str,
    attempt_id: &str,
    wire: &WebRtcWireBinding,
    peer: &dyn PeerBackend,
    can_control: bool,
) {
    use crate::core::remote_message::{control_decision, ControlDecision};
    let decision = control_decision(
        true,
        crate::device_links::permissions::model::Grant::Ask,
        can_control,
        crate::platform::note("share").is_none(),
        true,
    );
    let now = now_millis();
    let message = remote_session::sessions().lock().ok().and_then(|mut open| {
        let session = open.get_mut(device_id)?;
        if session.remote_session_id() != Some(session_id) {
            return None;
        }
        let kind = match decision {
            ControlDecision::None => return None,
            ControlDecision::Deny(_) => remote_session::ControlKind::ControlDenied,
            ControlDecision::Grant => remote_session::ControlKind::ControlGranted,
        };
        let lease_id = Uuid::new_v4().to_string();
        let expires_at = now + remote_session::LEASE_LIFETIME.as_millis() as i64;
        if decision == ControlDecision::Grant {
            // Viewing -> authorizing -> controlled, as for a request the viewer made.
            let request = remote_session::ControlMessage::new(
                remote_session::ControlKind::RequestControl,
                attempt_id,
                wire,
                session_id,
                session.next_sequence(),
                now,
            );
            session.accept(&request, now).ok()?;
            session
                .grant_peer_control(lease_id.clone(), wire.peer_device_id.clone(), expires_at)
                .ok()?;
            crate::device_links::connection_log::record(
                device_id,
                crate::device_links::connection_log::ConnectionEvent::ScreenControlStarted,
            );
        }
        let mut message = remote_session::ControlMessage::new(
            kind,
            attempt_id,
            wire,
            session_id,
            session.next_sequence(),
            now_millis(),
        );
        match decision {
            ControlDecision::Grant => {
                message.lease_id = Some(lease_id);
                message.owner_device_id = Some(wire.peer_device_id.clone());
                message.lease_expires_at = Some(expires_at);
            }
            ControlDecision::Deny(reason) => message.reason = Some(reason.to_string()),
            ControlDecision::None => {}
        }
        Some(message)
    });
    if let Some(message) = message {
        let _ = send_remote_session_message(peer, wire, &message);
    }
}

/// One desktop-screen share: consent, capture, input dispatch, teardown.
#[allow(clippy::too_many_arguments)]
fn run_desktop_portal_worker(
    device_id: String,
    id: u64,
    session_id: String,
    attempt_id: String,
    wire: WebRtcWireBinding,
    peer: Arc<dyn PeerBackend>,
    (cancel, stopped): (
        Arc<std::sync::atomic::AtomicBool>,
        Arc<Mutex<Option<String>>>,
    ),
    receiver: mpsc::Receiver<DesktopPortalCommand>,
    (done, previous_done): (mpsc::Sender<()>, Option<mpsc::Receiver<()>>),
    request: crate::device_links::webrtc::screen::ScreenRequest,
    want_control: bool,
) {
    use std::sync::atomic::Ordering;

    // Declared first, so it runs last: after every lock and portal handle below
    // has been released, on every way out of this function.
    let _cleanup = PortalWorkerCleanup {
        device_id: device_id.clone(),
        id,
        peer: Arc::clone(&peer),
        _done: done,
    };
    // The share this one replaces closes its portal first.
    wait_for_retired(previous_done);

    // A computer viewer is told `view-granted` at once and every
    // `GRANTED_RESTATE` while the person here answers the prompt: each one
    // restarts the viewer's 30 s wait for `screen-ready`. A phone is sent
    // none (an older build never got it from this desk).
    let pinging = Arc::new(std::sync::atomic::AtomicBool::new(
        !crate::device_links::caps::legacy_peer(&device_id),
    ));
    if pinging.load(Ordering::Acquire) {
        let (pinging, cancel, peer, wire) = (
            Arc::clone(&pinging),
            Arc::clone(&cancel),
            Arc::clone(&peer),
            wire.clone(),
        );
        let (device_id, session_id, attempt_id) =
            (device_id.clone(), session_id.clone(), attempt_id.clone());
        let _ = thread::Builder::new()
            .name("desklink-view-granted".into())
            .spawn(move || {
                let mut last = None::<std::time::Instant>;
                while pinging.load(Ordering::Acquire) && !cancel.load(Ordering::Acquire) {
                    if last.is_none_or(|at| at.elapsed() >= GRANTED_RESTATE) {
                        let sequence = remote_session::sessions().lock().ok().and_then(|open| {
                            open.get(&device_id)
                                .filter(|s| s.remote_session_id() == Some(session_id.as_str()))
                                .map(|s| s.next_sequence())
                        });
                        let Some(sequence) = sequence else { return };
                        let mut granted = remote_session::ControlMessage::new(
                            remote_session::ControlKind::ViewGranted,
                            &attempt_id,
                            &wire,
                            &session_id,
                            sequence,
                            now_millis(),
                        );
                        granted.set_screen(remote_session::ScreenDirection::DesktopToPhone, false);
                        if send_remote_session_message(&*peer, &wire, &granted).is_err() {
                            return;
                        }
                        last = Some(std::time::Instant::now());
                    }
                    thread::sleep(std::time::Duration::from_millis(250));
                }
            });
    }

    #[allow(clippy::type_complexity)]
    let setup =
        (|| -> Result<(Box<dyn DesktopSession>, i32, i32, bool, Option<std::os::fd::OwnedFd>), String> {
            // Extend has its own X11 path below (`x11_extend`): this one shows a copy of the screen.
            if copies_the_x11_screen(request.extend, crate::device_links::webrtc::x11_desktop::wanted) {
                // No portal, so no dialog here: only a phone approved at this
                // desk (Remote Control → Approve…) may share it.
                if crate::device_links::config::remote_desktop_token(&device_id).as_deref()
                    != Some(crate::device_links::webrtc::x11_desktop::DESK_APPROVAL)
                {
                    return Err("This X11 desktop has no screen-sharing portal to ask permission with. \
                                Approve this phone in DeskLink on the computer first \
                                (device page → Remote Control → Approve…)"
                        .to_string());
                }
                let desk = crate::device_links::webrtc::x11_desktop::X11Desktop::connect()?;
                let screen = desk.active();
                peer.start_desktop_screen_capture(
                    id,
                    ScreenSource::WholeScreen,
                    screen.width,
                    screen.height,
                    request,
                )?;
                let can_control = desk.can_control();
                return Ok((Box::new(desk), screen.width, screen.height, can_control, None));
            }
            // From here the portal may put its dialog up at this computer.
            let _awaiting = AwaitingApproval::begin(&device_id, id);
            if let Some(pixels) = request.extend {
                return start_extended_display(&device_id, id, &cancel, &peer, request, pixels);
            }
            let stored_grant = crate::device_links::config::remote_desktop_token(&device_id);
            // Approved at this desk for a wlroots compositor's own input: no
            // portal grant to resume, and the approval is kept as it is.
            let desk_approved = stored_grant.as_deref()
                == Some(crate::device_links::webrtc::x11_desktop::DESK_APPROVAL);
            let stored_grant = stored_grant.filter(|_| !desk_approved);
            let keep = crate::device_links::config::keeps_screen_approval(&device_id);
            let (portal, source) =
                match RemoteDesktopPortal::start("", &cancel, stored_grant.as_deref(), keep) {
                    // A remembered grant for screens that changed: forget it
                    // and ask once more without it (GNOME shows its dialog).
                    Err(error)
                        if stored_grant.is_some()
                            && error == crate::device_links::webrtc::remote_desktop_portal::NO_SCREEN_STREAM =>
                    {
                        debug_log!("[DeskLink] Remembered screen grant gave no screen; asking again");
                        crate::device_links::config::set_remote_desktop_token(&device_id, None);
                        RemoteDesktopPortal::start("", &cancel, None, keep)?
                    }
                    started => started?,
                };
            let portal_controls = source.granted_device_types & 3 == 3;
            // wlroots: the portal only shows the screen; a phone approved at
            // this desk controls it through the compositor's virtual input.
            let wlr = (!portal_controls
                && desk_approved
                && crate::device_links::webrtc::wlr_input::wanted())
            .then(crate::device_links::webrtc::wlr_input::WlrInput::connect)
            .and_then(|input| {
                input
                    .map_err(|error| eprintln!("[DeskLink] {error}"))
                    .ok()
            });
            if !desk_approved {
                // Tokens are single-use: keep the fresh one (if it carries control).
                crate::device_links::config::set_remote_desktop_token(
                    &device_id,
                    source.token_to_remember(),
                );
            }
            let can_control = portal_controls || wlr.is_some();
            if cancel.load(Ordering::Acquire) {
                // Approved in the instant the share was released or replaced.
                return Err("The desktop share was cancelled".to_string());
            }
            // One PipeWire connection serves every shared screen; a copy is kept
            // for switching between them.
            let switch_fd = source
                .fd
                .try_clone()
                .map_err(|error| format!("Could not keep the PipeWire connection: {error}"))?;
            start_capture_retrying(&cancel, std::thread::sleep, |attempt| {
                let start = if attempt == 1 {
                    <dyn PeerBackend>::start_desktop_screen_capture
                } else {
                    <dyn PeerBackend>::retry_desktop_screen_capture
                };
                start(
                    &*peer,
                    id,
                    ScreenSource::approved(
                        dup_pipewire_fd(&source.fd)?,
                        source.node_id,
                        source.pipewire_serial,
                        None,
                    ),
                    source.width,
                    source.height,
                    request,
                )
            })?;
            let session: Box<dyn DesktopSession> = match wlr {
                Some(input) => Box::new(crate::device_links::webrtc::wlr_input::WlrDesktop {
                    screen: portal,
                    input,
                }),
                None => Box::new(portal),
            };
            Ok((
                session,
                source.width,
                source.height,
                can_control,
                Some(switch_fd),
            ))
        })();
    let (portal, width, height, can_control, switch_fd) = match setup {
        Ok(ready) => ready,
        Err(error) => {
            // Replaced: nobody is waiting for an answer to *this* request, and
            // a denial quoting its id would only confuse the phone. Stopped at
            // the desk (during the dialog): the phone is told, or it waits out
            // its own timeout.
            let told = cancel
                .load(Ordering::Acquire)
                .then(|| stopped.lock().ok().and_then(|mut slot| slot.take()))
                .flatten();
            if told.is_none()
                && (cancel.load(Ordering::Acquire) || !remove_service_if_current(&device_id, id))
            {
                return;
            }
            let error = told.clone().unwrap_or(error);
            eprintln!(
                "[DeskLink] Desktop screen/control portal setup failed for {device_id}: {error}"
            );
            let reason = if told.is_some() {
                error.clone()
            } else {
                crate::device_links::webrtc::remote_desktop_portal::plain_portal_error_when(
                    &error,
                    crate::desktop_env::locked(),
                )
            };
            if told.is_none() && tell_desk_about_failure(&reason) {
                if let Ok(mut failed) = share_failures().lock() {
                    failed.push((device_id.clone(), reason.clone()));
                    // Only the newest are worth showing: a phone that keeps asking must not grow this unseen.
                    let extra = failed.len().saturating_sub(16);
                    failed.drain(..extra);
                }
                crate::device_links::daemon::state::nudge_tickers();
            }
            // A failed Extend that was not the person's own refusal: the phone
            // mirrors instead of repeating it on Try again.
            let extend_failed = told.is_none()
                && request.extend.is_some()
                && super::desktop_share::tell_desk_about_failure(&reason);
            let now = now_millis();
            let denied = remote_session::sessions().lock().ok().and_then(|mut open| {
                open.get_mut(&device_id).map(|session| {
                    let mut denied = remote_session::ControlMessage::new(
                        remote_session::ControlKind::ViewDenied,
                        &attempt_id,
                        &wire,
                        &session_id,
                        session.next_sequence(),
                        now,
                    );
                    denied.reason = Some(if extend_failed {
                        "extend-unsupported".to_string()
                    } else {
                        reason
                    });
                    let _ = session.accept(&denied, now);
                    denied
                })
            });
            if let Some(denied) = denied {
                let _ = send_remote_session_message(&*peer, &wire, &denied);
            }
            return;
        }
    };
    // Dropped before `portal`: see `StopCaptureFirst`.
    let _stop_capture_first = StopCaptureFirst {
        id,
        peer: Arc::clone(&peer),
    };
    debug_log!(
        "[DeskLink] Desktop portal granted screen {width}x{height} (1 of {} shared) and input-device mask {} for {device_id}",
        portal.stream_count(),
        if can_control { 3 } else { 0 }
    );
    {
        // One health line a few seconds in: a share that sends nothing is
        // otherwise invisible from this side.
        let (peer, device_id) = (Arc::clone(&peer), device_id.clone());
        let _ = thread::Builder::new()
            .name("desklink-share-health".into())
            .spawn(move || {
                thread::sleep(std::time::Duration::from_secs(3));
                debug_log!(
                    "[DeskLink] Desktop share to {device_id}: {} RTP packet groups after 3 s",
                    peer.desktop_screen_frames_sent()
                );
            });
    }
    // Record what the portal granted — on this share's entry only.
    match desktop_portal_services().lock() {
        Ok(mut services) => match services
            .get_mut(&device_id)
            .filter(|service| service.id == id)
        {
            Some(service) => service.can_control = can_control,
            None => return, // superseded while consent was pending
        },
        Err(_) => return,
    }

    // Move to `viewing` and learn the sequence for the announcement — but only
    // if this share is still the session's current one.
    let sequence = {
        let Ok(mut open) = remote_session::sessions().lock() else {
            return;
        };
        let Some(session) = open.get_mut(&device_id) else {
            return;
        };
        if session.remote_session_id() != Some(session_id.as_str()) {
            return;
        }
        let mut local_ready = remote_session::ControlMessage::new(
            remote_session::ControlKind::ScreenReady,
            &attempt_id,
            &wire,
            &session_id,
            session.next_sequence(),
            now_millis(),
        );
        local_ready.direction = Some(remote_session::ScreenDirection::DesktopToPhone);
        if let Err(error) = session.accept(&local_ready, now_millis()) {
            eprintln!("[DeskLink] Could not activate desktop screen session: {error}");
            return;
        }
        local_ready.sequence
    };
    let mut ready = remote_session::ControlMessage::new(
        remote_session::ControlKind::ScreenReady,
        &attempt_id,
        &wire,
        &session_id,
        sequence,
        now_millis(),
    );
    let legacy = crate::device_links::caps::legacy_peer(&device_id);
    ready.set_screen(remote_session::ScreenDirection::DesktopToPhone, legacy);
    // The desktop's own coordinate space: the phone maps its taps into this, not
    // into the (downscaled) picture it decodes.
    ready.screen_width = Some(width);
    ready.screen_height = Some(height);
    ready.screen_count = Some(portal.stream_count() as i32);
    ready.screen_index = Some(0);
    if request.extend.is_some() {
        ready.display = Some("extend".to_string());
    }
    // The approval prompt is answered: stop restating `view-granted`, and
    // make this share's sound a path of its own before `screen-ready` can
    // bring the viewer's `audio-request` (it is refused without a share).
    pinging.store(false, Ordering::Release);
    crate::device_links::webrtc::audio_session::begin_screen(&device_id);
    if let Err(error) = send_remote_session_message(&*peer, &wire, &ready) {
        // The share is over before it began: what was opened for it is closed, and it is said.
        eprintln!("[DeskLink] Could not tell the device the screen is ready: {error}");
        if let Ok(mut open) = remote_session::sessions().lock() {
            if let Some(session) = open.get_mut(&device_id) {
                session.stop_if_current(&session_id);
            }
        }
        end_screen_sound(&*peer, &wire, &attempt_id);
        portal.release_all();
        return;
    }
    // The viewer wanted control with the view: the portal dialog just answered it
    // (keyboard and pointer granted or not), so the answer goes out now, with no
    // second request from the viewer.
    if want_control {
        push_control_answer(
            &device_id,
            &session_id,
            &attempt_id,
            &wire,
            &*peer,
            can_control,
        );
    }
    // The screen's sound goes with it (one audio path, ended with the share).
    if let Err(error) = offer_screen_sound(&*peer, &wire, &attempt_id) {
        debug_log!("[DeskLink] Screen sound not offered: {error}");
    }
    // S1: the ready and control answers are out; now wait for the input
    // region, which only the first tap needs.
    portal.settle_input(&cancel);
    // (Re)starts capture of `stream` on the share's PipeWire connection.
    let capture = |stream: crate::device_links::webrtc::remote_desktop_portal::PortalStream| -> Result<(), String> {
        let source = match &switch_fd {
            Some(fd) => ScreenSource::approved(
                fd.try_clone()
                    .map_err(|error| format!("Could not reuse the PipeWire connection: {error}"))?,
                stream.node_id,
                stream.pipewire_serial,
                request.extend,
            ),
            None => ScreenSource::WholeScreen,
        };
        // An extended display is captured at its pixel size, not the
        // logical one the phone maps its taps into.
        let (width, height) = request.extend.unwrap_or((stream.width, stream.height));
        peer.start_desktop_screen_capture(id, source, width, height, request)
    };
    // Moves the share to the next screen and tells the phone its new size.
    let shown = std::cell::Cell::new(0usize);
    // The size announcement of a switch, held until the new capture's first
    // packet leaves: the phone maps taps by it and the old picture is gone.
    let pending_ready = std::cell::Cell::new(
        None::<(
            crate::device_links::webrtc::remote_desktop_portal::PortalStream,
            std::time::Instant,
        )>,
    );
    let switch_screen = || {
        let next = portal.next_stream();
        if let Err(error) = capture(next) {
            // The active screen already moved on: announce it anyway, so the
            // phone's size follows; the capture watchdog retries the rebuild.
            eprintln!("[DeskLink] Could not switch screens: {error}");
        }
        shown.set((shown.get() + 1) % portal.stream_count().max(1));
        pending_ready.set(Some((next, std::time::Instant::now())));
        debug_log!(
            "[DeskLink] Desktop share for {device_id} switched to a {}x{} screen",
            next.width,
            next.height
        );
    };
    let announce_switch =
        |next: crate::device_links::webrtc::remote_desktop_portal::PortalStream| {
            let sequence = remote_session::sessions().lock().ok().and_then(|mut open| {
                open.get_mut(&device_id)
                    .map(|session| session.next_sequence())
            });
            if let Some(sequence) = sequence {
                let mut ready = remote_session::ControlMessage::new(
                    remote_session::ControlKind::ScreenReady,
                    &attempt_id,
                    &wire,
                    &session_id,
                    sequence,
                    now_millis(),
                );
                ready.set_screen(
                    remote_session::ScreenDirection::DesktopToPhone,
                    crate::device_links::caps::legacy_peer(&device_id),
                );
                ready.screen_width = Some(next.width);
                ready.screen_height = Some(next.height);
                ready.screen_count = Some(portal.stream_count() as i32);
                ready.screen_index = Some(shown.get() as i32);
                let _ = send_remote_session_message(&*peer, &wire, &ready);
            }
        };

    // While the phone can type here, tell it when a text input takes focus,
    // so its keyboard comes up on its own. Lives as long as this share.
    let text_focus = can_control.then(|| {
        let (peer, wire, attempt_id, session_id, device_id) = (
            Arc::clone(&peer),
            wire.clone(),
            attempt_id.clone(),
            session_id.clone(),
            device_id.clone(),
        );
        crate::device_links::webrtc::text_focus::TextFocusWatcher::start(move |editable| {
            let message = remote_session::sessions().lock().ok().and_then(|mut open| {
                let session = open.get_mut(&device_id)?;
                let mut message = remote_session::ControlMessage::new(
                    remote_session::ControlKind::InputFocus,
                    &attempt_id,
                    &wire,
                    &session_id,
                    session.next_sequence(),
                    now_millis(),
                );
                message.editable = Some(editable);
                Some(message)
            });
            let Some(message) = message else {
                debug_log!(
                    "[DeskLink] Text focus (editable {editable}) not sent to {device_id}: no remote session"
                );
                return;
            };
            match send_remote_session_message(&*peer, &wire, &message) {
                Ok(()) => debug_log!(
                    "[DeskLink] Text focus sent to {device_id}: editable {editable}"
                ),
                Err(error) => debug_log!(
                    "[DeskLink] Text focus (editable {editable}) not sent to {device_id}: {error}"
                ),
            }
        })
    });

    let mut held_inputs = std::collections::HashSet::<(bool, i32)>::new();
    let mut portal_revoked = false;
    let mut no_video = false;
    // Why the desk ended the share, when it did: the phone is told.
    let mut stopped_here: Option<String> = None;
    let mut last_frames = 0u64;
    let mut last_progress = std::time::Instant::now();
    let mut restarts = 0u32;
    let mut last_rebuild: Option<std::time::Instant> = None;
    let mut scroll_open: Option<std::time::Instant> = None;
    let mut display_watch = DisplayWatch::default();
    let mut lock_paused = false;
    let mut last_lock_check = std::time::Instant::now();
    'serve: loop {
        // The desk's stop, even when its `Stop` command found the queue full.
        if cancel.load(Ordering::Acquire) {
            stopped_here = stopped_here.or_else(|| stopped.lock().ok().and_then(|mut s| s.take()));
            break;
        }
        if let Some((next, since)) = pending_ready.get() {
            if peer.desktop_screen_frames_sent() > 0 || since.elapsed() >= SWITCH_PICTURE_WAIT {
                pending_ready.set(None);
                announce_switch(next);
                display_watch.reset();
            }
        } else if let Some(size) = peer.desktop_screen_source_size() {
            // A resolution, scale or rotation change mid-share: the phone's
            // taps would land by the old size. End it; Try again re-asks.
            if request.extend.is_none() && display_watch.changed(size) {
                stopped_here = Some("The computer's display changed".to_string());
                break;
            }
        }
        // The desk locking pauses the phone's input (it would type into the
        // lock screen); unlocking resumes the view. The phone asks for control
        // again.
        if last_lock_check.elapsed() >= std::time::Duration::from_secs(1) {
            last_lock_check = std::time::Instant::now();
            let locked = crate::desktop_env::locked_sampled();
            let kind = match (lock_paused, locked) {
                (false, Some(true)) => Some(remote_session::ControlKind::PauseLocked),
                (true, Some(false)) => Some(remote_session::ControlKind::Resume),
                _ => None,
            };
            if let Some(kind) = kind {
                lock_paused = kind == remote_session::ControlKind::PauseLocked;
                let message = remote_session::sessions().lock().ok().and_then(|mut open| {
                    let session = open.get_mut(&device_id)?;
                    if session.remote_session_id() != Some(session_id.as_str()) {
                        return None;
                    }
                    let message = remote_session::ControlMessage::new(
                        kind,
                        &attempt_id,
                        &wire,
                        &session_id,
                        session.next_sequence(),
                        now_millis(),
                    );
                    session.accept(&message, now_millis()).ok()?;
                    Some(message)
                });
                if let Some(message) = message {
                    let _ = send_remote_session_message(&*peer, &wire, &message);
                }
                if lock_paused {
                    release_held_portal_inputs(&*portal, &mut held_inputs);
                }
            }
        }
        // A scroll gesture ends when its steps stop coming.
        if scroll_open.is_some_and(|last| last.elapsed() >= SCROLL_FINISH_AFTER) {
            let _ = portal.pointer_axis(0.0, 0.0, true);
            scroll_open = None;
        }
        // Capture watchdog; see `CAPTURE_STALL`.
        let frames = peer.desktop_screen_frames_sent();
        match capture_check(
            frames != last_frames,
            peer.media_ready() && !is_dozing(&device_id),
            last_progress.elapsed(),
            last_rebuild.map(|at| at.elapsed()),
            restarts,
        ) {
            CaptureCheck::Flowing { reset } => {
                last_frames = frames;
                last_progress = std::time::Instant::now();
                if reset {
                    restarts = 0;
                }
            }
            CaptureCheck::Wait => {}
            CaptureCheck::Hold => last_progress = std::time::Instant::now(),
            CaptureCheck::GiveUp => {
                no_video = true;
                break;
            }
            CaptureCheck::Rebuild => {
                restarts += 1;
                debug_log!(
                "[DeskLink] Desktop share to {device_id} produced no video for {:?}; rebuilding the capture ({restarts} of {CAPTURE_RESTARTS})",
                CAPTURE_STALL
            );
                if let Err(error) = capture(portal.active()) {
                    eprintln!("[DeskLink] Could not rebuild the desktop capture: {error}");
                }
                display_watch.reset();
                last_frames = peer.desktop_screen_frames_sent();
                last_progress = std::time::Instant::now();
                last_rebuild = Some(last_progress);
            }
        }
        let wait = if scroll_open.is_some() || pending_ready.get().is_some() {
            SCROLL_FINISH_AFTER
        } else {
            std::time::Duration::from_millis(500)
        };
        match receiver.recv_timeout(wait) {
            Ok(DesktopPortalCommand::Input(mut actions)) => {
                // Each portal call is a blocking D-Bus round trip, while touch
                // motion arrives at 120-240 Hz: one call per event let the
                // cursor fall ever further behind the finger. Take everything
                // queued meanwhile and merge consecutive motion.
                let mut stop_after = false;
                let mut switch_after = false;
                loop {
                    match receiver.try_recv() {
                        Ok(DesktopPortalCommand::Input(more)) => actions.extend(more),
                        Ok(DesktopPortalCommand::SwitchScreen) => switch_after = true,
                        Ok(DesktopPortalCommand::Stop(reason)) => {
                            stopped_here = reason;
                            stop_after = true;
                            break;
                        }
                        Err(_) => break,
                    }
                }
                // Positions go in the screen's real pixels; learn them from the
                // capture once it has negotiated (see `pointer_move`).
                if !portal.knows_active_pixels() {
                    if let Some(size) = peer.desktop_screen_source_size() {
                        debug_log!(
                            "[DeskLink] Phone input mapped onto {}x{} screen pixels",
                            size.0,
                            size.1
                        );
                        portal.set_active_pixels(size);
                    }
                }
                if actions
                    .iter()
                    .any(|action| matches!(action, PortalInputAction::Scroll(..)))
                {
                    scroll_open = Some(std::time::Instant::now());
                }
                let clicked = || {
                    if let Some(watcher) = &text_focus {
                        watcher.clicked();
                    }
                };
                if apply_input_batch(
                    &*portal,
                    coalesce_motion(actions),
                    &mut held_inputs,
                    clicked,
                ) {
                    // A revoked session is what makes every call fail; without
                    // this check it is noticed only after 500 ms of idle, which
                    // continuous motion never allows.
                    portal_revoked = true;
                    break 'serve;
                }
                // Held keys and buttons are released whenever the phone no longer
                // holds input — not only when a lease *expires*: a pause, a stale
                // heartbeat, a replaced request all clear the lease first, and the
                // expiry check then sees nothing to release. A drag would leave
                // the mouse button stuck down.
                if !held_inputs.is_empty() && !peer_input_active(&device_id) {
                    release_held_portal_inputs(&*portal, &mut held_inputs);
                }
                if switch_after {
                    switch_screen();
                }
                if stop_after {
                    break;
                }
            }
            Ok(DesktopPortalCommand::SwitchScreen) => switch_screen(),
            Ok(DesktopPortalCommand::Stop(reason)) => {
                stopped_here = reason;
                break;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if portal.is_session_closed() {
                    portal_revoked = true;
                    break;
                }
                if !held_inputs.is_empty() && !peer_input_active(&device_id) {
                    release_held_portal_inputs(&*portal, &mut held_inputs);
                }
                // Let a silent phone-owned lease lapse.
                if let Ok(mut open) = remote_session::sessions().lock() {
                    if let Some(session) = open.get_mut(&device_id) {
                        session.expire_peer_input_lease(now_millis());
                    }
                }
            }
        }
    }
    release_held_portal_inputs(&*portal, &mut held_inputs);
    let told = if no_video {
        Some(STOPPED_SENDING.to_string())
    } else if portal_revoked {
        Some("Screen sharing was stopped on the computer".to_string())
    } else {
        stopped_here
    };
    if let Some(reason) = told {
        let sequence = remote_session::sessions()
            .lock()
            .ok()
            .and_then(|mut sessions| {
                sessions.get_mut(&device_id).map(|session| {
                    // Only this share's session: a newer one may already be
                    // running for the same phone.
                    session.stop_if_current(&session_id);
                    session.next_sequence()
                })
            })
            .unwrap_or(1);
        let stopped = screen_stopped(&attempt_id, &wire, &session_id, sequence, reason);
        let _ = send_remote_session_message(&*peer, &wire, &stopped);
    }
    // The sound that went with this share ends with it, unless a newer share
    // for the same peer already owns the session.
    let still_ours = remote_session::sessions().lock().is_ok_and(|open| {
        open.get(&device_id).is_none_or(|session| {
            session
                .remote_session_id()
                .is_none_or(|id| id == session_id)
        })
    });
    if still_ours {
        end_screen_sound(&*peer, &wire, &attempt_id);
    }
    portal.release_all();
    // `_cleanup` removes this share's registry entry and stops its capture.
}

/// The `screen-error` that tells the phone its view of this screen ended,
/// and why.
/// How long a switched screen may take to deliver its first packet before
/// the phone is told its size anyway.
const SWITCH_PICTURE_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

/// The capture's pixel size as first seen (per capture: it is reset when the
/// capture is rebuilt), so a later different size reads as a display change.
#[derive(Default)]
struct DisplayWatch(Option<(i32, i32)>);

impl DisplayWatch {
    fn reset(&mut self) {
        self.0 = None;
    }

    fn changed(&mut self, size: (i32, i32)) -> bool {
        match self.0 {
            None => {
                self.0 = Some(size);
                false
            }
            Some(first) => first != size,
        }
    }
}

pub(super) fn screen_stopped(
    attempt_id: &str,
    wire: &WebRtcWireBinding,
    session_id: &str,
    sequence: i64,
    reason: String,
) -> remote_session::ControlMessage {
    let mut stopped = remote_session::ControlMessage::new(
        remote_session::ControlKind::ScreenError,
        attempt_id,
        wire,
        session_id,
        sequence,
        now_millis(),
    );
    stopped.reason =
        Some(crate::device_links::webrtc::remote_desktop_portal::plain_portal_error(&reason));
    stopped
}

/// Applies one batch of the phone's input to the shared desktop and keeps the
/// set of keys and buttons it holds pressed. Returns true when the session
/// was revoked underneath (every call then fails).
///
/// A failed call (a D-Bus timeout under load, "Invalid position" after a
/// scale change) skips the rest of the batch **except its releases**: the
/// release of a tap often rides behind a move, and dropping it left the
/// button held, so every later move dragged on the desk.
pub(super) fn apply_input_batch(
    portal: &dyn DesktopSession,
    actions: Vec<PortalInputAction>,
    held_inputs: &mut std::collections::HashSet<(bool, i32)>,
    mut clicked: impl FnMut(),
) -> bool {
    let mut failed = false;
    for action in actions {
        let held = match &action {
            PortalInputAction::Button { evdev_code, .. } => Some((false, *evdev_code)),
            PortalInputAction::Key { keysym, .. } => Some((true, *keysym)),
            _ => None,
        };
        let pressed = match &action {
            PortalInputAction::Button { pressed, .. } | PortalInputAction::Key { pressed, .. } => {
                Some(*pressed)
            }
            _ => None,
        };
        // After a failure only releases go, and only of what is held here
        // (one this side never pressed would be a stray release).
        if failed
            && !(pressed == Some(false) && held.is_some_and(|held| held_inputs.contains(&held)))
        {
            continue;
        }
        // Never log the action itself: a Key carries what the phone typed.
        let kind = match &action {
            PortalInputAction::Button { .. } => "button",
            PortalInputAction::Key { .. } => "key",
            _ => "pointer",
        };
        if let Err(error) = portal.apply(action) {
            eprintln!("[DeskLink] Portal input dispatch failed ({kind}): {error}");
            if portal.is_session_closed() {
                return true;
            }
            failed = true;
            continue;
        }
        if let (Some(held), Some(pressed)) = (held, pressed) {
            if pressed && !held.0 {
                clicked();
            }
            if pressed {
                held_inputs.insert(held);
            } else {
                held_inputs.remove(&held);
            }
        }
    }
    false
}

#[cfg(test)]
mod display_watch_tests {
    use super::{copies_the_x11_screen, DisplayWatch};

    #[test]
    fn extend_on_x11_is_a_second_display_not_a_copy() {
        assert!(copies_the_x11_screen(None, || true));
        assert!(!copies_the_x11_screen(Some((1080, 2400)), || true));
        assert!(!copies_the_x11_screen(None, || false));
    }

    #[test]
    fn a_size_change_mid_share_is_a_display_change() {
        let mut watch = DisplayWatch::default();
        assert!(!watch.changed((2560, 1440)), "the first size is learned");
        assert!(!watch.changed((2560, 1440)));
        assert!(watch.changed((1920, 1080)));
        watch.reset();
        assert!(
            !watch.changed((1920, 1080)),
            "a rebuilt capture starts afresh"
        );
    }
}
