//! Feature health, desk side (`docs/HEALTH.md`): what this computer reports
//! of itself in `desklink.permissions` (`health` + `req`), and what stops a
//! feature here, as the `here` input of [`evaluate`]. Pure given [`Local`];
//! [`Local::now`] reads the process-wide facts.
//!
//! Everything is a report. Nothing here changes a setting.

use std::sync::{Arc, Mutex};

use crate::core::permissions::health::{Fix, Reported, Requirement};
use crate::platform::{Check, Level};

use super::model::Key;

/// What only the GTK thread can see, published by the window's tick
/// ([`publish_ui`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UiFacts {
    /// DeskLink's top-bar extension is off (and could be turned on).
    pub extension_off: bool,
    /// How many capability probes have finished: the report is sent again
    /// when a new one changed what the checks say.
    pub probes: u64,
}

static UI: Mutex<UiFacts> = Mutex::new(UiFacts {
    extension_off: false,
    probes: 0,
});

/// Keeps the GTK thread's facts. Whether they changed (the report is sent
/// again then).
pub fn publish_ui(facts: UiFacts) -> bool {
    let mut held = UI.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let changed = *held != facts;
    *held = facts;
    changed
}

/// This computer's state for one peer.
#[derive(Debug, Clone, Default)]
pub struct Local {
    /// The capability probe's rows (empty until it has run).
    pub checks: Arc<Vec<Check>>,
    pub ui: UiFacts,
    /// "Allow terminal access" for the peer.
    pub terminal_access: bool,
    /// A session password is set.
    pub password_set: bool,
}

impl Local {
    pub fn now(device_id: &str) -> Self {
        Self {
            checks: crate::platform::report().unwrap_or_default(),
            ui: *UI.lock().unwrap_or_else(|poisoned| poisoned.into_inner()),
            terminal_access: crate::device_links::config::terminal_access_allowed(device_id),
            password_set: crate::device_links::config::app_settings()
                .session_password
                .is_some(),
        }
    }

    fn level(&self, id: &str) -> Option<Level> {
        self.checks
            .iter()
            .find(|check| check.id == id)
            .map(|check| check.level)
    }

    fn missing(&self, id: &str) -> bool {
        self.level(id) == Some(Level::Missing)
    }

    fn stale(&self, id: &str) -> bool {
        self.checks.iter().any(|check| {
            check.id == id
                && check.level != Level::Ok
                && crate::device_links::portal_health::is_stale_words(&check.detail)
        })
    }

    fn installable(&self, id: &str) -> bool {
        self.checks
            .iter()
            .any(|check| check.id == id && check.install.is_some())
    }
}

fn row(id: &str, fix: Option<Fix>) -> Requirement {
    let base = Requirement::get(id).expect("a row of the closed table");
    Requirement { fix, ..base }
}

/// What is unmet here, by feature (`None`: the whole computer). `for_peer`
/// adds what only the peer's report needs (its own terminal access, which
/// `here` already knows as the grant).
fn problems(local: &Local, for_peer: bool) -> Vec<(Option<Key>, Requirement)> {
    let mut out = Vec::new();
    if local.level("notifications").is_some_and(|l| l != Level::Ok) {
        // The desk cannot open a notification setting: words only.
        out.push((None, row("os.notifications", None)));
    }
    if local.ui.extension_off {
        out.push((None, row("extension.top_bar", Some(Fix::ExtensionEnable))));
    }
    // Two different jobs: the peer looks at this screen (needs a capture),
    // this computer shows the peer's (needs a decoder and a sink). Neither
    // needs sound, which only leaves the picture silent.
    let screen = if for_peer && local.stale("share") {
        Some(row("portal.screencast", Some(Fix::PortalRestart)))
    } else if for_peer && local.missing("share") {
        let install = local.installable("share").then_some(Fix::InstallGstreamer);
        Some(if install.is_some() {
            row("media.gstreamer", install)
        } else {
            row("portal.missing", None)
        })
    } else if local.missing("link") || (!for_peer && local.missing("view")) {
        let fix = (local.installable("link") || local.installable("view"))
            .then_some(Fix::InstallGstreamer);
        Some(row("media.gstreamer", fix))
    } else {
        None
    };
    out.extend(screen.map(|req| (Some(Key::Screen), req)));
    if local.stale("glide") {
        out.push((
            Some(Key::Glide),
            row("portal.input_capture", Some(Fix::PortalRestart)),
        ));
    } else if local.missing("glide") {
        let fix = local.installable("glide").then_some(Fix::InstallPortal);
        out.push((Some(Key::Glide), row("portal.missing", fix)));
    }
    if local.terminal_access && !local.password_set {
        out.push((
            Some(Key::Terminals),
            row("password.session", Some(Fix::PasswordSet)),
        ));
    }
    if for_peer && !local.terminal_access {
        out.push((
            Some(Key::Terminals),
            row("terminal.access", Some(Fix::TerminalAccess)),
        ));
    }
    out
}

/// The `req` entries this computer reports to a peer.
pub fn reports(local: &Local) -> Vec<Reported> {
    problems(local, true)
        .into_iter()
        .map(|(feature, req)| Reported::of(req, feature))
        .collect()
}

/// What stops `key` on this computer: the `here` of `evaluate`.
pub fn here_for(local: &Local, key: Key) -> Vec<Requirement> {
    problems(local, false)
        .into_iter()
        .filter(|(feature, req)| {
            *feature == Some(key) || (feature.is_none() && is_for(req.id, key))
        })
        .map(|(_, req)| req)
        .collect()
}

/// Device-wide problems that block one feature: no notification server
/// blocks the phone's notifications showing here.
fn is_for(id: &str, key: Key) -> bool {
    id == "os.notifications" && key == Key::Notifications
}

/// The desk's `health` and `req` on a `desklink.permissions` packet, with
/// the `rev` recomputed over them.
pub fn add_to_packet(
    packet: &mut crate::device_links::packet::NetworkPacket,
    local: &Local,
    answers: &[crate::device_links::fix_ask::Answer],
) {
    packet.set("health", crate::core::permissions::health::SCHEMA);
    packet.set(
        "req",
        crate::core::permissions::health::req_to_value(&reports(local)),
    );
    if !answers.is_empty() {
        packet.set(
            "ans",
            crate::device_links::fix_ask::answers_to_value(answers),
        );
    }
    let rev = crate::core::sync::rev_of(std::slice::from_ref(packet), &[]);
    packet.set("rev", rev);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_links::packet::NetworkPacket;
    use serde_json::json;

    fn check(id: &'static str, level: Level, detail: &str) -> Check {
        Check {
            id,
            title: "t",
            level,
            detail: detail.into(),
            install: None,
            tech: String::new(),
        }
    }

    fn local(checks: Vec<Check>) -> Local {
        Local {
            checks: Arc::new(checks),
            ..Local::default()
        }
    }

    fn ids(local: &Local) -> Vec<(String, String, Option<String>)> {
        reports(local)
            .into_iter()
            .map(|r| {
                (
                    r.feature.map_or("*".into(), |k| k.wire().to_string()),
                    r.id,
                    r.fix.map(|f| f.wire()),
                )
            })
            .collect()
    }

    #[test]
    fn a_healthy_computer_reports_only_the_terminal_switch() {
        let local = local(vec![check("share", Level::Ok, "")]);
        assert_eq!(
            ids(&local),
            [(
                "terminals".into(),
                "terminal.access".into(),
                Some("terminal:access".into())
            )]
        );
        assert!(here_for(&local, Key::Terminals).is_empty());
    }

    #[test]
    fn what_is_missing_here_is_reported_by_feature_and_blocks_it() {
        let mut l = local(vec![
            check("notifications", Level::Missing, ""),
            check("share", Level::Missing, ""),
            check("glide", Level::Missing, ""),
        ]);
        l.ui.extension_off = true;
        l.terminal_access = true;
        let got = ids(&l);
        for want in [
            ("*", "os.notifications", None),
            ("*", "extension.top_bar", Some("extension:enable")),
            ("screen", "portal.missing", None),
            ("glide", "portal.missing", None),
            ("terminals", "password.session", Some("password:set")),
        ] {
            let want = (
                want.0.to_string(),
                want.1.to_string(),
                want.2.map(String::from),
            );
            assert!(got.contains(&want), "{want:?} in {got:?}");
        }
        assert!(!got.iter().any(|(_, id, _)| id == "terminal.access"));
        let blockers: Vec<&str> = here_for(&l, Key::Notifications)
            .iter()
            .map(|r| r.id)
            .collect();
        assert_eq!(blockers, ["os.notifications"]);
        assert!(
            here_for(&l, Key::Clipboard).is_empty(),
            "the extension blocks no feature"
        );
    }

    #[test]
    fn the_screen_is_blocked_only_by_what_that_direction_needs() {
        let blocked = |id| {
            let l = local(vec![check(id, Level::Missing, "")]);
            (
                !here_for(&l, Key::Screen).is_empty(),
                ids(&l).iter().any(|(feature, ..)| feature == "screen"),
            )
        };
        // (this computer shows the phone's, the phone looks at this one)
        assert_eq!(blocked("sound"), (false, false));
        assert_eq!(blocked("share"), (false, true));
        assert_eq!(blocked("view"), (true, false));
        assert_eq!(blocked("link"), (true, true));
    }

    #[test]
    fn a_stale_portal_is_the_restart_fix_not_an_install() {
        let stale = crate::device_links::portal_health::stale_words();
        let l = local(vec![check("glide", Level::Missing, stale)]);
        let got = ids(&l);
        assert!(got.contains(&(
            "glide".into(),
            "portal.input_capture".into(),
            Some("portal:restart".into())
        )));
    }

    #[test]
    fn every_reported_row_is_in_the_closed_table() {
        let mut l = local(vec![
            check("notifications", Level::Missing, ""),
            check("share", Level::Missing, ""),
            check("link", Level::Missing, ""),
            check("glide", Level::Missing, ""),
        ]);
        l.ui.extension_off = true;
        for (_, id, _) in ids(&l) {
            assert!(Requirement::get(&id).is_some(), "{id}");
        }
    }

    #[test]
    fn the_packet_says_health_and_req_and_the_rev_follows_them() {
        let mut a = NetworkPacket::new("desklink.permissions");
        add_to_packet(&mut a, &local(vec![]), &[]);
        assert_eq!(a.body["health"], 1);
        assert_eq!(a.body["req"][0]["id"], "terminal.access");
        let mut b = NetworkPacket::new("desklink.permissions");
        let mut l = local(vec![]);
        l.ui.extension_off = true;
        add_to_packet(&mut b, &l, &[]);
        assert_ne!(a.get_str("rev"), b.get_str("rev"));
    }

    #[test]
    fn a_peers_req_is_kept_and_an_old_peer_has_none() {
        use crate::device_links::permissions::store;
        let report = |extra: serde_json::Value| {
            let mut p = NetworkPacket::new("desklink.permissions");
            p.set("grants", json!({"notifications": "on"}));
            p.set("blocked", json!({}));
            for (k, v) in extra.as_object().unwrap() {
                p.set(k, v.clone());
            }
            p
        };
        let new = "health-test-new";
        let old = "health-test-old";
        assert!(store::on_packet(
            new,
            &report(json!({"health": 1, "req": [
                {"f": "notifications", "id": "os.listener", "r": "service_off", "fix": "open:listener"},
                {"f": "bogus", "id": "x"}
            ]}))
        ));
        assert!(store::on_packet(
            old,
            &report(json!({"req": [{"f": "*", "id": "x"}]}))
        ));
        assert!(store::req_of(new).len() == 1);
        assert_eq!(
            store::req_of(new).len(),
            1,
            "the malformed entry is dropped"
        );
        assert!(store::req_of(old).is_empty());
        store::forget(new);
        store::forget(old);
    }
}
