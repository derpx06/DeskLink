use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use super::clipboard::apply_phone_packet;
use super::dispatcher::{PacketSource, SharedPacketDispatcher};
use super::handle::DaemonEvent;
use super::state::{
    push_event, remove_notification, replace_notifications, update_battery_status,
    update_call_status, update_media_from_packet, update_pair_state, upsert_notification,
};
use crate::device_links::config::Config;
use crate::device_links::core::{DeviceManager, ReadOutcome, SessionBinding};
use crate::device_links::device::DeviceView;
use crate::device_links::packet::{
    NetworkPacket, PACKET_TYPE_ACTIVITY, PACKET_TYPE_BATTERY, PACKET_TYPE_CLIPBOARD,
    PACKET_TYPE_CLIPBOARD_CONNECT, PACKET_TYPE_FINDMYPHONE_REQUEST, PACKET_TYPE_HEARTBEAT,
    PACKET_TYPE_LOCK, PACKET_TYPE_LOCK_REQUEST, PACKET_TYPE_MOUSEPAD_REQUEST, PACKET_TYPE_MPRIS,
    PACKET_TYPE_MPRIS_REQUEST, PACKET_TYPE_NOTIFICATION, PACKET_TYPE_NOTIFICATION_REQUEST,
    PACKET_TYPE_PAIR, PACKET_TYPE_PING, PACKET_TYPE_SETTINGS, PACKET_TYPE_SETTINGS_REQUEST,
    PACKET_TYPE_SHARE_REQUEST, PACKET_TYPE_TELEPHONY, PACKET_TYPE_UNLOCK_REQUEST,
    PACKET_TYPE_WEBRTC_SIGNAL_V1,
};
use crate::device_links::pairing::{needs_pair_reconfirmation, PairState};

/// Reads the session's lock state, memoised for [`LOCK_STATE_VALIDITY`].
///
/// Every call forks `loginctl`, and a paired peer can ask for this as fast as
/// the data channel allows — both by polling `requestLocked` and through the
/// sample that follows a lock. Caching the answer bounds that to one subprocess
/// per validity window no matter how many devices, transports, or packets are
/// involved, which is what stops a status-poll loop from turning into a fork
/// storm.
pub(crate) fn is_desktop_locked() -> bool {
    let now = std::time::Instant::now();
    if let Ok(cached) = CACHED_LOCK_STATE.lock() {
        if let Some((sampled_at, locked)) = *cached {
            if now.duration_since(sampled_at) < LOCK_STATE_VALIDITY {
                return locked;
            }
        }
    }

    let locked = read_desktop_lock_state();
    if let Ok(mut cached) = CACHED_LOCK_STATE.lock() {
        *cached = Some((std::time::Instant::now(), locked));
    }
    locked
}

/// Reads the lock state fresh, ignoring and then refreshing the memo.
///
/// The settle-and-sample after a lock command must not read through the cache.
/// Invalidating on issue is not enough: any query arriving during the 300 ms
/// settle window refills the memo with the *pre-settle* state, and the sample
/// then returns that instead of the state the command produced — reporting a
/// successful lock as a failure. A phone that polls its lock state right after
/// tapping Lock does exactly this.
fn sample_desktop_lock_state() -> bool {
    let locked = read_desktop_lock_state();
    if let Ok(mut cached) = CACHED_LOCK_STATE.lock() {
        *cached = Some((std::time::Instant::now(), locked));
    }
    locked
}

/// Our session's lock state: logind's `LockedHint`, or for lock screens
/// that do not keep it, a standalone locker or the desktop's screensaver
/// (bounded; see [`crate::desktop_env::locked`]). Unknown reads as unlocked.
fn read_desktop_lock_state() -> bool {
    crate::desktop_env::locked()
}

/// How long the screensaver is given to settle before its state is sampled.
const LOCK_SETTLE_DELAY: Duration = Duration::from_millis(300);

/// How many times it is looked at, that far apart, before a lock has failed.
const LOCK_LOOKS: u32 = 8;

/// How long a sampled lock state is reused before `loginctl` is asked again.
const LOCK_STATE_VALIDITY: Duration = Duration::from_millis(1_000);

/// Shortest interval between two applied lock operations, process-wide.
///
/// Long enough that the previous operation's settle-and-sample has finished,
/// short enough that a user who locks and immediately unlocks is not ignored.
/// It exists to damp a flood, not to ration ordinary use.
const LOCK_MIN_INTERVAL: Duration = Duration::from_millis(500);

/// When a lock operation was last applied. See [`apply_lock_request`].
static LAST_LOCK_ACTION: Mutex<Option<std::time::Instant>> = Mutex::new(None);

/// Memoised lock state and when it was sampled. See [`is_desktop_locked`].
static CACHED_LOCK_STATE: Mutex<Option<(std::time::Instant, bool)>> = Mutex::new(None);

/// Applies one packet that arrived over the LAN bootstrap link.
///
/// Split out of `packet_read_loop` so the dispatch can be driven without a
/// socket: the loop keeps framing and I/O, this keeps every decision. A pure
/// move — no branch was added, removed or reordered.
///
/// How long to wait before repeating a "not paired" notice to the same peer.
///
/// Mirrors Android's `notPairedNoticeIntervalMillis`. A peer that still thinks
/// it is paired sends clipboard updates at typing speed, and answering each one
/// would turn a stale pairing into a packet storm.
const NOT_PAIRED_NOTICE_INTERVAL: std::time::Duration = std::time::Duration::from_secs(5);

/// Tells a peer this side does not consider it paired, so the two converge.
///
/// The local revocation is always committed even when its `pair:false` could
/// not be delivered, which is what makes a one-sided unpair possible in the
/// first place. This is the repair: the peer finds out the next time it uses
/// the connection, with no queue to persist and no retry to schedule.
///
/// Never while a QR code is live (as for the owed unpair): a phone re-pairing
/// by scan still believes it is paired, and a `pair:false` ahead of its proof
/// declines the pairing it is about to make (E3).
pub(super) fn notify_peer_not_paired(binding: &SessionBinding, sessions: &Arc<DeviceManager>) {
    if crate::device_links::pairing_qr::live_generation().is_some() {
        return;
    }
    if !sessions.claim_not_paired_notice(binding, NOT_PAIRED_NOTICE_INTERVAL) {
        return;
    }
    let mut packet = NetworkPacket::new(PACKET_TYPE_PAIR);
    packet.set("pair", false);
    debug_log!(
        "[Daemon] Telling {} it is not paired with this device",
        binding.device_id
    );
    // Best effort by design: if this cannot be delivered the peer is gone, and
    // it will be told again the next time it sends anything.
    let _ = binding.link.send_packet(&packet);
}

/// The link kinds a phone may open here (as the phone allows the other way):
/// never `file:` or an app's own scheme.
fn openable_link(url: &str) -> bool {
    let scheme = url
        .split_once(':')
        .map(|(scheme, _)| scheme.to_ascii_lowercase());
    matches!(
        scheme.as_deref(),
        Some("http" | "https" | "mailto" | "tel" | "geo" | "sms")
    ) && url.len() <= 8192
        && !url.chars().any(char::is_control)
}

/// Whether `url` opens without asking: a web page. Everything else a phone
/// may send (a mail draft that can carry an attachment, an SMS draft, a map, a
/// call) is a request to the person at the desk, who is told the scheme.
pub(crate) fn opens_silently(url: &str) -> bool {
    url.split_once(':').is_some_and(|(scheme, _)| {
        scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")
    })
}

/// A phone's "Open on computer" (C3): a web link opens through the desktop's
/// default handler (GIO, no `xdg-open` needed); any other kind is first shown
/// to the person at the desk as a question naming what it is.
fn open_link_from_phone(
    device_id: &str,
    url: &str,
    phone: &str,
    events: &Arc<Mutex<Vec<DaemonEvent>>>,
) -> Result<(), String> {
    let now = std::time::Instant::now();
    if !openable_link(url) {
        if LINKS
            .lock()
            .is_ok_and(|mut gate| gate.notice_due(device_id, now))
        {
            crate::device_links::webrtc::capture::notify(DaemonEvent::DeskNotice {
                message: "DeskLink does not open that kind of link".into(),
            });
        }
        return Err("DeskLink refused a link it does not open from a device".to_string());
    }
    if opens_silently(url) {
        let held = LINKS
            .lock()
            .ok()
            .and_then(|mut gate| gate.admit(device_id, phone, url, now));
        if held.is_some() {
            super::state::push_event(
                events,
                DaemonEvent::LinksHeld {
                    device_id: device_id.to_string(),
                },
            );
            return Ok(());
        }
    } else {
        // Every kind shares one window per phone: a mail, call or map link is
        // a question to the person, and a phone must not be able to stack them.
        let (allowed, say) = LINKS.lock().map_or((false, false), |mut gate| {
            let allowed = gate.allow(device_id, now);
            (allowed, !allowed && gate.notice_due(device_id, now))
        });
        if say {
            crate::device_links::webrtc::capture::notify(DaemonEvent::DeskNotice {
                message: format!("{phone} is sending links too quickly; extra ones were ignored"),
            });
        }
        if allowed {
            super::state::push_event(
                events,
                DaemonEvent::LinkRequest {
                    phone: phone.to_string(),
                    url: url.to_string(),
                },
            );
        }
        return Ok(());
    }
    open_link_now(url)
}

/// Web links a phone may open in a row; more within [`LINK_WINDOW`] are held.
const LINKS_PER_WINDOW: usize = 3;
const LINK_WINDOW: std::time::Duration = std::time::Duration::from_secs(10);
/// Held links kept per phone (the oldest give way).
const HELD_LINKS_MAX: usize = 20;

/// Web links from each phone: when the last ones opened, and the ones held
/// for the person (one notification, "N more links from <phone>"), so a phone
/// cannot fill the desk with tabs.
#[derive(Default)]
pub(crate) struct LinkGate {
    opened: HashMap<String, std::collections::VecDeque<std::time::Instant>>,
    held: HashMap<String, (String, Vec<String>)>,
    /// When each phone last raised a refusal or "too quick" notice.
    noticed: HashMap<String, std::time::Instant>,
}

static LINKS: std::sync::LazyLock<Mutex<LinkGate>> = std::sync::LazyLock::new(Default::default);

impl LinkGate {
    /// Whether `device_id` may act on another link now (counted if so).
    fn allow(&mut self, device_id: &str, now: std::time::Instant) -> bool {
        let opened = self.opened.entry(device_id.to_string()).or_default();
        while opened
            .front()
            .is_some_and(|at| now.saturating_duration_since(*at) >= LINK_WINDOW)
        {
            opened.pop_front();
        }
        let allowed = opened.len() < LINKS_PER_WINDOW;
        if allowed {
            opened.push_back(now);
        }
        allowed
    }

    /// At most one notice per window per phone, so refusals cannot raise
    /// unlimited toasts.
    fn notice_due(&mut self, device_id: &str, now: std::time::Instant) -> bool {
        let due = self
            .noticed
            .get(device_id)
            .is_none_or(|at| now.saturating_duration_since(*at) >= LINK_WINDOW);
        if due {
            self.noticed.insert(device_id.to_string(), now);
        }
        due
    }

    /// `None`: `url` opens now. `Some(n)`: it is held, `n` held in all.
    fn admit(
        &mut self,
        device_id: &str,
        phone: &str,
        url: &str,
        now: std::time::Instant,
    ) -> Option<usize> {
        if self.allow(device_id, now) {
            return None;
        }
        let (name, held) = self.held.entry(device_id.to_string()).or_default();
        *name = phone.to_string();
        if !held.iter().any(|known| known == url) {
            held.push(url.to_string());
        }
        if held.len() > HELD_LINKS_MAX {
            held.remove(0);
        }
        Some(held.len())
    }
}

/// The phone's name and the links held from `device_id`, newest last.
pub(crate) fn held_links(device_id: &str) -> Option<(String, Vec<String>)> {
    LINKS
        .lock()
        .ok()?
        .held
        .get(device_id)
        .filter(|(_, links)| !links.is_empty())
        .cloned()
}

/// Forgets the links held from `device_id` and when its last ones opened
/// (it was unpaired): a gone phone's links never open from the notification.
pub(crate) fn forget_links(device_id: &str) {
    if let Ok(mut gate) = LINKS.lock() {
        gate.opened.remove(device_id);
        gate.held.remove(device_id);
        gate.noticed.remove(device_id);
    }
}

/// Takes `url` off `device_id`'s held links; whether it was there. Only a
/// held link opens from the notification: its action is on the session bus.
pub(crate) fn take_held_link(device_id: &str, url: &str) -> bool {
    LINKS.lock().is_ok_and(|mut gate| {
        gate.held.get_mut(device_id).is_some_and(|(_, links)| {
            let before = links.len();
            links.retain(|known| known != url);
            links.len() != before
        })
    })
}

/// Opens `url` in its default handler (after the check, or the person's yes).
pub(crate) fn open_link_now(url: &str) -> Result<(), String> {
    if !openable_link(url) {
        return Err("DeskLink refused a link it does not open from a device".to_string());
    }
    let url = url.to_string();
    gtk::glib::MainContext::default().invoke(move || {
        if let Err(error) =
            gtk::gio::AppInfo::launch_default_for_uri(&url, gtk::gio::AppLaunchContext::NONE)
        {
            eprintln!("[DeskLink] Could not open the device's link: {error}");
            crate::device_links::webrtc::capture::notify(DaemonEvent::DeskNotice {
                message: "Could not open the link".into(),
            });
        }
    });
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn apply_lan_packet(
    binding: &SessionBinding,
    packet: NetworkPacket,
    devices: &Arc<Mutex<HashMap<String, DeviceView>>>,
    sessions: &Arc<DeviceManager>,
    config: &Arc<Mutex<Config>>,
    events: &Arc<Mutex<Vec<DaemonEvent>>>,
) {
    let binding = binding.clone();
    let devices = Arc::clone(devices);
    let sessions = Arc::clone(sessions);
    let config = Arc::clone(config);
    let events = Arc::clone(events);
    let device_id = binding.device_id.clone();

    // Any packet is proof of life, recorded before anything can reject it: a
    // peer that is talking to us is alive even when what it says is refused.
    //
    // This lives in the dispatch rather than in the framing loop deliberately.
    // Putting it in the loop made liveness a property of one particular reader,
    // so every other path that dispatches a packet — the two-peer harness, and
    // any future transport — silently lost it.
    sessions.note_inbound(&device_id);
    super::state::clear_quiet(&devices, &device_id);

    // A heartbeat is liveness and nothing else: it carries no body, expects no
    // reply, and must never reach the feature path. Falling through would let
    // `notify_peer_not_paired` answer it with `pair:false` and tell a perfectly
    // healthy peer it was unpaired, once every ten seconds — the mechanism that
    // keeps links alive turned into one that tears pairings down.
    if packet.packet_type == PACKET_TYPE_HEARTBEAT {
        // Only a paired phone's heartbeat means anything beyond "alive": a
        // stranger's (or a hostile client's) must not wake the recovery
        // machinery or leave state behind for an id nobody paired.
        let paired = sessions
            .with_session(&binding, |session| {
                session.pairing.state == PairState::Paired
            })
            .unwrap_or(false);
        if !paired {
            return;
        }
        // Two computers send no beats of their own, so the one that hears a
        // beat answers it once (a reply is never answered): the sender's LAN
        // silence clock then sees the link alive. Whoever the peer is, the
        // answer is one small packet per beat.
        if !packet.get_bool("reply").unwrap_or(false) {
            let mut answer = NetworkPacket::new(PACKET_TYPE_HEARTBEAT);
            answer.set("reply", true);
            let _ = binding.link.send_packet(&answer);
        }
        // Its one field is a state report: whether the phone is dozing.
        let woke = crate::device_links::webrtc::coordinator::note_heartbeat(&device_id, &packet);
        if crate::device_links::webrtc::coordinator::is_leaving(&device_id) {
            super::state::set_quiet(&devices, &device_id);
        }
        if woke {
            // The phone woke: a sign of it, so a link that dropped while it
            // slept comes back at once.
            crate::device_links::webrtc::coordinator::recovery_sign(
                &device_id, &sessions, &config, &devices, &events,
            );
        }
        return;
    }

    // The entrance of the pairing state machine, for whatever carrier
    // delivered the packet: a pairing packet a carrier may not hold (a relay
    // link, until off-LAN pairing is compiled in) never reaches it.
    if (packet.packet_type == PACKET_TYPE_PAIR
        || packet.packet_type == crate::device_links::packet::PACKET_TYPE_PAIR_QR)
        && !crate::device_links::pairing_transport::admits(
            binding.link.pairing_transport(),
            &packet,
        )
    {
        eprintln!(
            "[Daemon] Dropped {} from {device_id}: pairing does not travel over this link",
            packet.packet_type
        );
        return;
    }

    let local_info = match config.lock() {
        Ok(config) => config.local_device_info(),
        Err(_) => {
            eprintln!("[Daemon] Rejected packet: DeskLink configuration lock failed");
            return;
        }
    };
    if let Err(error) =
        SharedPacketDispatcher::authorize(PacketSource::LanBootstrap, &binding, &sessions, &packet)
    {
        // Rate-limited and cut: the type is the sender's word, up to a whole line.
        crate::device_links::limits::log_limited(
            "rejected-packet",
            &format!(
                "[Daemon] Rejected {} packet: {error}",
                packet.packet_type.chars().take(48).collect::<String>()
            ),
        );
        if error == crate::device_links::daemon::dispatcher::DispatchError::UnpairedFeature {
            notify_peer_not_paired(&binding, &sessions);
        }
        return;
    }

    if packet.packet_type == PACKET_TYPE_WEBRTC_SIGNAL_V1 {
        // Signaling is the only thing a peer that still believes it is paired
        // sends now that features never travel over LAN. Answering it here is
        // what tells a peer that missed our unpair, which would otherwise read
        // "Connecting" forever — and refusing it here, before the coordinator,
        // means an unpaired peer can never make this side build a pipeline.
        let paired = sessions
            .with_session(&binding, |session| {
                session.pairing.state == PairState::Paired
            })
            .unwrap_or(false);
        if !paired {
            notify_peer_not_paired(&binding, &sessions);
            return;
        }
        if let Err(error) = crate::device_links::webrtc::coordinator::handle_signaling_packet(
            &binding,
            &packet,
            Arc::clone(&sessions),
            Arc::clone(&config),
            Arc::clone(&devices),
            Arc::clone(&events),
        ) {
            crate::device_links::limits::log_limited(
                "rejected-signaling",
                &format!("[Daemon] Rejected DeskLink WebRTC signaling: {error}"),
            );
            if error.contains("clocks differ") {
                crate::device_links::daemon::state::mark_error(&devices, &device_id, error);
            }
        }
        return;
    }

    if packet.packet_type == crate::device_links::packet::PACKET_TYPE_PAIR_QR {
        handle_qr_pairing_proof(&binding, &packet, &sessions, &config, &devices, &events);
        return;
    }

    if packet.packet_type == PACKET_TYPE_PAIR {
        debug_log!(
            "[Daemon] Received pair packet from device {}: pair={:?}, timestamp={:?}",
            device_id,
            packet.get_bool("pair"),
            packet.get_i64("timestamp")
        );
        // An unpair written on a link this side has since replaced (a redial
        // adopted, a link race lost) is still the paired phone speaking: the
        // link was authenticated against the stored certificate when it was
        // made. Dropping it as stale left the record, and the device retrying
        // ICE, until some later packet happened to arrive on the new link.
        // Only a link that still presents the stored certificate counts.
        let binding = if packet.get_bool("pair") == Some(false)
            && sessions.with_session(&binding, |_| ()).is_err()
            && config.lock().is_ok_and(|config| {
                config.trusted_certificate_pem(&device_id).as_deref()
                    == Some(binding.link.certificate_pem.as_str())
            }) {
            sessions.current_binding(&device_id).unwrap_or(binding)
        } else {
            binding
        };
        let pairing = sessions.with_session(&binding, |session| {
            let previous_state = session.pairing.state;
            let received = session.pairing.receive(
                &packet,
                crate::device_links::local_goes_first(&local_info.id, &device_id),
            );
            // Asked from both sides at once, this side's request stands, and so does its code.
            let verification_key = binding.link.verification_key(&session.pairing);
            let reconfirm =
                needs_pair_reconfirmation(previous_state, session.pairing.state, &packet);
            (
                previous_state,
                session.pairing.state,
                verification_key,
                reconfirm,
                received,
            )
        });
        if let Ok((previous_state, state, verification_key, reconfirm, received)) = pairing {
            if let Some(reply) = &received.reply {
                if let Err(error) = binding.link.send_packet(reply) {
                    // The link's end abandons the negotiation, or its deadline does.
                    eprintln!("[Daemon] Could not answer {device_id}'s pairing: {error}");
                }
            }
            // Said on both sides, not swallowed: the reply is a `pair:false`.
            if let Some(problem) = received.problem {
                super::state::mark_error(&devices, &device_id, problem.to_string());
            }
            // Asked, but its number is still on the way: nothing to compare,
            // so nothing to show yet.
            if state == PairState::RequestedByPeer && verification_key.is_none() {
                return;
            }
            if reconfirm {
                debug_log!(
                    "[Daemon] Re-confirming an existing pairing for {}",
                    device_id
                );
                let mut acknowledgement = NetworkPacket::new(PACKET_TYPE_PAIR);
                acknowledgement.set("pair", true);
                let _ = binding.link.send_packet(&acknowledgement);
            }
            debug_log!(
                "[Daemon] Pairing state transitioned from {:?} to {:?}",
                previous_state,
                state
            );
            let mut state = state;
            if state == PairState::Paired {
                // Same rule as `accept_pair`: never `Paired` without a saved
                // trust record. Ignoring this error left the session paired
                // with nothing on disk, so the pairing vanished on restart.
                let trusted = config
                    .lock()
                    .map_err(|_| "Config lock poisoned".to_string())
                    .and_then(|mut config| {
                        config
                            .trust_device(&binding.link.info, binding.link.certificate_pem.clone())
                    });
                if let Err(error) = trusted {
                    eprintln!(
                        "[Daemon] Could not save trust for {device_id}: {error}; pairing reverted"
                    );
                    let _ = sessions.with_session(&binding, |session| {
                        session.pairing = crate::device_links::pairing::PairingHandler::new(false);
                    });
                    state = PairState::NotPaired;
                }
            } else if previous_state == PairState::Paired && state == PairState::NotPaired {
                // A remote unpair invalidates the signed WebRTC
                // peer and every handover/replay record tied to
                // the old pairing.  Without this cleanup a later
                // re-pair sees an old peer and never negotiates a
                // fresh feature transport.
                match sessions.revoke_pairing(
                    &binding,
                    "The paired device removed this pairing".to_string(),
                ) {
                    Ok((_packet, Some(peer))) => peer.close(),
                    Ok((_packet, None)) => {}
                    Err(error) => {
                        eprintln!("[Daemon] Could not clear WebRTC after remote unpair: {error}")
                    }
                }
                let removed = config
                    .lock()
                    .map_err(|_| "Config lock poisoned".to_string())
                    .and_then(|mut config| config.untrust_device(&device_id));
                if let Err(error) = removed {
                    super::state::mark_error(
                        &devices,
                        &device_id,
                        format!("It unpaired, but that could not be saved here: {error}"),
                    );
                }
                // The same cleanup as an unpair made here: addresses, revs,
                // liveness, what it proved and was sent. (Outside the config
                // lock: stopping a share waits on the main loop.)
                crate::device_links::peers::forget_peer(&device_id);
                // Said once: otherwise the device is simply gone from here.
                let name = &binding.link.info.name;
                super::state::push_event(
                    &events,
                    DaemonEvent::DeskNotice {
                        message: format!("{name} ended the pairing. Pair again to use it here."),
                    },
                );
            }
            update_pair_state(&devices, &device_id, state, verification_key);
            if state == PairState::RequestedByPeer {
                // The device is asking to pair again: whatever unpair this desk
                // still owed it is moot (a stranger cancelling it is harmless).
                super::pairing_commands::clear_owed_not_paired(&device_id);
            }
            if pairing_just_completed(previous_state, state) {
                super::pairing_commands::note_proven_pairing(&device_id);
                // Pairing by code ends like pairing by QR: the dialog closes,
                // the phone is selected and the user is told (J8).
                let name = devices
                    .lock()
                    .ok()
                    .and_then(|devices| devices.get(&device_id).map(|d| d.name.clone()))
                    .unwrap_or_default();
                super::state::push_event(
                    &events,
                    DaemonEvent::PairedByQr {
                        device_id: device_id.clone(),
                        device_name: name,
                    },
                );
            }
            if state == PairState::Paired {
                start_webrtc_after_pairing(&binding, &sessions, &config, &devices, &events);
            }
        }
    } else {
        // Unreachable for features: `authorize` refuses every non-bootstrap
        // type on LAN. The old feature arms here (xdg-open, lock, clipboard…)
        // were deleted so a future change to `authorize` cannot silently
        // re-expose them on the unauthenticated-handover path.
        debug_log!("[Daemon] Unhandled packet type: {}", packet.packet_type);
    }
}

/// A transition into `Paired` (not a re-confirmation of an existing one).
fn pairing_just_completed(previous: PairState, now: PairState) -> bool {
    now == PairState::Paired && previous != PairState::Paired
}

#[cfg(test)]
mod pairing_done_tests {
    use super::*;

    #[test]
    fn only_a_new_pairing_reports_done() {
        assert!(pairing_just_completed(
            PairState::NotPaired,
            PairState::Paired
        ));
        assert!(!pairing_just_completed(
            PairState::Paired,
            PairState::Paired
        ));
        assert!(!pairing_just_completed(
            PairState::Paired,
            PairState::NotPaired
        ));
    }
}

fn start_webrtc_after_pairing(
    binding: &SessionBinding,
    sessions: &Arc<DeviceManager>,
    config: &Arc<Mutex<Config>>,
    devices: &Arc<Mutex<HashMap<String, DeviceView>>>,
    events: &Arc<Mutex<Vec<DaemonEvent>>>,
) {
    if !binding
        .link
        .info
        .incoming_capabilities
        .iter()
        .any(|capability| capability == PACKET_TYPE_WEBRTC_SIGNAL_V1)
    {
        return;
    }
    if let Err(error) = crate::device_links::webrtc::coordinator::start_initiator(
        binding.clone(),
        Arc::clone(sessions),
        Arc::clone(config),
        Arc::clone(devices),
        Arc::clone(events),
    ) {
        eprintln!("[Daemon] DeskLink WebRTC negotiation unavailable: {error}");
    }
}

/// A phone that scanned this desktop's QR code proves it here. Valid ⇒ paired
/// immediately, with the same trust record the prompt flow writes; anything
/// else ⇒ `pair:false`. Nothing is compared or accepted by the user: the
/// scanned fingerprint and one-time secret are the authentication.
/// Checks a `desklink.pair.qr` proof from `link` against the live code
/// (consuming it on success).
pub(super) fn check_qr_proof(
    link: &crate::device_links::core::SessionLink,
    packet: &NetworkPacket,
    config: &Arc<Mutex<Config>>,
) -> Result<(), String> {
    use crate::device_links::pairing_qr;
    // The phone's fingerprint comes from the certificate this link really
    // presented, never from anything the phone claims.
    let phone_der = openssl::x509::X509::from_pem(link.certificate_pem.as_bytes())
        .and_then(|certificate| certificate.to_der())
        .map_err(|error| error.to_string())?;
    let (desktop_id, desktop_der) = {
        let config = config
            .lock()
            .map_err(|_| "Config lock poisoned".to_string())?;
        let der = config
            .certificate()
            .to_der()
            .map_err(|error| error.to_string())?;
        (config.local_device_info().id, der)
    };
    pairing_qr::verify(
        &desktop_id,
        &link.info.id,
        &pairing_qr::fingerprint(&desktop_der)?,
        &pairing_qr::fingerprint(&phone_der)?,
        packet.get_str("mac").unwrap_or_default(),
    )
}

fn handle_qr_pairing_proof(
    binding: &SessionBinding,
    packet: &NetworkPacket,
    sessions: &Arc<DeviceManager>,
    config: &Arc<Mutex<Config>>,
    devices: &Arc<Mutex<HashMap<String, DeviceView>>>,
    events: &Arc<Mutex<Vec<DaemonEvent>>>,
) {
    let device_id = &binding.device_id;
    let verified = check_qr_proof(&binding.link, packet, config).and_then(|()| {
        let _ = sessions.with_session(binding, |session| {
            session.pairing = crate::device_links::pairing::PairingHandler::new(true);
        });
        let trusted = config
            .lock()
            .map_err(|_| "Config lock poisoned".to_string())
            .and_then(|mut config| {
                config.trust_device(&binding.link.info, binding.link.certificate_pem.clone())
            });
        if trusted.is_err() {
            let _ = sessions.with_session(binding, |session| {
                session.pairing = crate::device_links::pairing::PairingHandler::new(false);
            });
        }
        trusted
    });
    // A bad proof from a device that is already paired must not answer
    // pair:false: the phone takes that as an unpair, so a stale or mistyped
    // scan would silently destroy a working pairing.
    let already_paired = sessions
        .with_session(binding, |session| {
            session.pairing.state == PairState::Paired
        })
        .unwrap_or(false);
    if verified.is_ok() || !already_paired {
        let mut reply = NetworkPacket::new(PACKET_TYPE_PAIR);
        reply.set("pair", verified.is_ok());
        let _ = binding.link.send_packet(&reply);
    }
    match verified {
        Ok(()) => {
            debug_log!("[Daemon] Paired with {device_id} by QR code");
            super::pairing_commands::note_proven_pairing(device_id);
            update_pair_state(devices, device_id, PairState::Paired, None);
            super::state::push_event(
                events,
                DaemonEvent::PairedByQr {
                    device_id: device_id.clone(),
                    device_name: binding.link.info.name.clone(),
                },
            );
            start_webrtc_after_pairing(binding, sessions, config, devices, events);
        }
        Err(error) => {
            eprintln!("[Daemon] QR pairing from {device_id} refused: {error}");
            // In plain words on the phone's card (see `friendly_error`).
            super::state::mark_error(devices, device_id, error);
        }
    }
}

/// Reads `binding`'s socket number `epoch` (see `SessionLink::epoch`) until
/// it ends or the link adopts a newer one.
pub(super) fn packet_read_loop(
    binding: SessionBinding,
    epoch: u64,
    devices: Arc<Mutex<HashMap<String, DeviceView>>>,
    sessions: Arc<DeviceManager>,
    config: Arc<Mutex<Config>>,
    events: Arc<Mutex<Vec<DaemonEvent>>>,
) {
    let device_id = binding.device_id.clone();
    if binding.link.is_closed() {
        eprintln!(
            "[Daemon] Session reader could not start for {device_id}: Session link is closed"
        );
        return;
    }
    let mut line = Vec::new();
    // Once the link adopts a newer socket, this reader's socket ending is
    // not the link ending.
    let superseded = || binding.link.epoch() != epoch;

    loop {
        if !sessions.is_current(&binding) || superseded() {
            break;
        }
        match binding.link.read_byte_at(epoch) {
            Ok(ReadOutcome::Closed | ReadOutcome::Idle) | Err(_) if superseded() => break,
            Ok(ReadOutcome::Closed) => {
                if super::handshake::handle_reader_disconnect(
                    &binding,
                    epoch,
                    &devices,
                    &sessions,
                    "Peer closed the connection".to_string(),
                ) {
                    debug_log!(
                        "[Daemon] Active link closed for {}. Marked unreachable.",
                        device_id
                    );
                }
                break;
            }
            Ok(ReadOutcome::Byte(value)) => {
                line.push(value);
                // An unpaired peer only sends identity, pairing and signaling,
                // all small; letting it stream 32 MiB lines (times every such
                // peer) was a memory-exhaustion vector before any trust.
                let limit = if line.len() > super::network::MAX_UNPAIRED_PACKET_BYTES
                    && sessions
                        .with_session(&binding, |session| {
                            session.pairing.state != PairState::Paired
                        })
                        .unwrap_or(true)
                {
                    super::network::MAX_UNPAIRED_PACKET_BYTES
                } else {
                    32 * 1024 * 1024
                };
                if line.len() > limit {
                    debug_log!(
                        "[Daemon] Read line too long for {}. Disconnecting.",
                        device_id
                    );
                    super::handshake::handle_reader_disconnect(
                        &binding,
                        epoch,
                        &devices,
                        &sessions,
                        "Packet exceeded the maximum size".to_string(),
                    );
                    break;
                }
                if value != b'\n' {
                    continue;
                }

                let packet = NetworkPacket::deserialize(&line);
                line.clear();
                let Ok(packet) = packet else {
                    continue;
                };

                if packet.packet_type == PACKET_TYPE_WEBRTC_SIGNAL_V1 {
                    debug_log!(
                        "[DL-WRTC-BOOT] received signed bootstrap signal from {}",
                        device_id
                    );
                }

                if !sessions.is_current(&binding) {
                    break;
                }

                apply_lan_packet(&binding, packet, &devices, &sessions, &config, &events);
            }
            // The transport already waited for data (up to a second) without
            // holding the stream: nothing to add here.
            Ok(ReadOutcome::Idle) => {}
            Err(error) => {
                if super::handshake::handle_reader_disconnect(
                    &binding,
                    epoch,
                    &devices,
                    &sessions,
                    error.clone(),
                ) {
                    eprintln!("[Daemon] {error} for {device_id}. Marked unreachable.");
                }
                break;
            }
        }
    }
}

/// Applies a packet that arrived through an authenticated WebRTC envelope.
///
/// This intentionally starts with the state-only handlers that have no
/// dependency on the legacy TLS stream. Requests that need a reply, the legacy
/// payload socket, or the future portal input lease remain rejected until
/// their WebRTC-native implementations are complete. The coordinator never
/// sends `feature-ready` while any of those handlers are unavailable.
pub(crate) fn dispatch_webrtc_feature_packet(
    binding: &SessionBinding,
    packet: NetworkPacket,
    devices: &Arc<Mutex<HashMap<String, DeviceView>>>,
    sessions: &Arc<DeviceManager>,
    config: &Arc<Mutex<Config>>,
    events: &Arc<Mutex<Vec<DaemonEvent>>>,
) -> Result<(), String> {
    SharedPacketDispatcher::authorize(PacketSource::WebRtc, binding, sessions, &packet)
        .map_err(|error| error.to_string())?;

    let device_id = &binding.device_id;
    // Type only, never the body: clipboard and notification text stay out of
    // the journal. This line is what the device E2E script asserts on.
    debug_log!(
        "[Daemon] WebRTC feature {} from {device_id}",
        packet.packet_type
    );
    match packet.packet_type.as_str() {
        PACKET_TYPE_PING => {
            debug_log!("[Daemon] WebRTC ping received from {device_id}");
            push_event(
                events,
                DaemonEvent::PingReceived {
                    device_id: device_id.clone(),
                    device_name: binding.link.info.name.clone(),
                    message: packet.get_str("message").map(str::to_string),
                },
            );
            Ok(())
        }
        // The phone's ongoing items (W13): the latest snapshot replaces the
        // last. Kept in memory only, and not at all while this phone's
        // notifications are hidden here.
        PACKET_TYPE_ACTIVITY => {
            let kept = super::state::update_activity(
                &crate::device_links::config::app_settings(),
                devices,
                device_id,
                &packet,
            );
            if kept {
                crate::device_links::sync::note_received(
                    device_id,
                    binding.link.info.instance_id.as_deref(),
                    "activity",
                    &packet,
                );
            } else {
                crate::device_links::sync::forget_feature(device_id, "activity");
            }
            super::state::nudge_tickers();
            Ok(())
        }
        PACKET_TYPE_BATTERY => {
            update_battery_status(devices, device_id, &packet);
            super::state::note_phone_dnd(
                &crate::device_links::config::app_settings(),
                devices,
                device_id,
                &packet,
            );
            // The desk looks at once, not at its next tick.
            super::state::nudge_tickers();
            Ok(())
        }
        PACKET_TYPE_CLIPBOARD => take_clipboard(&packet, &binding.link.info.name, device_id),
        // Asks the clipboard's owner whether it holds anything (2 s at most):
        // off the peer worker.
        PACKET_TYPE_CLIPBOARD_CONNECT => {
            let (device_id, name) = (device_id.clone(), binding.link.info.name.clone());
            crate::device_links::desk_features::run_later_reliably(move || {
                if let Err(error) = take_clipboard(&packet, &name, &device_id) {
                    debug_log!("[Clipboard] from {device_id}: {error}");
                }
            });
            Ok(())
        }
        PACKET_TYPE_SHARE_REQUEST => {
            if let Some(text) = packet.get_str("text") {
                // Off means off both ways, here as for clipboard packets.
                if crate::device_links::config::app_settings().shares_clipboard_with(device_id) {
                    super::clipboard::place_from_phone(text, &binding.link.info.name, device_id);
                } else {
                    debug_log!("[Clipboard] Shared text from {device_id} ignored: sync is off");
                }
                Ok(())
            } else if let Some(url) = packet.get_str("url") {
                open_link_from_phone(device_id, url, &binding.link.info.name, events)
            } else {
                Err("DeskLink WebRTC file transfer requires the file-data channel".to_string())
            }
        }
        PACKET_TYPE_MPRIS => {
            if let Some((player, url)) = update_media_from_packet(devices, device_id, &packet) {
                // The phone sends a cover only when asked for its URL.
                if let Ok(transport) =
                    crate::device_links::transport::FeatureTransport::for_binding(sessions, binding)
                {
                    let mut ask = NetworkPacket::new(PACKET_TYPE_MPRIS_REQUEST);
                    ask.set("player", player.as_str());
                    ask.set("albumArtUrl", url.as_str());
                    let _ = transport.send(&ask);
                }
            }
            if packet.get_str("rev").is_some() {
                crate::device_links::sync::note_received(
                    device_id,
                    binding.link.info.instance_id.as_deref(),
                    "media",
                    &packet,
                );
            } else {
                // A live change: what was remembered no longer describes the
                // media shown, and the phone's next snapshot may carry the
                // very rev that was.
                crate::device_links::sync::forget_feature(device_id, "media");
            }
            // SYNC-2/MEDIA-3: Home, the tray and the exported player follow
            // at once, not on the next 1-3 s tick.
            super::state::nudge_tickers();
            Ok(())
        }
        PACKET_TYPE_NOTIFICATION => {
            if packet.get_bool("snapshot").unwrap_or(false) {
                let missing = replace_notifications(devices, device_id, &packet);
                // Remembered once every id has its body here, not on the ids.
                crate::device_links::sync::note_when_complete(
                    device_id,
                    binding.link.info.instance_id.as_deref(),
                    "notifications",
                    &packet,
                    missing,
                );
            } else if packet.get_bool("isCancel").unwrap_or(false) {
                let id = packet
                    .get_str("id")
                    .ok_or_else(|| "DeskLink WebRTC notification cancel has no id".to_string())?;
                remove_notification(devices, device_id, id);
                crate::device_links::sync::item_changed(device_id, "notifications", None);
            } else {
                // The window reads it without blocking when it shows this one.
                crate::desktop_env::refresh_locked_soon();
                let stored = upsert_notification(devices, device_id, &packet);
                if let Some(stored) = &stored {
                    // Soak runs grep this (`.tools/soak/README.md`).
                    // A title starting `DLSOAK` is a soak probe: echoed so it is matched exactly.
                    let probe = stored
                        .title
                        .starts_with("DLSOAK")
                        .then_some(stored.title.as_str());
                    debug_log!(
                        "[DL-NOTIF] {device_id} arrived {} {}",
                        stored.id,
                        probe.unwrap_or("")
                    );
                }
                // The id a snapshot was waiting for completes it; any other
                // upsert changes the list, so its remembered rev goes.
                crate::device_links::sync::item_changed(
                    device_id,
                    "notifications",
                    stored.as_ref().map(|notification| notification.id.as_str()),
                );
            }
            // SYNC-1: the popup is built by the ticker; wake it now.
            super::state::nudge_tickers();
            Ok(())
        }
        // The phone swiped away one of this computer's notifications (C1):
        // it is closed here too. Nothing else is asked this way.
        PACKET_TYPE_NOTIFICATION_REQUEST => {
            // The phone asks once on load (`request: true`): the snapshot.
            match packet.get_str("cancel") {
                Some(id) => {
                    crate::platform::Platform::current().notifier.close(id);
                    crate::device_links::desk_notifications::cancel_on_other_phones(id, device_id);
                }
                None if packet.get_bool("request") == Some(true) => {
                    crate::device_links::desk_notifications::send_snapshot(Some(device_id))
                }
                None => debug_log!("[Notifications] Ignored a notification request"),
            }
            Ok(())
        }
        // A snapshot, a missed call or a refusal: a report, never an
        // instruction (nothing here answers or ends a call).
        PACKET_TYPE_TELEPHONY => {
            use crate::device_links::calls;
            let named = crate::device_links::config::app_settings().names_callers_from(device_id);
            let lookup = |uid: Option<&str>, number: Option<&str>| {
                crate::device_links::contacts::caller_name(device_id, uid, number)
            };
            if let Some(mut status) = calls::parse_status(&packet) {
                if let Some(status) = status.as_mut().filter(|_| named) {
                    calls::name_callers(status, &calls::contact_uids(&packet), lookup);
                }
                let in_call = update_call_status(devices, device_id, status);
                calls::hold_media(device_id, in_call);
                // The card, the bar and the notification follow within a frame.
                push_event(
                    events,
                    DaemonEvent::CallChanged {
                        device_id: device_id.clone(),
                    },
                );
            } else if let Some(missed) = calls::parse_missed(&packet) {
                push_event(
                    events,
                    DaemonEvent::MissedCall {
                        device_id: device_id.clone(),
                        device_name: binding.link.info.name.clone(),
                        caller: missed.contact_name.or_else(|| {
                            named
                                .then(|| {
                                    lookup(missed.contact_uid.as_deref(), missed.number.as_deref())
                                })
                                .flatten()
                        }),
                        number: missed.number,
                    },
                );
            } else if let Some(message) = calls::parse_error(&packet) {
                // Refused for want of the Phone permission: the phone is
                // asked for it (Ask on device), so the words point at Allow.
                if packet.get_str("error") == Some("permission") {
                    crate::device_links::asks::ask_phone(device_id, "calls", true);
                }
                push_event(events, DaemonEvent::CallRefused { message });
            }
            Ok(())
        }
        // The phone's contacts (F5): its snapshot, then the vCards asked for.
        // Decrypting and saving the cache stays off the peer worker.
        crate::device_links::packet::PACKET_TYPE_CONTACTS_RESPONSE_UIDS_TIMESTAMPS => {
            let (device_id, packet) = (device_id.clone(), packet.clone());
            let instance = binding.link.info.instance_id.clone();
            crate::device_links::desk_features::run_later_reliably(move || {
                let requests = crate::device_links::contacts::on_snapshot(
                    &device_id,
                    instance.as_deref(),
                    &packet,
                );
                // The phone answers 60 requests a minute: the first ones go at
                // once, a large address book's rest one a second after them.
                let rest = requests.get(crate::device_links::contacts::BURST_REQUESTS..);
                for request in requests
                    .iter()
                    .take(crate::device_links::contacts::BURST_REQUESTS)
                {
                    crate::device_links::desk_features::send(&device_id, request);
                }
                if let Some(rest) = rest.filter(|rest| !rest.is_empty()) {
                    let (device_id, rest) = (device_id.clone(), rest.to_vec());
                    let _ = std::thread::Builder::new()
                        .name("desklink-contacts-pace".into())
                        .spawn(move || {
                            for request in rest {
                                std::thread::sleep(crate::device_links::contacts::PACE);
                                crate::device_links::desk_features::send(&device_id, &request);
                            }
                        });
                }
            });
            Ok(())
        }
        // Folder sync (F8): to its own worker.
        crate::device_links::packet::PACKET_TYPE_FOLDERS => {
            crate::device_links::folders::on_packet(device_id, &packet);
            Ok(())
        }
        // Delta resync (W2): what the phone already holds from this desk.
        crate::device_links::packet::PACKET_TYPE_SYNC_HAVE => {
            let (device_id, packet) = (device_id.clone(), packet.clone());
            // The connection it arrived on, taken now: the job runs later.
            let connection = sessions.active_webrtc_attempt(binding).ok().flatten();
            crate::device_links::desk_features::run_later_reliably(move || {
                crate::device_links::desk_features::on_sync_have(&device_id, &packet, &connection)
            });
            Ok(())
        }
        // Glide (F4, W6): the phone's state, its acceptance, or its hand-back.
        crate::device_links::packet::PACKET_TYPE_SHARE_INPUT_DEVICES => {
            crate::device_links::glide::on_phone_packet(device_id, &packet);
            Ok(())
        }
        // Snippets and notes (F6): index, fetch or items, both ways.
        crate::device_links::packet::PACKET_TYPE_SNIPPETS
        | crate::device_links::packet::PACKET_TYPE_NOTES => {
            let (device_id, packet) = (device_id.clone(), packet.clone());
            let instance = binding.link.info.instance_id.clone();
            crate::device_links::desk_features::run_later_reliably(move || {
                let before = crate::device_links::notes::generation();
                let answers = crate::device_links::notes::on_packet(&device_id, &packet);
                // DATA-4: a change shows at once, not on the next 1 s tick.
                if crate::device_links::notes::generation() != before {
                    super::state::wake_ui();
                }
                // An index with nothing to fetch is fully applied: remembered
                // for the next resync.
                let feature =
                    if packet.packet_type == crate::device_links::packet::PACKET_TYPE_SNIPPETS {
                        "snippets"
                    } else {
                        "notes"
                    };
                if packet.get_str("op") == Some("index") {
                    if answers
                        .iter()
                        .all(|answer| answer.get_str("op") != Some("fetch"))
                    {
                        crate::device_links::sync::note_received(
                            &device_id,
                            instance.as_deref(),
                            feature,
                            &packet,
                        );
                    } else {
                        // Partly applied: what was remembered of the older
                        // index must not be claimed any more.
                        crate::device_links::sync::forget_feature(&device_id, feature);
                    }
                } else {
                    // An item or a change arrived live.
                    crate::device_links::sync::forget_feature(&device_id, feature);
                }
                for answer in answers {
                    crate::device_links::desk_features::send(&device_id, &answer);
                }
            });
            Ok(())
        }
        crate::device_links::packet::PACKET_TYPE_CONTACTS_RESPONSE_VCARDS => {
            // Its own queue: a first sync is a burst of hundreds of replies
            // to requests this desk made (the shared desk queue holds 16).
            crate::device_links::contacts::queue_vcards(device_id, packet.clone());
            Ok(())
        }
        PACKET_TYPE_FINDMYPHONE_REQUEST => {
            find_device_received(events, device_id, &binding.link.info.name, spawn_player);
            repeat_ring();
            Ok(())
        }
        PACKET_TYPE_MOUSEPAD_REQUEST => {
            crate::device_links::webrtc::coordinator::dispatch_desktop_remote_input(
                binding, &packet,
            )
        }
        // The phone's answer to the desk's Lock: a report, never a command
        // (its own arm, so nothing here can lock or unlock this computer).
        PACKET_TYPE_LOCK => {
            if let Some(message) = lock_report_notice(&packet, &binding.link.info.name) {
                push_event(events, DaemonEvent::LockRefused { message });
            }
            Ok(())
        }
        PACKET_TYPE_LOCK_REQUEST => {
            // Answer the same two questions the LAN reader answers, so the
            // phone's lock control behaves identically on both transports
            // instead of silently losing its confirmation after handover.
            //
            // Sampling the result costs a settle delay, and this runs on the
            // single worker that also carries SDP, ICE and file chunks — so the
            // wait and the reply happen on their own thread.
            // An unlock is never a plain request: only the phone's approval of
            // the desk's own nonce, through every check in `unlock`.
            if packet.get_bool("setLocked") == Some(false) {
                let (device_id, nonce) = (
                    device_id.clone(),
                    packet.get_str("nonce").map(str::to_string),
                );
                // Its own thread (UNLOCK-7): logind and /proc waits (2 s each)
                // must not stall the other desk-features jobs.
                // A paired device that loops sends no more than a few at once: the rest are dropped, said once in a while
                // (each thread waits on logind and /proc, so an unbounded count was a way to pile them up).
                static UNLOCK_IN_FLIGHT: std::sync::atomic::AtomicUsize =
                    std::sync::atomic::AtomicUsize::new(0);
                const MAX_UNLOCK_THREADS: usize = 4;
                struct Slot;
                impl Drop for Slot {
                    fn drop(&mut self) {
                        UNLOCK_IN_FLIGHT.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                    }
                }
                if UNLOCK_IN_FLIGHT.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
                    >= MAX_UNLOCK_THREADS
                {
                    UNLOCK_IN_FLIGHT.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                    crate::device_links::limits::log_limited(
                        "unlock-flood",
                        "too many unlock approvals at once from a paired device; the extra ones were dropped",
                    );
                    return Ok(());
                }
                let slot = Slot;
                let spawned = std::thread::Builder::new()
                    .name("desklink-unlock".into())
                    .spawn(move || {
                        let _slot = slot;
                        crate::device_links::desk_features::handle_unlock_approval(
                            &device_id,
                            nonce.as_deref(),
                        )
                    });
                // A thread that could not start never ran, and its `slot` was dropped with the closure: nothing leaks.
                drop(spawned);
                return Ok(());
            }
            // A lock command damped by the settle window (`apply_lock_request`
            // gives None) is answered with the current state, not dropped.
            let wants_state = packet.body.contains_key("requestLocked")
                || packet.get_bool("setLocked") == Some(true);
            let requested_lock = apply_lock_request(&packet);
            let first = (wants_state || requested_lock.is_some())
                && LOCK_ANSWERS.lock().is_ok_and(|mut answers| {
                    ask_lock_answer(&mut answers, device_id, requested_lock.is_some())
                });
            // One answer in flight per phone: a query arriving meanwhile
            // shares it (a flood of them used to start a thread each).
            if first {
                let sessions = Arc::clone(sessions);
                let binding = binding.clone();
                let device_id = device_id.clone();
                thread::spawn(move || {
                    let mut commanded = false;
                    let locked =
                        loop {
                            let Some(command) = LOCK_ANSWERS.lock().ok().and_then(|mut answers| {
                                take_lock_command(&mut answers, &device_id)
                            }) else {
                                return;
                            };
                            commanded |= command;
                            // A command was applied, so the memo cannot be trusted
                            // for the confirmation; a plain query may use it.
                            let locked = if command {
                                // Windows and some lockers take a while: only
                                // still unlocked after that is a failure.
                                (0..LOCK_LOOKS).any(|_| {
                                    thread::sleep(LOCK_SETTLE_DELAY);
                                    sample_desktop_lock_state()
                                })
                            } else {
                                is_desktop_locked()
                            };
                            // A lock applied while this was sampled is answered
                            // after its own settle: once more round.
                            if LOCK_ANSWERS.lock().map_or(true, |mut answers| {
                                finish_lock_answer(&mut answers, &device_id)
                            }) {
                                break locked;
                            }
                        };
                    let Ok(transport) =
                        crate::device_links::transport::FeatureTransport::for_binding(
                            &sessions, &binding,
                        )
                    else {
                        return;
                    };
                    if commanded {
                        let mut acknowledgement = NetworkPacket::new(PACKET_TYPE_LOCK);
                        acknowledgement.set("lockResult", locked);
                        let _ = transport.send(&acknowledgement);
                    }
                    let mut state = NetworkPacket::new(PACKET_TYPE_LOCK);
                    state.set("isLocked", locked);
                    let _ = transport.send(&state);
                });
            }
            Ok(())
        }
        PACKET_TYPE_MPRIS_REQUEST => {
            use crate::device_links::mpris;
            // A seek or volume drag: only the newest is applied, by one job.
            if let Some(kind) = mpris::Latest::of(&packet) {
                let player = mpris::request_player(&packet);
                if mpris::hold_latest(device_id, kind, packet.clone()) {
                    let (phone, held_player) = (device_id.clone(), player.clone());
                    let queued = crate::device_links::desk_features::run_later(move || {
                        if let Some(packet) = mpris::take_latest(&phone, &held_player, kind) {
                            if let Err(error) = mpris::handle_request(&phone, &packet) {
                                debug_log!("[DeskLink] Media request from {phone} failed: {error}");
                            }
                        }
                    });
                    // Dropped (queue full): the slot must not wait for a job that never runs.
                    if !queued {
                        let _ = mpris::take_latest(device_id, &player, kind);
                    }
                }
                return Ok(());
            }
            // D-Bus calls to the players: off the peer worker.
            let (device_id, packet) = (device_id.clone(), packet.clone());
            crate::device_links::desk_features::run_later(move || {
                if let Err(error) = crate::device_links::mpris::handle_request(&device_id, &packet)
                {
                    debug_log!("[DeskLink] Media request from {device_id} failed: {error}");
                }
            });
            Ok(())
        }
        // The phone's own settings report (Ask on device): what it has on,
        // what it just declined. A report: nothing here changes from it.
        PACKET_TYPE_SETTINGS => {
            crate::device_links::asks::on_phone_report(device_id, &packet);
            Ok(())
        }
        // Any-to-any: what the peer allows this computer to do to it. A
        // report: it changes the permissions store and nothing else.
        crate::device_links::packet::PACKET_TYPE_PERMISSIONS => {
            crate::device_links::permissions::on_report(
                device_id,
                binding.link.info.instance_id.as_deref(),
                &packet,
            );
            Ok(())
        }
        // Ask the device: a request to fix what blocks a feature. A closed
        // table lookup makes a prompt here; nothing changes until the
        // person's tap, and what is refused is answered in the next report.
        crate::device_links::packet::PACKET_TYPE_FIX_REQUEST => {
            let locked = crate::desktop_env::locked_sampled() == Some(true);
            if !matches!(
                crate::device_links::fix_ask::on_request(device_id, &packet, locked),
                crate::device_links::fix_ask::Received::Shown
                    | crate::device_links::fix_ask::Received::Deduped
            ) {
                crate::device_links::desk_features::push_settings();
            }
            Ok(())
        }
        // An introduction: a report that a paired device offers another one.
        // It is checked against the introducer's stored certificate and only
        // asks this computer's person (`daemon::introductions`).
        crate::device_links::packet::PACKET_TYPE_INTRODUCE => super::introductions::on_packet(
            crate::device_links::introductions::global(),
            config,
            events,
            device_id,
            &packet,
            crate::device_links::introductions::now_secs(),
        ),
        PACKET_TYPE_SETTINGS_REQUEST => {
            let (device_id, packet) = (device_id.clone(), packet.clone());
            crate::device_links::desk_features::run_later(move || {
                crate::device_links::desk_features::handle_settings_request(&device_id, &packet)
            });
            Ok(())
        }
        crate::device_links::packet::PACKET_TYPE_CONTROL => {
            if let Some(full) = crate::platform::Platform::current().full_control {
                full.heed(device_id, &packet.body);
            }
            Ok(())
        }
        PACKET_TYPE_UNLOCK_REQUEST => {
            // Reads the lock state (loginctl): off the peer worker.
            let (device_id, packet) = (device_id.clone(), packet.clone());
            crate::device_links::desk_features::run_later(move || {
                crate::device_links::desk_features::handle_unlock_request(&device_id, &packet)
            });
            Ok(())
        }
        _ => Err(format!(
            "DeskLink has no active WebRTC handler for {}",
            packet.packet_type
        )),
    }
}

/// The lock-state answers in flight, per phone: whether a lock command
/// arrived since the answer last sampled (it must settle and be confirmed).
static LOCK_ANSWERS: std::sync::LazyLock<Mutex<HashMap<String, bool>>> =
    std::sync::LazyLock::new(Default::default);

/// A lock query or command from `device_id`: whether it starts the answer
/// (`true`), or joins the one in flight.
fn ask_lock_answer(answers: &mut HashMap<String, bool>, device_id: &str, command: bool) -> bool {
    match answers.get_mut(device_id) {
        Some(pending) => {
            *pending |= command;
            false
        }
        None => {
            answers.insert(device_id.to_string(), command);
            true
        }
    }
}

/// Starts a sample: whether a command is to be settled (and clears it).
fn take_lock_command(answers: &mut HashMap<String, bool>, device_id: &str) -> Option<bool> {
    answers.get_mut(device_id).map(std::mem::take)
}

/// After a sample: done (the entry goes), or a command came meanwhile and
/// another round is needed.
fn finish_lock_answer(answers: &mut HashMap<String, bool>, device_id: &str) -> bool {
    if answers.get(device_id) == Some(&true) {
        return false;
    }
    answers.remove(device_id);
    true
}

/// Applies a `setLocked` request to the desktop session.
///
/// Shared by the LAN reader and the WebRTC dispatcher. Keeping one
/// implementation is what stops the two transports from disagreeing about
/// whether a feature exists — the WebRTC arm used to reject this outright while
/// the LAN arm performed it, so the phone's Lock button worked or did nothing
/// depending on whether the handover had completed.
pub(crate) fn apply_lock_request(packet: &NetworkPacket) -> Option<bool> {
    // `setLocked` is the only command field. `isLocked` is a *status report*,
    // and accepting it as an instruction is how a peer's confirmation of a lock
    // the user asked for ends up locking this desktop too — the exact bug the
    // Android lock plugin had in the mirror direction.
    //
    // Keeping the check on the field as well as the packet type makes it
    // structurally safe: `desklink.lock` (the phone's report) has its own arm
    // that never comes here, and a status-shaped body arriving under
    // `desklink.lock.request` would otherwise still be obeyed.
    let requested_lock = packet.get_bool("setLocked")?;
    // Unlocking is never taken from a packet: any paired phone could open this
    // desktop. Unlock with the phone needs its own opt-in and checks.
    if !requested_lock {
        debug_log!("[Daemon] Ignoring a request to unlock this desktop");
        return None;
    }

    if !admit_lock_operation() {
        return None;
    }
    debug_log!("[Daemon] Received setLocked command: {requested_lock}");
    // logind is asked synchronously; not on the peer worker.
    thread::spawn(lock_desktop);
    Some(requested_lock)
}

/// One lock or unlock operation per settle window, process-wide: whether
/// this one may go ahead.
pub(crate) fn admit_lock_operation() -> bool {
    lock_slot(true)
}

/// Whether the settle window is free, without taking it: for an operation
/// that takes the slot only once it is actually applied (an unlock approval
/// that is refused must not block the next lock or unlock).
pub(crate) fn lock_slot_is_free() -> bool {
    lock_slot(false)
}

/// Takes the settle window (after an operation was applied).
pub(crate) fn claim_lock_slot() {
    if let Ok(mut last) = LAST_LOCK_ACTION.lock() {
        *last = Some(std::time::Instant::now());
    }
}

/// When the last lock or unlock was applied: a later one means the screen was
/// locked again by another command, not that an unlock failed (UNLOCK-5b).
pub(crate) fn last_lock_action() -> Option<std::time::Instant> {
    LAST_LOCK_ACTION.lock().ok().and_then(|last| *last)
}

fn lock_slot(claim: bool) -> bool {
    // A peer repeating lock or unlock packets would otherwise flap the
    // screensaver and hammer logind. A timestamp rather than an in-flight
    // flag: a flag has to be released by hand, and a wedged logind would leak
    // it and disable locking for good. An elapsed-time check cannot leak.
    let now = std::time::Instant::now();
    let Ok(mut last) = LAST_LOCK_ACTION.lock() else {
        return false;
    };
    if last.is_some_and(|last| now.duration_since(last) < LOCK_MIN_INTERVAL) {
        debug_log!("[Daemon] Ignoring a lock request received too soon after the last one");
        return false;
    }
    if claim {
        *last = Some(now);
    }
    true
}

/// Locks this desktop session, every way a desktop might listen (see
/// [`crate::desktop_env::lock`]).
pub(crate) fn lock_desktop() {
    crate::desktop_env::lock();
}

/// What the person is told about the phone's `desklink.lock` report: only a
/// failed lock (`lockResult: false`) says anything, with the phone's reason
/// when it gives one (`lockFailed`: `unsupported` below Android 9, which has no
/// lock action for apps; otherwise DeskLink's accessibility service is off
/// there). The report's other fields (`isLocked`, a stray `setLocked`) are the
/// phone's state and are never acted on.
pub(crate) fn lock_report_notice(packet: &NetworkPacket, phone: &str) -> Option<String> {
    (packet.get_bool("lockResult") == Some(false)).then(|| match packet.get_str("lockFailed") {
        Some("unsupported") => {
            format!("Could not lock {phone}: locking it from here needs Android 9 or newer")
        }
        _ => {
            format!("Could not lock {phone}: turn on DeskLink\u{2019}s accessibility service there")
        }
    })
}

/// The phone asked this computer to make itself known. The notification is
/// the part that matters, so it goes out first; the sound is best effort and
/// tries each player in turn, since none of them is guaranteed installed.
fn find_device_received(
    events: &Arc<Mutex<Vec<DaemonEvent>>>,
    device_id: &str,
    device_name: &str,
    mut spawn: impl FnMut(&str, &[&str]) -> std::io::Result<()>,
) {
    push_event(
        events,
        DaemonEvent::FindPhoneReceived {
            device_id: device_id.to_string(),
            device_name: device_name.to_string(),
        },
    );
    if crate::platform::Platform::current().notifier.ring()
        || spawn("canberra-gtk-play", &["-i", "bell"]).is_ok()
    {
        return;
    }
    let Some(sound) = [
        "/usr/share/sounds/freedesktop/stereo/bell.oga",
        "/usr/share/sounds/freedesktop/stereo/complete.oga",
    ]
    .into_iter()
    .find(|file| std::path::Path::new(file).exists()) else {
        return;
    };
    let _ = spawn("paplay", &[sound]).or_else(|_| spawn("pw-play", &[sound]));
}

/// PHONE-EXTRAS-11: the ring that is going (a new request starts a new one,
/// the notification's Stop ends it).
static RING: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Ends the ring.
pub(crate) fn stop_ring() {
    RING.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
    crate::platform::Platform::current().notifier.hush();
}

/// Rings again every 2 s for about 20 s, until [`stop_ring`] or a newer request.
fn repeat_ring() {
    use std::sync::atomic::Ordering;
    let mine = RING.fetch_add(1, Ordering::AcqRel) + 1;
    let _ = thread::Builder::new()
        .name("desklink-ring".into())
        .spawn(move || {
            for _ in 0..9 {
                thread::sleep(Duration::from_secs(2));
                if RING.load(Ordering::Acquire) != mine {
                    return;
                }
                if !crate::platform::Platform::current().notifier.ring() {
                    let _ = spawn_player("canberra-gtk-play", &["-i", "bell"]);
                }
            }
            thread::sleep(Duration::from_secs(2));
            if RING.load(Ordering::Acquire) == mine {
                crate::platform::Platform::current().notifier.hush();
            }
        });
}

/// Starts `program` and reaps it in the background.
fn spawn_player(program: &str, args: &[&str]) -> std::io::Result<()> {
    let mut child = std::process::Command::new(program)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// A phone's copy, placed here if this phone shares its clipboard.
fn take_clipboard(packet: &NetworkPacket, name: &str, device_id: &str) -> Result<(), String> {
    // Off for this phone means off both ways.
    let outcome = if crate::device_links::config::app_settings().shares_clipboard_with(device_id) {
        apply_phone_packet(packet, name, Some(device_id))?
    } else {
        "ignored: clipboard sync is off for this device"
    };
    // The Clipboard page shows it now, not at its next look.
    super::state::nudge_tickers();
    debug_log!(
        "[Clipboard] {} from {device_id}: {outcome}",
        packet.packet_type
    );
    Ok(())
}

#[cfg(test)]
mod tests {

    /// A settings save holds the lock while it writes to disk: the peer
    /// worker must not wait for it on every packet.
    #[test]
    fn a_feature_packet_never_takes_the_settings_lock() {
        let source = crate::source_scan::production(include_str!("packet_handler.rs"));
        let body = source
            .split("fn dispatch_webrtc_feature_packet(")
            .nth(1)
            .unwrap();
        let body = body.split("\n}\n").next().unwrap();
        assert!(body.contains("PACKET_TYPE_PING"));
        let body: String = body.split_whitespace().collect();
        assert!(!body.contains("config.lock()"));
    }

    /// SYNC-1/SYNC-2: a phone notification and a media report wake the
    /// tickers at once; the arms do not wait for the 1-3 s tick.
    #[test]
    fn notification_and_media_arms_wake_the_tickers() {
        let source = crate::source_scan::production(include_str!("packet_handler.rs"));
        for arm in [
            "        PACKET_TYPE_MPRIS => {",
            "        PACKET_TYPE_NOTIFICATION => {",
        ] {
            let body = source.split(arm).nth(1).expect(arm);
            let body = body.split("\n        PACKET_TYPE_").next().unwrap();
            assert!(body.contains("nudge_tickers()"), "{arm}");
        }
    }

    /// F30: the phone's `desklink.lock` report says a failed lock, and only that;
    /// a command-shaped body is read as nothing.
    #[test]
    fn the_phones_lock_report_says_a_failed_lock_and_commands_nothing() {
        use crate::device_links::packet::{NetworkPacket, PACKET_TYPE_LOCK};
        let report = |key: &str, value: bool| {
            let mut packet = NetworkPacket::new(PACKET_TYPE_LOCK);
            packet.set(key, value);
            super::lock_report_notice(&packet, "Pixel")
        };
        assert_eq!(
            report("lockResult", false).as_deref(),
            Some("Could not lock Pixel: turn on DeskLink\u{2019}s accessibility service there")
        );
        assert_eq!(report("lockResult", true), None);
        assert_eq!(report("isLocked", false), None);
        assert_eq!(report("setLocked", true), None);
    }

    /// A phone that says why its lock failed gets that reason told, not the
    /// accessibility advice: Android 7 and 8 cannot lock from an app at all.
    #[test]
    fn a_lock_the_phone_cannot_do_says_it_needs_android_9() {
        use crate::device_links::packet::{NetworkPacket, PACKET_TYPE_LOCK};
        let failed = |why: &str| {
            let mut packet = NetworkPacket::new(PACKET_TYPE_LOCK);
            packet.set("lockResult", false);
            packet.set("lockFailed", why);
            super::lock_report_notice(&packet, "Pixel")
        };
        assert_eq!(
            failed("unsupported").as_deref(),
            Some("Could not lock Pixel: locking it from here needs Android 9 or newer")
        );
        assert_eq!(
            failed("accessibility").as_deref(),
            Some("Could not lock Pixel: turn on DeskLink\u{2019}s accessibility service there")
        );
        assert_eq!(
            failed("something-new").as_deref(),
            Some("Could not lock Pixel: turn on DeskLink\u{2019}s accessibility service there")
        );
    }

    /// A flood of lock queries from one phone shares one answer in flight; a
    /// lock command that arrives meanwhile gets a settled round of its own.
    #[test]
    fn lock_queries_share_one_answer_per_phone() {
        let mut answers = std::collections::HashMap::new();
        assert!(
            super::ask_lock_answer(&mut answers, "p", false),
            "the first starts it"
        );
        for _ in 0..1000 {
            assert!(!super::ask_lock_answer(&mut answers, "p", false));
        }
        assert!(
            super::ask_lock_answer(&mut answers, "q", false),
            "another phone"
        );
        assert_eq!(super::take_lock_command(&mut answers, "p"), Some(false));
        assert!(
            !super::ask_lock_answer(&mut answers, "p", true),
            "a command joins"
        );
        assert!(
            !super::finish_lock_answer(&mut answers, "p"),
            "and is settled again"
        );
        assert_eq!(super::take_lock_command(&mut answers, "p"), Some(true));
        assert!(super::finish_lock_answer(&mut answers, "p"));
        assert!(
            super::ask_lock_answer(&mut answers, "p", false),
            "a later query starts anew"
        );
    }

    /// Three web links in ten seconds open; more are held for the person, one
    /// list per phone, and open again once the window has passed.
    #[test]
    fn a_phone_opens_three_links_in_ten_seconds_and_the_rest_wait() {
        let mut gate = super::LinkGate::default();
        let t0 = std::time::Instant::now();
        let at = |s: u64| t0 + std::time::Duration::from_secs(s);
        for n in 0..3 {
            assert_eq!(
                gate.admit("p", "Pixel", &format!("https://a/{n}"), at(0)),
                None
            );
        }
        assert_eq!(gate.admit("p", "Pixel", "https://a/3", at(1)), Some(1));
        assert_eq!(gate.admit("p", "Pixel", "https://a/4", at(2)), Some(2));
        assert_eq!(
            gate.admit("q", "Tab", "https://b/0", at(2)),
            None,
            "another phone"
        );
        assert_eq!(gate.admit("p", "Pixel", "https://a/5", at(10)), None);
        assert_eq!(gate.held["p"].1, ["https://a/3", "https://a/4"]);
        for n in 0..50 {
            gate.admit("p", "Pixel", &format!("https://c/{n}"), at(10));
        }
        assert_eq!(gate.held["p"].1.len(), super::HELD_LINKS_MAX);

        // The notification's Open action (on the session bus) opens only a
        // link that phone sent and that is still held, once.
        let phone = format!("held-{}", uuid::Uuid::new_v4().simple());
        for n in 0..4 {
            super::LINKS
                .lock()
                .unwrap()
                .admit(&phone, "Pixel", &format!("https://h/{n}"), at(0));
        }
        assert!(!super::take_held_link(&phone, "https://evil.example/"));
        assert!(!super::take_held_link("another", "https://h/3"));
        assert!(super::take_held_link(&phone, "https://h/3"));
        assert!(!super::take_held_link(&phone, "https://h/3"), "once");
        assert!(super::held_links(&phone).is_none(), "none left");
        super::LINKS
            .lock()
            .unwrap()
            .admit(&phone, "Pixel", "https://h/9", at(0));
        crate::device_links::peers::forget_peer(&phone);
        assert!(
            !super::take_held_link(&phone, "https://h/9"),
            "unpaired: gone"
        );
    }

    #[test]
    fn only_web_links_open_without_asking_and_the_rest_ask_first() {
        for url in ["https://example.com/a", "HTTP://x.org", "http:rel"] {
            assert!(super::opens_silently(url), "{url}");
        }
        for url in [
            "mailto:a@b.c?attach=/etc/passwd",
            "sms:555",
            "geo:1,2",
            "tel:+1555",
            "file:///x",
            "no-scheme",
        ] {
            assert!(!super::opens_silently(url), "{url}");
        }
        // A mail link is a question, not an open.
        let events = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        assert!(super::open_link_from_phone("p", "mailto:a@b.c", "Pixel", &events).is_ok());
        match events.lock().unwrap().as_slice() {
            [crate::device_links::daemon::DaemonEvent::LinkRequest { phone, url }] => {
                assert_eq!((phone.as_str(), url.as_str()), ("Pixel", "mailto:a@b.c"));
            }
            other => panic!("{other:?}"),
        }
        // A refused kind is an error and asks nothing.
        let events = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        assert!(super::open_link_from_phone("p", "file:///etc/passwd", "Pixel", &events).is_err());
        assert!(events.lock().unwrap().is_empty());
    }

    #[test]
    fn asked_links_share_the_window_and_refusals_notice_once() {
        let events = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        for n in 0..10 {
            assert!(
                super::open_link_from_phone("flood", &format!("tel:{n}"), "Pixel", &events).is_ok()
            );
        }
        assert_eq!(events.lock().unwrap().len(), super::LINKS_PER_WINDOW);
        let t0 = std::time::Instant::now();
        let at = |s: u64| t0 + std::time::Duration::from_secs(s);
        let mut gate = super::LinkGate::default();
        assert!(gate.notice_due("p", at(0)));
        assert!(!gate.notice_due("p", at(1)));
        assert!(gate.notice_due("p", at(11)));
    }

    #[test]
    fn only_web_mail_phone_and_map_links_open_from_a_phone() {
        for url in [
            "https://example.com/a?b",
            "HTTP://x.org",
            "mailto:a@b.c",
            "tel:+15550100",
            "geo:1,2",
            "sms:555",
        ] {
            assert!(super::openable_link(url), "{url}");
        }
        for url in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "steam://run/1",
            "no-scheme",
            "https://a\nb",
        ] {
            assert!(!super::openable_link(url), "{url}");
        }
    }

    #[test]
    fn a_request_to_unlock_is_refused() {
        let mut packet = crate::device_links::packet::NetworkPacket::new(
            crate::device_links::packet::PACKET_TYPE_LOCK_REQUEST,
        );
        packet.set("setLocked", false);
        assert_eq!(super::apply_lock_request(&packet), None);
    }

    #[test]
    fn find_device_notifies_even_with_no_sound_player() {
        let events = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut tried = Vec::new();
        super::find_device_received(&events, "phone", "Pixel", |program, _| {
            tried.push(program.to_string());
            Err(std::io::ErrorKind::NotFound.into())
        });
        assert!(matches!(
            events.lock().unwrap().as_slice(),
            [super::DaemonEvent::FindPhoneReceived { device_id, device_name }]
                if device_id == "phone" && device_name == "Pixel"
        ));
        // Windows rings by itself.
        if cfg!(target_os = "linux") {
            assert_eq!(tried.first().map(String::as_str), Some("canberra-gtk-play"));
        }
        crate::platform::Platform::current().notifier.hush();
    }

    /// A paired peer must never be able to drive this machine's keyboard or
    /// pointer over the LAN bootstrap link. Input is permitted only on the
    /// authenticated WebRTC path, behind a portal lease the local user approved.
    ///
    /// The LAN arm used to inject input directly. This pins its absence: the
    /// input-synthesis crate may not be a dependency, and no code line in the
    /// LAN dispatcher may mention it.
    #[test]
    fn the_lan_path_has_no_input_injector() {
        let injector = concat!("en", "igo");

        let manifest = include_str!("../../../Cargo.toml");
        assert!(
            !manifest.contains(injector),
            "the input injector crate must not be a dependency"
        );

        let source = include_str!("packet_handler.rs");
        let offending: Vec<&str> = source
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .filter(|line| line.contains(injector))
            .filter(|line| !line.contains("concat!"))
            .collect();
        assert!(
            offending.is_empty(),
            "LAN input injector is back: {offending:?}"
        );
    }
}
