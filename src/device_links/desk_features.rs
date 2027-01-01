//! The desk's side of the features a phone drives that are not a single
//! packet handler: the desk's settings (reported and changed from the phone),
//! unlock with the phone, and Lock & Hand Off.
//!
//! The daemon installs its session manager, config and device table here
//! once, so pushes can start from any thread (a settings change at the desk,
//! a player starting). What each packet says is decided by the `*_packet` and
//! `parse_*` functions, which have no I/O and are unit-tested.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde_json::Value;

use super::config::{AppSettings, Config, PeerPref};
use super::connection_log::{record_detail, ConnectionEvent};
use super::core::DeviceManager;
use super::device::{DeviceStatus, DeviceView};
use super::packet::{
    NetworkPacket, PACKET_TYPE_HANDOFF, PACKET_TYPE_LOCK, PACKET_TYPE_SETTINGS,
    PACKET_TYPE_UNLOCK_REQUEST,
};
use super::transport::FeatureTransport;
use super::unlock::{self, Conditions, Refusal};

struct Daemon {
    sessions: Arc<DeviceManager>,
    config: Arc<Mutex<Config>>,
    devices: Arc<Mutex<HashMap<String, DeviceView>>>,
    /// Where a visible error goes (the window's toast).
    errors: Arc<Mutex<Vec<String>>>,
}

static DAEMON: OnceLock<Daemon> = OnceLock::new();

/// Called once by the daemon at startup.
pub(crate) fn install(
    sessions: Arc<DeviceManager>,
    config: Arc<Mutex<Config>>,
    devices: Arc<Mutex<HashMap<String, DeviceView>>>,
    errors: Arc<Mutex<Vec<String>>>,
) {
    let _ = DAEMON.set(Daemon {
        sessions,
        config,
        devices,
        errors,
    });
}

/// How long `device_id` has been silent on every channel: the shorter of the
/// LAN link's silence and the data channel's.
pub(crate) fn inbound_silence(device_id: &str) -> Option<std::time::Duration> {
    let lan = DAEMON.get()?.sessions.silence(device_id);
    super::webrtc::coordinator::link_silence(
        lan,
        super::webrtc::coordinator::data_silence(device_id),
    )
}

/// The phones with their encrypted connection up.
pub(crate) fn ready_devices() -> Vec<String> {
    #[cfg(test)]
    if let Some(ready) = TEST_READY.lock().ok().filter(|ready| !ready.is_empty()) {
        return ready.clone();
    }
    let Some(daemon) = DAEMON.get() else {
        return Vec::new();
    };
    daemon
        .sessions
        .current_bindings()
        .into_iter()
        .filter(|binding| {
            FeatureTransport::for_binding(&daemon.sessions, binding)
                .is_ok_and(|transport| transport.is_ready())
        })
        .map(|binding| binding.device_id)
        .collect()
}

/// Sends `packet` to `device_id` if its connection is up; quietly drops it
/// otherwise (a phone that reconnects gets the current state then).
pub(crate) fn send(device_id: &str, packet: &NetworkPacket) {
    #[cfg(test)]
    if device_id.starts_with(TEST_OUTBOX_PREFIX) {
        if let Ok(mut sent) = TEST_SENT.lock() {
            sent.push((device_id.to_string(), packet.clone()));
        }
        return;
    }
    let Some(daemon) = DAEMON.get() else {
        return;
    };
    let result = FeatureTransport::for_device(&daemon.sessions, device_id).and_then(|transport| {
        if transport.is_ready() {
            transport.send(packet)
        } else {
            Ok(())
        }
    });
    if let Err(error) = result {
        debug_log!(
            "[DeskLink] {} not sent to {device_id}: {error}",
            packet.packet_type
        );
    }
}

/// Like [`send`], saying whether the packet went to a ready connection (an
/// ask that did not is retried once the link is ready: `asks::on_ready`).
pub(crate) fn try_send(device_id: &str, packet: &NetworkPacket) -> bool {
    #[cfg(test)]
    if device_id.starts_with(TEST_OUTBOX_PREFIX) {
        send(device_id, packet);
        return true;
    }
    let Some(daemon) = DAEMON.get() else {
        return false;
    };
    match FeatureTransport::for_device(&daemon.sessions, device_id) {
        Ok(transport) if transport.is_ready() => transport.send(packet).is_ok(),
        _ => false,
    }
}

/// Tests: packets sent to a device whose id starts with this are kept here
/// instead of going to a connection.
#[cfg(test)]
pub(crate) const TEST_OUTBOX_PREFIX: &str = "test-outbox-";

/// Tests: the outbox phones that read as connected (none: the daemon's).
#[cfg(test)]
pub(crate) static TEST_READY: Mutex<Vec<String>> = Mutex::new(Vec::new());

#[cfg(test)]
static TEST_SENT: Mutex<Vec<(String, NetworkPacket)>> = Mutex::new(Vec::new());

/// Tests: what was sent to `device_id`, oldest first.
#[cfg(test)]
pub(crate) fn test_sent(device_id: &str) -> Vec<NetworkPacket> {
    TEST_SENT
        .lock()
        .map(|sent| {
            sent.iter()
                .filter(|(device, _)| device == device_id)
                .map(|(_, packet)| packet.clone())
                .collect()
        })
        .unwrap_or_default()
}

/// Work for the one desk-features thread, waiting.
type Job = Box<dyn FnOnce() + Send>;

/// How many jobs may wait; beyond that a peer is flooding and they are
/// dropped.
const QUEUE: usize = 16;

/// Runs `job` on the desk-features thread (D-Bus, logind and config writes
/// stay off the peer worker, and a flood costs one thread, not one per
/// packet). False when it was dropped because the queue was full.
pub(crate) fn run_later(job: impl FnOnce() + Send + 'static) -> bool {
    desk().run_later(Box::new(job))
}

/// How long a job that must not be lost waits for room in the queue.
const MUST_RUN_WITHIN: Duration = Duration::from_secs(10);

/// Like [`run_later`] for work the sync cannot do without (the `have`, the
/// snapshots): a full queue is waited out, not a dropped job. The wait is on a
/// thread of its own, so the caller (a peer worker, a timer) never blocks.
pub(crate) fn run_later_reliably(job: impl FnOnce() + Send + 'static) {
    desk().run_later_reliably(Box::new(job));
}

/// The program's desk-features thread.
fn desk() -> &'static Arc<Desk> {
    static DESK: OnceLock<Arc<Desk>> = OnceLock::new();
    DESK.get_or_init(Desk::new)
}

/// A desk-features thread and its bounded queue. The program has one; a
/// test that floods a queue makes its own (flooding the program's dropped
/// the jobs of every other test running beside it).
struct Desk {
    jobs: std::sync::mpsc::SyncSender<Job>,
    /// Threads waiting for room for a job that must not be lost.
    waiting: std::sync::atomic::AtomicUsize,
    /// Jobs dropped because the queue was full, since start.
    dropped: std::sync::atomic::AtomicU64,
}

impl Desk {
    /// Every job runs under [`crate::guard`]: one that panics must not end
    /// the one thread all the others depend on.
    fn new() -> Arc<Self> {
        let (jobs, inbox) = std::sync::mpsc::sync_channel::<Job>(QUEUE);
        let _ = std::thread::Builder::new()
            .name("desklink-desk".into())
            .spawn(move || {
                for job in inbox {
                    crate::guard("desk job", (), job);
                }
            });
        Arc::new(Self {
            jobs,
            waiting: std::sync::atomic::AtomicUsize::new(0),
            dropped: std::sync::atomic::AtomicU64::new(0),
        })
    }

    /// Queues `job`, or hands it back when the queue is full.
    fn try_queue(&self, job: Job) -> Result<(), Job> {
        self.jobs.try_send(job).map_err(|error| match error {
            std::sync::mpsc::TrySendError::Full(job)
            | std::sync::mpsc::TrySendError::Disconnected(job) => job,
        })
    }

    fn run_later(&self, job: Job) -> bool {
        let queued = self.try_queue(job).is_ok();
        if !queued {
            self.report_dropped();
        }
        queued
    }

    fn run_later_reliably(self: &Arc<Self>, job: Job) {
        use std::sync::atomic::Ordering::AcqRel;
        let Err(mut waiting) = self.try_queue(job) else {
            return;
        };
        // A flood still costs a bounded number of waiting threads.
        const MAX_WAITING: usize = 8;
        if self.waiting.fetch_add(1, AcqRel) >= MAX_WAITING {
            self.waiting.fetch_sub(1, AcqRel);
            self.report_dropped();
            return;
        }
        let desk = Arc::clone(self);
        let spawned = std::thread::Builder::new()
            .name("desklink-desk-retry".into())
            .spawn(move || {
                let until = Instant::now() + MUST_RUN_WITHIN;
                let mut queued = false;
                while Instant::now() < until {
                    std::thread::sleep(Duration::from_millis(50));
                    match desk.try_queue(waiting) {
                        Ok(()) => {
                            queued = true;
                            break;
                        }
                        Err(job) => waiting = job,
                    }
                }
                desk.waiting.fetch_sub(1, AcqRel);
                if !queued {
                    desk.report_dropped();
                }
            });
        if spawned.is_err() {
            self.waiting.fetch_sub(1, AcqRel);
            self.report_dropped();
        }
    }

    /// A full queue is visible, not silent: counted, logged, and shown once
    /// in a while (a flood must not become a flood of toasts).
    fn report_dropped(&self) {
        static LAST: Mutex<Option<(Instant, u64)>> = Mutex::new(None);
        let total = self
            .dropped
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            + 1;
        debug_log!("[DeskLink] Desk request dropped: too many waiting ({total} so far)");
        let Ok(mut last) = LAST.lock() else {
            return;
        };
        let due = last.is_none_or(|(at, _)| at.elapsed() >= DROP_NOTICE_EVERY);
        if !due {
            return;
        }
        let since = last.map_or(0, |(_, counted)| counted);
        *last = Some((Instant::now(), total));
        if let Some(daemon) = DAEMON.get() {
            super::daemon::push_user_error(&daemon.errors, drop_notice(total - since));
        }
    }
}

/// A dropped job is told to the user at most this often.
const DROP_NOTICE_EVERY: Duration = Duration::from_secs(30);

/// What the user is told when requests were dropped.
pub(crate) fn drop_notice(count: u64) -> String {
    match count {
        1 => "DeskLink was busy and ignored a request from a device. Try again.".to_string(),
        count => format!("DeskLink was busy and ignored {count} requests from devices. Try again."),
    }
}

fn device(device_id: &str) -> Option<DeviceView> {
    DAEMON.get()?.devices.lock().ok()?.get(device_id).cloned()
}

/// The phone's process (its identity's `instanceId`), if known.
fn peer_instance(device_id: &str) -> Option<String> {
    DAEMON
        .get()?
        .sessions
        .current_bindings()
        .into_iter()
        .find(|binding| binding.device_id == device_id)
        .and_then(|binding| binding.link.info.instance_id.clone())
}

/// This process's `instanceId`.
fn own_instance() -> String {
    DAEMON
        .get()
        .and_then(|daemon| daemon.config.lock().ok())
        .and_then(|config| config.local_device_info().instance_id)
        .unwrap_or_default()
}

/// A phone's encrypted connection just came up: first what this side already
/// holds from it (`desklink.sync.have`), then — after the phone's own, or
/// [`super::sync::SYNC_WAIT`] — the desk's state: only what differs.
pub(crate) fn on_feature_ready(device_id: &str) {
    let device_id = device_id.to_string();
    // The connection this ready belongs to: a job that runs after it ended
    // (or after another began) must not speak for it.
    let connection = current_connection(&device_id);
    run_later_reliably(move || {
        if !same_connection(&connection, &current_connection(&device_id)) {
            return;
        }
        send(
            &device_id,
            &super::sync::have_packet(&device_id, peer_instance(&device_id).as_deref()),
        );
        // SYNC-3: a copy made during the handover goes out now, not after the
        // poll's 10 s rest.
        super::daemon::clipboard::wake_poller();
        // Folder sync (F8): runs only while connected. Without this the
        // Bucket's worker never counts the phone as ready and nothing syncs.
        super::folders::link(&device_id, true);
        super::calls::bring_here(&device_id);
        // Notes attachments (notes-att-v1): only with a phone that has the capability.
        super::notes::att_open(&device_id);
        match super::sync::begin_wait(&device_id) {
            // Their `have` came before our ready: send now.
            None => send_initial_snapshots(&device_id),
            Some(token) => {
                let spawned = std::thread::Builder::new()
                    .name("desklink-sync-wait".into())
                    .spawn({
                        let (device_id, connection) = (device_id.clone(), connection.clone());
                        move || {
                            std::thread::sleep(super::sync::SYNC_WAIT);
                            if super::sync::release_wait(&device_id, token) {
                                run_later_reliably(move || {
                                    if same_connection(&connection, &current_connection(&device_id))
                                    {
                                        send_initial_snapshots(&device_id)
                                    }
                                });
                            }
                        }
                    });
                if spawned.is_err() {
                    // No timer thread: the snapshots go now rather than never.
                    if super::sync::release_wait(&device_id, token) {
                        send_initial_snapshots(&device_id);
                    }
                }
            }
        }
    });
}

/// Which connection a job belongs to: the WebRTC attempt of the phone's
/// session (a rebuilt peer is a new connection).
pub(crate) type Connection = Option<String>;

/// The phone's current connection, as far as this process knows.
pub(crate) fn current_connection(device_id: &str) -> Connection {
    let sessions = &DAEMON.get()?.sessions;
    let binding = sessions
        .current_bindings()
        .into_iter()
        .find(|binding| binding.device_id == device_id)?;
    sessions.active_webrtc_attempt(&binding).ok().flatten()
}

fn same_connection(expected: &Connection, now: &Connection) -> bool {
    expected == now
}

/// A phone's `desklink.sync.have`, received on `connection`: kept for it, and
/// if the desk's snapshots were waiting for it, sent now. One that arrives
/// after its connection ended says nothing about the new one.
pub(crate) fn on_sync_have(device_id: &str, packet: &NetworkPacket, connection: &Connection) {
    if apply_have(
        device_id,
        packet,
        connection,
        &current_connection(device_id),
    ) {
        let (device_id, connection) = (device_id.to_string(), connection.clone());
        run_later_reliably(move || {
            if same_connection(&connection, &current_connection(&device_id)) {
                send_initial_snapshots(&device_id)
            }
        });
    }
}

/// Whether `packet` was kept: only on the connection it arrived on. Whether a
/// send was waiting for it.
fn apply_have(
    device_id: &str,
    packet: &NetworkPacket,
    arrived_on: &Connection,
    current: &Connection,
) -> bool {
    same_connection(arrived_on, current) && super::sync::on_have(device_id, packet)
}

/// The media state and its artwork.
type MediaSnapshot = (NetworkPacket, Option<Arc<super::media_art::Art>>);

/// The desk's snapshots for a phone that just connected, each only when the
/// phone's `have` (`theirs`) does not already hold this very version
/// (everything when it saw an older process of ours — `own` differs — or said
/// nothing): the settings, the media, the notifications, the snippets and
/// the notes.
fn initial_snapshots(
    device_id: &str,
    theirs: Option<&super::sync::Theirs>,
    own: &str,
    accepts_notifications: bool,
) -> (Vec<NetworkPacket>, Option<MediaSnapshot>) {
    let wanted = |feature: &str, rev: &str| super::sync::should_send(theirs, own, feature, rev);
    let mut packets = Vec::new();
    let mut settings = settings_packet(&super::config::app_settings(), device_id);
    // A decline the phone missed goes with these, whatever its rev says.
    let declined = take_declined(device_id);
    if !declined.is_empty() {
        settings.set("declined", serde_json::json!(declined));
        packets.push(settings);
    } else if wanted("settings", settings.get_str("rev").unwrap_or_default()) {
        packets.push(settings);
    }
    // What this computer allows the peer to do to it (any-to-any).
    if permissions_accepted(device_id) {
        let permissions = super::permissions::local::packet(device_id);
        if wanted(
            "permissions",
            permissions.get_str("rev").unwrap_or_default(),
        ) {
            packets.push(permissions);
        }
    }
    let media = super::mpris::state_snapshot()
        .filter(|snapshot| wanted("media", snapshot.0.get_str("rev").unwrap_or_default()));
    // This computer's notifications (C1): the snapshot, then bodies.
    let notifications = super::desk_notifications::snapshot_packets(device_id);
    let rev = notifications
        .first()
        .and_then(|packet| packet.get_str("rev"))
        .unwrap_or_default()
        .to_string();
    if accepts_notifications && wanted("notifications", &rev) {
        packets.extend(notifications);
    }
    // Snippets and notes (F6): what is here; the phone fetches.
    for mut group in super::notes::indexes(device_id) {
        let Some(first) = group.first() else {
            continue;
        };
        let feature = if first.packet_type == super::packet::PACKET_TYPE_SNIPPETS {
            "snippets"
        } else {
            "notes"
        };
        // One rev for every part of the index.
        let rev = super::sync::rev_of(&group, &[]);
        for part in &mut group {
            part.set("rev", rev.as_str());
        }
        if wanted(feature, &rev) {
            packets.extend(group);
        }
    }
    (packets, media)
}

fn send_initial_snapshots(device_id: &str) {
    super::asks::on_ready(device_id);
    super::fix_ask::on_ready(device_id);
    let theirs = super::sync::theirs(device_id);
    let accepts = super::features::peer_accepts(device_id, super::packet::PACKET_TYPE_NOTIFICATION);
    let (packets, media) = initial_snapshots(device_id, theirs.as_ref(), &own_instance(), accepts);
    for packet in &packets {
        send(device_id, packet);
    }
    if let Some(snapshot) = media {
        super::mpris::forget_art_sent(device_id);
        super::mpris::send_snapshot_to(device_id, snapshot);
    }
}

// ── Settings ───────────────────────────────────────────────────────────────

/// `desklink.settings` for `device_id`: every key, always.
pub(crate) fn settings_packet(settings: &AppSettings, device_id: &str) -> NetworkPacket {
    let mut packet = NetworkPacket::new(PACKET_TYPE_SETTINGS);
    packet.set("keepAwake", settings.stay_awake);
    // Whether this phone may change it (off until turned on at the desk):
    // the phone shows its switch disabled, "Turn on at <computer>", else.
    packet.set("keepAwakeAllowed", settings.lets_keep_awake(device_id));
    packet.set("clipboard", settings.shares_clipboard_with(device_id));
    packet.set("notifications", settings.shows_notifications(device_id));
    // Derived from RELAY_ENABLED (no switch exists): kept on the wire for
    // builds that still read them.
    packet.set("relayConfigured", settings.relay_configured());
    packet.set("relay", settings.relay_wanted());
    packet.set("commandAlerts", settings.alerts_commands_to(device_id));
    packet.set("unlockNearby", settings.unlocks_from(device_id));
    packet.set("sessionPasswordSet", settings.session_password.is_some());
    // Photos and screenshots from the phone (W12): the desk's switch for it.
    packet.set("galleryAccepted", settings.accepts_gallery_from(device_id));
    // Do Not Disturb sharing (W14): the switch, and while it is on and the
    // desktop has a setting for it, the desk's own state.
    let desk_dnd = super::dnd::desk_state().filter(|_| settings.shares_dnd_with(device_id));
    packet.set("dndSync", desk_dnd.is_some());
    // Left out (the phone then changes nothing) while another phone is why.
    if let Some(dnd) = desk_dnd.and_then(|_| super::dnd::desk_state_for(device_id)) {
        packet.set("dnd", dnd);
    }
    // Ask on computer (asks.json): what the phone may ask for, on or off,
    // and whether the prompt here shows its buttons.
    packet.set("features", super::asks::desk_report(settings, device_id));
    packet.set(
        "prompts",
        if super::asks::prompts_shown() {
            "on"
        } else {
            "off"
        },
    );
    let rev = super::sync::rev_of(std::slice::from_ref(&packet), &[]);
    packet.set("rev", rev);
    packet
}

/// The person tapped Not now on `device_id`'s ask for `key`: the report sent
/// for that answer says so (`declined`), and no other report does.
pub(crate) fn push_declined(device_id: &str, key: &str) {
    let mut packet = settings_packet(&super::config::app_settings(), device_id);
    packet.set("declined", serde_json::json!([key]));
    // A phone that is away still hears it, with the settings sent when it is back.
    if !try_send(device_id, &packet) {
        hold_declined(device_id, key);
    }
}

/// Declines the phone has not heard yet, by device.
static UNHEARD_DECLINES: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

fn hold_declined(device_id: &str, key: &str) {
    if let Ok(mut held) = UNHEARD_DECLINES.lock() {
        let entry = (device_id.to_string(), key.to_string());
        if !held.contains(&entry) {
            held.push(entry);
        }
    }
}

/// An unpaired phone's unheard declines go with it.
pub(crate) fn forget_declined(device_id: &str) {
    take_declined(device_id);
}

fn take_declined(device_id: &str) -> Vec<String> {
    let Ok(mut held) = UNHEARD_DECLINES.lock() else {
        return Vec::new();
    };
    let (mine, rest): (Vec<_>, Vec<_>) =
        held.drain(..).partition(|(device, _)| device == device_id);
    *held = rest;
    mine.into_iter().map(|(_, key)| key).collect()
}

/// Whether `device_id`'s handover says it takes `desklink.permissions` (an
/// older build does not, and is sent nothing).
fn permissions_accepted(device_id: &str) -> bool {
    super::features::peer_accepts(device_id, super::packet::PACKET_TYPE_PERMISSIONS)
}

/// Sends every connected phone the desk's settings, and what this computer
/// allows it to do (`desklink.permissions`, whose `rev` changes only when the
/// content does). Called after any change: every switch that is part of
/// either report ends here.
pub(crate) fn push_settings() {
    let settings = super::config::app_settings();
    for device_id in ready_devices() {
        send(&device_id, &settings_packet(&settings, &device_id));
        if permissions_accepted(&device_id) {
            send(&device_id, &super::permissions::local::packet(&device_id));
        }
    }
}

/// The allow-listed changes in a `desklink.settings.request`: `(key, value)`.
/// Unknown keys, non-booleans, `unlockNearby` (desk only) and `relay` (only
/// `relay_link::RELAY_ENABLED` decides it) are dropped.
pub(crate) fn parse_settings_request(
    packet: &NetworkPacket,
    keep_awake_allowed: bool,
) -> Vec<(String, bool)> {
    let Some(Value::Object(set)) = packet.body.get("set") else {
        return Vec::new();
    };
    let mut changes: Vec<(String, bool)> = set
        .iter()
        .filter_map(|(key, value)| Some((key.clone(), value.as_bool()?)))
        .filter(|(key, _)| match key.as_str() {
            "clipboard" | "notifications" | "commandAlerts" => true,
            // It holds the laptop awake with the lid closed (a flat battery
            // and a hot bag): only a phone the person at this desk let.
            "keepAwake" => keep_awake_allowed,
            _ => false,
        })
        .collect();
    changes.sort();
    changes
}

/// `key`'s value now, for `device_id`.
fn current_value(settings: &AppSettings, device_id: &str, key: &str) -> Option<bool> {
    Some(match key {
        "keepAwake" => settings.stay_awake,
        "clipboard" => settings.shares_clipboard_with(device_id),
        "notifications" => settings.shows_notifications(device_id),
        "commandAlerts" => settings.alerts_commands_to(device_id),
        _ => return None,
    })
}

/// The changes that change something: a phone resending its view of the
/// settings must not save or log.
fn real_changes(
    settings: &AppSettings,
    device_id: &str,
    changes: Vec<(String, bool)>,
) -> Vec<(String, bool)> {
    changes
        .into_iter()
        .filter(|(key, value)| current_value(settings, device_id, key) != Some(*value))
        .collect()
}

/// Applies `change` to `settings` for `device_id`.
fn apply_change(settings: &mut AppSettings, device_id: &str, key: &str, value: bool) {
    match key {
        "keepAwake" => settings.stay_awake = value,
        "clipboard" => settings.set_peer_pref(device_id, PeerPref::Clipboard, value),
        "notifications" => {
            if value {
                settings.hidden_notifications.remove(device_id);
            } else {
                settings.hidden_notifications.insert(device_id.to_string());
            }
        }
        "commandAlerts" => {
            if value {
                settings.muted_command_alerts.remove(device_id);
            } else {
                settings.muted_command_alerts.insert(device_id.to_string());
            }
        }
        _ => {}
    }
}

/// What the person is told when a setting a phone changed could not be kept
/// (the phone sees its switch go back and has no way to say why).
fn setting_not_saved_words(error: &str) -> String {
    format!("A setting changed from your device could not be saved, so it stays as it was: {error}")
}

/// A phone changed some of the desk's settings: apply, log, and tell every
/// phone (the asker included) the result.
pub(crate) fn handle_settings_request(device_id: &str, packet: &NetworkPacket) {
    // What the phone asks this desk to turn on (Ask on computer): a prompt
    // here, never a change.
    super::asks::on_phone_request(device_id, packet);
    let Some(daemon) = DAEMON.get() else {
        return;
    };
    let settings = super::config::app_settings();
    let changes = real_changes(
        &settings,
        device_id,
        parse_settings_request(packet, settings.lets_keep_awake(device_id)),
    );
    if !changes.is_empty() {
        let saved = daemon
            .config
            .lock()
            .map_err(|_| "Config lock poisoned".to_string())
            .and_then(|mut config| {
                config.update_settings(|settings| {
                    for (key, value) in &changes {
                        apply_change(settings, device_id, key, *value);
                    }
                })
            });
        match saved {
            Ok(()) => {
                for (key, value) in &changes {
                    record_detail(
                        device_id,
                        ConnectionEvent::SettingsChanged,
                        &format!("{key}={}", if *value { "on" } else { "off" }),
                    );
                }
            }
            Err(error) => {
                eprintln!("[DeskLink] Could not save a setting from the device: {error}");
                super::daemon::push_user_error(&daemon.errors, setting_not_saved_words(&error));
            }
        }
    }
    push_settings();
}

/// Sends a synced file to `device_id` (F8), if its connection is ready.
pub(crate) fn send_folder_file(
    device_id: &str,
    path: &std::path::Path,
    folder: crate::device_links::webrtc::file_protocol::FolderRef,
    content_sha256: &str,
) -> Result<(), String> {
    let daemon = DAEMON.get().ok_or("DeskLink is starting")?;
    let transport = FeatureTransport::for_device(&daemon.sessions, device_id)?;
    if !transport.is_ready() {
        return Err("The device is not connected".into());
    }
    transport.send_folder_file(path, folder, content_sha256)
}

/// Cancels a transfer (F8c: an item removed while it moves). The phone is
/// told it was `removed`, so both sides clean up.
pub(crate) fn cancel_transfer(device_id: &str, transfer_id: &str) -> Result<(), String> {
    let daemon = DAEMON.get().ok_or("DeskLink is starting")?;
    FeatureTransport::for_device(&daemon.sessions, device_id)?.cancel_transfer(
        transfer_id,
        crate::device_links::webrtc::file_protocol::code::REMOVED,
    )
}

/// Remembers a folder a phone started a terminal in (newest first, five).
pub(crate) fn remember_folder(device_id: &str, folder: &str) {
    let Some(daemon) = DAEMON.get() else {
        return;
    };
    if let Ok(mut config) = daemon.config.lock() {
        let _ = config.update_settings(|settings| settings.remember_folder(device_id, folder));
    }
}

// ── Unlock with the phone ──────────────────────────────────────────────────

/// What the desk knows when deciding about an unlock for `device_id`.
fn conditions(device_id: &str) -> Conditions {
    conditions_for(device_id, device(device_id).as_ref())
}

/// [`conditions`] for an approval: the connection path read now. The view's
/// is refreshed only every few seconds and can still say "lan" and nearby
/// for a peer just rebuilt over the relay (C7). Off the UI thread.
fn live_conditions(device_id: &str) -> Conditions {
    let reading = DAEMON
        .get()
        .and_then(|daemon| daemon.sessions.ready_peer(device_id))
        .and_then(|(peer, via_relay)| peer.path(via_relay))
        .map(|reading| (reading.label, reading.nearby));
    let conditions = conditions_for(device_id, with_path(device(device_id), reading).as_ref());
    // UNLOCK-6a: a logind that did not answer is "maybe locked", not "unlocked":
    // Session.Unlock on an unlocked session is harmless, a refused real unlock is not.
    Conditions {
        locked: conditions.locked || crate::platform::Platform::current().lock.locked().is_none(),
        ..conditions
    }
}

/// `view` with the path `reading` (label, nearby) in place of its own; no
/// reading (no ready peer) is no path.
fn with_path(view: Option<DeviceView>, reading: Option<(&str, bool)>) -> Option<DeviceView> {
    view.map(|mut view| {
        view.connection_path = reading.map(|(label, _)| label.to_string());
        view.connection_nearby = reading.is_some_and(|(_, nearby)| nearby);
        view
    })
}

fn conditions_for(device_id: &str, view: Option<&DeviceView>) -> Conditions {
    Conditions {
        allowed: super::config::app_settings().unlocks_from(device_id),
        locked: super::daemon::desktop_locked(),
        unlockable: !matches!(
            crate::desktop_env::route(&crate::desktop_env::running_lockers()),
            crate::desktop_env::Route::Cannot(_)
        ),
        ..device_conditions(view)
    }
}

/// What the device's connection says: on this network ("lan": a host or
/// peer-reflexive pair, not bootstrapped through the relay), and ready.
fn device_conditions(device: Option<&DeviceView>) -> Conditions {
    Conditions {
        allowed: false,
        locked: false,
        // "lan" is only the route type (host/prflx pair): a global IPv6 path or a
        // VPN-routed subnet is one too. An unlock needs the phone to be near.
        local: device.is_some_and(|device| {
            device.connection_path.as_deref() == Some("lan") && device.connection_nearby
        }),
        ready: device.is_some_and(|device| {
            device.status == DeviceStatus::Paired && device.feature_transport_ready
        }),
        unlockable: true,
    }
}

/// Offers `device_id` an unlock (`reason` "button" or "phone") if allowed,
/// else refuses. Returns whether a nonce went out.
pub(crate) fn offer_unlock(device_id: &str, reason: &str) -> bool {
    match unlock::may_offer(conditions(device_id)) {
        Ok(()) => {
            let mut packet = NetworkPacket::new(PACKET_TYPE_UNLOCK_REQUEST);
            packet.set("nonce", unlock::issue(device_id));
            packet.set("reason", reason);
            // UNLOCK-2b: only an offer that reached a ready connection counts.
            let delivered = try_send(device_id, &packet);
            thaw_dozing_phone(device_id);
            if !delivered {
                refuse(device_id, Refusal::NotReady);
                tell_button(reason, device_id, Refusal::NotReady);
            }
            delivered
        }
        Err(refusal) => {
            refuse(device_id, refusal);
            tell_button(reason, device_id, refusal);
            false
        }
    }
}

/// UNLOCK-2a: the lock-screen button's refusal goes to the person at the
/// desk too (the phone alone got it before).
fn tell_button(reason: &str, device_id: &str, refusal: Refusal) {
    if reason != "button" {
        return;
    }
    let name = device(device_id).map_or_else(|| "the device".to_string(), |view| view.name);
    super::webrtc::capture::notify(super::daemon::DaemonEvent::DeskNotice {
        message: format!("Could not ask {name} to unlock: {}", refusal.words()),
    });
}

/// A phone whose screen is off is frozen by its OS and only inbound TCP thaws
/// it, so the offer (which rides the data channel) would wait for the next
/// 10 s LAN heartbeat: one goes now (UNLOCK-3). LAN carries no feature packet;
/// this is the same bare heartbeat the tick sends. For what a person did, never
/// for background sends (they would keep the phone awake), and once a second.
pub(crate) fn thaw_dozing_phone(device_id: &str) {
    if !thaw_due(device_id) {
        return;
    }
    if let Some(binding) = DAEMON
        .get()
        .and_then(|daemon| daemon.sessions.current_binding(device_id))
    {
        let _ = binding
            .link
            .send_packet(&NetworkPacket::new(super::packet::PACKET_TYPE_HEARTBEAT));
    }
}

fn thaw_due(device_id: &str) -> bool {
    static THAWS: super::limits::Buckets = super::limits::Buckets::new(1, Duration::from_secs(1));
    super::webrtc::coordinator::is_dozing(device_id) && THAWS.allow(device_id)
}

/// `desklink.unlock.request` from the phone: `{ask: true}` asks for a nonce.
pub(crate) fn handle_unlock_request(device_id: &str, packet: &NetworkPacket) {
    if packet.get_bool("ask").unwrap_or(false) {
        offer_unlock(device_id, "phone");
    }
}

/// The phone approved an unlock (`setLocked: false` with the nonce).
pub(crate) fn handle_unlock_approval(device_id: &str, nonce: Option<&str>) {
    // The same flood damper as locking: one operation per settle window. A
    // damped approval is answered (it used to vanish, leaving the phone
    // waiting); its nonce is not spent, so trying again works.
    if !super::daemon::lock_slot_is_free() {
        refuse(device_id, Refusal::NotReady);
        return;
    }
    match unlock::approve(device_id, nonce, live_conditions(device_id)) {
        Ok(()) => match unlock_taking_the_slot() {
            Ok(route) => confirm_unlocked(device_id, route),
            Err(crate::desktop_env::UnlockError::Unsupported(locker)) => {
                eprintln!("[DeskLink] {locker} cannot be unlocked from the device");
                refuse(device_id, Refusal::Unsupported);
            }
            Err(crate::desktop_env::UnlockError::Failed(error)) => {
                eprintln!("[DeskLink] Could not unlock the session: {error}");
                refuse(device_id, Refusal::Failed);
            }
        },
        Err(refusal) => refuse(device_id, refusal),
    }
}

/// Only an applied unlock takes the settle window; a refused approval must
/// not shut out the next lock or unlock.
fn unlock_taking_the_slot() -> Result<crate::desktop_env::Route, crate::desktop_env::UnlockError> {
    super::daemon::claim_lock_slot();
    crate::desktop_env::unlock()
}

/// How long a lock screen gets to go away before the phone is told it did not.
const UNLOCK_CHECK_AFTER: Duration = Duration::from_secs(3);

/// A lock screen still up a moment after the unlock is reported to the
/// phone instead of failing silently: one that ignores logind's Unlock is
/// "unsupported", a signalled locker that stayed is "failed".
fn confirm_unlocked(device_id: &str, route: crate::desktop_env::Route) {
    let device_id = device_id.to_string();
    // This unlock's own claim of the settle window (it was just taken).
    let claimed = super::daemon::last_lock_action();
    std::thread::spawn(move || {
        std::thread::sleep(UNLOCK_CHECK_AFTER);
        // A lock applied since (a re-lock, a walk-away lock) is not this
        // unlock failing, and the unlock did happen (UNLOCK-5b).
        let relocked = super::daemon::last_lock_action() != claimed;
        if crate::desktop_env::locked() && !relocked {
            eprintln!("[DeskLink] The lock screen stayed up after the unlock ({route:?})");
            refuse(&device_id, unlock_stayed(&route));
        } else if !crate::desktop_env::locked() {
            // Recorded once it is real, and told to the phone (UNLOCK-5a).
            record_detail(&device_id, ConnectionEvent::UnlockedByPhone, "nearby");
            let mut packet = NetworkPacket::new(PACKET_TYPE_LOCK);
            packet.set("isLocked", false);
            packet.set("unlocked", true);
            send(&device_id, &packet);
        }
    });
}

/// The refusal for a lock screen that stayed up after `route`.
fn unlock_stayed(route: &crate::desktop_env::Route) -> Refusal {
    match route {
        #[cfg(target_os = "linux")]
        crate::desktop_env::Route::Signal { .. } => Refusal::Failed,
        _ => Refusal::Unsupported,
    }
}

/// The same refusal again this soon is not logged again.
const REFUSAL_LOG_WINDOW: Duration = Duration::from_secs(30);

/// Whether a refusal is news for the history: not the same device and code
/// as the last one logged within [`REFUSAL_LOG_WINDOW`].
fn refusal_is_news(
    last: &mut Option<(String, Refusal, Instant)>,
    device_id: &str,
    refusal: Refusal,
    now: Instant,
) -> bool {
    if let Some((device, code, at)) = last {
        if device == device_id && *code == refusal && now.duration_since(*at) < REFUSAL_LOG_WINDOW {
            return false;
        }
    }
    *last = Some((device_id.to_string(), refusal, now));
    true
}

/// `desklink.lock {isLocked, unlockRefused}`, and a history entry.
fn refuse(device_id: &str, refusal: Refusal) {
    static LAST: Mutex<Option<(String, Refusal, Instant)>> = Mutex::new(None);
    if LAST
        .lock()
        .is_ok_and(|mut last| refusal_is_news(&mut last, device_id, refusal, Instant::now()))
    {
        record_detail(device_id, ConnectionEvent::UnlockRefused, refusal.code());
    }
    let mut packet = NetworkPacket::new(PACKET_TYPE_LOCK);
    packet.set("isLocked", super::daemon::desktop_locked());
    packet.set("unlockRefused", refusal.code());
    send(device_id, &packet);
}

/// Whether `device` could unlock this computer were it locked: the setting
/// on for this phone, and the phone connected on this network. The
/// lock-screen button.
pub(crate) fn could_unlock(device: &DeviceView, settings: &AppSettings) -> bool {
    let conditions = Conditions {
        allowed: settings.unlocks_from(&device.id),
        locked: true,
        unlockable: crate::desktop_env::unlockable_cached(),
        ..device_conditions(Some(device))
    };
    unlock::may_offer(conditions).is_ok()
}

// ── Lock & Hand Off ────────────────────────────────────────────────────────

/// `desklink.handoff` for one terminal.
pub(crate) fn handoff_packet(session_id: &str, title: &str, path: &str) -> NetworkPacket {
    let mut packet = NetworkPacket::new(PACKET_TYPE_HANDOFF);
    packet.set("sessionId", session_id);
    packet.set("title", title);
    packet.set("path", path);
    packet
}

/// Each connected phone and whether it may take a terminal now: Terminal
/// access, the session password proved, and it accepts the hand-off.
fn handoff_phones() -> Vec<(String, bool)> {
    ready_devices()
        .into_iter()
        .map(|id| {
            let access = super::config::terminal_access_allowed(&id)
                && super::webrtc::terminal_bridge::password_proved(&id)
                && super::features::peer_accepts(&id, PACKET_TYPE_HANDOFF);
            (id, access)
        })
        .collect()
}

/// Whether "Lock and hand off" can work now: a phone that may take a terminal
/// and a terminal still running. The one answer for the tray, the top bar and
/// the window, so none offers what then fails after locking.
pub(crate) fn handoff_possible() -> bool {
    handoff_phones()
        .iter()
        .any(|(phone, access)| *access && newest_for(phone).is_some())
}

/// Why a terminal cannot be handed to `phone` although it has access, asked
/// before anything is locked: afterwards nobody is at the computer to read it.
pub(crate) fn handoff_refusal(phone: &str, name: &str) -> Option<String> {
    refusal(
        super::features::peer_accepts(phone, PACKET_TYPE_HANDOFF),
        super::webrtc::terminal_bridge::password_proved(phone),
        name,
    )
}

fn refusal(accepts: bool, password_proved: bool, name: &str) -> Option<String> {
    if !accepts {
        return Some(format!("Update DeskLink on {name} to hand off to it"));
    }
    (!password_proved).then(|| {
        format!("Open Terminals on {name} and enter the session password first. Nothing was locked")
    })
}

/// The newest running terminal `phone` may see.
fn newest_for(phone: &str) -> Option<super::pty::registry::SessionInfo> {
    let registry = super::pty::registry::registry().lock().ok()?;
    registry.newest_for(Some(phone))
}

/// Locks this computer, always and first, then offers each connected phone
/// with terminal access that has proved the session password (the gate
/// terminals and `finished` alerts sit behind) its newest terminal: one it
/// made or one started here (best effort).
pub(crate) fn lock_and_hand_off() -> Result<(), String> {
    let phones = handoff_phones();
    hand_off(super::daemon::lock_desktop, newest_for, &phones, try_send)
}

/// [`lock_and_hand_off`] with its effects passed in: `lock` runs first,
/// whatever follows; `phones` is each connected phone and its terminal
/// access.
fn hand_off(
    lock: impl FnOnce(),
    newest: impl Fn(&str) -> Option<super::pty::registry::SessionInfo>,
    phones: &[(String, bool)],
    mut send: impl FnMut(&str, &NetworkPacket) -> bool,
) -> Result<(), String> {
    lock();
    let (mut sent, mut none_open) = (0, false);
    for (phone, _) in phones.iter().filter(|(_, access)| *access) {
        let Some(newest) = newest(phone) else {
            none_open = true;
            continue;
        };
        let packet = handoff_packet(
            &newest.id,
            &newest.title,
            newest.cwd.as_deref().unwrap_or("~"),
        );
        // Only a packet that went to a ready connection counts.
        if send(phone, &packet) {
            sent += 1;
        }
    }
    if sent == 0 && none_open {
        return Err("Locked. No terminal was open to hand off".into());
    }
    if sent == 0 {
        return Err("Locked. No connected phone could take the terminal: it needs Terminal access, the session password entered on it, and a live connection".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_decline_the_phone_missed_goes_with_its_next_settings() {
        hold_declined("away-phone", "terminalAccess");
        hold_declined("away-phone", "terminalAccess");
        hold_declined("other-phone", "glide");
        let (packets, _) = initial_snapshots("away-phone", None, "own", true);
        let settings = packets
            .iter()
            .find(|packet| packet.packet_type == PACKET_TYPE_SETTINGS)
            .unwrap();
        assert_eq!(
            settings.body["declined"],
            serde_json::json!(["terminalAccess"])
        );
        // Said once, and the other phone's stays held.
        assert!(take_declined("away-phone").is_empty());
        assert_eq!(take_declined("other-phone"), vec!["glide"]);
    }

    #[test]
    fn a_setting_that_could_not_be_saved_is_told_in_plain_words() {
        let words = setting_not_saved_words("disk full");
        assert!(words.contains("could not be saved") && words.contains("disk full"));
    }

    use super::*;
    use serde_json::json;

    /// Delta resync, desk side: on a reconnect of the same processes only what
    /// differs goes; a restart of either side sends everything.
    #[test]
    fn a_reconnect_sends_only_what_changed_and_a_new_epoch_sends_everything() {
        let device = "delta-phone";
        let own = "desk-process-1";
        let (all, _) = initial_snapshots(device, None, own, true);
        let types = |packets: &[NetworkPacket]| -> Vec<String> {
            packets.iter().map(|p| p.packet_type.clone()).collect()
        };
        assert!(
            types(&all).contains(&PACKET_TYPE_SETTINGS.to_string()),
            "no `have`: everything"
        );
        assert!(
            all.iter().all(|p| p.get_str("rev").is_some()),
            "every snapshot carries its rev"
        );
        let notifications_rev = all
            .iter()
            .find(|p| p.packet_type == super::super::packet::PACKET_TYPE_NOTIFICATION)
            .and_then(|p| p.get_str("rev"))
            .map(str::to_string)
            .expect("the notifications snapshot");
        let settings_rev = all
            .iter()
            .find(|p| p.packet_type == PACKET_TYPE_SETTINGS)
            .and_then(|p| p.get_str("rev"))
            .map(str::to_string)
            .unwrap();
        let permissions_rev = all
            .iter()
            .find(|p| p.packet_type == super::super::packet::PACKET_TYPE_PERMISSIONS)
            .and_then(|p| p.get_str("rev"))
            .map(str::to_string)
            .expect("the permissions snapshot");
        // The phone holds this very settings and notifications of this process.
        let theirs = crate::device_links::sync::Theirs {
            peer_instance: own.to_string(),
            have: [
                ("settings".to_string(), settings_rev),
                ("permissions".to_string(), permissions_rev),
                ("notifications".to_string(), notifications_rev),
            ]
            .into(),
        };
        let (delta, _) = initial_snapshots(device, Some(&theirs), own, true);
        assert!(!types(&delta).contains(&PACKET_TYPE_SETTINGS.to_string()));
        assert!(
            !types(&delta).contains(&super::super::packet::PACKET_TYPE_NOTIFICATION.to_string())
        );
        // Settings changed meanwhile: only those go.
        let mut changed = theirs.clone();
        changed
            .have
            .insert("settings".into(), "an-older-rev".into());
        let (delta, _) = initial_snapshots(device, Some(&changed), own, true);
        assert_eq!(
            types(&delta)
                .iter()
                .filter(|kind| *kind == PACKET_TYPE_SETTINGS)
                .count(),
            1
        );
        // This desk restarted: the phone's `have` names the old process.
        let (everything, _) = initial_snapshots(device, Some(&theirs), "desk-process-2", true);
        assert_eq!(
            types(&everything),
            types(&all),
            "a new epoch resends everything"
        );
        // A phone that takes no notifications gets none either way.
        let (without, _) = initial_snapshots(device, None, own, false);
        assert!(
            !types(&without).contains(&super::super::packet::PACKET_TYPE_NOTIFICATION.to_string())
        );
    }

    /// Permissions ride the delta resync like settings: held by the peer's
    /// `have` they are not sent again, a different rev or a new epoch sends
    /// them, and a peer whose handover lacks the type is sent nothing.
    #[test]
    fn the_permissions_snapshot_follows_the_peers_have() {
        use super::super::packet::PACKET_TYPE_PERMISSIONS;
        let device = "delta-permissions-phone";
        let own = "desk-process-p";
        let has_permissions = |packets: &[NetworkPacket]| {
            packets
                .iter()
                .filter(|p| p.packet_type == PACKET_TYPE_PERMISSIONS)
                .count()
        };
        let (all, _) = initial_snapshots(device, None, own, true);
        assert_eq!(has_permissions(&all), 1, "no `have`: sent");
        // The rev covers the System check report, a process-wide value that other tests in this
        // binary replace while they run (a probe finishing between the two calls changes the rev
        // honestly). A held rev must stay unsent; a changed rev may be sent. So: take the rev and
        // ask again, and only count a miss when the rev did not change in between.
        let mut held = None;
        let mut sent_though_held = true;
        for _ in 0..20 {
            let (all, _) = initial_snapshots(device, None, own, true);
            let rev = all
                .iter()
                .find(|p| p.packet_type == PACKET_TYPE_PERMISSIONS)
                .and_then(|p| p.get_str("rev"))
                .unwrap()
                .to_string();
            let theirs = crate::device_links::sync::Theirs {
                peer_instance: own.to_string(),
                have: [("permissions".to_string(), rev.clone())].into(),
            };
            let (delta, _) = initial_snapshots(device, Some(&theirs), own, true);
            let (again, _) = initial_snapshots(device, None, own, true);
            let rev_after = again
                .iter()
                .find(|p| p.packet_type == PACKET_TYPE_PERMISSIONS)
                .and_then(|p| p.get_str("rev"))
                .unwrap_or_default()
                .to_string();
            held = Some(theirs);
            if rev_after == rev {
                sent_though_held = has_permissions(&delta) != 0;
                break;
            }
        }
        assert!(!sent_though_held, "held: not sent");
        let held = held.unwrap();
        let stale = crate::device_links::sync::Theirs {
            have: [("permissions".to_string(), "older".to_string())].into(),
            ..held.clone()
        };
        assert_eq!(
            has_permissions(&initial_snapshots(device, Some(&stale), own, true).0),
            1
        );
        assert_eq!(
            has_permissions(&initial_snapshots(device, Some(&held), "desk-process-q", true).0),
            1,
            "a new epoch sends everything"
        );
        // An older build never advertised it: nothing is sent to it.
        crate::device_links::features::record_peer_profile(
            device,
            &[PACKET_TYPE_SETTINGS.to_string()],
            &[PACKET_TYPE_SETTINGS.to_string()],
        );
        assert_eq!(
            has_permissions(&initial_snapshots(device, None, own, true).0),
            0
        );
        assert!(!permissions_accepted(device));
        crate::device_links::features::forget_peer_profile(device);
        assert!(permissions_accepted(device));
    }

    #[test]
    fn the_settings_and_art_packets_fit_one_wire_message() {
        let packet = settings_packet(&AppSettings::default(), &"d".repeat(64));
        assert!(crate::device_links::webrtc::fits_on_wire(&packet));
        let art = super::super::media_art::Art {
            id: "a".repeat(64),
            data: "A".repeat(super::super::media_art::MAX_JPEG_BYTES * 4 / 3 + 4),
        };
        let mut mpris = NetworkPacket::new(crate::device_links::packet::PACKET_TYPE_MPRIS);
        mpris.set("player", "\u{10348}".repeat(64));
        mpris.set("title", "\u{10348}".repeat(256));
        mpris.set("artist", "\u{10348}".repeat(256));
        mpris.set("album", "\u{10348}".repeat(256));
        super::super::mpris::add_art(&mut mpris, Some(&art), true);
        assert!(
            crate::device_links::webrtc::fits_on_wire(&mpris),
            "{:?}",
            crate::device_links::webrtc::enveloped_len(&mpris)
        );
    }

    #[test]
    fn the_settings_report_carries_every_key() {
        let mut settings = AppSettings::default();
        settings.hidden_notifications.insert("tablet".into());
        let packet = settings_packet(&settings, "tablet");
        for key in [
            "keepAwake",
            "clipboard",
            "notifications",
            "relayConfigured",
            "relay",
            "commandAlerts",
            "unlockNearby",
            "sessionPasswordSet",
        ] {
            assert!(packet.body.contains_key(key), "{key}");
        }
        assert_eq!(packet.get_bool("notifications"), Some(false), "per phone");
        assert_eq!(
            settings_packet(&settings, "phone").get_bool("notifications"),
            Some(true)
        );
        assert_eq!(packet.get_bool("unlockNearby"), Some(false));
    }

    #[test]
    fn only_allow_listed_settings_can_be_changed_from_the_phone() {
        let mut packet =
            NetworkPacket::new(crate::device_links::packet::PACKET_TYPE_SETTINGS_REQUEST);
        packet.set(
            "set",
            json!({
                "keepAwake": true,
                "clipboard": false,
                "notifications": false,
                "commandAlerts": true,
                "relay": true,
                "unlockNearby": true,
                "sessionPassword": false,
                "keepAwakeTypo": true,
                "clipboardNotBool": "yes",
            }),
        );
        let changes = parse_settings_request(&packet, false);
        assert_eq!(
            changes,
            vec![
                ("clipboard".to_string(), false),
                ("commandAlerts".to_string(), true),
                ("notifications".to_string(), false),
            ],
            "keepAwake, unlockNearby, unknown keys and relay (RELAY_ENABLED alone decides it) are ignored"
        );

        let mut settings = AppSettings::default();
        for (key, value) in changes {
            apply_change(&mut settings, "phone", &key, value);
        }
        assert!(!settings.stay_awake, "a device cannot turn keep-awake on");
        // A phone's clipboard switch is that phone's own (the computer-wide
        // one is the default for the others).
        assert!(!settings.shares_clipboard_with("phone"));
        assert!(
            settings.clipboard_sync,
            "the computer-wide switch is untouched"
        );
        assert!(settings.shares_clipboard_with("another phone"));
        assert!(!settings.shows_notifications("phone"));
        assert!(!settings.unlocks_from("phone"), "never from the device");

        // A phone the person let may switch keep-awake; one that was not may not.
        let allowed = parse_settings_request(&packet, true);
        assert!(allowed.contains(&("keepAwake".to_string(), true)));
        let mut settings = AppSettings::default();
        settings.keep_awake_phones.insert("phone".into());
        assert_eq!(
            settings_packet(&settings, "phone").get_bool("keepAwakeAllowed"),
            Some(true)
        );
        assert_eq!(
            settings_packet(&settings, "other").get_bool("keepAwakeAllowed"),
            Some(false)
        );
        for (key, value) in allowed {
            apply_change(&mut settings, "phone", &key, value);
        }
        assert!(settings.stay_awake, "the allowed phone turned it on");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn unlock_and_alerts_are_per_phone() {
        let mut settings = AppSettings::default();
        settings.unlock_devices.insert("phone".into());
        assert_eq!(
            settings_packet(&settings, "phone").get_bool("unlockNearby"),
            Some(true)
        );
        assert_eq!(
            settings_packet(&settings, "tablet").get_bool("unlockNearby"),
            Some(false)
        );
        apply_change(&mut settings, "tablet", "commandAlerts", false);
        assert_eq!(
            settings_packet(&settings, "tablet").get_bool("commandAlerts"),
            Some(false)
        );
        assert_eq!(
            settings_packet(&settings, "phone").get_bool("commandAlerts"),
            Some(true)
        );

        let mut device = DeviceView::from_info(
            &crate::device_links::device_info::DeviceInfo {
                id: "tablet".into(),
                name: "Tab".into(),
                device_type: "tablet".into(),
                protocol_version: 9,
                incoming_capabilities: Vec::new(),
                outgoing_capabilities: Vec::new(),
                caps: Vec::new(),
                instance_id: None,
                app_version: None,
            },
            "10.0.0.3".into(),
            true,
        );
        device.status = DeviceStatus::Paired;
        device.feature_transport_ready = true;
        device.connection_path = Some("lan".into());
        device.connection_nearby = true;
        assert!(
            !could_unlock(&device, &settings),
            "allowed for another phone only"
        );
        settings.unlock_devices.insert("tablet".into());
        assert!(could_unlock(&device, &settings));
    }

    #[test]
    fn resent_settings_change_nothing() {
        let settings = AppSettings::default();
        let changes = vec![
            ("clipboard".to_string(), settings.clipboard_sync),
            ("notifications".to_string(), true),
            ("commandAlerts".to_string(), true),
        ];
        assert!(real_changes(&settings, "phone", changes).is_empty());
    }

    /// W12/W14: the settings packet carries the gallery switch always and the
    /// Do Not Disturb keys only while the switch is on and the desktop has a
    /// setting for it.
    #[test]
    fn the_settings_packet_carries_the_gallery_and_do_not_disturb_keys() {
        let mut settings = AppSettings::default();
        let packet = settings_packet(&settings, "phone");
        assert_eq!(packet.get_bool("galleryAccepted"), Some(false));
        assert_eq!(packet.get_bool("dndSync"), Some(false));
        assert_eq!(
            packet.get_bool("dnd"),
            None,
            "no state while sharing is off"
        );
        settings.gallery_devices.insert("phone".into());
        settings.dnd_devices.insert("phone".into());
        super::super::dnd::set_desk_state_for_tests(None);
        let none = settings_packet(&settings, "phone");
        assert_eq!(none.get_bool("galleryAccepted"), Some(true));
        assert_eq!(
            none.get_bool("dndSync"),
            Some(false),
            "no desktop setting: no promise"
        );
        super::super::dnd::set_desk_state_for_tests(Some(true));
        let on = settings_packet(&settings, "phone");
        assert_eq!(on.get_bool("dndSync"), Some(true));
        assert_eq!(on.get_bool("dnd"), Some(true));
        assert_eq!(
            settings_packet(&settings, "tablet").get_bool("dndSync"),
            Some(false)
        );
        assert_ne!(
            on.get_str("rev"),
            none.get_str("rev"),
            "a change is a new rev"
        );
        // The desk is in Do Not Disturb because of `phone`: the tablet, which
        // shares too, is not told.
        settings.dnd_devices.insert("tablet".into());
        super::super::dnd::set_cause_for_tests(Some("phone"));
        let other = settings_packet(&settings, "tablet");
        assert_eq!(other.get_bool("dndSync"), Some(true));
        assert_eq!(other.get_bool("dnd"), None);
        assert_eq!(
            settings_packet(&settings, "phone").get_bool("dnd"),
            Some(true)
        );
        super::super::dnd::set_cause_for_tests(None);
        super::super::dnd::set_desk_state_for_tests(None);
    }

    #[test]
    fn the_settings_packet_says_whether_a_session_password_is_set() {
        let mut settings = AppSettings::default();
        assert_eq!(
            settings_packet(&settings, "phone").get_bool("sessionPasswordSet"),
            Some(false)
        );
        settings.session_password =
            Some(crate::device_links::session_lock::hash_password("secret").unwrap());
        assert_eq!(
            settings_packet(&settings, "phone").get_bool("sessionPasswordSet"),
            Some(true)
        );
    }

    #[test]
    fn the_offer_follows_the_same_phone_gate_the_hand_off_uses() {
        // No connected phone: nothing is offered, whatever terminals exist.
        assert!(!handoff_possible() || !handoff_phones().is_empty());
    }

    #[test]
    fn a_hand_off_that_would_fail_is_refused_before_the_lock() {
        assert_eq!(refusal(true, true, "Pixel"), None);
        let old = refusal(false, true, "Pixel").unwrap();
        assert!(old.contains("Update DeskLink on Pixel"), "{old}");
        let password = refusal(true, false, "Pixel").unwrap();
        assert!(password.contains("Terminals on Pixel"), "{password}");
        assert!(password.contains("Nothing was locked"), "{password}");
    }

    #[test]
    fn lock_and_hand_off_always_locks_first() {
        use std::cell::RefCell;
        let order = RefCell::new(Vec::<String>::new());
        let session = crate::device_links::pty::registry::SessionInfo {
            id: "t1".into(),
            title: "Shell".into(),
            rows: 24,
            cols: 80,
            exit_status: None,
            desk_window: false,
            phone_size: false,
            phone_holder: None,
            cwd: Some("~/api".into()),
            started_at: 0,
            shell: None,
        };
        let phones = [("phone".to_string(), true), ("tablet".to_string(), false)];
        let record = |phone: &str, _: &NetworkPacket| {
            order.borrow_mut().push(format!("send {phone}"));
            true
        };
        hand_off(
            || order.borrow_mut().push("lock".into()),
            |_| Some(session.clone()),
            &phones,
            record,
        )
        .unwrap();
        assert_eq!(
            *order.borrow(),
            ["lock", "send phone"],
            "only phones with terminal access"
        );

        order.borrow_mut().clear();
        assert!(hand_off(
            || order.borrow_mut().push("lock".into()),
            |_| None,
            &phones,
            record
        )
        .is_err());
        assert_eq!(*order.borrow(), ["lock"], "locked even with no terminal");
        order.borrow_mut().clear();
        assert!(hand_off(
            || order.borrow_mut().push("lock".into()),
            |_| Some(session.clone()),
            &[],
            record
        )
        .is_err());
        assert_eq!(*order.borrow(), ["lock"], "locked even with no phone");
    }

    /// C3: hand-off sits behind the same gate as terminals: terminal access
    /// and the session password proved on the current connection.
    #[test]
    fn hand_off_needs_the_session_password_too() {
        let production = crate::source_scan::production(include_str!("desk_features.rs"));
        let start = production.find("fn handoff_phones").unwrap();
        let body = &production[start..start + 600];
        assert!(body.contains("terminal_access_allowed(&id)"));
        assert!(body.contains("password_proved(&id)"));
        // No password set (the test settings): a phone without a terminal
        // open is not held back by a gate that does not exist.
        assert!(crate::device_links::webrtc::terminal_bridge::password_proved("c3-phone"));
    }

    #[cfg(target_os = "linux")]
    /// A lock screen that ignored logind's Unlock is named as such to the
    /// phone; a signalled swaylock/hyprlock that stayed up is a failure.
    #[test]
    fn a_lock_screen_that_stays_up_is_reported_not_silent() {
        use crate::desktop_env::Route;
        assert_eq!(unlock_stayed(&Route::Logind), Refusal::Unsupported);
        assert_eq!(
            unlock_stayed(&Route::Signal {
                pid: 1,
                name: "swaylock".into()
            }),
            Refusal::Failed
        );
    }

    /// C7: an approval is judged on the path read now: a cached "lan" and
    /// nearby from the previous peer does not pass once the path is the relay.
    #[test]
    fn an_approval_reads_the_live_path_not_the_cached_one() {
        let mut view = DeviceView::from_info(
            &crate::device_links::device_info::DeviceInfo {
                id: "c7-phone".into(),
                name: "Phone".into(),
                device_type: "phone".into(),
                protocol_version: 9,
                incoming_capabilities: Vec::new(),
                outgoing_capabilities: Vec::new(),
                caps: Vec::new(),
                instance_id: None,
                app_version: None,
            },
            "10.0.0.3".into(),
            true,
        );
        view.status = DeviceStatus::Paired;
        view.feature_transport_ready = true;
        view.connection_path = Some("lan".into());
        view.connection_nearby = true;
        assert!(device_conditions(Some(&view)).local, "the cached view");
        let relay = with_path(Some(view.clone()), Some(("relay", false)));
        assert!(!device_conditions(relay.as_ref()).local, "now the relay");
        let none = with_path(Some(view.clone()), None);
        assert!(!device_conditions(none.as_ref()).local, "no ready peer");
        let lan = with_path(Some(view), Some(("lan", true)));
        assert!(device_conditions(lan.as_ref()).local);
        let production = crate::source_scan::production(include_str!("desk_features.rs"));
        assert!(
            production.contains("unlock::approve(device_id, nonce, live_conditions(device_id))")
        );
    }

    #[test]
    fn an_approval_inside_the_settle_window_is_answered_not_dropped() {
        let device = format!("{TEST_OUTBOX_PREFIX}damped-unlock");
        // A lock operation just happened: the approval is damped.
        super::super::daemon::claim_lock_slot();
        handle_unlock_approval(&device, Some("nonce"));
        let sent = test_sent(&device);
        assert_eq!(sent.len(), 1, "one answer: {sent:?}");
        assert_eq!(sent[0].packet_type, PACKET_TYPE_LOCK);
        assert_eq!(sent[0].get_str("unlockRefused"), Some("not-ready"));
    }

    #[test]
    fn the_same_refusal_is_logged_once_per_window() {
        let now = Instant::now();
        let mut last = None;
        assert!(refusal_is_news(&mut last, "phone", Refusal::NotLan, now));
        assert!(!refusal_is_news(
            &mut last,
            "phone",
            Refusal::NotLan,
            now + Duration::from_secs(1)
        ));
        assert!(refusal_is_news(
            &mut last,
            "phone",
            Refusal::Expired,
            now + Duration::from_secs(2)
        ));
        assert!(refusal_is_news(
            &mut last,
            "tablet",
            Refusal::Expired,
            now + Duration::from_secs(3)
        ));
        assert!(refusal_is_news(
            &mut last,
            "tablet",
            Refusal::Expired,
            now + Duration::from_secs(3) + REFUSAL_LOG_WINDOW
        ));
    }

    #[test]
    fn a_flood_of_requests_waits_on_one_thread_and_the_rest_are_dropped() {
        // A desk thread of this test's own: flooding the program's dropped
        // the jobs of the tests running beside it, and theirs were counted here.
        let desk = Desk::new();
        let dropped = || desk.dropped.load(std::sync::atomic::Ordering::Relaxed);
        let (started, release) = std::sync::mpsc::channel::<()>();
        let gate = Arc::new(Mutex::new(()));
        let held = gate.lock().unwrap();
        let blocker = Arc::clone(&gate);
        assert!(desk.run_later(Box::new(move || {
            let _ = started.send(());
            let _unused = blocker.lock();
        })));
        release.recv().unwrap();
        let accepted = (0..QUEUE * 4)
            .filter(|_| desk.run_later(Box::new(|| {})))
            .count();
        assert_eq!(accepted, QUEUE, "the queue holds {QUEUE}");
        // A full queue is visible: counted, and said in plain words.
        assert_eq!(dropped(), (QUEUE * 4 - accepted) as u64);
        assert_eq!(
            drop_notice(1),
            "DeskLink was busy and ignored a request from a device. Try again."
        );
        assert!(drop_notice(5).contains("5 requests"));
        // Review finding F: work the sync cannot do without is waited for,
        // not dropped, while the queue is full.
        let (ran_tx, ran) = std::sync::mpsc::channel::<&'static str>();
        desk.run_later_reliably(Box::new(move || {
            let _ = ran_tx.send("ran");
        }));
        assert!(
            ran.recv_timeout(Duration::from_millis(200)).is_err(),
            "still waiting for room"
        );
        drop(held);
        assert_eq!(
            ran.recv_timeout(Duration::from_secs(60)),
            Ok("ran"),
            "it ran once the queue drained"
        );
    }

    /// Review finding F: one job that panics must not end the desk thread.
    #[test]
    fn a_panicking_job_does_not_end_the_desk_thread() {
        let (done_tx, done) = std::sync::mpsc::channel::<u8>();
        run_later_reliably(|| panic!("a job failed"));
        run_later_reliably(move || {
            let _ = done_tx.send(1);
        });
        assert_eq!(done.recv_timeout(Duration::from_secs(10)), Ok(1));
    }

    /// Review finding H: a `have` that arrives after its connection ended is
    /// not kept for the next one.
    #[test]
    fn a_have_from_an_ended_connection_is_ignored() {
        let device = "stale-have-phone";
        super::super::sync::forget_device(device);
        let mut have = NetworkPacket::new(super::super::packet::PACKET_TYPE_SYNC_HAVE);
        have.set("peerInstance", "desk");
        have.set("have", serde_json::json!({"settings": "r1"}));
        let first = Some("attempt-1".to_string());
        let second = Some("attempt-2".to_string());
        // Queued on attempt 1, running when attempt 2 is current.
        assert!(!apply_have(device, &have, &first, &second));
        assert!(super::super::sync::theirs(device).is_none());
        // On its own connection it is kept.
        assert!(
            !apply_have(device, &have, &second, &second),
            "nothing waited"
        );
        assert!(super::super::sync::theirs(device).is_some());
        super::super::sync::forget_device(device);
    }

    #[test]
    fn a_handoff_names_the_terminal_and_its_folder() {
        let packet = handoff_packet("t1", "Shell", "~/api");
        assert_eq!(packet.packet_type, "desklink.handoff");
        assert_eq!(packet.get_str("sessionId"), Some("t1"));
        assert_eq!(packet.get_str("path"), Some("~/api"));
    }

    /// One thaw a second for a dozing phone, none for one that is awake.
    #[test]
    fn a_dozing_phone_is_thawed_at_most_once_a_second() {
        use crate::device_links::webrtc::coordinator::{forget_liveness, note_heartbeat};
        let device = "thaw-phone";
        assert!(!thaw_due(device), "awake");
        let mut heartbeat = NetworkPacket::new(crate::device_links::packet::PACKET_TYPE_HEARTBEAT);
        heartbeat.set("dozing", true);
        note_heartbeat(device, &heartbeat);
        assert!(thaw_due(device));
        assert!(!thaw_due(device), "the second in a row waits");
        forget_liveness(device);
    }
}
