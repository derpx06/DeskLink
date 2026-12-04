//! Website screenshots: the real window and dialogs, dark Midnight theme with
//! the Ultramarine accent, drawn with made-up devices and content only.
//! Ignored: run it on its own, on a private Xvfb and D-Bus, e.g.
//!
//! ```sh
//! Xvfb :95 -screen 0 4096x2560x24 &
//! DESKLINK_TEST_DISPLAY=:95 GDK_SCALE=2 DESKLINK_SHOT_SIZE=0 DESKLINK_SHOT_OUT=/path/to/desktop/midnight \
//!   unshare -Urn --uts sh -c 'hostname studio; exec dbus-run-session --config-file=EMPTY_BUS.conf -- \
//!   cargo test --locked website_shots -- --ignored --nocapture'
//! ```
//!
//! (`DESKLINK_SHOT_SIZE=1` for 1920x1200; the bus config lists no services,
//! so nothing is activated; the hostname is the one Settings shows.)

use super::debug_verbs::{debug_fake_device, debug_ui_verb};
use super::*;
use crate::device_links::device::{DeviceNotification, MediaStatus};

/// Logical window sizes and the scale each is drawn at, with the file suffix.
const SIZES: [(i32, i32, f32, &str); 2] = [(1440, 900, 2.0, ""), (1920, 1200, 1.0, "-1920x1200")];

fn pump(ms: u64) {
    let context = glib::MainContext::default();
    for _ in 0..ms / 10 {
        // Bounded: an animation keeps a source ready forever.
        for _ in 0..200 {
            if !context.iteration(false) {
                break;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// Every visible toplevel to `dir/name.png` (the main window) or
/// `dir/name-<title>.png`, at `scale`, open popovers drawn under their button.
fn shoot(main: &DesklinkWindow, dir: &std::path::Path, name: &str, scale: f32) {
    pump(400);
    for window in gtk::Window::list_toplevels() {
        let Ok(window) = window.downcast::<gtk::Window>() else {
            continue;
        };
        if !window.is_visible() {
            continue;
        }
        let file = if window == *main.upcast_ref::<gtk::Window>() {
            format!("{name}.png")
        } else {
            let title: String = window
                .title()
                .unwrap_or_default()
                .chars()
                .map(|c| {
                    if c.is_alphanumeric() {
                        c.to_ascii_lowercase()
                    } else {
                        '-'
                    }
                })
                .collect();
            format!("{name}-{title}.png")
        };
        let Some(renderer) = window.renderer() else {
            continue;
        };
        let (w, h) = (window.width() as f32, window.height() as f32);
        let snapshot = gtk::Snapshot::new();
        snapshot.scale(scale, scale);
        gtk::WidgetPaintable::new(Some(&window)).snapshot(&snapshot, w.into(), h.into());
        let mut stack = vec![window.clone().upcast::<gtk::Widget>()];
        while let Some(widget) = stack.pop() {
            if let Some(popover) = widget.downcast_ref::<gtk::Popover>() {
                if let Some(bounds) = popover
                    .is_visible()
                    .then(|| popover.parent())
                    .flatten()
                    .and_then(|anchor| anchor.compute_bounds(&window))
                {
                    snapshot.save();
                    snapshot.translate(&gtk::graphene::Point::new(
                        bounds.x(),
                        bounds.y() + bounds.height(),
                    ));
                    gtk::WidgetPaintable::new(Some(popover)).snapshot(
                        &snapshot,
                        popover.width().into(),
                        popover.height().into(),
                    );
                    snapshot.restore();
                }
            }
            let mut child = widget.first_child();
            while let Some(next) = child {
                child = next.next_sibling();
                stack.push(next);
            }
        }
        let Some(node) = snapshot.to_node() else {
            continue;
        };
        let viewport = gtk::graphene::Rect::new(0.0, 0.0, w * scale, h * scale);
        renderer
            .render_texture(node, Some(&viewport))
            .save_to_png(dir.join(&file))
            .expect("the screenshot is saved");
        eprintln!("[shots] {file}");
    }
}

fn note(
    id: &str,
    app: &str,
    title: &str,
    text: &str,
    ago_min: i64,
    icon: Option<String>,
) -> DeviceNotification {
    DeviceNotification {
        id: id.into(),
        app_name: app.into(),
        title: title.into(),
        text: text.into(),
        ticker: String::new(),
        is_clearable: true,
        request_reply_id: (app == "Messages" || app == "Signal").then(|| format!("r{id}")),
        actions: Vec::new(),
        silent: false,
        time: glib::real_time() / 1000 - ago_min * 60_000,
        app_icon: icon,
    }
}

/// The made-up phone and tablet, with neutral notifications and a track.
fn demo_devices() -> Vec<DeviceView> {
    let mut phone = debug_fake_device("paired:phone", "Pixel 9");
    let icons: Vec<Option<String>> = phone
        .notifications
        .iter()
        .map(|n| n.app_icon.clone())
        .collect();
    phone.notifications = vec![
        note(
            "1",
            "Signal",
            "Sam",
            "Running ten minutes late, save me a seat",
            2,
            icons[1].clone(),
        ),
        note(
            "2",
            "Messages",
            "Jordan",
            "Photos from the weekend are in the shared album",
            6,
            icons[0].clone(),
        ),
        note(
            "3",
            "Calendar",
            "Design review in 15 minutes",
            "Room 4 · 14:00 – 14:30",
            12,
            None,
        ),
        note(
            "4",
            "GitHub",
            "Pull request approved",
            "acme/website #128 · new landing page",
            40,
            None,
        ),
        note(
            "5",
            "Bank",
            "Card payment",
            "12.40 EUR at Corner Café",
            95,
            None,
        ),
    ];
    phone.media_status = Some(MediaStatus {
        player: "Music".into(),
        player_list: vec!["Music".into()],
        title: "Night Drive".into(),
        artist: "The Example Band".into(),
        album: "City Lights".into(),
        is_playing: true,
        volume: Some(60),
        position: Some(84_000),
        length: Some(236_000),
        can_seek: true,
        position_at: None,
        seek_hold: None,
        album_art_url: None,
        album_art: None,
    });
    let mut pad = debug_fake_device("paired:tablet", "Pad");
    pad.notifications.clear();
    if let Some(battery) = pad.battery_status.as_mut() {
        battery.current_charge = 64;
        battery.is_charging = false;
    }
    vec![phone, pad]
}

/// Shared terminals with neutral output (a shell that prints and waits).
fn demo_terminals() {
    let scripts = [
        ("npm run dev", "printf '\\033[32m$\\033[0m npm run dev\\n\\n  VITE v6.0.3  ready in 312 ms\\n\\n  Local:   http://localhost:5173/\\n  Network: use --host to expose\\n'"),
        ("Server status", "printf '\\033[32m$\\033[0m uptime\\n 14:02:11 up 3 days,  2:41,  1 user,  load average: 0.42, 0.38, 0.31\\n\\033[32m$\\033[0m git status\\nOn branch main\\nnothing to commit, working tree clean\\n'"),
    ];
    let mut registry = crate::device_links::pty::registry::registry()
        .lock()
        .expect("registry");
    for (title, script) in scripts {
        let mut command = portable_pty::CommandBuilder::new("sh");
        command.args(["-c", &format!("{script}; exec sleep 3600")]);
        command.env("HOME", "/home/alex");
        let _ = registry.create_in(
            Some(command),
            24,
            80,
            "desk",
            Some(std::path::Path::new("/tmp")),
            Some(title),
        );
    }
}

#[test]
#[ignore = "writes the website's screenshots; run by hand on a private display"]
fn website_shots() {
    let out = std::path::PathBuf::from(
        std::env::var_os("DESKLINK_SHOT_OUT").expect("DESKLINK_SHOT_OUT names the output folder"),
    );
    std::fs::create_dir_all(&out).expect("the output folder");
    let _held = crate::platform::TEST_REPORT
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    demo_report();
    crate::test_display::run(move || {
        let resources = crate::load_resources().expect("the bundled resources");
        gio::resources_register(&resources);
        let app = adw::Application::builder()
            .application_id("derx06.desklink.com.test")
            .build();
        // The theme and accent, kept as Settings keeps them (so its cards show it).
        use crate::window::ui_kit::{accent, tokens};
        tokens::set_theme(tokens::Theme::Mango);
        accent::save_theme(tokens::Theme::Mango);
        accent::set_choice("ultramarine");
        accent::save("ultramarine");
        crate::application::save_appearance("dark");
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
        eprintln!(
            "[shots] accent {:?}",
            tokens::value_th(
                tokens::Theme::Mango,
                "ultramarine",
                "dl_accent",
                true,
                false
            )
        );
        let display = gtk::gdk::Display::default().expect("a display");
        for name in crate::application::STYLESHEETS {
            let sheet = gtk::CssProvider::new();
            sheet.load_from_resource(&format!("/derx06/desklink/com/{name}"));
            gtk::style_context_add_provider_for_display(&display, &sheet, 600);
        }
        let modern = adw::minor_version() >= 6;
        let palette = gtk::CssProvider::new();
        palette.load_from_string(&tokens::css(true, modern, false));
        gtk::style_context_add_provider_for_display(&display, &palette, 601);
        let accent_sheet = gtk::CssProvider::new();
        accent_sheet.load_from_string(&tokens::accent_css(true, modern, false));
        gtk::style_context_add_provider_for_display(&display, &accent_sheet, 801);
        register_fonts();
        gtk::IconTheme::for_display(&display).add_resource_path("/derx06/desklink/com/icons");

        let config = glib::user_config_dir().join("desklink");
        crate::device_links::notes::install(config.join("notes"));
        crate::device_links::contacts::install(config.join("contacts"));
        let bucket = glib::user_data_dir().join("Bucket");
        let _ = std::fs::create_dir_all(&bucket);
        std::env::set_var("DESKLINK_FAKE_BUCKET", &bucket);
        let window = DesklinkWindow::new(&app);
        let (daemon, _commands) = DaemonHandle::detached();
        daemon.set_load_state_for_tests(crate::device_links::daemon::handle::LOAD_KNOWN);
        window.set_daemon(daemon);
        let e = |line: &str| {
            let mut parts = line.splitn(3, ' ');
            let (verb, id, arg) = (
                parts.next().unwrap_or(""),
                parts.next().unwrap_or(""),
                parts.next().unwrap_or(""),
            );
            eprintln!("[shots] > {line}");
            assert!(
                debug_ui_verb(&window, verb, id, arg),
                "a debug verb: {line}"
            );
            pump(150);
        };
        e("no-needs on");
        let devices = demo_devices();
        let phone_id = devices[0].id.clone();
        let mut devices = devices.into_iter();
        window
            .imp()
            .fake_devices
            .borrow_mut()
            .extend(devices.next());
        e("fake-art");
        window.imp().fake_devices.borrow_mut().extend(devices);
        window.select_device(&phone_id);
        demo_terminals();
        for (n, (name, size, ago, way)) in [
            ("Boarding pass.pdf", 182_000u64, 4, "in"),
            ("Screenshot 2026-12-01.png", 1_240_000, 25, "in"),
            ("Slides final.key", 48_000_000, 70, "out"),
            ("IMG_2041.jpg", 3_100_000, 180, "in"),
        ]
        .into_iter()
        .enumerate()
        {
            let _ = n;
            e(&format!(
                "fake-file 0 {way} {ago} {size} {}",
                name.replace(' ', "_")
            ));
        }
        e("fake-transfer fast:Holiday_video.mp4 -2100000000/3400000000");
        e("fake-titled-note Groceries|Oranges, oat milk, coffee beans, basil");
        e("fake-titled-note Ideas_for_the_landing_page|Lead with **one** clear sentence.|Show the phone and the desk together.");
        e("fake-titled-note Trip_to_Lisbon|A long weekend in May.||- [x] Book flights|- [x] Find a place near Alfama|- [ ] Pack the travel adapter|- [ ] Museum tickets for Saturday||**Day one:** tram 28, then lunch by the river.");
        e("fake-snippet Thanks,_talk_soon!");
        window.present();
        pump(800);

        // One size per process (`DESKLINK_SHOT_SIZE` = 0 or 1): the second
        // round in one process stalled on reopened windows and dialogs.
        let size: usize = std::env::var("DESKLINK_SHOT_SIZE")
            .ok()
            .and_then(|n| n.parse().ok())
            .unwrap_or(0);
        for (width, height, scale, suffix) in SIZES.into_iter().skip(size).take(1) {
            e(&format!("window-size {width} {height}"));
            pump(800);
            let shot = |name: &str| shoot(&window, &out, &format!("{name}{suffix}"), scale);
            // A scene in a window of its own: only that window, as NAME.png.
            let shot_other = |name: &str| {
                let name = format!("{name}{suffix}");
                shoot(&window, &out, &name, scale);
                let _ = std::fs::remove_file(out.join(format!("{name}.png")));
                for entry in std::fs::read_dir(&out)
                    .expect("the output folder")
                    .flatten()
                {
                    let file = entry.file_name().to_string_lossy().to_string();
                    if file.starts_with(&format!("{name}-"))
                        && !file.starts_with(&format!("{name}-1920"))
                    {
                        let _ = std::fs::rename(entry.path(), out.join(format!("{name}.png")));
                    }
                }
            };
            e("page home");
            e("nav content");
            pump(600);
            shot("home");
            e("open-player");
            pump(600);
            shot_other("now-playing");
            close_others(&window);
            e("page files");
            pump(800);
            shot("files");
            e("fake-bucket");
            pump(600);
            e("bucket-open top");
            pump(800);
            shot("bucket");
            e("page notes");
            pump(500);
            e("open-note 0");
            pump(600);
            shot("notes");
            e("page notifications");
            pump(600);
            shot("notifications");
            e("page terminals");
            pump(1200);
            shot("terminals");
            e("page contacts");
            e("fake-contacts 24");
            pump(800);
            e("open-contact lookup-0");
            pump(600);
            shot("contacts");
            e("dial-pad");
            pump(600);
            shot("dial-pad");
            e("close-dialog");
            e("page home");
            pump(400);
            e("palette");
            pump(500);
            shot("find-anything");
            e("palette");
            e("page settings");
            pump(800);
            for section in ["0", "0.1", "1", "2", "3", "4", "5"] {
                e("settings-page list");
                // "0.1" (Appearance) as a click on its tab: the deep link scrolls past the title.
                if section == "0.1" {
                    e("settings-page 0");
                    pump(600);
                    e("press Appearance");
                } else {
                    e(&format!("settings-page {section}"));
                }
                pump(1000);
                e("settings-page scroll 0");
                pump(300);
                shot(&format!("settings-{section}"));
            }
            e("settings-page list");
            e("page home");
            let _ = crate::device_links::pairing_qr::start(
                "demo0desk0id",
                b"demo certificate",
                Some("studio".into()),
                &[std::net::Ipv4Addr::new(192, 168, 1, 20)],
                1716,
            );
            e("open-pair");
            pump(800);
            shot("pair-qr");
            e("close-dialog");
            let nearby = debug_fake_device("discovered:tablet", "Galaxy Tab");
            let nearby_id = nearby.id.clone();
            window.imp().fake_devices.borrow_mut().push(nearby);
            window.imp().snapshots.borrow_mut().clear();
            window.refresh_devices();
            e("open-codes");
            pump(800);
            shot("pair-codes");
            e("close-dialog");
            window
                .imp()
                .fake_devices
                .borrow_mut()
                .retain(|d| d.id != nearby_id);
            // A new tablet asking to pair: the six-digit code to compare.
            let asking = debug_fake_device("pair-request:tablet", "Galaxy Tab");
            let asking_id = asking.id.clone();
            window.imp().fake_devices.borrow_mut().push(asking);
            window.imp().snapshots.borrow_mut().clear();
            window.refresh_devices();
            window.select_device(&asking_id);
            pump(1000);
            shot("pair-request");
            window
                .imp()
                .fake_devices
                .borrow_mut()
                .retain(|d| d.id != asking_id);
            window.imp().snapshots.borrow_mut().clear();
            window.refresh_devices();
            window.select_device(&phone_id);
            pump(600);
            // It probes this machine again on opening: the demo report is
            // stored over that answer until the dialog has shown it.
            {
                // Straight in, not `e` (its pump lets the dialog read the real
                // probe first); the demo report is the last one stored while
                // its poll reads one.
                debug_ui_verb(&window, "system-check", "", "");
                for _ in 0..400 {
                    demo_report();
                    pump(10);
                }
                pump(800);
                shot("system-check");
                e("close-dialog");
                pump(5000);
                demo_report();
                pump(600);
            }
            // Still pictures: the tour's animations cost seconds a frame in software.
            gtk::Settings::default()
                .expect("settings")
                .set_gtk_enable_animations(false);
            for step in 0..=super::onboarding::LAST {
                e(&format!("onboarding start {step}"));
                pump(800);
                shot(&format!("tour-{step:02}"));
            }
            e("onboarding skip");
            e("page home");
            e("phone-screen live");
            pump(1200);
            shot_other("phone-screen");
            gtk::Settings::default()
                .expect("settings")
                .set_gtk_enable_animations(true);
            e("phone-screen close");
            close_others(&window);
            pump(300);
        }
    });
}

/// What the System check and the tour read: a complete GNOME Wayland desk,
/// never this machine's probes.
fn demo_report() {
    crate::platform::set_report_for_tests(crate::platform::evaluate(&crate::platform::Probe {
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
        pulse_socket: true,
        tray_host: true,
        screencast_sources: Some(7),
        terminals: ["ptyxis".to_string()].into(),
        config_writable: true,
        ..Default::default()
    }));
}

/// Closes every window but the main one (Now playing, Phone screen).
fn close_others(main: &DesklinkWindow) {
    for window in gtk::Window::list_toplevels() {
        if let Ok(window) = window.downcast::<gtk::Window>() {
            if window != *main.upcast_ref::<gtk::Window>() && window.is_visible() {
                window.close();
            }
        }
    }
    pump(300);
}

/// The bundled fonts, as the application registers them at startup.
fn register_fonts() {
    #[link(name = "fontconfig")]
    extern "C" {
        fn FcConfigAppFontAddFile(config: *mut std::ffi::c_void, file: *const u8) -> i32;
    }
    let dir = glib::user_cache_dir().join("desklink-shots-fonts");
    let _ = std::fs::create_dir_all(&dir);
    for name in gio::resources_enumerate_children(
        "/derx06/desklink/com/fonts",
        gio::ResourceLookupFlags::NONE,
    )
    .unwrap_or_default()
    .iter()
    .filter(|name| name.ends_with(".ttf"))
    {
        let Ok(bytes) = gio::resources_lookup_data(
            &format!("/derx06/desklink/com/fonts/{name}"),
            gio::ResourceLookupFlags::NONE,
        ) else {
            continue;
        };
        let path = dir.join(name.as_str());
        if std::fs::write(&path, &*bytes).is_ok() {
            let file = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()).expect("a path");
            // SAFETY: a null config is fontconfig's current one; the path is NUL-terminated.
            unsafe { FcConfigAppFontAddFile(std::ptr::null_mut(), file.as_ptr().cast()) };
        }
    }
}
