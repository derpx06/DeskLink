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

/// The value of `<property name="NAME" ...>VALUE</property>` on `line`.
fn property(line: &str, name: &str) -> Option<String> {
    let open = format!("<property name=\"{name}\"");
    let rest = &line[line.find(&open)?..];
    let text = &rest[rest.find('>')? + 1..rest.find("</property>")?];
    Some(unescape(text))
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
    #[derive(PartialEq)]
    enum In {
        Section,
        Item,
    }
    let mut out: Vec<Section> = Vec::new();
    let mut current = None;
    let mut item = None::<Shortcut>;
    let finish = |item: &mut Option<Shortcut>, out: &mut Vec<Section>| {
        if let (Some(done), Some(section)) = (item.take(), out.last_mut()) {
            section.items.push(done);
        }
    };
    for line in xml.lines() {
        if line.contains("class=\"AdwShortcutsSection\"") {
            finish(&mut item, &mut out);
            out.push(Section {
                title: String::new(),
                items: Vec::new(),
            });
            current = Some(In::Section);
        } else if line.contains("class=\"AdwShortcutsItem\"") {
            finish(&mut item, &mut out);
            item = Some(Shortcut {
                title: String::new(),
                keys: String::new(),
                subtitle: None,
            });
            current = Some(In::Item);
        } else if let Some(title) = property(line, "title") {
            match (&current, item.as_mut(), out.last_mut()) {
                (Some(In::Item), Some(item), _) => item.title = title,
                (Some(In::Section), _, Some(section)) => section.title = title,
                _ => {}
            }
        } else if let Some(subtitle) = property(line, "subtitle") {
            if let Some(item) = item.as_mut() {
                item.subtitle = Some(subtitle);
            }
        } else if let Some(accel) = property(line, "accelerator") {
            if let Some(item) = item.as_mut() {
                item.keys = keys_label(&accel);
            }
        } else if let Some(action) = property(line, "action-name") {
            if let Some(item) = item.as_mut() {
                item.keys = ACCELS
                    .iter()
                    .find(|(bound, _)| *bound == action)
                    .map(|(_, accel)| keys_label(accel))
                    .unwrap_or_default();
            }
        }
    }
    finish(&mut item, &mut out);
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
        let all = sections(include_str!("../shortcuts-dialog.ui"));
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
