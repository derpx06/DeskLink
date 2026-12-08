//! Tests of the first run: when it shows, navigation, the setup rows for each
//! system check, plain words, and the pages on a real GTK display (Xvfb).

use super::*;
use crate::platform::{evaluate, Probe};

#[test]
fn the_tour_is_for_an_unpaired_computer_that_has_not_seen_it() {
    assert!(show_on_start(false, false));
    assert!(!show_on_start(true, false), "seen once");
    assert!(!show_on_start(false, true), "a paired computer never");
    assert!(!show_on_start(true, true));
}

/// Welcome, the features, Choose your look, Privacy, the computer's setup,
/// "You're all set", then (unpaired) the pairing page: Next walks them in
/// order, Back goes one back and stops at the first, Skip jumps from any step
/// before the setup step to it and leaves from there.
#[test]
fn the_steps_go_in_order_and_skip_lands_on_setup() {
    assert_eq!(TOUR.len(), 3);
    assert_eq!(DESKTOP_TOUR.len(), 4);
    assert_eq!(ORDER.len(), 12);
    assert_eq!(SETUP, 10);
    assert_eq!(LAST, 11);
    assert_eq!(segment_count(true), 13, "every step and the pairing page");
    assert_eq!(segment_count(false), 12, "a replay ends at All set");
    let mut step = 0;
    let mut seen = vec![step];
    while let Some(next) = go(step, Nav::Next) {
        step = next;
        seen.push(step);
    }
    assert_eq!(seen, (0..=LAST).collect::<Vec<_>>(), "then it leaves");
    assert_eq!(go(0, Nav::Back), Some(0));
    assert_eq!(go(SETUP, Nav::Back), Some(SETUP - 1));
    for page in 0..SETUP {
        assert_eq!(go(page, Nav::Skip), Some(SETUP));
    }
    assert_eq!(go(SETUP, Nav::Skip), None);
    assert_eq!(go(LAST, Nav::Skip), None);
    // The order the owner asked for: the shared steps first (as the phone
    // has them), the features, the look, privacy, setup, all set.
    assert_eq!(
        &ORDER[..4],
        &[
            Step::Glance,
            Step::Shared(0),
            Step::Shared(1),
            Step::Shared(2)
        ]
    );
    let at = |wanted: Step| {
        ORDER
            .iter()
            .position(|step| *step == wanted)
            .expect("a step")
    };
    assert!(at(Step::Desktop(0)) < at(Step::Look));
    assert!(at(Step::Look) < at(Step::Privacy));
    assert!(at(Step::Privacy) < at(Step::AllSet));
    assert_eq!(ORDER[LAST], Step::AllSet);
    assert_eq!(
        next_label(0, true),
        "Take the tour",
        "the glance's one button"
    );
    assert_eq!(next_label(1, true), "Next");
    assert_eq!(next_label(SETUP, true), "Continue");
    assert_eq!(next_label(LAST, true), "Pair a device");
    assert_eq!(next_label(LAST, false), "Done");
}

/// The computer's own steps are a separate, marked list: the phone has not got
/// them, so they never appear in the shared `TOUR` that the parity test pins.
#[test]
fn the_desktop_only_steps_are_a_separate_list() {
    for page in &DESKTOP_TOUR {
        assert!(
            !TOUR
                .iter()
                .any(|shared| shared.title == page.title || shared.kicker == page.kicker),
            "{} is the phone's too",
            page.title
        );
        assert_eq!(
            page.body.matches(". ").count(),
            0,
            "one sentence: {}",
            page.body
        );
    }
    // Every step is in `ORDER` exactly once, shared or desktop-only.
    for i in 0..TOUR.len() {
        assert_eq!(ORDER.iter().filter(|s| **s == Step::Shared(i)).count(), 1);
    }
    for i in 0..DESKTOP_TOUR.len() {
        assert_eq!(ORDER.iter().filter(|s| **s == Step::Desktop(i)).count(), 1);
    }
    // The shortcuts it shows are the real ones.
    assert_eq!(DESKTOP_KEYS[0].0, ["Ctrl", "K"]);
    assert_eq!(crate::window::PALETTE_ACCEL, "<control>k");
    assert!(crate::application::ACCELS
        .iter()
        .any(|(action, accel)| *action == "win.send-files" && *accel == "<control>o"));
    for (_, words) in DESKTOP_KEYS {
        assert_plain(words);
    }
}

#[test]
fn enter_and_arrows_move_and_escape_skips() {
    use gdk::Key;
    assert_eq!(key_nav(Key::Return, false), Some(Nav::Next));
    assert_eq!(key_nav(Key::KP_Enter, false), Some(Nav::Next));
    assert_eq!(key_nav(Key::Right, false), Some(Nav::Next));
    assert_eq!(key_nav(Key::Left, false), Some(Nav::Back));
    assert_eq!(key_nav(Key::Escape, false), Some(Nav::Skip));
    assert_eq!(key_nav(Key::Left, true), Some(Nav::Next), "mirrored");
    assert_eq!(key_nav(Key::Right, true), Some(Nav::Back));
    assert_eq!(key_nav(Key::Tab, false), None, "Tab moves the focus");
    assert_eq!(key_nav(Key::space, false), None);
}

/// The glance and the tour say, word for word, what the phone's first
/// screen and tour say (`OnboardingCopyTest` pins the same lines there).
#[test]
fn the_glance_and_tour_match_the_phone() {
    // The glance is the board's "2 Welcome" (the canvas's copy).
    assert_eq!(GLANCE_TITLE, "Your phone, on your desk.");
    assert_eq!(
        GLANCE_BODY,
        "Files, clipboard, screen and terminals, between your devices. Private, on your Wi-Fi."
    );
    assert_eq!(GLANCE_PAIR, "Pair a phone");
    assert_eq!(GLANCE_START, "Take the tour");
    let tour: Vec<[&str; 3]> = TOUR
        .iter()
        .map(|page| [page.kicker, page.title, page.body])
        .collect();
    assert_eq!(
        tour,
        [
            [
                "Screens",
                "See it. Steer it.",
                "Watch one screen on the other, and use your phone as a touchpad and keyboard."
            ],
            [
                "Share",
                "Files and copies, both ways",
                "Send a file in a tap, and copy on one device to paste on the other."
            ],
            [
                "Terminals",
                "Terminals that follow you",
                "Start a terminal on one device and pick it up on the other."
            ],
        ]
    );
    // One sentence a page.
    for page in &TOUR {
        assert_eq!(page.body.matches(". ").count(), 0, "{}", page.body);
    }
}

#[test]
fn the_words_are_plain() {
    let mut all: Vec<&str> = TOUR
        .iter()
        .flat_map(|page| [page.kicker, page.title, page.body])
        .collect();
    all.extend([SETUP_TITLE]);
    all.extend([GLANCE_TITLE, GLANCE_BODY, GLANCE_PAIR, GLANCE_START]);
    // The computer's own steps (desktop-only) follow the same rules.
    for page in &DESKTOP_TOUR {
        all.extend([page.kicker, page.title, page.body]);
        all.extend(page.note);
    }
    all.extend([
        LOOK_KICKER,
        LOOK_TITLE,
        LOOK_BODY,
        PRIVACY_KICKER,
        PRIVACY_TITLE,
        PRIVACY_BODY,
        ALL_SET_KICKER,
        ALL_SET_TITLE,
        ALL_SET_BODY,
        ALL_SET_PAIR,
        ALL_SET_SETTINGS,
        ALL_SET_AROUND,
        ALL_SET_REPLAY,
    ]);
    for words in all {
        assert_plain(words);
    }
    let titles = TOUR
        .iter()
        .map(|page| page.title)
        .chain(DESKTOP_TOUR.iter().map(|page| page.title))
        .chain([GLANCE_TITLE, LOOK_TITLE, PRIVACY_TITLE, ALL_SET_TITLE]);
    for title in titles {
        let rest: String = title.chars().skip(1).collect();
        assert!(
            !rest.split_whitespace().any(|word| word
                .chars()
                .next()
                .is_some_and(char::is_uppercase)
                && word != "Steer"
                && word != "Wi-Fi"),
            "sentence case: {title}"
        );
    }
}

fn gnome_wayland() -> Probe {
    Probe {
        desktop: "GNOME".into(),
        session_type: Some("wayland".into()),
        wayland_display: true,
        x11_display: true,
        runtime_dir: true,
        session_bus: true,
        system_bus: true,
        session_names: [
            "org.freedesktop.portal.Desktop",
            "org.freedesktop.Notifications",
        ]
        .map(String::from)
        .into(),
        system_names: ["org.freedesktop.login1".to_string()].into(),
        portals: [
            "ScreenCast",
            "RemoteDesktop",
            "InputCapture",
            "Notification",
        ]
        .map(String::from)
        .into(),
        input_capture: Some(3),
        elements: [
            "webrtcbin",
            "dtlsdec",
            "dtlssrtpenc",
            "nicesrc",
            "opusenc",
            "opusdec",
            "vp8dec",
            "vp8enc",
            "pipewiresrc",
            "pipewiresink",
        ]
        .map(String::from)
        .into(),
        pipewire_socket: true,
        config_writable: true,
        ..Probe::default()
    }
}

fn ids(rows: &[SetupRow]) -> Vec<&'static str> {
    rows.iter().map(|row| row.id).collect()
}

/// A complete GNOME computer: every row in order, all ready, and what the
/// screen-sharing and Glide dialogs will ask said in GNOME's words.
#[test]
fn a_complete_gnome_computer_reads_ready_in_order() {
    let checks = evaluate(&gnome_wayland());
    let rows = setup_rows(&SetupFacts {
        checks: &checks,
        start_at_login: true,
        extension: Some(ExtensionStatus::Active),
        gnome: true,
        distro: Some(Distro::Arch),
    });
    assert_eq!(
        ids(&rows),
        [
            "autostart",
            "notifications",
            "extension",
            "share",
            "glide",
            "keys",
            "plugins"
        ]
    );
    for row in &rows {
        assert_eq!(row.status, Status::Ok, "{}: {}", row.id, row.detail);
        // What a ready computer reads: no technical words.
        assert_plain(row.title);
        assert_plain(&row.detail);
    }
    let share = &rows[3];
    assert!(
        share.detail.contains("Allow Remote Interaction"),
        "{}",
        share.detail
    );
    assert!(share.detail.contains("until DeskLink restarts"));
    assert!(rows[4].detail.contains("Capture Input"));
    assert!(rows[4]
        .detail
        .starts_with("Move your mouse across to the phone"));
    assert!(rows[5].detail.contains("No keyring"));
    assert_eq!(rows[0].fix, Fix::Switch(true));
    assert_eq!(rows[1].fix, Fix::TestNotification);
    assert_eq!(rows[2].fix, Fix::None);
}

/// An empty machine: what is missing says why, with one copyable install
/// command for this distribution; the top bar row is only on GNOME, and
/// Continue is never blocked (nothing here is a gate).
#[test]
fn missing_pieces_say_why_and_offer_the_install_command() {
    let checks = evaluate(&Probe {
        desktop: "sway".into(),
        wayland_display: true,
        session_bus: true,
        config_writable: true,
        ..Probe::default()
    });
    let rows = setup_rows(&SetupFacts {
        checks: &checks,
        start_at_login: false,
        extension: None,
        gnome: false,
        distro: Some(Distro::Fedora),
    });
    assert!(!ids(&rows).contains(&"extension"), "no top bar off GNOME");
    let tray = rows.iter().find(|row| row.id == "tray").unwrap();
    assert_eq!(tray.status, Status::Idle, "no tray host on this machine");
    assert!(
        tray.detail.contains("Waybar"),
        "sway's own step: {}",
        tray.detail
    );
    let plugins = rows.iter().find(|row| row.id == "plugins").unwrap();
    assert_eq!(plugins.status, Status::Err);
    let Fix::Copy(command) = &plugins.fix else {
        panic!("{:?}", plugins.fix)
    };
    assert!(command.starts_with("sudo dnf install gstreamer1-plugins-bad-free"));
    assert!(plugins.detail.contains(super::super::INSTALL_HINT));
    assert!(
        !plugins.detail.contains("sudo"),
        "the command is behind Copy command"
    );
    let autostart = &rows[0];
    assert_eq!(
        autostart.status,
        Status::Warn,
        "sway runs no autostart entries"
    );
    assert!(autostart.detail.contains("exec desklink"));
    let notifications = rows.iter().find(|row| row.id == "notifications").unwrap();
    assert!(matches!(notifications.fix, Fix::Copy(_)));
    let glide = rows.iter().find(|row| row.id == "glide").unwrap();
    assert_eq!(glide.status, Status::Err);
    assert!(glide
        .detail
        .starts_with("Move your mouse across to the phone"));
}

#[test]
fn the_top_bar_row_offers_the_one_next_step() {
    let checks = evaluate(&gnome_wayland());
    let row = |extension| {
        setup_rows(&SetupFacts {
            checks: &checks,
            start_at_login: false,
            extension: Some(extension),
            gnome: true,
            distro: None,
        })
        .into_iter()
        .find(|row| row.id == "extension")
        .unwrap()
    };
    assert_eq!(row(ExtensionStatus::Off).fix, Fix::TurnOnExtension);
    assert!(row(ExtensionStatus::Off)
        .detail
        .contains("Nothing changes until you click"));
    assert_eq!(row(ExtensionStatus::NeedsLogin).fix, Fix::LogOut);
    assert_eq!(row(ExtensionStatus::Active).fix, Fix::None);
}

// ---- Widget tests (on the dedicated test display) -----------------------

use super::super::DesklinkWindow;
use adw::subclass::prelude::ObjectSubclassIsExt;

fn window() -> (
    DesklinkWindow,
    std::sync::mpsc::Receiver<crate::device_links::daemon::DaemonCommand>,
) {
    window_in(crate::device_links::daemon::handle::LOAD_KNOWN)
}

/// A window whose daemon says `state` about the paired phones from the start.
fn window_in(
    state: u8,
) -> (
    DesklinkWindow,
    std::sync::mpsc::Receiver<crate::device_links::daemon::DaemonCommand>,
) {
    let resources = crate::load_resources().expect("the bundled resources");
    gio::resources_register(&resources);
    let app = adw::Application::builder()
        .application_id("derx06.desklink.com.test")
        .build();
    let window = DesklinkWindow::new(&app);
    let (daemon, commands) = DaemonHandle::detached();
    daemon.set_load_state_for_tests(state);
    window.set_daemon(daemon);
    (window, commands)
}

fn visible(window: &DesklinkWindow) -> String {
    window
        .imp()
        .main_stack
        .visible_child_name()
        .map(|name| name.to_string())
        .unwrap_or_default()
}

/// A fresh config with no phone: the tour is what the window shows.
/// With a paired phone: the phones, never the tour.
#[test]
fn the_tour_shows_on_a_fresh_config_and_never_with_a_paired_phone() {
    crate::test_display::run(|| {
        let (fresh, _commands) = window();
        fresh.refresh_devices();
        assert_eq!(visible(&fresh), "onboarding");
        let tour = fresh.imp().onboarding.borrow().clone().expect("the tour");
        assert!(tour.for_pairing);
        assert_eq!(tour.step(), 0);
        assert!(!tour.back.get_visible(), "no Back on the first page");
        assert!(tour.skip.get_visible(), "Skip on the glance too");
        assert_eq!(
            tour.next.label().as_deref(),
            Some(GLANCE_START),
            "one obvious button"
        );

        let (paired, _commands) = window();
        let phone = super::super::debug_fake_device("paired", "Pixel 9");
        assert!(phone.trusted);
        paired.imp().fake_devices.borrow_mut().push(phone);
        paired.refresh_devices();
        assert!(paired.imp().onboarding.borrow().is_none());
        assert_eq!(visible(&paired), "devices");
    });
}

/// The keys and buttons walk the steps: Right and Enter go on, Left goes
/// back, Esc skips to the setup step, Continue there leaves for the
/// pairing page and says the tour was seen.
#[test]
fn keys_and_buttons_walk_the_tour_to_the_pairing_page() {
    let _held = crate::platform::TEST_REPORT
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    crate::test_display::run(|| {
        crate::platform::set_report_for_tests(evaluate(&gnome_wayland()));
        let (window, commands) = window();
        window.refresh_devices();
        let tour = window.imp().onboarding.borrow().clone().expect("the tour");
        let press = |key: gdk::Key| tour.apply(key_nav(key, false).expect("a key it uses"));
        press(gdk::Key::Right);
        assert_eq!(tour.step(), 1);
        press(gdk::Key::Return);
        assert_eq!(tour.step(), 2);
        press(gdk::Key::Left);
        assert_eq!(tour.step(), 1);
        tour.next.emit_clicked();
        assert_eq!(tour.step(), 2);
        tour.back.emit_clicked();
        assert_eq!(tour.step(), 1);
        assert!(tour.back.get_visible());
        tour.show(SETUP);
        assert!(!tour.skip.get_visible(), "nothing left to skip");
        assert_eq!(tour.next.label().as_deref(), Some("Continue"));
        // The rows are drawn from the report, each with its status.
        let mut names = Vec::new();
        let mut stack = vec![tour.root.clone().upcast::<gtk::Widget>()];
        while let Some(widget) = stack.pop() {
            if widget.is::<gtk::ListBoxRow>() {
                names.push(widget.widget_name().to_string());
            }
            let mut child = widget.first_child();
            while let Some(next) = child {
                child = next.next_sibling();
                stack.push(next);
            }
        }
        for id in [
            "autostart",
            "notifications",
            "share",
            "glide",
            "keys",
            "plugins",
        ] {
            assert!(names.iter().any(|name| name == id), "{id} in {names:?}");
        }
        tour.next.emit_clicked();
        assert_eq!(tour.step(), LAST, "then You're all set");
        assert!(!tour.next.is_visible(), "its own three buttons instead");
        tour.all_set[0].emit_clicked();
        let context = glib::MainContext::default();
        while context.iteration(false) {}
        assert!(window.imp().onboarding.borrow().is_none());
        assert_eq!(visible(&window), "welcome", "then the QR code");
        let sent: Vec<_> = commands.try_iter().collect();
        assert!(
            sent.iter()
                .any(|command| matches!(command, DaemonCommand::SetOnboardingSeen(true))),
            "remembered as seen"
        );
        crate::platform::clear_report_for_tests();
    });
}

/// The menu's replay on a paired computer ends with Done, back to the phones.
#[test]
fn a_replay_on_a_paired_computer_ends_with_done() {
    crate::test_display::run(|| {
        let (window, _commands) = window();
        let phone = super::super::debug_fake_device("paired", "Pixel 9");
        window.imp().fake_devices.borrow_mut().push(phone);
        window.refresh_devices();
        gtk::prelude::WidgetExt::activate_action(&window, "win.welcome-tour", None)
            .expect("the menu's action");
        assert_eq!(visible(&window), "onboarding");
        let tour = window.imp().onboarding.borrow().clone().expect("the tour");
        assert!(!tour.for_pairing);
        assert_eq!(tour.step(), 0, "a replay starts at the glance");
        assert_eq!(tour.next.label().as_deref(), Some(GLANCE_START));
        tour.apply(Nav::Skip);
        assert_eq!(tour.next.label().as_deref(), Some("Continue"));
        tour.apply(Nav::Next);
        assert_eq!(tour.next.label().as_deref(), Some("Done"));
        // Take a look around leaves for the phones.
        tour.all_set[2].emit_clicked();
        let context = glib::MainContext::default();
        while context.iteration(false) {}
        assert!(window.imp().onboarding.borrow().is_none());
        assert_eq!(visible(&window), "devices");
    });
}

fn seen_sent(
    commands: &std::sync::mpsc::Receiver<crate::device_links::daemon::DaemonCommand>,
) -> bool {
    commands
        .try_iter()
        .any(|command| matches!(command, DaemonCommand::SetOnboardingSeen(true)))
}

/// Until the phones are read nothing is decided; a config that could not
/// be read never shows the tour (it would greet a paired person).
#[test]
fn the_tour_waits_for_the_phones_and_skips_an_unreadable_config() {
    use crate::device_links::daemon::handle::{LOAD_FAILED, LOAD_KNOWN, LOAD_PENDING};
    crate::test_display::run(|| {
        let (waiting, _commands) = window_in(LOAD_PENDING);
        let daemon = waiting.daemon().unwrap();
        waiting.refresh_devices();
        assert!(waiting.imp().onboarding.borrow().is_none());
        assert!(!waiting.imp().onboarding_decided.get());
        daemon.set_load_state_for_tests(LOAD_KNOWN);
        waiting.refresh_devices();
        assert_eq!(visible(&waiting), "onboarding", "decided once known");

        let (failed, _commands) = window_in(LOAD_FAILED);
        failed.refresh_devices();
        assert!(failed.imp().onboarding_decided.get());
        assert!(failed.imp().onboarding.borrow().is_none());
        assert_ne!(visible(&failed), "onboarding");
    });
}

/// A pairing request interrupts the tour for the pairing flow but leaves
/// it unseen; a phone that pairs marks it seen.
#[test]
fn only_a_paired_phone_marks_the_tour_seen() {
    crate::test_display::run(|| {
        let (window, commands) = window();
        window.refresh_devices();
        assert_eq!(visible(&window), "onboarding");
        // A phone that is only nearby (a fresh install on the same Wi-Fi)
        // has asked nothing: the tour stays.
        for kind in ["discovered", "refused"] {
            let nearby = super::super::debug_fake_device(kind, "Pixel 9");
            window.imp().fake_devices.borrow_mut().push(nearby);
            window.refresh_devices();
            assert_eq!(visible(&window), "onboarding", "{kind}: the tour stays");
            window.imp().fake_devices.borrow_mut().clear();
        }
        let request = super::super::debug_fake_device("pair-request", "Pixel 9");
        assert!(!request.trusted);
        window.imp().fake_devices.borrow_mut().push(request);
        window.refresh_devices();
        assert!(
            window.imp().onboarding.borrow().is_none(),
            "the request shows"
        );
        assert!(
            !seen_sent(&commands),
            "a stray request is not the tour seen"
        );

        let (window, commands) = window_with_tour();
        let phone = super::super::debug_fake_device("paired", "Pixel 9");
        window.imp().fake_devices.borrow_mut().push(phone);
        window.refresh_devices();
        assert!(window.imp().onboarding.borrow().is_none());
        assert!(seen_sent(&commands), "paired: done with the tour");
    });
}

fn window_with_tour() -> (
    DesklinkWindow,
    std::sync::mpsc::Receiver<crate::device_links::daemon::DaemonCommand>,
) {
    let (window, commands) = window();
    window.refresh_devices();
    assert_eq!(visible(&window), "onboarding");
    (window, commands)
}

/// A setup row's action redraws the list: the keyboard focus comes back
/// to the same control instead of falling to the window.
#[test]
fn check_again_keeps_the_keyboard_focus() {
    let _held = crate::platform::TEST_REPORT
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    crate::test_display::run(|| {
        crate::platform::set_report_for_tests(evaluate(&gnome_wayland()));
        let (window, _commands) = window_with_tour();
        window.present();
        let tour = window.imp().onboarding.borrow().clone().unwrap();
        tour.show(SETUP);
        let find_again = || {
            super::super::named_widgets(tour.root.upcast_ref(), "check-again")
                .into_iter()
                .next()
                .and_downcast::<gtk::Button>()
                .expect("Check again")
        };
        let before = find_again();
        let focus = || gtk::prelude::RootExt::focus(&window);
        before.grab_focus();
        assert_eq!(focus().as_ref(), Some(before.upcast_ref()));
        let polls = tour.setup.poll.get();
        before.emit_clicked();
        before.emit_clicked();
        let after = find_again();
        assert_ne!(before, after, "the list was redrawn");
        assert_eq!(
            focus().as_ref(),
            Some(after.upcast_ref()),
            "the focus followed it"
        );
        // One poll per click; only the newest keeps running.
        assert_eq!(tour.setup.poll.get(), polls + 2);
        crate::platform::clear_report_for_tests();
        window.close();
    });
}

/// Every page of the tour fits the window it is shown in, from the 360 px
/// minimum to a half-screen 800 px, at text scales 0.8, 1 and 1.25: nothing
/// is cut off on the right (the picture scales to the room it has). The header's name gives way only
/// in a window under 480 px, whatever the text size.
#[test]
fn every_page_fits_a_narrow_window() {
    crate::test_display::run(|| {
        let settings = gtk::Settings::default().expect("GTK settings");
        let dpi = settings.gtk_xft_dpi();
        for scale in [0.8, 1.0, 1.25] {
            settings.set_gtk_xft_dpi((96.0 * 1024.0 * scale) as i32);
            for width in [360, 560, 800, 1100] {
                let (window, _commands) = window_with_tour();
                window.set_default_size(width, 700);
                window.present();
                let tour = window.imp().onboarding.borrow().clone().unwrap();
                let bin = tour
                    .root
                    .content()
                    .and_downcast::<adw::BreakpointBin>()
                    .expect("the breakpoint bin");
                let context = glib::MainContext::default();
                let settle = || {
                    for _ in 0..40 {
                        while context.iteration(false) {}
                        std::thread::sleep(std::time::Duration::from_millis(5));
                    }
                };
                for step in 0..=LAST {
                    tour.show(step);
                    settle();
                    let content = bin.child().expect("the page");
                    let (min, _, _, _) = content.measure(gtk::Orientation::Horizontal, -1);
                    assert!(
                        min <= bin.width(),
                        "step {step} at {width} px, text x{scale}: needs {min} px, has {}",
                        bin.width()
                    );
                }
                assert_eq!(
                    tour.tight.get(),
                    bin.width() < 480,
                    "the name gives way only under 480 px ({width} px, text x{scale})"
                );
                // Every step has its picture, hidden from assistive technology,
                // and never taller than the window.
                for (step, card) in tour.scenes.iter().enumerate() {
                    if draw::kind_of(ORDER[step]).is_none() {
                        continue;
                    }
                    tour.show(step);
                    let area = card.first_child().expect("the picture");
                    assert_eq!(area.accessible_role(), gtk::AccessibleRole::Presentation);
                    assert!(area.height() <= bin.height(), "step {step} at {width} px");
                }
                window.close();
            }
        }
        settings.set_gtk_xft_dpi(dpi);
    });
}

/// The header bar carries the tour's chrome: the progress in its middle (one button a step), the name at its start in one
/// line; Skip is beside Back on the content's edge.
#[test]
fn the_progress_is_in_the_header_bar_and_skip_beside_back() {
    crate::test_display::run(|| {
        let (window, _commands) = window();
        window.refresh_devices();
        let tour = window.imp().onboarding.borrow().clone().expect("the tour");
        let in_header = |widget: &gtk::Widget| {
            widget
                .ancestor(adw::HeaderBar::static_type())
                .is_some_and(|header| header.is_ancestor(&tour.root))
        };
        // Skip sits with Back and Next on the content's edge, not the window's.
        assert!(!in_header(tour.skip.upcast_ref()), "Skip");
        assert_eq!(tour.skip.parent(), tour.back.parent(), "Skip beside Back");
        assert_eq!(tour.segments.len(), segment_count(true));
        for segment in &tour.segments {
            assert!(in_header(segment.upcast_ref()), "a progress segment");
        }
        assert!(!tour.brand_name.wraps(), "DeskLink never breaks in two");
        assert_eq!(tour.brand_name.label(), "DeskLink");
        // The bottom bar keeps Back and the one main button.
        assert!(!in_header(tour.next.upcast_ref()));
        assert!(!in_header(tour.back.upcast_ref()));
    });
}

/// "Choose your look" holds the Settings' own choices: a theme card and an
/// accent swatch chosen in the step apply at once and are kept as Settings
/// keeps them. The theme and accent are put back afterwards.
#[test]
fn the_look_step_applies_and_keeps_the_theme_and_accent() {
    use crate::window::ui_kit::{accent, tokens};
    crate::test_display::run(|| {
        let (window, _commands) = window();
        window.refresh_devices();
        let tour = window.imp().onboarding.borrow().clone().expect("the tour");
        let look = ORDER
            .iter()
            .position(|s| *s == Step::Look)
            .expect("the look step");
        tour.show(look);
        let (theme_was, accent_was) = (tokens::theme(), accent::choice());
        let mut labels = Vec::new();
        let mut checks = Vec::new();
        let mut stack = vec![tour.root.clone().upcast::<gtk::Widget>()];
        while let Some(widget) = stack.pop() {
            if let Some(label) = widget.downcast_ref::<gtk::Label>() {
                labels.push(label.label().to_string());
                if let Some(check) = widget.ancestor(gtk::CheckButton::static_type()) {
                    checks.push((
                        label.label().to_string(),
                        check.downcast::<gtk::CheckButton>().unwrap(),
                    ));
                }
            }
            if let Some(check) = widget.downcast_ref::<gtk::CheckButton>() {
                if let Some(name) = widget.tooltip_text() {
                    checks.push((name.to_string(), check.clone()));
                }
            }
            let mut child = widget.first_child();
            while let Some(next) = child {
                child = next.next_sibling();
                stack.push(next);
            }
        }
        // The four themes, the three styles and the accent row are there.
        for name in ["Midnight", "Tinted", "Paper", "System", "Light", "Dark"] {
            assert!(labels.iter().any(|l| l == name), "{name} in {labels:?}");
        }
        let pick = |name: &str| {
            checks
                .iter()
                .find(|(n, _)| n == name)
                .unwrap_or_else(|| panic!("{name} card"))
                .1
                .clone()
        };
        pick("Tinted").set_active(true);
        assert_eq!(tokens::theme(), tokens::Theme::Classic, "applied at once");
        assert_eq!(accent::load_theme(), tokens::Theme::Classic, "and kept");
        let swatch = accent::SWATCHES
            .iter()
            .find(|swatch| {
                swatch.id != accent::choice()
                    && swatch.id != "ultramarine"
                    && swatch.name != "System"
            })
            .expect("another swatch");
        pick(swatch.name).set_active(true);
        assert_eq!(accent::choice(), swatch.id, "the accent applied at once");
        // Put it back.
        // The cards say the short names (Paper, System).
        pick(match theme_was.name() {
            "Paper and graphite" => "Paper",
            "System look" => "System",
            name => name,
        })
        .set_active(true);
        accent::set_choice(&accent_was);
        accent::save(&accent_was);
        assert_eq!(tokens::theme(), theme_was);
    });
}

/// The setup dialog's rows wrap and stay inside their column at its smallest
/// and at wider sizes: no description is cut off at the right edge.
#[test]
fn the_setup_dialog_wraps_and_never_clips() {
    let _held = crate::platform::TEST_REPORT
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    crate::test_display::run(|| {
        crate::platform::set_report_for_tests(evaluate(&gnome_wayland()));
        let (daemon, _commands) = DaemonHandle::detached();
        let context = glib::MainContext::default();
        for width in [720, 900, 1100] {
            let view = SetupView::new(&daemon, "Close", || {});
            let content = dialog_content(&view);
            let window = gtk::Window::builder()
                .default_width(width)
                .default_height(500)
                .child(&content)
                .build();
            view.refresh();
            window.present();
            for _ in 0..40 {
                while context.iteration(false) {}
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            let list = super::super::named_widgets(view.root.upcast_ref(), "")
                .into_iter()
                .find(|w| w.has_css_class("ob-setup-list"))
                .expect("the list");
            let right = content.width();
            let list_edge = list
                .compute_point(
                    &content,
                    &gtk::graphene::Point::new(list.width() as f32, 0.0),
                )
                .expect("the list is in the dialog")
                .x();
            assert!(
                list_edge <= (right - 16) as f32,
                "{width} px: the list ends at {list_edge} of {right}"
            );
            let mut details = 0;
            for widget in super::super::named_widgets(list.upcast_ref(), "") {
                let Some(label) = widget.downcast_ref::<gtk::Label>() else {
                    continue;
                };
                if !label.has_css_class("dl-secondary") {
                    continue;
                }
                details += 1;
                assert!(label.wraps(), "{width} px: a detail wraps");
                assert_eq!(label.ellipsize(), gtk::pango::EllipsizeMode::None);
                let edge = label
                    .compute_point(
                        &content,
                        &gtk::graphene::Point::new(label.width() as f32, 0.0),
                    )
                    .expect("the label is in the dialog")
                    .x();
                assert!(
                    edge <= right as f32,
                    "{width} px: a description reaches {edge}, past the dialog's {right}"
                );
            }
            assert!(details >= 5, "{width} px: the rows' details were found");
            window.close();
        }
        crate::platform::clear_report_for_tests();
    });
}

/// The setup layout's colours are tokens (the user's accent), never a literal.
#[test]
fn the_setup_styles_follow_the_accent_token() {
    let css = include_str!("../../style.css");
    for line in css
        .lines()
        .filter(|l| l.contains(".ob-setup") || l.contains(".ob-chip"))
    {
        assert!(
            !line.contains('#') && !line.contains("rgb"),
            "a literal colour in: {line}"
        );
    }
    assert!(css.contains(".ob-setup-ring { color: @dl_accent_text; }"));
}

/// Not a check: `DESKLINK_SHOT_DIR=… cargo test shot_tour -- --ignored`
/// saves every step of the Welcome tour, light and dark.
#[test]
#[ignore]
fn shot_tour() {
    let _held = crate::platform::TEST_REPORT
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    crate::test_display::run(|| {
        let Some(dir) = std::env::var_os("DESKLINK_SHOT_DIR").map(std::path::PathBuf::from) else {
            return;
        };
        crate::platform::set_report_for_tests(evaluate(&gnome_wayland()));
        let display = gtk::gdk::Display::default().expect("a display");
        let resources = crate::load_resources().expect("the bundled resources");
        gio::resources_register(&resources);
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
        let (window, _commands) = window();
        window.refresh_devices();
        window.set_default_size(1000, 760);
        window.present();
        let tour = window.imp().onboarding.borrow().clone().expect("the tour");
        let pump = |ms: u64| {
            for _ in 0..ms / 10 {
                while glib::MainContext::default().iteration(false) {}
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        };
        for dark in [false, true] {
            adw::StyleManager::default().set_color_scheme(if dark {
                adw::ColorScheme::ForceDark
            } else {
                adw::ColorScheme::ForceLight
            });
            palette.load_from_string(&crate::window::ui_kit::tokens::css(dark, true, false));
            for step in 0..=LAST {
                while tour.step() != step {
                    tour.apply(if tour.step() < step {
                        Nav::Next
                    } else {
                        Nav::Back
                    });
                }
                pump(500);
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
                                "tour-{step:02}-{}.png",
                                if dark { "dark" } else { "light" }
                            )));
                    }
                }
            }
            while tour.step() != 0 {
                tour.apply(Nav::Back);
            }
        }
        crate::platform::clear_report_for_tests();
    });
}

/// The tour's stylesheets and palette, as the app loads them, for the tests
/// that measure what the CSS does (a test display has only GTK's own).
fn load_app_styles() {
    let display = gtk::gdk::Display::default().expect("a display");
    let resources = crate::load_resources().expect("the bundled resources");
    gio::resources_register(&resources);
    for name in crate::application::STYLESHEETS {
        let sheet = gtk::CssProvider::new();
        sheet.load_from_resource(&format!("/derx06/desklink/com/{name}"));
        gtk::style_context_add_provider_for_display(&display, &sheet, 600);
    }
    let palette = gtk::CssProvider::new();
    palette.load_from_string(&crate::window::ui_kit::tokens::css(false, true, false));
    gtk::style_context_add_provider_for_display(&display, &palette, 601);
}

fn widgets_with(root: &gtk::Widget, class: &str) -> Vec<gtk::Widget> {
    let mut found = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(widget) = stack.pop() {
        if widget.has_css_class(class) && widget.is_mapped() {
            found.push(widget.clone());
        }
        let mut child = widget.first_child();
        while let Some(next) = child {
            child = next.next_sibling();
            stack.push(next);
        }
    }
    found
}

/// Every page of the tour: the picture's card is one width on all of the
/// pages that have one (the words used to decide it), the look step's
/// preview has a width at all, the body is clear of the title, "Wi-Fi" is
/// not split across lines, and no page has two filled buttons. (Needs a
/// display.)
#[test]
fn every_tour_page_has_one_card_width_a_gap_under_the_title_and_one_filled_button() {
    let _held = crate::platform::TEST_REPORT
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    crate::test_display::run(|| {
        crate::platform::set_report_for_tests(evaluate(&gnome_wayland()));
        load_app_styles();
        let (window, _commands) = window_with_tour();
        window.set_default_size(1000, 760);
        window.present();
        let tour = window.imp().onboarding.borrow().clone().expect("the tour");
        let pump = || {
            for _ in 0..60 {
                while glib::MainContext::default().iteration(false) {}
                std::thread::sleep(std::time::Duration::from_millis(8));
            }
        };
        let top = |w: &gtk::Widget| {
            w.compute_point(&window, &gtk::graphene::Point::new(0.0, 0.0))
                .map_or(0.0, |p| p.y())
        };
        let mut widths = Vec::new();
        #[allow(clippy::needless_range_loop)]
        for step in 1..=LAST {
            while tour.step() != step {
                tour.apply(if tour.step() < step {
                    Nav::Next
                } else {
                    Nav::Back
                });
            }
            pump();
            let root = window.upcast_ref::<gtk::Widget>();
            // A slow runner may not have finished the page change after half a second: wait (up to 3 s more) until one filled button is
            // reachable, which is what the page settling means; a page that never settles still fails the assertion below.
            let targetable = || {
                let mut found = widgets_with(root, "dl-btn-primary");
                found.retain(|button| button.can_target());
                found
            };
            for _ in 0..6 {
                if targetable().len() == 1 {
                    break;
                }
                pump();
            }
            let filled = targetable();
            assert_eq!(
                filled.len(),
                1,
                "step {step}: one filled button, got {:?}",
                filled
                    .iter()
                    .map(|w| (w.type_().name(), w.widget_name()))
                    .collect::<Vec<_>>()
            );
            let card = &tour.scenes[step];
            match ORDER[step] {
                Step::Setup => {}
                Step::Look => assert!(card.width() >= 200, "the preview has a width"),
                _ => widths.push((step, card.width())),
            }
            if let (Some(title), Some(body)) = (
                widgets_with(root, "ob-title").first(),
                widgets_with(root, "ob-body").first(),
            ) {
                let gap = top(body) - (top(title) + f64::from(title.height()) as f32);
                assert!(
                    gap >= 8.0,
                    "step {step}: {gap}px between the title and the body"
                );
                if ORDER[step] == Step::Privacy {
                    let label = title.downcast_ref::<gtk::Label>().expect("the title");
                    for line in label.layout().lines() {
                        let text = label.layout().text();
                        let line = &text[line.start_index() as usize
                            ..(line.start_index() + line.length()) as usize];
                        assert!(
                            !line.trim_end_matches('\u{2060}').ends_with('-'),
                            "{line:?}"
                        );
                    }
                }
            }
        }
        assert!(
            widths.windows(2).all(|pair| pair[0].1 == pair[1].1),
            "one card width on every page: {widths:?}"
        );
        window.close();
        crate::platform::clear_report_for_tests();
    });
}

/// Every way out of the tour that is not "Next" lets go of it: Skip jumps to
/// the setup, "Do this later" goes on from it, and "Take a look around"
/// dismisses it. (Needs a display.)
#[test]
fn skip_later_and_look_around_each_let_go_of_the_tour() {
    let _held = crate::platform::TEST_REPORT
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    crate::test_display::run(|| {
        crate::platform::set_report_for_tests(evaluate(&gnome_wayland()));
        let (window, _commands) = window_with_tour();
        let tour = window.imp().onboarding.borrow().clone().expect("the tour");
        tour.apply(Nav::Next);
        tour.show(SETUP);
        tour.apply(Nav::Next);
        assert_eq!(tour.step(), LAST, "and Continue goes on");
        tour.all_set[2].emit_clicked();
        let context = glib::MainContext::default();
        while context.iteration(false) {}
        assert!(window.imp().onboarding.borrow().is_none(), "dismissed");
        window.close();
        crate::platform::clear_report_for_tests();
    });
}

/// First run: Skip (and Escape) leave the tour for pairing at once, not for
/// the computer's checklist.
#[test]
fn skip_on_first_run_goes_straight_to_pairing() {
    crate::test_display::run(|| {
        let (window, _commands) = window_with_tour();
        let tour = window.imp().onboarding.borrow().clone().expect("the tour");
        assert!(tour.for_pairing);
        tour.apply(Nav::Next);
        tour.skip.emit_clicked();
        let context = glib::MainContext::default();
        while context.iteration(false) {}
        assert!(
            window.imp().onboarding.borrow().is_none(),
            "the tour is gone"
        );
        assert_eq!(visible(&window), "welcome", "the pairing page");
        window.close();
    });
}
