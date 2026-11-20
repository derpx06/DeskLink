//! Home's Clipboard and Activity widgets (the others are in `cards` and
//! `notes_card`).
//!
//! Sibling edges: `cards` (`widget_card`, `empty_note`, `transfer_progress`).

use super::cards::{empty_note, page_button, transfer_progress, widget_card, Head};
use super::*;
use crate::device_links::daemon::clipboard::ClipboardItem;

/// At most this many lines, and characters, of a copied text.
const CLIP_LINES: usize = 3;
const CLIP_CHARS: usize = 240;
/// How many earlier copies show under the newest.
const CLIP_EARLIER: usize = 3;

/// What the clipboard widget shows of the newest shared item: the text cut
/// to a few lines (never a huge copy stretching the card) and whether the
/// phone copied it. `None` with nothing shared yet.
pub(super) fn clip_preview(history: &[ClipboardItem], phone: &str) -> Option<(String, bool)> {
    let newest = history.first()?;
    let lines: Vec<&str> = newest.text.lines().take(CLIP_LINES).collect();
    let mut shown = lines.join("\n");
    let cut = newest.text.lines().count() > CLIP_LINES || shown.chars().count() > CLIP_CHARS;
    if cut {
        shown = shown.chars().take(CLIP_CHARS).collect::<String>();
        shown.push('…');
    }
    Some((shown, newest.from.as_deref() == Some(phone)))
}

/// The Clipboard widget: the newest thing copied (on the phone or here),
/// Copy here for the phone's, and Send. With nothing copied yet, one line
/// and Send clipboard.
pub(super) fn clipboard_card(device: &DeviceView) -> gtk::Box {
    let history = crate::device_links::daemon::clipboard::history();
    let shown = clip_preview(&history, &device.name);
    let body = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(10)
        .build();
    let subtitle = match &shown {
        Some((_, true)) => format!("On {}", device.name),
        Some((_, false)) => "Copied on this computer".to_string(),
        None => String::new(),
    };
    match &shown {
        Some((words, _)) => {
            let clip = gtk::Label::builder()
                .label(words)
                .xalign(0.0)
                .yalign(0.0)
                .wrap(true)
                .wrap_mode(gtk::pango::WrapMode::WordChar)
                .lines(CLIP_LINES as i32)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .selectable(false)
                .css_classes(["home-clip", "dl-mono"])
                .build();
            clip.set_tooltip_text(
                history
                    .first()
                    .map(|item| item.text.chars().take(400).collect::<String>())
                    .as_deref(),
            );
            body.append(&clip);
            // Fill the room a tall row gives with what was copied before:
            // one line each, the newest first, nothing to press.
            for earlier in history.iter().skip(1).take(CLIP_EARLIER) {
                let line = ellipsized(
                    &super::cards::preview_line(&earlier.text),
                    &["home-clip", "home-clip-earlier", "dl-mono"],
                );
                line.set_xalign(0.0);
                line.set_tooltip_text(Some(&earlier.text.chars().take(400).collect::<String>()));
                body.append(&line);
            }
        }
        None => body.append(&empty_note(
            "Nothing copied yet. Text you copy here or on the phone shows here.",
        )),
    }
    let buttons = gtk::Box::builder()
        .spacing(8)
        .halign(gtk::Align::Start)
        .valign(gtk::Align::End)
        .vexpand(true)
        .build();
    let phone = PhoneFacts::from_device(device);
    let clipboard_type = crate::device_links::packet::PACKET_TYPE_CLIPBOARD;
    if let Some((_, true)) = &shown {
        let copy = button(ButtonKind::Tonal, "Copy here", None);
        let text = history
            .first()
            .map(|item| item.text.clone())
            .unwrap_or_default();
        copy.connect_clicked(move |button| {
            button.clipboard().set_text(&text);
            toast_from(button, "Copied");
        });
        buttons.append(&copy);
    }
    if desktop_sends(clipboard_type) {
        let send = button(ButtonKind::Tonal, "Send", None);
        send.set_tooltip_text(Some(&format!(
            "Send this computer's clipboard to {}",
            device.name
        )));
        match blocker(Feature::Send(clipboard_type), &phone) {
            Some(need) => unavailable(&send, &need),
            None => {
                send.connect_clicked(|button| {
                    if let Some(window) = button.root().and_downcast::<DesklinkWindow>() {
                        window.quick_action(QuickAction::Clipboard);
                    }
                });
            }
        }
        buttons.append(&send);
    }
    // Nothing copied: the card says so and stops. The device card above it
    // already has "Send clipboard"; a second one is a duplicate, not help.
    if shown.is_some() {
        body.append(&buttons);
    }
    let link = page_button("History", "clipboard");
    let card = widget_card(
        Head {
            icon: "desklink-content-paste-symbolic",
            tone: "pink",
            title: "Clipboard",
            count: None,
            subtitle: &subtitle,
            end: Some(link.upcast_ref()),
            stale: false,
        },
        &body,
    );
    card.add_css_class("home-card-clipboard");
    card
}

/// The file moving now or, when none, the last one that came or went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Last {
    pub name: String,
    pub incoming: bool,
    pub size: u64,
    pub ts: u64,
}

/// This phone's `count` newest files, newest first.
pub(super) fn last_files(
    log: &[crate::device_links::transfer_log::LoggedFile],
    device_id: &str,
    count: usize,
) -> Vec<Last> {
    let mut mine: Vec<_> = log
        .iter()
        .filter(|file| file.device_id == device_id)
        .collect();
    mine.sort_by_key(|file| std::cmp::Reverse(file.ts));
    mine.into_iter()
        .take(count)
        .map(|file| Last {
            name: file.name.clone(),
            incoming: file.incoming,
            size: file.size,
            ts: file.ts,
        })
        .collect()
}

/// "Received · 4.8 MiB · 5 min ago".
pub(super) fn last_words(last: &Last, now: &gtk::glib::DateTime) -> String {
    let when = i64::try_from(last.ts)
        .ok()
        .and_then(|ts| gtk::glib::DateTime::from_unix_local(ts).ok())
        .map(|when| crate::window::history::time_label(now, &when))
        .unwrap_or_default();
    let kind = if last.incoming { "Received" } else { "Sent" };
    format!(
        "{kind} · {} · {when}",
        crate::bucket_progress::size_words(last.size)
    )
}

/// The Activity widget: what is moving between this computer and the phone
/// with its progress, or the last file that came or went; with neither, one
/// line and Send files.
pub(super) fn activity_widget(daemon: &DaemonHandle, device: &DeviceView) -> gtk::Box {
    let body = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(10)
        .build();
    let mut subtitle = String::new();
    let now = gtk::glib::DateTime::now_local().ok();
    let mut rows = 0;
    if let Some(moving) = transfer_progress(daemon, device) {
        subtitle = "Moving now".to_string();
        body.append(&moving);
        rows += 1;
    }
    // Up to two lines in all: what is moving, then the newest that came or
    // went (never a card with one line and a hole under it).
    let log = crate::device_links::transfer_log::recent();
    for last in last_files(&log, &device.id, 2 - rows) {
        let words = now
            .as_ref()
            .map(|now| last_words(&last, now))
            .unwrap_or_default();
        let row = gtk::Box::builder()
            .spacing(10)
            .css_classes(["home-last-file"])
            .build();
        row.append(&super::cards::icon_tile(
            if last.incoming {
                "desklink-arrow-downward-symbolic"
            } else {
                "desklink-arrow-upward-symbolic"
            },
            "grey",
        ));
        // The name, and under it, whole, what happened and when.
        let stack = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .valign(gtk::Align::Center)
            .hexpand(true)
            .build();
        let name = ellipsized(&last.name, &["mono"]);
        name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        name.set_xalign(0.0);
        name.set_tooltip_text(Some(&last.name));
        stack.append(&name);
        let when = ellipsized(&words, &["caption", "dl-secondary"]);
        when.set_xalign(0.0);
        stack.append(&when);
        row.append(&stack);
        body.append(&row);
        rows += 1;
    }
    if rows == 0 {
        body.append(&empty_note(
            "Nothing has moved yet. Files you send or receive show here.",
        ));
    }
    let card = widget_card(
        Head {
            icon: "desklink-swap-vert-symbolic",
            tone: "grey",
            title: "Activity",
            count: None,
            subtitle: &subtitle,
            end: Some(page_button("All files", "files").upcast_ref()),
            stale: false,
        },
        &body,
    );
    card.add_css_class("home-card-activity");
    card
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_links::transfer_log::LoggedFile;

    fn item(text: &str, from: Option<&str>) -> ClipboardItem {
        ClipboardItem {
            text: text.into(),
            from: from.map(str::to_string),
            at: 0,
        }
    }

    #[test]
    fn the_clipboard_preview_is_the_newest_item_cut_to_a_few_lines() {
        assert_eq!(clip_preview(&[], "Pixel 9"), None);
        let history = [
            item("https://example.com/a", Some("Pixel 9")),
            item("old", None),
        ];
        assert_eq!(
            clip_preview(&history, "Pixel 9"),
            Some(("https://example.com/a".to_string(), true))
        );
        assert_eq!(clip_preview(&history, "Other").map(|p| p.1), Some(false));
        let long = item("1\n2\n3\n4\n5", None);
        assert_eq!(clip_preview(&[long], "x").unwrap().0, "1\n2\n3…");
        let wide = item(&"x".repeat(1000), None);
        assert_eq!(
            clip_preview(&[wide], "x").unwrap().0.chars().count(),
            CLIP_CHARS + 1
        );
    }

    #[test]
    fn the_last_file_is_this_phones_newest() {
        let file = |device: &str, name: &str, ts| LoggedFile {
            ts,
            device_id: device.into(),
            device_name: device.into(),
            name: name.into(),
            path: Default::default(),
            size: 10,
            incoming: true,
        };
        let log = [
            file("a", "old", 1),
            file("b", "other", 9),
            file("a", "new", 5),
        ];
        let names = |id: &str, count| -> Vec<String> {
            last_files(&log, id, count)
                .into_iter()
                .map(|l| l.name)
                .collect()
        };
        assert_eq!(names("a", 1), ["new"]);
        assert_eq!(names("a", 2), ["new", "old"], "newest first, two at most");
        assert!(names("c", 2).is_empty());
    }
}
