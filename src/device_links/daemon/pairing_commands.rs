//! The pairing commands, off `DaemonWorker`.
//!
//! `DaemonWorker` owns real TCP and UDP listeners and spawns threads in its
//! constructor, so nothing that hangs off it can be exercised without a
//! network. That is why pair, accept, reject and unpair had no test coverage at
//! all. They only ever needed four `Arc`s, so they take four `Arc`s, and the
//! worker becomes one caller among two — the other being the two-peer harness.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::state::{mark_error, push_error, update_pair_state};
use crate::device_links::config::Config;
use crate::device_links::core::{DeviceManager, SessionBinding};
use crate::device_links::device::{DeviceStatus, DeviceView};
use crate::device_links::packet::{NetworkPacket, PACKET_TYPE_PAIR};
use crate::device_links::pairing::{PairState, PairingHandler};

/// Abandons every negotiation whose deadline has passed, **telling the peer**.
///
/// The notice is the point. Before it, `expire_if_due` flipped this side's
/// state and said nothing, so the two ends could only stay in step by ordering
/// their timeouts — the asking side had to outlive the asked side, enforced by
/// a compile-time assert on two different constants. Sending `pair:false` on
/// expiry is what upstream does, and it lets both sides use the same limit.
///
/// Shared by the daemon's 1 Hz reconciler and the two-peer harness, so the
/// tested path and the shipped path are the same code.
pub(crate) fn expire_pairings(
    sessions: &Arc<DeviceManager>,
    devices: &Arc<Mutex<HashMap<String, DeviceView>>>,
    now_secs: i64,
) -> Vec<String> {
    let expired = sessions.expire_pairing(now_secs);
    for device_id in &expired {
        debug_log!("[Daemon] Pairing request for {device_id} timed out");
        if let Some(binding) = sessions.current_binding(device_id) {
            let mut packet = NetworkPacket::new(PACKET_TYPE_PAIR);
            packet.set("pair", false);
            // Best effort: if it cannot be delivered the peer is gone, and its
            // own deadline will abandon the negotiation anyway.
            let _ = binding.link.send_packet(&packet);
        }
        update_pair_state(devices, device_id, PairState::NotPaired, None);
    }
    expired
}

/// Whether a failed pairing command is worth putting in front of the user.
///
/// Deliberately **narrower** than
/// [`should_surface_send_error`](crate::device_links::transport::should_surface_send_error).
/// That predicate is tuned for the clipboard poller, which fires once a second
/// and must stay quiet about a link that is merely being replaced — so it also
/// swallows "Device is not connected", which for a button the user has just
/// pressed is the single most useful thing you can tell them. Reusing it here
/// would trade banner spam for a button that appears to do nothing.
///
/// Suppressed instead: only the states that resolve themselves on the next
/// tick, and that the device row already reports through its status.
fn worth_showing_the_user(error: &str) -> bool {
    !error.contains("replaced by a newer session generation")
        && !error.contains("Stale DeskLink session")
        && !error.contains("Session link is closed")
        && !error.contains("Session link has no network stream")
}

/// Records a pairing failure against the device, and in the error banner only
/// if the user can do anything about it.
fn report(
    devices: &Arc<Mutex<HashMap<String, DeviceView>>>,
    errors: &Arc<Mutex<Vec<String>>>,
    device_id: &str,
    error: String,
) {
    if !worth_showing_the_user(&error) {
        eprintln!("[Daemon] Pairing command for {device_id} hit a transient state: {error}");
        return;
    }
    mark_error(devices, device_id, error.clone());
    push_error(errors, error);
}

pub(crate) struct PairingContext {
    pub(crate) sessions: Arc<DeviceManager>,
    pub(crate) devices: Arc<Mutex<HashMap<String, DeviceView>>>,
    pub(crate) config: Arc<Mutex<Config>>,
    pub(crate) errors: Arc<Mutex<Vec<String>>>,
    pub(crate) events: Arc<Mutex<Vec<super::handle::DaemonEvent>>>,
}

/// How long "Pair" waits for a device whose link just closed: a beacon goes
/// out at once, and the device answers it within a second or two.
const PAIR_LINK_WAIT: std::time::Duration = std::time::Duration::from_secs(8);

impl PairingContext {
    /// "Pair" on a nearby device. A link that is not paired is closed now and
    /// then, and Pair pressed in the gap waits for the next one, off the
    /// command thread, instead of failing with "not connected".
    pub(crate) fn request_pair(self, device_id: &str) {
        static WAITING: Mutex<Vec<String>> = Mutex::new(Vec::new());
        let waiting = || WAITING.lock().unwrap_or_else(|e| e.into_inner());
        if self.sessions.has_live_bootstrap_link(device_id) {
            return self.send_pair_request(device_id);
        }
        {
            let mut ids = waiting();
            if ids.iter().any(|id| id == device_id) {
                return;
            }
            ids.push(device_id.to_string());
        }
        super::discovery::beacon_again();
        // Said at once: the button itself shows nothing until the request is out.
        let name = self
            .devices
            .lock()
            .ok()
            .and_then(|devices| devices.get(device_id).map(|device| device.name.clone()))
            .unwrap_or_else(|| "the device".to_string());
        if let Ok(mut events) = self.events.lock() {
            events.push(super::handle::DaemonEvent::DeskNotice {
                message: format!("Looking for {name}…"),
            });
        }
        super::state::wake_ui();
        let id = device_id.to_string();
        std::thread::spawn(move || {
            let until = std::time::Instant::now() + PAIR_LINK_WAIT;
            while !self.sessions.has_live_bootstrap_link(&id) && std::time::Instant::now() < until {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            waiting().retain(|other| *other != id);
            if self.sessions.has_live_bootstrap_link(&id) {
                // The phone reads its new link a moment before anything there listens:
                // a request in that moment is lost without a word.
                std::thread::sleep(std::time::Duration::from_millis(250));
                return self.send_pair_request(&id);
            }
            report(
                &self.devices,
                &self.errors,
                &id,
                format!("{name} did not answer. Open DeskLink on it, on the same network, then press Pair again."),
            );
            super::state::wake_ui();
        });
    }

    pub(crate) fn send_pair_request(&self, device_id: &str) {
        // It asks already: its request and code are on this device's page.
        // Pair here is no answer to them.
        let asking = self.devices.lock().is_ok_and(|devices| {
            devices
                .get(device_id)
                .is_some_and(|d| d.status == DeviceStatus::PairRequestedByPeer)
        });
        if asking {
            return super::state::wake_ui();
        }
        let result = self.transition(device_id, |pairing| pairing.request_packet());
        let Some((binding, _, _, state)) = self.finish(device_id, result) else {
            return;
        };
        // An earlier try's failure is not the outcome of this one.
        super::state::clear_error(&self.devices, device_id);
        // The user started a pairing (and it was sent): an unpair this desk
        // still owed the device must not decline it on a link flap right
        // after "Pair".
        clear_owed_not_paired(device_id);
        let key = self
            .sessions
            .with_session(&binding, |session| {
                binding.link.verification_key(&session.pairing)
            })
            .unwrap_or_default();
        update_pair_state(&self.devices, device_id, state, key);
    }

    /// The person at the asking side says the codes match: paired at once when
    /// the peer has accepted already, else when it does.
    fn confirm_pair(&self, device_id: &str, binding: &SessionBinding) {
        let confirmed = self
            .sessions
            .with_session(binding, |session| {
                let snapshot = session.pairing.clone();
                session.pairing.confirm().map(|state| (snapshot, state))
            })
            .map_err(|error| error.to_string())
            .and_then(|confirmed| confirmed);
        match confirmed {
            Ok((snapshot, state @ PairState::Paired)) => {
                self.complete_acceptance(device_id, binding, snapshot, state);
            }
            Ok(_) => {
                if let Ok(mut devices) = self.devices.lock() {
                    if let Some(device) = devices.get_mut(device_id) {
                        device.pair_confirmed = true;
                    }
                }
                super::state::wake_ui();
            }
            Err(error) => report(&self.devices, &self.errors, device_id, error),
        }
    }

    /// Every way a pairing by code is completed at this desk ends here
    /// (accepting a peer's request, and confirming the code of our own):
    /// persist trust, end any owed unpair, show Paired, and start the WebRTC
    /// negotiation, which the peer's own `pair` packet starts only in the
    /// orientation where this desk asked first. Whether trust was persisted.
    fn complete_acceptance(
        &self,
        device_id: &str,
        binding: &SessionBinding,
        snapshot: PairingHandler,
        state: PairState,
    ) -> bool {
        // Persisting trust can still fail. Revert rather than leave the
        // session `Paired` against an empty trust store (see `persist_trust`).
        if !self.persist_trust(device_id, binding, snapshot, state) {
            return false;
        }
        clear_owed_not_paired(device_id);
        super::discovery::remember_paired_link(device_id);
        crate::device_links::connection_log::record(
            device_id,
            crate::device_links::connection_log::ConnectionEvent::Paired,
        );
        update_pair_state(&self.devices, device_id, PairState::Paired, None);
        // As after a code (J8): the window goes to this device and says so.
        super::state::push_event(
            &self.events,
            super::handle::DaemonEvent::PairedByQr {
                device_id: device_id.to_string(),
                device_name: binding.link.info.name.clone(),
            },
        );
        super::handshake::begin_webrtc_after_accept(
            binding,
            &self.sessions,
            &self.config,
            &self.devices,
            &self.events,
        );
        true
    }

    pub(crate) fn accept_pair(&self, device_id: &str, shown_key: Option<&str>) {
        // The acceptance is for the key the user compared. The UI refreshes
        // once a second, so a link replaced in between would otherwise collect
        // an approval granted to a different certificate.
        if let Some(shown_key) = shown_key {
            let current = self
                .sessions
                .current_binding(device_id)
                .and_then(|binding| {
                    self.sessions
                        .with_session(&binding, |session| {
                            binding.link.verification_key(&session.pairing)
                        })
                        .ok()
                        .flatten()
                });
            if current.as_deref() != Some(shown_key) {
                report(
                    &self.devices,
                    &self.errors,
                    device_id,
                    if current.is_none() {
                        "This pairing request has ended. Press Pair to start again."
                    } else {
                        "The pairing key changed before it was accepted; compare the new key"
                    }
                    .to_string(),
                );
                return;
            }
        }
        if let Some(binding) = self.sessions.current_binding(device_id) {
            let asked = self
                .sessions
                .with_session(&binding, |session| session.pairing.state);
            if asked == Ok(PairState::Requested) {
                return self.confirm_pair(device_id, &binding);
            }
        }
        let result = self.transition(device_id, |pairing| pairing.accept_packet());
        let Some((binding, snapshot, _, state)) = self.finish(device_id, result) else {
            return;
        };
        // Persisting trust can still fail. Revert rather than leave the
        // session `Paired` against an empty trust store: the dispatcher
        // authorises features from the *session*, so that split admitted a
        // peer this device had not recorded as trusted, and every reconnect
        // then arrived with `initially_paired = false` while the live
        // session insisted otherwise.
        //
        // The peer, which did receive the acceptance, finds out the next
        // time it sends anything — `notify_peer_not_paired` answers it with
        // `pair:false`. That is the same self-healing path a missed unpair
        // uses, which is why no queue is needed here either.
        self.complete_acceptance(device_id, &binding, snapshot, state);
    }

    /// Advances the pairing state and builds its packet under the session
    /// lock, then sends it *outside* the lock. The lock is global — every
    /// reader, liveness tick and WebRTC worker takes it — and a TLS write can
    /// block for its full 10 s timeout, which froze all of them. A failed send
    /// reverts the state, unless something else moved it in the meantime.
    #[allow(clippy::type_complexity)]
    fn transition(
        &self,
        device_id: &str,
        build: impl FnOnce(&mut PairingHandler) -> Result<NetworkPacket, String>,
    ) -> Result<(SessionBinding, PairingHandler, NetworkPacket, PairState), String> {
        let binding = self
            .sessions
            .current_binding(device_id)
            .ok_or_else(|| "Device is not connected".to_string())?;
        let (snapshot, packet, state) = self
            .sessions
            .with_session(&binding, |session| {
                let snapshot = session.pairing.clone();
                let packet = build(&mut session.pairing)?;
                Ok::<_, String>((snapshot, packet, session.pairing.state))
            })
            .map_err(|error| error.to_string())??;
        if let Err(error) = binding.link.send_packet(&packet) {
            self.revert(&binding, snapshot, state);
            return Err(error);
        }
        Ok((binding, snapshot, packet, state))
    }

    #[allow(clippy::type_complexity)]
    fn finish(
        &self,
        device_id: &str,
        result: Result<(SessionBinding, PairingHandler, NetworkPacket, PairState), String>,
    ) -> Option<(SessionBinding, PairingHandler, NetworkPacket, PairState)> {
        result
            .map_err(|error| report(&self.devices, &self.errors, device_id, error))
            .ok()
    }

    /// Records trust for a session that reached `Paired`, reverting on failure.
    fn persist_trust(
        &self,
        device_id: &str,
        binding: &SessionBinding,
        snapshot: PairingHandler,
        state: PairState,
    ) -> bool {
        let trusted = self
            .config
            .lock()
            .map_err(|_| "Config lock poisoned".to_string())
            .and_then(|mut config| {
                config.trust_device(&binding.link.info, binding.link.certificate_pem.clone())
            });
        if let Err(error) = trusted {
            self.revert(binding, snapshot, state);
            report(&self.devices, &self.errors, device_id, error);
            return false;
        }
        true
    }

    fn revert(&self, binding: &SessionBinding, snapshot: PairingHandler, expected: PairState) {
        let _ = self.sessions.with_session(binding, |session| {
            if session.pairing.state == expected {
                session.pairing = snapshot;
            }
        });
    }

    /// Rejects a pairing request, and drops any persisted trust with it.
    ///
    /// `remove_trust` used to be `false` here, on the assumption that a device
    /// being *asked* about cannot already be trusted. It can: a peer that still
    /// trusts this side re-sends a pair request after its own state is lost, and
    /// `DaemonCommand::RejectPair` validates nothing before arriving. Rejecting
    /// then cleared the session but left the record on disk, so the device came
    /// back paired on the next reconnect and the user's "no" was silently
    /// undone. Reject and unpair now differ in wording, not in effect.
    pub(crate) fn reject_pair(&self, device_id: &str) {
        self.revoke_pairing(device_id, "Pairing request was rejected", true);
    }

    pub(crate) fn unpair(&self, device_id: &str) {
        self.revoke_pairing(device_id, "Device was unpaired", true);
    }

    fn revoke_pairing(&self, device_id: &str, reason: &str, remove_trust: bool) {
        if remove_trust {
            crate::device_links::connection_log::record_detail(
                device_id,
                crate::device_links::connection_log::ConnectionEvent::Unpaired,
                reason,
            );
        }
        // Terminals outlive the WebRTC peer, so closing the peer below would
        // leave the phone's attachments and write leases behind.
        crate::device_links::webrtc::terminal_bridge::revoke_device(device_id);
        // Nor may a screen stay open for a device that is no longer trusted.
        crate::device_links::webrtc::coordinator::drop_parked_share(device_id);
        if remove_trust {
            crate::device_links::webrtc::coordinator::forget_liveness(device_id);
        }
        // Offline: nothing to tell the peer, but the session must not keep
        // `Paired` for it to resume on reconnect.
        let offline = self.sessions.current_binding(device_id).is_none();
        if offline {
            if let Some(peer) = self.sessions.forget_pairing(device_id) {
                peer.close();
            }
        }
        let result = self
            .sessions
            .current_binding(device_id)
            .ok_or_else(|| "Device is not connected".to_string())
            .and_then(|binding| {
                let (packet, peer) = self
                    .sessions
                    .revoke_pairing(&binding, reason.to_string())
                    .map_err(|error| error.to_string())?;

                // The pairing packet remains bootstrap traffic.  The local
                // revocation is already committed even if this final packet
                // cannot be delivered, so a stale peer cannot survive.
                let send_result = binding.link.send_packet(&packet);
                if let Some(peer) = peer {
                    peer.close();
                }
                send_result
            });

        if remove_trust {
            if let Err(error) = self
                .config
                .lock()
                .map_err(|_| "Config lock poisoned".to_string())
                .and_then(|mut config| config.untrust_device(device_id))
            {
                report(&self.devices, &self.errors, device_id, error);
                return;
            }
        }

        update_pair_state(&self.devices, device_id, PairState::NotPaired, None);
        if remove_trust {
            // Every unpair forgets the same things (see `peers`).
            crate::device_links::peers::forget_peer(device_id);
        }
        // Unpairing a device that is not connected succeeded: it is told the
        // next time it reaches us. An unpaired device only heartbeats (which
        // the desk ignores on purpose), so it is owed the `pair:false` on its
        // next IDENTITY instead (F-QA2-4); a delivered one owes nothing.
        if remove_trust && (offline || result.is_err()) {
            owe_not_paired(device_id);
        }
        if let Err(error) = if offline { Ok(()) } else { result } {
            report(&self.devices, &self.errors, device_id, error);
        }
    }
}

/// Phones whose pairing in this run was confirmed by a proof: the QR code's
/// MAC, or the code both screens showed and the person accepted. Only these
/// may inherit what waited for the phone they replace.
fn proven_pairings() -> &'static Mutex<std::collections::HashSet<String>> {
    static PROVEN: std::sync::OnceLock<Mutex<std::collections::HashSet<String>>> =
        std::sync::OnceLock::new();
    PROVEN.get_or_init(Default::default)
}

pub(super) fn note_proven_pairing(device_id: &str) {
    if let Ok(mut proven) = proven_pairings().lock() {
        proven.insert(device_id.to_string());
    }
    clear_owed_not_paired(device_id);
    super::discovery::remember_paired_link(device_id);
}

/// How long, and how many times, an unpair that could not be delivered is
/// still answered (F-QA2-4). Bounded so a stranger who connects first with a
/// phone's id cannot make it permanent, nor consume it for the real phone in
/// one try.
pub(crate) const OWED_MAX_AGE: std::time::Duration = std::time::Duration::from_secs(600);
pub(crate) const OWED_MAX_ANSWERS: u8 = 3;
const OWED_MAX_DEVICES: usize = 16;

/// Devices this desk unpaired without being able to tell them (the link was
/// gone or the write failed), with when and how many times they were answered.
fn owed_not_paired() -> &'static Mutex<HashMap<String, (std::time::Instant, u8)>> {
    static OWED: std::sync::OnceLock<Mutex<HashMap<String, (std::time::Instant, u8)>>> =
        std::sync::OnceLock::new();
    OWED.get_or_init(Default::default)
}

/// Records that `device_id` was unpaired here and never heard it.
pub(crate) fn owe_not_paired(device_id: &str) {
    if let Ok(mut owed) = owed_not_paired().lock() {
        if owed.len() >= OWED_MAX_DEVICES && !owed.contains_key(device_id) {
            // The oldest makes room.
            if let Some(oldest) = owed
                .iter()
                .min_by_key(|(_, (at, _))| *at)
                .map(|(id, _)| id.clone())
            {
                owed.remove(&oldest);
            }
        }
        owed.insert(device_id.to_string(), (std::time::Instant::now(), 0));
    }
}

/// Whether `device_id` is owed a `pair:false` at `now` (counting this answer).
/// Asked on a new link's IDENTITY only, never on heartbeats, and only for a
/// device that is not paired.
pub(crate) fn take_owed_not_paired(device_id: &str, now: std::time::Instant) -> bool {
    let Ok(mut owed) = owed_not_paired().lock() else {
        return false;
    };
    let Some((at, answered)) = owed.get_mut(device_id) else {
        return false;
    };
    if now.saturating_duration_since(*at) >= OWED_MAX_AGE {
        owed.remove(device_id);
        return false;
    }
    *answered += 1;
    if *answered >= OWED_MAX_ANSWERS {
        owed.remove(device_id);
    }
    true
}

/// Memory only (lost when the desk restarts) and little more than
/// `notify_peer_not_paired` already tells a device that sends a feature.
/// A pairing (any way) ends the debt: the device is paired again.
pub(crate) fn clear_all_owed_not_paired() {
    if let Ok(mut owed) = owed_not_paired().lock() {
        owed.clear();
    }
}

pub(crate) fn clear_owed_not_paired(device_id: &str) {
    if let Ok(mut owed) = owed_not_paired().lock() {
        owed.remove(device_id);
    }
}

pub(crate) fn forget_proven(device_id: &str) {
    if let Ok(mut proven) = proven_pairings().lock() {
        proven.remove(device_id);
    }
}

fn pairing_was_proven(device_id: &str) -> bool {
    proven_pairings()
        .lock()
        .is_ok_and(|proven| proven.contains(device_id))
}

/// What becomes of the files that waited for the replaced phone: they move
/// to the new one only when its pairing was proven in this run (and the
/// person is told how many); else they are dropped, and the person is told.
fn carry_waiting_over(old_id: &str, new_id: &str, name: &str) -> Option<String> {
    let count = super::file_transfer::waiting_files(old_id).len();
    if count == 0 {
        return None;
    }
    if pairing_was_proven(new_id) {
        super::file_transfer::move_waiting(old_id, new_id);
        Some(format!(
            "{count} waiting file{} moved to {name}",
            if count == 1 { "" } else { "s" }
        ))
    } else {
        super::file_transfer::forget_waiting(old_id);
        Some(format!(
            "{count} file{} waiting for the replaced device {} dropped",
            if count == 1 { "" } else { "s" },
            if count == 1 { "was" } else { "were" }
        ))
    }
}

/// What to do with an older record that a new pairing of the same name and
/// type might replace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Replacement {
    /// Offline, and the same machine by a second signal: replaced.
    Replace,
    /// The older phone is connected right now: it is a different phone.
    KeepOnline,
    /// Offline, but nothing says it is the same machine: two phones of one
    /// model are both "realme 14 5G". Kept; the user can remove it.
    KeepTwin,
}

/// The decision, from facts only. `same_machine`: the old record was last
/// reached at the address the new phone paired from.
pub(super) fn replacement_verdict(old_is_live: bool, same_machine: bool) -> Replacement {
    if old_is_live {
        Replacement::KeepOnline
    } else if same_machine {
        Replacement::Replace
    } else {
        Replacement::KeepTwin
    }
}

/// Whether the old record's last known address (its card's, or the remembered
/// one) is the address the new phone is on.
pub(super) fn same_machine(
    old_card: Option<std::net::IpAddr>,
    old_remembered: Option<std::net::IpAddr>,
    new_card: Option<std::net::IpAddr>,
) -> bool {
    let Some(new_card) = new_card else {
        return false;
    };
    old_card == Some(new_card) || old_remembered == Some(new_card)
}

/// Whether `old` was itself connected within the last minute: no phone is
/// reset or reinstalled that fast, so another identity at its address is a
/// second copy of DeskLink on it (or a twin behind it), not its successor.
/// A real reinstall is recognised when the new identity next connects.
fn just_here(old: &DeviceView) -> bool {
    old.feature_transport_ready
        || old
            .last_seen
            .is_some_and(|at| crate::device_links::connection_log::now().saturating_sub(at) < 60)
}

/// The paired records that the unpaired identity `new`, which just proved its
/// own key at `at`, shows were reset or reinstalled: same name and kind,
/// another id, no live session, and last seen at exactly `at` (its card's
/// address or the one remembered across runs). Two phones of one model on
/// different addresses are never matched, and nothing is removed here.
pub(super) fn reinstalled_records(
    devices: &HashMap<String, DeviceView>,
    new: &crate::device_links::device_info::DeviceInfo,
    at: std::net::IpAddr,
    live: impl Fn(&str) -> bool,
    remembered: impl Fn(&str) -> Option<std::net::IpAddr>,
) -> Vec<String> {
    devices
        .values()
        .filter(|old| {
            old.trusted
                && old.id != new.id
                && old.name == new.name
                && crate::device_links::config::same_kind(&old.device_type, &new.device_type)
                && !live(&old.id)
                && !just_here(old)
                && same_machine(old.address.parse().ok(), remembered(&old.id), Some(at))
        })
        .map(|old| old.id.clone())
        .collect()
}

/// [`reinstalled_records`], applied: each such record says "reset or
/// reinstalled" (every surface) and is no longer redialled. Logged once per
/// record; any sign of its own identity clears it (`reconcile`, a beacon).
pub(crate) fn note_reinstalled(
    sessions: &Arc<DeviceManager>,
    devices: &Arc<Mutex<HashMap<String, DeviceView>>>,
    new: &crate::device_links::device_info::DeviceInfo,
    address: &str,
) {
    let Ok(at) = address.parse::<std::net::IpAddr>() else {
        return;
    };
    let Ok(mut devices) = devices.lock() else {
        return;
    };
    let gone = reinstalled_records(
        &devices,
        new,
        at,
        |id| sessions.current_binding(id).is_some(),
        super::discovery::persisted_ip,
    );
    let mut marked = false;
    for id in gone {
        if let Some(old) = devices.get_mut(&id) {
            if old.reinstalled_as.as_deref() != Some(new.id.as_str()) {
                eprintln!(
                    "[DeskLink] {} answers at {at} under a new identity: its old pairing ({}) was reset or reinstalled; not redialled",
                    old.name,
                    id.chars().take(8).collect::<String>()
                );
                old.reinstalled_as = Some(new.id.clone());
                marked = true;
            }
        }
    }
    drop(devices);
    if marked {
        super::state::wake_ui();
    }
}

/// A pairing succeeded for `candidate.new_id`; `candidate.old_id` has the same
/// name and type. Replaced only when its record has no live session and the
/// new phone is at its last known address; the user is told which pairing
/// was replaced. (The old record's identity is not kept: a phone that was
/// replaced by mistake is told `pair:false` when it next sends anything and
/// has to be paired again.)
/// How long a same-machine older record that still looks connected is judged
/// again before it is kept as a second phone.
const RECHECK_FOR: std::time::Duration = std::time::Duration::from_secs(180);

fn rechecks() -> &'static Mutex<HashMap<(String, String), std::time::Instant>> {
    static WAITING: std::sync::OnceLock<Mutex<HashMap<(String, String), std::time::Instant>>> =
        std::sync::OnceLock::new();
    WAITING.get_or_init(Default::default)
}

/// A device that was removed has no replacement left to wait for.
pub(crate) fn forget_rechecks(device_id: &str) {
    rechecks()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .retain(|(old, new), _| old != device_id && new != device_id);
}

pub(super) fn consider_replacement(
    sessions: &Arc<DeviceManager>,
    devices: &Arc<Mutex<HashMap<String, DeviceView>>>,
    config: &Arc<Mutex<crate::device_links::config::Config>>,
    events: &Arc<Mutex<Vec<super::DaemonEvent>>>,
    errors: &Arc<Mutex<Vec<String>>>,
    candidate: crate::device_links::config::ReplacementCandidate,
) -> bool {
    // Removed meanwhile (by the person, while it was being judged again):
    // there is nothing left to replace, and its notes stay where they are.
    let both = config.lock().is_ok_and(|config| {
        config.is_trusted(&candidate.old_id) && config.is_trusted(&candidate.new_id)
    });
    if !both {
        return false;
    }
    let address = |id: &str| {
        devices.lock().ok().and_then(|devices| {
            devices
                .get(id)
                .and_then(|device| device.address.parse().ok())
        })
    };
    let remembered = super::discovery::persisted_ip(&candidate.old_id);
    // Already shown to be this phone reinstalled: the new identity proved
    // itself at the old one's address while the old one was away.
    let marked = devices.lock().is_ok_and(|devices| {
        devices
            .get(&candidate.old_id)
            .and_then(|old| old.reinstalled_as.as_deref())
            == Some(candidate.new_id.as_str())
    });
    let same = marked
        || same_machine(
            address(&candidate.old_id),
            remembered,
            address(&candidate.new_id),
        );
    let verdict = replacement_verdict(sessions.current_binding(&candidate.old_id).is_some(), same);
    // The same machine that still looks connected is, most often, a phone
    // reinstalled and paired again before its old session timed out (up to
    // 35 s while dozing). Judged again every tick until that settles, for at
    // most RECHECK_FOR; a second phone of one model stays connected and is
    // then kept.
    let key = (candidate.old_id.clone(), candidate.new_id.clone());
    if verdict == Replacement::KeepOnline && same {
        let mut waiting = rechecks().lock().unwrap_or_else(|e| e.into_inner());
        let since = *waiting
            .entry(key.clone())
            .or_insert_with(std::time::Instant::now);
        if since.elapsed() < RECHECK_FOR {
            return true;
        }
    }
    rechecks()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&key);
    if verdict != Replacement::Replace {
        debug_log!(
            "[Pairing] kept the older pairing of {} next to the new one: {verdict:?}",
            candidate.name
        );
        return false;
    }
    let removed = config
        .lock()
        .map_err(|_| "Config lock poisoned".to_string())
        // The same phone paired again: Glide onto it moves to the new pairing
        // (a preference only; the phone's own allow is still needed), in the
        // one save that drops the old record.
        .and_then(|mut config| {
            config.untrust_device_for(&candidate.old_id, Some(&candidate.new_id))
        });
    if let Err(error) = removed {
        super::state::push_error(errors, error);
        return false;
    }
    // Files that waited for the old phone: carried over only on a proven
    // pairing, and the person is told either way.
    if let Some(told) = carry_waiting_over(&candidate.old_id, &candidate.new_id, &candidate.name) {
        super::state::push_error(errors, told);
    }
    forget_replaced(sessions, devices, &candidate.old_id);
    // Its notebook is the reinstalled phone's: kept, under the new pairing.
    crate::device_links::notes::adopt_notebook(&candidate.old_id, &candidate.new_id);
    super::state::push_event(
        events,
        super::DaemonEvent::PairingReplaced {
            name: candidate.name,
        },
    );
    false
}

pub(super) fn forget_replaced(
    sessions: &Arc<DeviceManager>,
    devices: &Arc<Mutex<HashMap<String, DeviceView>>>,
    device_id: &str,
) {
    if let Some(binding) = sessions.current_binding(device_id) {
        if let Ok((packet, peer)) =
            sessions.revoke_pairing(&binding, "Replaced by a newer pairing".to_string())
        {
            // Told, not just cut off: this `pair:false` was discarded.
            let _ = binding.link.send_packet(&packet);
            if let Some(peer) = peer {
                peer.close();
            }
        }
        binding.link.close();
    } else if let Some(peer) = sessions.forget_pairing(device_id) {
        peer.close();
    }
    if let Ok(mut devices) = devices.lock() {
        devices.remove(device_id);
    }
    crate::device_links::peers::forget_peer(device_id);
}

#[cfg(test)]
mod carry_over_tests {
    use super::*;

    fn waiting(old: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("desklink-carry-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("f.txt");
        std::fs::write(&file, "x").unwrap();
        super::super::file_transfer::wait_for_phone_for_tests(old, "Old", file.clone());
        file
    }

    /// Files that waited for a replaced phone follow only a proven pairing.
    #[test]
    fn waiting_files_follow_a_proven_replacement_and_are_dropped_otherwise() {
        let file = waiting("carry-old-1");
        let told = carry_waiting_over("carry-old-1", "carry-new-unproven", "Pixel").unwrap();
        assert!(told.contains("dropped"), "{told}");
        assert!(super::super::file_transfer::waiting_files("carry-old-1").is_empty());
        assert!(super::super::file_transfer::waiting_files("carry-new-unproven").is_empty());

        let file2 = waiting("carry-old-2");
        note_proven_pairing("carry-new-proven");
        let told = carry_waiting_over("carry-old-2", "carry-new-proven", "Pixel").unwrap();
        assert_eq!(told, "1 waiting file moved to Pixel");
        assert_eq!(
            super::super::file_transfer::waiting_files("carry-new-proven"),
            vec![file2]
        );
        super::super::file_transfer::forget_waiting("carry-new-proven");
        assert!(
            carry_waiting_over("carry-old-3", "x", "y").is_none(),
            "nothing waiting: nothing said"
        );
        let _ = file;
    }
}

#[cfg(test)]
mod replaced_tests {
    use super::*;
    use crate::device_links::core::SessionLink;

    fn info(id: &str, name: &str) -> crate::device_links::device_info::DeviceInfo {
        crate::device_links::device_info::DeviceInfo {
            id: id.into(),
            name: name.into(),
            device_type: "phone".into(),
            protocol_version: 9,
            incoming_capabilities: Vec::new(),
            outgoing_capabilities: Vec::new(),
            caps: Vec::new(),
            instance_id: None,
            app_version: None,
        }
    }

    struct Replacing {
        sessions: Arc<DeviceManager>,
        devices: Arc<Mutex<HashMap<String, DeviceView>>>,
        config: Arc<Mutex<crate::device_links::config::Config>>,
        events: Arc<Mutex<Vec<super::super::DaemonEvent>>>,
        errors: Arc<Mutex<Vec<String>>>,
        dir: std::path::PathBuf,
    }

    impl Drop for Replacing {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    /// Two paired records of one name: `old` at `old_address`, `new` just
    /// paired at `new_address`.
    fn replacing(old_address: &str, new_address: &str) -> Replacing {
        let dir = std::env::temp_dir().join(format!("desklink-c-{}", uuid::Uuid::new_v4()));
        let mut config = crate::device_links::config::Config::load_from_dir(dir.clone()).unwrap();
        config
            .trust_device(&info("old-phone", "realme 14 5G"), "cert-old".into())
            .unwrap();
        config
            .trust_device(&info("new-phone", "realme 14 5G"), "cert-new".into())
            .unwrap();
        let devices: Arc<Mutex<HashMap<String, DeviceView>>> = Arc::default();
        for (id, address) in [("old-phone", old_address), ("new-phone", new_address)] {
            devices.lock().unwrap().insert(
                id.into(),
                DeviceView::from_info(&info(id, "realme 14 5G"), address.into(), true),
            );
        }
        Replacing {
            sessions: Arc::new(DeviceManager::new()),
            devices,
            config: Arc::new(Mutex::new(config)),
            events: Arc::default(),
            errors: Arc::default(),
            dir,
        }
    }

    fn candidate() -> crate::device_links::config::ReplacementCandidate {
        crate::device_links::config::ReplacementCandidate {
            old_id: "old-phone".into(),
            new_id: "new-phone".into(),
            name: "realme 14 5G".into(),
        }
    }

    fn run(setup: &Replacing) {
        consider_replacement(
            &setup.sessions,
            &setup.devices,
            &setup.config,
            &setup.events,
            &setup.errors,
            candidate(),
        );
    }

    fn card(id: &str, kind: &str, address: &str) -> DeviceView {
        let mut info = info(id, "Pad 7");
        info.device_type = kind.into();
        DeviceView::from_info(&info, address.into(), true)
    }

    fn marked(cards: &[DeviceView], new_kind: &str, at: &str, live: &[&str]) -> Vec<String> {
        let devices: HashMap<String, DeviceView> = cards
            .iter()
            .map(|card| (card.id.clone(), card.clone()))
            .collect();
        let mut new = info("new-pad", "Pad 7");
        new.device_type = new_kind.into();
        let mut found = reinstalled_records(
            &devices,
            &new,
            at.parse().unwrap(),
            |id| live.contains(&id),
            |_| None,
        );
        found.sort();
        found
    }

    /// Uninstalled, then reinstalled: the new identity proves itself at the
    /// old one's address while the old one is away: the old one was reset or
    /// reinstalled. A twin elsewhere, a live phone or a computer never is.
    #[test]
    fn a_new_identity_at_an_away_phones_address_marks_it_reinstalled() {
        let old = card("old-pad", "tablet", "192.168.1.11");
        let twin = card("twin-pad", "tablet", "192.168.1.40");
        assert_eq!(
            marked(&[old.clone(), twin.clone()], "tablet", "192.168.1.11", &[]),
            ["old-pad"]
        );
        // Announced as a phone (the floating-window bug): the same kind.
        assert_eq!(
            marked(std::slice::from_ref(&old), "phone", "192.168.1.11", &[]),
            ["old-pad"]
        );
        assert!(marked(
            std::slice::from_ref(&old),
            "tablet",
            "192.168.1.11",
            &["old-pad"]
        )
        .is_empty());
        assert!(marked(&[twin], "tablet", "192.168.1.11", &[]).is_empty());
        // Two copies of DeskLink on one tablet: the paired one dropped for a
        // moment while the other answered. It said "Reset or reinstalled".
        let mut dropped = old.clone();
        dropped.last_seen = Some(crate::device_links::connection_log::now());
        assert!(marked(&[dropped.clone()], "tablet", "192.168.1.11", &[]).is_empty());
        dropped.last_seen = dropped.last_seen.map(|at| at - 61);
        assert_eq!(
            marked(&[dropped], "tablet", "192.168.1.11", &[]),
            ["old-pad"]
        );
        let mut unpaired = old.clone();
        unpaired.trusted = false;
        assert!(marked(&[unpaired], "tablet", "192.168.1.11", &[]).is_empty());
        let laptop = card("old-laptop", "laptop", "192.168.1.11");
        assert!(marked(&[laptop], "laptop", "192.168.1.11", &[]).is_empty());
    }

    /// A record marked reset or reinstalled by the new identity is replaced
    /// when that identity pairs, even from another address (DHCP moved it).
    #[test]
    fn a_record_marked_reinstalled_is_replaced_by_the_new_pairing() {
        let setup = replacing("10.5.0.7", "10.5.0.99");
        setup
            .devices
            .lock()
            .unwrap()
            .get_mut("old-phone")
            .unwrap()
            .reinstalled_as = Some("new-phone".into());
        run(&setup);
        assert!(!setup.config.lock().unwrap().is_trusted("old-phone"));
        assert_eq!(setup.devices.lock().unwrap().len(), 1, "exactly one entry");
        assert_eq!(setup.events.lock().unwrap().len(), 1, "told once");
    }

    /// Review finding C: an offline twin at the same address is the same
    /// phone reinstalled: replaced, and the user is told.
    #[test]
    fn an_offline_record_at_the_same_address_is_replaced_and_announced() {
        let setup = replacing("10.5.0.7", "10.5.0.7");
        run(&setup);
        let config = setup.config.lock().unwrap();
        assert!(!config.is_trusted("old-phone") && config.is_trusted("new-phone"));
        assert!(setup.devices.lock().unwrap().get("old-phone").is_none());
        assert!(matches!(
            setup.events.lock().unwrap().as_slice(),
            [super::super::DaemonEvent::PairingReplaced { name }] if name == "realme 14 5G"
        ));
    }

    /// Glide onto a replaced pairing moves to the new one (the preference
    /// only); a kept twin does not move it; a setting for some other phone is
    /// untouched; a plain unpair still clears it.
    #[test]
    fn glide_follows_a_replaced_pairing() {
        let setup = replacing("10.5.0.7", "10.5.0.7");
        let edge = crate::device_links::glide::Edge::Left;
        setup
            .config
            .lock()
            .unwrap()
            .update_settings(|settings| {
                settings.glide = Some(crate::device_links::glide::GlideSetting {
                    device: "old-phone".into(),
                    edge,
                })
            })
            .unwrap();
        run(&setup);
        let glide = setup.config.lock().unwrap().app_settings_for_tests().glide;
        assert_eq!(
            glide.map(|g| (g.device, g.edge)),
            Some(("new-phone".to_string(), edge))
        );
    }

    fn set_glide(setup: &Replacing, device: &str) {
        setup
            .config
            .lock()
            .unwrap()
            .update_settings(|settings| {
                settings.glide = Some(crate::device_links::glide::GlideSetting {
                    device: device.into(),
                    edge: crate::device_links::glide::Edge::Top,
                })
            })
            .unwrap();
    }

    fn glide_device(setup: &Replacing) -> Option<String> {
        setup
            .config
            .lock()
            .unwrap()
            .app_settings_for_tests()
            .glide
            .map(|g| g.device)
    }

    #[test]
    fn a_kept_twin_does_not_take_glide_and_another_phones_setting_is_untouched() {
        let twin = replacing("10.5.0.7", "10.5.0.99");
        set_glide(&twin, "old-phone");
        run(&twin);
        assert_eq!(glide_device(&twin).as_deref(), Some("old-phone"));
        let other = replacing("10.5.0.7", "10.5.0.7");
        set_glide(&other, "some-other-phone");
        run(&other);
        assert_eq!(glide_device(&other).as_deref(), Some("some-other-phone"));
    }

    #[test]
    fn a_plain_unpair_still_clears_glide() {
        let setup = replacing("10.5.0.7", "10.5.0.7");
        set_glide(&setup, "old-phone");
        setup
            .config
            .lock()
            .unwrap()
            .untrust_device("old-phone")
            .unwrap();
        assert_eq!(glide_device(&setup), None);
    }

    /// Review finding C: two phones of one model must not delete each other.
    #[test]
    fn an_offline_twin_elsewhere_is_kept() {
        let setup = replacing("10.5.0.7", "10.5.0.99");
        run(&setup);
        let config = setup.config.lock().unwrap();
        assert!(config.is_trusted("old-phone") && config.is_trusted("new-phone"));
        assert!(setup.events.lock().unwrap().is_empty(), "nothing replaced");
    }

    /// Review finding C: a record with a live session is never replaced, even
    /// at the same address.
    #[test]
    fn a_reinstalled_phone_whose_old_session_is_still_winding_down_is_replaced_once_it_ends() {
        let setup = replacing("10.5.0.7", "10.5.0.7");
        setup
            .sessions
            .register_link(
                "old-phone".into(),
                crate::device_links::core::SessionLink::test_placeholder("old-phone"),
                true,
            )
            .unwrap();
        // Paired again before the old session timed out: judged again, not kept.
        assert!(consider_replacement(
            &setup.sessions,
            &setup.devices,
            &setup.config,
            &setup.events,
            &setup.errors,
            candidate(),
        ));
        assert!(setup.config.lock().unwrap().is_trusted("old-phone"));
        // The uninstalled app's old session finally times out.
        setup.sessions.terminate_all();
        assert!(setup.sessions.current_binding("old-phone").is_none());
        assert!(!consider_replacement(
            &setup.sessions,
            &setup.devices,
            &setup.config,
            &setup.events,
            &setup.errors,
            candidate(),
        ));
        assert!(!setup.config.lock().unwrap().is_trusted("old-phone"));
    }

    #[test]
    fn a_record_removed_while_it_is_judged_again_is_left_alone() {
        let setup = replacing("10.5.0.7", "10.5.0.7");
        setup
            .config
            .lock()
            .unwrap()
            .untrust_device_for("old-phone", None)
            .unwrap();
        run(&setup);
        assert!(setup.events.lock().unwrap().is_empty());
        assert!(setup.config.lock().unwrap().is_trusted("new-phone"));
    }

    #[test]
    fn a_connected_twin_at_another_address_is_not_judged_again() {
        let setup = replacing("10.5.0.7", "10.5.0.9");
        setup
            .sessions
            .register_link(
                "old-phone".into(),
                crate::device_links::core::SessionLink::test_placeholder("old-phone"),
                true,
            )
            .unwrap();
        assert!(!consider_replacement(
            &setup.sessions,
            &setup.devices,
            &setup.config,
            &setup.events,
            &setup.errors,
            candidate(),
        ));
    }

    #[test]
    fn a_connected_record_is_never_replaced() {
        let setup = replacing("10.5.0.7", "10.5.0.7");
        setup
            .sessions
            .register_link(
                "old-phone".into(),
                crate::device_links::core::SessionLink::test_placeholder("old-phone"),
                true,
            )
            .unwrap();
        run(&setup);
        assert!(setup.config.lock().unwrap().is_trusted("old-phone"));
        assert!(setup.events.lock().unwrap().is_empty());
    }

    #[test]
    fn the_replacement_verdict_needs_offline_and_the_same_machine() {
        assert_eq!(replacement_verdict(true, true), Replacement::KeepOnline);
        assert_eq!(replacement_verdict(false, false), Replacement::KeepTwin);
        assert_eq!(replacement_verdict(false, true), Replacement::Replace);
        let ip = |text: &str| text.parse().ok();
        assert!(same_machine(ip("10.0.0.1"), None, ip("10.0.0.1")));
        assert!(same_machine(None, ip("10.0.0.1"), ip("10.0.0.1")));
        assert!(!same_machine(
            ip("10.0.0.2"),
            ip("10.0.0.3"),
            ip("10.0.0.1")
        ));
        assert!(!same_machine(None, None, None));
        assert!(!same_machine(ip("10.0.0.1"), None, None));
    }

    /// A phone that paired again under a new id left a ghost: its session,
    /// card, addresses and remembered revs all go, so nothing redials it.
    #[test]
    fn a_replaced_pairing_leaves_no_session_card_address_or_revs_behind() {
        let sessions = Arc::new(DeviceManager::new());
        let ghost = "ghost-phone";
        let binding = sessions
            .register_link(
                ghost.to_string(),
                SessionLink::test_placeholder(ghost),
                true,
            )
            .unwrap()
            .binding;
        let info = crate::device_links::device_info::DeviceInfo {
            id: ghost.into(),
            name: "Pixel 9".into(),
            device_type: "phone".into(),
            protocol_version: 9,
            incoming_capabilities: Vec::new(),
            outgoing_capabilities: Vec::new(),
            caps: Vec::new(),
            instance_id: None,
            app_version: None,
        };
        let devices: Arc<Mutex<HashMap<String, DeviceView>>> = Arc::default();
        devices.lock().unwrap().insert(
            ghost.into(),
            DeviceView::from_info(&info, "10.0.0.9".into(), true),
        );
        let ip: std::net::IpAddr = "10.0.0.9".parse().unwrap();
        super::super::discovery::note_address(ghost, ip);
        let mut rev = crate::device_links::packet::NetworkPacket::new("desklink.settings");
        rev.set("rev", "r1");
        crate::device_links::sync::note_received(ghost, Some("p"), "contacts", &rev);
        assert!(!binding.link.is_closed());

        forget_replaced(&sessions, &devices, ghost);

        assert!(binding.link.is_closed(), "its link is closed");
        assert!(
            devices.lock().unwrap().get(ghost).is_none(),
            "its card is gone"
        );
        assert!(
            super::super::discovery::addresses()
                .lock()
                .unwrap()
                .due(ghost, std::time::Instant::now())
                .is_empty(),
            "nothing dials it"
        );
        assert!(crate::device_links::sync::theirs(ghost).is_none());
        let held = crate::device_links::sync::have_packet(ghost, Some("p"));
        assert!(crate::device_links::sync::parse_have(&held)
            .unwrap()
            .have
            .is_empty());
    }
}
