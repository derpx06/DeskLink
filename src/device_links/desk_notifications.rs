//! This computer's notifications on the phone (contract C1; opt-in, only the
//! apps the user picked in Preferences).
//!
//! What other apps post is read by `desk_notes` (one per system).
//!
//! Sent desk → phone as `desklink.notification` with ids `desk:<n>`, under
//! the Phase 1 snapshot rules: on every feature-ready `{snapshot: true, ids}`
//! then each body with `silent: true`; closed here → `isCancel`. The phone
//! swiping one away sends `desklink.notification.request {cancel: id}`, which
//! closes it here. DeskLink's own notifications (the phone's, mirrored) are
//! never forwarded.

use std::collections::BTreeMap;
use std::sync::Mutex;

#[cfg(target_os = "linux")]
use super::desk_notes::{self, Origin};
use super::packet::{NetworkPacket, PACKET_TYPE_NOTIFICATION};
#[cfg(not(target_os = "linux"))]
use crate::os::desk_notes::{self, Origin};

pub(super) const APP_ID: &str = "derx06.desklink.com";
const ID_PREFIX: &str = "desk:";
/// Notifications kept (the oldest goes first).
pub(crate) const KEPT: usize = 50;
pub(crate) const MAX_TITLE: usize = 256;
pub(crate) const MAX_TEXT: usize = 4096;

/// One of this computer's notifications.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DeskNote {
    pub(crate) id: String,
    /// What the allowlist is keyed by: the app id or desktop entry, else the
    /// app's name.
    pub(crate) app_key: String,
    pub(crate) app_name: String,
    pub(crate) title: String,
    pub(crate) text: String,
    /// Unix milliseconds.
    pub(crate) time: i64,
    /// Who closes it here.
    pub(crate) origin: Origin,
}

#[derive(Default)]
pub(super) struct State {
    pub(super) notes: Vec<DeskNote>,
    next: u64,
    /// Apps seen since start, for Preferences: key → name.
    pub(super) seen: BTreeMap<String, String>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

pub(super) fn with_state<R>(run: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE
        .lock()
        .ok()
        .map(|mut state| run(state.get_or_insert_with(State::default)))
}

/// Apps whose notifications appeared since DeskLink started, key → name.
pub(crate) fn seen_apps() -> BTreeMap<String, String> {
    with_state(|state| state.seen.clone()).unwrap_or_default()
}

/// Plain text: markup (`<b>`, `<a href>`) and entities removed, capped. A `<`
/// that opens no tag is the person's own ("I <3 you").
pub(crate) fn plain(text: &str, max: usize) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        out.push_str(&rest[..at]);
        let tag = &rest[at + 1..];
        let opens = tag.starts_with(|c: char| c.is_ascii_alphabetic() || c == '/' || c == '!');
        match tag.find('>').filter(|_| opens) {
            Some(end) => rest = &tag[end + 1..],
            None => {
                out.push('<');
                rest = tag;
            }
        }
    }
    out.push_str(rest);
    let out = out
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&");
    out.trim().chars().take(max).collect()
}

pub(crate) fn now_ms() -> i64 {
    gtk::glib::real_time() / 1000
}

/// Whether a notification is DeskLink's own (the phone's, mirrored here, or
/// DeskLink's alerts): never sent to the phone.
pub(crate) fn is_ours(app_key: &str, app_name: &str) -> bool {
    app_key == APP_ID || app_name.eq_ignore_ascii_case("DeskLink")
}

/// Adds `note`, or replaces the one it updates (same origin); returns the
/// stored copy with its `desk:` id.
#[cfg(test)]
pub(super) fn upsert(state: &mut State, note: DeskNote) -> DeskNote {
    upsert_noting(state, note).0
}

/// [`upsert`], and whether the phones have not seen this already: a notification
/// replaced with the same words (a progress bar, a volume bubble, an app that
/// re-sends on a timer) is not forwarded again.
pub(super) fn upsert_noting(state: &mut State, mut note: DeskNote) -> (DeskNote, bool) {
    state
        .seen
        .insert(note.app_key.clone(), note.app_name.clone());
    let same = |known: &DeskNote| known.origin.same_as(&note.origin);
    if let Some(known) = state.notes.iter_mut().find(|known| same(known)) {
        note.id = known.id.clone();
        let repeat =
            (&known.app_key, &known.title, &known.text) == (&note.app_key, &note.title, &note.text);
        *known = note.clone();
        return (note, !repeat);
    }
    state.next += 1;
    note.id = format!("{ID_PREFIX}{}", state.next);
    state.notes.push(note.clone());
    if state.notes.len() > KEPT {
        state.notes.remove(0);
    }
    (note, true)
}

/// The body sent to the phone (C1).
pub(crate) fn body_packet(note: &DeskNote, silent: bool) -> NetworkPacket {
    let mut packet = NetworkPacket::new(PACKET_TYPE_NOTIFICATION);
    packet.set("id", note.id.as_str());
    packet.set("appName", note.app_name.as_str());
    packet.set("title", note.title.as_str());
    packet.set("text", note.text.as_str());
    packet.set("time", note.time);
    packet.set("isClearable", true);
    packet.set("silent", silent);
    packet
}

fn cancel_packet(id: &str) -> NetworkPacket {
    let mut packet = NetworkPacket::new(PACKET_TYPE_NOTIFICATION);
    packet.set("id", id);
    packet.set("isCancel", true);
    packet
}

fn snapshot_packet(ids: &[String]) -> NetworkPacket {
    let mut packet = NetworkPacket::new(PACKET_TYPE_NOTIFICATION);
    packet.set("snapshot", true);
    packet.set("ids", ids.to_vec());
    packet
}

/// Whether `note` may go to some phone now: the feature on for someone and
/// its app allowed. Which phones is `to_phones` and `snapshot_for`.
fn allowed(settings: &super::config::AppSettings, note: &DeskNote) -> bool {
    settings.peer_pref_anywhere(super::config::PeerPref::ForwardNotifications)
        && settings.forward_apps.contains(&note.app_key)
}

fn to_phones(packet: NetworkPacket) {
    // NOTIF-6: a burst or a slow server must not drop a body or a cancel.
    super::desk_features::run_later_reliably(move || {
        let settings = super::config::app_settings();
        for device_id in super::desk_features::ready_devices() {
            // Each phone's own switch (else the computer-wide one).
            if settings.forwards_notifications_to(&device_id)
                && super::features::peer_accepts(&device_id, PACKET_TYPE_NOTIFICATION)
            {
                super::desk_features::send(&device_id, &packet);
            }
        }
    });
}

/// What the phone should hold now: the snapshot, then every allowed body.
pub(super) fn snapshot_for(
    settings: &super::config::AppSettings,
    device_id: &str,
) -> Vec<NetworkPacket> {
    let notes: Vec<DeskNote> = with_state(|state| state.notes.clone())
        .unwrap_or_default()
        .into_iter()
        .filter(|note| settings.forwards_notifications_to(device_id) && allowed(settings, note))
        .collect();
    let ids: Vec<String> = notes.iter().map(|note| note.id.clone()).collect();
    std::iter::once(snapshot_packet(&ids))
        .chain(notes.iter().map(|note| body_packet(note, true)))
        .collect()
}

/// The notifications snapshot (the id list, then the bodies), every part
/// carrying the same `rev` (delta resync).
pub(crate) fn snapshot_packets(device_id: &str) -> Vec<NetworkPacket> {
    let settings = super::config::app_settings();
    if settings.peer_pref_anywhere(super::config::PeerPref::ForwardNotifications) {
        desk_notes::start();
    }
    let mut packets = snapshot_for(&settings, device_id);
    let rev = super::sync::rev_of(&packets, &[]);
    super::sync::stamp(&mut packets, &rev);
    packets
}

/// After the switch or the allowlist changed (to every phone), or to one
/// phone that asked: the snapshot, unconditionally.
pub(crate) fn send_snapshot(device_id: Option<&str>) {
    let device_id = device_id.map(str::to_string);
    super::desk_features::run_later(move || {
        let devices = match device_id {
            Some(id) => vec![id],
            None => super::desk_features::ready_devices(),
        };
        for device_id in devices {
            if !super::features::peer_accepts(&device_id, PACKET_TYPE_NOTIFICATION) {
                continue;
            }
            for packet in &snapshot_packets(&device_id) {
                super::desk_features::send(&device_id, packet);
            }
        }
    });
}

/// Keeps `note`: the stored copy with its `desk:` id, and whether the phones have not seen it.
pub(crate) fn store(note: DeskNote) -> Option<(DeskNote, bool)> {
    with_state(|state| upsert_noting(state, note))
}

/// Another app posted `note` (`None`: one that is not mirrored).
pub(crate) fn added(note: Option<DeskNote>) {
    if let Some((note, fresh)) = note.and_then(store) {
        tell(&note, fresh);
    }
}

/// Sends a stored note on, unless the phones have it already.
pub(crate) fn tell(note: &DeskNote, fresh: bool) {
    if fresh {
        forward(note);
    } else {
        debug_log!("[Notifications] {} unchanged, not sent again", note.id);
    }
}

/// Changes where the note `id` came from (its server named it).
pub(crate) fn with_origin(id: &str, change: impl FnOnce(&mut Origin)) {
    with_state(|state| {
        if let Some(note) = state.notes.iter_mut().find(|note| note.id == id) {
            change(&mut note.origin);
        }
    });
}

/// Sends a new or changed notification to the phones, if its app is allowed.
fn forward(note: &DeskNote) {
    let allowed = allowed(&super::config::app_settings(), note);
    // App and id only: the text stays out of the journal.
    debug_log!(
        "[Notifications] {} from {}: {}",
        note.id,
        note.app_key,
        if allowed {
            "sent to the devices"
        } else {
            "not chosen, kept here"
        }
    );
    if allowed {
        to_phones(body_packet(note, false));
    }
}

/// Every note whose origin `matches` was closed here.
pub(crate) fn removed(matches: impl Fn(&Origin) -> bool) {
    let gone = with_state(|state| {
        let gone: Vec<DeskNote> = state
            .notes
            .iter()
            .filter(|note| matches(&note.origin))
            .cloned()
            .collect();
        state.notes.retain(|note| !matches(&note.origin));
        gone
    })
    .unwrap_or_default();
    let settings = super::config::app_settings();
    for note in &gone {
        debug_log!("[Notifications] {} closed here", note.id);
    }
    for note in gone.iter().filter(|note| allowed(&settings, note)) {
        to_phones(cancel_packet(&note.id));
    }
}

/// The phone dismissed `id`: closed here too, if it is still open.
pub(crate) fn close_from_phone(id: &str) {
    if !id.starts_with(ID_PREFIX) {
        return;
    }
    let Some(note) = with_state(|state| {
        let index = state.notes.iter().position(|note| note.id == id)?;
        Some(state.notes.remove(index))
    })
    .flatten() else {
        return;
    };
    debug_log!("[Notifications] {id} dismissed on the device: closing it here");
    // On a thread of its own, blocking: this runs on a peer's event worker,
    // where gio's async call panics (GTK owns the main context), and a hung
    // notification server (3 s) must not stall the desk-features jobs
    // (SYNC-6).
    let _ = std::thread::Builder::new()
        .name("desklink-notify-close".into())
        .spawn(move || desk_notes::close(&note.origin));
}

/// The phone `requester` dismissed `id`: every other ready phone drops its
/// copy too (NOTIF-10).
pub(crate) fn cancel_on_other_phones(id: &str, requester: &str) {
    if !id.starts_with(ID_PREFIX) {
        return;
    }
    let (id, requester) = (id.to_string(), requester.to_string());
    super::desk_features::run_later_reliably(move || {
        for device_id in super::desk_features::ready_devices() {
            if device_id != requester
                && super::features::peer_accepts(&device_id, PACKET_TYPE_NOTIFICATION)
            {
                super::desk_features::send(&device_id, &cancel_packet(&id));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markup_goes_and_a_plain_less_than_stays() {
        for (text, shown) in [
            ("<b>Hi</b> <a href=\"x\">you</a>", "Hi you"),
            ("I <3 you, see you at 5", "I <3 you, see you at 5"),
            ("a < b and c > d", "a < b and c > d"),
            ("cut <b", "cut <b"),
            ("one &lt; two", "one < two"),
        ] {
            assert_eq!(plain(text, 100), shown);
        }
    }

    /// gio's async calls panic on a thread that does not own the main
    /// context, and the daemon's threads never do (GTK owns it): a phone
    /// dismissing a desk notification killed the peer's event worker, and an
    /// async `close` on the monitor thread poisoned its lock.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_daemon_never_makes_an_async_bus_call() {
        fn scan(dir: &std::path::Path, found: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    scan(&path, found);
                } else if path.extension().is_some_and(|ext| ext == "rs")
                    && !crate::source_scan::is_test_file(&path)
                {
                    let text =
                        crate::source_scan::production(&std::fs::read_to_string(&path).unwrap());
                    for (number, line) in text.lines().enumerate() {
                        if line.contains("bus.call(") || line.contains("connection.call(") {
                            found.push(format!("{}:{}", path.display(), number + 1));
                        }
                    }
                    // Any other async gio call: a callback closure right after
                    // the cancellable (`close`, `flush`, `call_with_unix_fd_list`...).
                    let flat: String = text.split_whitespace().collect();
                    if flat.contains("Cancellable::NONE,|")
                        || flat.contains("Cancellable::NONE,move|")
                    {
                        found.push(format!(
                            "{}: async gio call with a callback",
                            path.display()
                        ));
                    }
                }
            }
        }
        let mut found = Vec::new();
        scan(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/device_links"),
            &mut found,
        );
        assert!(
            found.is_empty(),
            "async D-Bus calls off the main thread: {found:?}"
        );
    }

    #[test]
    fn only_allowed_apps_go_out_and_only_while_on() {
        let mut settings = super::super::config::AppSettings::default();
        let note = DeskNote {
            id: "desk:1".into(),
            app_key: "org.gnome.Calendar".into(),
            app_name: "Calendar".into(),
            title: "t".into(),
            text: String::new(),
            time: 0,
            origin: Origin::for_test(),
        };
        assert!(!allowed(&settings, &note), "off by default");
        settings.forward_notifications = true;
        assert!(!allowed(&settings, &note), "an app must be picked");
        settings.forward_apps.insert("org.gnome.Calendar".into());
        assert!(allowed(&settings, &note));
        settings.forward_notifications = false;
        assert!(!allowed(&settings, &note));

        let body = body_packet(&note, true);
        assert_eq!(body.get_str("id"), Some("desk:1"));
        assert_eq!(body.get_bool("silent"), Some(true));
        assert_eq!(body.get_bool("isClearable"), Some(true));
        let snapshot = snapshot_packet(&["desk:1".into()]);
        assert_eq!(snapshot.get_bool("snapshot"), Some(true));
        assert_eq!(cancel_packet("desk:1").get_bool("isCancel"), Some(true));
    }
}
