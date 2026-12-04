//! The views the click-everything harness ([`super::tap_everything`]) runs
//! over. Each `tap_test!` builds the real window on the real application
//! object (its `app.*` actions), a detached daemon and made-up devices, on the
//! test display only, and fails on any panic, GLib warning, blocked click or
//! dead control the harness finds.
//!
//! Re-run: `flock /tmp/claude-1000/desklink-cargo.lock env CARGO_TARGET_DIR=$PWD/target
//! DESKLINK_TEST_DISPLAY=:94 cargo test --locked window::tap_scenarios`

use super::tap_everything::{assert_sandbox, is_inner, pump, sandboxed, Tap};
use super::*;
use crate::application::DesklinkApplication;
use crate::device_links::daemon::DaemonCommand;

/// The window, the commands it sent, the app that owns the actions.
pub(super) struct Rig {
    pub app: DesklinkApplication,
    pub window: DesklinkWindow,
    pub commands: std::sync::mpsc::Receiver<DaemonCommand>,
}

/// A window with `devices` (debug_fake_device kinds and names) and the first
/// one selected.
pub(super) fn rig(devices: &[(&str, &str)]) -> Rig {
    let resources = crate::load_resources().expect("the bundled resources");
    gio::resources_register(&resources);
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
    palette.load_from_string(&crate::window::ui_kit::tokens::css(true, true, false));
    gtk::style_context_add_provider_for_display(&display, &palette, 601);
    eprintln!("TAP rig: styles loaded");
    let (daemon, commands) = DaemonHandle::detached();
    daemon.set_load_state_for_tests(crate::device_links::daemon::handle::LOAD_KNOWN);
    let app = DesklinkApplication::for_tap_tests(daemon);
    eprintln!("TAP rig: app registered");
    let window = app.main_window();
    eprintln!("TAP rig: window built");
    window.set_default_size(1180, 760);
    for (kind, name) in devices {
        debug_verbs::debug_ui_verb(&window, "fake-device", kind, name);
    }
    if !devices.is_empty() {
        debug_verbs::debug_ui_verb(&window, "select", "0", "");
    }
    window.present();
    eprintln!("TAP rig: presented");
    pump(300);
    window.refresh_devices();
    pump(100);
    Rig {
        app,
        window,
        commands,
    }
}

impl Rig {
    pub fn finish(self) {
        // The window is hide-on-close: really end it.
        self.window.set_hide_on_close(false);
        self.window.destroy();
        pump(30);
    }
}

/// Runs `body` in the sandboxed child on the test display.
/// The parent only starts the child and checks that it clicked.
macro_rules! tap_test {
    ($name:ident, $body:expr) => {
        #[test]
        fn $name() {
            let path = concat!(module_path!(), "::", stringify!($name));
            let path = path.split_once("::").map_or(path, |(_, rest)| rest);
            if !is_inner() {
                let summary = sandboxed(path);
                let clicked: usize = summary
                    .iter()
                    .filter_map(|l| l.strip_prefix("TAP view="))
                    .filter_map(|l| l.rsplit_once("clicks="))
                    .filter_map(|(_, n)| n.trim().parse::<usize>().ok())
                    .sum();
                assert!(clicked > 0, "nothing was clicked:\n{summary:#?}");
                for line in &summary {
                    println!("{line}");
                }
                return;
            }
            crate::test_display::run(|| {
                assert_sandbox();
                let mut tap = Tap::new();
                let body: fn(&mut Tap) = $body;
                body(&mut tap);
                tap.finish();
            });
        }
    };
}

const PAGES_TO_TAP: [&str; 8] = [
    "home",
    "files",
    "notes",
    "notifications",
    "terminals",
    "contacts",
    "settings",
    "actions",
];

fn every_page(tap: &mut Tap, rig: &Rig, prefix: &str) {
    for page in PAGES_TO_TAP {
        rig.window.show_page(page);
        pump(150);
        tap.view(&format!("{prefix}/{page}"), rig.window.upcast_ref());
        while rig.commands.try_recv().is_ok() {}
    }
}

tap_test!(no_devices_every_page, |tap| {
    let rig = rig(&[]);
    every_page(tap, &rig, "no-devices");
    rig.finish();
});

tap_test!(one_connected_phone_every_page, |tap| {
    let rig = rig(&[("paired", "Pixel 9")]);
    every_page(tap, &rig, "connected");
    rig.finish();
});
