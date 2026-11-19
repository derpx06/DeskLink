//! The Files page as a whole: what is in the header bar, what the page
//! leaves to the window's drop, the Bucket opening over the history and the
//! way back, and the actions of a row. (Need a display.)

use adw::prelude::*;
use adw::subclass::prelude::ObjectSubclassIsExt;
use gtk::glib;

use super::DesklinkWindow;
use crate::device_links::daemon::DaemonCommand;
use crate::device_links::folders::{self, Item, ItemState, Pair, PairView, Phase, Side};

type Commands = std::sync::mpsc::Receiver<DaemonCommand>;

fn spin() {
    for _ in 0..40 {
        while glib::MainContext::default().iteration(false) {}
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// A window on Files for a paired fake phone, and the commands it sends.
fn files_window() -> (DesklinkWindow, Commands, String) {
    let resources = crate::load_resources().expect("the bundled resources");
    gtk::gio::resources_register(&resources);
    let app = adw::Application::builder()
        .application_id("derx06.desklink.com.test")
        .build();
    let window = DesklinkWindow::new(&app);
    let (daemon, commands) = crate::device_links::daemon::DaemonHandle::detached();
    window.set_daemon(daemon);
    let phone = super::debug_fake_device("paired", "Pixel 9");
    let id = phone.id.clone();
    window.imp().fake_devices.borrow_mut().push(phone);
    window.select_device(&id);
    window.imp().split_view.set_show_content(true);
    window.present();
    spin();
    window.refresh_devices();
    assert!(window.show_page("files"));
    spin();
    (window, commands, id)
}

/// The words of every button in `root`: its label, else its tooltip.
fn buttons(root: &gtk::Widget) -> Vec<(gtk::Button, String)> {
    fn walk(widget: &gtk::Widget, found: &mut Vec<(gtk::Button, String)>) {
        if let Some(button) = widget.downcast_ref::<gtk::Button>() {
            let words = button
                .label()
                .map(|label| label.to_string())
                .or_else(|| {
                    button
                        .child()
                        .and_then(|child| child.last_child())
                        .and_downcast::<gtk::Label>()
                        .map(|label| label.label().to_string())
                })
                .or_else(|| button.tooltip_text().map(|text| text.to_string()))
                .unwrap_or_default();
            found.push((button.clone(), words));
        }
        let mut child = widget.first_child();
        while let Some(next) = child {
            walk(&next, found);
            child = next.next_sibling();
        }
    }
    let mut found = Vec::new();
    walk(root, &mut found);
    found
}

fn header_words(window: &DesklinkWindow) -> Vec<String> {
    let slot = window
        .imp()
        .header_actions
        .borrow()
        .clone()
        .expect("the header's action slot");
    buttons(slot.upcast_ref())
        .into_iter()
        .map(|(_, words)| words)
        .collect()
}

fn bucket_of(phone: &str, items: Vec<Item>) -> PairView {
    PairView {
        pair: Pair {
            id: folders::BUCKET_ID.into(),
            name: "DeskLink Bucket".into(),
            root: std::env::temp_dir(),
            device: phone.into(),
            include_hidden: false,
            ignore: Vec::new(),
            bucket: true,
        },
        phase: Phase::UpToDate,
        files: items.len(),
        last_sync: None,
        conflicts: Vec::new(),
        bytes: items.iter().map(|item| item.size).sum(),
        items,
        skipped: Vec::new(),
    }
}

fn conflict(path: &str) -> Item {
    Item {
        state: ItemState::Conflict,
        ..item(path, false)
    }
}

fn item(path: &str, dir: bool) -> Item {
    Item {
        dir,
        path: path.into(),
        size: 1000,
        mtime: 1_761_130_000_000,
        from: Side::Desk,
        state: ItemState::Synced,
    }
}

/// The header bar has Open Downloads and the one filled button, Send files;
/// on a narrow window they show their icons only (the words stay the
/// accessible names); and the page itself has no drop box and no drop target
/// of its own, so the window's takes every drop and says so.
#[test]
fn the_files_header_has_two_actions_and_the_window_takes_the_drops() {
    crate::test_display::run(|| {
        let (window, commands, id) = files_window();
        assert_eq!(header_words(&window), ["Open Downloads", "Send files"]);

        // Narrow: the words go, the buttons and their names stay.
        window.imp().narrow.set(true);
        window.apply_layout();
        let slot = window.imp().header_actions.borrow().clone().unwrap();
        let shown: Vec<_> = buttons(slot.upcast_ref())
            .into_iter()
            .map(|(button, _)| {
                let label = button
                    .child()
                    .and_then(|child| child.last_child())
                    .and_downcast::<gtk::Label>()
                    .expect("a label in the button");
                label.is_visible()
            })
            .collect();
        assert_eq!(shown, [false, false], "icons only when narrow");
        window.imp().narrow.set(false);
        window.apply_layout();

        // No page-level drop target: the Files scroller leaves it to the window.
        let scroller = window
            .imp()
            .bodies
            .borrow()
            .get("bucket")
            .map(|(scroll, _)| scroll.clone())
            .expect("the Files scroller");
        let own = scroller
            .observe_controllers()
            .into_iter()
            .filter_map(|c| c.ok())
            .filter(|c| c.is::<gtk::DropTarget>())
            .count();
        assert_eq!(own, 0, "the whole window is the drop target");

        // And the window's takes a file, with its words over everything.
        let target = window
            .imp()
            .split_view
            .observe_controllers()
            .into_iter()
            .filter_map(|c| c.ok())
            .find_map(|c| c.downcast::<gtk::DropTarget>().ok())
            .expect("the window takes drops");
        target.emit_by_name::<gtk::gdk::DragAction>("enter", &[&1.0f64, &1.0f64]);
        assert!(window.imp().drop_hint.is_visible());
        assert_eq!(window.imp().drop_hint.label(), "Drop to send to Pixel 9");
        let file = std::env::temp_dir().join(format!("files-drop-{}.txt", std::process::id()));
        std::fs::write(&file, "x").unwrap();
        let value = glib::value::BoxedValue(
            gtk::gdk::FileList::from_array(&[gtk::gio::File::for_path(&file)]).to_value(),
        );
        assert!(target.emit_by_name::<bool>("drop", &[&value, &1.0f64, &1.0f64]));
        assert!(!window.imp().drop_hint.is_visible(), "gone after the drop");
        let sent: Vec<_> = commands
            .try_iter()
            .filter_map(|c| match c {
                DaemonCommand::SendFile(to, path) => Some((to, path)),
                _ => None,
            })
            .collect();
        assert_eq!(sent, [(id, file.clone())]);
        let _ = std::fs::remove_file(file);
        window.close();
    });
}

/// "Open" on the Bucket region opens it over the history (its own actions
/// in the header, a breadcrumb that starts at Files), and Files in the
/// breadcrumb brings the history back with the page's actions.
#[test]
fn opening_the_bucket_swaps_the_history_and_the_actions_and_files_goes_back() {
    crate::test_display::run(|| {
        let (window, _commands, id) = files_window();
        let sections = || {
            window
                .imp()
                .transfers
                .borrow()
                .as_ref()
                .map(|page| page.sections.is_visible())
                .unwrap()
        };
        let find = |words: &str| {
            buttons(window.imp().page_stack.upcast_ref())
                .into_iter()
                .find(|(_, found)| found == words)
                .map(|(button, _)| button)
        };
        let narrow_visible = || {
            let slot = window.imp().header_actions.borrow().clone().unwrap();
            buttons(slot.upcast_ref())
                .into_iter()
                // The bar's buttons, not the menu's items of the same words.
                .filter(|(button, words)| {
                    (words == "New folder" || words == "Select")
                        && button.ancestor(gtk::Popover::static_type()).is_none()
                })
                .map(|(button, _)| button.is_visible())
                .collect::<Vec<_>>()
        };
        let step = || -> Result<(), String> {
            // From the overview, with the Bucket there.
            if !folders::bucket_on(&id) {
                folders::debug_show(
                    vec![bucket_of(
                        &id,
                        vec![item("Trips", true), conflict("notes.md")],
                    )],
                    Vec::new(),
                );
            }
            if let Some(back) = find("Files") {
                back.emit_clicked();
            }
            window.refresh_devices();
            if !sections() {
                return Err("the history shows on the overview".into());
            }
            let open = find("Open").ok_or("the Bucket region's Open")?;
            open.emit_clicked();
            window.refresh_devices();
            if sections() {
                return Err("the Bucket has the page to itself".into());
            }
            // The row that waits for a choice shows its menu without hover; the
            // one that does not, only on hover.
            fn menus(widget: &gtk::Widget, found: &mut Vec<f64>) {
                if widget.has_css_class("bucket-menu") {
                    found.push(widget.opacity());
                }
                let mut child = widget.first_child();
                while let Some(next) = child {
                    menus(&next, found);
                    child = next.next_sibling();
                }
            }
            let mut opacities = Vec::new();
            menus(window.imp().page_stack.upcast_ref(), &mut opacities);
            opacities.sort_by(f64::total_cmp);
            if opacities != [0.0, 1.0] {
                return Err(format!(
                    "only a conflict's menu is always shown: {opacities:?}"
                ));
            }
            let header = header_words(&window);
            if !header.iter().any(|words| words == "Add files…")
                || header.iter().any(|words| words == "Send files")
            {
                return Err(format!("the Bucket's own actions: {header:?}"));
            }
            // On a narrow window the bar keeps Add files and the menu: New
            // folder and Select are in the menu (no room for them in the bar).
            // Not narrow whatever a test before did to the display's settings.
            window.imp().narrow.set(false);
            window.apply_layout();
            if narrow_visible() != [true, true] {
                return Err(format!("wide: in the bar: {:?}", narrow_visible()));
            }
            window.imp().narrow.set(true);
            window.apply_layout();
            let narrowed = narrow_visible();
            window.imp().narrow.set(false);
            window.apply_layout();
            if narrowed != [false, false] {
                return Err(format!("narrow: in the menu: {narrowed:?}"));
            }
            let back = find("Files").ok_or("a breadcrumb that starts at Files")?;
            back.emit_clicked();
            window.refresh_devices();
            if !sections() {
                return Err("the history is back".into());
            }
            if header_words(&window) != ["Open Downloads", "Send files"] {
                return Err(format!("the page's actions: {:?}", header_words(&window)));
            }
            Ok(())
        };
        step().unwrap();
        window.close();
    });
}

/// A sent file's row offers Send again, which sends that file to the same
/// phone once; a received file's offers Show in folder instead.
#[test]
fn a_sent_row_sends_again_and_a_received_row_shows_its_folder() {
    use crate::device_links::transfer_log::LoggedFile;
    crate::test_display::run(|| {
        let (window, commands, id) = files_window();
        let path = std::env::temp_dir().join(format!("files-again-{}.txt", std::process::id()));
        std::fs::write(&path, "x").unwrap();
        let entry = |incoming| LoggedFile {
            ts: glib::real_time() as u64 / 1_000_000,
            device_id: id.clone(),
            device_name: "Pixel 9".into(),
            name: "again.txt".into(),
            path: path.clone(),
            size: 1,
            incoming,
        };
        let viewable = std::rc::Rc::new(vec![entry(false)]);
        let sent = super::transfers::file_row_for_tests(&window, &entry(false), &viewable);
        let words: Vec<String> = buttons(sent.upcast_ref())
            .into_iter()
            .map(|(_, words)| words)
            .collect();
        assert!(words.contains(&"Send again".to_string()), "{words:?}");
        assert!(!words.contains(&"Show in folder".to_string()), "{words:?}");
        let again = buttons(sent.upcast_ref())
            .into_iter()
            .find(|(_, words)| words == "Send again")
            .map(|(button, _)| button)
            .unwrap();
        again.emit_clicked();
        let commands: Vec<_> = commands
            .try_iter()
            .filter(|c| matches!(c, DaemonCommand::SendFile(..)))
            .collect();
        assert_eq!(commands.len(), 1, "once");
        assert!(
            matches!(&commands[0], DaemonCommand::SendFile(to, file) if *to == id && *file == path),
            "{commands:?}"
        );

        let received = super::transfers::file_row_for_tests(&window, &entry(true), &viewable);
        let words: Vec<String> = buttons(received.upcast_ref())
            .into_iter()
            .map(|(_, words)| words)
            .collect();
        assert!(words.contains(&"Show in folder".to_string()), "{words:?}");
        assert!(!words.contains(&"Send again".to_string()), "{words:?}");
        let _ = std::fs::remove_file(path);
        window.close();
    });
}
