//! The dialogs of the app keep one convention: Cancel (or the dismissing
//! response) first, so on the left; the primary response last, with an
//! appearance (accent, or the error fill when it destroys something); a
//! close response so Escape and a click outside mean something; and the
//! dismissing buttons are never the accent.

use adw::prelude::*;

fn production_sources() -> Vec<(String, String)> {
    fn walk(dir: &std::path::Path, out: &mut Vec<(String, String)>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|ext| ext == "rs")
                && !crate::source_scan::is_test_file(&path)
            {
                let text = std::fs::read_to_string(&path).unwrap();
                out.push((
                    path.display().to_string(),
                    crate::source_scan::production(&text),
                ));
            }
        }
    }
    let mut out = Vec::new();
    walk(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut out,
    );
    out
}

/// Each `AlertDialog::new(` with the text up to the next one (its setup).
fn dialogs() -> Vec<(String, String)> {
    let mut found = Vec::new();
    for (file, text) in production_sources() {
        let starts: Vec<usize> = text
            .match_indices("AlertDialog::new(")
            .map(|(i, _)| i)
            .collect();
        for (n, start) in starts.iter().enumerate() {
            let end = starts.get(n + 1).copied().unwrap_or(text.len());
            // The setup ends where the next function or the dialog is shown.
            let body = &text[*start..end];
            let body = body.split("\nfn ").next().unwrap_or(body);
            let body = body.split("\n    pub").next().unwrap_or(body);
            let line = text[..*start].matches('\n').count() + 1;
            found.push((format!("{file}:{line}"), body.to_string()));
        }
    }
    found
}

#[test]
fn the_scan_finds_the_dialogs() {
    let found = dialogs();
    assert!(found.len() >= 14, "{} dialogs", found.len());
}

/// A dialog with two or more responses can be dismissed: it names its
/// close response, which is Cancel / Close / Later / Not now (never the
/// action).
#[test]
fn every_dialog_with_choices_has_a_close_response() {
    for (at, body) in dialogs() {
        let responses =
            body.matches("add_response(").count() + body.matches("add_responses(&[").count();
        if responses == 0 {
            continue;
        }
        if body.contains("add_responses(&[") || body.matches("add_response(").count() >= 2 {
            assert!(
                body.contains("set_close_response("),
                "{at} has no close response"
            );
        }
    }
}

/// The dismissing response is listed before the primary one (left of it).
#[test]
fn cancel_is_listed_before_the_primary_response() {
    let mut checked = 0;
    for (at, body) in dialogs() {
        let Some(cancel) = ["(\"cancel\"", "(\"reject\"", "(\"close\"", "(\"later\""]
            .iter()
            .filter_map(|name| {
                body.find(&format!("add_response{name}"))
                    .or_else(|| body.find(&format!("{name},")))
            })
            .min()
        else {
            continue;
        };
        for primary in [
            "\"go\"",
            "\"ok\"",
            "\"open\"",
            "\"send\"",
            "\"move\"",
            "\"rename\"",
            "\"allow\"",
            "\"accept\"",
            "\"start\"",
            "\"copy\"",
            "\"fix\"",
            "\"remove\"",
            "\"log-out\"",
        ] {
            if let Some(at_primary) = body.find(primary) {
                if body[at_primary..].starts_with(primary) && body[..at_primary].ends_with("(") {
                    assert!(cancel < at_primary, "{at}: {primary} is before Cancel");
                    checked += 1;
                }
            }
        }
    }
    assert!(checked >= 8, "{checked} dialogs read");
}

/// Every response that does something has an appearance: accent
/// (Suggested) or the error fill (Destructive), never left plain beside Cancel.
#[test]
fn the_primary_response_of_every_dialog_is_accent_or_destructive() {
    let mut checked = 0;
    for (at, body) in dialogs() {
        if !(body.contains("(\"cancel\"")
            || body.contains("(\"reject\"")
            || body.contains("(\"close\"")
            || body.contains("(\"later\""))
        {
            continue;
        }
        if !body.contains("add_response") {
            continue;
        }
        // A dialog with a single OK (an error told) has no primary.
        let two = body.contains("add_responses(&[") || body.matches("add_response(").count() >= 2;
        if !two {
            continue;
        }
        assert!(
            body.contains("set_response_appearance("),
            "{at}: no response is accent or destructive"
        );
        checked += 1;
    }
    assert!(checked >= 12, "{checked} dialogs read");
}

/// Wherever something is destroyed the response is Destructive (the error
/// fill), through `confirm` or by hand; nothing destructive is Suggested.
#[test]
fn removing_and_unpairing_use_the_destructive_style() {
    let all = production_sources();
    let blocks = &all
        .iter()
        .find(|(file, _)| file.ends_with("window/blocks.rs"))
        .unwrap()
        .1;
    assert!(
        blocks.contains("(\"go\", action)"),
        "confirm lists Cancel then the action"
    );
    assert!(
        blocks.contains("set_response_appearance(\"go\", adw::ResponseAppearance::Destructive)")
    );
    let notes = &all
        .iter()
        .find(|(file, _)| file.ends_with("window/notes.rs"))
        .unwrap()
        .1;
    assert!(
        notes.contains("set_response_appearance(\"remove\", adw::ResponseAppearance::Destructive)")
    );
    // Nothing named Remove, Unpair, Delete or Forget is the accent.
    for (at, body) in dialogs() {
        for word in ["\"_Remove\"", "\"_Unpair\"", "\"_Delete\"", "\"_Forget\""] {
            if body.contains(word) {
                assert!(
                    !body.contains("ResponseAppearance::Suggested") || body.contains("Destructive"),
                    "{at}: {word} is the accent"
                );
            }
        }
    }
}

/// The dialogs' words: a heading is a short sentence, a body keeps to
/// about 60 characters a line (the dialog wraps it; one long literal line
/// is a paragraph, so a literal body over 240 characters is a screen of text).
#[test]
fn a_dialog_body_is_short() {
    for (at, body) in dialogs() {
        let Some(open) = body.find("Some(\"") else {
            continue;
        };
        let rest = &body[open + 6..];
        if let Some(close) = rest.find("\")") {
            let text = &rest[..close];
            // Titles ("Rename") and bodies alike: a literal over 240 chars is too long.
            assert!(
                text.chars().count() <= 240,
                "{at}: {} chars",
                text.chars().count()
            );
        }
    }
}

/// The strip never ends a sentence with an ellipsis: its label wraps
/// without a line limit (at large text the long "View only: …" lines
/// were cut).
#[test]
fn the_strip_wraps_its_whole_sentence() {
    crate::test_display::run(|| {
        let banner = adw::Banner::builder().use_markup(false).build();
        crate::remote_control::unclip(&banner);
        let mut stack = vec![banner.clone().upcast::<gtk::Widget>()];
        let mut labels = 0;
        while let Some(widget) = stack.pop() {
            if let Some(label) = widget.downcast_ref::<gtk::Label>() {
                labels += 1;
                assert_eq!(label.ellipsize(), gtk::pango::EllipsizeMode::None);
                assert_eq!(label.lines(), -1);
            }
            let mut child = widget.first_child();
            while let Some(next) = child {
                child = next.next_sibling();
                stack.push(next);
            }
        }
        assert!(labels >= 1, "the banner has a label");
    });
}
