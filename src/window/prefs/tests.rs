//! Tests of the settings: the rows and groups against the shared tables, search
//! words and synonyms, escaping, glide wording, and the pages on a real GTK
//! display (Xvfb).

use super::*;
use crate::present::settings::deep;

/// Searching settings finds a row by its title or its words, hides the
/// rest and any group left empty, and gives every row back when the
/// search is cleared; a row hidden on purpose never comes back.
/// (Needs a display.)
#[test]
fn searching_settings_filters_rows_and_keeps_hidden_ones_hidden() {
    crate::test_display::run(|| {
        let row = |title: &str, subtitle: &str| {
            adw::ActionRow::builder()
                .title(title)
                .subtitle(subtitle)
                .build()
        };
        let (wifi, battery, secret) = (
            row("Keep awake", "While a device is connected"),
            row("Start at login", "Keeps this computer reachable"),
            row("Hidden row", "Not for this machine"),
        );
        secret.set_visible(false);
        let first = group("Connection");
        first.add(&wifi);
        first.add(&secret);
        let second = group("Appearance");
        second.add(&battery);
        let groups = searchable(&[first.clone(), second.clone()]);

        assert!(filter_groups(&groups, "reachable"));
        assert!(!wifi.is_visible() && battery.is_visible());
        assert!(!first.is_visible(), "a group with nothing to show goes");
        assert!(second.is_visible());
        assert!(filter_groups(&groups, "connection"), "a group's own title");
        assert!(wifi.is_visible() && !secret.is_visible());
        assert!(!filter_groups(&groups, "zzz"), "nothing matches");
        assert!(filter_groups(&groups, ""));
        assert!(wifi.is_visible() && battery.is_visible());
        assert!(!secret.is_visible(), "hidden on purpose stays hidden");
        assert!(first.is_visible() && second.is_visible());
    });
}

/// Computer-wide switches on a per-phone page say they are (J18).
#[test]
fn computer_wide_rows_say_they_apply_to_every_phone() {
    let app = AppSettings::default();
    let row = |key| settings::switch(key, &app, None).unwrap();
    for key in ["clipboard", "pause_music", "calls_here"] {
        assert!(row(key).line.contains("every paired"), "{key}");
    }
    assert!(row("clipboard").title.contains("this computer"));
}

/// The groups, in the order the phone's Settings uses too.
/// Every group title survives being read as markup, and so does a name
/// with the characters markup uses (a file, a contact, a phone).
#[test]
fn titles_and_names_with_markup_characters_read_as_typed() {
    for title in GROUPS
        .iter()
        .copied()
        .chain(["a&b<c>.txt", "Pixel & <9> \"x\"", "R&D's"])
    {
        let escaped = glib::markup_escape_text(title);
        let (_, text, _) = gtk::pango::parse_markup(&escaped, '\0')
            .unwrap_or_else(|error| panic!("{title:?} did not parse: {error}"));
        assert_eq!(text.as_str(), title);
    }
    // Raw, the heading that went missing is not markup at all.
    assert!(gtk::pango::parse_markup("Privacy & security", '\0').is_err());
}

/// With a display: a row given `esc`aped text shows it as typed, in the
/// title, the subtitle and a group's description, with no markup warning.
/// (Skipped without a display.)
#[test]
fn escaped_row_text_reads_as_typed() {
    crate::test_display::run(|| {
        let name = "a&b<c>.txt";
        let row = adw::SwitchRow::builder()
            .title(esc(format!("Show {name}")))
            .subtitle(esc(format!("Tell {name}")))
            .build();
        let label = |text: &str| {
            gtk::pango::parse_markup(text, '\0')
                .map(|(_, plain, _)| plain.to_string())
                .unwrap()
        };
        assert_eq!(label(&row.title()), format!("Show {name}"));
        // libadwaita 1.5 hands a subtitle back as the shown text.
        assert_eq!(
            plain(&row.subtitle().unwrap_or_default()),
            format!("Tell {name}")
        );
        let group = adw::PreferencesGroup::builder()
            .title(esc("Privacy & security"))
            .description(esc(format!("Answer {name}'s calls")))
            .build();
        // libadwaita 1.5 hands back the shown text, later releases the
        // markup that was set: either way it reads as typed.
        assert_eq!(plain(&group.title()), "Privacy & security");
    });
}

/// The six sections, in the order the phone's Settings uses too (owner
/// decision, ui2: `testdata/settings_rows.json` is the shared contract).
#[test]
fn settings_has_the_six_sections_in_the_agreed_order() {
    assert_eq!(
        GROUPS,
        [
            "This device",
            "Sharing",
            "Screen and control",
            "Privacy and security",
            "Updates",
            "Advanced",
        ]
    );
}

/// The contract file is the phone's v2 file, section by section: the titles
/// in order, and how many rows and GNOME-only rows each lists (the copy in
/// `.tools/overnight/settings_rows.v2.json` is byte-identical).
#[test]
fn the_contract_file_is_the_six_section_v2() {
    let table: serde_json::Value =
        serde_json::from_str(include_str!("../../../testdata/settings_rows.json")).unwrap();
    let shape: Vec<(String, usize, usize)> = table["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|group| {
            let count = |key: &str| group[key].as_array().map_or(0, Vec::len);
            (
                group["title"].as_str().unwrap().to_string(),
                count("rows"),
                count("gnomeRows"),
            )
        })
        .collect();
    let expected: Vec<(String, usize, usize)> = [
        // 8: the Accent colour row joined This device (ui2 settings look).
        ("This device", 10, 2),
        ("Sharing", 19, 0),
        ("Screen and control", 3, 0),
        ("Privacy and security", 5, 0),
        ("Updates", 4, 0),
        ("Advanced", 4, 0),
    ]
    .map(|(title, rows, gnome)| (title.to_string(), rows, gnome))
    .into();
    assert_eq!(shape, expected);
    // Unpair is the last row of Privacy and security.
    let privacy = table["groups"][3]["rows"].as_array().unwrap();
    assert_eq!(privacy.last().unwrap(), "Unpair {phone}…");
}

/// The rows of each group, in order (nested rows of an expander are not
/// listed), with markup read.
fn row_titles(group: &adw::PreferencesGroup) -> Vec<String> {
    fn walk(widget: &gtk::Widget, titles: &mut Vec<String>) {
        if let Some(row) = widget.downcast_ref::<adw::PreferencesRow>() {
            let title = row.title();
            titles.push(
                gtk::pango::parse_markup(&title, '\0')
                    .map_or_else(|_| title.to_string(), |(_, plain, _)| plain.to_string()),
            );
            return;
        }
        let mut child = widget.first_child();
        while let Some(next) = child {
            walk(&next, titles);
            child = next.next_sibling();
        }
    }
    let mut titles = Vec::new();
    walk(group.upcast_ref(), &mut titles);
    titles
}

/// The desk's Settings are the reference for the phone's: the titles of
/// every group, in order, are the table in `docs/protocol/stageD-protocol.md`
/// ("W7 - settings parity (rows)"). Changing a row here means changing
/// that table and telling the phone. (Skipped without a display.)
#[test]
fn each_settings_group_holds_the_rows_the_contract_lists() {
    crate::test_display::run(|| {
        let info = crate::device_links::device_info::DeviceInfo::local(
            "parity-phone".into(),
            "Pixel 9".into(),
        );
        let device = DeviceView::from_info(&info, "192.168.1.9".into(), true);
        let status = crate::device_links::glide::Status {
            availability: crate::device_links::glide::Availability::Unavailable("test"),
            gliding: None,
            problem: None,
            asking: false,
            can_ask_again: false,
            ready: None,
        };
        let (daemon, _commands) = DaemonHandle::detached();
        let groups = groups(&daemon, &AppSettings::default(), &device, &status, false);
        // The table is `testdata/settings_rows.json`, which the contract
        // doc mirrors; the Appearance group has two GNOME-only rows.
        let table: serde_json::Value =
            serde_json::from_str(include_str!("../../../testdata/settings_rows.json")).unwrap();
        let table: Vec<(String, Vec<String>)> = table["groups"]
            .as_array()
            .unwrap()
            .iter()
            .map(|group| {
                let names = |key: &str| -> Vec<String> {
                    group[key]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|row| row.as_str().unwrap().replace("{phone}", "Pixel 9"))
                        .collect()
                };
                let mut rows = names("rows");
                // Rows the phone has no counterpart for are marked in the
                // table, so the phone's copy of it can leave them out.
                for only in names("deskOnlyRows") {
                    assert!(rows.contains(&only), "{only} is not a row");
                }
                if crate::shell_dbus::extension_possible() {
                    rows.extend(names("gnomeRows"));
                }
                (group["title"].as_str().unwrap().to_string(), rows)
            })
            .collect();
        assert_eq!(groups.len(), table.len());
        // The parts of a section with several, each under its own heading.
        let parts = [
            vec![
                "Connection",
                "Your devices",
                "Appearance",
                "Desktop integration",
            ],
            vec!["Notifications", "Clipboard", "Calls", "Sound", "Files"],
            vec![],
            vec![],
            vec![],
            vec![],
        ];
        for ((section, (title, rows)), parts) in groups.iter().zip(&table).zip(&parts) {
            let mut shown_rows = Vec::new();
            for group in section {
                shown_rows.extend(row_titles(group));
            }
            // The relay's read-only status line (compiled in only) is not
            // a setting, so the contract does not list it.
            shown_rows.retain(|row| row != "Away from home");
            if title == "Updates" {
                // Without an update service in the build the section says
                // so, beside the page with every version; with one it has its controls
                // (and notes the contract does not list).
                shown_rows
                    .retain(|row| row != "What a check sends" && !row.starts_with("Skipped "));
                if shown_rows == ["Updates", "All versions"] {
                    assert!(crate::update::handle().is_none(), "set up, yet no controls");
                    continue;
                }
            }
            assert_eq!(&shown_rows, rows, "rows of {title}");
            // libadwaita 1.5 (Ubuntu 24.04) hands back the shown text,
            // later releases the markup that was set.
            let heads: Vec<String> = section.iter().map(|g| plain(&g.title())).collect();
            if parts.is_empty() {
                assert_eq!(heads, std::slice::from_ref(title));
            } else {
                assert_eq!(&heads, parts);
            }
        }
    });
}

#[test]
fn the_relay_reads_as_its_host() {
    assert_eq!(
        relay_host("wss://relay.desklink.app/v1"),
        "relay.desklink.app"
    );
    assert_eq!(relay_host("wss://10.0.0.2:8443?x=1"), "10.0.0.2:8443");
    assert_eq!(relay_host("relay.example"), "relay.example");
}

#[test]
fn the_glide_row_says_what_to_turn_on_until_the_phone_allows_it() {
    let says = "Pixel needs to allow “Let Desk control this device” first.";
    assert_eq!(
        crate::present::glide::explained("Pixel", None, false, false, "Desk"),
        says
    );
    assert_eq!(
        crate::present::glide::explained("Pixel", Some(false), false, false, "Desk"),
        says
    );
    assert!(
        crate::present::glide::explained("Pixel", Some(true), false, false, "Desk")
            .starts_with("Move the pointer past")
    );
    // A locked phone: the step, not a setting to turn on.
    assert!(
        crate::present::glide::explained("Pixel", Some(false), true, false, "Desk")
            .starts_with("Unlock Pixel to use Glide")
    );
    // Accessibility off on the phone: its switch is on, so the words say where to go.
    assert!(
        crate::present::glide::explained("Pixel", Some(false), false, true, "Desk")
            .starts_with("Turn on DeskLink in Pixel's Accessibility settings")
    );
}

/// Each of the six sections has one place in the list, in order, with its
/// own glyph.
#[test]
fn every_section_has_one_place_in_the_list() {
    let indexes: Vec<usize> = PAGES.iter().map(|page| page.0).collect();
    assert_eq!(indexes, (0..GROUPS.len()).collect::<Vec<_>>());
    let icons: std::collections::HashSet<_> = PAGES.iter().map(|page| page.1).collect();
    assert_eq!(icons.len(), 6, "a glyph each");
}

fn view_for_tests() -> (View, DaemonHandle) {
    let info = crate::device_links::device_info::DeviceInfo::local(
        "parity-phone".into(),
        "Pixel 9".into(),
    );
    let device = DeviceView::from_info(&info, "192.168.1.9".into(), true);
    let status = crate::device_links::glide::Status {
        availability: crate::device_links::glide::Availability::Unavailable("test"),
        gliding: None,
        problem: None,
        asking: false,
        can_ask_again: false,
        ready: None,
    };
    let (daemon, _commands) = DaemonHandle::detached();
    let view = build_view(
        None,
        &daemon,
        &AppSettings::default(),
        &device,
        &status,
        false,
    );
    (view, daemon)
}

fn all_titles(widget: &gtk::Widget, out: &mut Vec<String>) {
    if let Some(row) = widget.downcast_ref::<adw::PreferencesRow>() {
        let title = row.title();
        out.push(
            gtk::pango::parse_markup(&title, '\0')
                .map_or_else(|_| title.to_string(), |(_, plain, _)| plain.to_string()),
        );
    }
    let mut child = widget.first_child();
    while let Some(next) = child {
        all_titles(&next, out);
        child = next.next_sibling();
    }
}

/// In either build configuration no row turns the relay or TURN on or
/// off: compiled in, one read-only status line; compiled out, nothing.
/// (Needs a display.)
#[test]
fn no_build_has_a_relay_or_turn_toggle() {
    crate::test_display::run(|| {
        assert!(relay_status_row(false).is_none());
        let row = relay_status_row(true).expect("a status line when compiled in");
        assert!(!row.is_activatable(), "it opens nothing");
        fn has_control(widget: &gtk::Widget) -> bool {
            widget.is::<gtk::Switch>()
                || widget.is::<gtk::CheckButton>()
                || widget.is::<gtk::Entry>()
                || widget.is::<gtk::Button>()
                || {
                    let mut child = widget.first_child();
                    let mut found = false;
                    while let Some(next) = child {
                        found |= has_control(&next);
                        child = next.next_sibling();
                    }
                    found
                }
        }
        assert!(!has_control(row.upcast_ref()), "no switch, field or button");
    });
}

/// The redesign moves rows into subpages and removes none: every row title
/// of the desk-ui1 page (`testdata/settings_row_titles_desk_ui1.json`,
/// written from that page, the Away from home dialog included) is in a
/// subpage now, and each subpage is linked from the list. (Needs a display.)
#[test]
fn every_original_settings_row_is_still_reachable() {
    crate::test_display::run(|| {
        // The rows of the old page. Some depend on the machine: the two
        // GNOME rows (an extension is possible) and the relay address
        // row's title (a built-in relay server).
        let table: serde_json::Value = serde_json::from_str(include_str!(
            "../../../testdata/settings_row_titles_desk_ui1.json"
        ))
        .unwrap();
        let names = |key: &str| -> Vec<String> {
            table[key]
                .as_array()
                .unwrap()
                .iter()
                .map(|title| title.as_str().unwrap().to_string())
                .collect()
        };
        let mut before = names("always");
        if crate::shell_dbus::extension_possible() {
            before.extend(names("gnome"));
        }
        // The relay's switch, address, TURN choice and status dialog are
        // gone for good: RELAY_ENABLED is the only control. ("Status" is
        // too plain a title to look for.)
        let mut relay = names("relay");
        relay.extend(names("relayCustom"));
        relay.extend(names("relayBuiltIn"));
        let (view, _daemon) = view_for_tests();
        let mut after = Vec::new();
        for page in &view.pages {
            all_titles(page.child().unwrap().upcast_ref(), &mut after);
        }
        let shown: Vec<_> = relay
            .iter()
            .filter(|title| *title != "Status" && after.contains(title))
            .collect();
        assert!(shown.is_empty(), "relay toggles shown: {shown:?}");
        if !crate::device_links::relay_link::RELAY_ENABLED {
            assert!(!after.iter().any(|title| title == "Away from home"));
            let page_lines = PAGES.map(|(_, _, summary)| summary).join(" ");
            assert!(!page_lines.to_lowercase().contains("away from home"));
        }
        let missing: Vec<_> = before
            .iter()
            .filter(|title| !after.contains(title))
            .collect();
        assert!(missing.is_empty(), "rows lost: {missing:?}");
        // And the list links to every subpage.
        let mut listed = Vec::new();
        let root = view.root.find_page("list").unwrap();
        all_titles(root.child().unwrap().upcast_ref(), &mut listed);
        for title in GROUPS {
            assert!(
                listed.iter().any(|row| row == title),
                "{title} is not in the list"
            );
        }
    });
}

/// Searching shows the matching rows under their group's name, from every
/// page, and clearing the search puts each group back on its page.
#[test]
fn searching_settings_reaches_every_page_and_clearing_restores_them() {
    crate::test_display::run(|| {
        fn find(widget: &gtk::Widget, found: &mut Vec<adw::PreferencesGroup>) {
            if let Some(group) = widget.downcast_ref::<adw::PreferencesGroup>() {
                found.push(group.clone());
                return;
            }
            let mut child = widget.first_child();
            while let Some(next) = child {
                find(&next, found);
                child = next.next_sibling();
            }
        }
        let (view, _daemon) = view_for_tests();
        let on_page = |index: usize| -> Vec<adw::PreferencesGroup> {
            let mut found = Vec::new();
            find(view.pages[index].child().unwrap().upcast_ref(), &mut found);
            found
        };
        let control = on_page(2).remove(0);
        let privacy = on_page(3).remove(0);
        let sharing = on_page(1);
        let groups: Vec<_> = (0..6).flat_map(on_page).collect();
        let homes: Vec<_> = groups.iter().map(|group| group.parent()).collect();
        let heads: Vec<String> = groups.iter().map(|g| plain(&g.title())).collect();
        let search = SEARCH.with(|slot| slot.borrow().upgrade()).unwrap();
        // `search-changed` is sent after a pause; without a main loop, send it.
        search.set_text("glide");
        search.emit_by_name::<()>("search-changed", &[]);
        assert!(
            homes[9] != control.parent() && control.is_visible(),
            "Screen and control moved to the results and shows its matching rows"
        );
        assert_eq!(plain(&control.title()), "Screen and control");
        assert!(!privacy.is_visible(), "Privacy has no glide row");
        // A part of Sharing is named with its section in the results.
        search.set_text("clipboard");
        search.emit_by_name::<()>("search-changed", &[]);
        assert_eq!(plain(&sharing[1].title()), "Sharing · Clipboard");
        assert!(sharing[1].is_visible() && !sharing[0].is_visible());
        search.set_text("");
        search.emit_by_name::<()>("search-changed", &[]);
        for ((group, home), head) in groups.iter().zip(&homes).zip(&heads) {
            assert_eq!(&group.parent(), home);
            // Its own flag: a part under an unchosen tab sits in a hidden box,
            // which `is_visible` (the whole ancestry) would report.
            assert!(group.get_visible());
            assert_eq!(&plain(&group.title()), head, "its own heading is back");
        }
        assert_eq!(heads[4], "Notifications");
        assert_eq!(heads[9], "", "a section of one has the page's title");
    });
}

/// The owner's blank pages: a section opened (the side list's route) while a
/// search was typed showed only its title, its group hidden or in the results.
/// (Needs a display.)
#[test]
fn a_section_opened_during_a_search_shows_its_rows() {
    crate::test_display::run(|| {
        let (view, _daemon) = view_for_tests();
        let search = SEARCH.with(|slot| slot.borrow().upgrade()).unwrap();
        search.set_text("glide");
        search.emit_by_name::<()>("search-changed", &[]);
        for index in [3, 4] {
            view.root.replace_with_tags(&["list", tag(index).as_str()]);
            let page = view.pages[index].child().unwrap();
            let group = page
                .first_child()
                .and_then(|_| {
                    let mut c = page.first_child();
                    while let Some(w) = c {
                        if let Some(home) = w.last_child().filter(|_| w.is::<gtk::Box>()) {
                            if home.is::<adw::PreferencesGroup>() {
                                return Some(home);
                            }
                        }
                        c = w.next_sibling();
                    }
                    None
                })
                .expect("the section's group is on its page");
            assert!(group.is_visible(), "section {index} shows its rows");
            assert_eq!(search.text(), "", "the search ended");
            view.root.pop();
        }
    });
}

/// The search reads what the rows say, not their markup: an apostrophe or
/// an ampersand typed is found, and "amp" is not in "Privacy & security".
/// (Needs a display.)
#[test]
fn search_matches_the_plain_words_of_the_rows() {
    crate::test_display::run(|| {
        let privacy = group("Privacy & security");
        let send = adw::SwitchRow::builder()
            .title(esc("Send this computer's notifications"))
            .subtitle(esc("Only from the apps you choose & never back"))
            .build();
        privacy.add(&send);
        let other = group("Sound");
        let mic = adw::SwitchRow::builder().title("Microphone").build();
        other.add(&mic);
        let groups = searchable(&[privacy.clone(), other.clone()]);
        assert!(filter_groups(&groups, "computer's"));
        assert!(send.is_visible() && !mic.is_visible());
        assert!(filter_groups(&groups, "choose & never"));
        assert!(send.is_visible());
        assert!(
            filter_groups(&groups, "privacy & security"),
            "the group's title"
        );
        assert!(!filter_groups(&groups, "amp"), "markup is not text");
        assert!(!filter_groups(&groups, "&amp;"));
        assert!(filter_groups(&groups, ""));
    });
}

/// A row whose visibility is its own (the glide arrangement, shown while
/// glide is on) is not touched by a search and its clearing.
#[test]
fn the_search_leaves_a_rows_own_visibility_alone() {
    crate::test_display::run(|| {
        let controls = group("Control");
        let glide = adw::SwitchRow::builder().title("Glide onto Pixel").build();
        let arrangement = adw::PreferencesRow::builder().visible(false).build();
        arrangement.set_widget_name(OWN_VISIBILITY);
        controls.add(&glide);
        controls.add(&arrangement);
        let groups = searchable(std::slice::from_ref(&controls));
        // Glide is turned on after the page was built; then a search and a clear.
        arrangement.set_visible(true);
        assert!(filter_groups(&groups, "glide"));
        assert!(filter_groups(&groups, ""));
        assert!(arrangement.is_visible());
        arrangement.set_visible(false);
        assert!(filter_groups(&groups, "glide"));
        assert!(filter_groups(&groups, ""));
        assert!(!arrangement.is_visible());
    });
}

/// A double click on a list row pushes its subpage once: a second push
/// of the same tag is an Adwaita-CRITICAL (seen on the real desk).
/// (Needs a display.)
#[test]
fn a_second_activation_does_not_push_the_subpage_again() {
    crate::test_display::run(|| {
        // The open-subpage memory is thread-local on the one GTK test thread
        // every widget test shares: a page another test left open made this
        // view open it on build, so the activation found it already pushed.
        OPEN.with(|slot| slot.set(None));
        let (view, _daemon) = view_for_tests();
        // libadwaita 1.10 only activates a row that is mapped in a window.
        let window = gtk::Window::builder()
            .default_width(900)
            .default_height(700)
            .build();
        window.set_child(Some(&view.root));
        window.present();
        let context = glib::MainContext::default();
        while context.iteration(false) {}
        let list = view.root.find_page("list").unwrap();
        let mut rows = Vec::new();
        rows_in(list.upcast_ref(), &mut rows);
        let row = rows
            .iter()
            .find(|row| row.title() == GROUPS[0])
            .expect("a list row for the first group");
        let criticals = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = criticals.clone();
        let handler = glib::log_set_handler(
            Some("Adwaita"),
            glib::LogLevels::LEVEL_CRITICAL,
            false,
            false,
            move |_, _, _| {
                counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            },
        );
        row.activate();
        row.activate();
        while context.iteration(false) {}
        glib::log_remove_handler(Some("Adwaita"), handler);
        assert_eq!(criticals.load(std::sync::atomic::Ordering::Relaxed), 0);
        assert_eq!(view.root.navigation_stack().n_items(), 2);
        assert!(shows(&view.root, 0));
        OPEN.with(|slot| slot.set(None));
        window.set_child(gtk::Widget::NONE);
        window.destroy();
    });
}

/// A rebuild keeps what was typed and the subpage that was open, and a
/// phone's change moved onto a switch is not sent back as a click.
/// (Needs a display.)
#[test]
fn a_rebuild_keeps_the_query_and_the_open_page_and_a_sync_sends_nothing() {
    crate::test_display::run(|| {
        let (first, _daemon) = view_for_tests();
        let search = SEARCH.with(|slot| slot.borrow().upgrade()).unwrap();
        search.set_text("clipboard");
        search.emit_by_name::<()>("search-changed", &[]);
        OPEN.with(|slot| slot.set(Some(3)));
        drop(first);
        let (second, _daemon) = view_for_tests();
        let search = SEARCH.with(|slot| slot.borrow().upgrade()).unwrap();
        assert_eq!(search.text(), "clipboard");
        assert_eq!(
            second
                .root
                .visible_page()
                .and_then(|page| page.tag())
                .as_deref(),
            Some("page-3")
        );
        search.set_text("");
        search.emit_by_name::<()>("search-changed", &[]);
        OPEN.with(|slot| slot.set(None));

        // A switch moved by `sync_live` does not run a click's handler.
        let (daemon, commands) = DaemonHandle::detached();
        let row = adw::SwitchRow::builder().build();
        let sent = std::rc::Rc::new(std::cell::Cell::new(0));
        let counter = sent.clone();
        toggled(&row, move |_| counter.set(counter.get() + 1));
        SYNCING.with(|syncing| syncing.set(true));
        row.set_active(true);
        SYNCING.with(|syncing| syncing.set(false));
        assert_eq!(sent.get(), 0);
        row.set_active(false);
        assert_eq!(sent.get(), 1);
        drop((daemon, commands));
    });
}

/// The search table and the contract list the same rows, and every row
/// has words to be found by besides its title.
#[test]
fn every_contract_row_has_search_words_and_nothing_else_does() {
    let table: serde_json::Value =
        serde_json::from_str(include_str!("../../../testdata/settings_rows.json")).unwrap();
    let mut contract = Vec::new();
    for (index, group) in table["groups"].as_array().unwrap().iter().enumerate() {
        for key in ["rows", "gnomeRows"] {
            for title in group[key].as_array().into_iter().flatten() {
                contract.push((index, title.as_str().unwrap().to_string()));
            }
        }
    }
    let rows: Vec<(usize, String)> = ROWS
        .iter()
        .map(|row| (row.group, row.title.to_string()))
        .collect();
    assert_eq!(rows, contract);
    for row in &ROWS {
        assert!(row.words.split_whitespace().count() >= 2, "{}", row.title);
    }
    assert!(fits("Glide onto {phone}", "Glide onto Pixel 9"));
    assert!(!fits("Glide onto {phone}", "Glide onto "));
    assert!(fits("Style", "Style") && !fits("Style", "Styles"));
}

/// The first `dl-set-desc` label under a widget: the line a card row draws
/// itself.
fn own_line(widget: &gtk::Widget) -> Option<String> {
    if let Some(label) = widget.downcast_ref::<gtk::Label>() {
        if label.has_css_class("dl-set-desc") && !label.label().is_empty() {
            return Some(label.label().to_string());
        }
    }
    let mut child = widget.first_child();
    while let Some(next) = child {
        if let Some(found) = own_line(&next) {
            return Some(found);
        }
        child = next.next_sibling();
    }
    None
}

/// Every row of every page says what it does under its title, and the
/// search finds each one by its title and by a word people use for it.
/// (Needs a display.)
#[test]
fn every_row_has_a_line_and_is_found_by_its_title_and_a_synonym() {
    crate::test_display::run(|| {
        let (view, _daemon) = view_for_tests();
        let mut all = Vec::new();
        for page in &view.pages {
            rows_in(page.child().unwrap().upcast_ref(), &mut all);
        }
        let mut titles = Vec::new();
        for row in &all {
            if row.widget_name() == OWN_VISIBILITY {
                continue;
            }
            let title = plain(&row.title());
            // The Style and Accent colour rows draw their own heading (the
            // controls sit under it): their line is its `dl-set-desc` label.
            let line = match row.downcast_ref::<adw::ActionRow>() {
                Some(row) => row.subtitle().unwrap_or_default(),
                None => own_line(row.upcast_ref()).unwrap_or_default().into(),
            };
            assert!(!plain(&line).trim().is_empty(), "{title} has no line");
            titles.push(title);
        }
        let search = SEARCH.with(|slot| slot.borrow().upgrade()).unwrap();
        let shows = |query: &str, template: &str| -> bool {
            search.set_text(query);
            search.emit_by_name::<()>("search-changed", &[]);
            all.iter().any(|row| {
                fits(template, &plain(&row.title()))
                    && row.is_visible()
                    && row
                        .ancestor(adw::PreferencesGroup::static_type())
                        .is_some_and(|group| group.is_visible())
            })
        };
        for row in &ROWS {
            let title = row.title.replace("{phone}", "Pixel 9");
            if !titles.contains(&title) {
                // The GNOME rows exist only where the extension can.
                // (and the update controls where the build has no update service).
                assert!(
                    row.group == 0 || (row.group == 4 && crate::update::handle().is_none()),
                    "{title} is not on its page"
                );
                continue;
            }
            assert!(shows(&title, row.title), "the title finds {title}");
        }
        for (query, template) in SYNONYMS {
            // The update controls are not built without an update service.
            if !titles.contains(&template.replace("{phone}", "Pixel 9")) {
                assert!(
                    ["Check for updates", "Update channel"].contains(&template),
                    "{template}"
                );
                continue;
            }
            assert!(shows(query, template), "{query} finds {template}");
        }
        search.set_text("");
        search.emit_by_name::<()>("search-changed", &[]);
    });
}

/// On a big window Settings lists its pages beside the open one: choosing
/// one there opens it (Back still leads to the full list), and the list
/// marks the page that is open, whichever way it was opened. (Needs a
/// display.)
#[test]
fn the_side_list_opens_a_page_and_follows_the_open_one() {
    crate::test_display::run(|| {
        let (view, _daemon) = view_for_tests();
        let side = side_list(&view.root);
        let list = side
            .last_child()
            .and_downcast::<gtk::ListBox>()
            .expect("the pages");
        let row = |index: usize| {
            let mut child = list.first_child();
            while let Some(row) = child {
                if row.widget_name() == tag(index) {
                    return row.downcast::<gtk::ListBoxRow>().unwrap();
                }
                child = row.next_sibling();
            }
            panic!("no row for page {index}");
        };
        let shown = || {
            view.root
                .visible_page()
                .and_then(|page| page.tag())
                .unwrap_or_default()
        };
        list.select_row(Some(&row(1)));
        assert_eq!(shown(), tag(1));
        assert_eq!(
            list.selected_row().map(|r| r.widget_name().to_string()),
            Some(tag(1))
        );
        // Opened from the full list: the side list follows.
        view.root.pop();
        assert_eq!(shown(), "list");
        view.root.push_by_tag(&tag(3));
        assert_eq!(
            list.selected_row().map(|r| r.widget_name().to_string()),
            Some(tag(3))
        );
        // Back from a page opened in the side list leads to the full list.
        list.select_row(Some(&row(5)));
        assert_eq!(shown(), tag(5));
        view.root.pop();
        assert_eq!(shown(), "list");
        assert_eq!(
            list.selected_row().map(|r| r.widget_name().to_string()),
            Some("list".to_string()),
            "the Overview row is the one open"
        );
    });
}

/// The old ten-group contract (`git show 2260bdf:testdata/settings_rows.json`),
/// written out: each old group, the section it folded into, and its rows.
/// Every one of them is still on that section's page.
const OLD_CONTRACT: &[(&str, &str, &[&str])] = &[
    (
        "Connection",
        "This device",
        &[
            "Keep this computer awake while a device is connected",
            "Let the device keep this computer awake",
            "Start at login",
            "This computer's name",
            "Pair another device…",
        ],
    ),
    (
        "Notifications",
        "Sharing",
        &[
            "Show {phone}'s notifications here",
            "Command alerts",
            "Send this computer's notifications to the device",
            "Share Do Not Disturb with {phone}",
        ],
    ),
    (
        "Clipboard",
        "Sharing",
        &["Share this computer's clipboard with devices"],
    ),
    (
        "Calls",
        "Sharing",
        &[
            "Pause music during calls",
            "Show calls on this computer",
            "Show caller names on the lock screen",
            "Ring on this computer",
            "Name callers from {phone}'s contacts",
        ],
    ),
    (
        "Sound",
        "Sharing",
        &["Devices may hear this computer's microphone"],
    ),
    (
        "Control",
        "Screen and control",
        &[
            "Glide onto {phone}",
            "Let the device control mouse and keyboard",
        ],
    ),
    (
        "Files",
        "Sharing",
        &[
            "Bucket with {phone}",
            "Downloads folder",
            "Show Send to phone in the file manager",
            "Accept photos and screenshots from {phone}",
        ],
    ),
    (
        "Privacy & security",
        "Privacy and security",
        &[
            "Ask before terminal and screen access",
            "Terminal access",
            "Unlock with {phone} nearby",
            "Lock when I walk away with {phone}",
            "Unpair {phone}…",
        ],
    ),
    (
        "Appearance",
        "This device",
        &[
            "Style",
            "Tray icon",
            "GNOME extension",
            "Phone in the top bar",
        ],
    ),
    (
        "Advanced",
        "Advanced",
        &[
            "Connection history",
            "System check",
            "Crash reports",
            "About",
        ],
    ),
];

#[test]
fn every_row_of_the_old_ten_groups_is_on_its_new_section() {
    crate::test_display::run(|| {
        let (view, _daemon) = view_for_tests();
        let on_section = |name: &str| -> Vec<String> {
            let index = GROUPS.iter().position(|g| *g == name).unwrap();
            let mut titles = Vec::new();
            all_titles(view.pages[index].child().unwrap().upcast_ref(), &mut titles);
            titles
        };
        let mut seen = 0;
        for (old, new, rows) in OLD_CONTRACT {
            let shown = on_section(new);
            for row in *rows {
                seen += 1;
                let title = row.replace("{phone}", "Pixel 9");
                // The GNOME rows exist only where the extension can.
                if ["GNOME extension", "Phone in the top bar"].contains(row)
                    && !crate::shell_dbus::extension_possible()
                {
                    continue;
                }
                assert!(
                    shown.contains(&title),
                    "{row} (was in {old}) is not on {new}"
                );
            }
        }
        assert_eq!(seen, 35, "the old contract listed 35 rows");
    });
}

/// Every row of the search table is on the page of the section it says, and
/// Unpair is the last row of Privacy and security (its confirmation is the
/// row's own: `crate::window::confirm`, asked before `DaemonCommand::Unpair`).
#[test]
fn rows_are_in_their_section_and_unpair_is_last() {
    crate::test_display::run(|| {
        let (view, _daemon) = view_for_tests();
        for row in &ROWS {
            let title = row.title.replace("{phone}", "Pixel 9");
            let mut shown = Vec::new();
            all_titles(
                view.pages[row.group].child().unwrap().upcast_ref(),
                &mut shown,
            );
            let absent_ok = (row.group == 0 && !crate::shell_dbus::extension_possible())
                || (row.group == 4 && crate::update::handle().is_none());
            assert!(
                shown.contains(&title) || absent_ok,
                "{title} not on {}",
                GROUPS[row.group]
            );
        }
        let mut privacy = Vec::new();
        all_titles(view.pages[3].child().unwrap().upcast_ref(), &mut privacy);
        assert_eq!(privacy.last().map(String::as_str), Some("Unpair Pixel 9…"));
    });
}

/// Links from other pages land on the section that holds the setting: Home's
/// "Open Privacy and security", the terminals' notice, the glide and control
/// needs, Find anything, and the guide's buttons.
#[test]
fn deep_links_land_on_the_right_section() {
    use crate::window::guide;
    use crate::window::requirements::{CONTROL_PAGE, PRIVACY_PAGE};
    assert_eq!(GROUPS[PRIVACY_PAGE], "Privacy and security");
    assert_eq!(GROUPS[CONTROL_PAGE], "Screen and control");
    let target = |name: &str| match guide::settings(name) {
        crate::window::palette_model::Target::Settings(index) => index,
        _ => panic!("not a settings target"),
    };
    assert_eq!(target("This device"), 0);
    assert_eq!(target("Sharing"), 1);
    assert_eq!(target("Screen and control"), 2);
    assert_eq!(target("Privacy and security"), 3);
    assert_eq!(target("Updates"), 4);
    assert_eq!(target("Advanced"), 5);
    // The unpaired dialog's pages in Find anything: those with no phone.
    let alone: Vec<_> = crate::present::find::subpages(false)
        .iter()
        .map(|page| page.title)
        .collect();
    assert_eq!(
        alone,
        ["This device", "Privacy and security", "Updates", "Advanced"]
    );
    assert_eq!(crate::present::find::subpages(true).len(), 6);
    crate::test_display::run(|| {
        OPEN.with(|slot| slot.set(None));
        let (view, _daemon) = view_for_tests();
        show_privacy();
        let shown = || view.root.visible_page().and_then(|page| page.tag());
        assert_eq!(shown().as_deref(), Some("page-3"));
        show_group(CONTROL_PAGE);
        assert_eq!(shown().as_deref(), Some("page-2"));
        OPEN.with(|slot| slot.set(None));
    });
}

/// A switch is drawn in the accent, never the green a theme might give it
/// (the one token set: `@dl_accent`), in the page and in the dialog.
#[test]
fn settings_switches_use_the_accent_token() {
    let css = include_str!("../../wave-c.css");
    let rule = css
        .lines()
        .find(|line| line.starts_with("switch:checked {"))
        .expect("a rule for checked switches");
    assert!(rule.contains("background-color: @dl_accent;"), "{rule}");
    assert!(!rule.contains("green") && !rule.contains("@mint"), "{rule}");
}

/// The first section opens from the list like the others: it is not
/// already in the stack under the list (it was, as the first page added).
#[test]
fn the_first_section_opens_from_the_list() {
    crate::test_display::run(|| {
        OPEN.with(|slot| slot.set(None));
        let (view, _daemon) = view_for_tests();
        assert_eq!(view.root.navigation_stack().n_items(), 1, "the list alone");
        debug_open("0", "");
        assert_eq!(
            view.root
                .visible_page()
                .and_then(|page| page.tag())
                .as_deref(),
            Some("page-0")
        );
        assert_eq!(view.root.navigation_stack().n_items(), 2);
        OPEN.with(|slot| slot.set(None));
    });
}

fn pump(millis: u64) {
    let end = std::time::Instant::now() + std::time::Duration::from_millis(millis);
    while std::time::Instant::now() < end {
        glib::MainContext::default().iteration(false);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

#[test]
fn a_link_carries_its_section_and_part() {
    assert_eq!(
        (
            section_of(deep(1, "Clipboard")),
            part_of(deep(1, "Clipboard"))
        ),
        (1, Some(1))
    );
    assert_eq!(
        (section_of(deep(1, "Files")), part_of(deep(1, "Files"))),
        (1, Some(4))
    );
    assert_eq!((section_of(0), part_of(0)), (0, None));
    assert_eq!(section_of(3), 3);
    // The parts are the headings of the groups `groups()` builds.
    for (section, parts) in (0..GROUPS.len()).map(parts_of).enumerate() {
        if !parts.is_empty() {
            assert_eq!(deep(section, parts[0]) >> 8, 1);
        }
    }
}

/// A deep link that targets a part (Home's photos step, the clipboard and
/// notification rows of All actions) leaves that part's heading in view, not
/// the top of a 15-row Sharing page. (Needs a display.)
#[test]
fn a_link_to_a_part_leaves_its_heading_in_view() {
    crate::test_display::run(|| {
        OPEN.with(|slot| slot.set(None));
        let (view, _daemon) = view_for_tests();
        let scroller = gtk::ScrolledWindow::builder()
            .vexpand(true)
            .child(&view.root)
            .build();
        let window = gtk::Window::builder()
            .default_width(700)
            .default_height(420)
            .child(&scroller)
            .build();
        window.present();
        pump(300);
        for part in ["Files", "Clipboard", "Sound"] {
            show_group(deep(1, part));
            pump(700);
            let index = parts_of(1).iter().position(|p| *p == part).unwrap();
            let home = HOMES
                .with(|homes| {
                    homes
                        .borrow()
                        .iter()
                        .find(|(key, _)| *key == (1, index))
                        .and_then(|(_, home)| home.upgrade())
                })
                .unwrap();
            let bounds = home.compute_bounds(&scroller).expect("laid out");
            assert!(
                // Under the title, the line and the tabs (about 160 px, more
                // while a "to set up" line is on the page); in the 420 px window.
                bounds.y() >= -1.0 && bounds.y() < 400.0,
                "{part} heading is at y={} in the scroller",
                bounds.y()
            );
            // The parts are tabs now: the part asked for is the one shown, at
            // the top of the page (it needs no scrolling), and the rest are not.
            // (Its own flag: whether the page is on screen depends on the window.)
            assert!(home.get_visible(), "{part}: its tab is chosen");
            let others = parts_of(1).len() - 1;
            let hidden = HOMES.with(|homes| {
                homes
                    .borrow()
                    .iter()
                    .filter(|(key, _)| key.0 == 1 && key.1 != index)
                    .filter_map(|(_, home)| home.upgrade())
                    .filter(|home| !home.get_visible())
                    .count()
            });
            assert_eq!(hidden, others, "{part}: the other parts are not shown");
            // Back to the top for the next one.
            show_group(1);
            pump(300);
        }
        window.destroy();
        OPEN.with(|slot| slot.set(None));
    });
}

/// Setup is one line, with the steps behind "Show steps" (they are Home's
/// needs and not all about this device); the list row carries the count.
/// (Needs a display.)
#[test]
fn setup_is_one_line_until_the_steps_are_asked_for() {
    crate::test_display::run(|| {
        let (view, _daemon) = view_for_tests();
        fn named(widget: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
            if widget.widget_name() == name {
                return Some(widget.clone());
            }
            let mut child = widget.first_child();
            while let Some(next) = child {
                if let Some(found) = named(&next, name) {
                    return Some(found);
                }
                child = next.next_sibling();
            }
            None
        }
        fn button(widget: &gtk::Widget, label: &str) -> Option<gtk::Button> {
            if let Some(b) = widget.downcast_ref::<gtk::Button>() {
                if b.label().as_deref() == Some(label) {
                    return Some(b.clone());
                }
            }
            let mut child = widget.first_child();
            while let Some(next) = child {
                if let Some(found) = button(&next, label) {
                    return Some(found);
                }
                child = next.next_sibling();
            }
            None
        }
        let page = view.pages[0].child().unwrap();
        let info = crate::device_links::device_info::DeviceInfo::local(
            "parity-phone".into(),
            "Pixel 9".into(),
        );
        let device = DeviceView::from_info(&info, "192.168.1.9".into(), true);
        let pending = !crate::window::requirements::missing(
            &crate::window::requirements::Facts::now(Some(&device)),
        )
        .is_empty();
        let setup = named(&page, "settings-setup");
        assert_eq!(
            setup.is_some(),
            pending,
            "Setup only while something is pending"
        );
        let Some(setup) = setup else {
            return;
        };
        let show = button(&setup, "Show steps").expect("a Show steps button");
        let steps = show.parent().unwrap().next_sibling().unwrap();
        assert!(!steps.is_visible(), "the steps are folded");
        show.emit_clicked();
        assert!(steps.is_visible());
        assert_eq!(show.label().as_deref(), Some("Hide steps"));
        show.emit_clicked();
        assert!(!steps.is_visible());
    });
}

/// "Set password" is never silently off: two entries that differ say so
/// above the fields, once the second is typed in.
#[test]
fn the_session_password_dialog_says_when_the_two_differ() {
    use settings::password_problem;
    assert_eq!(
        password_problem("hunter22", "hunter2"),
        Some("The passwords don\u{2019}t match")
    );
    // Nothing typed in the second yet: nothing to say.
    assert_eq!(password_problem("hunter22", ""), None);
    assert_eq!(password_problem("hunter22", "hunter22"), None);
    assert_eq!(
        password_problem(&"a".repeat(257), "a"),
        Some("That password is too long")
    );
    assert_eq!(password_problem(&"a".repeat(256), &"a".repeat(256)), None);
}

/// Appearance's rows of choices (Style, Accent, Theme) wrap inside the height their row measured:
/// at the default window size the Style cards, the swatches and the Theme cards were drawn on top
/// of each other (found in a real session). Every child of every choice row is inside its row.
#[test]
fn appearance_choice_rows_are_as_tall_as_their_wrapped_choices() {
    use adw::subclass::prelude::ObjectSubclassIsExt;
    crate::test_display::run(|| {
        let resources = crate::load_resources().expect("the bundled resources");
        gio::resources_register(&resources);
        let app = adw::Application::builder()
            .application_id("derx06.desklink.com.test")
            .build();
        let window = super::super::DesklinkWindow::new(&app);
        let (daemon, _commands) = crate::device_links::daemon::DaemonHandle::detached();
        window.set_daemon(daemon);
        window.set_default_size(1100, 700);
        let phone = super::super::debug_fake_device("paired", "Pixel 9");
        let id = phone.id.clone();
        window.imp().fake_devices.borrow_mut().push(phone);
        window.select_device(&id);
        window.present();
        let context = glib::MainContext::default();
        let spin = || {
            for _ in 0..30 {
                while context.iteration(false) {}
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        };
        spin();
        assert!(window.show_page("settings"));
        spin();
        super::debug_open("0.2", "");
        spin();
        fn flows(widget: &gtk::Widget, found: &mut Vec<gtk::FlowBox>) {
            if let Some(flow) = widget.downcast_ref::<gtk::FlowBox>() {
                found.push(flow.clone());
            }
            let mut child = widget.first_child();
            while let Some(next) = child {
                flows(&next, found);
                child = next.next_sibling();
            }
        }
        let mut found = Vec::new();
        flows(window.upcast_ref(), &mut found);
        let found: Vec<_> = found.into_iter().filter(|flow| flow.is_mapped()).collect();
        assert!(!found.is_empty(), "Appearance shows rows of choices");
        for flow in found {
            let mut child = flow.first_child();
            while let Some(next) = child {
                if let Some(bounds) = next.compute_bounds(&flow) {
                    assert!(
                        bounds.y() + bounds.height() <= flow.height() as f32 + 1.0,
                        "a choice ({}) ends at {} below its row's {} (row {:?} {:?})",
                        next.type_().name(),
                        bounds.y() + bounds.height(),
                        flow.height(),
                        flow.css_classes(),
                        flow.widget_name()
                    );
                }
                child = next.next_sibling();
            }
        }
    });
}

/// Settings opens as a searchable dialog: a page per section, each with its
/// glyph, and the rows are the ones the inline page has.
#[test]
fn settings_dialog_has_a_page_per_section_and_search() {
    crate::test_display::run(|| {
        let info = crate::device_links::device_info::DeviceInfo::local(
            "parity-phone".into(),
            "Pixel 9".into(),
        );
        let device = DeviceView::from_info(&info, "192.168.1.9".into(), true);
        let (daemon, _commands) = DaemonHandle::detached();
        let (dialog, _, _) = build_dialog(&daemon, &device, false, false);
        assert!(dialog.is_search_enabled());
        let page = dialog.visible_page().expect("a first page");
        assert!(page.icon_name().is_some(), "{:?}", page.title());
        let mut titles = Vec::new();
        all_titles(page.upcast_ref(), &mut titles);
        assert!(titles.iter().any(|t| t == "Start at login"), "{titles:?}");
        // The no-result page speaks as the palette does, not the stock "No
        // Results Found": it says what was searched and offers a way out.
        dialog.present(Some(&adw::Window::new()));
        say_nothing_matches(&dialog);
        let entry = super::super::named_widgets(dialog.upcast_ref(), "")
            .into_iter()
            .find_map(|w| w.downcast::<gtk::SearchEntry>().ok())
            .expect("the dialog's search box");
        entry.set_text("zqx");
        entry.emit_by_name::<()>("search-changed", &[]);
        let empties: Vec<_> = super::super::named_widgets(dialog.upcast_ref(), "")
            .into_iter()
            .filter_map(|w| w.downcast::<adw::StatusPage>().ok())
            .collect();
        assert!(
            empties.iter().any(
                |empty| empty.title() == "Nothing matches \u{201c}zqx\u{201d}"
                    && empty.child().is_some()
            ),
            "{:?}",
            empties.iter().map(|e| e.title()).collect::<Vec<_>>()
        );
        // The unpair row has its icon tile like every other row.
        let unpair = super::super::named_widgets(dialog.upcast_ref(), "")
            .into_iter()
            .filter_map(|w| w.downcast::<adw::ActionRow>().ok())
            .find(|row| row.has_css_class("error"))
            .expect("the unpair row");
        assert!(
            super::super::named_widgets(unpair.upcast_ref(), "")
                .iter()
                .any(|w| w.has_css_class("dl-icon-square")),
            "an icon tile"
        );
    });
}

/// "Your devices" folds a list of devices: its button said "1 setting".
#[test]
fn a_fold_button_counts_what_is_in_it() {
    crate::test_display::run(|| {
        let said = |title: &str| {
            let group = groups::group(title);
            group.add(&adw::ActionRow::new());
            groups::fold(&group).unwrap();
            super::super::named_widgets(group.upcast_ref(), "")
                .iter()
                .filter_map(|widget| widget.downcast_ref::<gtk::Label>())
                .map(|label| label.label().to_string())
                .find(|label| label.starts_with('1'))
        };
        assert_eq!(said("Your devices").as_deref(), Some("1 device"));
        assert_eq!(said("Appearance").as_deref(), Some("1 setting"));
    });
}

/// A page opens calm: its first group shows its rows, the others sit behind
/// a header button, and typing in the search opens every one of them.
#[test]
fn settings_pages_open_with_one_group_and_search_opens_the_rest() {
    crate::test_display::run(|| {
        let info = crate::device_links::device_info::DeviceInfo::local(
            "fold-phone".into(),
            "Pixel 9".into(),
        );
        let device = DeviceView::from_info(&info, "192.168.1.9".into(), true);
        let (daemon, _commands) = DaemonHandle::detached();
        let (dialog, _, opens) = build_dialog(&daemon, &device, false, false);
        dialog.present(Some(&adw::Window::new()));
        open_all_on_search(&dialog, &opens);
        let widgets = super::super::named_widgets(dialog.upcast_ref(), "");
        let folds: Vec<_> = widgets
            .iter()
            .filter(|w| w.has_css_class("dl-fold"))
            .collect();
        // This device (Appearance, Desktop integration; Your devices when there are some) and Sharing (4).
        assert!(folds.len() >= 6, "{} fold buttons", folds.len());
        // An open group's chevron is turned (`.open`), and its rows are out.
        let open = || {
            let turned = folds.iter().filter(|w| w.has_css_class("open")).count();
            let out = super::super::named_widgets(dialog.upcast_ref(), "")
                .iter()
                .filter_map(|w| w.downcast_ref::<gtk::Revealer>())
                .filter(|slide| slide.child().is_some_and(|list| list.is::<gtk::ListBox>()))
                .filter(|slide| slide.reveals_child())
                .count();
            assert_eq!(turned, out);
            out
        };
        assert_eq!(open(), 0);
        let entry = widgets
            .iter()
            .find_map(|w| w.downcast_ref::<gtk::SearchEntry>())
            .expect("the search entry");
        entry.set_text("clip");
        // The entry says it after a pause; without a main loop, send it.
        entry.emit_by_name::<()>("search-changed", &[]);
        assert_eq!(open(), folds.len(), "search opens all");
    });
}

/// A link to one setting's part opens the dialog there, once.
#[test]
fn a_link_opens_the_settings_dialog_at_its_part() {
    crate::test_display::run(|| {
        let info = crate::device_links::device_info::DeviceInfo::local(
            "link-phone".into(),
            "Pixel 9".into(),
        );
        let device = DeviceView::from_info(&info, "192.168.1.9".into(), true);
        let (daemon, _commands) = DaemonHandle::detached();
        show_group(deep(1, "Sound"));
        let (dialog, pages, folds) = build_dialog(&daemon, &device, false, false);
        dialog.present(Some(&adw::Window::new()));
        go_to(&dialog, &pages, &folds);
        assert_eq!(dialog.visible_page_name().as_deref(), Some("page-1"));
        assert_eq!(unfolded(&pages[1]), ["Sound"]);
        // Opened by hand the next time: its first page.
        let (dialog, pages, folds) = build_dialog(&daemon, &device, false, false);
        dialog.present(Some(&adw::Window::new()));
        go_to(&dialog, &pages, &folds);
        assert_eq!(dialog.visible_page_name().as_deref(), Some("page-0"));
    });
}

#[test]
fn an_everyday_word_finds_the_setting_by_its_own_name() {
    assert_eq!(settings::meant("dark mode"), Some("Style"));
    assert_eq!(settings::meant("Startup"), Some("Start at login"));
    assert_eq!(settings::meant("zqx"), None);
    assert_eq!(settings::meant("a"), None);
}

/// Not a check: `DESKLINK_SHOT_DIR=… cargo test shot_settings -- --ignored`
/// saves the Settings dialog's pages as PNGs, dark and light.
#[test]
#[ignore]
fn shot_settings_dialog() {
    crate::test_display::run(|| {
        let Some(dir) = std::env::var_os("DESKLINK_SHOT_DIR").map(std::path::PathBuf::from) else {
            return;
        };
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
        gtk::style_context_add_provider_for_display(&display, &palette, 601);
        let info = crate::device_links::device_info::DeviceInfo::local(
            "shot-phone".into(),
            "Pixel 9".into(),
        );
        let device = DeviceView::from_info(&info, "192.168.1.9".into(), true);
        let (daemon, _commands) = DaemonHandle::detached();
        let pump = |ms: u64| {
            for _ in 0..ms / 10 {
                while glib::MainContext::default().iteration(false) {}
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        };
        for dark in [true, false] {
            adw::StyleManager::default().set_color_scheme(if dark {
                adw::ColorScheme::ForceDark
            } else {
                adw::ColorScheme::ForceLight
            });
            palette.load_from_string(&crate::window::ui_kit::tokens::css(dark, true, false));
            let parent = adw::Window::builder()
                .default_width(1100)
                .default_height(860)
                .build();
            parent.present();
            let (dialog, _, folds) = build_dialog(&daemon, &device, false, false);
            dialog.present(Some(&parent));
            say_nothing_matches(&dialog);
            open_all_on_search(&dialog, &folds);
            for page in [0, 1, 2] {
                dialog.set_visible_page_name(&format!("page-{page}"));
                pump(400);
                let shown = parent
                    .renderer()
                    .zip(Some(gtk::WidgetPaintable::new(Some(&parent))));
                if let Some((renderer, paintable)) = shown {
                    let snapshot = gtk::Snapshot::new();
                    paintable.snapshot(
                        &snapshot,
                        f64::from(parent.width()),
                        f64::from(parent.height()),
                    );
                    if let Some(node) = snapshot.to_node() {
                        let _ = renderer
                            .render_texture(node, None)
                            .save_to_png(dir.join(format!(
                                "settings-{page}-{}.png",
                                if dark { "dark" } else { "light" }
                            )));
                    }
                }
            }
            dialog.close();
            parent.close();
        }
    });
}

/// Asked for again while it is open, Settings is the same dialog, at the place
/// asked for; and when what it says changes its pages are drawn again with the
/// same page, open group and focus.
#[test]
fn the_open_settings_dialog_is_reused_and_kept_true() {
    crate::test_display::run(|| {
        let resources = crate::load_resources().expect("the bundled resources");
        gio::resources_register(&resources);
        let app = adw::Application::builder()
            .application_id("derx06.desklink.com.test")
            .build();
        let window = DesklinkWindow::new(&app);
        let (daemon, _commands) = DaemonHandle::detached();
        window.set_daemon(daemon.clone());
        let device = super::super::debug_verbs::debug_fake_device("paired", "Pixel 9");
        window.present();
        let pump = |ms: u64| {
            let context = glib::MainContext::default();
            for _ in 0..ms / 10 {
                while context.iteration(false) {}
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        };
        present_dialog(&window, &daemon, &device);
        pump(300);
        let first = window.visible_dialog().expect("the dialog");
        show_group(deep(1, "Sound"));
        present_dialog(&window, &daemon, &device);
        assert_eq!(window.visible_dialog().as_ref(), Some(&first), "one dialog");
        let dialog = first.downcast_ref::<adw::PreferencesDialog>().unwrap();
        assert_eq!(dialog.visible_page_name().as_deref(), Some("page-1"));
        pump(400);
        let page = dialog.visible_page().expect("its page");
        let switch = super::super::named_widgets(page.upcast_ref(), "")
            .into_iter()
            .find(|widget| widget.is::<gtk::Switch>() && widget.is_mapped())
            .expect("a switch on show");
        switch.grab_focus();
        let focused = || {
            let page = dialog.visible_page()?;
            super::super::widget_path(page.upcast_ref(), &gtk::prelude::RootExt::focus(&window)?)
        };
        let before = focused().expect("the switch has the focus");
        // Nothing changed: nothing is drawn.
        refresh_dialog(&window, &daemon, &device);
        assert_eq!(dialog.visible_page().as_ref(), Some(&page));
        // A question is open over it: not under the person's answer.
        window
            .imp()
            .approving
            .borrow_mut()
            .insert(device.id.clone());
        let question = adw::AlertDialog::new(Some("Sure?"), None);
        question.add_response("no", "No");
        question.present(Some(&page));
        pump(300);
        refresh_dialog(&window, &daemon, &device);
        assert_eq!(dialog.visible_page().as_ref(), Some(&page));
        question.force_close();
        pump(300);
        switch.grab_focus();
        refresh_dialog(&window, &daemon, &device);
        let drawn = dialog.visible_page().expect("its page");
        assert_ne!(drawn, page, "drawn again");
        assert_eq!(drawn.name().as_deref(), Some("page-1"));
        assert_eq!(unfolded(&drawn), ["Sound"]);
        pump(400);
        assert_eq!(focused(), Some(before));
        window.destroy();
    });
}
