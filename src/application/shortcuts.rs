//! The keyboard-shortcuts list for libadwaita before 1.8 (which has no
//! `AdwShortcutsDialog`). There is one source of the shortcuts,
//! `shortcuts-dialog.ui`; this reads the same file, so the two cannot drift.
//!
//! Sibling edges: `ACCELS` (the keys an action name stands for).

use super::ACCELS;

/// One shortcut: what it does, its keys as the person reads them ("Ctrl+1"), and a line
/// of help.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Shortcut {
    pub(super) title: String,
    pub(super) keys: String,
    pub(super) subtitle: Option<String>,
}

/// A titled group of shortcuts.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Section {
    pub(super) title: String,
    pub(super) items: Vec<Shortcut>,
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// The `<property name="NAME" ...>VALUE</property>` pairs of `text`, in order.
/// Read by tags, not by lines: the bundled copy has its blanks stripped
/// (`xml-stripblanks`), so the whole file is one line.
fn properties(text: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("<property name=\"") {
        rest = &rest[at + "<property name=\"".len()..];
        let Some(quote) = rest.find('"') else { break };
        let name = rest[..quote].to_string();
        let Some(open) = rest.find('>') else { break };
        let Some(close) = rest.find("</property>") else {
            break;
        };
        if open < close {
            found.push((name, unescape(&rest[open + 1..close])));
        }
        rest = &rest[close..];
    }
    found
}

/// "<Control>1" is "Ctrl+1"; "<Control>question" is "Ctrl+?".
pub(super) fn keys_label(accel: &str) -> String {
    gtk::accelerator_parse(accel)
        .map(|(key, mods)| gtk::accelerator_get_label(key, mods).to_string())
        .unwrap_or_else(|| accel.to_string())
}

/// The sections of a `shortcuts-dialog.ui`: each item's keys come from its
/// `accelerator` or, for an `action-name`, from [`ACCELS`].
pub(super) fn sections(xml: &str) -> Vec<Section> {
    let mut out: Vec<Section> = Vec::new();
    // Each `<object ...>` up to the next one holds only its own properties.
    for segment in xml.split("<object ").skip(1) {
        let properties = properties(segment);
        let value = |name: &str| {
            properties
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.clone())
        };
        if segment.starts_with("class=\"AdwShortcutsSection\"") {
            out.push(Section {
                title: value("title").unwrap_or_default(),
                items: Vec::new(),
            });
        } else if segment.starts_with("class=\"AdwShortcutsItem\"") {
            let keys = match (value("accelerator"), value("action-name")) {
                (Some(accel), _) => keys_label(&accel),
                (None, Some(action)) => ACCELS
                    .iter()
                    .find(|(bound, _)| *bound == action)
                    .map(|(_, accel)| keys_label(accel))
                    .unwrap_or_default(),
                (None, None) => String::new(),
            };
            if let Some(section) = out.last_mut() {
                section.items.push(Shortcut {
                    title: value("title").unwrap_or_default(),
                    keys,
                    subtitle: value("subtitle"),
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fallback_reads_the_one_dialog_file() {
        // Key labels come from the display's keymap.
        crate::test_display::run(check_the_fallback);
    }

    fn check_the_fallback() {
        let file = include_str!("../shortcuts-dialog.ui");
        // The bundled copy has its blanks stripped: the same answer from one line.
        let stripped: String = file.lines().map(str::trim).collect();
        assert!(!stripped.contains('\n'));
        assert_eq!(sections(file), sections(&stripped));
        let all = sections(&stripped);
        let titles: Vec<_> = all.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(titles, ["Pages", "General", "In a terminal"]);
        let pages = &all[0];
        assert_eq!(pages.items.len(), 7);
        assert_eq!(pages.items[0].title, "Home");
        assert_eq!(pages.items[0].keys, "Ctrl+1");
        assert_eq!(pages.items[2].title, "Notes & clipboard");
        assert_eq!(pages.items[6].title, "Settings");
        assert_eq!(pages.items[6].keys, "Ctrl+,");
        // An action's keys come from the bindings, not from the file.
        let general = &all[1];
        let find = general
            .items
            .iter()
            .find(|item| item.title == "Find anything")
            .expect("Find anything");
        assert_eq!(find.keys, "Ctrl+K");
        assert_eq!(
            find.subtitle.as_deref(),
            Some("Actions, pages, phones, files, notes, settings")
        );
        let help = general
            .items
            .iter()
            .find(|item| item.title == "Keyboard shortcuts")
            .expect("shortcuts");
        assert_eq!(help.keys, "Ctrl+?");
        // Every listed shortcut has keys.
        for section in &all {
            for item in &section.items {
                assert!(!item.keys.is_empty(), "{} has no keys", item.title);
            }
        }
        // GTK's own label order for Ctrl+Shift+C.
        assert_eq!(all[2].items[1].keys, "Shift+Ctrl+C");
    }
}
