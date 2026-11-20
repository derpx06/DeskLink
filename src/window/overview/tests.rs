//! Tests of Home: tile columns, words, links to send, terminals and notifications cards, and the page on a real GTK display (Xvfb).

use super::*;
use crate::device_links::packet::PACKET_TYPE_PING;

/// No open terminal is a question with an answer, not a dead end.
#[test]
fn hand_off_with_no_terminal_offers_to_start_one() {
    let (heading, body, start) = no_terminal_words("Pixel 9");
    assert_eq!(heading, "No terminal to hand off");
    assert!(body.starts_with("Start one now?") && body.contains("on Pixel 9"));
    assert_eq!(start, "Start one");
}

#[test]
fn charging_says_when_the_phone_will_be_full() {
    assert_eq!(charging_words(None), "charging");
    assert_eq!(charging_words(Some(-1)), "charging");
    assert_eq!(charging_words(Some(0)), "charging");
    assert_eq!(
        charging_words(Some(25 * 60_000)),
        "charging, full in 25 min"
    );
    assert_eq!(charging_words(Some(30_000)), "charging, full in 1 min");
    assert_eq!(
        charging_words(Some(95 * 60_000)),
        "charging, full in 1 h 35 min"
    );
}

#[test]
fn a_typed_link_gets_a_scheme_and_text_is_not_a_link() {
    assert_eq!(
        link_to_send("gnome.org/news").as_deref(),
        Some("https://gnome.org/news")
    );
    assert_eq!(
        link_to_send(" http://10.0.0.2:8080/x ").as_deref(),
        Some("http://10.0.0.2:8080/x")
    );
    assert_eq!(link_to_send("not a link"), None);
    assert_eq!(link_to_send("localhost"), None);
    assert_eq!(link_to_send(""), None);
}

/// The same vectors as `tests/model.test.mjs` (`looksLikeLink`).
#[test]
fn only_web_addresses_and_site_names_become_links() {
    for (typed, sent) in [
        ("https://example.org/a?b=c", "https://example.org/a?b=c"),
        ("http://example.org", "http://example.org"),
        ("example.org", "https://example.org"),
        (
            "www.example.com/path?x=1",
            "https://www.example.com/path?x=1",
        ),
        ("sub.example.co.uk", "https://sub.example.co.uk"),
        ("example.org:8080/x", "https://example.org:8080/x"),
        ("HTTPS://Example.org", "HTTPS://Example.org"),
        ("http://localhost:3000", "http://localhost:3000"),
    ] {
        assert_eq!(link_to_send(typed).as_deref(), Some(sent), "{typed}");
    }
    for typed in [
        "README.md",
        "notes.txt",
        "photo.jpg",
        "foo.md/bar",
        "archive.tar.gz",
        "file:///etc/passwd",
        "ftp://example.org",
        "javascript:alert.x",
        "mailto:a@b.org",
        "data:text/plain,hi",
        "https://",
        "http:///x",
        "https://exa mple.org",
        "hello",
        "1.2.3",
        "192.168.1.1",
        "a..b.org",
        "-a.org",
        "example.org:abc",
        "example.org:",
        "https://good.com@evil.org",
        "[::1]:80",
    ] {
        assert_eq!(link_to_send(typed), None, "{typed}");
    }
}

/// Six tiles in a row, then three by two, then two by three: never one
/// alone on a line, from the width the row has and the width a tile needs
/// (the owner's 1920 px window showed five, then More alone).
#[test]
fn the_tile_row_never_leaves_an_orphan() {
    // Tiles of 140 px with 12 px gaps: six need 900, three 444.
    assert_eq!(tile_columns(900, 140), 6);
    assert_eq!(
        tile_columns(880, 140),
        3,
        "five would fit: not six, so three"
    );
    assert_eq!(tile_columns(444, 140), 3);
    assert_eq!(tile_columns(443, 140), 2);
    assert_eq!(tile_columns(200, 140), 2, "two at least: the row wraps");
    for (width, tile) in [(1000, 150), (700, 150), (300, 150), (1600, 230)] {
        assert_eq!(6 % tile_columns(width, tile), 0, "{width}");
    }
}

#[test]
fn the_live_strip_and_the_card_words_are_sentences() {
    assert_eq!(
        live_detail("viewing your screen", None),
        "Viewing your screen"
    );
    assert_eq!(
        live_detail("in a terminal, viewing your screen", Some("14:02")),
        "In a terminal, viewing your screen · since 14:02"
    );
    assert_eq!(
        live_detail("a second display", Some("")),
        "A second display"
    );
    assert_eq!(terminals_words(0, 0, "Pixel"), "0 open");
    assert_eq!(
        terminals_words(2, 1, "Pixel"),
        "2 open · 1 shared with Pixel"
    );
}

/// A tile that cannot be used says why in a word, with the same words as
/// the status pill.
#[test]
fn a_tile_that_cannot_be_used_says_why() {
    let info = crate::device_links::device_info::DeviceInfo::local("p".into(), "Pixel".into());
    let mut device = DeviceView::from_info(&info, "10.0.0.2".into(), true);
    device.status = DeviceStatus::Paired;
    device.feature_transport_ready = true;
    let reason = |device: &DeviceView| {
        blocker(
            Feature::Send(PACKET_TYPE_PING),
            &PhoneFacts::from_device(device),
        )
        .map(|need| super::super::requirements::short(&need))
    };
    device.incoming_capabilities = vec![PACKET_TYPE_PING.into()];
    assert_eq!(reason(&device), None);
    device.feature_transport_ready = false;
    assert_eq!(reason(&device), Some("Connecting…"));
    device.status = DeviceStatus::Unreachable;
    assert_eq!(reason(&device), Some("Can't reach"));
    assert_eq!(
        Presentation::of(&device).word,
        reason(&device).unwrap(),
        "the pill and the tile agree"
    );
}

/// The hero's name is two lines at most, then an ellipsis, and a heading
/// for screen readers. (Needs a display.)
#[test]
fn a_long_name_is_two_lines_then_cut() {
    crate::test_display::run(|| {
        let long = "Aman's Pixel 9 Pro XL Fold ".repeat(6);
        let name = gtk::Label::builder()
            .label(&long)
            .css_classes(["dl-band-name"])
            .build();
        tidy_name(&name, &long);
        assert_eq!(name.lines(), 2);
        assert_eq!(name.ellipsize(), gtk::pango::EllipsizeMode::End);
        assert!(name.wraps() && name.has_css_class("dl-band-name"));
        assert_eq!(name.accessible_role(), gtk::AccessibleRole::Heading);
    });
}

/// Every label under `root`, and the widgets carrying `class`.
fn words_and(root: &gtk::Widget, class: &str) -> (Vec<String>, Vec<gtk::Widget>) {
    let all = named_widgets(root, "");
    let words = all
        .iter()
        .filter_map(|w| w.downcast_ref::<gtk::Label>())
        .map(|label| label.label().to_string())
        .collect();
    let marked = all.into_iter().filter(|w| w.has_css_class(class)).collect();
    (words, marked)
}

/// Away for hours: "Can't reach" is said once (the pill and one line), with
/// one Try again and no stale "dropped while it was being set up"; the
/// hero's two buttons are left out (nothing to send to), the battery reads
/// as old, and a tablet is drawn as one. (Needs a display.)
#[test]
fn an_away_tablet_says_so_once_and_nothing_reads_as_live() {
    crate::test_display::run(|| {
        let info =
            crate::device_links::device_info::DeviceInfo::local("t".into(), "emulator".into());
        let mut device = DeviceView::from_info(&info, "10.0.0.2".into(), true);
        device.device_type = "tablet".into();
        device.status = DeviceStatus::Unreachable;
        device.last_seen = Some(1_700_000_000);
        device.battery_status = Some(crate::device_links::device::BatteryStatus {
            current_charge: 100,
            is_charging: false,
            battery_quantity: None,
            threshold_event: None,
            charge_time_remaining: None,
        });
        let (daemon, _commands) = crate::device_links::daemon::DaemonHandle::detached();
        let once = |device: &DeviceView| {
            let band = hero(&daemon, device, false);
            let root = band.upcast_ref::<gtk::Widget>().clone();
            let (words, _) = words_and(&root, "");
            let reach = words.iter().filter(|w| w.contains("Can't reach")).count();
            let retries = named_widgets(&root, "hero-reconnect").len();
            (root, words, reach, retries)
        };

        let (root, words, reach, retries) = once(&device);
        assert_eq!((reach, retries), (1, 1), "{words:?}");
        assert!(!words.iter().any(|w| w.contains("being set up")));
        assert!(
            named_widgets(&root, "hero-actions").is_empty(),
            "no greyed Send files and Send clipboard: nothing to send them to"
        );
        let (_, stale) = words_and(&root, "dl-stale");
        assert_eq!(stale.len(), 2, "the ring and its percent");
        // The device card draws its preview (not an icon): a tablet as one.
        let shape = |device: &DeviceView| preview::shape_of(&device.device_type);
        assert_eq!(shape(&device), preview::Shape::Tablet);
        assert_eq!(named_widgets(&root, "device-preview").len(), 1);

        // The ladder's own "Can't reach … · Try again" adds nothing more.
        device.last_error = Some(crate::device_links::webrtc::coordinator::unavailable_words(
            "emulator",
        ));
        let (_, words, reach, retries) = once(&device);
        assert_eq!((reach, retries), (1, 1), "{words:?}");

        // Live: no Try again, nothing dimmed, and a phone is a phone.
        device.last_error = None;
        device.device_type = "phone".into();
        device.status = DeviceStatus::Paired;
        device.feature_transport_ready = true;
        device.last_seen = None;
        device.incoming_capabilities = vec![
            PACKET_TYPE_SHARE_REQUEST.into(),
            crate::device_links::packet::PACKET_TYPE_CLIPBOARD.into(),
        ];
        let (root, _, reach, retries) = once(&device);
        assert_eq!((reach, retries), (0, 0));
        assert!(words_and(&root, "dl-unavailable").1.is_empty());
        assert!(words_and(&root, "dl-stale").1.is_empty());
        assert_eq!(shape(&device), preview::Shape::Phone);
        assert_eq!(named_widgets(&root, "device-preview").len(), 1);
    });
}

#[test]
fn the_device_type_picks_the_preview_shape() {
    use preview::{shape_of, Shape};
    assert_eq!(shape_of("phone"), Shape::Phone);
    assert_eq!(shape_of("tablet"), Shape::Tablet);
    assert_eq!(shape_of("Tablet"), Shape::Tablet);
    for other in ["", "tv", "desktop", "laptop", "unknown"] {
        assert_eq!(shape_of(other), Shape::Phone, "{other}: a generic phone");
    }
    let (pw, ph) = Shape::Phone.area();
    let (tw, th) = Shape::Tablet.area();
    assert!(ph > pw && tw > pw && th >= ph.min(th), "a tablet is wider");
}

/// Motion only while something moves, and never when animations are off.
#[test]
fn the_preview_moves_only_when_something_moves() {
    use preview::{needs_ticks, Link};
    assert!(!preview::motion_allowed(false));
    assert!(preview::motion_allowed(true));
    // Settled and idle: no frame clock.
    assert!(!needs_ticks(Link::Up, false, false, 5_000, 5_000));
    assert!(!needs_ticks(Link::Down, true, true, 5_000, 5_000));
    // A link coming up, charging, music, a level change, connecting.
    assert!(needs_ticks(Link::Up, false, false, 100, 5_000));
    assert!(needs_ticks(Link::Up, true, false, 5_000, 5_000));
    assert!(needs_ticks(Link::Up, false, true, 5_000, 5_000));
    assert!(needs_ticks(Link::Up, false, false, 5_000, 100));
    assert!(needs_ticks(Link::Connecting, false, false, 5_000, 5_000));
}

#[test]
fn the_level_eases_in_a_quarter_second_and_the_bars_stay_in_range() {
    use preview::{eq_heights, level_now, TRANSITION_MS};
    const { assert!(TRANSITION_MS <= 250) };
    assert_eq!(level_now(0.0, 0.8, 0), 0.0);
    assert!((level_now(0.0, 0.8, TRANSITION_MS) - 0.8).abs() < 1e-9);
    assert!((level_now(0.8, 0.2, 10_000) - 0.2).abs() < 1e-9);
    let mid = level_now(0.0, 1.0, TRANSITION_MS / 2);
    assert!(mid > 0.5 && mid < 1.0, "eased out");
    for i in 0..200 {
        for h in eq_heights(f64::from(i) * 0.1, true) {
            assert!((0.1..=1.0).contains(&h));
        }
    }
    assert_eq!(eq_heights(3.3, false), [0.2; 4], "paused: low and still");
}

fn track(title: &str, playing: bool) -> crate::device_links::device::MediaStatus {
    crate::device_links::device::MediaStatus {
        player: "Spotify".into(),
        player_list: vec!["Spotify".into()],
        title: title.into(),
        artist: "Arijit Singh".into(),
        album: String::new(),
        is_playing: playing,
        volume: Some(60),
        position: Some(72_000),
        length: Some(281_000),
        can_seek: true,
        position_at: None,
        seek_hold: None,
        album_art_url: None,
        album_art: None,
    }
}

/// The owner played music and Home showed nothing. On the desk the row
/// shows for any player the phone reports while the link is live (here); the
/// phone only reports when its Music controls are on (off by default there:
/// `MprisReceiverPlugin.isEnabledByDefault`), so Home now says so.
#[test]
fn the_media_row_shows_for_a_live_player_and_paused_and_hides_otherwise() {
    let info = crate::device_links::device_info::DeviceInfo::local("p".into(), "Pixel".into());
    let mut device = DeviceView::from_info(&info, "10.0.0.2".into(), true);
    device.status = DeviceStatus::Paired;
    device.feature_transport_ready = true;
    assert!(media_to_show(&device).is_none(), "no player");
    device.media_status = Some(track("Kesariya", true));
    assert!(media_to_show(&device).is_some());
    device.media_status = Some(track("Kesariya", false));
    assert!(media_to_show(&device).is_some(), "paused keeps Play");
    device.media_status = Some(track("", true));
    assert!(media_to_show(&device).is_some(), "playing, no title yet");
    device.media_status = Some(track("", false));
    assert!(media_to_show(&device).is_none(), "an empty player");
    device.media_status = Some(track("Kesariya", true));
    device.feature_transport_ready = false;
    assert!(
        media_to_show(&device).is_none(),
        "stale while the link is down"
    );
}

#[test]
fn track_times_read_as_clocks() {
    assert_eq!(clock(0), "0:00");
    assert_eq!(clock(72_000), "1:12");
    assert_eq!(clock(281_999), "4:41");
    assert_eq!(clock(3_723_000), "1:02:03");
    assert_eq!(clock(-5), "0:00");
}

/// The card shows the panel inside it (to the right when wide), and nothing
/// when no player: it reflows without a gap. (Needs a display.)
#[test]
fn the_device_card_holds_the_music_and_reflows_without_it() {
    crate::test_display::run(|| {
        let info = crate::device_links::device_info::DeviceInfo::local("p".into(), "Pixel".into());
        let mut device = DeviceView::from_info(&info, "10.0.0.2".into(), true);
        device.status = DeviceStatus::Paired;
        device.feature_transport_ready = true;
        device.connection_path = Some("lan".into());
        device.incoming_capabilities = vec![PACKET_TYPE_MPRIS_REQUEST.into()];
        let (daemon, _commands) = crate::device_links::daemon::DaemonHandle::detached();
        let silent = hero(&daemon, &device, true);
        assert!(named_widgets(silent.upcast_ref(), "now-playing").is_empty());
        // The preview and the identity; the music is the identity's last
        // part, and with none there is nothing in its place.
        assert_eq!(silent.observe_children().n_items(), 2);
        let parts = |card: &gtk::Box| card.last_child().unwrap().observe_children().n_items();
        let without = parts(&silent);
        device.media_status = Some(track("Kesariya", true));
        let card = hero(&daemon, &device, true);
        let (words, _) = words_and(card.upcast_ref(), "");
        assert!(words.iter().any(|w| w == "Kesariya"), "{words:?}");
        assert!(words.iter().any(|w| w.starts_with("Arijit Singh")));
        assert_eq!(named_widgets(card.upcast_ref(), "now-playing").len(), 1);
        assert_eq!(
            parts(&card),
            without + 1,
            "the music adds one strip, no gap"
        );
        assert_eq!(
            card.last_child()
                .unwrap()
                .last_child()
                .unwrap()
                .widget_name(),
            "now-playing"
        );
        assert_eq!(card.orientation(), gtk::Orientation::Horizontal);
        assert_eq!(
            hero(&daemon, &device, false).orientation(),
            gtk::Orientation::Vertical
        );
    });
}

/// The Files card's rows: every tile the same size and x, names at one x,
/// none taller than 44 px. (Needs a display.)
#[test]
fn the_file_rows_line_up() {
    crate::test_display::run(|| {
        let list = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .css_classes(["bucket-recent"])
            .build();
        for (name, glyph) in [
            ("pop-quest-release.keystore", "text-x-generic-symbolic"),
            (
                "Screencast From 2026-02-12 20-18-53.mp4",
                "video-x-generic-symbolic",
            ),
            ("Pictures to documents", "folder-symbolic"),
        ] {
            let row = gtk::Box::builder().spacing(10).build();
            let tile = gtk::Box::builder().css_classes(["home-file-tile"]).build();
            tile.append(&gtk::Image::builder().icon_name(glyph).hexpand(true).build());
            row.append(&tile);
            let label = ellipsized(name, &[]);
            label.set_hexpand(true);
            row.append(&label);
            row.append(&ellipsized("From this computer", &["caption"]));
            list.append(&row);
        }
        align_file_rows(list.upcast_ref());
        let window = gtk::Window::builder()
            .default_width(420)
            .child(&list)
            .build();
        window.present();
        spin();
        let mut xs = Vec::new();
        let mut row = list.first_child();
        while let Some(r) = row {
            let tile = r.first_child().unwrap();
            let name = tile.next_sibling().unwrap();
            let (tb, nb) = (
                tile.compute_bounds(&list).unwrap(),
                name.compute_bounds(&list).unwrap(),
            );
            assert_eq!(tile.width(), FILE_TILE_PX);
            assert_eq!(tile.height(), FILE_TILE_PX);
            assert!(r.height() <= FILE_ROW_MAX_PX, "row {}", r.height());
            xs.push((tb.x(), nb.x()));
            row = r.next_sibling();
        }
        assert!(xs.windows(2).all(|w| w[0] == w[1]), "{xs:?}");
        window.destroy();
    });
}

#[test]
fn a_long_copied_line_is_cut_short() {
    let long = "x".repeat(500);
    let shown = preview_line(&format!("{long}\nsecond"));
    assert_eq!(shown.chars().count(), 201);
    assert!(shown.ends_with('…'));
    assert_eq!(preview_line("short\nmore"), "short");
}

/// A window showing Home for a fake phone in `state`, `width` px wide.
fn home_window(state: &str, width: i32) -> super::super::DesklinkWindow {
    home_window_of(state, width, |_| {})
}

/// A paired fake phone, changed by `change` first.
fn home_window_with(
    width: i32,
    change: impl FnOnce(&mut DeviceView),
) -> super::super::DesklinkWindow {
    home_window_of("paired", width, change)
}

fn home_window_of(
    state: &str,
    width: i32,
    change: impl FnOnce(&mut DeviceView),
) -> super::super::DesklinkWindow {
    use adw::subclass::prelude::ObjectSubclassIsExt;
    let resources = crate::load_resources().expect("the bundled resources");
    gtk::gio::resources_register(&resources);
    let app = adw::Application::builder()
        .application_id("derx06.desklink.com.test")
        .build();
    let window = super::super::DesklinkWindow::new(&app);
    let (daemon, _commands) = DaemonHandle::detached();
    window.set_daemon(daemon);
    let mut phone = super::super::debug_fake_device(state, "Pixel 9");
    change(&mut phone);
    let id = phone.id.clone();
    window.imp().fake_devices.borrow_mut().push(phone);
    window.select_device(&id);
    // A narrow window shows the sidebar first: the page, as after a click.
    window.imp().split_view.set_show_content(true);
    window.set_default_size(width, 1000);
    window.present();
    let context = gtk::glib::MainContext::default();
    for _ in 0..60 {
        while context.iteration(false) {}
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    window.refresh_devices();
    for _ in 0..60 {
        while context.iteration(false) {}
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    window
}

fn shown(window: &super::super::DesklinkWindow, name: &str) -> Option<gtk::Widget> {
    named_widgets(window.upcast_ref(), name)
        .into_iter()
        .find(|widget| widget.is_mapped())
}

/// Home is a bento grid: twelve columns on a big window, two on a middling
/// one, one on a narrow one, chosen from the page's width (`grid_columns`),
/// every widget in its row at full width and the tiles never orphaned. At
/// every width the page fits: nothing is wider than the window. The test
/// display is 1280 px wide, so the wide state is set as the breakpoint sets
/// it, and the breakpoint's own condition is checked. (Needs a display.)
#[test]
fn home_uses_a_big_window_and_fits_every_width() {
    use adw::subclass::prelude::ObjectSubclassIsExt;
    crate::test_display::run(|| {
        let check = |window: &super::super::DesklinkWindow, width: i32| {
            // The grid is placed once the page's width is known.
            spin();
            let grid = shown(window, "home-bento").expect("Home's grid");
            let page = window.imp().page_stack.width();
            let columns =
                bento::grid_columns(content_width(window), super::super::refresh::large_text());
            assert!(
                grid.has_css_class(&format!("cols-{columns}")),
                "{width} px (page {page}): {columns} columns"
            );
            // The quick actions are in the grid, across its width.
            let tiles = shown(window, "tile-row").expect("the quick actions");
            assert!(
                tiles.is_ancestor(&grid),
                "{width} px: the actions are in the grid"
            );
            let (min, _, _, _) = grid.measure(gtk::Orientation::Horizontal, -1);
            assert!(min <= width, "{width} px: Home needs {min} px");
            if let Some(tiles) = tiles.downcast_ref::<gtk::FlowBox>() {
                let columns = tiles.max_children_per_line();
                assert_eq!(
                    6 % columns,
                    0,
                    "{width} px: {columns} tiles a row, no orphan"
                );
            }
        };
        for width in [360, 800, 1100] {
            let window = home_window("paired", width);
            check(&window, width);
            window.close();
        }
        // The page area at the breakpoint: 1200 px (a window of about 1500).
        let window = home_window("paired", 1280);
        let imp = window.imp();
        assert_eq!(
            imp.wide_breakpoint
                .condition()
                .map(|c| c.to_str().to_string())
                .as_deref(),
            Some("min-width: 1200sp")
        );
        imp.compact.set(false);
        imp.wide.set(true);
        window.apply_layout();
        check(&window, 1200);
        let clamp = shown(&window, "home-clamp")
            .and_downcast::<adw::Clamp>()
            .unwrap();
        assert_eq!(clamp.maximum_size(), HOME_WIDE_WIDTH);
        imp.wide.set(false);
        window.apply_layout();
        check(&window, 1200);
        assert_eq!(clamp.maximum_size(), HOME_WIDTH);
        window.close();
    });
}

/// Away, Home is the hero and what came in: no row of tiles that each say
/// "Can't reach", no setup steps that need the phone, no feature list
/// repeating it; Try again is there once. (Needs a display.)
#[test]
fn an_away_phone_gets_a_calm_home() {
    crate::test_display::run(|| {
        let window = home_window("unreachable", 1920);
        assert!(shown(&window, "tile-row").is_none(), "no tiles");
        assert!(shown(&window, "finish-setup").is_none(), "no setup steps");
        assert!(shown(&window, "home-see-all").is_none(), "no See all link");
        assert_eq!(
            named_widgets(window.upcast_ref(), "hero-reconnect")
                .iter()
                .filter(|widget| widget.is_mapped())
                .count(),
            1,
            "one Try again"
        );
        window.close();

        let window = home_window("paired", 1920);
        assert!(shown(&window, "tile-row").is_some(), "back: the tiles");
        assert!(shown(&window, "home-see-all").is_some(), "back: See all");
        assert!(
            shown(&window, "everything").is_none(),
            "the feature list is the All actions page's now"
        );
        window.close();
    });
}

fn spin() {
    let context = gtk::glib::MainContext::default();
    for _ in 0..60 {
        while context.iteration(false) {}
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// The real breakpoint, crossed by resizing the window both ways, and the
/// tile row re-measured from the width its column then has (read after the
/// main loop ran, not before the new allocation). The test display is 1280
/// px wide, so the text scale is 0.75: 1200sp is then 900 px. (Needs a
/// display.)
#[test]
fn home_crosses_the_breakpoint_when_the_window_is_resized() {
    use adw::subclass::prelude::ObjectSubclassIsExt;
    crate::test_display::run(|| {
        let settings = gtk::Settings::default().expect("GTK settings");
        let dpi = settings.gtk_xft_dpi();
        settings.set_gtk_xft_dpi((96.0 * 1024.0 * 0.75) as i32);
        let window = home_window("paired", 1280);
        let tiles_fit = |window: &super::super::DesklinkWindow| {
            let tiles = shown(window, "tile-row")
                .and_downcast::<gtk::FlowBox>()
                .expect("the tile row");
            let column = tiles.parent().expect("its column").width();
            let tile = tiles
                .first_child()
                .map(|child| child.measure(gtk::Orientation::Horizontal, -1).1)
                .unwrap();
            assert_eq!(
                tiles.max_children_per_line(),
                tile_columns(column, tile),
                "columns from the width the row has now ({column} px)"
            );
        };
        // The grid's columns follow the page's width as it is now.
        let columns = |window: &super::super::DesklinkWindow| {
            let grid = shown(window, "home-bento").expect("the grid");
            [12, 2, 1]
                .into_iter()
                .find(|n| grid.has_css_class(&format!("cols-{n}")))
        };
        for (width, wide) in [(1280, true), (700, false), (1280, true)] {
            window.set_visible(false);
            window.set_default_size(width, 1000);
            window.present();
            spin();
            assert_eq!(window.imp().wide.get(), wide, "{width} px");
            assert_eq!(
                columns(&window),
                Some(bento::grid_columns(
                    content_width(&window),
                    super::super::refresh::large_text()
                )),
                "{width} px"
            );
            tiles_fit(&window);
        }
        window.close();
        settings.set_gtk_xft_dpi(dpi);
    });
}

/// The reconnect ladder gave up while the phone still reads as paired: the
/// same calm Home as away (the owner's screen had six greyed tiles, the
/// setup steps and the feature list under "Can't reach · Try again"). A
/// phone still connecting keeps its tiles. (Needs a display.)
#[test]
fn a_phone_the_ladder_gave_up_on_is_away_too() {
    crate::test_display::run(|| {
        let mut device = super::super::debug_fake_device("paired", "Pixel 9");
        device.feature_transport_ready = false;
        assert!(!phone_away(&device), "connecting is not away");
        device.last_error = Some(crate::device_links::webrtc::coordinator::unavailable_words(
            "Pixel 9",
        ));
        assert!(phone_away(&device), "the ladder gave up");
        device.last_error = None;
        device.status = DeviceStatus::Unreachable;
        assert!(phone_away(&device));

        let window = home_window_with(1100, |device| {
            device.feature_transport_ready = false;
            device.last_error = Some(crate::device_links::webrtc::coordinator::unavailable_words(
                &device.name,
            ));
        });
        assert!(shown(&window, "tile-row").is_none(), "no tiles");
        assert!(shown(&window, "finish-setup").is_none(), "no setup steps");
        assert!(shown(&window, "home-see-all").is_none(), "no See all link");
        assert!(shown(&window, "hero-actions").is_none(), "no greyed Send");
        window.close();

        let window = home_window_with(1100, |device| device.feature_transport_ready = false);
        assert!(
            shown(&window, "tile-row").is_some(),
            "connecting: the tiles stay"
        );
        window.close();
    });
}

/// The other pages on a big window use the width for structure: Files and
/// the Bucket wider with eight cards a line, the Notes list wider beside the
/// note, four terminals a line; back to their usual layout below the
/// breakpoint. A page shown while the window is already big is laid out for
/// it at once (show_page runs the layout pass: nothing else is called here).
/// (Needs a display.)
#[test]
fn the_other_pages_use_a_big_window() {
    use adw::subclass::prelude::ObjectSubclassIsExt;
    crate::test_display::run(|| {
        let window = home_window("paired", 1280);
        let imp = window.imp();
        let notes = || {
            named_widgets(window.upcast_ref(), "notes-split")
                .into_iter()
                .next()
                .and_downcast::<adw::NavigationSplitView>()
                .expect("the Notes split")
        };
        let check = |wide: bool| {
            imp.compact.set(false);
            imp.wide.set(wide);
            // Only the pages being shown: show_page lays them out.
            for page in ["files", "terminals", "contacts", "settings", "notes"] {
                assert!(window.show_page(page), "{page}");
                spin();
            }
            for clamp in named_widgets(window.upcast_ref(), "files-clamp") {
                let clamp = clamp.downcast::<adw::Clamp>().unwrap();
                // One column whatever the window (flat lists read best so).
                assert_eq!(clamp.maximum_size(), super::super::FILES_WIDTH);
            }
            for grid in named_widgets(window.upcast_ref(), "card-grid") {
                let grid = grid.downcast::<gtk::FlowBox>().unwrap();
                assert_eq!(grid.max_children_per_line(), if wide { 8 } else { 5 });
            }
            // The Bucket's grid takes the same rule, from 6.
            assert_eq!(window.card_columns(6), if wide { 8 } else { 6 });
            assert_eq!(window.card_columns(5), if wide { 8 } else { 5 });
            let split = notes();
            assert_eq!(split.max_sidebar_width(), if wide { 420.0 } else { 320.0 });
            assert_eq!(
                split.sidebar_width_fraction(),
                if wide { 0.32 } else { 0.25 }
            );
            for grid in named_widgets(window.upcast_ref(), "terminal-grid") {
                let grid = grid.downcast::<gtk::FlowBox>().unwrap();
                // The terminals grid is 3, 2 or 1 columns by its own width
                // (`ui_kit::grid`), not by the window class.
                assert_eq!(grid.max_children_per_line(), 3);
            }
            // Settings: the pages beside the open one on a big window.
            for side in named_widgets(window.upcast_ref(), "settings-side") {
                assert_eq!(side.is_visible(), wide, "the Settings side list");
            }
            // ... and then the overview does not list the six sections or
            // show a second search.
            for name in ["settings-overview-rows", "settings-overview-search"] {
                for widget in named_widgets(window.upcast_ref(), name) {
                    assert_eq!(widget.is_visible(), !wide, "{name}");
                }
            }
            // Contacts: the chosen contact beside the list on a big window.
            for pane in named_widgets(window.upcast_ref(), "contacts-pane") {
                assert_eq!(pane.is_visible(), wide, "the contact pane");
            }
            // The one-a-line list of moving files is not a card grid.
            for moving in named_widgets(window.upcast_ref(), "moving") {
                let moving = moving.downcast::<gtk::FlowBox>().unwrap();
                assert_eq!(moving.max_children_per_line(), 1);
            }
        };
        check(true);
        check(false);
        check(true);
        assert!(
            !named_widgets(window.upcast_ref(), "files-clamp").is_empty(),
            "Files was drawn"
        );
        window.close();
    });
}

/// Between the overlay (860sp) and 1000sp the sidebar is a narrow rail: the
/// breakpoint applies when the window is resized into that range, the
/// sidebar really is narrow (the header's title and two buttons would keep
/// it wide), the page names are hidden and said in tooltips, the phone card's
/// tooltip names the phone, and it all goes back above 1000sp. (Needs a
/// display; the window is 900 px wide at text scale 1.)
#[test]
fn the_sidebar_is_a_narrow_rail_on_a_middling_window() {
    use adw::subclass::prelude::ObjectSubclassIsExt;
    crate::test_display::run(|| {
        // Live: created wide, then resized into the rail's range.
        let window = home_window("paired", 1280);
        let imp = window.imp();
        assert!(!imp.rail.get(), "the full list at 1280 px");
        let names = || {
            named_widgets(imp.nav_list.upcast_ref(), "")
                .into_iter()
                .filter(|w| w.has_css_class("nav-label"))
                .collect::<Vec<_>>()
        };
        window.set_default_size(900, 700);
        window.present();
        spin();
        let header_buttons = || named_widgets(imp.sidebar_header.upcast_ref(), "rail-hide");
        // The phone switcher's popover is the card's, not its face: its words stay.
        let switcher_words = || {
            let mut out = Vec::new();
            let mut stack = vec![imp
                .device_card
                .popover()
                .expect("the switcher")
                .upcast::<gtk::Widget>()];
            while let Some(next) = stack.pop() {
                if let Some(label) = next.downcast_ref::<gtk::Label>() {
                    out.push((label.label().to_string(), label.get_visible()));
                }
                let mut child = next.first_child();
                while let Some(c) = child {
                    child = c.next_sibling();
                    stack.push(c);
                }
            }
            out
        };
        assert!(imp.rail.get(), "the breakpoint applied at 900 px");
        assert!(
            names().iter().all(|label| !label.is_visible()),
            "names hidden"
        );
        assert!(
            header_buttons().iter().all(|b| !b.is_visible()),
            "header buttons hidden"
        );
        assert!(!imp.sidebar_header.shows_title(), "no title");
        assert!(
            imp.nav_list.width() <= 90,
            "the rail is {} px wide",
            imp.nav_list.width()
        );
        let home = named_widgets(imp.nav_list.upcast_ref(), "home")
            .into_iter()
            .next()
            .expect("the Home row");
        assert_eq!(home.tooltip_text().as_deref(), Some("Home"));
        let words = switcher_words();
        assert!(
            words.iter().any(|(text, _)| text == "Pair another phone"),
            "the pair row exists: {words:?}"
        );
        assert!(
            words.iter().all(|(_, visible)| *visible),
            "the switcher keeps its words: {words:?}"
        );
        let tip = imp.device_card.tooltip_text().expect("the card's tooltip");
        assert!(tip.contains("Pixel 9"), "the card says who: {tip}");
        assert!(imp.nav_list.has_css_class("rail"));
        window.set_default_size(1280, 700);
        window.present();
        for _ in 0..60 {
            while gtk::glib::MainContext::default().iteration(false) {}
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!imp.rail.get(), "the full list above 1000 px");
        assert!(names().iter().all(|label| label.is_visible()), "names back");
        assert!(
            header_buttons().iter().all(|b| b.is_visible()),
            "header buttons back"
        );
        assert_eq!(home.tooltip_text(), None);
        assert_eq!(
            imp.device_card.tooltip_text().as_deref(),
            Some("Switch phone")
        );
        window.close();
    });
}

/// An empty shelf in a temp dir (the global one, so tests take turns).
fn fresh_notes() -> std::sync::MutexGuard<'static, ()> {
    let turn = crate::device_links::notes::tests::ONE_SHELF
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let dir = std::env::temp_dir().join(format!("desklink-home-notes-{}", uuid::Uuid::new_v4()));
    crate::device_links::notes::install(dir.join("notes"));
    turn
}

/// The same, with one note in it: the Notes page has a search to focus only
/// once there is a note to search (with none it is one empty state, and
/// Ctrl+F does what it does on a page without a search).
fn notes_with_one() -> std::sync::MutexGuard<'static, ()> {
    let turn = fresh_notes();
    assert!(crate::device_links::notes::new_note("A note to find").is_some());
    turn
}

fn all_words(window: &super::super::DesklinkWindow) -> Vec<String> {
    words_and(window.upcast_ref(), "dl-secondary").0
}

#[test]
fn the_notes_card_counts_in_words() {
    assert_eq!(notes_card::notes_words(0), "No notes yet");
    assert_eq!(notes_card::notes_words(1), "1 note");
    assert_eq!(notes_card::notes_words(4), "4 notes");
}

/// Home's Notes card: the empty state, a note typed in its entry (saved to
/// the Notes store, listed after Home redraws, its row opens that note), New
/// note, and the same card with the phone away. (Needs a display.)
#[test]
fn the_notes_card_lists_notes_and_saves_a_quick_one() {
    use adw::subclass::prelude::ObjectSubclassIsExt;
    let _shelf = fresh_notes();
    crate::test_display::run(|| {
        let window = home_window("paired", 1920);
        // The empty widget says it as its one friendly line (no count under
        // the head repeating it).
        assert!(
            all_words(&window)
                .iter()
                .any(|w| w.starts_with("No notes yet. Write one below")),
            "the friendly line"
        );
        let entry = shown(&window, "home-note-entry")
            .and_downcast::<gtk::Entry>()
            .expect("the quick entry");
        // Nothing typed: Enter saves nothing.
        entry.emit_activate();
        assert!(crate::device_links::notes::notes().is_empty());
        entry.set_text("buy oat milk");
        entry.emit_activate();
        let saved = crate::device_links::notes::notes();
        assert_eq!(saved.len(), 1, "one note saved");
        assert_eq!(saved[0].body, "buy oat milk");
        window.refresh_devices();
        spin();
        let open = named_widgets(window.upcast_ref(), "")
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|button| {
                button.accessible_role() == gtk::AccessibleRole::Button
                    && button.label().is_none()
                    && named_widgets(button.upcast_ref(), "")
                        .iter()
                        .filter_map(|w| w.downcast_ref::<gtk::Label>())
                        .any(|l| l.label() == "buy oat milk")
            })
            .expect("a row for the new note");
        assert!(all_words(&window).contains(&"1 note".to_string()));
        open.emit_clicked();
        spin();
        assert_eq!(
            window.imp().page_stack.visible_child_name().as_deref(),
            Some("notes"),
            "the Notes page, not Home"
        );
        window.close();

        // Away: still readable, the entry still saves (desk data), and the
        // card says it syncs when the phone is back.
        let window = home_window("unreachable", 1920);
        assert!(
            shown(&window, "home-note-entry").is_some(),
            "notes stay readable and writable"
        );
        assert!(
            all_words(&window)
                .iter()
                .any(|w| w.starts_with("Notes sync with")),
            "away says when it syncs"
        );
        window.close();
    });
}

/// A note arriving while a sentence is half typed redraws Home: the draft is
/// kept, the focus is back in the entry, and nothing is selected (the next
/// key adds to it, never replaces it). (Needs a display.)
#[test]
fn a_half_typed_note_survives_a_redraw_unselected() {
    let _shelf = fresh_notes();
    crate::test_display::run(|| {
        let window = home_window("paired", 1280);
        let entry = || {
            shown(&window, "home-note-entry")
                .and_downcast::<gtk::Entry>()
                .expect("the quick entry")
        };
        let first = entry();
        gtk::prelude::GtkWindowExt::set_focus(&window, Some(&first));
        let focused = |entry: &gtk::Entry| {
            gtk::prelude::RootExt::focus(&window).is_some_and(|focus| focus.is_ancestor(entry))
        };
        assert!(focused(&first));
        first.set_text("half typed");
        first.set_position(-1);
        // A note arrives from elsewhere: Home is redrawn.
        crate::device_links::notes::new_note("from the phone").unwrap();
        window.refresh_devices();
        spin();
        let second = entry();
        assert_ne!(first, second, "Home was redrawn");
        assert_eq!(second.text(), "half typed", "the draft is kept");
        assert!(focused(&second), "the focus is back in the entry");
        assert_eq!(second.selection_bounds(), None, "nothing is selected");
        assert_eq!(second.position(), 10, "the cursor is at the end");
        // The draft is a process-wide thing: leave none for other tests.
        second.set_text("");
        window.close();
    });
}

/// A populated wide Home: the grid has twelve columns, the four rows of the
/// design (device card and clipboard, the quick actions, three lists, two
/// more widgets), every widget exactly once and the cells of a row as tall
/// as each other. (Needs a display.)
#[test]
fn the_wide_home_is_a_twelve_column_grid_with_every_widget_once() {
    use adw::subclass::prelude::ObjectSubclassIsExt;
    let _shelf = fresh_notes();
    for body in [
        "Grocery list\nOat milk",
        "Call the landlord\nAbout the heating",
    ] {
        crate::device_links::notes::new_note(body).unwrap();
    }
    crate::test_display::run(|| {
        for width in [1440, 1920, 2560] {
            let window = home_window("paired", width);
            let imp = window.imp();
            imp.compact.set(false);
            imp.wide.set(true);
            window.show_page("home");
            window.refresh_devices();
            spin();
            spin();
            let grid = shown(&window, "home-bento")
                .and_downcast::<gtk::Grid>()
                .expect("Home's grid");
            assert!(grid.has_css_class("cols-12"), "{width}: twelve columns");
            let all = named_widgets(window.upcast_ref(), "");
            for card in [
                "clipboard",
                "notifications",
                "files",
                "notes",
                "terminals",
                "activity",
            ] {
                let class = format!("home-card-{card}");
                assert_eq!(
                    all.iter().filter(|w| w.has_css_class(&class)).count(),
                    1,
                    "{width}: the {card} widget is there once"
                );
            }
            // Rows: (row, columns spanned) of every cell, each row full, and
            // the cells of a row the same height.
            let mut rows: std::collections::BTreeMap<i32, Vec<(i32, i32)>> = Default::default();
            let mut child = grid.first_child();
            while let Some(cell) = child {
                child = cell.next_sibling();
                let (width_px, height_px) = (cell.width(), cell.height());
                assert!(
                    width_px > 0 && height_px > 0,
                    "{width}: {} is shown",
                    cell.widget_name()
                );
                let (_, row, span, _) = grid.query_child(&cell);
                rows.entry(row).or_default().push((span, height_px));
            }
            let spans: Vec<Vec<i32>> = rows
                .values()
                .map(|cells| cells.iter().map(|(w, _)| *w).collect())
                .collect();
            assert_eq!(
                spans,
                vec![vec![8, 4], vec![12], vec![5, 4, 3], vec![6, 6]],
                "{width}"
            );
            for cells in rows.values() {
                assert!(
                    cells.windows(2).all(|c| c[0].1 == c[1].1),
                    "{width}: equal heights"
                );
            }
            window.close();
        }
    });
}

/// Home is rebuilt under the quick-note entry (the grid's cells are fixed): the entry that has the focus keeps it,
/// with its text and cursor, and no other widget (a Reply button, New note)
/// takes it.
/// (Needs a display.)
#[test]
fn the_quick_note_entry_keeps_the_focus_when_home_is_rebuilt() {
    use adw::subclass::prelude::ObjectSubclassIsExt;
    let _shelf = fresh_notes();
    crate::test_display::run(|| {
        let window = home_window("paired", 1920);
        let imp = window.imp();
        imp.compact.set(false);
        imp.wide.set(true);
        window.show_page("home");
        let rebuild = |note: &str| {
            crate::device_links::notes::new_note(note).unwrap();
            window.refresh_devices();
            spin();
            spin();
        };
        let entry = || {
            shown(&window, "home-note-entry")
                .and_downcast::<gtk::Entry>()
                .expect("the quick entry")
        };
        // Which cell of Home's grid the entry is in.
        let column = |entry: &gtk::Entry| {
            let grid = shown(&window, "home-bento").expect("Home's grid");
            let mut widget = entry.clone().upcast::<gtk::Widget>();
            while let Some(parent) = widget.parent() {
                if parent == grid {
                    return widget.widget_name().to_string();
                }
                widget = parent;
            }
            panic!("the entry is not in Home's grid");
        };
        let focused = |entry: &gtk::Entry| {
            gtk::prelude::RootExt::focus(&window).is_some_and(|focus| focus.is_ancestor(entry))
        };
        rebuild("first");
        let before = entry();
        let was_in = column(&before);
        assert_eq!(was_in, "home-w-notes");
        gtk::prelude::GtkWindowExt::set_focus(&window, Some(&before));
        before.set_text("half typed");
        before.set_position(4);
        assert!(focused(&before));
        rebuild("second");
        let after = entry();
        assert_ne!(before, after, "Home was rebuilt");
        assert_eq!(column(&after), was_in, "the Notes widget stays in its cell");
        // Wait for the condition, not for one pass of the main loop: the
        // focus change may land late, so the cursor must settle and then
        // stay (a late focus-in must not move it again).
        let context = gtk::glib::MainContext::default();
        let pump = |passes: u32| {
            for _ in 0..passes {
                while context.iteration(false) {}
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        };
        let settled = |entry: &gtk::Entry| {
            focused(entry) && entry.selection_bounds().is_none() && entry.position() == 4
        };
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while !settled(&after) && std::time::Instant::now() < deadline {
            pump(1);
        }
        pump(60);
        assert!(focused(&after), "the entry has the focus again");
        assert_eq!(after.text(), "half typed");
        assert_eq!(after.selection_bounds(), None, "nothing is selected");
        assert_eq!(after.position(), 4, "the cursor is where it was");
        after.set_text("");
        window.close();
    });
}

/// The Home quick-note path obeys the note bound: a paste of 30 KiB is
/// refused with the editor's words, nothing is stored and the draft stays to
/// be shortened. (Needs a display.)
#[test]
fn a_quick_note_over_the_bound_is_refused_and_the_draft_is_kept() {
    let _shelf = fresh_notes();
    assert_eq!(
        notes_card::quick_add(&"x".repeat(30 * 1024)),
        Err(crate::device_links::notes::TOO_LONG)
    );
    assert!(crate::device_links::notes::notes().is_empty());
    crate::test_display::run(|| {
        let window = home_window("paired", 1280);
        let entry = shown(&window, "home-note-entry")
            .and_downcast::<gtk::Entry>()
            .expect("the quick entry");
        let big = "x".repeat(30 * 1024);
        entry.set_text(&big);
        entry.emit_activate();
        assert_eq!(entry.text().len(), big.len(), "the draft is kept");
        assert!(
            crate::device_links::notes::notes().is_empty(),
            "nothing saved"
        );
        entry.set_text("");
        window.close();
    });
}

/// Two phones, the second selected: Home's transfer card takes its progress
/// from the second phone's transfer, never from the first phone's, on every
/// tick. (Needs a display.)
#[test]
fn home_shows_the_selected_phones_transfer_not_another_phones() {
    use crate::device_links::webrtc::transfer_board::TransferRow;
    use adw::subclass::prelude::ObjectSubclassIsExt;
    crate::test_display::run(|| {
        let window = home_window("paired", 1280);
        let second = super::super::debug_fake_device("paired", "Galaxy");
        let (first_id, second_id) = (
            window.imp().fake_devices.borrow()[0].id.clone(),
            second.id.clone(),
        );
        window.imp().fake_devices.borrow_mut().push(second);
        let row = |id: &str, device: &str, done: u64| TransferRow {
            id: id.into(),
            device_id: device.into(),
            name: "movie.mkv".into(),
            incoming: false,
            done,
            total: 100,
            preparing: false,
            paused: false,
        };
        // The first phone's transfer is first on the board.
        super::super::transfers::FAKE_ROWS.with(|rows| {
            *rows.borrow_mut() = vec![row("a", &first_id, 10), row("b", &second_id, 70)];
        });
        window.select_device(&second_id);
        window.refresh_devices();
        spin();
        // A tick with Home unchanged refreshes it in place.
        window.refresh_devices();
        spin();
        let bar = shown(&window, "overview-transfer-bar")
            .and_downcast::<gtk::ProgressBar>()
            .expect("the transfer bar");
        assert!((bar.fraction() - 0.7).abs() < 0.01, "{}", bar.fraction());
        super::super::transfers::FAKE_ROWS.with(|rows| rows.borrow_mut().clear());
        window.close();
    });
}

/// One predicate for the selected phone's transfers on every surface.
#[test]
fn only_the_selected_phones_transfers_are_its_own() {
    use crate::device_links::webrtc::transfer_board::TransferRow;
    let row = |id: &str, device: &str| TransferRow {
        id: id.into(),
        device_id: device.into(),
        name: "f".into(),
        incoming: false,
        done: 0,
        total: 1,
        preparing: false,
        paused: false,
    };
    let rows = vec![row("a", "A"), row("b", "B"), row("c", "")];
    let ids = |device: &str| -> Vec<String> {
        super::super::transfers::rows_for(device, rows.clone())
            .into_iter()
            .map(|row| row.id)
            .collect()
    };
    assert_eq!(ids("B"), ["b", "c"], "another phone's transfer is not B's");
    assert_eq!(ids("A"), ["a", "c"]);
}

// ---- Ctrl+F: search this page (window/find.rs) ----

/// No palette left open by another test on the shared GTK thread.
fn no_palette_open(window: &super::super::DesklinkWindow) {
    for _ in 0..3 {
        if !super::super::palette::is_open() {
            return;
        }
        gtk::prelude::ActionGroupExt::activate_action(window, "palette", None);
        spin();
    }
    assert!(!super::super::palette::is_open(), "a palette is stuck open");
}

/// Pumps the main loop until `done` (at most 5 s): a page maps over a few
/// passes, and more under load.
fn wait_until(done: impl Fn() -> bool) {
    let context = gtk::glib::MainContext::default();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !done() && std::time::Instant::now() < deadline {
        while context.iteration(false) {}
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

fn page_search_showing(window: &super::super::DesklinkWindow) -> bool {
    named_widgets(window.upcast_ref(), "page-search")
        .iter()
        .any(|widget| widget.is_mapped())
}

fn ctrl_f(window: &super::super::DesklinkWindow) {
    gtk::prelude::ActionGroupExt::activate_action(window, "toggle-search", None);
    spin();
}

fn focused_search(window: &super::super::DesklinkWindow) -> Option<gtk::SearchEntry> {
    let focus = gtk::prelude::GtkWindowExt::focus(window)?;
    named_widgets(window.upcast_ref(), "page-search")
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::SearchEntry>().ok())
        .find(|entry| focus.is_ancestor(entry) || focus == *entry.upcast_ref::<gtk::Widget>())
}

/// Ctrl+F focuses the search box of the page on screen, whichever page it
/// is, with what is in it selected; Ctrl+F again selects it again; Escape
/// clears it. (Needs a display.)
#[test]
fn ctrl_f_searches_the_page_on_screen() {
    use adw::subclass::prelude::ObjectSubclassIsExt;
    let _shelf = notes_with_one();
    crate::test_display::run(|| {
        let window = home_window("paired", 1280);
        no_palette_open(&window);
        for (page, label) in [
            ("notes", "Search notes"),
            ("contacts", "Search 3 contacts"),
            ("settings", "Search settings"),
            ("terminals", "Search terminals"),
        ] {
            if page == "contacts" {
                // Like Notes, the page's search exists once there is a contact
                // to search (with none it is one empty state, and Ctrl+F does
                // what it does on a page without a search).
                let dir =
                    std::env::temp_dir().join(format!("desklink-ctrlf-{}", std::process::id()));
                let _ = std::fs::create_dir_all(&dir);
                crate::device_links::contacts::install(dir);
                assert!(super::super::debug_verbs::debug_ui_verb(
                    &window,
                    "fake-contacts",
                    "3",
                    ""
                ));
            }
            assert!(window.show_page(page), "{page}");
            spin();
            // Settings remembers an open subpage across windows (another
            // test may have left one): its search is on the list.
            super::super::prefs::debug_open("list", "");
            spin();
            wait_until(|| page_search_showing(&window));
            ctrl_f(&window);
            wait_until(|| focused_search(&window).is_some());
            let entry =
                focused_search(&window).unwrap_or_else(|| panic!("{page}: no search focused"));
            assert_eq!(entry.placeholder_text().as_deref(), Some(label), "{page}");
            // What is typed there is selected by the next Ctrl+F, and Escape clears it.
            entry.set_text("abc");
            entry.set_position(1);
            ctrl_f(&window);
            wait_until(|| entry.selection_bounds() == Some((0, 3)));
            assert_eq!(entry.selection_bounds(), Some((0, 3)), "{page}: selected");
            entry.emit_by_name::<()>("stop-search", &[]);
            assert_eq!(entry.text(), "", "{page}: Escape clears");
        }
        let _ = window.imp();
        window.close();
    });
}

/// Notes puts its tab switcher in the header bar (and says "Notes" there so
/// the title is never what is cut), Notifications its Clear button, and
/// every other page none: the last page's actions never stay. (Needs a
/// display.)
#[test]
fn the_header_holds_the_actions_of_the_page_shown_and_no_others() {
    use adw::subclass::prelude::ObjectSubclassIsExt;
    let _shelf = notes_with_one();
    crate::test_display::run(|| {
        let window = home_window("paired", 1280);
        let header = window.imp().content_header.get();
        let title = window
            .imp()
            .header_title
            .borrow()
            .clone()
            .expect("the title");
        let in_header = |name: &str| !named_widgets(header.upcast_ref(), name).is_empty();
        assert!(window.show_page("notes"));
        spin();
        assert_eq!(title.label(), "Notes");
        assert!(in_header("tabs-switcher"), "Notes: the switcher");
        assert!(window.show_page("notifications"));
        spin();
        assert_eq!(title.label(), "Notifications");
        assert!(!in_header("tabs-switcher"), "Notifications: no switcher");
        assert!(window.header_has_actions(), "Notifications: Clear all");
        assert!(window.show_page("terminals"));
        spin();
        assert_eq!(title.label(), "Terminals");
        assert!(in_header("new-terminal"), "Terminals: New terminal");
        assert!(window.show_page("contacts"));
        spin();
        assert_eq!(title.label(), "Contacts");
        assert!(
            !in_header("new-terminal"),
            "Contacts: not the Terminals page's action"
        );
        assert!(
            window.header_has_actions(),
            "Contacts: Dial pad and Refresh"
        );
        assert!(window.show_page("home"));
        spin();
        assert!(
            !window.header_has_actions(),
            "Home: nothing from the pages before"
        );
        window.close();
    });
}

/// With no notes the Notes page is one empty state with no search, so Ctrl+F
/// does what it does on a page without one: it opens Find anything (never
/// dead). (Needs a display.)
#[test]
fn ctrl_f_with_no_notes_opens_find_anything() {
    let _shelf = fresh_notes();
    crate::test_display::run(|| {
        let window = home_window("paired", 1280);
        no_palette_open(&window);
        assert!(window.show_page("notes"));
        spin();
        assert!(!page_search_showing(&window));
        ctrl_f(&window);
        wait_until(super::super::palette::is_open);
        assert!(
            super::super::palette::is_open(),
            "Ctrl+F opened Find anything"
        );
        gtk::prelude::ActionGroupExt::activate_action(&window, "palette", None);
        spin();
        window.close();
    });
}

/// With no contacts the Contacts page is one empty state with no search, so
/// Ctrl+F opens Find anything, as on Notes. (Needs a display.)
#[test]
fn ctrl_f_with_no_contacts_opens_find_anything() {
    crate::test_display::run(|| {
        let window = home_window("paired", 1280);
        no_palette_open(&window);
        assert!(window.show_page("contacts"));
        spin();
        assert!(!page_search_showing(&window));
        ctrl_f(&window);
        wait_until(super::super::palette::is_open);
        assert!(
            super::super::palette::is_open(),
            "Ctrl+F opened Find anything"
        );
        gtk::prelude::ActionGroupExt::activate_action(&window, "palette", None);
        spin();
        window.close();
    });
}

/// All actions keeps its search in a bar under the header, closed until asked:
/// Ctrl+F opens it and focuses the entry (not the global search), what is
/// typed filters the list, and Escape clears it and closes the bar.
/// (Needs a display.)
#[test]
fn ctrl_f_on_all_actions_focuses_its_search_and_escape_clears_the_filter() {
    crate::test_display::run(|| {
        let window = home_window("paired", 1280);
        no_palette_open(&window);
        assert!(window.show_page("actions"));
        spin();
        wait_until(|| window.page_search_entry().is_some());
        ctrl_f(&window);
        wait_until(|| focused_search(&window).is_some());
        assert!(
            !super::super::palette::is_open(),
            "the page's search, not the palette"
        );
        let entry = focused_search(&window).expect("the actions search is focused");
        assert_eq!(entry.placeholder_text().as_deref(), Some("Search actions"));
        entry.set_text("glide");
        wait_until(|| shown(&window, "send").is_none());
        assert!(shown(&window, "glide").is_some() && shown(&window, "send").is_none());
        entry.emit_by_name::<()>("stop-search", &[]);
        assert_eq!(entry.text(), "", "Escape clears it");
        wait_until(|| shown(&window, "send").is_some());
        assert!(shown(&window, "send").is_some(), "every action is back");
        window.close();
    });
}

/// On a page without a search box Ctrl+F opens the global search, so the key
/// is never dead; Ctrl+K opens it everywhere. (Needs a display.)
#[test]
fn ctrl_f_without_a_page_search_opens_the_global_one() {
    crate::test_display::run(|| {
        let window = home_window("paired", 1280);
        no_palette_open(&window);
        assert!(window.show_page("home"));
        spin();
        assert!(!super::super::palette::is_open());
        ctrl_f(&window);
        assert!(
            super::super::palette::is_open(),
            "Home has no search: the palette opens"
        );
        gtk::prelude::ActionGroupExt::activate_action(&window, "palette", None);
        spin();
        assert!(!super::super::palette::is_open(), "Ctrl+K closes it again");
        assert!(window.show_page("notes"));
        spin();
        gtk::prelude::ActionGroupExt::activate_action(&window, "palette", None);
        spin();
        assert!(
            super::super::palette::is_open(),
            "Ctrl+K is the global search on a page with its own"
        );
        gtk::prelude::ActionGroupExt::activate_action(&window, "palette", None);
        spin();
        window.close();
    });
}

/// Ctrl+F inside text that is not the page's search box (the note's title or
/// body) stays the text's: nothing moves. (Needs a display.)
#[test]
fn ctrl_f_in_the_note_editor_is_left_to_the_text() {
    let _shelf = fresh_notes();
    crate::test_display::run(|| {
        let window = home_window("paired", 1280);
        no_palette_open(&window);
        window.new_note();
        spin();
        let before =
            gtk::prelude::GtkWindowExt::focus(&window).expect("the note title has the focus");
        ctrl_f(&window);
        assert_eq!(
            gtk::prelude::GtkWindowExt::focus(&window),
            Some(before),
            "the focus did not move"
        );
        assert!(!super::super::palette::is_open());
        window.close();
    });
}

/// Ctrl+F over a dialog does nothing (the palette is one: Ctrl+K closes it).
/// (Needs a display.)
#[test]
fn ctrl_f_over_a_dialog_does_nothing() {
    crate::test_display::run(|| {
        let window = home_window("paired", 1280);
        no_palette_open(&window);
        assert!(window.show_page("notes"));
        spin();
        let dialog = crate::window::ui_kit::alert(Some("A question"), None);
        dialog.add_response("ok", "_OK");
        dialog.present(Some(&window));
        spin();
        ctrl_f(&window);
        assert!(
            !super::super::palette::is_open(),
            "no palette over a dialog"
        );
        assert!(
            focused_search(&window).is_none(),
            "the page's box stays out of it"
        );
        dialog.close();
        spin();
        window.close();
    });
}

/// Pages that have no search box of their own (the Snippets and Clipboard
/// tabs) fall back to the global search: the key is never dead. (Needs a
/// display.)
#[test]
fn ctrl_f_on_the_snippets_and_clipboard_tabs_opens_the_global_search() {
    crate::test_display::run(|| {
        let window = home_window("paired", 1280);
        no_palette_open(&window);
        for page in ["snippets", "clipboard"] {
            assert!(window.show_page(page), "{page}");
            spin();
            ctrl_f(&window);
            assert!(
                super::super::palette::is_open(),
                "{page}: falls back to Find anything"
            );
            gtk::prelude::ActionGroupExt::activate_action(&window, "palette", None);
            spin();
        }
        window.close();
    });
}

/// On a narrow window, and on a Settings page with its search scrolled out
/// of sight, Ctrl+F either reaches a search box or opens the global search:
/// never nothing. (Needs a display.)
#[test]
fn ctrl_f_is_never_dead_on_a_narrow_window_or_a_settings_subpage() {
    crate::test_display::run(|| {
        let never_dead = |window: &super::super::DesklinkWindow, what: &str| {
            ctrl_f(window);
            let open = super::super::palette::is_open();
            assert!(
                open || focused_search(window).is_some(),
                "{what}: the key did something"
            );
            if open {
                gtk::prelude::ActionGroupExt::activate_action(window, "palette", None);
                spin();
            }
        };
        let window = home_window("paired", 420);
        no_palette_open(&window);
        assert!(window.show_page("notes"));
        spin();
        never_dead(&window, "narrow Notes");
        assert!(window.show_page("settings"));
        spin();
        super::super::prefs::debug_open("1", "");
        spin();
        never_dead(&window, "a Settings subpage");
        super::super::prefs::debug_open("list", "");
        spin();
        window.close();
    });
}

/// Escape in the page's box: it is cleared, the focus leaves it, and the
/// window stays. An empty box does the same. (Needs a display.)
#[test]
fn escape_in_a_page_search_clears_it_and_leaves_without_closing_anything() {
    let _shelf = notes_with_one();
    crate::test_display::run(|| {
        let window = home_window("paired", 1280);
        no_palette_open(&window);
        assert!(window.show_page("notes"));
        spin();
        ctrl_f(&window);
        let entry = focused_search(&window).expect("the search is focused");
        entry.set_text("abc");
        entry.emit_by_name::<()>("stop-search", &[]);
        spin();
        assert_eq!(entry.text(), "");
        assert!(focused_search(&window).is_none(), "the focus left the box");
        // Empty already: it still leaves, and nothing is closed.
        ctrl_f(&window);
        assert!(focused_search(&window).is_some());
        entry.emit_by_name::<()>("stop-search", &[]);
        spin();
        assert!(focused_search(&window).is_none());
        assert!(window.is_visible(), "the window stays");
        assert!(window.visible_dialog().is_none(), "no dialog opened");
        window.close();
    });
}

/// The Phone Screen forwards keys to the phone: it is an `adw::Window`, not a
/// `GtkApplicationWindow`, so it has no `win.` actions and the Ctrl+F
/// accelerator does not exist there.
#[test]
fn the_phone_screen_window_has_no_page_search_accelerator() {
    crate::test_display::run(|| {
        assert!(!adw::Window::new().is::<gtk::ApplicationWindow>());
        let production = crate::source_scan::production(include_str!("../../remote_control.rs"));
        assert!(production.contains("adw::Window::builder()"));
        assert!(
            !production.contains("toggle-search"),
            "it never binds Ctrl+F"
        );
    });
}

fn buttons_labelled(root: &gtk::Widget, label: &str, out: &mut Vec<gtk::Button>) {
    if let Some(button) = root.downcast_ref::<gtk::Button>() {
        if label.is_empty() || button.label().as_deref() == Some(label) {
            out.push(button.clone());
        }
    }
    let mut child = root.first_child();
    while let Some(c) = child {
        buttons_labelled(&c, label, out);
        child = c.next_sibling();
    }
}

/// The Terminals widget has "View all" in its head like Notes and
/// Notifications, opening the Terminals page, and "New terminal" under its
/// preview. The card exists only for a trusted phone (`overview::build`), so
/// the link has no state of its own.
#[test]
fn the_terminals_card_has_a_view_all_link_to_the_terminals_page() {
    crate::test_display::run(|| {
        let window = home_window("paired", 1920);
        let card = shown(&window, "home-card-terminals")
            .or_else(|| {
                named_widgets(window.upcast_ref(), "")
                    .into_iter()
                    .find(|w| w.has_css_class("home-card-terminals"))
            })
            .expect("the Terminals card");
        let mut links = Vec::new();
        buttons_labelled(&card, "View all", &mut links);
        assert_eq!(links.len(), 1, "one View all");
        assert_eq!(
            links[0]
                .action_target_value()
                .and_then(|v| v.get::<String>()),
            Some("terminals".to_string())
        );
        assert_eq!(links[0].action_name().as_deref(), Some("win.show-page"));
        let mut new = Vec::new();
        buttons_labelled(&card, "", &mut new);
        new.retain(|b| b.action_name().as_deref() == Some("win.new-terminal"));
        assert_eq!(new.len(), 1);
        window.close();
    });
}

#[test]
fn the_track_line_names_the_artist_and_the_app() {
    let mut media = track("", true);
    assert_eq!(track_title(&media), "Playing", "no title yet");
    media.title = "Kesariya".into();
    assert_eq!(track_title(&media), "Kesariya");
    assert_eq!(track_source(&media, "Pixel 9"), "Arijit Singh · Spotify");
    media.artist.clear();
    assert_eq!(track_source(&media, "Pixel 9"), "Spotify", "no artist");
    media.player.clear();
    assert_eq!(
        track_source(&media, "Pixel 9"),
        "Pixel 9",
        "no app: the phone"
    );
}

/// The owner's music never showed on Home: the phone sends no player at all
/// until its Music controls are turned on (off by default there, and they need
/// notification access), and the card said nothing about it. Now the card
/// says it, once, with the ask; and with the music on and playing, the strip
/// is there and the line is not. (Needs a display.)
#[test]
fn the_card_says_when_the_phone_has_its_music_controls_off() {
    crate::test_display::run(|| {
        let info = crate::device_links::device_info::DeviceInfo::local(
            "music-off-phone".into(),
            "Pixel".into(),
        );
        let mut device = DeviceView::from_info(&info, "10.0.0.2".into(), true);
        device.status = DeviceStatus::Paired;
        device.feature_transport_ready = true;
        device.connection_path = Some("lan".into());
        let (daemon, _commands) = crate::device_links::daemon::DaemonHandle::detached();
        let report = |media: bool| {
            let mut packet = crate::device_links::packet::NetworkPacket::new(
                crate::device_links::packet::PACKET_TYPE_SETTINGS,
            );
            packet.set("features", serde_json::json!({ "media": media }));
            packet.set("prompts", "on");
            crate::device_links::asks::on_phone_report(&device.id, &packet);
        };
        report(false);
        let card = hero(&daemon, &device, true);
        assert_eq!(
            named_widgets(card.upcast_ref(), "device-media-off").len(),
            1,
            "off on the phone: the card says so"
        );
        assert!(named_widgets(card.upcast_ref(), "now-playing").is_empty());
        report(true);
        device.media_status = Some(track("Kesariya", true));
        let card = hero(&daemon, &device, true);
        assert!(named_widgets(card.upcast_ref(), "device-media-off").is_empty());
        assert_eq!(named_widgets(card.upcast_ref(), "now-playing").len(), 1);
    });
}
