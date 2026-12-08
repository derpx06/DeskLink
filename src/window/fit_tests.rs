//! Every main-window page fits the window: at 360, 600, 900 and 1400 px the
//! least width the shown page asks for (`measure(Horizontal)`, the pattern of
//! Home's and the onboarding's tests) is no more than the window's. A page
//! that asks for more is clipped on the right, which is what the Terminals
//! page did at ~545 px. `KNOWN_TOO_WIDE` lists what still fails, for the
//! pages' own work to delete from; it only shrinks (a page that fits again
//! while listed fails the test too). (Needs a display.)

use super::*;
use adw::subclass::prelude::ObjectSubclassIsExt;

const WIDTHS: [i32; 4] = [360, 600, 900, 1400];

/// `(page, width)` pairs known not to fit yet. Phases B and C of the adaptive
/// work delete entries; never add one.
const KNOWN_TOO_WIDE: &[(&str, i32)] = &[("home", 600)];

fn spin() {
    let context = glib::MainContext::default();
    for _ in 0..60 {
        while context.iteration(false) {}
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

fn window_at(width: i32) -> DesklinkWindow {
    let resources = crate::load_resources().expect("the bundled resources");
    gio::resources_register(&resources);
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
    window.set_default_size(width, 900);
    window.present();
    spin();
    window.refresh_devices();
    spin();
    window
}

#[test]
fn every_page_fits_the_window_at_every_width() {
    crate::test_display::run(|| {
        let mut wrong = Vec::new();
        let mut fixed = Vec::new();
        for width in WIDTHS {
            let window = window_at(width);
            for (page, _, _) in PAGES {
                window.show_page(page);
                spin();
                // The column holding the title row and the page.
                let Some(column) = window.imp().page_stack.parent() else {
                    continue;
                };
                let (least, _, _, _) = column.measure(gtk::Orientation::Horizontal, -1);
                // What the page area really has (the sidebar takes its share).
                let room = column.parent().map_or(width, |bin| bin.width()).min(width);
                let known = KNOWN_TOO_WIDE.contains(&(*page, width));
                match (least > room, known) {
                    (true, false) => {
                        wrong.push(format!("{page} at {width}: needs {least}, has {room}"))
                    }
                    (false, true) => fixed.push(format!("{page} at {width}")),
                    _ => {}
                }
            }
            window.close();
        }
        assert!(wrong.is_empty(), "pages wider than the window: {wrong:?}");
        assert!(
            fixed.is_empty(),
            "fits now, delete from KNOWN_TOO_WIDE: {fixed:?}"
        );
    });
}
