use super::*;
use gtk::gio;

const KIT_CSS: &str = include_str!("../../ui-kit.css");
const GRESOURCE_XML: &str = include_str!("../../desklink.gresource.xml");

/// The icon names the resource file bundles as `desklink-*-symbolic`.
fn bundled_icons() -> Vec<String> {
    GRESOURCE_XML
        .lines()
        .filter_map(|line| {
            let alias = line.split("alias=\"icons/scalable/").nth(1)?;
            // The app's own icon (from data/), not one of the UI's symbolics.
            if alias.starts_with("apps/") {
                return None;
            }
            let file = alias.split('/').nth(1)?.split('"').next()?;
            Some(file.strip_suffix(".svg")?.to_string())
        })
        .collect()
}

/// Every `desklink-*-symbolic` literal in the sources under `dir`.
fn icon_literals(dir: &std::path::Path, found: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            icon_literals(&path, found);
        } else if path.extension().is_some_and(|ext| ext == "rs")
            // The tray writes its own icon theme to disk; its names are not bundled.
            && path.file_name().is_some_and(|name| name != "tray.rs")
        {
            let text = std::fs::read_to_string(&path).unwrap();
            let mut rest = text.as_str();
            while let Some(at) = rest.find("desklink-") {
                let word: String = rest[at..]
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
                    .collect();
                // The word must be a whole string literal, quotes on both sides.
                // (A file name such as "desklink-symbolic.svg" is not an icon name.)
                if word.ends_with("-symbolic")
                    && rest[..at].ends_with('"')
                    && rest[at + word.len()..].starts_with('"')
                {
                    found.push((word.clone(), path.display().to_string()));
                }
                rest = &rest[at + word.len().max(1)..];
            }
        }
    }
}

#[test]
fn every_design_icon_name_is_a_bundled_file() {
    let bundled = bundled_icons();
    assert!(bundled.len() > 100, "{} icons", bundled.len());
    for (design, file) in icons::DESIGN_NAMES {
        assert!(bundled.iter().any(|name| name == file), "{design}: {file}");
        assert!(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("src/icons")
                .join(format!("{file}.svg"))
                .is_file(),
            "{file}.svg"
        );
    }
    assert_eq!(
        icons::design_icon("bell"),
        Some("desklink-notifications-symbolic")
    );
    assert_eq!(icons::design_icon("nope"), None);
    // One design name per file name: no two names for one glyph.
    let mut names = std::collections::HashSet::new();
    for (design, _) in icons::DESIGN_NAMES {
        assert!(names.insert(*design), "{design} twice");
    }
}

#[test]
fn every_icon_literal_in_the_sources_is_in_the_bundle() {
    let bundled = bundled_icons();
    let mut found = Vec::new();
    icon_literals(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut found,
    );
    assert!(found.len() > 10, "{found:?}");
    for (name, file) in found {
        assert!(
            bundled.contains(&name),
            "{name} (in {file}) is not in the resource bundle"
        );
    }
}

#[test]
fn every_icon_file_is_registered_and_every_entry_has_a_file() {
    let bundled = bundled_icons();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/icons");
    for name in &bundled {
        assert!(
            dir.join(format!("{name}.svg")).is_file(),
            "{name}.svg is missing"
        );
    }
    for entry in std::fs::read_dir(&dir).unwrap().flatten() {
        let file = entry.file_name().to_string_lossy().to_string();
        // The full-colour glyph of the app (`apps/`), not a symbolic.
        if file == "desklink-mark.svg" {
            continue;
        }
        if let Some(name) = file.strip_suffix(".svg") {
            assert!(
                bundled.iter().any(|b| b == name),
                "{file} is not in desklink.gresource.xml"
            );
            let svg = std::fs::read_to_string(entry.path()).unwrap();
            assert!(svg.contains("<path") && !svg.contains("<style"), "{file}");
        }
    }
}

/// The compiled bundle really holds them (what GTK looks up).
#[test]
fn the_compiled_resources_hold_every_icon() {
    let resources = crate::load_resources().expect("the bundled resources");
    for name in bundled_icons() {
        let path = format!("/derx06/desklink/com/icons/scalable/actions/{name}.svg");
        let found = resources.lookup_data(&path, gio::ResourceLookupFlags::NONE);
        let found = found.or_else(|_| {
            resources.lookup_data(
                &path.replace("/actions/", "/devices/"),
                gio::ResourceLookupFlags::NONE,
            )
        });
        assert!(found.is_ok(), "{name} is not in the compiled resources");
    }
    assert!(
        resources
            .lookup_data(
                "/derx06/desklink/com/icons/scalable/apps/derx06.desklink.com.svg",
                gio::ResourceLookupFlags::NONE
            )
            .is_ok(),
        "the app icon, for a binary that is not installed"
    );
    assert!(
        resources
            .lookup_data(
                "/derx06/desklink/com/icons/scalable/apps/desklink-mark.svg",
                gio::ResourceLookupFlags::NONE
            )
            .is_ok(),
        "the glyph-only mark drawn in the app"
    );
    assert!(resources
        .lookup_data(
            "/derx06/desklink/com/ui-kit.css",
            gio::ResourceLookupFlags::NONE
        )
        .is_ok());
}

#[test]
fn buttons_tiles_pills_and_tones_map_to_their_classes() {
    assert_eq!(ButtonKind::Primary.classes(), &["dl-btn", "dl-btn-primary"]);
    assert_eq!(
        ButtonKind::DangerSolid.classes(),
        &["dl-btn", "dl-btn-danger", "solid"]
    );
    assert_eq!(TileKind::Primary.classes(), &["dl-tile", "primary"]);
    assert_eq!(TileKind::On.classes(), &["dl-tile", "on"]);
    assert_eq!(pill_classes(Status::Live), ["dl-pill", "live"]);
    assert_eq!(Tone::Warn.classes(), &["dl-icon-square", "warn"]);
    // One class per state, no two the same.
    let mut seen = std::collections::HashSet::new();
    for status in Status::ALL {
        assert!(seen.insert(status.class()));
    }
}

#[test]
fn progress_text_is_a_clamped_whole_percent() {
    assert_eq!(percent_text(0.0), "0%");
    assert_eq!(percent_text(0.424), "42%");
    assert_eq!(percent_text(0.426), "43%");
    assert_eq!(percent_text(7.0), "100%");
    assert_eq!(percent_text(-1.0), "0%");
}

fn without_comments(css: &str) -> String {
    let mut plain = String::new();
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        plain.push_str(&rest[..start]);
        rest = &rest[start + 2..];
        rest = &rest[rest.find("*/").expect("closed comment") + 2..];
    }
    plain.push_str(rest);
    plain
}

/// The stylesheet's rules, comments stripped: (selectors, declarations).
fn rules(css: &str) -> Vec<(String, String)> {
    without_comments(css)
        .split('}')
        .filter_map(|block| {
            let (selectors, body) = block.split_once('{')?;
            Some((selectors.trim().to_string(), body.trim().to_string()))
        })
        .collect()
}

fn declarations(body: &str) -> Vec<(&str, &str)> {
    body.split(';')
        .filter_map(|d| d.split_once(':'))
        .map(|(k, v)| (k.trim(), v.trim()))
        .collect()
}

#[test]
fn the_stylesheet_has_no_colour_literals() {
    for (selectors, body) in rules(KIT_CSS) {
        for (property, value) in declarations(&body) {
            let what = format!("{selectors} {{ {property}: {value} }}");
            assert!(!value.contains('#'), "a hex colour: {what}");
            assert!(!value.contains("rgb"), "an rgb colour: {what}");
            for word in ["white", "black"] {
                assert!(
                    !value.split(|c: char| !c.is_alphabetic()).any(|w| w == word),
                    "{what}"
                );
            }
            if property == "border-radius" {
                for part in value.split_whitespace() {
                    let px: i32 = part.trim_end_matches("px").parse().unwrap();
                    assert!(
                        RADII.contains(&px) || px == 1 || px == 2 || px == 0,
                        "{what}"
                    );
                }
            }
            if property == "padding" || property == "margin" {
                for part in value.split_whitespace() {
                    let px: i32 = part.trim_end_matches("px").parse().unwrap();
                    // 20 is the buttons' side padding (UI-REDESIGN 2.8.1).
                    assert!(px == 0 || px == 20 || SPACING.contains(&px), "{what}");
                }
            }
        }
    }
}

#[test]
fn clickable_things_are_at_least_40_px() {
    let clickable = [
        ".dl-btn",
        ".dl-icon-btn",
        ".dl-chip",
        ".dl-segment",
        ".dl-tile",
        ".dl-quick",
        ".dl-row",
    ];
    let mut checked = Vec::new();
    for (selectors, body) in rules(KIT_CSS) {
        if !clickable.contains(&selectors.as_str()) {
            continue;
        }
        let min = declarations(&body)
            .into_iter()
            .find(|(property, _)| *property == "min-height")
            .unwrap_or_else(|| panic!("{selectors} has no min-height"))
            .1
            .trim_end_matches("px")
            .parse::<i32>()
            .unwrap();
        assert!(min >= MIN_HIT, "{selectors}: {min}");
        checked.push(selectors);
    }
    assert_eq!(checked.len(), clickable.len(), "{checked:?}");
}

#[test]
fn every_token_the_stylesheet_names_exists() {
    let mut used = std::collections::HashSet::new();
    let plain = without_comments(KIT_CSS);
    let mut rest = plain.as_str();
    while let Some(at) = rest.find("@dl_") {
        let name: String = rest[at + 1..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        used.insert(name);
        rest = &rest[at + 4..];
    }
    assert!(used.len() > 20);
    for name in used {
        assert!(
            tokens::value(&name, false, false).is_some(),
            "{name} is not a token"
        );
    }
}

fn rust_sources(dir: &std::path::Path, each: &mut dyn FnMut(&std::path::Path, &str)) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_sources(&path, each);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            each(&path, &std::fs::read_to_string(&path).unwrap());
        }
    }
}

/// A stylesheet's text from the compiled resources, as GTK loads it.
fn stylesheet(name: &str) -> String {
    let resources = crate::load_resources().expect("the bundled resources");
    let data = resources
        .lookup_data(
            &format!("/derx06/desklink/com/{name}"),
            gio::ResourceLookupFlags::NONE,
        )
        .unwrap_or_else(|_| panic!("{name} is not in the gresource"));
    String::from_utf8(data.to_vec()).unwrap()
}

/// The load order is one documented list, the gresource holds every sheet in
/// that order, and nothing loads a stylesheet on its own.
#[test]
fn the_stylesheets_load_in_one_documented_order_from_the_gresource() {
    let in_xml: Vec<&str> = GRESOURCE_XML
        .lines()
        .filter_map(|line| {
            let name = line
                .trim()
                .strip_prefix("<file>")?
                .strip_suffix("</file>")?;
            name.ends_with(".css").then_some(name)
        })
        .collect();
    assert_eq!(in_xml, crate::application::STYLESHEETS);
    // style.css first: libadwaita loads it itself, the rest follow it.
    assert_eq!(crate::application::STYLESHEETS[0], "style.css");
    for name in crate::application::STYLESHEETS {
        assert!(!stylesheet(name).is_empty(), "{name}");
    }
    let mut stray = Vec::new();
    rust_sources(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut |path, text| {
            if !crate::source_scan::is_test_file(path)
                && crate::source_scan::production(text).lines().any(|line| {
                    line.contains("include_str!")
                        && crate::application::STYLESHEETS
                            .iter()
                            .any(|name| line.contains(&format!("{name}\")")))
                })
            {
                stray.push(path.display().to_string());
            }
        },
    );
    assert!(
        stray.is_empty(),
        "stylesheets loaded outside the gresource: {stray:?}"
    );
}

#[test]
fn every_app_stylesheet_parses_without_errors() {
    crate::test_display::run(|| {
        for name in crate::application::STYLESHEETS {
            let css = stylesheet(name);
            let provider = gtk::CssProvider::new();
            let errors = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
            let sink = errors.clone();
            provider.connect_parsing_error(move |_, section, error| {
                sink.borrow_mut().push(format!("{section:?}: {error}"));
            });
            let modern = crate::application::modern_css();
            provider.load_from_string(&format!("{}{css}", tokens::css(false, modern, false)));
            assert!(errors.borrow().is_empty(), "{name}: {:?}", errors.borrow());
        }
    });
}

/// Every `@name` a stylesheet reads is a token, an alias of one or a
/// libadwaita name (which libadwaita itself defines).
#[test]
fn every_colour_name_any_stylesheet_reads_resolves() {
    const LIBADWAITA: &[&str] = &[
        "borders",
        "theme_fg_color",
        "theme_bg_color",
        "theme_selected_bg_color",
        "theme_selected_fg_color",
        "insensitive_fg_color",
        "unfocused_borders",
    ];
    for name in crate::application::STYLESHEETS {
        let css = stylesheet(name);
        let plain = without_comments(&css);
        assert!(
            !plain.contains("@define-color"),
            "{name} defines a colour: tokens.rs is the one place"
        );
        let mut rest = plain.as_str();
        while let Some(at) = rest.find('@') {
            rest = &rest[at + 1..];
            let word: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if word.is_empty() || matches!(word.as_str(), "define" | "keyframes" | "media") {
                continue;
            }
            assert!(
                tokens::resolve(&word, false, false).is_some()
                    || LIBADWAITA.contains(&word.as_str()),
                "{name} reads @{word}, which no token or alias defines"
            );
        }
    }
}

#[test]
fn the_stylesheet_and_the_tokens_parse_without_errors_in_every_style() {
    crate::test_display::run(|| {
        for (dark, contrast) in [(false, false), (true, false), (false, true), (true, true)] {
            // Custom properties only where this GTK parses them, as at run time.
            for modern in [false, crate::application::modern_css()] {
                let provider = gtk::CssProvider::new();
                let errors = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
                let sink = errors.clone();
                provider.connect_parsing_error(move |_, section, error| {
                    sink.borrow_mut().push(format!("{section:?}: {error}"));
                });
                provider
                    .load_from_string(&format!("{}{KIT_CSS}", tokens::css(dark, modern, contrast)));
                assert!(
                    errors.borrow().is_empty(),
                    "dark={dark} hc={contrast}: {:?}",
                    errors.borrow()
                );
            }
        }
    });
}

fn with_kit(body: impl FnOnce() + Send + 'static) {
    crate::test_display::run(move || {
        let resources = crate::load_resources().expect("the bundled resources");
        gio::resources_register(&resources);
        body();
    });
}

#[test]
fn the_builders_carry_their_classes_names_and_sizes() {
    with_kit(|| {
        let save = button(ButtonKind::Primary, "Save", None);
        assert!(save.has_css_class("dl-btn") && save.has_css_class("dl-btn-primary"));
        assert_eq!(save.label().as_deref(), Some("Save"));

        let with_icon = button(
            ButtonKind::Tonal,
            "Send",
            Some("desklink-upload-file-symbolic"),
        );
        assert!(with_icon.child().is_some(), "icon and label in a box");

        let more = icon_button("desklink-more-vert-symbolic", "More");
        assert_eq!(more.tooltip_text().as_deref(), Some("More"));
        assert!(more.has_css_class("dl-icon-btn"));

        let chosen = chip("Notes", None, true);
        assert!(chosen.is_active() && chosen.has_css_class("dl-chip"));
        assert!(chosen
            .child()
            .is_some_and(|face| face.has_css_class("dl-chip-face")));

        let primary = tile(
            "desklink-folder-symbolic",
            "Files",
            Some("Open"),
            TileKind::Primary,
        );
        assert!(primary.has_css_class("primary"));

        let heading = section_header("Today");
        assert!(heading.has_css_class("dl-section"));
        assert_eq!(heading.accessible_role(), gtk::AccessibleRole::Heading);

        let panel = card(Some("Recent"));
        assert!(panel.has_css_class("dl-card") && panel.has_css_class("dl-card-new"));
        assert_eq!(panel.observe_children().n_items(), 1, "the title");

        let square = icon_square("desklink-folder-symbolic", Tone::Accent);
        assert!(square.has_css_class("accent"));

        let row = list_row(
            "desklink-folder-symbolic",
            Tone::Neutral,
            "A & B",
            Some("x < y"),
        );
        assert!(row.has_css_class("dl-row"));
        assert_eq!(row_group(&[row]).observe_children().n_items(), 1);

        let note = toast("Sent");
        assert_eq!(note.title().as_deref(), Some("Sent"));
        assert_eq!(note.timeout(), 4);
        assert!(!note.uses_markup());
    });
}

#[test]
fn a_pill_follows_its_state_and_a_segmented_control_its_choice() {
    with_kit(|| {
        let pill = status_pill(Status::Idle, "Connecting…");
        assert!(pill.has_css_class("idle") && pill.has_css_class("dl-pill"));
        update_pill(&pill, Status::Err, "Can't reach");
        assert!(pill.has_css_class("err") && !pill.has_css_class("idle"));
        let label = pill.last_child().and_downcast::<gtk::Label>().unwrap();
        assert_eq!(label.text(), "Can't reach");
        assert_eq!(pill.observe_children().n_items(), 2, "one dot, one word");
        assert!(pill.first_child().unwrap().has_css_class("dl-dot"));

        let chosen = std::rc::Rc::new(std::cell::Cell::new(None));
        let sink = chosen.clone();
        let track = segmented(&["A", "B", "C"], 0, move |i| sink.set(Some(i)));
        assert_eq!(chosen.get(), None, "the initial choice is not a change");
        let second = track
            .first_child()
            .and_then(|first| first.next_sibling())
            .and_downcast::<gtk::ToggleButton>()
            .unwrap();
        second.set_active(true);
        assert_eq!(chosen.get(), Some(1));
        let first = track
            .first_child()
            .and_downcast::<gtk::ToggleButton>()
            .unwrap();
        assert!(!first.is_active(), "one at a time");
    });
}

#[test]
fn progress_goes_green_at_the_end_and_the_sheet_builds() {
    with_kit(|| {
        let bar = progress(0.5);
        assert!(!bar.has_css_class("done") && (bar.fraction() - 0.5).abs() < 1e-9);
        set_progress(&bar, 2.0);
        assert!(bar.has_css_class("done") && (bar.fraction() - 1.0).abs() < 1e-9);
        let sheet = sheet::sheet();
        assert!(sheet.child().is_some());
    });
}

#[test]
fn a_banner_has_a_kind_a_role_and_words_for_screen_readers() {
    use banner::{banner, empty_state, live_banner, spoken, BannerKind};
    let mut seen = std::collections::HashSet::new();
    for kind in BannerKind::ALL {
        assert!(seen.insert(kind.class()), "one class per kind");
    }
    assert_eq!(BannerKind::Error.role(), gtk::AccessibleRole::Alert);
    assert_eq!(BannerKind::Info.role(), gtk::AccessibleRole::Status);
    assert_eq!(spoken("Can't reach Pixel 9", None), "Can't reach Pixel 9");
    assert_eq!(spoken("A", Some("b")), "A. b");
    assert_eq!(spoken("A", Some("")), "A");
    with_kit(|| {
        let one = banner(
            BannerKind::Warn,
            "desklink-warning-symbolic",
            "Pixel 9 wants to pair",
            Some("Check the code."),
        );
        assert!(one.root.has_css_class("dl-banner") && one.root.has_css_class("warn"));
        assert_eq!(one.root.widget_name(), "responsive", "stacks when narrow");
        one.set_text("Done", None);
        assert_eq!(one.title.label(), "Done");
        assert!(!one.detail.is_visible());

        // A live banner always has its End.
        let ended = std::rc::Rc::new(std::cell::Cell::new(false));
        let sink = ended.clone();
        let live = live_banner(
            "desklink-mobile-screen-share-symbolic",
            "Pixel 9 is using this computer",
            None,
            "End",
            move |_| sink.set(true),
        );
        let end = live
            .actions
            .first_child()
            .and_downcast::<gtk::Button>()
            .expect("an End button");
        assert_eq!(end.label().as_deref(), Some("End"));
        end.emit_clicked();
        assert!(ended.get());

        let empty = empty_state("desklink-folder-symbolic", "No files yet", "Send some.");
        assert!(empty.root.has_css_class("dl-empty"));
        // The circle and the (clamped) words; a caller adds at most one button.
        assert_eq!(empty.root.observe_children().n_items(), 2);
        assert_eq!(empty.title.label(), "No files yet");
        assert_eq!(empty.body.label(), "Send some.");
    });
}

/// The words both apps use for the same thing (the phone pins the same list in
/// `GlossaryTest`): "Try again", "Touchpad", "computer", "Show phone screen".
/// A word on the left may not appear in any string the desk shows.
const OFF_GLOSSARY: &[(&str, &str)] = &[
    ("Retry", "Try again"),
    ("Trackpad", "Touchpad"),
    ("PC", "computer"),
    ("Show Phone Screen", "Show phone screen"),
    ("Desk sound", "Computer sound"),
    ("Lock desk", "Lock computer"),
    ("Ring desk", "Ring computer"),
    ("Turn Off", "Turn off"),
    ("Handoff", "Hand off"),
    ("Hand-off", "Hand off"),
];

/// `word` in `text` with no letter or digit on either side.
fn has_word(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + word.len()..].chars().next();
        !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
    })
}

/// The string literals on each line of the non-test part of `path`, a file or every source under a directory.
fn literals(path: &std::path::Path, found: &mut Vec<(String, String)>) {
    if path.is_dir() {
        for entry in std::fs::read_dir(path).unwrap().flatten() {
            literals(&entry.path(), found);
        }
    } else if path.extension().is_some_and(|ext| ext == "rs")
        && !crate::source_scan::is_test_file(path)
    {
        let text = std::fs::read_to_string(path).unwrap();
        let code = crate::source_scan::production(&text);
        for line in code
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
        {
            for literal in line.split('"').skip(1).step_by(2) {
                found.push((path.display().to_string(), literal.to_string()));
            }
        }
    }
}

/// The literal scan reads past a `#[cfg(test)] mod tests;` declaration and
/// leaves test items out.
#[test]
fn the_literal_scan_reads_past_a_test_module_declaration() {
    let dir = std::env::temp_dir().join(format!("desklink-scan-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("page.rs"), crate::source_scan::SPLIT_FIXTURE).unwrap();
    let mut found = Vec::new();
    literals(&dir, &mut found);
    let _ = std::fs::remove_dir_all(&dir);
    let texts: Vec<&str> = found.iter().map(|(_, text)| text.as_str()).collect();
    assert!(texts.contains(&"Open the WebRTC page"), "{texts:?}");
    assert!(texts.contains(&"Turn on the relay"), "{texts:?}");
    assert!(!texts.contains(&"test-only words"), "{texts:?}");
}

#[test]
fn the_words_follow_the_glossary() {
    assert!(has_word("Lock desk now", "Lock desk") && !has_word("Retrying", "Retry"));
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = Vec::new();
    for part in [
        "window",
        "platform",
        "present/messages",
        "application",
        "tray.rs",
    ] {
        literals(&src.join(part), &mut found);
    }
    let off: Vec<String> = found
        .iter()
        .flat_map(|(file, text)| {
            OFF_GLOSSARY
                .iter()
                .filter(|(word, _)| has_word(text, word))
                .map(move |(word, say)| format!("{file}: {text:?} says {word:?}, say {say:?}"))
        })
        .collect();
    assert!(off.is_empty(), "{off:#?}");
}

/// The machinery's words stay out of every page, not just the first run and the
/// guide (`onboarding::assert_plain`). `present/words.rs` matches error texts it is given
/// (`mod.rs` stays left out too, as before the split) and `platform/` names
/// packages to install, so they are left out.
#[test]
fn no_page_names_the_machinery() {
    const JARGON: &[&str] = &[
        "WebRTC",
        "peer",
        "handover",
        "mDNS",
        "TLS",
        "daemon",
        "packet",
        "plugin",
        "codec",
        "protocol",
        "GStreamer",
        "LAN",
        "certificate",
        "successfully",
        "Please",
        "relay",
        "Relay",
        "TURN",
    ];
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = Vec::new();
    for part in ["window", "present/messages", "tray.rs"] {
        literals(&src.join(part), &mut found);
    }
    // Shown only when the relay is built in (`RELAY_ENABLED`): there "relay"
    // is the feature's own name. Found when the scan stopped ending at the
    // first `#[cfg(test)]`.
    const RELAY_BUILD_ONLY: [&str; 3] = [
        "relay internet history logs checks away",
        ", never through the relay",
        "no relay server built in",
    ];
    let off: Vec<String> = found
        .iter()
        .filter(|(file, text)| {
            !file.ends_with("window/mod.rs")
                && !file.ends_with("present/words.rs")
                && text.contains(' ')
        })
        .filter(|(_, text)| !RELAY_BUILD_ONLY.contains(&text.as_str()))
        .filter(|(_, text)| JARGON.iter().any(|word| has_word(text, word)))
        .map(|(file, text)| format!("{file}: {text:?}"))
        .collect();
    assert!(off.is_empty(), "{off:#?}");
}

/// The empty state is built in one place: pages use the kit's, they do not
/// redraw the 72 px circle.
#[test]
fn the_empty_state_has_one_builder() {
    let mut empties = Vec::new();
    rust_sources(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut |path, text| {
            let production = crate::source_scan::production(text);
            if !crate::source_scan::is_test_file(path)
                && (production.contains("\"dl-empty-circle\"")
                    || production.contains("files-empty"))
            {
                empties.push(path.display().to_string());
            }
        },
    );
    assert!(
        empties.len() == 1 && empties[0].ends_with("ui_kit/banner.rs"),
        "{empties:?}"
    );
}

/// Every page's empty, offline or error state uses the shared illustrated
/// builder: a call of the plain glyph builder (`empty_state("desklink-…"`) is
/// allowed only on the viewer's dark stage, where the picture's light/dark
/// tokens would not match.
#[test]
fn every_empty_state_is_illustrated() {
    let mut plain = Vec::new();
    rust_sources(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut |path, text| {
            let production = crate::source_scan::production(text);
            let file = path.display().to_string();
            if crate::source_scan::is_test_file(path)
                || file.contains("ui_kit/")
                || file.ends_with("window/viewer.rs")
                || file.ends_with("window/pdf_view.rs")
            {
                return;
            }
            let squeezed: String = production.split_whitespace().collect();
            if squeezed.contains("empty_state(\"") {
                plain.push(file);
            }
        },
    );
    assert!(plain.is_empty(), "{plain:?}");
}

/// Each kind builds at both sizes: a decorative picture, then the words; the
/// picture is hidden from assistive technology.
#[test]
fn each_illustrated_empty_state_builds_at_both_sizes() {
    use super::banner::{empty_state_sized, EmptySize};
    use super::empty_scenes::EmptyKind;
    crate::test_display::run(|| {
        for kind in EmptyKind::ALL {
            for size in [EmptySize::Compact, EmptySize::Hero] {
                let state = empty_state_sized(kind, size, "Title", "Body");
                assert_eq!(state.root.observe_children().n_items(), 2, "{kind:?}");
                let art = state.root.first_child().expect("a picture");
                assert_eq!(art.accessible_role(), gtk::AccessibleRole::Presentation);
                assert_eq!(art.height_request(), -1);
                assert_eq!(state.title.label(), "Title");
            }
        }
    });
}

#[test]
fn the_scales_are_the_designs() {
    // 12 (tiles) and 22 (the inset content panel) came with the approved
    // desktop prototype (home-proposal-approved / desklink-proto-approved).
    // 18 is the Home widgets' and the device card's (the bento design).
    assert_eq!(RADII_V2, [8, 12, 16, 24]);
    assert_eq!(WEIGHTS, [400, 500, 600]);
    assert_eq!(FONT_PX, [11.2, 12.0, 13.0, 14.0, 20.0, 28.0, 44.0, 56.0]);
    // The kit's buttons are pills (the owner asked for rounder buttons and
    // switches), tiles and banners 10, cards 14.
    let css = without_comments(KIT_CSS);
    for (selector, radius) in [(".dl-btn {", 999), (".dl-tile {", 12), (".dl-banner {", 12)] {
        let rule = &css[css.find(selector).unwrap()..];
        let rule = &rule[..rule.find('}').unwrap()];
        assert!(
            rule.contains(&format!("border-radius: {radius}px")),
            "{selector}"
        );
    }
}

#[test]
fn the_header_quick_action_and_device_band_skeletons() {
    with_kit(|| {
        let more = icon_button("desklink-more-vert-symbolic", "More");
        let bar = header_bar("Files", &[more.clone().upcast()]);
        assert!(bar.has_css_class("dl-header"));
        let title = bar.first_child().and_downcast::<gtk::Label>().unwrap();
        assert_eq!(title.label(), "Files");
        assert!(title.has_css_class("dl-header-title"));
        assert_eq!(bar.last_child().as_ref(), Some(more.upcast_ref()));

        let quick = quick_action("desklink-content-paste-symbolic", "Paste");
        assert!(quick.has_css_class("dl-quick"));
        assert_eq!(quick.accessible_role(), gtk::AccessibleRole::Button);

        let band = device_band(
            "desklink-device-phone-symbolic",
            "Pixel 9",
            Status::Ok,
            "Connected",
            "Battery 80%",
        );
        assert!(band.root.has_css_class("dl-band"));
        assert_eq!(band.name.label(), "Pixel 9");
        assert!(band.pill.has_css_class("ok"));
        assert!(band.detail.is_visible());
        let none = device_band(
            "desklink-device-phone-symbolic",
            "Pixel 9",
            Status::Idle,
            "Searching",
            "",
        );
        assert!(!none.detail.is_visible());
        band.actions.append(&quick);
        assert!(quick.parent().is_some());
    });
}

/// Every suggested response (the dialogs' main button) is the app's accent
/// with its own on-accent text, not libadwaita's system accent: one rule
/// covers them all, and the token pair keeps 4.5:1 in every style.
#[test]
fn every_suggested_action_is_the_accent_token() {
    let css = include_str!("../../style.css");
    let start = css
        .find("button.suggested-action, button.suggested {")
        .expect("one rule for suggested responses");
    let rule = &css[start..css[start..].find('}').map(|end| start + end).unwrap()];
    assert!(rule.contains("background-color: @dl_accent;"), "{rule}");
    assert!(rule.contains("color: @dl_on_accent;"), "{rule}");
    assert!(
        !rule.contains("accent_bg_color") && !rule.contains("@mint"),
        "{rule}"
    );
    assert!(
        !css.contains("suggested-action { background-color: @accent_bg_color"),
        "no second, system-accent rule"
    );
}

/// Every destructive response (Unpair, Remove, End session) is the solid error
/// fill with its on-error text, in light, dark and high contrast alike (the
/// token pair is 4.5:1 in each), not libadwaita's tint.
#[test]
fn every_destructive_response_is_the_error_fill_token() {
    let css = include_str!("../../style.css");
    let start = css
        .find("button.destructive-action, button.destructive {")
        .expect("one rule for destructive responses");
    let rule = &css[start..css[start..].find('}').map(|end| start + end).unwrap()];
    assert!(rule.contains("background-color: @dl_error_fill;"), "{rule}");
    assert!(rule.contains("color: @dl_on_error;"), "{rule}");
}

/// The pages' stylesheets take every colour from the theme tokens (so the
/// accent, the background theme and light or dark reach them): no hex or
/// rgb() literal and no named hue, outside comments. White and black are
/// neutral overlays and stay allowed.
#[test]
fn the_page_stylesheets_have_no_raw_colours() {
    for (name, css) in [
        ("files-ui.css", include_str!("../../files-ui.css")),
        ("wave-c.css", include_str!("../../wave-c.css")),
        ("home.css", include_str!("../../home.css")),
        ("audit-c.css", include_str!("../../audit-c.css")),
    ] {
        let mut in_comment = false;
        for (number, line) in css.lines().enumerate() {
            let mut code = String::new();
            let mut rest = line;
            while !rest.is_empty() {
                if in_comment {
                    match rest.find("*/") {
                        Some(end) => {
                            in_comment = false;
                            rest = &rest[end + 2..];
                        }
                        None => rest = "",
                    }
                } else {
                    match rest.find("/*") {
                        Some(start) => {
                            code.push_str(&rest[..start]);
                            in_comment = true;
                            rest = &rest[start + 2..];
                        }
                        None => {
                            code.push_str(rest);
                            rest = "";
                        }
                    }
                }
            }
            let hex = code.match_indices('#').any(|(at, _)| {
                code[at + 1..]
                    .chars()
                    .take_while(char::is_ascii_hexdigit)
                    .count()
                    >= 3
            });
            let hue = [
                "amber", "yellow", "orange", "green", "blue", "purple", "pink", "red",
            ]
            .iter()
            .any(|hue| {
                code.split(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_' && c != '@')
                    .any(|word| word == *hue)
            });
            assert!(
                !hex && !code.contains("rgb(") && !code.contains("rgba(") && !hue,
                "{name}:{}: a raw colour in `{}`; use a @dl_ token",
                number + 1,
                code.trim()
            );
        }
    }
}

/// Every stylesheet's font sizes, weights and letter-spacing sit on the type
/// scale at the top of `ui-kit.css` (plus `FONT_EXCEPTIONS_EM`).
#[test]
fn every_stylesheet_stays_on_the_type_scale() {
    let sheets = [
        ("style.css", include_str!("../../style.css")),
        ("ui-kit.css", KIT_CSS),
        ("wave-c.css", include_str!("../../wave-c.css")),
        ("files-ui.css", include_str!("../../files-ui.css")),
        ("home.css", include_str!("../../home.css")),
    ];
    for (name, css) in sheets {
        for (selectors, body) in rules(css) {
            for (property, value) in declarations(&body) {
                let what = format!("{name}: {selectors} {{ {property}: {value} }}");
                match property {
                    "font-size" => {
                        if value == "0" {
                            continue;
                        }
                        let em: f64 = value
                            .strip_suffix("em")
                            .unwrap_or_else(|| panic!("font sizes are em: {what}"))
                            .parse()
                            .unwrap();
                        let px = em * BASE_FONT_PX;
                        assert!(
                            FONT_EXCEPTIONS_EM.contains(&em)
                                || FONT_PX.iter().any(|size| (size - px).abs() <= 0.25),
                            "a size off the type scale: {what}"
                        );
                    }
                    "font-weight" => assert!(
                        WEIGHTS.iter().any(|w| w.to_string() == value),
                        "a weight off the scale: {what}"
                    ),
                    "letter-spacing" => assert!(
                        value == "0.08em" || (value.starts_with('-') && value.ends_with("em")),
                        "file types and the pairing code are 0.08em, tight titles negative em: {what}"
                    ),
                    _ => {}
                }
            }
        }
    }
}

/// No window has square corners: a rule on a `window` that sets `border-radius: 0`
/// is only for the states where the system draws it square (maximised, full
/// screen, tiled) or the collapsed panel.
#[test]
fn no_window_is_given_square_corners() {
    let sheets = [
        ("style.css", include_str!("../../style.css")),
        ("ui-kit.css", KIT_CSS),
        ("wave-c.css", include_str!("../../wave-c.css")),
        ("files-ui.css", include_str!("../../files-ui.css")),
        ("home.css", include_str!("../../home.css")),
    ];
    for (name, css) in sheets {
        for (selectors, body) in rules(css) {
            let square = declarations(&body)
                .into_iter()
                .any(|(property, value)| property == "border-radius" && value == "0");
            let window = selectors
                .split(',')
                .any(|s| s.trim_start().starts_with("window"));
            let by_state = ["maximized", "fullscreen", "tiled", "dl-collapsed"]
                .iter()
                .any(|state| selectors.contains(state));
            assert!(
                !(square && window && !by_state),
                "{name}: {selectors} gives a window square corners"
            );
        }
    }
}

#[test]
fn a_search_that_finds_nothing_says_what_was_searched() {
    assert_eq!(
        super::search::nothing_matches("  rome "),
        "Nothing matches \u{201c}rome\u{201d}"
    );
}

/// Every search box is the kit's: no page builds a `gtk::SearchEntry` of
/// its own (libadwaita's in Settings is dressed by `search::dress`).
#[test]
fn every_search_box_is_the_kits() {
    let mut own = Vec::new();
    rust_sources(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut |path, text| {
            let production = crate::source_scan::production(text);
            if !crate::source_scan::is_test_file(path)
                && !path.ends_with("ui_kit/search.rs")
                && production.contains("SearchEntry::builder")
            {
                own.push(path.display().to_string());
            }
        },
    );
    assert!(own.is_empty(), "{own:?}");
}

/// A feature has one colour on both apps: each hue here is styled, and is one
/// of the phone's `IconHues`.
#[test]
fn a_feature_has_the_phones_colour() {
    let css = include_str!("../../audit-c.css");
    let tokens = super::tokens::css(true, false, false);
    let phone = include_str!(
        "../../../android/src/main/java/org/desklink/mobile/ui/compose/DeskLinkTheme.kt"
    );
    for icon in [
        "content-paste",
        "link",
        "edit-note",
        "folder",
        "lock-open",
        "ring-volume",
        "lock",
        "volume-up",
        "info",
    ] {
        let class = super::hue(&format!("desklink-{icon}-symbolic"));
        let token = format!("dl_{}", class.replace('-', "_"));
        assert!(
            css.contains(&format!("image.{class},")) && css.contains(&format!("@{token},")),
            "{class} has no colour"
        );
        let define = format!("@define-color {token} #");
        let at = tokens.find(&define).unwrap_or_else(|| panic!("{token}"));
        let hex = &tokens[at + define.len()..][..6];
        assert!(
            phone.contains(&format!("Color(0xFF{hex})")),
            "{class} {hex}"
        );
    }
}
