//! The phone's input on this computer's screen: authorising it, the rate limit,
//! releasing held keys and buttons, the input log, and dispatch to the share's
//! portal worker.
//!
//! Sibling edges: `desktop_share` (the service registry and its commands).
//! Outside: `remote_desktop_portal`, `remote_session`, `limits`.

use super::*;

pub(super) fn release_held_portal_inputs(
    portal: &dyn DesktopSession,
    held_inputs: &mut std::collections::HashSet<(bool, i32)>,
) {
    // What the OS did not take now stays held here, to be let go later.
    held_inputs.retain(|&(is_key, code)| {
        let action = if is_key {
            PortalInputAction::Key {
                keysym: code,
                pressed: false,
            }
        } else {
            PortalInputAction::Button {
                evdev_code: code,
                pressed: false,
            }
        };
        portal.apply(action).is_err()
    });
}

pub(crate) fn dispatch_desktop_remote_input(
    binding: &SessionBinding,
    packet: &NetworkPacket,
) -> Result<(), String> {
    let sender = desktop_portal_services()
        .lock()
        .map_err(|_| "Desktop portal service registry lock poisoned".to_string())?
        .get(&binding.device_id)
        .map(|service| service.sender.clone())
        .ok_or_else(|| "No approved desktop-control portal session is active".to_string())?;
    let actions = {
        let mut sessions = remote_session::sessions()
            .lock()
            .map_err(|_| "DeskLink remote-session lock poisoned".to_string())?;
        let session = sessions
            .get_mut(&binding.device_id)
            .ok_or_else(|| "DeskLink remote session has not started".to_string())?;
        authorize_desktop_remote_input(session, packet, &binding.device_id, now_millis())?
    };
    // Sealed for the helper, which alone can open it and has its own limits.
    if let (Some(number), Some(sealed)) = (packet.get_i64("sealed"), packet.get_str("ct")) {
        return match crate::platform::Platform::current().full_control {
            Some(full) => full.sealed(&binding.device_id, number, sealed),
            None => Err("This computer has no helper for full control".into()),
        };
    }
    // Not past what a person (or glide, 500 a second) can produce, and never
    // a backlog: while the portal is slow or wedged, input waiting seconds
    // would be replayed as stale clicks and keys when it came back. Releases
    // are the exception: a dropped one left the button or key held, so every
    // later move dragged on the desk.
    let actions = if PORTAL_INPUT_RATE.allow(&binding.device_id) {
        actions
    } else {
        crate::device_links::limits::log_limited(
            "portal-input-rate",
            "Remote input arrived faster than it can be applied; some was dropped",
        );
        releases(&actions)
    };
    if actions.is_empty() {
        return Ok(());
    }
    if actions.iter().any(is_press) {
        tell_when_blocked(&binding.device_id);
    }
    let mut command = DesktopPortalCommand::Input(actions);
    let give_up = std::time::Instant::now() + RELEASE_WAIT;
    loop {
        match sender.try_send(command) {
            Ok(()) => return Ok(()),
            Err(mpsc::TrySendError::Full(DesktopPortalCommand::Input(back))) => {
                // Full: the releases wait a moment for room; the rest goes.
                let kept = releases(&back);
                if kept.is_empty() || std::time::Instant::now() >= give_up {
                    crate::device_links::limits::log_limited(
                        "portal-input-full",
                        "The desktop is not taking remote input; some was dropped",
                    );
                    return Ok(());
                }
                command = DesktopPortalCommand::Input(kept);
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Err(mpsc::TrySendError::Full(_)) => return Ok(()),
            Err(mpsc::TrySendError::Disconnected(_)) => {
                return Err("Desktop portal worker has stopped".to_string())
            }
        }
    }
}

fn is_press(action: &PortalInputAction) -> bool {
    matches!(
        action,
        PortalInputAction::Button { pressed: true, .. }
            | PortalInputAction::Key { pressed: true, .. }
            | PortalInputAction::TypeText { .. }
    )
}

/// Where the OS drops the input for the window in front without an error, the person at the peer is told, once a
/// minute at most for each reason: their taps just did nothing.
pub(super) fn tell_when_blocked(device_id: &str) {
    static TOLD: Mutex<Vec<(&str, std::time::Instant)>> = Mutex::new(Vec::new());
    let Some(why) = crate::platform::Platform::current().input.blocked() else {
        return;
    };
    let Ok(mut told) = TOLD.lock() else {
        return;
    };
    told.retain(|(_, at)| at.elapsed() < std::time::Duration::from_secs(60));
    if told.iter().any(|(said, _)| *said == why) {
        return;
    }
    told.push((why, std::time::Instant::now()));
    let mut packet = NetworkPacket::new(crate::device_links::packet::PACKET_TYPE_PING);
    packet.set("message", why);
    crate::device_links::desk_features::send(device_id, &packet);
}

/// How long a release waits for room in a full portal queue.
const RELEASE_WAIT: std::time::Duration = std::time::Duration::from_millis(250);

/// The button and key releases in `actions`, in order: what may never be
/// dropped by the rate limit or a full queue.
pub(super) fn releases(actions: &[PortalInputAction]) -> Vec<PortalInputAction> {
    actions
        .iter()
        .filter(|action| {
            matches!(
                action,
                PortalInputAction::Button { pressed: false, .. }
                    | PortalInputAction::Key { pressed: false, .. }
            )
        })
        .cloned()
        .collect()
}

/// Input packets accepted per second from one phone for the desktop share.
pub(super) const PORTAL_INPUT_PER_SECOND: u32 = 1_000;
pub(super) static PORTAL_INPUT_RATE: crate::device_links::limits::Buckets =
    crate::device_links::limits::Buckets::new(
        PORTAL_INPUT_PER_SECOND,
        std::time::Duration::from_secs(1),
    );

/// Debug builds: feeds a mousepad body into the active share as if the phone
/// had sent it, skipping the lease, so the GNOME side can be measured alone.
#[cfg(debug_assertions)]
pub(crate) fn debug_inject_desktop_input(device_id: &str, body: &str) -> Result<(), String> {
    let command = if body == "switch" {
        DesktopPortalCommand::SwitchScreen
    } else {
        let mut packet = NetworkPacket::new("desklink.mousepad.request");
        packet.body = serde_json::from_str(body).map_err(|error| error.to_string())?;
        DesktopPortalCommand::Input(input_actions(&packet)?)
    };
    desktop_portal_services()
        .lock()
        .map_err(|_| "registry lock poisoned".to_string())?
        .get(device_id)
        .ok_or("no active share")?
        .sender
        .try_send(command)
        .map_err(|_| "share worker stopped or busy".to_string())
}

pub(super) fn authorize_desktop_remote_input(
    session: &mut remote_session::RemoteSession,
    packet: &NetworkPacket,
    owner_device_id: &str,
    now: i64,
) -> Result<Vec<PortalInputAction>, String> {
    // A syntactically invalid input must not refresh the lease. Parse the
    // complete action batch first, then consume its sequence and extend expiry.
    let actions = input_actions(packet)?;
    session.verify_peer_input(packet, owner_device_id, now)?;
    #[cfg(debug_assertions)]
    debug_log!("[DeskLink] Phone input -> {}", input_log(&actions));
    Ok(actions)
}

/// Phone input as the log shows it: what kind, never which keys or text.
pub(super) fn input_log(actions: &[PortalInputAction]) -> String {
    let names: Vec<String> = actions
        .iter()
        .map(|action| match action {
            PortalInputAction::TypeText { text, .. } => {
                format!("TypeText({} chars)", text.chars().count())
            }
            PortalInputAction::Key { .. } => "Key".to_string(),
            other => format!("{other:?}"),
        })
        .collect();
    names.join(", ")
}
