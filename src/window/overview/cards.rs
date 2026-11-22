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
        arrange.set_tooltip_text(Some("Place the phone's display beside this screen"));
        arrange.connect_clicked(|_| crate::window::guide::open_display_settings());
        strip.add_action(&arrange);
    }
    // Its speaker toggle (F1): this computer's sound to the phone too.
    if device.desktop_session != DesktopSession::None {
        let on = crate::window::sound::is_on(device, "desk-sound");
        let label = if on {
            "Stop sending this computer's sound"
        } else {
            "Play this computer's sound on the phone"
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
    end.set_tooltip_text(Some("End the phone's sessions on this computer"));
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

/// A quiet square with `icon`: a widget's mark, one size everywhere. Neutral
/// (`dl-tile-neutral`): colour on Home is for status and the one primary action.
pub(super) fn icon_tile(icon: &str, tone: &str) -> gtk::Box {
    let tile = gtk::Box::builder()
        .halign(gtk::Align::Start)
        .valign(gtk::Align::Center)
        .hexpand(false)
        .css_classes([
            "dl-tint-square",
            "dl-tile-neutral",
            "home-widget-tile",
            &format!("dl-tint-{tone}"),
        ])
        .build();
    tile.append(
        &gtk::Image::builder()
            .icon_name(icon)
            .hexpand(true)
            .halign(gtk::Align::Center)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build(),
    );
    tile
}

/// A widget of Home: a card (radius 18, a faint wash of its feature's tint)
/// with a head (the tinted icon tile, the title, an optional count pill, and
/// one link at the end), an optional dim line under it, and `body`, which
/// takes the rest of the height so the widgets of a row are alike. Dimmed
/// while what it shows is the last known (`stale`).
pub(super) struct Head<'a> {
    pub icon: &'a str,
    pub tone: &'a str,
    pub title: &'a str,
    pub count: Option<&'a str>,
    pub subtitle: &'a str,
    pub end: Option<&'a gtk::Widget>,
    pub stale: bool,
}

pub(super) fn widget_card(head: Head, body: &impl IsA<gtk::Widget>) -> gtk::Box {
    let card = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(10)
        .css_classes(["home-widget", &format!("wash-{}", head.tone)])
        .build();
    if head.stale {
        card.add_css_class("stale");
    }
    let row = gtk::Box::builder()
        .spacing(10)
        .css_classes(["home-widget-head"])
        .build();
    // Home's cards carry no icon (an empty `icon`), as on the phone.
    if !head.icon.is_empty() {
        row.append(&icon_tile(head.icon, head.tone));
    }
    let title = ellipsized(head.title, &["home-widget-title"]);
    title.set_valign(gtk::Align::Center);
    title.set_accessible_role(gtk::AccessibleRole::Heading);
    title.update_property(&[gtk::accessible::Property::Level(2)]);
    row.append(&title);
    if let Some(count) = head.count {
        let pill = text(count, &["home-count-pill"]);
        pill.set_valign(gtk::Align::Center);
        row.append(&pill);
    }
    row.append(&gtk::Box::builder().hexpand(true).build());
    if let Some(end) = head.end {
        end.add_css_class("dl-end-link");
        row.append(end);
    }
    card.append(&row);
    if !head.subtitle.is_empty() {
        let line = ellipsized(head.subtitle, &["dl-secondary", "caption"]);
        line.set_tooltip_text(Some(head.subtitle));
        card.append(&line);
    }
    let body = body.as_ref();
    body.set_vexpand(true);
    card.append(body);
    card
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

/// How many terminals the card shows (three to a row, more wrap).
const TERMINALS_SHOWN: usize = 6;

/// The Terminals card: one small dark preview per open terminal (its name and
/// where it is above it, the last lines coloured below; a click opens it),
/// New terminal; or one line and the button when none is open.
pub(super) fn terminals_card(win: &DesklinkWindow, device: &DeviceView) -> gtk::Box {
    let sessions = crate::terminal_previews::sessions();
    let body = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .build();
    if sessions.is_empty() {
        body.append(&empty_note(
            "No terminals open. Start one and a live preview shows here.",
        ));
    } else {
        let grid = gtk::FlowBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .homogeneous(true)
            .min_children_per_line(1)
            .max_children_per_line(3)
            .column_spacing(12)
            .row_spacing(12)
            .build();
        grid.set_widget_name("terminal-previews");
        for info in sessions.iter().take(TERMINALS_SHOWN) {
            let cell = gtk::Box::builder()
                .orientation(gtk::Orientation::Vertical)
                .spacing(6)
                .build();
            let head = gtk::Box::builder().spacing(8).build();
            let name = ellipsized(
                &crate::terminal_previews::display_title(&info.title),
                &["heading"],
            );
            name.set_hexpand(true);
            name.set_xalign(0.0);
            head.append(&name);
            let status = ellipsized(&terminal_status(info, device), &["dl-secondary", "caption"]);
            status.set_xalign(1.0);
            head.append(&status);
            cell.append(&head);
            let screen = gtk::Box::builder()
                .orientation(gtk::Orientation::Vertical)
                .spacing(2)
                .css_classes(["home-term"])
                .build();
            // Terminal output reads left to right in any language.
            screen.set_direction(gtk::TextDirection::Ltr);
            // Always the same number of lines, so the card keeps its height
            // and each is refreshed in place (`refresh_in_place`).
            for (index, line) in padded_lines(term_lines(info), TERM_LINES)
                .iter()
                .enumerate()
            {
                let label = ellipsized(line, &["mono", LineKind::class(line_kind(line))]);
                label.set_widget_name(&format!("strip-line:{}:{index}", info.id));
                screen.append(&label);
            }
            let open = gtk::Button::builder()
                .child(&screen)
                .css_classes(["term-strip", "home-term-open"])
                .build();
            open.update_property(&[gtk::accessible::Property::Label(&format!(
                "Open the {} terminal",
                crate::terminal_previews::display_title(&info.title)
            ))]);
            let (window, id) = (win.downgrade(), info.id.clone());
            open.connect_clicked(move |_| {
                if let Some(window) = window.upgrade() {
                    window.show_page("terminals");
                    if let Some(page) = window.imp().terminals.borrow().as_ref() {
                        page.open_detail(&window, &id);
                    }
                }
            });
            cell.append(&open);
            grid.append(&cell);
            if let Some(child) = cell.parent() {
                child.set_focusable(false);
            }
        }
        body.append(&grid);
    }
    let new = button(
        ButtonKind::Tonal,
        "New terminal",
        Some("desklink-add-symbolic"),
    );
    new.set_halign(gtk::Align::Start);
    new.set_action_name(Some("win.new-terminal"));
    new.set_action_target_value(Some(&"shell".to_variant()));
    body.append(&new);
    let link = page_button("View all", "terminals");
    let card = widget_card(
        Head {
            icon: "",
            tone: "purple",
            title: "Terminals",
            count: None,
            subtitle: "",
            end: Some(link.upcast_ref()),
            stale: false,
        },
        &body,
    );
    card.add_css_class("home-card-terminals");
    card
}

/// Where a terminal is: "Ended · exit 0", "Open on Pixel 9" or "Only on
/// this computer".
pub(super) fn terminal_status(
    info: &crate::device_links::pty::registry::SessionInfo,
    device: &DeviceView,
) -> String {
    match info.exit_status {
        Some(code) => format!("Ended · exit {code}"),
        None if attached_devices(&info.id).contains(&device.id) => {
            format!("Open on {}", device.name)
        }
        None => "Only on this computer".to_string(),
    }
}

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
