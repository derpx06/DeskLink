//! What DeskLink's own desktop notifications say: one house style ("Pixel 9 ·
//! New file"), bodies that are safe on any notification server, and the
//! decision about buttons. Pure functions: the freedesktop spec only, no
//! GNOME-only hint.
//!
//! Sibling edges: none. Outside: `device_links::asks` (what the server shows).

/// The longest title and body DeskLink asks a server to draw. Servers cut
/// differently (or not at all); a phone's text is never trusted to be short.
pub(crate) const MAX_TITLE: usize = 80;
pub(crate) const MAX_BODY: usize = 240;

/// "Pixel 9 · New file": the phone, then what happened.
pub(crate) fn title(phone: &str, what: &str) -> String {
    shorten(&format!("{phone} · {what}"), MAX_TITLE)
}

/// `text` as one line of at most `max` characters, "…" where it was cut.
pub(crate) fn shorten(text: &str, max: usize) -> String {
    let one_line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if one_line.chars().count() <= max {
        return one_line;
    }
    let kept: String = one_line.chars().take(max.saturating_sub(1)).collect();
    format!("{}…", kept.trim_end())
}

/// Whether the server reads the body as markup: only a freedesktop server
/// that lists `body-markup`. GNOME Shell (`org.gtk.Notifications`) and the
/// Flatpak portal take plain text, so escaping there would show `&amp;`.
pub(crate) fn uses_markup(flatpak: bool, gtk_notifications: bool, caps: Option<&[String]>) -> bool {
    !flatpak
        && !gtk_notifications
        && caps.is_some_and(|caps| caps.iter().any(|cap| cap == "body-markup"))
}

/// `text` safe to hand a server: cut to `max`, and with `&`, `<` and `>`
/// escaped when it reads markup (a phone's text must not format the banner).
pub(crate) fn safe(text: &str, max: usize, markup: bool) -> String {
    let short = shorten(text, max);
    if !markup {
        return short;
    }
    short
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// A body that still stands alone when the server draws no buttons: the
/// step the buttons would have taken goes into the words.
pub(crate) fn with_hint(body: &str, hint: &str, buttons: bool) -> String {
    if buttons {
        body.to_string()
    } else {
        format!("{body} · {hint}")
    }
}

/// A received file: (title, body).
pub(crate) fn file_received(phone: &str, name: &str, folder: &str) -> (String, String) {
    (
        title(phone, "New file"),
        format!("{} · saved in {folder}", shorten(name, 80)),
    )
}

/// A transfer that failed: (title, body). `incoming` is the direction.
pub(crate) fn file_failed(
    phone: &str,
    name: &str,
    reason: &str,
    incoming: bool,
) -> (String, String) {
    let what = if incoming { "receive" } else { "send" };
    (
        title(phone, "File not moved"),
        // `because`: a raw I/O error ("Permission denied (os error 13)") is logged, not shown.
        format!(
            "Could not {what} {}{}",
            shorten(name, 80),
            crate::reasons::because(&shorten(reason, 120))
        ),
    )
}

/// What a phone's mirrored notification shows on a locked computer: only that
/// there is one, unless the person allowed private text there.
pub(crate) fn mirrored(
    phone: &str,
    app: &str,
    heading: &str,
    body: &str,
    locked: bool,
    allow_on_lock: bool,
) -> (String, String) {
    if locked && !allow_on_lock {
        return (
            title(phone, "New notification"),
            "Unlock to read it".to_string(),
        );
    }
    let head = if heading.is_empty() {
        format!("{app} on {phone}")
    } else {
        format!("{app}: {heading}")
    };
    (shorten(&head, MAX_TITLE), shorten(body, MAX_BODY))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_name_the_phone_then_the_event() {
        assert_eq!(title("Pixel 9", "New file"), "Pixel 9 · New file");
        let long = title(&"P".repeat(200), "New file");
        assert_eq!(long.chars().count(), MAX_TITLE);
        assert!(long.ends_with('…'));
    }

    #[test]
    fn text_is_one_line_and_cut_with_an_ellipsis() {
        assert_eq!(shorten("a\n  b\tc", 10), "a b c");
        assert_eq!(shorten("abcdefghij", 5), "abcd…");
        assert_eq!(shorten("abcde", 5), "abcde");
    }

    #[test]
    fn markup_is_escaped_only_where_the_server_reads_it() {
        let caps = vec!["actions".to_string(), "body-markup".to_string()];
        assert!(uses_markup(false, false, Some(&caps)));
        assert!(!uses_markup(false, true, Some(&caps))); // GNOME Shell: plain
        assert!(!uses_markup(true, false, Some(&caps))); // Flatpak portal: plain
        assert!(!uses_markup(false, false, Some(&["actions".to_string()])));
        assert!(!uses_markup(false, false, None));
        assert_eq!(safe("a <b>&</b>", 50, true), "a &lt;b&gt;&amp;&lt;/b&gt;");
        assert_eq!(safe("a <b>&</b>", 50, false), "a <b>&</b>");
    }

    #[test]
    fn a_server_without_buttons_gets_the_step_in_the_words() {
        assert_eq!(
            with_hint("On Pixel", "Open DeskLink to answer", true),
            "On Pixel"
        );
        assert_eq!(
            with_hint("On Pixel", "Open DeskLink to answer", false),
            "On Pixel · Open DeskLink to answer"
        );
    }

    #[test]
    fn transfer_wording() {
        assert_eq!(
            file_received("Pixel 9", "invoice.pdf", "Downloads"),
            (
                "Pixel 9 · New file".into(),
                "invoice.pdf · saved in Downloads".into()
            )
        );
        assert_eq!(
            file_failed("Pixel 9", "a.zip", "disk full", true),
            (
                "Pixel 9 · File not moved".into(),
                "Could not receive a.zip: disk full".into()
            )
        );
        assert_eq!(
            file_failed("P", "a.zip", "x", false).1,
            "Could not send a.zip: x"
        );
        assert_eq!(
            file_failed("P", "a.zip", "Permission denied (os error 13)", false).1,
            "Could not send a.zip.",
            "a raw OS error is not shown to the person"
        );
    }

    #[test]
    fn a_locked_screen_shows_that_something_came_not_what() {
        assert_eq!(
            mirrored("Pixel 9", "Signal", "Mara", "see you at 8", true, false),
            (
                "Pixel 9 · New notification".into(),
                "Unlock to read it".into()
            )
        );
        let open = mirrored("Pixel 9", "Signal", "Mara", "see you at 8", false, false);
        assert_eq!(open, ("Signal: Mara".into(), "see you at 8".into()));
        assert_eq!(
            mirrored("Pixel 9", "Signal", "Mara", "x", true, true).0,
            "Signal: Mara"
        );
        assert_eq!(
            mirrored("Pixel 9", "Signal", "", "x", false, false).0,
            "Signal on Pixel 9"
        );
    }
}
