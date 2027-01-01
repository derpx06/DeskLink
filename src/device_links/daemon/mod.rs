use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::thread;

use super::config::Config;
use super::core::DeviceManager;
use super::device::DeviceView;

/// Wall-clock seconds, for the pairing deadline comparison.
fn unix_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or_default()
}

/// Probe a bootstrap link that has been silent this long.
///
/// Only silence is probed, so an active link never sends one of these.
/// How long a link that is not paired, and not pairing, may stay open. "Pair"
/// on a nearby device needs the link, so one minute made the device drop out
/// again and again. Shorter than the phone's own 5 minutes
/// (`UNPAIRED_LINK_LIFETIME_MILLIS`) by more than a pairing takes: the phone
/// ends its side even while someone is reading the code. How many there may be
/// is bounded in `validation.rs`.
pub(super) const UNPAIRED_LINK_MAX: std::time::Duration = std::time::Duration::from_secs(4 * 60);
/// How long a stranger's session lingers once its link is gone.
const STALE_SESSION_MAX: std::time::Duration = std::time::Duration::from_secs(300);
pub(crate) const HEARTBEAT_IDLE: std::time::Duration = std::time::Duration::from_secs(10);

/// The same over a relay link of a phone whose data channel is healthy: every
/// probe there is paid traffic, and the data channel already vouches for the
/// phone. One slow answer still fits below [`HEARTBEAT_DEAD`].
pub(crate) const HEARTBEAT_IDLE_RELAY: std::time::Duration = std::time::Duration::from_secs(20);

/// The LAN probe cadence once a phone that is not dozing has gone suspiciously
/// quiet on the data channel ([`LAN_ESCALATE_AFTER`]); otherwise, and while it
/// dozes (the deliberate thaw), [`HEARTBEAT_IDLE`].
pub(crate) const HEARTBEAT_IDLE_AWAKE: std::time::Duration = std::time::Duration::from_secs(2);

/// A link quiet this long gives way to one the phone dials (it dials only
/// when it has no link of its own) and is probed when the phone beacons: a
/// short Wi-Fi drop leaves the desk holding a socket no FIN ever ended (F20).
pub(crate) const QUIET_LINK: std::time::Duration = std::time::Duration::from_secs(3);

/// Declare a peer gone after this much silence — three missed probes.
///
/// Sits just below Android's 35 s reader idle limit (`LanLink.IDLE_TIMEOUT_MILLIS`),
/// so the two sides agree a link is dead at roughly the same moment instead
/// of one of them quietly tearing down a link the other still believes in. That disagreement is the
/// livelock: it has been observed in both directions, once with the desktop
/// discarding 170 of the phone's fresh sockets while holding a dead one, and
/// once with the phone refusing to dial a desktop that was idle and waiting.
pub(crate) const HEARTBEAT_DEAD: std::time::Duration = std::time::Duration::from_secs(30);

/// [`HEARTBEAT_DEAD`] while the phone reports `dozing`: its OS has frozen it,
/// so it cannot answer, and dropping the link once per freeze cycle would
/// only churn it. The kernel TCP keepalive (30 s / 10 s / 3, answered by the
/// phone's kernel even while frozen) still finds a phone that truly vanished.
pub(crate) const HEARTBEAT_DEAD_DOZING: std::time::Duration = std::time::Duration::from_secs(90);

/// The LAN link's silence budget for a phone that is (or is not) dozing.
pub(super) fn heartbeat_dead(dozing: bool) -> std::time::Duration {
    if dozing {
        HEARTBEAT_DEAD_DOZING
    } else {
        HEARTBEAT_DEAD
    }
}

/// Data-channel silence past which a LAN probe goes up from 10 s to 2 s: the
/// desk's own data probe (sent after 2 s) has had a second to be answered and
/// was not, so the silence is suspicious. A healthy phone answers it in
/// milliseconds, never reaches this, and sees the old LAN rate.
pub(crate) const LAN_ESCALATE_AFTER: std::time::Duration = std::time::Duration::from_secs(3);

/// The data channel's silence as the LAN rules may read it: only while a peer
/// is feature-ready. A stale clock (the ladder ran out, a negotiation is under
/// way) would escalate the LAN heartbeat and cut its budget for a phone that
/// has no data channel at all.
pub(super) fn scoped_data_silence(
    ready: bool,
    data: Option<std::time::Duration>,
) -> Option<std::time::Duration> {
    data.filter(|_| ready)
}

/// The LAN probe cadence: [`HEARTBEAT_IDLE`] for a dozing phone (the thaw) and
/// for one whose data channel is answering, [`HEARTBEAT_IDLE_AWAKE`] once the
/// data channel has been silent past [`LAN_ESCALATE_AFTER`]. `relay` is
/// whether the link runs through the relay ([`HEARTBEAT_IDLE_RELAY`]).
pub(super) fn heartbeat_idle(
    dozing: bool,
    data_silence: Option<std::time::Duration>,
    relay: bool,
) -> std::time::Duration {
    match data_silence {
        Some(silence) if !dozing && silence >= LAN_ESCALATE_AFTER => HEARTBEAT_IDLE_AWAKE,
        Some(_) if !dozing && relay => HEARTBEAT_IDLE_RELAY,
        _ => HEARTBEAT_IDLE,
    }
}

/// How long the LAN link may be silent before the phone is declared gone.
/// Dozing is never shortened. Awake, the 30 s budget gives way when the data
/// channel has been silent too ([`FAST_DEAD_AFTER`]: silence on both paths is
/// the evidence) or when the phone said it is leaving: then
/// [`LEAVING_DEAD_AFTER`] *more* of silence after the report (`leaving`: the
/// LAN silence that predates it, which is not counted, E6).
pub(super) fn lan_dead_after(
    dozing: bool,
    leaving: Option<std::time::Duration>,
    data_silence: Option<std::time::Duration>,
) -> std::time::Duration {
    use crate::device_links::webrtc::coordinator::{FAST_DEAD_AFTER, LEAVING_DEAD_AFTER};
    match leaving {
        Some(before_report) if !dozing => LEAVING_DEAD_AFTER + before_report,
        _ if !dozing && data_silence.is_some_and(|silence| silence >= FAST_DEAD_AFTER) => {
            FAST_DEAD_AFTER
        }
        _ => heartbeat_dead(dozing),
    }
}

/// The sorted ids of devices the UI shows as "Checking connection…".
fn quiet_devices(devices: &Mutex<HashMap<String, DeviceView>>) -> Vec<String> {
    let mut quiet: Vec<String> = devices
        .lock()
        .map(|devices| {
            devices
                .iter()
                .filter(|(_, device)| device.quiet)
                .map(|(id, _)| id.clone())
                .collect()
        })
        .unwrap_or_default();
    quiet.sort();
    quiet
}

/// Whether a DeskLink window is on screen: the route and round trip are then
/// read every second instead of every five.
static UI_VISIBLE: AtomicBool = AtomicBool::new(false);

/// The window says whether it is showing (each refresh, and when it is
/// shown or hidden).
pub(crate) fn set_ui_visible(visible: bool) {
    UI_VISIBLE.store(visible, Ordering::Relaxed);
}

/// Whether any phone is reachable now (set by the status reconciler).
static PHONES_LIVE: AtomicBool = AtomicBool::new(false);

/// How often the main-loop tickers look at the daemon: every second while a
/// window shows, every three while a phone is reachable and nothing is shown,
/// every five seconds when there is nobody to talk to either (a change in who is reachable wakes
/// the window at once, so the slow tick is only a safety net).
pub(crate) fn tick_seconds() -> u32 {
    tick_for(
        UI_VISIBLE.load(Ordering::Relaxed),
        PHONES_LIVE.load(Ordering::Relaxed),
    )
}

/// Whether the computer is held awake: the setting is on and at least one
/// *paired* phone is connected right now.
pub(crate) fn keep_awake_wanted<'a>(
    setting: bool,
    mut connected: impl Iterator<Item = &'a str>,
    trusted: impl Fn(&str) -> bool,
) -> bool {
    setting && connected.any(trusted)
}

pub(crate) fn tick_for(window_shown: bool, phone_live: bool) -> u32 {
    if window_shown {
        1
    } else if phone_live {
        // Nothing to draw: events and who-is-reachable already wake the UI at
        // once (`wake_ui`, `nudge_tickers`); the tray and top bar only need a
        // gentle look, and the daemon (not this tick) owns liveness.
        LIVE_HIDDEN_TICK_SECONDS
    } else {
        IDLE_TICK_SECONDS
    }
}

/// The tick with a phone live but no window showing (C7).
pub(crate) const LIVE_HIDDEN_TICK_SECONDS: u32 = 3;

/// The tick with nothing live.
pub(crate) const IDLE_TICK_SECONDS: u32 = 5;

/// Reads each connected device's ICE path into its view, logging changes.
/// Every few seconds, off the UI thread: reading stats waits on webrtcbin.
fn refresh_connection_paths(
    devices: &Arc<Mutex<HashMap<String, DeviceView>>>,
    sessions: &Arc<DeviceManager>,
) {
    let ids: Vec<String> = devices
        .lock()
        .map(|devices| devices.keys().cloned().collect())
        .unwrap_or_default();
    for id in ids {
        let reading = sessions
            .ready_peer(&id)
            .and_then(|(peer, via_relay)| peer.path(via_relay));
        let (path, rtt, nearby) = reading.map_or((None, None, false), |reading| {
            (Some(reading.label), reading.rtt, reading.nearby)
        });
        let changed = devices.lock().ok().and_then(|mut devices| {
            let device = devices.get_mut(&id)?;
            device.rtt_ms = rtt;
            device.connection_nearby = nearby;
            let path = path.map(str::to_string);
            (device.connection_path != path).then(|| {
                device.connection_path = path.clone();
                path
            })
        });
        if let Some(Some(path)) = changed {
            super::connection_log::record_with_path(
                &id,
                super::connection_log::ConnectionEvent::Route,
                Some(&path),
            );
        }
    }
}

/// The ids of the paired devices, with the settings lock already let go.
fn trusted_ids(config: &Arc<Mutex<Config>>) -> Option<std::collections::HashSet<String>> {
    let config = config.lock().ok()?;
    Some(
        config
            .trusted_devices()
            .map(|device| device.id.clone())
            .collect(),
    )
}

/// One pass of the liveness contract: probe the quiet, bury the silent.
fn run_liveness_tick(
    sessions: &Arc<DeviceManager>,
    devices: &Arc<Mutex<HashMap<String, DeviceView>>>,
    config: &Arc<Mutex<Config>>,
) {
    use crate::device_links::webrtc::coordinator::{
        data_silence as clock, flush_pending_features, is_dozing, leaving_since,
    };
    // The data clock means something only while a peer is feature-ready: a
    // stale one (the ladder ran out, a negotiation is under way) must not
    // escalate the LAN heartbeat to 2 s or cut its budget to 8 s.
    let connections = sessions.connection_snapshot();
    let ready: std::collections::HashSet<&str> = connections
        .iter()
        .filter(|connection| connection.feature_transport_ready)
        .map(|connection| connection.device_id.as_str())
        .collect();
    let data_silence =
        |device_id: &str| scoped_data_silence(ready.contains(device_id), clock(device_id));
    let relayed: std::collections::HashSet<&str> = ready
        .iter()
        .copied()
        .filter(|device_id| sessions.bootstrap_is_relay(device_id))
        .collect();
    // LAN silences of leaving phones, read BEFORE the tick: `liveness_tick` holds the
    // sessions lock while it calls `dead_after`, so the closure must never lock it again
    // (`sessions.silence` inside it deadlocked the daemon on every `leaving` report).
    let leaving_silence: HashMap<String, std::time::Duration> = connections
        .iter()
        .filter(|connection| leaving_since(&connection.device_id).is_some())
        .filter_map(|connection| {
            sessions
                .silence(&connection.device_id)
                .map(|silence| (connection.device_id.clone(), silence))
        })
        .collect();
    let dead_after = |device_id: &str| {
        // The LAN silence from before the phone said it is leaving.
        let leaving = leaving_since(device_id).map(|ago| {
            leaving_silence
                .get(device_id)
                .copied()
                .unwrap_or_default()
                .saturating_sub(ago)
        });
        lan_dead_after(is_dozing(device_id), leaving, data_silence(device_id))
    };
    let tick = sessions.liveness_tick(
        std::time::Instant::now(),
        |device_id| {
            heartbeat_idle(
                is_dozing(device_id),
                data_silence(device_id),
                relayed.contains(device_id),
            )
        },
        dead_after,
    );
    // Features queued while a ready phone was quiet go out, in order, once it
    // answers again (any packet clears quiet): the queue never waits for a
    // feature-ready edge that a mere hiccup does not make.
    for id in &ready {
        let quiet = devices
            .lock()
            .ok()
            .and_then(|devices| devices.get(*id).map(|device| device.quiet))
            .unwrap_or(true);
        if quiet {
            continue;
        }
        if let Some(binding) = sessions.current_binding(id) {
            if sessions.has_pending_features(&binding).unwrap_or(false) {
                flush_pending_features(&binding, sessions);
            }
        }
    }

    for binding in tick.probe {
        let packet = super::packet::NetworkPacket::new(super::packet::PACKET_TYPE_HEARTBEAT);
        // Best effort: a send failure here is itself evidence, and the dead
        // branch below will act on it once the silence budget runs out.
        let _ = binding.link.send_packet(&packet);
    }

    // Read before the two calls below, which hold the sessions lock while they ask: the
    // settings lock inside it stalled every link behind a slow save (or for good, see
    // the handshake).
    let trusted = trusted_ids(config).unwrap_or_default();
    // An unpaired link that never started pairing is cut after [`UNPAIRED_LINK_MAX`].
    for binding in
        sessions.idle_unpaired_links(std::time::Instant::now(), UNPAIRED_LINK_MAX, |id| {
            trusted.contains(id)
        })
    {
        eprintln!(
            "[Daemon] {} did not pair in 4 minutes; closing",
            binding.device_id
        );
        handshake::handle_disconnect(&binding, devices, sessions, "Not paired".to_string());
    }

    // A stranger's id leaves no session behind for ever.
    sessions.reap_stale_sessions(std::time::Instant::now(), STALE_SESSION_MAX, |id| {
        trusted.contains(id)
    });

    for binding in tick.dead {
        eprintln!(
            "[Daemon] {} No traffic from {} in {}s; treating the link as dead",
            crate::device_links::webrtc::coordinator::stamp(),
            binding.device_id,
            dead_after(&binding.device_id).as_secs()
        );
        handshake::handle_disconnect(
            &binding,
            devices,
            sessions,
            "The peer stopped responding".to_string(),
        );
    }
}

pub use commands::DaemonCommand;
pub use handle::{DaemonEvent, DaemonHandle};
pub(crate) use packet_handler::{
    claim_lock_slot, held_links, is_desktop_locked as desktop_locked, last_lock_action,
    lock_desktop, lock_slot_is_free, open_link_now, take_held_link,
};
pub(crate) use state::{push_error as push_user_error, push_event};

pub mod clipboard;
pub mod commands;
pub mod connector;
#[cfg(target_os = "linux")]
mod desk_clipboard;
pub mod discovery;
pub mod dispatcher;
pub mod file_transfer;
pub mod handle;
pub mod handshake;
pub mod introductions;
pub mod network;
pub mod packet_handler;
pub mod pairing_commands;
mod power;
pub(crate) mod signs;
pub mod state;
pub mod typed_address;
pub mod validation;

pub(super) struct DaemonWorker {
    pub(super) config: Arc<Mutex<Config>>,
    pub(super) devices: Arc<Mutex<HashMap<String, DeviceView>>>,
    pub(super) sessions: Arc<DeviceManager>,
    pub(super) shutdown: Arc<AtomicBool>,
    pub(super) errors: Arc<Mutex<Vec<String>>>,
    pub(super) events: Arc<Mutex<Vec<handle::DaemonEvent>>>,
    pub(super) command_rx: Receiver<DaemonCommand>,
    pub(super) tcp_port: u16,
    /// The OS services, built once at start-up (see `platform::Platform`).
    pub(super) platform: crate::platform::Platform,
}

impl DaemonWorker {
    pub(super) fn new(
        devices: Arc<Mutex<HashMap<String, DeviceView>>>,
        errors: Arc<Mutex<Vec<String>>>,
        events: Arc<Mutex<Vec<handle::DaemonEvent>>>,
        command_rx: Receiver<DaemonCommand>,
        paired_known: &std::sync::atomic::AtomicU8,
        platform: crate::platform::Platform,
    ) -> Result<Self, String> {
        let mut loaded = Config::load()?;
        // A damaged settings file set aside, or a newer one kept read-only:
        // said in words, once.
        if let Some(notice) = loaded.take_load_notice() {
            state::push_error(&errors, notice);
        }
        let config = Arc::new(Mutex::new(loaded));
        if let Ok(config) = config.lock() {
            state::seed_trusted_devices(
                &devices,
                config.trusted_devices().map(|device| {
                    (
                        device.id.clone(),
                        device.name.clone(),
                        device.device_type.clone(),
                        device.protocol_version,
                    )
                }),
            );
        }
        // The window may now tell "no phone paired" from "not read yet"
        // (the first-run tour). Before the plugin check: on a first run
        // GStreamer builds its registry, which takes seconds.
        paired_known.store(handle::LOAD_KNOWN, std::sync::atomic::Ordering::Release);
        crate::startup("paired phones known");
        // What this computer must have for a link to work, said once and
        // plainly (not as "Can't reach the device", six rungs later).
        // On its own thread (UI1): after a registry rebuild it takes
        // seconds, and the listener and redialer must not wait for it.
        {
            let errors = Arc::clone(&errors);
            thread::spawn(move || {
                if let Some(problem) = crate::device_links::webrtc::plugin_problem() {
                    eprintln!("[DeskLink] {problem}");
                    state::push_error(&errors, problem);
                }
            });
        }
        // Files that waited for a phone when DeskLink last ran.
        if !cfg!(test) {
            if let Ok(config) = config.lock() {
                file_transfer::restore_waiting(|id| {
                    config
                        .trusted_certificate_pem(id)
                        .map(|pem| file_transfer::identity_of(&pem))
                });
            }
        }
        let tcp_listener = network::bind_tcp_listener()?;
        let tcp_port = tcp_listener
            .local_addr()
            .map_err(|err| err.to_string())?
            .port();
        // Lane A connections (W18) arrive on this very listener.
        crate::device_links::webrtc::file_lane::set_listen_port(tcp_port);
        let sessions = Arc::new(DeviceManager::new());
        let shutdown = Arc::new(AtomicBool::new(false));
        // Blocking: a phone's connection is taken the moment it arrives, not
        // at the next 50 ms poll. The accept thread lives as long as the app.

        {
            let config = Arc::clone(&config);
            let devices = Arc::clone(&devices);
            let sessions = Arc::clone(&sessions);
            let errors = Arc::clone(&errors);
            let events = Arc::clone(&events);
            let shutdown = Arc::clone(&shutdown);
            thread::spawn(move || {
                connector::incoming_tcp_loop(
                    tcp_listener,
                    config,
                    devices,
                    sessions,
                    errors,
                    events,
                    shutdown,
                )
            });
        }

        let transfer_state = config.lock().ok().map(|config| {
            crate::device_links::contacts::install(config.contacts_dir());
            crate::device_links::notes::install(config.notes_dir());
            if !cfg!(test) {
                crate::device_links::folders::start(
                    config.folders_dir(),
                    config.local_device_id().to_string(),
                );
            }
            config.transfer_state_paths()
        });
        if let (Some(paths), false) = (transfer_state, cfg!(test)) {
            // So an unpair purges its partial downloads even when no
            // transfer manager has been made in this run. (Moves old state:
            // file IO, so outside the configuration lock.)
            crate::device_links::webrtc::transfer_manager::install_state_dir(&paths.prepare());
        }
        crate::device_links::desk_features::install(
            Arc::clone(&sessions),
            Arc::clone(&config),
            Arc::clone(&devices),
            Arc::clone(&errors),
        );
        if !cfg!(test) {
            if crate::device_links::config::app_settings()
                .peer_pref_anywhere(crate::device_links::config::PeerPref::ForwardNotifications)
            {
                platform.notifier.start();
            }
            platform.media.start();
            crate::device_links::glide::start();
            platform.pty.start_watch();
        }

        Ok(Self {
            config,
            devices,
            sessions,
            shutdown,
            errors,
            events,
            command_rx,
            tcp_port,
            platform,
        })
    }

    /// Keeps the device view's reachability honest.
    ///
    /// Connection status used to be written opportunistically from discovery,
    /// the handshake and each disconnect handler, so any missed path left a
    /// stale "Connected" on screen. This reconciles the whole view against the
    /// session manager once a second, which makes a dropped link visible even
    /// when no handler observed the drop.
    fn start_status_reconciler(&self) {
        let devices = Arc::clone(&self.devices);
        let sessions = Arc::clone(&self.sessions);
        let shutdown = Arc::clone(&self.shutdown);
        let config = Arc::clone(&self.config);
        let errors = Arc::clone(&self.errors);
        let events = Arc::clone(&self.events);
        let platform = self.platform.clone();
        thread::spawn(move || {
            let mut stay_awake = power::StayAwake::new(Arc::clone(&platform.power));
            let mut tick: u32 = 0;
            let mut last_reachable: Vec<(String, bool)> = Vec::new();
            let mut last_quiet: Vec<String> = Vec::new();
            // Never "30 s ago": Windows counts from boot, and started with the computer that is before the clock began.
            let mut last_twin_check: Option<std::time::Instant> = None;
            while !shutdown.load(Ordering::Acquire) {
                tick = tick.wrapping_add(1);
                // Every second while a window shows them, else every five.
                if tick % 5 == 0 || UI_VISIBLE.load(Ordering::Relaxed) {
                    refresh_connection_paths(&devices, &sessions);
                }
                // A pairing negotiation nobody answered is abandoned on the
                // same tick, so the prompt clears without waiting for the
                // device to go unreachable — and the peer is told, so it stops
                // waiting too.
                pairing_commands::expire_pairings(&sessions, &devices, unix_secs());
                // A yes to an introduction: pair with the device it named,
                // once its link shows the vouched-for certificate.
                introductions::drive(
                    &pairing_commands::PairingContext {
                        sessions: Arc::clone(&sessions),
                        devices: Arc::clone(&devices),
                        config: Arc::clone(&config),
                        errors: Arc::clone(&errors),
                        events: Arc::clone(&events),
                    },
                    super::introductions::global(),
                    unix_secs(),
                );
                // A phone that paired again under a new id may be the same
                // phone reinstalled: its old record is replaced only when it
                // is offline and looks like the same machine, and the user is
                // told.
                for candidate in super::config::take_replacement_candidates() {
                    if pairing_commands::consider_replacement(
                        &sessions,
                        &devices,
                        &config,
                        &events,
                        &errors,
                        candidate.clone(),
                    ) {
                        super::config::requeue_replacement_candidate(candidate);
                    }
                }
                run_liveness_tick(&sessions, &devices, &config);
                let connections = sessions.connection_snapshot();
                // A twin record of a phone that is connected right now is judged again every 30 s (same machine, offline:
                // replaced, and a Glide setting moves with it; a second phone of one model stays).
                if last_twin_check
                    .is_none_or(|at| at.elapsed() >= std::time::Duration::from_secs(30))
                {
                    last_twin_check = Some(std::time::Instant::now());
                    if let Ok(mut config) = config.lock() {
                        for connection in connections
                            .iter()
                            .filter(|c| c.feature_transport_ready && c.paired)
                            // Heard from just now: a session its reset phone
                            // left behind still looks connected for a while.
                            .filter(|c| {
                                super::webrtc::coordinator::data_silence(&c.device_id)
                                    .is_some_and(|quiet| quiet < std::time::Duration::from_secs(10))
                            })
                        {
                            config.queue_twins_of(&connection.device_id);
                        }
                    }
                }
                state::reconcile_connection_status(&devices, &connections);
                // "Checking connection…" shows or clears: the window learns
                // at once, not at its next tick.
                let quiet_now = quiet_devices(&devices);
                if quiet_now != last_quiet {
                    last_quiet = quiet_now;
                    state::wake_ui();
                    state::nudge_tickers();
                }
                if let Some(notice) = crate::device_links::vault::take_notice() {
                    state::push_error(&errors, notice);
                }
                if let Some(notice) = crate::device_links::folders::take_notice() {
                    state::push_error(&errors, notice);
                }
                // Files chosen while a phone was away go out now.
                let ready: Vec<String> = connections
                    .iter()
                    .filter(|connection| connection.feature_transport_ready && connection.paired)
                    .map(|connection| connection.device_id.clone())
                    .collect();
                file_transfer::flush_waiting(&sessions, &config, &errors, &ready);
                // Held only while a paired phone is actually connected: a
                // laptop shut in a bag with the phone away must sleep (it was
                // held for as long as any phone was merely paired).
                let wanted = keep_awake_wanted(
                    super::config::app_settings().stay_awake,
                    connections
                        .iter()
                        .filter(|connection| connection.is_reachable())
                        .map(|connection| connection.device_id.as_str()),
                    |id| config.lock().is_ok_and(|config| config.is_trusted(id)),
                );
                if let Err(error) = stay_awake.apply(wanted) {
                    state::push_error(&errors, error);
                }
                // Who is reachable: the tickers slow down when nobody is,
                // and speed up (and the window refreshes) the moment that
                // changes.
                let mut reachable: Vec<(String, bool)> = connections
                    .iter()
                    .filter(|connection| connection.is_reachable())
                    .map(|connection| {
                        (
                            connection.device_id.clone(),
                            connection.feature_transport_ready,
                        )
                    })
                    .collect();
                reachable.sort();
                PHONES_LIVE.store(!reachable.is_empty(), Ordering::Relaxed);
                if reachable != last_reachable {
                    last_reachable = reachable;
                    state::wake_ui();
                    state::nudge_tickers();
                }
                state::wait_for_reconcile(std::time::Duration::from_millis(1000));
            }
        });
    }

    pub(super) fn run(self) -> Result<(), String> {
        // Not `?`: with the port held by a program that does not share it, discovery by broadcast is
        // lost, but the TCP listener, mDNS, the redialer and every UI command still work. Giving up
        // here left a window that looked alive and answered nothing.
        if let Err(error) = self.start_udp_listener() {
            state::push_error(&self.errors, error);
        }
        self.start_broadcaster();
        self.start_redialer();
        self.start_mdns_advertiser();
        self.start_clipboard_listener();
        self.start_status_reconciler();
        // The history names a phone from its first line, not only after the
        // one-second reconcile has seen it.
        if let Ok(config) = self.config.lock() {
            for device in config.trusted_devices() {
                crate::device_links::connection_log::remember_name(&device.id, &device.name);
            }
        }
        // What later network signals are compared with.
        network::note_network_view(self.network_view());
        // First run: start at login unless the user already decided.
        // Later runs: an entry the desktop's own Autostart settings removed
        // turns the switch off rather than reading on while nothing starts.
        match super::config::app_settings().start_at_login {
            None => self.set_start_at_login(true),
            Some(true) if crate::autostart::turned_off_elsewhere() => {
                self.set_start_at_login(false)
            }
            Some(true) => crate::autostart::repair_stale_entry(),
            Some(_) => {}
        }
        // Compiled out: no relay thread, no connection, no TURN requests.
        if crate::device_links::relay_link::enabled() {
            crate::device_links::relay_link::client::start(
                crate::device_links::relay_link::client::Context {
                    config: Arc::clone(&self.config),
                    devices: Arc::clone(&self.devices),
                    sessions: Arc::clone(&self.sessions),
                    events: Arc::clone(&self.events),
                    shutdown: Arc::clone(&self.shutdown),
                    relay_url: None,
                },
            );
        }

        let mut carry = None;
        while let Some(command) = carry
            .take()
            .or_else(|| self.command_rx.recv().ok())
            .map(|command| latest_pointer_move(command, &self.command_rx, &mut carry))
        {
            debug_log!("[Daemon] Received command: {}", command_name(&command));
            if self.handle_command(command) {
                break;
            }
        }
        self.shutdown.store(true, Ordering::Release);
        for link in self.sessions.terminate_all() {
            link.close();
        }
        Ok(())
    }
}

/// The device a drag's pointer move (a mousepad request with nothing but `x`
/// and `y`) is for.
fn pointer_move_of(command: &DaemonCommand) -> Option<&str> {
    match command {
        DaemonCommand::SendMousepadRequest(id, payload)
            if payload.len() == 2 && payload.contains_key("x") && payload.contains_key("y") =>
        {
            Some(id)
        }
        _ => None,
    }
}

/// I3: after a stall the commands pile up, and a drag's moves would replay one
/// by one. Of the moves waiting in a row for one phone only the newest is kept;
/// the first command that is anything else ends the run and is handled next
/// (`carry`), so every click, release and key still goes in order.
fn latest_pointer_move(
    mut command: DaemonCommand,
    rx: &std::sync::mpsc::Receiver<DaemonCommand>,
    carry: &mut Option<DaemonCommand>,
) -> DaemonCommand {
    while pointer_move_of(&command).is_some() {
        match rx.try_recv() {
            Ok(next) if pointer_move_of(&next) == pointer_move_of(&command) => command = next,
            Ok(next) => {
                *carry = Some(next);
                break;
            }
            Err(_) => break,
        }
    }
    command
}

/// A command as the log shows it: its name only. The fields carry what the
/// person typed or was sent (a reply, shared text, a dialled number, keys for
/// the remote desktop, the session password), and `DESKLINK_DEBUG` logs in
/// release builds too.
fn command_name(command: &DaemonCommand) -> String {
    let shown = format!("{command:?}");
    shown
        .split(['(', '{', ' '])
        .next()
        .unwrap_or_default()
        .to_string()
}

#[cfg(test)]
mod command_log_tests {
    use super::{command_name, latest_pointer_move, DaemonCommand};

    /// I3: a backlog of drag moves is one move; a release behind it still follows.
    #[test]
    fn a_backlog_of_pointer_moves_keeps_the_newest_and_the_order_after_it() {
        let moved = |x: i64| {
            let mut payload = serde_json::Map::new();
            payload.insert("x".into(), x.into());
            payload.insert("y".into(), 0.into());
            DaemonCommand::SendMousepadRequest("p".into(), payload)
        };
        let release = {
            let mut payload = serde_json::Map::new();
            payload.insert("singlerelease".into(), true.into());
            DaemonCommand::SendMousepadRequest("p".into(), payload)
        };
        let (tx, rx) = std::sync::mpsc::channel();
        for command in [moved(2), moved(3), release, moved(4)] {
            tx.send(command).unwrap();
        }
        let mut carry = None;
        let first = latest_pointer_move(moved(1), &rx, &mut carry);
        assert!(matches!(&first, DaemonCommand::SendMousepadRequest(_, p) if p["x"] == 3));
        assert!(
            matches!(&carry, Some(DaemonCommand::SendMousepadRequest(_, p)) if p.contains_key("singlerelease"))
        );
        assert!(
            rx.try_recv().is_ok(),
            "the move after the release is still queued"
        );
    }

    #[test]
    fn a_logged_command_never_carries_what_was_typed() {
        let reply = DaemonCommand::ReplyNotification("p".into(), "r".into(), "secret words".into());
        assert_eq!(command_name(&reply), "ReplyNotification");
        assert_eq!(command_name(&DaemonCommand::Discover), "Discover");
    }
}

#[cfg(test)]
mod keep_awake_tests {
    use super::keep_awake_wanted;

    /// Held only for a connected, paired phone; a laptop in a bag with the
    /// phone away sleeps; new installs start with it off.
    #[test]
    fn the_computer_is_held_awake_only_while_a_paired_phone_is_connected() {
        let trusted = |id: &str| id == "mine";
        assert!(keep_awake_wanted(true, ["mine"].into_iter(), trusted));
        assert!(
            !keep_awake_wanted(true, std::iter::empty(), trusted),
            "phone away"
        );
        assert!(
            !keep_awake_wanted(true, ["stranger"].into_iter(), trusted),
            "unpaired"
        );
        assert!(
            !keep_awake_wanted(false, ["mine"].into_iter(), trusted),
            "off"
        );
        assert!(!crate::device_links::config::AppSettings::default().stay_awake);
    }
}

#[cfg(test)]
mod robust_fuzz;
#[cfg(test)]
pub mod test_peer;
