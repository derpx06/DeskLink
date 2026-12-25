//! Tests of the window: page rules, device listing, toasts, errors, saved-in
//! words, layout and the debug verbs, partly on a real GTK display (Xvfb).

#[test]
fn a_remembered_window_size_is_read_only_when_sane() {
    assert_eq!(
        super::parse_window_size("1180 760 0"),
        Some((1180, 760, false))
    );
    assert_eq!(
        super::parse_window_size("900 600 1\n"),
        Some((900, 600, true))
    );
    assert_eq!(super::parse_window_size("10 10 0"), None);
    assert_eq!(super::parse_window_size("wide"), None);
    assert_eq!(super::parse_window_size(""), None);
}

#[test]
fn pairing_errors_are_said_in_plain_words_and_the_reinstall_hint_is_right() {
    for (raw, needle) in [
        (
            "Trusted device certificate changed",
            "pair it again by scanning the QR code",
        ),
        ("The QR pairing code expired", "Scan the new one"),
        ("No QR pairing code is active", "Open the pairing QR code"),
        ("Invalid QR pairing proof", "not from this computer"),
    ] {
        let (words, _) = super::friendly_error(raw);
        assert!(words.contains(needle), "{raw}: {words}");
        assert!(
            !words.to_lowercase().contains("unpair"),
            "never tells the user to unpair first: {words}"
        );
    }
    assert!(
        super::friendly_error("Trusted device certificate changed").1,
        "shown as a banner"
    );
}

use super::*;

/// A press anywhere holds every redraw until it is released, so the
/// button under the pointer is still the one released on (the owner's
/// "clicks don't work"). (Skipped without a display.)
#[test]
fn nothing_is_redrawn_between_press_and_release() {
    crate::test_display::run(|| {
        let resources = crate::load_resources().expect("the bundled resources");
        gio::resources_register(&resources);
        let app = adw::Application::builder()
            .application_id("derx06.desklink.com.test")
            .build();
        let window = DesklinkWindow::new(&app);
        let (daemon, _commands) = DaemonHandle::detached();
        daemon.set_load_state_for_tests(crate::device_links::daemon::handle::LOAD_KNOWN);
        window.set_daemon(daemon);
        let phone = debug_fake_device("paired", "Pixel 9");
        let id = phone.id.clone();
        window.imp().fake_devices.borrow_mut().push(phone);
        window.select_device(&id);
        window.present();
        let pump = || {
            let context = glib::MainContext::default();
            for _ in 0..30 {
                while context.iteration(false) {}
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        };
        pump();
        window.refresh_devices();
        pump();
        let drawn = || window.imp().snapshots.borrow().contains_key("home");
        assert!(drawn(), "Home is drawn");
        window.imp().snapshots.borrow_mut().clear();
        window.imp().pointer_held.set(true);
        window.refresh_devices();
        assert!(!drawn(), "held: nothing is redrawn");
        window.imp().pointer_held.set(false);
        window.refresh_devices();
        assert!(drawn(), "released: redrawn");
    });
}

/// The "This phone's identity changed" notice is a banner that stays
/// until the situation does, with one button, Details, which opens the
/// raw error to read or copy. (Skipped without a display.)
#[test]
fn the_identity_notice_is_a_banner_whose_details_button_shows_the_error() {
    crate::test_display::run(|| {
        let resources = crate::load_resources().expect("the bundled resources");
        gio::resources_register(&resources);
        let app = adw::Application::builder()
            .application_id("derx06.desklink.com.test")
            .build();
        let window = DesklinkWindow::new(&app);
        let (daemon, _commands) = DaemonHandle::detached();
        window.set_daemon(daemon);
        let raw = "Trusted device certificate changed";
        window.report_error(raw, false);
        let banner = &window.imp().error_banner;
        assert!(banner.is_revealed(), "a lasting state is a banner");
        assert!(banner.title().contains("identity changed"));
        assert_eq!(banner.button_label().as_deref(), Some("Details"));
        banner.emit_by_name::<()>("button-clicked", &[]);
        let dialog = window
            .visible_dialog()
            .and_downcast::<adw::AlertDialog>()
            .expect("Details opens the error");
        assert_eq!(dialog.heading().as_deref(), Some("Error details"));
        assert!(dialog.body().contains("identity changed"));
        dialog.close();
    });
}

/// A standing problem stays in the banner, comes back at every poll after
/// an error has had the banner, and goes only when dismissed or fixed.
#[test]
fn a_standing_problem_stays_in_the_banner_until_it_is_dismissed_or_fixed() {
    use crate::platform::{evaluate, Probe};
    let _held = crate::platform::TEST_REPORT
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    crate::test_display::run(|| {
        let resources = crate::load_resources().expect("the bundled resources");
        gio::resources_register(&resources);
        let app = adw::Application::builder()
            .application_id("derx06.desklink.com.test")
            .build();
        let window = DesklinkWindow::new(&app);
        let banner = window.imp().error_banner.clone();
        let broken = |writable: bool, plugins: bool| {
            let mut probe = Probe {
                config_writable: writable,
                ..Probe::default()
            };
            if plugins {
                probe.elements = ["webrtcbin", "dtlsdec", "dtlssrtpenc", "nicesrc"]
                    .map(String::from)
                    .into();
            }
            crate::platform::set_report_for_tests(evaluate(&probe));
        };
        // A read-only home: shown on Home, and still shown at the next poll.
        broken(false, true);
        window.imp().page.replace("notes".into());
        assert!(!window.assert_sticky_notice(), "other pages stay quiet");
        assert!(!banner.is_revealed());
        window.imp().page.replace("home".into());
        assert!(window.assert_sticky_notice());
        assert!(banner.is_revealed() && banner.title().contains("configuration folder"));
        assert_eq!(banner.button_label().as_deref(), Some("Dismiss"));
        assert!(window.assert_sticky_notice(), "asserted again");
        // An error takes the banner; the problem waits, then returns.
        window.report_error("Trusted device certificate changed", false);
        assert!(banner.title().contains("identity changed"));
        assert!(!window.assert_sticky_notice(), "does not replace an error");
        assert!(banner.title().contains("identity changed"));
        banner.set_revealed(false);
        assert!(window.assert_sticky_notice(), "back once the error is gone");
        // Dismissed by the person: gone for this run.
        banner.emit_by_name::<()>("button-clicked", &[]);
        assert!(!banner.is_revealed());
        assert!(!window.assert_sticky_notice());
        assert!(!banner.is_revealed());
        // Another problem still shows, and a fix hides its banner.
        broken(true, false);
        assert!(window.assert_sticky_notice());
        assert!(banner.title().contains("Devices cannot connect"));
        // What to install is behind the button, never in the words.
        assert!(!banner.title().contains("Install:") && !banner.title().contains("sudo"));
        // The button copies a command only where this machine's package family has one (Alpine,
        // Void and the like are not in the table: they get "Dismiss" and no hint).
        let has_command =
            crate::platform::sticky_notice().is_some_and(|(_, _, command)| command.is_some());
        assert_eq!(banner.title().contains(INSTALL_HINT), has_command);
        assert_eq!(
            banner.button_label().as_deref(),
            Some(if has_command {
                "Copy command"
            } else {
                "Dismiss"
            })
        );
        broken(true, true);
        assert!(!window.assert_sticky_notice());
        assert!(!banner.is_revealed());
        crate::platform::clear_report_for_tests();
    });
}

/// A label that is cut short gives its whole text on hover; one that
/// wraps is never cut. (Needs a display.)
#[test]
fn cut_labels_give_their_whole_text_and_wrapped_ones_are_never_cut() {
    crate::test_display::run(|| {
        let cut = ellipsized("A long name that may not fit", &[]);
        assert_eq!(cut.ellipsize(), gtk::pango::EllipsizeMode::End);
        assert!(cut.has_tooltip(), "the whole text is there to hover");
        let words = wrapped("A reason the person must read in full", &[]);
        assert!(words.wraps());
        assert_eq!(words.ellipsize(), gtk::pango::EllipsizeMode::None);
    });
}

use crate::device_links::device_info::DeviceInfo;
use crate::device_links::packet::{PACKET_TYPE_MOUSEPAD_REQUEST, PACKET_TYPE_PING};

fn phone() -> DeviceView {
    let info = DeviceInfo {
        id: "0123456789abcdef0123456789abcdef".to_string(),
        name: "Phone".to_string(),
        device_type: "phone".to_string(),
        protocol_version: 9,
        incoming_capabilities: vec![PACKET_TYPE_PING.to_string()],
        outgoing_capabilities: Vec::new(),
        caps: Vec::new(),
        instance_id: None,
        app_version: None,
    };
    DeviceView::from_info(&info, "127.0.0.1".to_string(), true)
}

#[test]
fn a_fallback_choice_gives_way_to_a_reachable_phone_but_a_chosen_one_stays() {
    let with = |id: &str, reachable: bool| {
        let mut device = phone();
        device.id = id.to_string();
        device.status = if reachable {
            DeviceStatus::Paired
        } else {
            DeviceStatus::Unreachable
        };
        device
    };
    let s = |id: &str| Some(id.to_string());
    // F1: the remembered id is stale; the emulator is up first, unreachable.
    let start = [with("emu", false), with("realme", false)];
    assert_eq!(device_to_show(Some("stale"), None, &start), s("emu"));
    let up = [with("emu", false), with("realme", true)];
    assert_eq!(device_to_show(Some("stale"), Some("emu"), &up), s("realme"));
    // An empty first list does not lose the remembered phone.
    assert_eq!(device_to_show(Some("realme"), None, &[]), None);
    assert_eq!(device_to_show(Some("realme"), None, &start), s("realme"));
    // The person's choice is never overridden, reachable or not.
    assert_eq!(device_to_show(Some("emu"), Some("emu"), &up), s("emu"));
    // A reachable fallback is kept; nothing reachable keeps the current one.
    let both = [with("a", true), with("b", true)];
    assert_eq!(device_to_show(None, Some("b"), &both), s("b"));
    let none = [with("a", false), with("b", false)];
    assert_eq!(device_to_show(None, Some("b"), &none), s("b"));
    // The chosen phone was unpaired: the fallback again.
    assert_eq!(device_to_show(Some("gone"), Some("gone"), &up), s("realme"));
}

#[test]
fn feature_tiles_require_both_a_local_sender_and_peer_receiver() {
    let device = phone();
    assert!(can_send_feature(&device, PACKET_TYPE_PING));
    assert!(!can_send_feature(&device, PACKET_TYPE_MOUSEPAD_REQUEST));
}

/// The phone-screen tile follows the effective screen permission: a refusal
/// (its build lacks it after the handover, it reports the screen blocked, or
/// this computer cannot) takes it away; connecting, enabled and "ask" keep it.
#[test]
fn the_phone_screen_tile_follows_the_effective_screen_permission() {
    use crate::device_links::permissions::model::Reason;
    use crate::device_links::permissions::{Effective, Key, PermissionRow, Why};
    let mut device = phone();
    device
        .incoming_capabilities
        .push(PACKET_TYPE_MOUSEPAD_REQUEST.to_string());
    assert!(
        can_send_feature(&device, PACKET_TYPE_MOUSEPAD_REQUEST),
        "views not filled in"
    );
    let with = |effective: Effective| {
        let mut device = device.clone();
        device.permissions = vec![PermissionRow {
            key: Key::Screen,
            effective,
        }];
        can_send_feature(&device, PACKET_TYPE_MOUSEPAD_REQUEST)
    };
    assert!(with(Effective::Enabled));
    assert!(with(Effective::AskPeer(Key::Screen)));
    assert!(
        with(Effective::Disabled(Why::Connecting)),
        "the tile says Connecting…"
    );
    assert!(!with(Effective::Disabled(Why::Peer(Reason::NotSupported))));
    assert!(!with(Effective::Disabled(Why::Peer(Reason::Locked))));
    assert!(!with(Effective::Disabled(Why::Here(
        Reason::OsPermissionMissing
    ))));
    // A refusal of the screen never takes another feature away.
    let mut device = device;
    device.permissions = vec![PermissionRow {
        key: Key::Screen,
        effective: Effective::Disabled(Why::Peer(Reason::Locked)),
    }];
    assert!(can_send_feature(&device, PACKET_TYPE_PING));
    assert_eq!(
        device.permission(Key::Screen),
        Some(Effective::Disabled(Why::Peer(Reason::Locked)))
    );
    assert_eq!(device.permission(Key::Control), None);
}

/// The page used to render a hardcoded green "● Connected" for every
/// paired device, so an unreachable phone read as connected right next to
/// a sidebar row that said otherwise. Both now derive from `Presentation`.
#[test]
fn status_presentation_never_reports_an_unreachable_device_as_connected() {
    use crate::present::Presentation;
    let mut device = phone();
    device.status = DeviceStatus::Unreachable;
    assert_eq!(Presentation::of(&device).word, "Can't reach");

    // Paired but the WebRTC handover has not finished.
    device.status = DeviceStatus::Paired;
    device.feature_transport_ready = false;
    assert_eq!(Presentation::of(&device).word, "Connecting…");

    device.feature_transport_ready = true;
    assert_eq!(Presentation::of(&device).word, "Connected");
}

/// Every action on an offline or connecting phone says why it is
/// unavailable, rather than failing after the click.
#[test]
fn actions_say_why_they_are_unavailable() {
    let mut device = phone();
    device.status = DeviceStatus::Unreachable;
    assert_eq!(
        unavailable_reason(&device).as_deref(),
        Some("Phone is offline")
    );
    device.status = DeviceStatus::Paired;
    assert_eq!(
        unavailable_reason(&device).as_deref(),
        Some("Connecting to Phone…")
    );
    device.feature_transport_ready = true;
    assert_eq!(unavailable_reason(&device), None);
}

#[test]
fn the_live_banner_says_what_the_phone_is_doing() {
    use crate::device_links::device::DesktopSession;
    let mut device = phone();
    assert_eq!(session_summary(&device), None);
    device.terminal_sessions_attached = 1;
    device.desktop_session = DesktopSession::Viewing;
    assert_eq!(
        session_summary(&device).as_deref(),
        Some("in a terminal, viewing your screen")
    );
    device.terminal_sessions_attached = 2;
    device.desktop_session = DesktopSession::Controlling;
    assert_eq!(
        session_summary(&device).as_deref(),
        Some("in 2 terminals, controlling your screen")
    );
}

#[test]
fn the_pairing_code_reads_as_two_groups_of_three() {
    assert_eq!(spaced_code("482913"), "482 913");
    assert_eq!(spaced_code("012345"), "012 345");
    // Anything else is shown as it came.
    assert_eq!(spaced_code("12345"), "12345");
}

#[test]
fn daemon_errors_read_as_plain_words() {
    let (offline, lasting) = friendly_error("Network is unreachable (os error 101)");
    assert!(is_offline_message(&offline), "{offline}");
    assert!(lasting, "being offline is a state, shown as a banner");

    let (refused, lasting) =
        friendly_error("connect 10.0.0.2:1716: Connection refused (os error 111)");
    assert!(refused.starts_with("The device refused"), "{refused}");
    assert!(!lasting);
    assert!(friendly_error("Refusing downgraded protocol from Pixel: 8")
        .0
        .contains("Update DeskLink"));
    assert!(friendly_error("operation timed out")
        .0
        .contains("timed out"));
    assert!(friendly_error("Permission denied (os error 13)")
        .0
        .contains("not allowed"));
    // Error 1 is not error 101 or 13.
    assert!(friendly_error("Operation not permitted (os error 1)")
        .0
        .contains("not allowed"));

    // The pairing refusals are sentences, not the daemon's wording.
    for raw in [
        crate::device_links::pairing::CLOCKS_DIFFER,
        "Expired DeskLink WebRTC signaling message: the two devices' clocks differ by more than 5 minutes; enable automatic time on both",
        "Too many wrong QR pairing proofs from this device",
        "Malformed QR pairing proof",
        "Too many links are waiting to pair by QR code",
    ] {
        let (words, _) = friendly_error(raw);
        assert_ne!(words, raw, "{raw}");
        assert!(words.ends_with('.'), "{words}");
    }

    // Anything else keeps its words but loses the errno tail.
    assert_eq!(
        friendly_error("Pairing failed (os error 71)"),
        ("Pairing failed".to_string(), false)
    );
    assert_eq!(friendly_error("Pairing failed").0, "Pairing failed");
}

/// Words that merely appear in an unrelated error are not rewritten into
/// advice about the network, a certificate or the settings.
#[test]
fn unrelated_errors_keep_their_own_words() {
    for raw in [
        "EOF while parsing a value at line 1 column 0",
        "Could not read the file: end of file reached in the notes",
        "Cannot resolve the symlink for that folder",
        "Dissolved 3 sessions",
        "No space left on the screen for another tile",
        "Verify failed: the checksum of the copy differs",
    ] {
        assert_eq!(friendly_error(raw), (raw.to_string(), false), "{raw}");
    }
    // The disk errors say "settings" only for a failed settings save.
    let full = "No space left on device (os error 28)";
    assert!(!friendly_error(full).0.contains("settings"));
    let saved = format!("{}{full}", crate::device_links::config::SAVE_FAILED);
    assert!(friendly_error(&saved).0.contains("settings"));
    let read_only = format!(
        "{}Read-only file system (os error 30)",
        crate::device_links::config::SAVE_FAILED
    );
    assert!(friendly_error(&read_only).0.contains("read-only"));
    // The real ones still map.
    assert!(
        friendly_error("error:0A000086:SSL routines::certificate verify failed")
            .0
            .contains("identity could not be checked")
    );
    assert!(friendly_error("failed to fill whole buffer")
        .0
        .contains("dropped"));
    assert!(friendly_error("Temporary failure in name resolution")
        .0
        .contains("could not find"));
}

#[test]
fn every_device_type_has_its_own_glyph_and_name() {
    let kinds: Vec<_> = ["phone", "tablet", "tv", "laptop", "desktop", "unknown"]
        .iter()
        .map(|kind| crate::present::device_kind(kind))
        .collect();
    let glyphs: std::collections::HashSet<_> = kinds.iter().map(|(glyph, _)| glyph).collect();
    assert_eq!(glyphs.len(), 6, "a tablet must not look like a device");
    assert_eq!(crate::present::device_kind("tablet").1, "Tablet");
    assert_eq!(crate::present::device_kind("TV").1, "TV");
    assert_eq!(
        crate::present::device_kind("toaster"),
        crate::present::device_kind("unknown")
    );
    // Every glyph is bundled in the resources.
    let resources = include_str!("../desklink.gresource.xml");
    for (glyph, _) in kinds {
        assert!(
            resources.contains(&format!("{glyph}.svg")),
            "{glyph} is not bundled"
        );
    }
}

/// The sidebar, top to bottom: Home, Files, Notes & clipboard,
/// Notifications, Terminals, Contacts, then the Settings footer.
#[test]
fn the_sidebar_lists_the_six_pages_then_settings() {
    let titles: Vec<_> = PAGES.iter().map(|(_, title, _)| *title).collect();
    assert_eq!(
        titles,
        [
            "Home",
            "Files",
            "Notes",
            "Notifications",
            "Terminals",
            "Contacts",
            "Settings",
            // No sidebar row: Home's "See all", the menu and Find anything open it.
            "All actions"
        ]
    );
    let names: Vec<_> = PAGES.iter().map(|(name, _, _)| *name).collect();
    assert_eq!(&names[MAIN_PAGES..], ["settings", "actions"]);
    assert_eq!(MAIN_PAGES, 6);
}

/// Ctrl+1 to Ctrl+6 open the six pages in sidebar order, Settings keeps
/// Ctrl+, and the dialog that lists them says the same keys.
#[test]
fn the_page_shortcuts_follow_the_sidebar_and_the_dialog_lists_them() {
    let names: Vec<_> = PAGES
        .iter()
        .take(MAIN_PAGES)
        .map(|(name, _, _)| *name)
        .collect();
    let bound: Vec<_> = PAGE_ACCELS.iter().map(|(name, _)| *name).collect();
    assert_eq!(names, bound);
    let mut seen = std::collections::HashSet::new();
    let dialog = include_str!("../shortcuts-dialog.ui");
    for (index, (_, accel)) in PAGE_ACCELS.iter().enumerate() {
        assert_eq!(*accel, format!("<control>{}", index + 1));
        assert!(seen.insert(*accel), "{accel} twice");
        assert!(
            dialog.contains(&format!("&lt;Control&gt;{}<", index + 1)),
            "the dialog lists Ctrl+{}",
            index + 1
        );
    }
    for words in [
        "Send files",
        "&lt;Control&gt;o",
        "&lt;Control&gt;comma",
        "Pair another device",
    ] {
        assert!(dialog.contains(words), "{words}");
    }
    // Sentence case in the dialog, as everywhere.
    assert!(!dialog.contains("Pair New Device") && !dialog.contains("Close Window"));
}

/// What the shortcuts dialog lists is what the application binds: every
/// action it names has a key in `application::ACCELS`, every accelerator
/// it types out is one the window binds, no key is bound twice, and
/// Ctrl+K (Find anything) is listed and named on every search button.
#[test]
fn the_shortcuts_dialog_lists_the_keys_the_application_binds() {
    use crate::application::ACCELS;
    let dialog = include_str!("../shortcuts-dialog.ui");
    let value = |line: &str, property: &str| -> Option<String> {
        let open = format!("<property name=\"{property}\"");
        let at = line.find(&open)?;
        let rest = &line[at..];
        let text = &rest[rest.find('>')? + 1..rest.find("</property>")?];
        Some(
            text.replace("&lt;", "<")
                .replace("&gt;", ">")
                .replace("&amp;", "&"),
        )
    };
    let mut actions = Vec::new();
    let mut typed = Vec::new();
    for line in dialog.lines() {
        actions.extend(value(line, "action-name"));
        typed.extend(value(line, "accelerator"));
    }
    assert!(
        actions.len() >= 6 && typed.len() >= 7,
        "{actions:?} {typed:?}"
    );
    for action in &actions {
        assert!(
            ACCELS.iter().any(|(bound, _)| bound == action),
            "{action} is listed but has no key"
        );
    }
    for accel in &typed {
        assert!(
            ACCELS
                .iter()
                .map(|(_, accel)| *accel)
                .chain(PAGE_ACCELS.iter().map(|(_, accel)| *accel))
                .chain(terminals::TERMINAL_ACCELS.iter().map(|(_, accel)| *accel))
                .any(|bound| bound.eq_ignore_ascii_case(accel)),
            "{accel} is typed in the dialog but bound to nothing"
        );
    }
    // Every key of the page's terminal is listed, by its own name.
    for (name, accel) in terminals::TERMINAL_ACCELS {
        assert!(
            typed
                .iter()
                .any(|listed| listed.eq_ignore_ascii_case(accel)),
            "{accel} ({name}) is not in the dialog"
        );
        assert!(dialog.contains(&format!(">{name}<")), "{name}");
    }
    let mut seen = std::collections::HashSet::new();
    for accel in ACCELS
        .iter()
        .map(|(_, accel)| *accel)
        .chain(PAGE_ACCELS.iter().map(|(_, accel)| *accel))
    {
        assert!(seen.insert(accel), "{accel} is bound twice");
    }
    // Find anything: bound, listed by its action, named on its buttons.
    assert!(ACCELS.contains(&("win.palette", PALETTE_ACCEL)));
    assert!(actions.iter().any(|action| action == "win.palette"));
    assert_eq!(PALETTE_ACCEL, "<control>k");
    // Four ways in: the welcome header, the sidebar's header and its search
    // field above Settings, and the page header once the sidebar is folded
    // away. Each says Ctrl+K.
    let ui = include_str!("../window.ui");
    let buttons: Vec<&str> = ui
        .split("<object class=\"GtkButton\"")
        .filter(|button| {
            button
                .split("<object ")
                .next()
                .is_some_and(|own| own.contains("win.palette"))
        })
        .collect();
    // The welcome page, the sidebar's own row and the content header (the
    // sidebar header carries only the app name since the redesign).
    assert_eq!(buttons.len(), 3, "{buttons:?}");
    for button in &buttons {
        assert!(button.contains("Find anything (Ctrl+K)"), "{button}");
    }
    // The pill sits under the phone card, above the page list (the shell's
    // design: card, Find anything, PHONE / TOOLS pages, Send files, Settings).
    let at = |id: &str| ui.find(&format!("id=\"{id}\"")).unwrap_or_default();
    assert!(
        at("device_card") < at("sidebar_search")
            && at("sidebar_search") < at("nav_list")
            && at("nav_list") < at("sidebar_foot")
            && at("sidebar_foot") < at("footer_list")
    );
    // The field shows the key it is opened by, and is read as the same name.
    let field = ui
        .split("id=\"sidebar_search\"")
        .nth(1)
        .expect("the sidebar has a search field");
    let field = field.split("nav_list").next().unwrap_or_default();
    assert!(field.contains(
        "<property name=\"label\" translatable=\"yes\">Find anything (Ctrl+K)</property>"
    ));
    // One chip, "Ctrl K" (a shortcut label would draw two).
    assert!(field.contains("<property name=\"label\">Ctrl K</property>"));
    assert!(!field.contains("GtkShortcutLabel"));
    // The plain list of older libadwaita is read from the same file (one
    // source: `application/shortcuts.rs` has a test for what it reads), not
    // typed a second time in `actions.rs`.
    let actions = include_str!("../application/actions.rs");
    assert!(actions.contains("shortcuts-dialog.ui"));
    assert!(!actions.contains("(\"Find anything\", \"Ctrl+K\")"));
}

#[test]
fn page_shortcuts_wait_for_a_paired_phone_and_for_dialogs() {
    assert!(page_shortcut_applies("files", false, true));
    assert!(!page_shortcut_applies("files", true, true), "over a dialog");
    assert!(
        !page_shortcut_applies("files", false, false),
        "still pairing"
    );
    assert!(!page_shortcut_applies("home", false, false));
    assert!(
        page_shortcut_applies("notes", false, false),
        "the user's own"
    );
    assert!(!page_shortcut_applies("notes", true, false));
}

#[test]
fn the_drop_words_name_the_phone() {
    assert_eq!(sidebar::drop_words("Pixel 9"), "Drop to send to Pixel 9");
    assert_eq!(sidebar::drop_words(""), "Drop to send");
}

/// `win.send-again` acts only on a retry that was offered.
#[test]
fn send_again_ignores_a_path_nobody_offered() {
    assert!(!take_retry("phone\n/etc/passwd"));
    offer_retry("phone\n/home/u/a.bin");
    assert!(
        !take_retry("phone\n/etc/passwd"),
        "another path stays refused"
    );
    assert!(take_retry("phone\n/home/u/a.bin"), "the offered one works");
    assert!(!take_retry("phone\n/home/u/a.bin"), "once");
    for n in 0..MAX_RETRIES + 5 {
        offer_retry(&format!("p\n/f{n}"));
    }
    assert!(!take_retry("p\n/f0"), "the oldest offers are forgotten");
    assert!(take_retry(&format!("p\n/f{}", MAX_RETRIES + 4)));
}

#[test]
fn a_saved_file_says_downloads_even_when_downloads_is_a_link() {
    use std::path::Path;
    let base = std::env::temp_dir().join(format!("desklink-saved-{}", uuid::Uuid::new_v4()));
    let real = base.join("disk/files");
    std::fs::create_dir_all(real.join("DeskLink")).unwrap();
    let link = base.join("Downloads");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let received = link.join("DeskLink");
    let file = std::fs::canonicalize(&real).unwrap().join("DeskLink/a.pdf");
    assert_eq!(saved_in_with(&file, Some(&received)), "Downloads/DeskLink");
    // An older file, loose in Downloads, still says Downloads.
    let old = std::fs::canonicalize(&real).unwrap().join("old.pdf");
    assert_eq!(saved_in_with(&old, Some(&received)), "Downloads");
    assert_eq!(saved_in_with(&file, None), "DeskLink");
    assert_eq!(
        saved_in_with(Path::new("/home/u/Music/a.pdf"), Some(&received)),
        "Music"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// Every error on the Home hero reads as a sentence; the library's words
/// are only in the details.
#[test]
fn hero_errors_are_plain_words_with_the_details_kept_aside() {
    let cases = [
        (
            "the handshake failed: unexpected EOF",
            "dropped while it was being set up",
        ),
        (
            "TLS error: peer closed connection without sending close_notify (eof)",
            "dropped while it was being set up",
        ),
        ("early eof", "dropped while it was being set up"),
        ("Connection timed out (os error 110)", "timed out"),
        (
            "Connection refused (os error 111)",
            "refused the connection",
        ),
        ("Connection reset by peer (os error 104)", "interrupted"),
        ("Trusted device certificate changed", "identity changed"),
        (
            "invalid peer certificate: UnknownIssuer",
            "identity could not be checked",
        ),
        (
            "failed to lookup address information: Name or service not known",
            "could not find",
        ),
        ("Network is unreachable (os error 101)", "offline"),
    ];
    for (raw, expected) in cases {
        let (words, details) = hero_error_words(raw);
        assert!(
            words.to_lowercase().contains(expected),
            "{raw:?} read as {words:?}"
        );
        assert!(
            !words.contains("EOF") && !words.contains("os error"),
            "{words}"
        );
        assert!(details.is_some(), "{raw:?} keeps its details");
    }
    // Text nobody wrote for a person is never shown as is.
    let (words, details) = hero_error_words("serde_json::Error: expected value at src/a.rs:4");
    assert!(words.starts_with("Something went wrong"), "{words}");
    assert!(details.is_some_and(|raw| raw.contains("serde_json")));
    // A sentence already written for people stays, with no details.
    let (words, details) = hero_error_words("Update DeskLink on Pixel 9");
    assert_eq!(
        (words.as_str(), details),
        ("Update DeskLink on Pixel 9", None)
    );
}

/// A worker that panicked ends the wait; a slow one is waited for.
#[test]
fn a_dead_worker_ends_the_wait_for_its_result() {
    let (sender, receiver) = std::sync::mpsc::channel::<u32>();
    assert_eq!(try_result(&receiver), Poll::Waiting);
    sender.send(7).unwrap();
    assert_eq!(try_result(&receiver), Poll::Done(7));
    let worker = std::thread::spawn(move || {
        let _sender = sender;
        panic!("the worker fell over");
    });
    assert!(worker.join().is_err());
    assert_eq!(try_result(&receiver), Poll::Gone);
}

#[test]
fn the_notes_and_clipboard_tabs_are_addressed_by_name() {
    assert_eq!(resolve_page("clipboard"), ("notes", Some("clipboard")));
    assert_eq!(resolve_page("snippets"), ("notes", Some("snippets")));
    for (name, _, _) in PAGES {
        assert_eq!(resolve_page(name), (*name, None));
    }
    let tabs: Vec<_> = notes_clipboard::TABS.iter().map(|(_, t, _)| *t).collect();
    assert_eq!(tabs, ["Notes", "Snippets", "Clipboard history"]);
    assert_eq!(notes_clipboard::tab_of("clipboard"), Some("clipboard"));
    assert_eq!(notes_clipboard::tab_of("files"), None);
}

/// Toasts never pile up: repeats are one, and only the newest few stay.
#[test]
fn toasts_are_capped_and_repeats_coalesce() {
    let live = |titles: &[&str]| titles.iter().map(|t| t.to_string()).collect::<Vec<_>>();
    assert_eq!(toast_plan(&live(&[]), "Ringing Pixel"), ToastPlan::Add);
    assert_eq!(
        toast_plan(&live(&["Ringing Pixel"]), "Ringing Pixel"),
        ToastPlan::Skip
    );
    assert_eq!(toast_plan(&live(&["a", "b"]), "c"), ToastPlan::Add);
    assert_eq!(
        toast_plan(&live(&["a", "b", "c"]), "d"),
        ToastPlan::Dismiss(1)
    );
    assert_eq!(
        toast_plan(&live(&["a", "b", "c", "d"]), "e"),
        ToastPlan::Dismiss(2)
    );
}

/// At 150 % text the sidebar's "Search" was cut to "Se…" beside its keys:
/// the word is never ellipsized (the keycaps keep their width, so the cut
/// always fell on the word).
#[test]
fn the_sidebar_search_word_is_never_cut() {
    let ui = include_str!("../window.ui");
    let field = ui
        .split("id=\"sidebar_search\"")
        .nth(1)
        .and_then(|field| field.split("nav_list").next())
        .expect("the sidebar has a search field");
    let placeholder = field
        .split("<object class=\"GtkLabel\">")
        .find(|label| label.contains("dl-search-placeholder"))
        .expect("the placeholder label");
    assert!(!placeholder.contains("ellipsize"), "{placeholder}");
}

/// Drawn: a banner 420 px wide, and again at a 1.5 text scale, shows every
/// sentence whole (F-QA-3: "...(off and\u{2026}" was cut). (Needs a display.)
#[test]
fn the_banner_shows_every_sentence_whole_at_420_px() {
    fn ellipsized(widget: &gtk::Widget) -> bool {
        let mut found = widget
            .downcast_ref::<gtk::Label>()
            .is_some_and(|label| label.layout().is_ellipsized());
        let mut child = widget.first_child();
        while let Some(next) = child {
            found |= ellipsized(&next);
            child = next.next_sibling();
        }
        found
    }
    crate::test_display::run(|| {
        let texts: Vec<String> = [
            "Enable DeskLink accessibility control on this Android device",
            "Android turned off DeskLink accessibility control on this Android device (after an update or a force stop)",
            "something else",
        ]
        .into_iter()
        .flat_map(|denial| {
            [false, true].into_iter().filter_map(move |askable| {
                crate::viewer::status_notice(crate::viewer::Seen {
                    state: Some(crate::device_links::webrtc::remote_session::SessionState::Viewing),
                    has_picture: true,
                    denial: Some(denial),
                    phone: "Pixel 9",
                    askable,
                    ..crate::viewer::Seen::default()
                })
                .map(|notice| notice.text)
            })
        })
        .collect();
        assert!(texts.len() >= 4);
        // The probe sees a cut when there is one: the old, long sentence.
        // Said three times: a narrower font (Cantarell) fits the one sentence in the banner's three
        // lines, so the probe needs enough text to be cut in any font.
        let long = "View only: DeskLink\u{2019}s accessibility service is not running on Pixel 9 (some devices turn it off after an update or a force stop). Turn it on again there (off and on, if it still shows on). ".repeat(3);
        {
            let banner = adw::Banner::builder()
                .use_markup(false)
                .title(&long)
                .button_label("Ask on phone")
                .revealed(true)
                .build();
            let window = gtk::Window::builder()
                .default_width(420)
                .child(&banner)
                .build();
            window.present();
            let context = gtk::glib::MainContext::default();
            for _ in 0..30 {
                while context.iteration(false) {}
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert!(
                ellipsized(banner.upcast_ref()),
                "the probe must see the old sentence cut"
            );
            window.close();
        }
        let settings = gtk::Settings::default().unwrap();
        // However the asserts end, the text scale goes back for later tests.
        struct ResetDpi(gtk::Settings);
        impl Drop for ResetDpi {
            fn drop(&mut self) {
                self.0.set_gtk_xft_dpi(-1);
            }
        }
        let _reset = ResetDpi(settings.clone());
        for scale in [1.0, 1.5] {
            settings.set_gtk_xft_dpi((96.0 * 1024.0 * scale) as i32);
            for text in &texts {
                let banner = adw::Banner::builder()
                    .use_markup(false)
                    .title(text.as_str())
                    .button_label("Ask on phone")
                    .revealed(true)
                    .build();
                let window = gtk::Window::builder()
                    .default_width(420)
                    .child(&banner)
                    .build();
                window.present();
                let context = gtk::glib::MainContext::default();
                for _ in 0..30 {
                    while context.iteration(false) {}
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                assert!(
                    !ellipsized(banner.upcast_ref()),
                    "cut at 420 px, text scale {scale}: {text}"
                );
                window.close();
            }
        }
    });
}

/// The answer to a click on a phone that does not answer reaches the person in
/// its own words (no jargon fallback), as a message that goes away by itself.
#[test]
fn the_unreachable_answer_to_a_click_is_shown_as_written() {
    let raw = crate::device_links::transport::NOT_REACHABLE;
    let (words, lasting) = friendly_error(raw);
    assert_eq!(words, raw);
    assert!(!lasting);
    let named = "Can't reach Pixel 9. Check that it's on and on your network.";
    assert_eq!(friendly_error(named).0, named);
}

/// The same "Can't reach" answer twice, 15 s apart: shown again when the
/// person clicked in between (they pressed it again because nothing
/// happened), left out when nothing was clicked (a background repeat).
#[test]
fn a_click_answer_is_never_swallowed_by_the_repeat_filter() {
    use super::notices::{is_unreachable_message, suppress_repeat};
    let answer = "Can't reach Pixel. Check that it's on and on your network.";
    let fifteen = std::time::Duration::from_secs(15);
    assert!(is_unreachable_message(answer));
    assert!(!is_unreachable_message("Something went wrong"));
    // No click since: the repeat is suppressed.
    assert!(suppress_repeat(answer, fifteen, answer, false));
    // A click since: shown.
    assert!(!suppress_repeat(answer, fifteen, answer, true));
    // Other errors keep the half-minute rule, clicked or not (`clicked_again`
    // is only ever true for the click answer).
    assert!(!suppress_repeat(
        answer,
        std::time::Duration::from_secs(31),
        answer,
        false
    ));
    assert!(!suppress_repeat(answer, fifteen, "Another error", false));
}

/// The failing click takes the optimistic toast down (only a fresh one).
#[test]
fn a_failing_click_dismisses_its_optimistic_toast() {
    crate::test_display::run(|| {
        use std::cell::RefCell;
        let toast = adw::Toast::new("Asking Pixel to ring");
        let now = std::time::Instant::now();
        let slot = RefCell::new(Some((toast.downgrade(), now)));
        assert!(super::notices::dismiss_optimistic(&slot, now));
        assert!(slot.borrow().is_none(), "taken");
        assert!(
            !super::notices::dismiss_optimistic(&slot, now),
            "nothing left"
        );
        let old = RefCell::new(Some((toast.downgrade(), now)));
        assert!(!super::notices::dismiss_optimistic(
            &old,
            now + std::time::Duration::from_secs(7)
        ));
    });
}

/// The dial pad dials with the selected phone, not an arbitrary one: with two
/// phones that can call, `pick_phone` takes the wanted one, and without a
/// wish it is the same phone every time (by name, then id).
#[test]
fn a_call_goes_out_from_the_wanted_phone_and_otherwise_deterministically() {
    use crate::device_links::packet::PACKET_TYPE_TELEPHONY_REQUEST;
    let phone = |name: &str, id: &str| {
        let mut device = super::debug_fake_device("paired", name);
        device.id = id.into();
        device.trusted = true;
        device.feature_transport_ready = true;
        device
            .incoming_capabilities
            .push(PACKET_TYPE_TELEPHONY_REQUEST.to_string());
        device
    };
    let devices = || vec![phone("Pixel", "p2"), phone("Galaxy", "g1")];
    let name = |device: Option<DeviceView>| device.map(|device| device.name);
    assert_eq!(
        name(super::calls::pick_phone(devices(), Some("p2"))),
        Some("Pixel".into()),
        "the wanted phone, though another sorts first"
    );
    assert_eq!(
        name(super::calls::pick_phone(devices(), None)),
        Some("Galaxy".into()),
        "no wish: by name"
    );
    assert_eq!(
        name(super::calls::pick_phone(
            devices().into_iter().rev().collect(),
            None
        )),
        Some("Galaxy".into()),
        "whatever order the map gave"
    );
    assert_eq!(
        super::calls::pick_phone(devices(), Some("gone")).map(|d| d.name),
        None
    );
}

/// The banner's Details shows the error the banner shows: a passing error
/// that arrives while it is up does not replace the text behind it.
#[test]
fn details_opens_the_banners_error_not_a_later_passing_one() {
    crate::test_display::run(|| {
        let resources = crate::load_resources().expect("the bundled resources");
        gio::resources_register(&resources);
        let app = adw::Application::builder()
            .application_id("derx06.desklink.com.test")
            .build();
        let window = DesklinkWindow::new(&app);
        let (daemon, _commands) = DaemonHandle::detached();
        window.set_daemon(daemon);
        window.report_error("Trusted device certificate changed", false);
        window.report_error("something small and passing went wrong", false);
        assert!(window.imp().error_banner.is_revealed());
        assert_eq!(
            window.imp().last_raw_error.borrow().as_str(),
            "Trusted device certificate changed",
            "the banner's own raw error"
        );
        // Details opens the banner's own error.
        window
            .imp()
            .error_banner
            .emit_by_name::<()>("button-clicked", &[]);
        let dialog = window
            .visible_dialog()
            .and_downcast::<adw::AlertDialog>()
            .expect("Details opens the error");
        assert!(
            dialog.body().contains("identity changed"),
            "{}",
            dialog.body()
        );
        assert!(!dialog.body().contains("passing"), "{}", dialog.body());
        dialog.close();
    });
}

/// The Files page's moving cards come from the selected phone's transfers
/// only: its refresh goes through `rows_for` with the selected phone's id
/// (the filter itself is `only_the_selected_phones_transfers_are_its_own`).
#[test]
fn the_files_page_asks_for_the_selected_phones_rows_only() {
    let production = crate::source_scan::production(include_str!("transfers/live.rs"));
    assert!(
        production.contains("rows_for(&selected.0, rows(daemon))"),
        "the Files cards are filtered by the selected phone"
    );
    assert!(
        !production.contains("let rows = rows(daemon);"),
        "no unfiltered list of every phone's transfers"
    );
}

/// The Phone Screen window builds and shows each named state over a made-up
/// session (a picture for live, the waiting scene otherwise). With
/// `DESKLINK_SHOT_DIR` set it also saves `phone-screen-<mode>.png` there.
/// (Skipped without a display.)
#[test]
fn the_phone_screen_window_shows_each_state() {
    crate::test_display::run(|| {
        let resources = crate::load_resources().expect("the bundled resources");
        gio::resources_register(&resources);
        let app = adw::Application::builder()
            .application_id("derx06.desklink.com.test")
            .build();
        // The app's look, as `install_brand_styles` loads it.
        let display = gtk::gdk::Display::default().expect("a display");
        for (name, priority) in [("style.css", 600), ("ui-kit.css", 600)] {
            let sheet = gtk::CssProvider::new();
            sheet.load_from_resource(&format!("/derx06/desklink/com/{name}"));
            gtk::style_context_add_provider_for_display(&display, &sheet, priority);
        }
        let palette = gtk::CssProvider::new();
        let dark = std::env::var_os("DESKLINK_SHOT_LIGHT").is_none();
        adw::StyleManager::default().set_color_scheme(if dark {
            adw::ColorScheme::ForceDark
        } else {
            adw::ColorScheme::ForceLight
        });
        palette.load_from_string(&crate::window::ui_kit::tokens::css(dark, true, false));
        gtk::style_context_add_provider_for_display(&display, &palette, 601);
        let window = DesklinkWindow::new(&app);
        let (daemon, _commands) = DaemonHandle::detached();
        window.present();
        let pump = |ms: u64| {
            let context = glib::MainContext::default();
            for _ in 0..ms / 10 {
                while context.iteration(false) {}
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        };
        let shot_dir = std::env::var_os("DESKLINK_SHOT_DIR").map(std::path::PathBuf::from);
        for (mode, wait) in [
            ("live", 300),
            ("connecting", 300),
            ("viewonly", 300),
            ("denied", 3600),
            ("stopped", 3600),
        ] {
            crate::remote_control::debug_show(
                daemon.clone(),
                "shot-phone".into(),
                &window,
                "close",
            );
            let opened = std::time::Instant::now();
            crate::remote_control::debug_show(daemon.clone(), "shot-phone".into(), &window, mode);
            // First paint: mapped (a scene with the name is up) within a
            // few main-loop turns, long before any video frame or tick.
            let context = glib::MainContext::default();
            let mapped = || {
                gtk::Window::list_toplevels()
                    .into_iter()
                    .any(|w| w.has_css_class("remote-window") && w.is_mapped())
            };
            while !mapped() && opened.elapsed() < std::time::Duration::from_secs(2) {
                context.iteration(false);
            }
            let first_paint = opened.elapsed();
            eprintln!("[test] phone screen {mode}: mapped after {first_paint:?}");
            assert!(
                first_paint < std::time::Duration::from_millis(500),
                "{mode} opened slowly"
            );
            pump(wait);
            let remote = gtk::Window::list_toplevels()
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Window>().ok())
                .find(|w| w.has_css_class("remote-window"))
                .expect("the device screen window");
            if let (Some(dir), Some(renderer)) = (&shot_dir, remote.renderer()) {
                let paintable = gtk::WidgetPaintable::new(Some(&remote));
                let snapshot = gtk::Snapshot::new();
                paintable.snapshot(
                    &snapshot,
                    f64::from(remote.width()),
                    f64::from(remote.height()),
                );
                let node = snapshot.to_node().expect("a render node");
                renderer
                    .render_texture(node, None)
                    .save_to_png(dir.join(format!("phone-screen-{mode}.png")))
                    .expect("the screenshot is saved");
            }
        }
        crate::remote_control::debug_show(daemon, "shot-phone".into(), &window, "close");
    });
}

/// Every descendant of `root`.
fn descendants(root: &gtk::Widget) -> Vec<gtk::Widget> {
    let mut found = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(widget) = stack.pop() {
        let mut child = widget.first_child();
        while let Some(next) = child {
            child = next.next_sibling();
            stack.push(next);
        }
        found.push(widget);
    }
    found
}

/// The header's name and subtitle fit beside the route chip and the buttons
/// at the default width, and at 1.3x text, without an ellipsis; the mute and
/// full screen buttons answer a click; the phone's keys, with no control
/// lease, are off and send nothing. (Skipped without a display.)
#[test]
fn the_phone_screen_header_fits_and_its_buttons_answer() {
    use crate::device_links::daemon::DaemonCommand;
    crate::test_display::run(|| {
        let resources = crate::load_resources().expect("the bundled resources");
        gio::resources_register(&resources);
        let app = adw::Application::builder()
            .application_id("derx06.desklink.com.test")
            .build();
        let display = gtk::gdk::Display::default().expect("a display");
        for name in ["style.css", "ui-kit.css"] {
            let sheet = gtk::CssProvider::new();
            sheet.load_from_resource(&format!("/derx06/desklink/com/{name}"));
            gtk::style_context_add_provider_for_display(&display, &sheet, 600);
        }
        let palette = gtk::CssProvider::new();
        palette.load_from_string(&crate::window::ui_kit::tokens::css(true, true, false));
        gtk::style_context_add_provider_for_display(&display, &palette, 601);
        let window = DesklinkWindow::new(&app);
        let (daemon, commands) = DaemonHandle::detached();
        window.present();
        let pump = |ms: u64| {
            let context = glib::MainContext::default();
            for _ in 0..ms / 10 {
                while context.iteration(false) {}
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        };
        let settings = gtk::Settings::default().expect("settings");
        let dpi = settings.gtk_xft_dpi();
        for scale in [1.0, 1.3] {
            settings.set_gtk_xft_dpi((f64::from(dpi) * scale) as i32);
            crate::remote_control::debug_show(daemon.clone(), "fit-phone".into(), &window, "live");
            pump(400);
            let remote = gtk::Window::list_toplevels()
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Window>().ok())
                .find(|w| w.has_css_class("remote-window"))
                .expect("the device screen window");
            let all = descendants(remote.upcast_ref());
            let subtitle = all
                .iter()
                .filter_map(|w| w.downcast_ref::<gtk::Label>())
                .find(|l| l.has_css_class("subtitle") && l.label().contains("12:41"))
                .expect("the subtitle");
            assert!(
                !subtitle.layout().is_ellipsized(),
                "subtitle {:?} is cut at {scale}x in {} px",
                subtitle.label(),
                remote.width()
            );
            let title = all
                .iter()
                .filter_map(|w| w.downcast_ref::<gtk::Label>())
                .find(|l| l.widget_name() == "Pixel 9")
                .expect("the name");
            assert!(!title.layout().is_ellipsized(), "name cut at {scale}x");
            if scale == 1.0 {
                // Mute: the click flips it and tells the daemon.
                let mute = all
                    .iter()
                    .filter_map(|w| w.downcast_ref::<gtk::ToggleButton>())
                    .next()
                    .expect("the mute button");
                while commands.try_recv().is_ok() {}
                mute.emit_clicked();
                assert!(mute.is_active());
                assert!(matches!(
                    commands.try_recv(),
                    Ok(DaemonCommand::Sound(_, _, true))
                ));
                mute.emit_clicked();
                while commands.try_recv().is_ok() {}
                // Full screen: its handler asks the window (a window manager
                // may refuse, and the test display has none, so the request
                // itself is not observable; the button is there and enabled).
                let full = all
                    .iter()
                    .filter_map(|w| w.downcast_ref::<gtk::Button>())
                    .find(|b| b.tooltip_text().as_deref() == Some("Full screen (F11)"))
                    .expect("the full screen button");
                assert!(full.is_sensitive());
                full.emit_clicked();
                full.emit_clicked();
                // The phone's keys: off without control, and silent.
                let keys: Vec<_> = all
                    .iter()
                    .filter_map(|w| w.downcast_ref::<gtk::Button>())
                    .filter(|b| b.has_css_class("phone-key"))
                    .collect();
                assert_eq!(keys.len(), 3);
                for key in keys {
                    assert!(!key.is_sensitive());
                    key.emit_clicked();
                }
                assert!(commands.try_recv().is_err(), "no input without control");
            }
            crate::remote_control::debug_show(daemon.clone(), "fit-phone".into(), &window, "close");
            pump(50);
        }
        settings.set_gtk_xft_dpi(dpi);
    });
}

/// Not a check: `DESKLINK_SHOT_DIR=… cargo test shot_main_window -- --ignored`
/// saves the main window (the Home page) as `main-<mode>.png`.
#[test]
#[ignore]
fn shot_main_window() {
    crate::test_display::run(|| {
        let Some(dir) = std::env::var_os("DESKLINK_SHOT_DIR").map(std::path::PathBuf::from) else {
            return;
        };
        let resources = crate::load_resources().expect("the bundled resources");
        gio::resources_register(&resources);
        let app = adw::Application::builder()
            .application_id("derx06.desklink.com.test")
            .build();
        let display = gtk::gdk::Display::default().expect("a display");
        for name in [
            "style.css",
            "ui-kit.css",
            "files-ui.css",
            "wave-c.css",
            "home.css",
            "audit-c.css",
        ] {
            let sheet = gtk::CssProvider::new();
            sheet.load_from_resource(&format!("/derx06/desklink/com/{name}"));
            gtk::style_context_add_provider_for_display(&display, &sheet, 600);
        }
        let palette = gtk::CssProvider::new();
        gtk::style_context_add_provider_for_display(&display, &palette, 601);
        let window = DesklinkWindow::new(&app);
        let (daemon, _commands) = DaemonHandle::detached();
        window.set_daemon(daemon);
        let mut phone = debug_fake_device("playing", "Xiaomi Pad 7");
        phone.device_type = "tablet".into();
        let id = phone.id.clone();
        {
            use adw::subclass::prelude::ObjectSubclassIsExt;
            window.imp().fake_devices.borrow_mut().push(phone);
            window.select_device(&id);
            window.imp().split_view.set_show_content(true);
        }
        debug_verbs::debug_ui_verb(&window, "fake-art", "", "");
        window.set_default_size(1180, 760);
        window.present();
        for dark in [true, false] {
            adw::StyleManager::default().set_color_scheme(if dark {
                adw::ColorScheme::ForceDark
            } else {
                adw::ColorScheme::ForceLight
            });
            palette.load_from_string(&crate::window::ui_kit::tokens::css(dark, true, false));
            let context = glib::MainContext::default();
            for _ in 0..150 {
                while context.iteration(false) {}
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            for page in ["home", "files", "notifications"] {
                window.show_page(page);
                for _ in 0..80 {
                    while context.iteration(false) {}
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                if let Some(renderer) = window.renderer() {
                    let paintable = gtk::WidgetPaintable::new(Some(&window));
                    let snapshot = gtk::Snapshot::new();
                    paintable.snapshot(
                        &snapshot,
                        f64::from(window.width()),
                        f64::from(window.height()),
                    );
                    if let Some(node) = snapshot.to_node() {
                        let _ = renderer
                            .render_texture(node, None)
                            .save_to_png(dir.join(format!(
                                "main-{page}-{}.png",
                                if dark { "dark" } else { "light" }
                            )));
                    }
                }
            }
        }
        window.close();
    });
}

/// Not a check: `DESKLINK_SHOT_DIR=… cargo test shot_search_surfaces -- --ignored`
/// saves every search box of the window, with a query that finds something
/// and one that finds nothing, light and dark, 360 and 1180 wide, as
/// `search-<surface>-<query>-<scheme>-<width>.png`.
#[test]
#[ignore]
fn shot_search_surfaces() {
    crate::test_display::run(|| {
        let Some(dir) = std::env::var_os("DESKLINK_SHOT_DIR").map(std::path::PathBuf::from) else {
            return;
        };
        let resources = crate::load_resources().expect("the bundled resources");
        gio::resources_register(&resources);
        let app = adw::Application::builder()
            .application_id("derx06.desklink.com.test")
            .build();
        let display = gtk::gdk::Display::default().expect("a display");
        for name in [
            "style.css",
            "ui-kit.css",
            "files-ui.css",
            "wave-c.css",
            "home.css",
            "audit-c.css",
        ] {
            let sheet = gtk::CssProvider::new();
            sheet.load_from_resource(&format!("/derx06/desklink/com/{name}"));
            gtk::style_context_add_provider_for_display(&display, &sheet, 600);
        }
        // The app's icons (the app id's resource path is not this test's).
        gtk::IconTheme::for_display(&display).add_resource_path("/derx06/desklink/com/icons");
        // A shelf and a contact store of the test's own, never the real ones.
        let _shelf = crate::device_links::notes::tests::ONE_SHELF
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let scratch =
            std::env::temp_dir().join(format!("desklink-shot-search-{}", std::process::id()));
        crate::device_links::notes::install(scratch.join("notes"));
        let _ = std::fs::create_dir_all(scratch.join("contacts"));
        crate::device_links::contacts::install(scratch.join("contacts"));
        let palette_css = gtk::CssProvider::new();
        gtk::style_context_add_provider_for_display(&display, &palette_css, 601);
        let window = DesklinkWindow::new(&app);
        let (daemon, _commands) = DaemonHandle::detached();
        window.set_daemon(daemon.clone());
        let phone = debug_fake_device("paired", "Pixel 9");
        let id = phone.id.clone();
        let device = phone.clone();
        {
            use adw::subclass::prelude::ObjectSubclassIsExt;
            window.imp().fake_devices.borrow_mut().push(phone);
            window.select_device(&id);
            window.imp().split_view.set_show_content(true);
        }
        debug_verbs::debug_ui_verb(&window, "fake-contacts", "24", "");
        window.set_default_size(1180, 760);
        window.present();
        let spin = |n: usize| {
            let context = glib::MainContext::default();
            for _ in 0..n {
                while context.iteration(false) {}
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        };
        let shoot = |name: &str| {
            spin(60);
            let Some(renderer) = window.renderer() else {
                return;
            };
            let paintable = gtk::WidgetPaintable::new(Some(&window));
            let snapshot = gtk::Snapshot::new();
            paintable.snapshot(
                &snapshot,
                f64::from(window.width()),
                f64::from(window.height()),
            );
            if let Some(node) = snapshot.to_node() {
                let _ = renderer
                    .render_texture(node, None)
                    .save_to_png(dir.join(format!("search-{name}.png")));
            }
        };
        let page_entry = |window: &DesklinkWindow| {
            named_widgets(window.upcast_ref(), super::find::PAGE_SEARCH)
                .into_iter()
                .filter(|w| w.is_mapped())
                .find_map(|w| w.downcast::<gtk::SearchEntry>().ok())
        };
        let notes_made = std::cell::Cell::new(false);
        for width in [1180, 360] {
            window.set_default_size(width, 760);
            for dark in [false, true] {
                adw::StyleManager::default().set_color_scheme(if dark {
                    adw::ColorScheme::ForceDark
                } else {
                    adw::ColorScheme::ForceLight
                });
                palette_css
                    .load_from_string(&crate::window::ui_kit::tokens::css(dark, true, false));
                spin(100);
                let tag = format!("{}-{width}", if dark { "dark" } else { "light" });
                for (page, hit) in [
                    ("settings", "sound"),
                    ("notes", "rome"),
                    ("contacts", "ma"),
                    ("terminals", "zsh"),
                    ("files", "rome"),
                    ("actions", "send"),
                ] {
                    window.show_page(page);
                    if page == "notes" && !notes_made.replace(true) {
                        // In the notebook the page shows.
                        for (id, arg) in [
                            ("Trip_to_Rome|Tickets_and_the_hotel", ""),
                            ("Groceries|Milk,_rice,_tea", ""),
                        ] {
                            debug_verbs::debug_ui_verb(&window, "fake-titled-note", id, arg);
                        }
                        debug_verbs::debug_ui_verb(&window, "fake-note", "", "");
                        spin(40);
                    }
                    if page == "files" {
                        debug_verbs::debug_ui_verb(&window, "fake-bucket", "", "");
                        debug_verbs::debug_ui_verb(&window, "bucket-open", "top", "");
                    }
                    if page == "actions" {
                        if let Some(bar) = window.actions_bar() {
                            bar.set_search_mode(true);
                        }
                    }
                    spin(40);
                    for query in ["", hit, "zqx"] {
                        if page == "files" {
                            // The Bucket's box is not a page search (Ctrl+F).
                            debug_verbs::debug_ui_verb(
                                &window,
                                "bucket-find",
                                if query.is_empty() { "none" } else { query },
                                "",
                            );
                        } else if let Some(entry) = page_entry(&window) {
                            entry.set_text(query);
                            entry.emit_by_name::<()>("search-changed", &[]);
                        }
                        let name = if query.is_empty() {
                            "empty"
                        } else if query == hit {
                            "hit"
                        } else {
                            "none"
                        };
                        shoot(&format!("{page}-{name}-{tag}"));
                    }
                    if let Some(entry) = page_entry(&window) {
                        entry.set_text("");
                        entry.emit_by_name::<()>("search-changed", &[]);
                    }
                }
                // Find anything (Ctrl+K).
                window.show_page("home");
                for (name, query) in [("hit", "note"), ("none", "zqx")] {
                    super::palette::toggle(&window, query);
                    shoot(&format!("palette-{name}-{tag}"));
                    super::palette::toggle(&window, "");
                    spin(20);
                }
                // Settings as the app shows it: the searchable dialog.
                super::prefs::present_dialog(&window, &daemon, &device);
                spin(40);
                let Some(dialog) = window.visible_dialog() else {
                    continue;
                };
                let entry = named_widgets(dialog.upcast_ref(), "")
                    .into_iter()
                    .find_map(|w| w.downcast::<gtk::SearchEntry>().ok());
                for toggle in named_widgets(dialog.upcast_ref(), "") {
                    if let Some(toggle) = toggle.downcast_ref::<gtk::ToggleButton>() {
                        if toggle.icon_name().as_deref() == Some("edit-find-symbolic") {
                            toggle.set_active(true);
                        }
                    }
                }
                for (name, query) in [("empty", ""), ("hit", "sound"), ("none", "zqx")] {
                    if let Some(entry) = &entry {
                        entry.set_text(query);
                    }
                    shoot(&format!("settings-dialog-{name}-{tag}"));
                }
                dialog.close();
                spin(20);
            }
        }
        window.close();
    });
}
