//! Home's cards: the live strip, the columns, files, terminals and
//! notifications cards, and transfer progress.
//!
//! Sibling edges: none (the parent's helpers).

use super::*;

/// "Pixel 9 is using this computer · viewing your screen · since 14:02",
/// with End all, which asks first.
pub(super) fn live_strip(
    daemon: &DaemonHandle,
    device: &DeviceView,
    summary: &str,
    since: Option<&str>,
) -> gtk::Box {
    let headline = if device.desktop_extended {
        format!("{} is a second display", device.name)
    } else {
        format!("{} is using this computer", device.name)
    };
    let strip = banner(
        BannerKind::Live,
        "desklink-mobile-screen-share-symbolic",
        &headline,
        Some(&live_detail(summary, since)),
    );
    // A second display (F2) is placed with the desktop's display settings.
    if device.desktop_extended && gtk::glib::find_program_in_path("gnome-control-center").is_some()
    {
        let arrange = button(ButtonKind::Outline, "Arrange…", None);
        arrange.set_tooltip_text(Some("Place the device's display beside this screen"));
        arrange.connect_clicked(|_| crate::window::guide::open_display_settings());
        strip.add_action(&arrange);
    }
    // Its speaker toggle (F1): this computer's sound to the phone too.
    if device.desktop_session != DesktopSession::None {
        let on = crate::window::sound::is_on(device, "desk-sound");
        let label = if on {
            "Stop sending this computer's sound"
        } else {
            "Play this computer's sound on the device"
        };
        let sound = kit_icon_button(
            if on {
                "desklink-volume-up-symbolic"
            } else {
                "desklink-volume-mute-symbolic"
            },
            label,
        );
        crate::window::sound::toggle(daemon, device, "desk-sound", &sound);
        strip.add_action(&sound);
    }
    let end = button(ButtonKind::Danger, "End all", None);
    end.set_tooltip_text(Some("End the device's sessions on this computer"));
    let (daemon, id, name) = (daemon.clone(), device.id.clone(), device.name.clone());
    // Cutting the phone off loses nothing (the terminals keep running and
    // it can start again), so it happens at once, and the toast says so.
    end.connect_clicked(move |button| {
        daemon.send(DaemonCommand::EndPhoneSessions(Some(id.clone())));
        toast_from(
            button,
            &format!("Ended {name}'s sessions. The terminals keep running"),
        );
    });
    strip.add_action(&end);
    strip.root
}

/// "Viewing your screen · since 14:02": the summary with a capital.
pub(super) fn live_detail(summary: &str, since: Option<&str>) -> String {
    let mut detail = summary.to_string();
    if let Some(first) = detail.get(..1) {
        detail = first.to_uppercase() + &detail[1..];
    }
    if let Some(since) = since.filter(|since| !since.is_empty()) {
        detail.push_str(&format!(" · since {since}"));
    }
    detail
}

/// A paired phone that was reset or reinstalled: said once, with Pair again
/// (asks the new identity to pair; pairing replaces this record) and Remove.
pub(super) fn reinstalled_row(daemon: &DaemonHandle, device: &DeviceView) -> gtk::Box {
    let banner = banner(
        BannerKind::Warn,
        "desklink-link-off-symbolic",
        &format!("{} was reset or reinstalled", device.name),
        Some(&format!(
            "A new {0} answers at its address, so this pairing cannot connect. Pair again to use it (this old pairing is then replaced), or remove it.",
            device.name
        )),
    );
    let pair = button(ButtonKind::Tonal, "Pair again", None);
    if let Some(new_id) = device.reinstalled_as.clone() {
        let daemon = daemon.clone();
        pair.connect_clicked(move |button| {
            daemon.send(crate::device_links::daemon::DaemonCommand::RequestPair(
                new_id.clone(),
            ));
            if let Some(window) = button.root().and_downcast::<DesklinkWindow>() {
                window.select_device(&new_id);
            }
        });
    }
    banner.add_action(&pair);
    let remove = button(ButtonKind::Danger, "Remove", None);
    {
        let (daemon, device) = (daemon.clone(), device.clone());
        remove.connect_clicked(move |button| {
            crate::window::prefs::ask_remove(button, &daemon, &device);
        });
    }
    banner.add_action(&remove);
    banner.root
}

/// Reachable, the encrypted connection still being set up.
pub(super) fn reconnecting_row(device: &DeviceView) -> gtk::Box {
    banner(
        BannerKind::Info,
        "desklink-refresh-symbolic",
        &format!("Connecting to {}", device.name),
        Some("Setting up a secure connection. This takes a few seconds."),
    )
    .root
}

/// A text button that opens page `name`: "View all", "Open".
pub(super) fn page_button(label: &str, name: &str) -> gtk::Button {
    let button = button(ButtonKind::Text, label, None);
    button.set_valign(gtk::Align::Center);
    button.set_action_name(Some("win.show-page"));
    button.set_action_target_value(Some(&name.to_variant()));
    button
}

/// How a line of terminal output is coloured in the preview.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LineKind {
    Prompt,
    Error,
    Dim,
    Plain,
}

impl LineKind {
    fn class(self) -> &'static str {
        match self {
            LineKind::Prompt => "home-term-prompt",
            LineKind::Error => "home-term-error",
            LineKind::Dim => "home-term-dim",
            LineKind::Plain => "home-term-plain",
        }
    }
}

/// A shell prompt line is green, a failure coral, a bare or empty line dim.
pub(super) fn line_kind(line: &str) -> LineKind {
    let head: String = line.chars().take(60).collect();
    let lower = line.to_lowercase();
    if lower.contains("error") || lower.contains("fatal") || lower.contains("panic") {
        LineKind::Error
    } else if head.contains("$ ")
        || head.contains("❯")
        || head.contains("➜")
        || head.trim_end().ends_with('$')
        || head.trim_end().ends_with('#')
    {
        LineKind::Prompt
    } else if line.trim().len() < 2 {
        LineKind::Dim
    } else {
        LineKind::Plain
    }
}

/// The newest terminal's last lines, as the preview shows them.
pub(super) fn term_lines(info: &crate::device_links::pty::registry::SessionInfo) -> Vec<String> {
    let (mut lines, _) = crate::terminal_previews::preview(info);
    let extra = lines.len().saturating_sub(TERM_LINES);
    lines.drain(..extra);
    lines
}

/// `lines` cut or filled with empty ones to exactly `count`.
pub(super) fn padded_lines(mut lines: Vec<String>, count: usize) -> Vec<String> {
    lines.truncate(count);
    lines.resize(count, " ".to_string());
    lines
}

/// The preview line's label, set in place: its words and its colour.
pub(super) fn set_term_line(label: &gtk::Label, line: &str) {
    if label.label() != line {
        label.set_label(line);
        label.set_css_classes(&["mono", LineKind::class(line_kind(line))]);
    }
}

/// How many lines the mini terminal shows.
pub(super) const TERM_LINES: usize = 4;

/// At most 200 characters of one line, so a huge copy cannot stretch a row.
pub(in crate::window) fn preview_line(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default();
    match line.char_indices().nth(200) {
        Some((at, _)) => format!("{}…", &line[..at]),
        None => line.to_string(),
    }
}

/// One friendly line for an empty widget (its one button follows it).
pub(super) fn empty_note(words: &str) -> gtk::Label {
    wrapped(words, &["dl-secondary", "home-empty"])
}

pub(super) fn transfer_progress(daemon: &DaemonHandle, device: &DeviceView) -> Option<gtk::Box> {
    let row = crate::window::transfers::rows(daemon)
        .into_iter()
        .find(|row| crate::window::transfers::row_belongs(row, &device.id))?;
    let progress = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .margin_top(4)
        .build();
    let line = gtk::Box::builder().spacing(8).build();
    line.append(
        &gtk::Image::builder()
            .icon_name(if row.incoming {
                "desklink-arrow-downward-symbolic"
            } else {
                "desklink-arrow-upward-symbolic"
            })
            .css_classes(["text-dim"])
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build(),
    );
    // The middle goes, so the kind of file at the end stays.
    let name = ellipsized(&row.name, &["mono"]);
    name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    name.set_hexpand(true);
    line.append(&name);
    let label = text(&progress_words(&row), &["caption", "text-dim"]);
    label.set_widget_name("overview-transfer-label");
    line.append(&label);
    progress.append(&line);
    let bar = crate::window::ui_kit::progress(0.0);
    bar.set_widget_name("overview-transfer-bar");
    bar.update_property(&[gtk::accessible::Property::Label(&row.name)]);
    if let Some(fraction) = crate::window::transfers::fraction(&row) {
        bar.set_fraction(fraction);
    }
    progress.append(&bar);
    Some(progress)
}

/// "42% · sending", or "Preparing…".
pub(super) fn progress_words(row: &TransferRow) -> String {
    match crate::window::transfers::fraction(row) {
        Some(fraction) => format!(
            "{}% · {}",
            (fraction * 100.0).round() as u32,
            if row.incoming { "receiving" } else { "sending" }
        ),
        None => "Preparing…".to_string(),
    }
}
