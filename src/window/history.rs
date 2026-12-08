//! Connection history: every connection and session from a phone, grouped
//! by day, newest first. Shown as a dialog from Settings -> Advanced.

use adw::prelude::*;
use gtk::glib;

use super::ui_kit::{self, ButtonKind, Tone};

/// Connection History as a dialog: Settings -> Advanced, and the
/// `app.history` action. `only` names one device; everything in the log (30
/// days) is listed.
pub(crate) fn show_dialog(
    parent: &impl IsA<gtk::Widget>,
    types: &std::collections::HashMap<String, String>,
    only: Option<&str>,
) {
    let clamp = adw::Clamp::builder().build();
    let shown = std::rc::Rc::new(std::cell::Cell::new(PAGE));
    fill(&clamp, types, only, &shown);
    let dialog = crate::application::close_dialog(
        adw::Dialog::builder()
            .title("Connection history")
            .content_width(520)
            .content_height(620)
            .build(),
        &gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&clamp)
            .build(),
    );
    dialog.present(Some(parent));
}

/// Entries listed at first, and added by each "Show Older": the log keeps 30
/// days, and a flapping phone makes thousands, each a widget row.
const PAGE: usize = 200;

/// Lists the newest `shown` entries in `clamp`; "Show Older" lists
/// [`PAGE`] more.
fn fill(
    clamp: &adw::Clamp,
    types: &std::collections::HashMap<String, String>,
    only: Option<&str>,
    shown: &std::rc::Rc<std::cell::Cell<usize>>,
) {
    let on_more: std::rc::Rc<dyn Fn()> = {
        let (clamp, types, only, shown) = (
            clamp.downgrade(),
            types.clone(),
            only.map(str::to_string),
            std::rc::Rc::clone(shown),
        );
        std::rc::Rc::new(move || {
            if let Some(clamp) = clamp.upgrade() {
                shown.set(shown.get() + PAGE);
                fill(&clamp, &types, only.as_deref(), &shown);
            }
        })
    };
    clamp.set_child(Some(&history_content(
        types,
        only,
        shown.get(),
        Some(on_more),
    )));
}

/// Connection history grouped by day, newest first, with a time for each:
/// one device's when `only` names it, the newest `limit`, then "Show
/// Older". `types` maps device ids to their type, for each row's glyph.
pub(crate) fn history_content(
    types: &std::collections::HashMap<String, String>,
    only: Option<&str>,
    limit: usize,
    on_more: Option<std::rc::Rc<dyn Fn()>>,
) -> gtk::Widget {
    use crate::device_links::connection_log;
    let entries: Vec<_> = connection_log::recent()
        .into_iter()
        .filter(|entry| only.is_none_or(|id| entry.device_id == id))
        .collect();
    if entries.is_empty() {
        let empty = super::ui_kit::banner::empty_state_illustrated(
            super::ui_kit::empty_scenes::EmptyKind::Activity,
            "No activity yet",
            "Connections from your devices are listed here for 30 days.",
        );
        empty.root.set_vexpand(true);
        empty.root.set_valign(gtk::Align::Center);
        return empty.root.upcast();
    }
    let now = glib::DateTime::now_local().ok();
    let page = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(24)
        .margin_top(12)
        .margin_bottom(24)
        .margin_start(12)
        .margin_end(12)
        .build();
    // The day being listed, and its rows so far; a day closes into a card.
    let mut group: Option<(String, Vec<adw::ActionRow>)> = None;
    let close = |page: &gtk::Box, group: Option<(String, Vec<adw::ActionRow>)>| {
        if let Some((day, rows)) = group {
            let section = gtk::Box::builder()
                .orientation(gtk::Orientation::Vertical)
                .spacing(8)
                .build();
            section.append(&ui_kit::section_header(&day));
            section.append(&ui_kit::row_group(&rows));
            page.append(&section);
        }
    };
    let older = entries.len().saturating_sub(limit);
    for entry in entries.into_iter().take(limit) {
        let Some(when) = glib::DateTime::from_unix_local(entry.ts as i64).ok() else {
            continue;
        };
        let day = now
            .as_ref()
            .map(|now| day_label(now, &when))
            .unwrap_or_default();
        if group.as_ref().is_none_or(|(shown, _)| *shown != day) {
            close(&page, group.take());
            group = Some((day, Vec::new()));
        }
        let device = if entry.device_name.is_empty() {
            entry.device_id.clone()
        } else {
            entry.device_name.clone()
        };
        // Title: what happened. Subtitle: which device, and how it was connected.
        let mut subtitle = device;
        if let Some(path) = entry
            .path
            .as_deref()
            .and_then(crate::device_links::device::connection_path_label)
        {
            subtitle = format!("{subtitle} · {path}");
        }
        if let Some(detail) = &entry.detail {
            let detail = if entry.event
                == crate::device_links::connection_log::ConnectionEvent::SettingsChanged
            {
                crate::device_links::connection_log::setting_words(detail)
            } else {
                detail.clone()
            };
            subtitle = format!("{subtitle} · {detail}");
        }
        // Colour is for failures only.
        let failed = matches!(
            entry.event,
            crate::device_links::connection_log::ConnectionEvent::PasswordRejected
                | crate::device_links::connection_log::ConnectionEvent::UnlockRefused
                | crate::device_links::connection_log::ConnectionEvent::Unreachable
        );
        // The kit escapes the title and the subtitle: a path or a name with
        // `&` is not markup.
        let row = ui_kit::list_row(
            event_icon(entry.event),
            if failed { Tone::Error } else { Tone::Neutral },
            entry.event.label(),
            Some(&subtitle),
        );
        if let Some(kind) = types.get(&entry.device_id).filter(|_| only.is_none()) {
            row.add_suffix(
                &gtk::Image::builder()
                    .icon_name(super::device_type_icon(kind))
                    .tooltip_text(super::device_type_label(kind))
                    .css_classes(["dim-label"])
                    .build(),
            );
        }
        let time = now
            .as_ref()
            .map(|now| time_label(now, &when))
            .unwrap_or_default();
        row.add_suffix(
            &gtk::Label::builder()
                .label(time)
                .tooltip_text(
                    when.format("%e %B %Y, %H:%M")
                        .map(|text| text.trim().to_string())
                        .unwrap_or_default(),
                )
                .css_classes(["history-row-time", "numeric"])
                .build(),
        );
        if let Some((_, rows)) = group.as_mut() {
            rows.push(row);
        }
    }
    close(&page, group.take());
    if older > 0 {
        let more = ui_kit::button(
            ButtonKind::Tonal,
            &format!("Show older ({older} more)"),
            None,
        );
        more.set_halign(gtk::Align::Center);
        if let Some(on_more) = on_more {
            more.connect_clicked(move |_| on_more());
        }
        page.append(&more);
    }
    page.upcast()
}

/// The icon for a history event; a rejected password is the one in red.
fn event_icon(event: crate::device_links::connection_log::ConnectionEvent) -> &'static str {
    use crate::device_links::connection_log::ConnectionEvent::*;
    match event {
        Connected => "desklink-link-symbolic",
        Disconnected => "desklink-link-off-symbolic",
        ScreenViewStarted | ScreenControlStarted | ScreenSessionEnded => {
            "desklink-desktop-windows-symbolic"
        }
        TerminalAttached | TerminalDetached => "desklink-terminal-symbolic",
        PasswordRejected | UnlockRefused => "desklink-warning-symbolic",
        SessionsEnded => "desklink-stop-circle-symbolic",
        Route => "desklink-public-symbolic",
        SettingsChanged => "desklink-settings-symbolic",
        UnlockedByPhone => "desklink-lock-open-symbolic",
        Paired | Unpaired => "desklink-devices-symbolic",
        Unreachable => "desklink-warning-symbolic",
    }
}

/// "Today", "Yesterday", a weekday within the week, else the date.
pub(super) fn day_label(now: &glib::DateTime, when: &glib::DateTime) -> String {
    let midnight = |time: &glib::DateTime| {
        let (year, month, day) = time.ymd();
        glib::DateTime::from_local(year, month, day, 0, 0, 0.0).ok()
    };
    let days = match (midnight(now), midnight(when)) {
        // Rounded, so a day with a daylight-saving change still counts as one.
        (Some(today), Some(then)) => (today.difference(&then).as_seconds() + 43_200) / 86_400,
        _ => i64::MAX,
    };
    let format = match days {
        0 => return "Today".to_string(),
        1 => return "Yesterday".to_string(),
        2..=6 => "%A",
        _ => "%e %B",
    };
    when.format(format)
        .map(|text| text.trim().to_string())
        .unwrap_or_default()
}

/// "Just now", "12 min ago" and "3 h ago" for the last few hours, else the
/// clock time.
pub(super) fn time_label(now: &glib::DateTime, when: &glib::DateTime) -> String {
    let seconds = now.difference(when).as_seconds();
    match seconds {
        ..60 => "Just now".to_string(),
        60..3600 => format!("{} min ago", seconds / 60),
        3600..14400 => format!("{} h ago", seconds / 3600),
        _ => when
            .format("%H:%M")
            .map(|text| text.to_string())
            .unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(year: i32, month: i32, day: i32, hour: i32, minute: i32) -> glib::DateTime {
        glib::DateTime::from_local(year, month, day, hour, minute, 0.0).unwrap()
    }

    #[test]
    fn history_days_read_as_today_yesterday_then_dates() {
        let now = at(2026, 10, 20, 9, 0);
        assert_eq!(day_label(&now, &at(2026, 10, 20, 0, 5)), "Today");
        assert_eq!(day_label(&now, &at(2026, 10, 19, 23, 50)), "Yesterday");
        assert_eq!(day_label(&now, &at(2026, 10, 16, 12, 0)), "Friday");
        assert_eq!(day_label(&now, &at(2026, 10, 1, 12, 0)), "1 October");
        // Across a new year, yesterday is still yesterday.
        assert_eq!(
            day_label(&at(2027, 1, 1, 9, 0), &at(2026, 12, 31, 22, 0)),
            "Yesterday"
        );
    }

    #[test]
    fn recent_history_times_are_relative_and_older_ones_are_clock_times() {
        let now = at(2026, 10, 20, 15, 0);
        assert_eq!(time_label(&now, &at(2026, 10, 20, 14, 59)), "1 min ago");
        assert_eq!(time_label(&now, &now), "Just now");
        assert_eq!(time_label(&now, &at(2026, 10, 20, 12, 30)), "2 h ago");
        assert_eq!(time_label(&now, &at(2026, 10, 20, 8, 5)), "08:05");
    }
}

#[cfg(test)]
mod page_tests {
    #[test]
    fn history_lists_two_hundred_at_a_time() {
        assert_eq!(super::PAGE, 200);
    }
}
