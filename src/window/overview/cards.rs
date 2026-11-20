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

/// The Files widget: the Bucket's summary line and live bar, its three
/// newest items as aligned rows, and Add files. The Bucket page owns the
/// pieces (`bucket::overview_card`); they are taken apart here and set in the
/// widget's frame, which gives them one head like the others.
pub(super) fn files_card(device: &DeviceView) -> gtk::Box {
    let source = crate::window::bucket::overview_card(device);
    let body = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(10)
        .build();
    let mut link: Option<gtk::Button> = None;
    let mut on = false;
    if let Some(head) = source.first_child().and_downcast::<gtk::Box>() {
        // The head is [icon, words(title, summary), what comes at the end].
        let words = head
            .first_child()
            .and_then(|icon| icon.next_sibling())
            .and_downcast::<gtk::Box>();
        let mut ends = Vec::new();
        let mut next = words.as_ref().and_then(|w| w.next_sibling());
        while let Some(end) = next {
            next = end.next_sibling();
            ends.push(end);
        }
        for end in &ends {
            head.remove(end);
        }
        if let Some(summary) = words.as_ref().and_then(|w| w.last_child()) {
            if let Some(words) = words.as_ref() {
                words.remove(&summary);
            }
            summary.add_css_class("home-files-summary");
            body.append(&summary);
        }
        // One end widget is the link (Open, Set up); the Bucket's question
        // (Not now, Turn on) is two, and stays with the words.
        match ends.len() {
            // The Bucket's own link is its page's: ours is the widgets' one.
            1 => link = ends.pop().map(|_| page_button("", "files")),
            _ => {
                let asking = gtk::Box::builder().spacing(8).build();
                for end in &ends {
                    asking.append(end);
                }
                body.append(&asking);
            }
        }
    }
    let mut next = source.first_child().and_then(|head| head.next_sibling());
    while let Some(part) = next {
        next = part.next_sibling();
        source.remove(&part);
        if part.has_css_class("bucket-recent") {
            on = true;
            align_file_rows(&part);
        }
        body.append(&part);
    }
    if on {
        let add = button(
            ButtonKind::Primary,
            "Add files",
            Some("desklink-add-symbolic"),
        );
        add.set_halign(gtk::Align::Start);
        add.set_valign(gtk::Align::End);
        add.set_vexpand(true);
        let id = device.id.clone();
        add.connect_clicked(move |button| add_to_bucket(button, &id));
        body.append(&add);
    }
    // Off: the one line says so and the one action sits right under it (not
    // a link far away in the head with an empty card below).
    if !on && link.is_some() {
        link = None;
        let set_up = button(ButtonKind::Tonal, "Set up Files", None);
        set_up.set_halign(gtk::Align::Start);
        set_up.set_valign(gtk::Align::Start);
        set_up.set_action_name(Some("win.show-page"));
        set_up.set_action_target_value(Some(&"files".to_variant()));
        body.append(&set_up);
    }
    if let Some(link) = link.as_ref() {
        link.set_label("Open");
    }
    let card = widget_card(
        Head {
            icon: "desklink-folder-symbolic",
            tone: "blue",
            title: "Files",
            count: None,
            subtitle: "",
            end: link.as_ref().map(|link| link.upcast_ref()),
            stale: false,
        },
        &body,
    );
    // The Bucket takes drops on the card (the source's own handler was on
    // the card it came in).
    card.add_css_class("home-card-files");
    card
}

/// Add files: the picker, then into the top of `device`'s Bucket.
fn add_to_bucket(anchor: &gtk::Button, device: &str) {
    let Some(root) = anchor.root().and_downcast::<gtk::Window>() else {
        return;
    };
    let device = device.to_string();
    let dialog = gtk::FileDialog::builder()
        .title("Add files to the Bucket")
        .modal(true)
        .build();
    dialog.open_multiple(Some(&root), gtk::gio::Cancellable::NONE, move |result| {
        if let Ok(files) = result {
            let paths: Vec<std::path::PathBuf> = files
                .iter::<gtk::gio::File>()
                .flatten()
                .filter_map(|file| file.path())
                .collect();
            if !paths.is_empty() {
                crate::device_links::folders::import(&device, paths, "");
            }
        }
    });
}

/// A file row's tile: one size for every row.
pub(super) const FILE_TILE_PX: i32 = 36;
/// No file row is taller than this.
#[cfg(test)]
pub(super) const FILE_ROW_MAX_PX: i32 = 44;

/// Lays the rows of the recent-files list out the same way: the type's tile
/// at one fixed size and one x (the glyph's expand made some tiles
/// stretch), the name left-aligned at one x and cut in the middle, the
/// source ("From this computer") whole, muted, on a line under the name.
pub(super) fn align_file_rows(list: &gtk::Widget) {
    let mut row = list.first_child();
    while let Some(current) = row {
        row = current.next_sibling();
        let (Some(tile), Some(name), Some(source)) = (
            current.first_child(),
            current.first_child().and_then(|t| t.next_sibling()),
            current.last_child(),
        ) else {
            continue;
        };
        if !tile.has_css_class("home-file-tile") {
            continue;
        }
        tile.set_halign(gtk::Align::Start);
        tile.set_valign(gtk::Align::Center);
        tile.set_hexpand(false);
        tile.set_size_request(FILE_TILE_PX, FILE_TILE_PX);
        if let Some(glyph) = tile.first_child() {
            // A folder (the blue tile) has no extension to guess a type from:
            // it wears the folder glyph, never the unknown-file one.
            if tile.has_css_class("dl-tint-blue") {
                if let Some(image) = glyph.downcast_ref::<gtk::Image>() {
                    image.set_icon_name(Some("desklink-folder-symbolic"));
                }
            }
            glyph.set_hexpand(true);
            glyph.set_halign(gtk::Align::Center);
        }
        if let Some(label) = name.downcast_ref::<gtk::Label>() {
            label.set_xalign(0.0);
            label.set_halign(gtk::Align::Fill);
            label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
            label.set_width_chars(8);
            label.set_hexpand(true);
        }
        // The source goes on a second muted line under the name, whole: the
        // row's width is for the name (cut in the middle, tooltip), never for
        // "This com...".
        if let (Some(row), Some(name), Some(source)) = (
            current.downcast_ref::<gtk::Box>(),
            name.downcast_ref::<gtk::Label>(),
            source.downcast_ref::<gtk::Label>(),
        ) {
            let words = source.label().to_string();
            let stack = gtk::Box::builder()
                .orientation(gtk::Orientation::Vertical)
                .valign(gtk::Align::Center)
                .hexpand(true)
                .build();
            row.remove(name);
            row.remove(source);
            name.set_tooltip_text(Some(&name.label()));
            stack.append(name);
            source.set_xalign(0.0);
            source.set_halign(gtk::Align::Start);
            source.set_hexpand(false);
            source.remove_css_class("text-faint");
            source.add_css_class("dl-secondary");
            source.set_tooltip_text(Some(&words));
            stack.append(source);
            row.append(&stack);
        }
        current.set_size_request(-1, FILE_TILE_PX);
    }
}

/// A tinted square with `icon`: a widget's mark, one size everywhere.
pub(super) fn icon_tile(icon: &str, tone: &str) -> gtk::Box {
    let tile = gtk::Box::builder()
        .halign(gtk::Align::Start)
        .valign(gtk::Align::Center)
        .hexpand(false)
        .css_classes([
            "dl-tint-square",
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
    row.append(&icon_tile(head.icon, head.tone));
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
            let status = ellipsized(
                &terminal_status(info, device),
                &["dl-secondary", "caption"],
            );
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
            icon: "desklink-terminal-symbolic",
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

/// "1 open", "2 open · 1 shared with Pixel 9".
pub(super) fn terminals_words(open: usize, shared: usize, phone: &str) -> String {
    let mut words = format!("{open} open");
    if shared > 0 {
        words.push_str(&format!(" · {shared} shared with {phone}"));
    }
    words
}

/// At most 200 characters of one line, so a huge copy cannot stretch a row.
pub(in crate::window) fn preview_line(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default();
    match line.char_indices().nth(200) {
        Some((at, _)) => format!("{}…", &line[..at]),
        None => line.to_string(),
    }
}

/// The Notifications widget: the newest three, each with Reply when the
/// phone takes one; or why there is nothing.
pub(super) fn notifications_card(device: &DeviceView) -> gtk::Box {
    let shown = crate::device_links::config::app_settings().shows_notifications(&device.id);
    let count = (shown && !device.notifications.is_empty())
        .then(|| format!("{} new", device.notifications.len()));
    let subtitle = if !shown {
        "Hidden on this computer".to_string()
    } else {
        crate::window::last_seen_words(device).unwrap_or_default()
    };
    let body = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["dl-flat-list"])
        .build();
    if shown && !device.notifications.is_empty() {
        for newest in device.notifications.iter().take(4) {
            // The app's avatar at the top, then the heading, two lines of
            // the words and Reply under them (never centred beside them).
            let row = gtk::Box::builder()
                .spacing(12)
                .css_classes(["dl-flat-row"])
                .build();
            row.append(&super::avatar::avatar(newest));
            let words = gtk::Box::builder()
                .orientation(gtk::Orientation::Vertical)
                .spacing(2)
                .hexpand(true)
                .build();
            // The title on its own line (cut only when it is really long,
            // with a tooltip), then the app and the age muted under it.
            let (title, dim) = crate::window::notifications::heading_parts(
                newest,
                &gtk::glib::DateTime::now_local().ok(),
            );
            let heading = ellipsized(&title, &["heading"]);
            heading.set_xalign(0.0);
            heading.set_tooltip_text(Some(&title));
            words.append(&heading);
            if !dim.is_empty() {
                let dim = ellipsized(&dim, &["dl-secondary", "caption"]);
                dim.set_xalign(0.0);
                words.append(&dim);
            }
            words.append(&crate::window::notifications::body_label(newest, 3));
            row.append(&words);
            // Away, Reply could not be sent: it is left out, not greyed.
            if newest.request_reply_id.is_some() && !phone_away(device) {
                let reply = button(ButtonKind::Text, "Reply", Some("desklink-reply-symbolic"));
                reply.set_halign(gtk::Align::Start);
                reply.add_css_class("dl-note-action");
                // Replies go to the phone: only while it is connected.
                reply.set_sensitive(device.feature_transport_ready);
                let id = newest.id.clone();
                reply.connect_clicked(move |button| {
                    if let Some(window) = button.root().and_downcast::<DesklinkWindow>() {
                        window.show_page("notifications");
                        if let Some(page) = window.imp().notifications.borrow().as_ref() {
                            page.open_reply(&id);
                        }
                    }
                });
                words.append(&reply);
            }
            body.append(&row);
        }
    } else if shown {
        body.append(&empty_note(&format!(
            "{}'s notifications show up here.",
            device.name
        )));
    } else {
        body.append(&empty_note(&format!(
            "Notifications from {} are turned off.",
            device.name
        )));
        let turn_on = button(ButtonKind::Tonal, "Turn on", None);
        turn_on.set_halign(gtk::Align::Start);
        turn_on.set_action_name(Some("win.show-page"));
        turn_on.set_action_target_value(Some(&"settings".to_variant()));
        body.append(&turn_on);
    }
    let link = page_button("View all", "notifications");
    let card = widget_card(
        Head {
            icon: "desklink-notifications-symbolic",
            tone: "green",
            title: "Notifications",
            count: count.as_deref(),
            subtitle: &subtitle,
            end: Some(link.upcast_ref()),
            stale: shown && !device.feature_transport_ready,
        },
        &body,
    );
    card.add_css_class("home-card-notifications");
    card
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
