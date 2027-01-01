//! Everything this desk keeps *per phone*, forgotten in one place.
//!
//! A phone is unpaired from the phone's side, from this desk, replaced by a
//! reinstall, or comes back with a new identity: each of those used to clean
//! some of the stores and not others (a remote unpair skipped the addresses
//! and the revs, and contacts came back empty). They all call
//! [`forget_peer`] now, and a test keeps the list of stores complete.

/// Forgets every in-memory record this desk holds for `device_id` (what it
/// proved, what it was sent, what was remembered of it). The pairing record
/// itself, and its files, are the trust store's own business
/// (`Config::untrust_device`).
pub(crate) fn forget_peer(device_id: &str) {
    crate::device_links::webrtc::transfer_board::finish_device(
        device_id,
        "The device was unpaired",
    );
    // First: whichever side unpaired, paired again it must be allowed anew by an administrator.
    if let Some(full) = crate::platform::Platform::current().full_control {
        full.forget(device_id);
    }
    forget_identity_state(device_id);
    forget_live_and_connection_state(device_id);
}

/// What must not survive a new identity behind the same id (a changed
/// certificate): consents, nonces, back-off and records held in memory or in
/// the transfer store. Plain memory and files only: it never waits on another
/// thread, so it may run under the configuration lock.
pub(crate) fn forget_identity_state(device_id: &str) {
    use crate::device_links::{daemon, glide, mpris, webrtc};
    webrtc::transfer_manager::forget_device(device_id);
    webrtc::file_lane::forget_peer(device_id);
    crate::device_links::folders::forget_device(device_id);
    crate::device_links::unlock::forget(device_id);
    glide::forget_phone(device_id);
    crate::device_links::asks::forget(device_id);
    crate::device_links::fix_ask::forget(device_id);
    crate::device_links::introductions::forget_peer(device_id);
    crate::device_links::permissions::store::forget(device_id);
    crate::device_links::walk_away::forget(device_id);
    crate::device_links::dnd::forget(device_id);
    mpris::forget_art_sent(device_id);
    mpris::forget_latest(device_id);
    daemon::clipboard::forget_sent_to(device_id);
    crate::device_links::dial_recents::clear(device_id);
}

/// The rest of [`forget_peer`]: ends live shares (which waits on the main
/// loop: never under the configuration lock), and drops what was learned of
/// the connection.
fn forget_live_and_connection_state(device_id: &str) {
    use crate::device_links::{daemon, features, session_lock, sync, webrtc};
    webrtc::terminal_bridge::revoke_device(device_id);
    webrtc::coordinator::drop_parked_share(device_id);
    crate::device_links::calls::hold_media(device_id, false);
    crate::device_links::calls::give_back(device_id);
    webrtc::coordinator::forget_liveness(device_id);
    daemon::discovery::forget_addresses(device_id);
    daemon::file_transfer::forget_waiting(device_id);
    daemon::pairing_commands::forget_proven(device_id);
    daemon::pairing_commands::forget_rechecks(device_id);
    daemon::packet_handler::forget_links(device_id);
    daemon::state::forget_error_time(device_id);
    daemon::state::forget_art_requests(device_id);
    crate::device_links::desk_features::forget_declined(device_id);
    sync::forget_device(device_id);
    session_lock::forget_unlock(device_id);
    crate::device_links::gallery::forget(device_id);
    features::forget_peer_profile(device_id);
    super::caps::forget_peer(device_id);
    super::relay_link::client::forget_peer(device_id);
    webrtc::audio_session::end_all(device_id);
    webrtc::capture::end(device_id);
    webrtc::remote_session::forget(device_id);
    webrtc::screen::clear_stream(device_id);
    webrtc::screen::forget_parked(device_id);
    crate::device_links::contacts::forget(device_id);
    crate::device_links::notes::forget_peer(device_id);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every `static` map or set keyed by a device id in the sources is either
    /// cleared by [`forget_peer`] (listed in `FORGOTTEN`) or deliberately not
    /// (`KEPT`, with the reason). A new store fails this test until it is
    /// listed, which is how a forgotten one is noticed.
    #[cfg(target_os = "linux")]
    #[test]
    fn every_per_device_store_is_forgotten_or_kept_on_purpose() {
        const FORGOTTEN: &[&str] = &[
            "core/sync.rs:STATE",
            "device_links/calls.rs:HERE",
            "device_links/folders/space.rs:HELD",
            "device_links/notes/att_hub.rs:HUB",
            "device_links/daemon/state.rs:ASKED",
            "device_links/mpris.rs:ART_SENT",
            "device_links/mpris.rs:LATEST",
            "device_links/webrtc/transfer_manager/store.rs:CANCELLED",
            "device_links/features/registry.rs:PROFILES",
            "device_links/webrtc/remote_session/mod.rs:SESSIONS",
            "device_links/webrtc/screen/inbound.rs:STREAMS",
            "device_links/webrtc/coordinator/ice_setup.rs:USED",
            "device_links/webrtc/coordinator/liveness.rs:DOZING",
            "device_links/daemon/pairing_commands.rs:PROVEN",
            "device_links/daemon/pairing_commands.rs:WAITING",
            "device_links/daemon/packet_handler.rs:LINKS",
            "device_links/webrtc/coordinator/liveness.rs:HEARD",
            "device_links/webrtc/screen/inbound.rs:PARKED",
            "device_links/webrtc/coordinator/liveness.rs:PROBE_NOW",
            "device_links/webrtc/coordinator/liveness.rs:ASAP",
            "device_links/webrtc/coordinator/liveness.rs:SENT",
            "device_links/webrtc/coordinator/liveness.rs:FAILED",
            "device_links/webrtc/coordinator/liveness.rs:LEAVING",
            "device_links/webrtc/coordinator/recovery.rs:STREAKS",
            "device_links/webrtc/coordinator/desktop_share.rs:PARKED",
            "device_links/glide/mod.rs:ALLOWED",
            "device_links/asks.rs:ASKS",
            "device_links/fix_ask.rs:SENT",
            "device_links/fix_ask.rs:RECEIVED",
            "device_links/fix_ask.rs:PROBLEMS",
            "device_links/asks.rs:REPORTS",
            "device_links/permissions/store.rs:PEERS",
            "device_links/caps.rs:PEERS",
            "device_links/relay_link/client.rs:REFUSALS",
            "core/introductions/mod.rs:BOOK",
            "device_links/daemon/discovery.rs:KNOWN",
            "device_links/daemon/discovery.rs:PERSISTED",
            "device_links/daemon/clipboard.rs:LAST_SENT_BY_DEVICE",
            "device_links/webrtc/audio_session.rs:SESSIONS",
            "device_links/webrtc/capture.rs:SESSIONS",
            "device_links/webrtc/terminal_bridge/registry.rs:BRIDGES",
            "device_links/calls.rs:HOLD",
            "device_links/contacts.rs:STORE",
            "device_links/contacts.rs:ANSWERS",
            "device_links/daemon/discovery.rs:BOOK",
            "device_links/daemon/state.rs:ERROR_AT",
            "device_links/dnd.rs:ENGINE",
            "device_links/folders/mod.rs:REFUSED",
            "device_links/folders/mod.rs:WANTED",
            "device_links/gallery.rs:LEDGER",
            "device_links/session_lock.rs:LOCK",
            "device_links/walk_away.rs:WATCH",
            "device_links/webrtc/file_lane.rs:GRANTS",
            "device_links/webrtc/file_lane.rs:PENALTIES",
            "device_links/webrtc/transfer_board.rs:BOARD",
        ];
        const KEPT: &[&str] = &[
            // An unpair nobody heard: answered on the device's next identity,
            // bounded in age and count, cleared by a pairing. `forget_peer`
            // runs inside the unpair that records it, so it must outlive it.
            "device_links/daemon/pairing_commands.rs:OWED",
            // Windows and widgets (they close with their device's page).
            // The phone-screen windows' polls: weak, gone with the window.
            "remote_control.rs:TICKS",
            // Notes' colours, reminders and saved searches: keyed by note id,
            // not by phone; they go when their note does (`Local::prune`).
            "present/notes/local.rs:LOCAL",
            // Notes attachments, keyed by content hash (not by phone): what a
            // blob's transfer shows, the plaintext copies a send reads (removed
            // when it is acknowledged, when the link ends, or a day on), and the
            // open note's manifest, sizes and pictures. The sessions, which are
            // per phone, are forgotten (`notes::forget_peer` closes them).
            "device_links/notes/att_hub.rs:COPIES",
            "device_links/notes/att_hub.rs:STATUS",
            "window/notes_editor/att.rs:DIMS",
            "window/notes_editor/att.rs:ENTRIES",
            "remote_control.rs:OPEN_WINDOWS",
            "shell_dbus/model.rs:LIVE_SINCE",
            // The device card preview's last drawn battery level and link
            // state, per device: UI state of a few bytes, redrawn on the next look.
            "window/overview/preview.rs:KEPT",
            // Who owns a bus name (the Shell, KRunner): not a device's.
            "shell_dbus/clients.rs:OWNERS",
            "window/calls.rs:ANSWERED_HERE",
            "window/transfers/cards.rs:SHOWN",
            "window/transfers/cards.rs:FAILED",
            "window/transfers/cards.rs:WAITING",
            // Which Home column each card sat in (ids only): a layout memory
            // for the window, harmless when a phone is gone.
            // Phones we asked to pair, and ones that did not accept: dropped
            // when they pair, after two minutes, or with the window.
            "window/pairing.rs:WATCH",
            // Owned by the live share/negotiation, ended by the peer's reset.
            "device_links/webrtc/coordinator/desktop_share.rs:RETIRING",
            "device_links/webrtc/coordinator/desktop_share.rs:SERVICES",
            "device_links/webrtc/coordinator/recovery.rs:STARTING",
            // A share waiting for the portal's answer; its guard ends the entry when the worker does.
            "device_links/webrtc/coordinator/desktop_share.rs:WAITING",
            "device_links/webrtc/coordinator/recovery.rs:LAST",
            // Accessibility holders: a phone's entry goes with its control grant,
            // which unpairing forgets (`set_remote_desktop_token(None)`).
            "device_links/webrtc/text_focus.rs:STATE",
            // Keyed by Bluetooth address; `calls::give_back` disconnects it.
            "bluetooth_calls.rs:CARRYING",
            // Throttles that expire by themselves.
            "device_links/daemon/discovery.rs:LAST",
            // A lock-state answer in flight: its thread removes the entry
            // when it has answered.
            "device_links/daemon/packet_handler.rs:LOCK_ANSWERS",
            // When each unpaired card was last heard from: bounded (cleared at 1024), and only
            // decides which card makes room.
            "device_links/daemon/state.rs:UNTRUSTED_SEEN",
            // History keeps names of phones that are gone, on purpose.
            "device_links/connection_log.rs:NAMES",
            "device_links/connection_log.rs:READY",
            // The trust store's own mirrors.
            "device_links/config/settings.rs:MIRROR",
            "device_links/config/settings.rs:TOKENS",
            // A snapshot being assembled; times out.
            "device_links/contacts.rs:PENDING",
            // A marker that a deleted book must not come back from a late
            // reply; cleared by the phone's next snapshot.
            "device_links/contacts.rs:FORGOTTEN",
            // Rebuilt from the transfer board's rows at every sample, which
            // `finish_device` has emptied.
            "present/progress.rs:TRACKER",
            // Monitors by output name, each removed with the share that made it.
            "device_links/webrtc/wlr_extend.rs:MADE",
            // The daemon's own device table, not a record of a phone.
            "device_links/desk_features.rs:DAEMON",
            // Keyed by app, and by D-Bus sender/serial: not by phone.
            "device_links/desk_notifications.rs:STATE",
            "device_links/desk_notes.rs:PENDING",
            // Keyed by media player.
            "device_links/mpris.rs:SHOWN",
            // A settle thread's own entry: it removes it when it ends.
            "device_links/mpris.rs:SETTLING",
            // Terminal sessions outlive their phone while DeskLink runs, by
            // design.
            "device_links/pty/registry.rs:REGISTRY",
            // Registered receivers leave with their transfer manager; the
            // open-lane counts are balanced by `lane_closed`.
            "device_links/webrtc/file_lane.rs:REGISTRY",
            // Keyed by verb, and the page's own browsing state (the thread's
            // UI).
            "send_to.rs:LIMITER",
            "window/bucket/browse.rs:BROWSE",
        ];
        /// A map or set keyed by a device id, or by a tuple starting with one.
        fn keyed(text: &str) -> bool {
            ["HashMap", "HashSet", "BTreeMap", "BTreeSet"]
                .iter()
                .any(|kind| {
                    text.contains(&format!("{kind}<String"))
                        || text.contains(&format!("{kind}<(String"))
                })
        }
        /// Whether `struct <name>` in `text` holds a device-keyed map or set.
        fn struct_holds_keyed(text: &str, name: &str) -> bool {
            let Some(start) = text
                .find(&format!("struct {name} "))
                .or_else(|| text.find(&format!("struct {name}\n")))
            else {
                return false;
            };
            let body = text[start..].split("\n}").next().unwrap_or_default();
            keyed(body)
        }
        fn scan(dir: &std::path::Path, root: &std::path::Path, found: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    scan(&path, root, found);
                } else if path.extension().is_some_and(|ext| ext == "rs")
                    && !crate::source_scan::is_test_file(&path)
                {
                    let text =
                        crate::source_scan::production(&std::fs::read_to_string(&path).unwrap());
                    let mut lines = text.lines().peekable();
                    while let Some(line) = lines.next() {
                        let trimmed = line.trim_start();
                        let Some(rest) = trimmed
                            .strip_prefix("static ")
                            .or_else(|| trimmed.strip_prefix("pub static "))
                            .or_else(|| trimmed.strip_prefix("pub(crate) static "))
                            .or_else(|| trimmed.strip_prefix("pub(super) static "))
                        else {
                            continue;
                        };
                        // The type may continue on the next line.
                        let mut declaration = rest.to_string();
                        if !declaration.contains('<') {
                            continue;
                        }
                        if !declaration.contains('=') {
                            if let Some(next) = lines.peek() {
                                declaration.push_str(next);
                            }
                        }
                        // `Mutex<Penalties>`: a struct of this file that holds the map.
                        let wrapped = declaration.split(['<', '>', ' ', ',', '=']).any(|word| {
                            word.starts_with(|c: char| c.is_ascii_uppercase())
                                && !word.chars().all(|c| c.is_ascii_uppercase() || c == '_')
                                && struct_holds_keyed(&text, word)
                        });
                        if keyed(&declaration) || wrapped {
                            let name = rest.split(':').next().unwrap_or_default().trim();
                            let relative = path.strip_prefix(root).unwrap();
                            found.push(format!("{}:{name}", relative.display()));
                        }
                    }
                }
            }
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found = Vec::new();
        scan(&root, &root, &mut found);
        // The core crate's sources are `core/src/x.rs`, listed as `core/x.rs`.
        let core_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("core")
            .join("src");
        let mut in_core = Vec::new();
        scan(&core_root, &core_root, &mut in_core);
        found.extend(in_core.into_iter().map(|name| format!("core/{name}")));
        found.sort();
        let mut known: Vec<&str> = FORGOTTEN.iter().chain(KEPT).copied().collect();
        known.sort_unstable();
        let unlisted: Vec<_> = found
            .iter()
            .filter(|name| !known.contains(&name.as_str()))
            .collect();
        assert!(
            unlisted.is_empty(),
            "per-device stores not listed in forget_peer's test: {unlisted:?}"
        );
        // And the lists name only stores that exist.
        let stale: Vec<_> = known
            .iter()
            .filter(|name| !found.iter().any(|f| f == *name))
            .collect();
        assert!(stale.is_empty(), "listed but not found: {stale:?}");
    }

    /// What was remembered of a phone is gone after `forget_peer`, whatever
    /// way it was unpaired.
    #[test]
    fn forgetting_a_peer_clears_what_it_proved_and_what_was_remembered() {
        let id = format!("phone-forget-{}", uuid::Uuid::new_v4().simple());
        // A rev, a proved password, a doze report and a glide report.
        let mut snapshot = crate::device_links::packet::NetworkPacket::new("desklink.contacts");
        snapshot.set("rev", "R1");
        crate::device_links::sync::note_received(&id, Some("inst"), "contacts", &snapshot);
        let mut beat = crate::device_links::packet::NetworkPacket::new("desklink.heartbeat");
        beat.set("dozing", true);
        beat.set("leaving", true);
        crate::device_links::webrtc::coordinator::note_heartbeat(&id, &beat);
        let mut allowed =
            crate::device_links::packet::NetworkPacket::new("desklink.shareinputdevices");
        allowed.set("allowed", true);
        crate::device_links::glide::on_phone_packet(&id, &allowed);
        assert!(crate::device_links::webrtc::coordinator::is_dozing(&id));
        assert!(crate::device_links::webrtc::coordinator::is_leaving(&id));
        assert_eq!(crate::device_links::glide::phone_allows(&id), Some(true));
        forget_peer(&id);
        let holds = crate::device_links::sync::have_packet(&id, Some("inst"))
            .body
            .get("have")
            .and_then(|have| have.as_object())
            .is_some_and(|have| !have.is_empty());
        assert!(!holds);
        assert!(!crate::device_links::webrtc::coordinator::is_dozing(&id));
        assert!(!crate::device_links::webrtc::coordinator::is_leaving(&id));
        assert_eq!(crate::device_links::glide::phone_allows(&id), None);
    }
}
