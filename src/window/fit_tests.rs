//! Every main-window page fits the window: at 360, 600, 900 and 1400 px the
//! least width the shown page asks for (`measure(Horizontal)`, the pattern of
//! Home's and the onboarding's tests) is no more than the window's. A page
//! that asks for more is clipped on the right, which is what the Terminals
//! page did at ~545 px. `KNOWN_TOO_WIDE` lists what still fails, for the
//! pages' own work to delete from; it only shrinks (a page that fits again
//! while listed fails the test too). (Needs a display.)

use super::*;
use adw::subclass::prelude::ObjectSubclassIsExt;

/// Text scales: the system's (GNOME's setting), normal and large.
const SCALES: [f64; 2] = [1.0, 1.25];
const WIDTHS: [i32; 5] = [360, 545, 600, 900, 1400];

/// `(page, width)` pairs known not to fit yet. Empty now: a page that stops
/// fitting is a bug to fix, not an entry to add.
const KNOWN_TOO_WIDE: &[(&str, i32)] = &[];

fn spin() {
    let context = glib::MainContext::default();
    for _ in 0..60 {
        while context.iteration(false) {}
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// The app's own style sheets and palette: the sizes are theirs.
fn load_styles() -> Vec<gtk::CssProvider> {
    let resources = crate::load_resources().expect("the bundled resources");
    gio::resources_register(&resources);
    let display = gtk::gdk::Display::default().expect("a display");
    let mut added = Vec::new();
    for name in crate::application::STYLESHEETS {
        let sheet = gtk::CssProvider::new();
        sheet.load_from_resource(&format!("/derx06/desklink/com/{name}"));
        gtk::style_context_add_provider_for_display(&display, &sheet, 600);
        added.push(sheet);
    }
    let palette = gtk::CssProvider::new();
    palette.load_from_string(&crate::window::ui_kit::tokens::css(false, true, false));
    gtk::style_context_add_provider_for_display(&display, &palette, 601);
    added.push(palette);
    added
}

fn window_at(width: i32) -> DesklinkWindow {
    let app = adw::Application::builder()
        .application_id("derx06.desklink.com.test")
        .build();
    let window = DesklinkWindow::new(&app);
    let (daemon, _commands) = DaemonHandle::detached();
    window.set_daemon(daemon);
    let phone = debug_fake_device("paired", "Pixel 9");
    let id = phone.id.clone();
    window.imp().fake_devices.borrow_mut().push(phone);
    window.select_device(&id);
    window.imp().split_view.set_show_content(true);
    // Pages with something on them, as in use: long titles are what overflow.
    for (verb, id, arg) in [
        (
            "fake-notification",
            "WhatsApp",
            "Group_1_chat_with_a_rather_long_title_here reply",
        ),
        (
            "fake-notification",
            "WhatsApp",
            "Group_2_chat_with_a_rather_long_title_here reply",
        ),
        (
            "fake-notification",
            "WhatsApp",
            "Group_3_chat_with_a_rather_long_title_here reply",
        ),
        ("fake-notification", "BHIM", "Cashback_offer"),
        ("fake-notification", "Discord", "r/general"),
        ("fake-contacts", "24", ""),
        ("fake-note", "", ""),
    ] {
        debug_verbs::debug_ui_verb(&window, verb, id, arg);
    }
    // As in use: shown wide first, then narrowed (pages built wide must follow).
    window.set_default_size(1180, 900);
    window.present();
    spin();
    window.refresh_devices();
    spin();
    window.set_default_size(width, 900);
    spin();
    window
}

/// The chain of widgets that sets `root`'s least width (or height, at the
/// width it has): at each level the visible child asking for the most (what to
/// shrink, for a page that is too big).
fn widest_chain(root: &gtk::Widget, along: gtk::Orientation) -> Vec<String> {
    let mut chain = Vec::new();
    let mut at = root.clone();
    for _ in 0..24 {
        let mut best: Option<(i32, gtk::Widget)> = None;
        let mut child = at.first_child();
        while let Some(next) = child {
            child = next.next_sibling();
            if next.is_child_visible() && next.is_visible() {
                let least = match along {
                    gtk::Orientation::Vertical => next.measure(along, next.width().max(1)).0,
                    _ => next.measure(along, -1).0,
                };
                if best.as_ref().is_none_or(|(most, _)| least > *most) {
                    best = Some((least, next));
                }
            }
        }
        let Some((least, widget)) = best else { break };
        chain.push(format!(
            "{} '{}'{:?} {least}",
            widget.type_().name(),
            widget.widget_name(),
            widget.css_classes()
        ));
        at = widget;
    }
    chain
}

/// The widgets of `root` drawn past `room` px from its left edge, outside
/// anything that scrolls sideways or pops up: what the person sees cut off.
fn past_the_edge(root: &gtk::Widget, room: i32) -> Vec<String> {
    let mut found = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(widget) = stack.pop() {
        // A scrollbar's own parts sit a few px past the edge by design.
        if !widget.is_mapped()
            || widget.is::<gtk::Popover>()
            || widget.is::<gtk::Scrollbar>()
            || widget.type_().name() == "GtkGizmo"
            || widget
                .downcast_ref::<gtk::ScrolledWindow>()
                .is_some_and(|scroll| scroll.hscrollbar_policy() != gtk::PolicyType::Never)
        {
            continue;
        }
        if let Some(bounds) = widget.compute_bounds(root) {
            if bounds.x() + bounds.width() > room as f32 + 1.0 {
                found.push(format!(
                    "{} '{}'{:?} min {} ends at {}",
                    widget.type_().name(),
                    widget.widget_name(),
                    widget.css_classes(),
                    widget.measure(gtk::Orientation::Horizontal, -1).0,
                    (bounds.x() + bounds.width()) as i32
                ));
            }
        }
        let mut child = widget.first_child();
        while let Some(next) = child {
            child = next.next_sibling();
            stack.push(next);
        }
    }
    found
}

#[test]
fn every_page_fits_the_window_at_every_width() {
    crate::test_display::run(|| {
        let styles = load_styles();
        let mut wrong = Vec::new();
        let mut bad = Vec::new();
        for (scale, width) in SCALES
            .iter()
            .flat_map(|scale| WIDTHS.iter().map(move |width| (*scale, *width)))
        {
            if let Some(settings) = gtk::Settings::default() {
                settings.set_gtk_xft_dpi((96.0 * 1024.0 * scale) as i32);
            }
            let window = window_at(width);
            for (page, label) in PAGES.iter().map(|(page, _, _)| (*page, *page)).chain([
                ("files", "bucket-list"),
                ("files", "bucket-grid"),
                ("home", "home-away"),
            ]) {
                window.show_page(page);
                if label.starts_with("bucket") {
                    // The open Bucket, with files in it, as a list and as a grid.
                    for (verb, id, arg) in [
                        ("fake-bucket", "", ""),
                        ("bucket-open", "top", ""),
                        ("bucket-mode", &label[7..], ""),
                    ] {
                        debug_verbs::debug_ui_verb(&window, verb, id, arg);
                    }
                }
                if label == "home-away" {
                    // Home with the phone out of reach (the last view: the window is not reused).
                    for (verb, id, arg) in [
                        ("fake-clear", "", ""),
                        ("fake-device", "unreachable", "Pixel_9"),
                        ("select", "0", ""),
                    ] {
                        debug_verbs::debug_ui_verb(&window, verb, id, arg);
                    }
                    window.show_page(page);
                }
                spin();
                spin();
                // The column holding the title row and the page.
                let Some(column) = window.imp().page_stack.parent() else {
                    continue;
                };
                let (least, _, _, _) = column.measure(gtk::Orientation::Horizontal, -1);
                // What the page area really has (the sidebar takes its share).
                let room = column.parent().map_or(width, |bin| bin.width()).min(width);
                {
                    let imp = window.imp();
                    eprintln!(
                        "STATE {label} {width}: narrow {} compact {} class {}",
                        imp.narrow.get(),
                        imp.compact.get(),
                        window.has_css_class("narrow")
                    );
                }
                let cut = past_the_edge(&column, room);
                eprintln!("FIT {label} {width} x{scale}: least {least} room {room}; cut {cut:?}");
                if least > room || !cut.is_empty() {
                    eprintln!(
                        "CHAIN {label} {width} x{scale}: {:#?}",
                        widest_chain(&column, gtk::Orientation::Horizontal)
                    );
                    bad.push((label, width));
                    if !KNOWN_TOO_WIDE.contains(&(label, width)) {
                        wrong.push(format!(
                            "{label} at {width} x{scale}: needs {least}, has {room}, cut {:?}",
                            &cut[..cut.len().min(6)]
                        ));
                    }
                }
            }
            window.close();
        }
        if let Some(settings) = gtk::Settings::default() {
            settings.set_gtk_xft_dpi(96 * 1024);
        }
        // Other tests share the display: leave it as found.
        let display = gtk::gdk::Display::default().expect("a display");
        for sheet in &styles {
            gtk::style_context_remove_provider_for_display(&display, sheet);
        }
        assert!(wrong.is_empty(), "pages wider than the window: {wrong:?}");
        let fixed: Vec<_> = KNOWN_TOO_WIDE
            .iter()
            .filter(|pair| !bad.contains(pair))
            .collect();
        assert!(
            fixed.is_empty(),
            "fits now, delete from KNOWN_TOO_WIDE: {fixed:?}"
        );
    });
}

/// Half of a small laptop's screen, as a tiling desktop gives a window.
const SHORT: i32 = 360;

/// A page that asks for more height than the window has is cut off at the
/// bottom, and its scrolled end cannot be reached: every page scrolls instead.
#[test]
fn every_page_fits_a_short_window() {
    crate::test_display::run(|| {
        let styles = load_styles();
        let mut wrong = Vec::new();
        for width in [420, 1000] {
            let window = window_at(width);
            for (page, _, _) in PAGES.iter() {
                window.show_page(page);
                spin();
                let Some(content) = window.content() else {
                    continue;
                };
                let least = content
                    .measure(gtk::Orientation::Vertical, content.width())
                    .0;
                if least > SHORT {
                    wrong.push(format!("{page} at {width}: needs {least}"));
                    // Every page of a stack counts, shown or not: which one is it?
                    for stack in [&window.imp().main_stack, &window.imp().page_stack] {
                        for child in
                            std::iter::successors(stack.first_child(), |child| child.next_sibling())
                        {
                            let least = child.measure(gtk::Orientation::Vertical, stack.width()).0;
                            if least > SHORT {
                                eprintln!(
                                    "TALL {} {width}: {:#?}",
                                    stack.page(&child).name().unwrap_or_default(),
                                    widest_chain(&child, gtk::Orientation::Vertical)
                                );
                            }
                        }
                    }
                }
            }
            window.close();
        }
        let display = gtk::gdk::Display::default().expect("a display");
        for sheet in &styles {
            gtk::style_context_remove_provider_for_display(&display, sheet);
        }
        assert!(wrong.is_empty(), "taller than {SHORT} px: {wrong:?}");
    });
}

/// The shown `AdwBreakpointBin`s under `root`, each with what its child needs
/// and has. A bin asks only for its own request, so the tests above cannot see
/// a child taller than it: that is cut, and out of a scroller's reach.
fn bins(root: &gtk::Widget) -> Vec<(i32, i32)> {
    named_widgets(root, "")
        .into_iter()
        .filter(|widget| widget.is_mapped())
        .filter_map(|widget| widget.downcast::<adw::BreakpointBin>().ok())
        .filter_map(|bin| Some((bin.child()?, bin.height())))
        .map(|(child, has)| {
            let needs = child.measure(gtk::Orientation::Vertical, child.width()).0;
            (needs, has)
        })
        .collect()
}

#[test]
fn pairing_is_scrolled_not_cut_in_a_short_window() {
    crate::test_display::run(|| {
        let styles = load_styles();
        for width in [480, 1000] {
            let window = window_at(width);
            window.set_default_size(width, 420);
            window.show_discovery_dialog(true);
            spin();
            let dialog = window.visible_dialog().expect("the pairing window");
            let pair = bins(dialog.upcast_ref());
            dialog.force_close();
            spin();
            window.imp().fake_devices.borrow_mut().clear();
            window.refresh_devices();
            spin();
            let first = bins(window.imp().welcome_body.get().upcast_ref());
            window.close();
            for (page, bins) in [("pairing window", pair), ("first device", first)] {
                assert!(!bins.is_empty(), "{page} at {width}: not shown");
                for (needs, has) in bins {
                    assert!(needs <= has, "{page} at {width}: needs {needs}, has {has}");
                }
            }
        }
        let display = gtk::gdk::Display::default().expect("a display");
        for sheet in &styles {
            gtk::style_context_remove_provider_for_display(&display, sheet);
        }
    });
}
