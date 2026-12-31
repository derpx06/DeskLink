//! Sharing this computer's screen with the phone: the per-device portal service
//! registry, approval and failure notices, retiring a replaced share, what the
//! UI shows of a share, and ending one. The thread that runs a share is
//! `share_worker`.
//!
//! Sibling edges: none (the parent's helpers only). Outside: `remote_session`,
//! `remote_desktop_portal`, `terminal_bridge`, `daemon::state`, `device`.

use super::*;

/// Merges runs of pointer motion, keeping everything else in order: the latest
/// absolute position wins, relative moves and scrolls add up. A click or key
/// ends a run, so motion is never reordered across it.
pub(super) fn coalesce_motion(actions: Vec<PortalInputAction>) -> Vec<PortalInputAction> {
    let mut merged: Vec<PortalInputAction> = Vec::with_capacity(actions.len());
    for action in actions {
        match (merged.last_mut(), action) {
            (
                Some(PortalInputAction::AbsoluteMotion(x, y)),
                PortalInputAction::AbsoluteMotion(nx, ny),
            ) => {
                (*x, *y) = (nx, ny);
            }
            (
                Some(PortalInputAction::RelativeMotion(dx, dy)),
                PortalInputAction::RelativeMotion(ndx, ndy),
            ) => {
                (*dx, *dy) = (*dx + ndx, *dy + ndy);
            }
            (Some(PortalInputAction::Scroll(dx, dy)), PortalInputAction::Scroll(ndx, ndy)) => {
                (*dx, *dy) = (*dx + ndx, *dy + ndy);
            }
            (_, action) => merged.push(action),
        }
    }
    merged
}

pub(super) enum DesktopPortalCommand {
    Input(Vec<PortalInputAction>),
    /// Show (and control) the next shared screen.
    SwitchScreen,
    /// Ends the share. With a reason, the phone is told it ended (a
    /// `screen-error`) and its session and input lease end with it, so it
    /// leaves the desk screen instead of waiting on a frozen picture.
    /// Without one (a newer share replaces this one) nothing is sent.
    Stop(Option<String>),
}

pub(super) struct DesktopPortalService {
    /// Distinguishes this share from a later one for the same device, so a worker
    /// that is only now finishing can tell whether the registry entry is still
    /// its own before it removes anything.
    pub(super) id: u64,
    pub(super) sender: mpsc::SyncSender<DesktopPortalCommand>,
    pub(super) can_control: bool,
    /// The phone is a second display of this size (F2), not a mirror.
    pub(super) extended: Option<(i32, i32)>,
    /// The connection the share is sent on.
    pub(super) attempt_id: String,
    /// Set when the connection was lost, not the share ended: where the worker, its screen still open, waits for the
    /// request the device makes on its next connection.
    pub(super) next: NextShare,
    /// Set when the share is released or replaced. A worker still waiting on
    /// the GNOME consent dialog gives up, instead of starting a capture nobody
    /// asked for.
    pub(super) cancel: Arc<std::sync::atomic::AtomicBool>,
    /// What the phone is told when the desk ended the share, read by a worker
    /// that `cancel` reached before (or without) its `Stop` command.
    pub(super) stopped: Arc<Mutex<Option<String>>>,
    /// Disconnects when the worker has finished, its portal closed included.
    pub(super) done: mpsc::Receiver<()>,
}

/// The done-signals of shares that were released, per device: the next share
/// for that phone waits on it (≤ [`RETIRE_WAIT`]) before opening its portal.
/// Otherwise a Release→RequestView pair raced two portal sessions, and the
/// old one closing tore down the new one's PipeWire node.
pub(super) fn retiring() -> &'static Mutex<HashMap<String, mpsc::Receiver<()>>> {
    static RETIRING: std::sync::OnceLock<Mutex<HashMap<String, mpsc::Receiver<()>>>> =
        std::sync::OnceLock::new();
    RETIRING.get_or_init(Default::default)
}

/// The request that continues a share on a new connection, once there is one to wait for.
pub(super) type NextShare = Arc<Mutex<Option<mpsc::Receiver<Share>>>>;

/// How long a screen stays open for a device whose connection was lost. A second display that goes takes every window on it
/// along, and a grant without control needs somebody at this computer again: neither is a price for a Wi-Fi blip.
pub(super) const KEEP_SCREEN: std::time::Duration = std::time::Duration::from_secs(60);

/// A share whose connection was lost, its screen still open.
pub(super) struct ParkedShare {
    pub(super) id: u64,
    pub(super) extended: Option<(i32, i32)>,
    /// Dropped: the share is over and its worker closes the screen.
    pub(super) offer: mpsc::Sender<Share>,
}

pub(super) fn parked_shares() -> &'static Mutex<HashMap<String, ParkedShare>> {
    static PARKED: std::sync::OnceLock<Mutex<HashMap<String, ParkedShare>>> =
        std::sync::OnceLock::new();
    PARKED.get_or_init(Default::default)
}

/// Closes the screen kept open for `device_id`, if one is.
pub(crate) fn drop_parked_share(device_id: &str) {
    if let Ok(mut parked) = parked_shares().lock() {
        parked.remove(device_id);
    }
}

/// The connection of `device_id`'s share is gone: the share stops sending, and its screen stays open for
/// [`KEEP_SCREEN`] so the device's next request carries on with it.
pub(super) fn park_desktop_portal_session(device_id: &str) {
    if let Ok(services) = desktop_portal_services().lock() {
        if let Some(service) = services.get(device_id) {
            let (offer, next) = mpsc::channel();
            if let (Ok(mut slot), Ok(mut parked)) = (service.next.lock(), parked_shares().lock()) {
                *slot = Some(next);
                parked.insert(
                    device_id.to_string(),
                    ParkedShare {
                        id: service.id,
                        extended: service.extended,
                        offer,
                    },
                );
            }
        }
    }
    end_portal_service(device_id, None);
}

/// Hands `share` to the worker that kept this device's screen open, when it is the same kind of share. Given back when
/// there is none; one of another kind is closed.
pub(super) fn hand_to_parked(device_id: &str, share: Share) -> Option<Share> {
    // The lock is held over the send: a worker that stops waiting looks for a last request under it.
    let Ok(mut parked) = parked_shares().lock() else {
        return Some(share);
    };
    match parked.remove(device_id) {
        Some(kept) if kept.extended == share.request.extend => {
            kept.offer.send(share).err().map(|refused| refused.0)
        }
        _ => Some(share),
    }
}

/// Waits for the request that continues parked share `id`. `None`: the share is over (ended by the person, the device gone
/// too long, or `closed`: the screen went away here). With nothing open (`closed` is `None`) only a request already made counts.
pub(super) fn next_share(
    device_id: &str,
    id: u64,
    next: &mpsc::Receiver<Share>,
    closed: Option<&dyn Fn() -> bool>,
    keep: std::time::Duration,
) -> Option<Share> {
    let until = std::time::Instant::now() + keep;
    while let Some(closed) = closed {
        match next.recv_timeout(keep.min(std::time::Duration::from_millis(500))) {
            Ok(share) => return Some(share),
            Err(mpsc::RecvTimeoutError::Disconnected) => return None,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if closed() || std::time::Instant::now() >= until {
            break;
        }
    }
    if let Ok(mut parked) = parked_shares().lock() {
        if parked.get(device_id).is_some_and(|kept| kept.id == id) {
            parked.remove(device_id);
        }
    }
    next.try_recv().ok()
}

/// How long a new share waits for the one it replaces to finish.
const RETIRE_WAIT: std::time::Duration = std::time::Duration::from_secs(3);

fn retire(device_id: &str, done: mpsc::Receiver<()>) {
    if let Ok(mut retiring) = retiring().lock() {
        retiring.insert(device_id.to_string(), done);
    }
}

/// Waits (bounded) until the share `done` belongs to has finished.
pub(super) fn wait_for_retired(done: Option<mpsc::Receiver<()>>) {
    if let Some(done) = done {
        let _ = done.recv_timeout(RETIRE_WAIT);
    }
}

pub(super) static NEXT_PORTAL_SERVICE_ID: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(1);

pub(super) fn desktop_portal_services() -> &'static Mutex<HashMap<String, DesktopPortalService>> {
    static SERVICES: std::sync::OnceLock<Mutex<HashMap<String, DesktopPortalService>>> =
        std::sync::OnceLock::new();
    SERVICES.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Phones whose screen request is waiting for somebody to answer the portal's
/// dialog at this computer, with the share (`id`) that is waiting. The desk
/// window posts a notification for each, so the person at the laptop knows
/// where to look (the dialog is GNOME's, not DeskLink's).
pub(super) fn portal_approvals() -> &'static Mutex<HashMap<String, (u64, std::time::Instant)>> {
    static WAITING: std::sync::OnceLock<Mutex<HashMap<String, (u64, std::time::Instant)>>> =
        std::sync::OnceLock::new();
    WAITING.get_or_init(|| Mutex::new(HashMap::new()))
}

/// A portal wait shorter than this says nothing: a remembered grant answers at once and
/// shows no dialog, so no notice (and no log line) is made for it.
pub(super) const APPROVAL_NOTICE_AFTER: std::time::Duration =
    std::time::Duration::from_millis(1500);

/// The phones in `waiting` that have waited at least `after` at `now`.
pub(super) fn waited_long_enough(
    waiting: &HashMap<String, (u64, std::time::Instant)>,
    now: std::time::Instant,
    after: std::time::Duration,
) -> Vec<String> {
    waiting
        .iter()
        .filter(|(_, (_, since))| now.saturating_duration_since(*since) >= after)
        .map(|(device, _)| device.clone())
        .collect()
}

/// The phones (by id) that have waited for approval at this computer long enough to be worth a notice.
pub(crate) fn phones_awaiting_approval() -> Vec<String> {
    portal_approvals()
        .lock()
        .map(|waiting| {
            waited_long_enough(&waiting, std::time::Instant::now(), APPROVAL_NOTICE_AFTER)
        })
        .unwrap_or_default()
}

/// Shares that failed to start here, by phone, with the reason the phone
/// was given: the window says so at this computer too, so neither side is
/// left wondering why nothing appeared.
pub(super) fn share_failures() -> &'static Mutex<Vec<(String, String)>> {
    static FAILED: std::sync::OnceLock<Mutex<Vec<(String, String)>>> = std::sync::OnceLock::new();
    FAILED.get_or_init(Default::default)
}

/// Takes the failures not yet shown (phone id, reason).
pub(crate) fn take_share_failures() -> Vec<(String, String)> {
    share_failures()
        .lock()
        .map(|mut failed| std::mem::take(&mut *failed))
        .unwrap_or_default()
}

/// Whether a failed share is worth telling the person at this computer:
/// not when they declined it themselves.
pub(super) fn tell_desk_about_failure(reason: &str) -> bool {
    reason != crate::device_links::webrtc::desktop_session::DECLINED_HERE
        && reason != crate::device_links::webrtc::desktop_session::LOCKED_HERE
        // The prompt itself is still up here.
        && reason != super::share_worker::APPROVE_FIRST
}

/// Held while a share waits for the portal's answer; gone when it answers
/// (allowed, refused, cancelled or timed out), however the worker ends. Only
/// the share that registered it can clear it, so a replaced share's end does
/// not withdraw its successor's notice.
pub(crate) struct AwaitingApproval {
    device_id: String,
    id: u64,
}

impl AwaitingApproval {
    pub(crate) fn begin(device_id: &str, id: u64) -> Self {
        if let Ok(mut waiting) = portal_approvals().lock() {
            waiting.insert(device_id.to_string(), (id, std::time::Instant::now()));
        }
        // Once the wait has lasted long enough to be a dialog somebody must answer: the one
        // line (not debug_log!) that says a phone's request got here, and the notice, now
        // rather than at the next tick. A grant answered sooner leaves neither.
        let (device, share) = (device_id.to_string(), id);
        let _ = thread::Builder::new()
            .name("desklink-approval-notice".into())
            .spawn(move || {
                thread::sleep(APPROVAL_NOTICE_AFTER);
                let still_waiting = portal_approvals()
                    .lock()
                    .is_ok_and(|waiting| waiting.get(&device).is_some_and(|(id, _)| *id == share));
                if still_waiting {
                    eprintln!(
                        "[DeskLink] {device} asked to see this screen; waiting for it to be allowed here"
                    );
                    crate::device_links::daemon::state::nudge_tickers();
                }
            });
        Self {
            device_id: device_id.to_string(),
            id,
        }
    }
}

impl Drop for AwaitingApproval {
    fn drop(&mut self) {
        if let Ok(mut waiting) = portal_approvals().lock() {
            if waiting
                .get(&self.device_id)
                .is_some_and(|(id, _)| *id == self.id)
            {
                waiting.remove(&self.device_id);
            }
        }
        // The notice is withdrawn now, not at the next tick.
        crate::device_links::daemon::state::nudge_tickers();
    }
}

/// Removes `device_id`'s registry entry — but only if it is still `id`'s.
///
/// A worker finishing after a newer share has registered used to remove *that*
/// share's entry by device id, which ended the new capture right after the user
/// had approved it.
pub(super) fn remove_service_if_current(device_id: &str, id: u64) -> bool {
    let Ok(mut services) = desktop_portal_services().lock() else {
        return false;
    };
    if services
        .get(device_id)
        .is_some_and(|service| service.id == id)
    {
        services.remove(device_id);
        true
    } else {
        false
    }
}

/// The largest second display accepted, in pixels (a 4K screen and a bit),
/// and the smallest side.
const MAX_EXTEND_PIXELS: i64 = 3840 * 2400;
const MIN_EXTEND_SIDE: i32 = 240;

/// Whether a second display of this size may be made.
pub(super) fn extend_size_ok(width: i32, height: i32) -> bool {
    width >= MIN_EXTEND_SIDE
        && height >= MIN_EXTEND_SIDE
        && i64::from(width) * i64::from(height) <= MAX_EXTEND_PIXELS
}

/// What `device_id` is doing with this computer's screen, for the UI: viewing
/// only once the share is live (`screen-ready` sent). A request still waiting
/// for the person here to allow it in GNOME's dialog is nobody viewing yet:
/// read from the registry alone, the card said "viewing your screen" beside
/// the notice asking to approve it.
pub(crate) fn desktop_session(device_id: &str) -> crate::device_links::device::DesktopSession {
    use crate::device_links::device::DesktopSession;
    use remote_session::{ScreenDirection, SessionState};
    let sharing = desktop_portal_services()
        .lock()
        .is_ok_and(|services| services.contains_key(device_id));
    if !sharing {
        return DesktopSession::None;
    }
    let state = remote_session::sessions().lock().ok().and_then(|open| {
        open.get(device_id)
            .filter(|session| session.direction() == Some(ScreenDirection::DesktopToPhone))
            .map(|session| session.state())
    });
    match state {
        Some(SessionState::PeerControlling) => DesktopSession::Controlling,
        Some(SessionState::Viewing | SessionState::AuthorizingPeerControl) => {
            DesktopSession::Viewing
        }
        _ => DesktopSession::None,
    }
}

/// What this computer shows of `device_id`'s screen (the viewer states), for
/// the UI; `None` when it is not viewing.
pub(crate) fn screen_view_status(
    device_id: &str,
) -> Option<crate::device_links::device::ScreenViewStatus> {
    use remote_session::ViewerState;
    let state = remote_session::sessions().lock().ok().and_then(|open| {
        open.get(device_id)
            .and_then(|session| session.viewer_state())
    })?;
    let reason = match &state {
        ViewerState::Declined(reason) | ViewerState::Stopped(reason) => reason.clone(),
        _ => None,
    };
    Some(crate::device_links::device::ScreenViewStatus {
        state: state.name().to_string(),
        reason,
    })
}

/// Whether `device_id`'s share of this desk is a second display (F2).
pub(crate) fn desktop_extended(device_id: &str) -> bool {
    desktop_portal_services().lock().is_ok_and(|services| {
        services
            .get(device_id)
            .is_some_and(|service| service.extended.is_some())
    })
}

/// "End phone sessions": stops `device_id` viewing or controlling this screen
/// and detaches its terminals. Pairing and consent are untouched; the phone
/// may start again.
pub(crate) fn end_phone_sessions(device_id: &str) {
    let viewing = desktop_portal_services()
        .lock()
        .is_ok_and(|services| services.contains_key(device_id));
    let terminals = crate::device_links::webrtc::terminal_bridge::attached_count(device_id) > 0;
    if viewing || terminals {
        connection_log::record(device_id, ConnectionEvent::SessionsEnded);
    }
    stop_desktop_portal_session(device_id, Some(SESSIONS_ENDED_AT_DESK));
    crate::device_links::webrtc::terminal_bridge::end_device_sessions(device_id);
}

/// What the phone is told when the desk ends its view of the screen.
const SESSIONS_ENDED_AT_DESK: &str = "Sessions were ended at the desk";
pub(super) const SHARING_STOPPED_AT_DESK: &str = "Sharing was stopped at the desk";

/// Stops `device_id` viewing or controlling this screen, leaving its
/// terminals attached: "Stop Sharing" at the desk.
pub(super) fn end_screen_session(device_id: &str) {
    stop_desktop_portal_session(device_id, Some(SHARING_STOPPED_AT_DESK));
}

pub(super) fn stop_desktop_portal_session(device_id: &str, tell: Option<&str>) {
    drop_parked_share(device_id);
    end_portal_service(device_id, tell);
}

fn end_portal_service(device_id: &str, tell: Option<&str>) {
    let service = desktop_portal_services()
        .lock()
        .ok()
        .and_then(|mut services| services.remove(device_id));
    if let Some(DesktopPortalService {
        cancel,
        stopped,
        sender,
        done,
        ..
    }) = service
    {
        connection_log::record(device_id, ConnectionEvent::ScreenSessionEnded);
        // The next share for this phone waits for this one to finish.
        retire(device_id, done);
        // Cancelling too: a worker still waiting on the consent dialog never
        // reads the `Stop` command until that dialog is answered.
        // The reason goes first: a worker that sees `cancel` must find it.
        if let (Some(reason), Ok(mut slot)) = (tell, stopped.lock()) {
            *slot = Some(reason.to_string());
        }
        cancel.store(true, std::sync::atomic::Ordering::Release);
        let _ = sender.try_send(DesktopPortalCommand::Stop(tell.map(str::to_string)));
    }
}

/// How long quitting waits for the shares to put the desktop back.
const QUIT_WAIT: std::time::Duration = std::time::Duration::from_millis(1500);

/// The app is quitting: every share ends, and a screen added for a device (sway, Hyprland, X11)
/// is removed, or windows and the pointer could stay on a monitor nobody can see. Bounded.
pub(crate) fn stop_all_for_quit() {
    let devices: Vec<String> = desktop_portal_services()
        .lock()
        .map(|services| services.keys().cloned().collect())
        .unwrap_or_default();
    if let Ok(mut parked) = parked_shares().lock() {
        parked.clear();
    }
    for device in &devices {
        // Nothing is said: nobody stopped the share. To the device it is a lost connection, and a viewer still open
        // there asks again once DeskLink is back (an update, a restart).
        stop_desktop_portal_session(device, None);
    }
    let ending: Vec<_> = retiring()
        .lock()
        .map(|mut retiring| retiring.drain().map(|(_, done)| done).collect())
        .unwrap_or_default();
    let deadline = std::time::Instant::now() + QUIT_WAIT;
    for done in ending {
        // An error is the worker's end (it drops its sender) or the time running out.
        let _ = done.recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()));
    }
}

/// Commands waiting for one device's share worker, at most. A command is an
/// input burst, a screen switch or a stop: a worker that is this far behind
/// is blocked on the portal.
pub(super) const PORTAL_QUEUE: usize = 256;

/// Whether any device controls this computer now.
pub(crate) fn any_peer_controls() -> bool {
    remote_session::sessions().lock().is_ok_and(|open| {
        open.values()
            .any(|session| session.state() == remote_session::SessionState::PeerControlling)
    })
}

/// Whether the phone currently holds a valid input lease for `device_id`.
pub(super) fn peer_input_active(device_id: &str) -> bool {
    remote_session::sessions()
        .lock()
        .ok()
        .and_then(|open| {
            open.get(device_id)
                .map(|session| session.state() == remote_session::SessionState::PeerControlling)
        })
        .unwrap_or(false)
}
