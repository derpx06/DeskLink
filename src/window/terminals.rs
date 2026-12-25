//! The Terminals page: every shared terminal at this computer as a card in a
//! grid (3, 2 or 1 a line by width): a tinted terminal tile, its name and where
//! it started, a status pill, and a mini terminal with its last lines of
//! output in colour; searchable. A click anywhere on the card opens the
//! terminal's detail: a slim bar (All terminals, the name, the size, Open in
//! terminal window, End) over the live terminal, and a side panel of who has
//! it open. New terminal (with its "Start in" folders) is in the header bar.
//!
//! The status words are the ONE list both apps use ([`status_for`]; the
//! phone's Terminals tab says the same): "Open on <phone>" (the phone has it
//! open), "Only on this computer", "Waiting for your input", "Ended" and
//! "Exited (n)"; the desk adds "Open on another device" for a phone that is
//! not the one on screen.
//!
//! Output is refreshed in place each second; the list and the detail's side
//! panel are rebuilt only when sessions or attachments change, and the search
//! entry lives outside both, so typing in it is never interrupted.
//!
//! The detail's screen is a real terminal (`terminal_view`, VTE): it is built
//! once per opened session and never rebuilt, so typing in it is never cut
//! off. Built without the `vte` feature it is the read-only preview, drawn at
//! the session's own width (scrolled sideways, never re-wrapped).

use std::cell::RefCell;

use adw::prelude::*;
use adw::subclass::prelude::*;

use super::ui_kit::{self, ButtonKind, Status};
use super::{confirm, ellipsized, named_widgets, text, toast_from, wrapped, DesklinkWindow};
use crate::device_links::daemon::DaemonCommand;
use crate::device_links::device::DeviceView;
use crate::device_links::pty::registry::SessionInfo;
use crate::device_links::webrtc::terminal_bridge::{
    attached_devices, end_device_sessions, set_public,
};
use crate::terminal_previews::{
    display_title, screen_lines, screen_view, sessions, started, waiting_for_input, CARD_LINES,
};
use crate::terminal_spans::{self as spans, Span};
use crate::window::ui_kit::presence_dot;

/// The keys of the Terminals page's terminal while it has focus (every other
/// Ctrl key is the program's). Listed in the shortcuts dialog;
/// `terminal_view::key_route` is tested against them.
#[cfg(test)]
pub(crate) const TERMINAL_ACCELS: [(&str, &str); 4] = [
    ("Find anything", "<control><shift>k"),
    ("Copy", "<control><shift>c"),
    ("Paste", "<control><shift>v"),
    ("Leave the terminal", "<control>Tab"),
];

/// How many lines the detail's preview shows.
#[cfg_attr(feature = "vte", allow(dead_code))]
const DETAIL_LINES: usize = 60;

/// What a terminal's state says, in words and as a status (a shape and a
/// colour, never colour alone). One list for both apps: the phone's pill
/// uses the same five phrases.
///
/// A program that finished is "Ended" (exit 0) or "Exited (n)"; one that is
/// waiting at a prompt for the person says so first; otherwise who has it
/// open. `phone` is the selected phone's name.
pub(crate) fn status_for(
    exit_status: Option<u32>,
    waiting: bool,
    open_here: bool,
    open_elsewhere: bool,
    phone: &str,
) -> (Status, String) {
    match exit_status {
        Some(0) => (Status::Idle, "Ended".to_string()),
        Some(status) => (Status::Err, format!("Exited ({status})")),
        None if waiting => (Status::Warn, "Waiting for your input".to_string()),
        None if open_here => (Status::Live, format!("Open on {phone}")),
        None if open_elsewhere => (Status::Live, "Open on another device".to_string()),
        None => (Status::Idle, "Only on this computer".to_string()),
    }
}

/// A row's one line of output: the last line of what the program printed
/// (a shell's bare prompt under it is skipped, it says nothing), tabs and runs
/// of spaces squeezed; the prompt itself when that is all there is; or the
/// words for a session that printed nothing.
fn preview_line(lines: &[String]) -> String {
    let squeezed: Vec<String> = lines
        .iter()
        .rev()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|line| !line.is_empty())
        .collect();
    squeezed
        .iter()
        .find(|line| !line.ends_with(['$', '#', '%', '>', '\u{276f}', '\u{279c}']))
        .or_else(|| squeezed.first())
        .cloned()
        .unwrap_or_else(|| "No output yet".to_string())
}

/// The tint of a card's terminal tile: blue while a phone has it, amber when it
/// waits for the person, pink when it failed, grey when it ended, green when
/// it runs only here. Never the only sign of the state: the pill says it.
fn tile_tint(exit_status: Option<u32>, status: Status) -> &'static str {
    match (exit_status, status) {
        (Some(0), _) => "dl-tint-grey",
        (Some(_), _) => "dl-tint-pink",
        (None, Status::Warn) => "dl-tint-amber",
        (None, Status::Live) => "dl-tint-blue",
        _ => "dl-tint-green",
    }
}

/// What a screen reader hears of a card: "Terminal Shell, only on this
/// computer, last output: ls".
fn card_label(title: &str, state: &str, line: &str) -> String {
    let mut chars = state.chars();
    let state = chars
        .next()
        .map(|first| first.to_lowercase().chain(chars).collect::<String>())
        .unwrap_or_default();
    format!("Terminal {title}, {state}, last output: {line}")
}

/// Fills a card's mini terminal: one label a line, the colours of the output
/// (plain in high contrast), the prompt accented, a block cursor after the last
/// line of a terminal that runs, the words "No output yet" for a quiet one.
fn fill_screen(screen: &gtk::Box, lines: &[Vec<Span>], running: bool, colour: bool) {
    let mut label = screen.first_child();
    for slot in 0..CARD_LINES {
        let Some(current) = label.and_downcast::<gtk::Label>() else {
            break;
        };
        label = current.next_sibling();
        let mut markup = match lines.get(slot) {
            Some(line) => spans::markup(line, colour),
            None if lines.is_empty() && slot == 0 => {
                "<span alpha=\"65%\">No output yet</span>".to_string()
            }
            None => String::new(),
        };
        if running && !lines.is_empty() && slot + 1 == lines.len() {
            markup.push_str(if colour {
                "<span foreground=\"#86d3a8\"> \u{2588}</span>"
            } else {
                " \u{2588}"
            });
        }
        if markup.is_empty() {
            markup.push(' ');
        }
        if current.label() != markup {
            current.set_markup(&markup);
        }
    }
}

/// Whether the preview may use colour (not in high contrast).
fn preview_colour() -> bool {
    !adw::StyleManager::default().is_high_contrast()
}

/// Whether a session's name matches the search words (case-insensitively,
/// by what the row shows or the raw shell name).
fn matches_query(title: &str, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    query.is_empty()
        || display_title(title).to_lowercase().contains(&query)
        || title.to_lowercase().contains(&query)
}

/// The no-match state's words.
fn no_match_title(query: &str) -> String {
    ui_kit::search::nothing_matches(query)
}

/// The open detail's parts: the screen stays, the bar's words and the side
/// panel are refilled.
#[derive(Debug)]
struct Detail {
    id: String,
    title: gtk::Label,
    size: gtk::Label,
    side: gtk::Box,
    /// One chip per session over the panel, the open one chosen.
    tabs: gtk::Box,
    /// The panel's foot: who shares it and who holds the size.
    note: gtk::Label,
    dot: gtk::Box,
    use_desk: gtk::Button,
    #[cfg(feature = "vte")]
    terminal: super::terminal_view::TerminalView,
}

#[derive(Debug)]
pub(super) struct Page {
    pub(super) root: gtk::Widget,
    stack: gtk::Stack,
    search: gtk::SearchEntry,
    detach: gtk::Button,
    /// The header's action: New terminal, with its folder menu (its words go
    /// on a compact window, the icon and the tooltip stay).
    new_button: adw::SplitButton,
    new_words: adw::ButtonContent,
    list: gtk::FlowBox,
    note: gtk::Label,
    /// "Terminal access is off for <phone>", over a list of sessions.
    access: ui_kit::banner::Banner,
    /// No sessions: start one (or, access off, why the phone cannot).
    empty: super::clipboard::EmptyState,
    off: super::clipboard::EmptyState,
    /// "Open Settings" on the banner and on the empty page: hidden when the peer cannot open terminals at all.
    settings_buttons: [gtk::Button; 4],
    /// A search that finds nothing.
    none: super::clipboard::EmptyState,
    detail: gtk::Box,
    /// The terminal the detail shows.
    detail_id: RefCell<Option<String>>,
    /// The selected device: id and name.
    device: RefCell<(String, String)>,
    key: RefCell<String>,
    detail_key: RefCell<String>,
    parts: RefCell<Option<Detail>>,
    /// The New Terminal menu's "Start in" folders, and what they were.
    folders: gtk::gio::Menu,
    shown_folders: RefCell<Vec<String>>,
}

/// The switch itself, on the page: lets the selected phone open terminals
/// here (what Settings, Privacy and security, Terminal access does).
fn allow_terminals(button: &gtk::Button) {
    if let Some(window) = button.root().and_downcast::<DesklinkWindow>() {
        if let (Some(daemon), Some(id)) = (window.daemon(), window.selected_id()) {
            daemon.send(DaemonCommand::SetTerminalAccess(id, true));
            window.refresh_soon();
        }
    }
}

fn open_privacy(button: &gtk::Button) {
    super::prefs::show_privacy();
    let _ = button.activate_action("win.show-page", Some(&"settings".to_variant()));
}

impl Page {
    pub(super) fn new(win: &DesklinkWindow) -> Self {
        let search = ui_kit::search::search_entry("Search terminals");
        super::find::register(&search);
        let detach = ui_kit::button(ButtonKind::Text, "Detach terminals", None);
        detach.set_visible(false);
        detach.set_valign(gtk::Align::Center);
        let tools = gtk::Box::builder().spacing(8).build();
        tools.append(&search);
        tools.append(&detach);
        let folders = gtk::gio::Menu::new();
        let new_button = new_terminal_button(&folders);
        let new_words = new_button
            .child()
            .and_downcast::<adw::ButtonContent>()
            .expect("the button's content");

        let list = gtk::FlowBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .column_spacing(14)
            .row_spacing(14)
            .valign(gtk::Align::Start)
            .css_classes(["dl-term-list"])
            .build();
        list.set_widget_name("terminal-grid");
        ui_kit::grid::follow_width(&list, 360, 4);
        let note = wrapped("", &["dl-hint-line"]);
        note.set_margin_top(12);

        // Terminal access off for the phone: said once, with the way to turn it on.
        let access = ui_kit::banner::banner(
            ui_kit::banner::BannerKind::Warn,
            "desklink-lock-symbolic",
            "Terminal access is off",
            Some("Turn it on under Privacy and security to open these on the device."),
        );
        access.root.set_visible(false);
        let allow_banner = ui_kit::button(ButtonKind::Primary, "Allow", None);
        allow_banner.connect_clicked(allow_terminals);
        access.add_action(&allow_banner);
        let open_settings = ui_kit::button(ButtonKind::Tonal, "Open Settings", None);
        open_settings.connect_clicked(open_privacy);
        access.add_action(&open_settings);

        let empty = super::clipboard::empty_state(
            super::ui_kit::empty_scenes::EmptyKind::Terminals,
            "No terminals open",
            "Start one here, or open one from the device. Both can type.",
        );
        empty.root.add_css_class("dl-term-empty");
        let start = ui_kit::button(ButtonKind::Tonal, "New terminal", None);
        start.set_halign(gtk::Align::Center);
        start.set_action_name(Some("win.new-terminal"));
        start.set_action_target_value(Some(&"shell".to_variant()));
        empty.root.append(&start);
        empty.root.set_visible(false);
        let off = super::clipboard::empty_state(
            super::ui_kit::empty_scenes::EmptyKind::TerminalsLocked,
            "Terminal access is off",
            "Terminals still work here. Turn on access to open them from the device too.",
        );
        let allow = ui_kit::button(ButtonKind::Primary, "Allow terminals", None);
        allow.set_halign(gtk::Align::Center);
        allow.connect_clicked(allow_terminals);
        off.root.append(&allow);
        let turn_on = ui_kit::button(ButtonKind::Text, "Open Settings", None);
        turn_on.set_halign(gtk::Align::Center);
        turn_on.connect_clicked(open_privacy);
        off.root.append(&turn_on);
        off.root.set_visible(false);
        let none = super::clipboard::empty_state(
            super::ui_kit::empty_scenes::EmptyKind::NoResults,
            "No terminal matches",
            "Try another word, or clear the search.",
        );
        let clear = ui_kit::button(ButtonKind::Tonal, "Clear search", None);
        clear.set_halign(gtk::Align::Center);
        none.root.append(&clear);
        none.root.set_visible(false);
        {
            let search = search.clone();
            clear.connect_clicked(move |_| search.set_text(""));
        }

        let page = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(12)
            .margin_top(8)
            .margin_bottom(28)
            .margin_start(8)
            .margin_end(8)
            .build();
        page.append(&access.root);
        page.append(&tools);
        page.append(&list);
        page.append(&none.root);
        page.append(&empty.root);
        page.append(&off.root);
        page.append(&note);
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&{
                let clamp = adw::Clamp::builder().child(&page).build();
                ui_kit::page_frame::apply(&clamp, ui_kit::page_frame::PageKind::Grid);
                clamp
            })
            .build();

        let detail = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .vexpand(true)
            .build();
        let stack = gtk::Stack::builder()
            // The hidden grid's width must not set the open terminal's.
            .hhomogeneous(false)
            .transition_type(gtk::StackTransitionType::Crossfade)
            .build();
        stack.add_named(&scroll, Some("grid"));
        stack.add_named(&detail, Some("detail"));
        #[cfg(feature = "vte")]
        super::terminal_view::hand_keys_to_terminals(win);

        {
            // Enter: the first terminal found opens.
            let list = list.clone();
            search.connect_activate(move |_| {
                let first = ui_kit::search::first_shown(&list, |widget| {
                    widget.widget_name().starts_with("terminal-tile:")
                });
                if let Some(button) = first.and_downcast::<gtk::Button>() {
                    button.emit_clicked();
                }
            });
        }
        let window = win.downgrade();
        search.connect_search_changed(move |_| {
            if let Some(window) = window.upgrade() {
                window.refresh_soon();
            }
        });
        let window = win.downgrade();
        detach.connect_clicked(move |button| {
            let Some(window) = window.upgrade() else {
                return;
            };
            let Some(page) = window
                .imp()
                .terminals
                .borrow()
                .as_ref()
                .map(|page| page.device.borrow().clone())
            else {
                return;
            };
            detach_device(button, &page.0, &page.1);
        });

        Self {
            root: stack.clone().upcast(),
            stack,
            search,
            detach,
            new_button,
            new_words,
            list,
            note,
            access,
            settings_buttons: [open_settings, turn_on, allow_banner, allow],
            empty,
            off,
            none,
            detail,
            detail_id: RefCell::default(),
            device: RefCell::default(),
            key: RefCell::default(),
            detail_key: RefCell::default(),
            parts: RefCell::default(),
            folders,
            shown_folders: RefCell::default(),
        }
    }

    /// Puts New terminal at the end of the title.
    pub(super) fn install_actions(&self, win: &DesklinkWindow) {
        let compact = win.imp().narrow.get() || win.imp().compact.get();
        self.new_words
            .set_label(if compact { "" } else { "New terminal" });
        // The one filled button, at the end of the title (the canvas); an open
        // terminal keeps it, with its tabs below.
        win.set_title_actions(&[self.new_button.clone().upcast()]);
    }

    /// The folders New Terminal offers: home, the open sessions' folders,
    /// then the recent ones.
    fn update_folders(&self, all: &[SessionInfo]) {
        // At the desk, every phone's.
        let recent = crate::device_links::config::app_settings().folders_by_phone;
        let recent: Vec<String> = recent.into_values().flatten().collect();
        let folders = crate::device_links::pty::registry::folders(all, &recent);
        if *self.shown_folders.borrow() == folders {
            return;
        }
        self.folders.remove_all();
        for folder in &folders {
            let label = if folder == "~" { "Home folder" } else { folder };
            let item = gtk::gio::MenuItem::new(Some(label), None);
            item.set_action_and_target_value(
                Some("win.new-terminal-in"),
                Some(&folder.to_variant()),
            );
            self.folders.append_item(&item);
        }
        self.shown_folders.replace(folders);
    }

    pub(super) fn focus_search(&self) {
        self.close_detail();
        self.search.grab_focus();
    }

    pub(super) fn close_detail(&self) {
        self.detail_id.replace(None);
        self.detail_key.replace(String::new());
        self.stack.set_visible_child_name("grid");
        self.drop_parts();
    }

    fn drop_parts(&self) {
        let old = self.parts.take();
        #[cfg(feature = "vte")]
        if let Some(old) = &old {
            old.terminal.shut();
        }
        drop(old);
        while let Some(child) = self.detail.first_child() {
            self.detail.remove(&child);
        }
    }

    /// The open detail's live terminal, when there is one.
    #[cfg(feature = "vte")]
    pub(super) fn live_terminal(&self) -> Option<super::terminal_view::TerminalView> {
        self.parts
            .borrow()
            .as_ref()
            .map(|parts| parts.terminal.clone())
    }

    /// Debug builds: the search says `words` (screenshots).
    #[cfg(debug_assertions)]
    pub(super) fn debug_search(&self, words: &str) {
        self.search.set_text(words);
    }

    /// Debug builds: the New terminal menu opens (screenshots).
    #[cfg(debug_assertions)]
    pub(super) fn open_new_menu(&self) {
        self.new_button.popup();
    }

    /// Shows terminal `id`'s detail.
    pub(super) fn open_detail(&self, win: &DesklinkWindow, id: &str) {
        self.detail_id.replace(Some(id.to_string()));
        self.detail_key.replace(String::new());
        self.stack.set_visible_child_name("detail");
        let device = win
            .daemon()
            .map(|daemon| win.known_devices(&daemon))
            .and_then(|devices| {
                let selected = win.imp().selected_device_id.borrow().clone();
                devices
                    .into_iter()
                    .find(|device| Some(&device.id) == selected.as_ref())
            });
        if let Some(device) = device {
            self.update(win, &device);
        }
        win.update_title();
    }

    /// The header's title while the detail is open.
    pub(super) fn detail_title(&self) -> Option<String> {
        let id = self.detail_id.borrow().clone()?;
        sessions()
            .into_iter()
            .find(|info| info.id == id)
            .map(|info| display_title(&info.title))
    }

    pub(super) fn update(&self, win: &DesklinkWindow, device: &DeviceView) {
        self.device
            .replace((device.id.clone(), device.name.clone()));
        let all = sessions();
        self.update_folders(&all);
        let attached: Vec<Vec<String>> =
            all.iter().map(|info| attached_devices(&info.id)).collect();
        let phone_attached = attached.iter().any(|devices| devices.contains(&device.id));
        // The button says "Detach"; whose it is is its tooltip and its name for
        // a screen reader, so a long phone name cannot widen the page.
        let access_off = !device.terminal_access;
        // A computer has no terminal client yet: there is no switch to turn on, so
        // say so instead of sending the person to a greyed-out setting.
        let cannot = device.lacks("terminal.client");
        for button in &self.settings_buttons {
            button.set_visible(!cannot);
        }
        let (headline, help) = if cannot {
            (
                format!("Terminals are not available on {}", device.name),
                "A computer cannot open shared terminals yet.",
            )
        } else {
            (
                format!("Terminal access is off for {}", device.name),
                "Turn it on under Privacy and security to open these on the device.",
            )
        };
        self.access.set_text(&headline, Some(help));
        let whole = format!("Detach {} from its terminals", device.name);
        self.detach.set_tooltip_text(Some(&whole));
        self.detach
            .update_property(&[gtk::accessible::Property::Label(&whole)]);
        self.off.title.set_label(&headline);
        self.off.body.set_label(if cannot {
            help
        } else {
            "Terminals still work here. Turn on access to open them from the device too."
        });
        self.note.set_label(&format!(
            "Terminals keep running after you close this window.{}",
            if access_off || cannot {
                String::new()
            } else {
                format!(" To use one on {} too, turn on Public in it.", device.name)
            }
        ));
        self.note.set_visible(!all.is_empty());
        // No box to search over nothing the page cannot show anyway.
        self.search
            .set_visible(!all.is_empty() || !self.search.text().is_empty());
        self.access.root.set_visible(access_off && !all.is_empty());
        self.off.root.set_visible(access_off && all.is_empty());
        self.empty.root.set_visible(!access_off && all.is_empty());

        let open = self.detail_id.borrow().clone();
        if let Some(id) = open {
            match all.iter().position(|info| info.id == id) {
                Some(index) => self.update_detail(win, device, &all[index], &attached[index]),
                None => {
                    // Ended from the phone, or it exited and was reaped: the
                    // live terminal says so (and offers Restart); the
                    // preview just closes.
                    #[cfg(feature = "vte")]
                    let live = (self.parts.borrow().as_ref()).is_some_and(|parts| parts.id == id);
                    #[cfg(feature = "vte")]
                    let kept = live
                        && self.live_terminal().is_some_and(|terminal| {
                            terminal.session_gone();
                            terminal.has_ended()
                        });
                    #[cfg(not(feature = "vte"))]
                    let kept = false;
                    if !kept {
                        self.close_detail();
                        win.update_title();
                    }
                }
            }
        }
        self.install_actions(win);

        let query = self.search.text().trim().to_string();
        let shown: Vec<(&SessionInfo, &Vec<String>)> = all
            .iter()
            .zip(&attached)
            .filter(|(info, _)| matches_query(&info.title, &query))
            .collect();
        // Detach: only with a terminal the phone has open on the list.
        self.detach.set_visible(phone_attached && !shown.is_empty());
        self.none.title.set_label(&no_match_title(&query));
        self.none
            .root
            .set_visible(!all.is_empty() && shown.is_empty());
        self.note.set_visible(!shown.is_empty());
        let key = serde_json::to_string(&(
            shown
                .iter()
                .map(|(info, attached)| {
                    (&info.id, &info.title, info.exit_status, attached, &info.cwd)
                })
                .collect::<Vec<_>>(),
            &device.id,
            &device.name,
        ))
        .unwrap_or_default();
        if *self.key.borrow() != key {
            self.key.replace(key);
            // Keyboard focus on a row goes to the same terminal's new row.
            let focused = gtk::prelude::RootExt::focus(win).and_then(|focus| {
                let mut widget = Some(focus);
                while let Some(candidate) = widget {
                    if candidate.widget_name().starts_with("terminal-tile:") {
                        return Some(candidate.widget_name().to_string());
                    }
                    widget = candidate.parent();
                }
                None
            });
            while let Some(child) = self.list.first_child() {
                self.list.remove(&child);
            }
            for (info, attached) in &shown {
                self.list
                    .append(&card(win.downgrade(), info, attached, device));
            }
            // The new rows are laid out for the window's width at once (the
            // status pill under the words when compact).
            win.apply_layout();
            if let Some(name) = focused {
                if let Some(row) = named_widgets(self.list.upcast_ref(), &name)
                    .into_iter()
                    .find(|widget| widget.widget_name() == name)
                {
                    row.grab_focus();
                }
            }
        }
        self.refresh_lines(device);
    }

    /// Each row's and the detail's latest output and state, in place.
    fn refresh_lines(&self, device: &DeviceView) {
        let all = sessions();
        for widget in named_widgets(self.root.upcast_ref(), "terminal-lines:") {
            let id = widget
                .widget_name()
                .trim_start_matches("terminal-lines:")
                .to_string();
            let Some(info) = all.iter().find(|info| info.id == id) else {
                continue;
            };
            let view = screen_view(info, CARD_LINES);
            let lines = crate::terminal_previews::last_lines(&view.contents, usize::MAX);
            let attached = attached_devices(&id);
            let waiting = info.exit_status.is_none() && waiting_for_input(&lines);
            let (status, words) = status_for(
                info.exit_status,
                waiting,
                attached.contains(&device.id),
                attached.iter().any(|other| *other != device.id),
                &device.name,
            );
            if let Some(screen) = widget.downcast_ref::<gtk::Box>() {
                fill_screen(
                    screen,
                    &view.styled,
                    info.exit_status.is_none(),
                    preview_colour() && info.exit_status.is_none(),
                );
            }
            let exact = |prefix: &str| {
                let name = format!("{prefix}{id}");
                named_widgets(self.root.upcast_ref(), &name)
                    .into_iter()
                    .filter(move |widget| widget.widget_name() == name)
                    .collect::<Vec<_>>()
            };
            for pill in exact("terminal-status:") {
                if let Some(pill) = pill.downcast_ref::<gtk::Box>() {
                    set_status(pill, status, &words);
                }
            }
            for card in exact("terminal-tile:") {
                card.update_property(&[
                    gtk::accessible::Property::Label(&card_label(
                        &display_title(&info.title),
                        &words,
                        &preview_line(&lines),
                    )),
                    gtk::accessible::Property::Description(&words),
                ]);
                if info.exit_status.is_some() {
                    card.add_css_class("ended");
                } else {
                    card.remove_css_class("ended");
                }
            }
            let tint = tile_tint(info.exit_status, status);
            for tile in exact("terminal-icon:") {
                for known in [
                    "dl-tint-grey",
                    "dl-tint-pink",
                    "dl-tint-amber",
                    "dl-tint-blue",
                    "dl-tint-green",
                ] {
                    tile.remove_css_class(known);
                }
                tile.add_css_class(tint);
            }
        }
        for widget in named_widgets(self.root.upcast_ref(), "terminal-detail:") {
            let id = widget
                .widget_name()
                .trim_start_matches("terminal-detail:")
                .to_string();
            let Some(info) = all.iter().find(|info| info.id == id) else {
                continue;
            };
            let (lines, _) = screen_lines(info, DETAIL_LINES);
            let mut shown = lines.join("\n");
            if let Some(status) = info.exit_status {
                shown.push_str(&format!("\n\n[Exited ({status})]"));
            }
            set_text(&widget, if shown.is_empty() { " " } else { &shown });
        }
    }

    fn update_detail(
        &self,
        win: &DesklinkWindow,
        device: &DeviceView,
        info: &SessionInfo,
        attached: &[String],
    ) {
        let fresh = self
            .parts
            .borrow()
            .as_ref()
            .is_none_or(|parts| parts.id != info.id);
        if fresh {
            self.drop_parts();
            let (split, parts) = detail_skeleton(info);
            self.detail.append(&split);
            self.parts.replace(Some(parts));
            self.detail_key.replace(String::new());
        }
        #[cfg(feature = "vte")]
        if let Some(terminal) = self.live_terminal() {
            terminal.update(info);
        }
        let key = serde_json::to_string(&(
            &info.id,
            &info.title,
            info.exit_status,
            info.desk_window,
            info.phone_size,
            crate::terminal_previews::is_public(&info.id),
            (info.rows, info.cols),
            attached,
            &info.cwd,
            &device.id,
            &device.name,
            // The tabs: every session, and whether a phone has it open.
            sessions()
                .iter()
                .map(|tab| {
                    let open = !attached_devices(&tab.id).is_empty();
                    (tab.id.clone(), tab.title.clone(), open)
                })
                .collect::<Vec<_>>(),
        ))
        .unwrap_or_default();
        if *self.detail_key.borrow() == key {
            return;
        }
        self.detail_key.replace(key);
        let known: Vec<(String, String)> = win
            .daemon()
            .map(|daemon| {
                daemon
                    .devices()
                    .into_iter()
                    .map(|known| (known.id, known.name))
                    .collect()
            })
            .unwrap_or_default();
        if let Some(parts) = self.parts.borrow().as_ref() {
            fill_foot(parts, &known, device, info, attached);
            fill_tabs(parts, info);
            fill_bar(parts, &known, info);
            fill_side(win, &parts.side, device, info, attached);
        }
        if fresh {
            win.apply_layout();
        }
        win.hide_for_narrow();
    }
}

/// Closes the detail `widget` is in (the ended terminal's Close).
#[cfg_attr(not(feature = "vte"), allow(dead_code))]
pub(super) fn close_detail_from(widget: &impl IsA<gtk::Widget>) {
    if let Some(window) = widget.as_ref().root().and_downcast::<DesklinkWindow>() {
        if let Some(page) = window.imp().terminals.borrow().as_ref() {
            page.close_detail();
        }
        window.update_title();
        window.refresh_soon();
    }
}

/// Shows terminal `id`'s detail in the window `widget` is in.
#[cfg_attr(not(feature = "vte"), allow(dead_code))]
pub(super) fn open_detail_from(widget: &impl IsA<gtk::Widget>, id: &str) {
    if let Some(window) = widget.as_ref().root().and_downcast::<DesklinkWindow>() {
        if let Some(page) = window.imp().terminals.borrow().as_ref() {
            page.open_detail(&window, id);
        }
        window.refresh_soon();
    }
}

fn set_text(widget: &gtk::Widget, value: &str) {
    if let Some(label) = widget.downcast_ref::<gtk::Label>() {
        if label.label() != value {
            label.set_label(value);
        }
    }
}

/// A row's pill, changed only when its words or status are not already these
/// (so a screen reader hears a change, not every second).
fn set_status(pill: &gtk::Box, status: Status, words: &str) {
    let same = pill
        .last_child()
        .and_downcast::<gtk::Label>()
        .is_some_and(|label| label.text() == words)
        && pill.has_css_class(status.class());
    if !same {
        ui_kit::update_pill(pill, status, words);
        words_wrap(pill);
    }
}

/// A pill's words are never cut (they are the wording both apps share): no
/// ellipsis, and they wrap under a narrow card's tile.
fn words_wrap(pill: &gtk::Box) {
    if let Some(label) = pill.last_child().and_downcast::<gtk::Label>() {
        label.set_ellipsize(gtk::pango::EllipsizeMode::None);
        label.set_wrap(true);
        label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        label.set_xalign(0.0);
    }
}

/// "New terminal" (a shell); its menu offers the folders to start in.
fn new_terminal_button(folders: &gtk::gio::Menu) -> adw::SplitButton {
    let menu = gtk::gio::Menu::new();
    menu.append_section(Some("Start in"), folders);
    let content = adw::ButtonContent::builder()
        .icon_name("desklink-add-symbolic")
        .label("New terminal")
        .build();
    let button = adw::SplitButton::builder()
        .child(&content)
        .menu_model(&menu)
        .action_name("win.new-terminal")
        .action_target(&"shell".to_variant())
        .tooltip_text("Start a shared terminal here")
        .dropdown_tooltip("Where to start")
        .valign(gtk::Align::Center)
        .css_classes(["dl-split"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label("New terminal")]);
    button.set_widget_name("new-terminal");
    button
}

/// Detaches `device` from every terminal at once: nothing is lost (the
/// terminals keep running, the phone can open them again), so no question.
fn detach_device(parent: &impl IsA<gtk::Widget>, device_id: &str, name: &str) {
    end_device_sessions(device_id);
    toast_from(
        parent,
        &format!("Detached {name}. The terminals keep running, and it can open them again"),
    );
    if let Some(window) = parent.root().and_downcast::<DesklinkWindow>() {
        window.refresh_soon();
    }
}

/// One session's card: a tinted terminal tile, its name and where and when it
/// started, a status pill, and a mini terminal with its last lines of output
/// in colour (a block cursor when it runs, muted when it ended). The whole
/// card is one button (a click, Enter or Space opens it); nothing in it
/// appears only on hover.
fn card(
    window: gtk::glib::WeakRef<DesklinkWindow>,
    info: &SessionInfo,
    attached: &[String],
    device: &DeviceView,
) -> gtk::Button {
    let title = display_title(&info.title);
    let name = ellipsized(&title, &["dl-term-name"]);
    let origin = ellipsized(
        &match (&info.cwd, started(&info.id)) {
            (Some(folder), Some(at)) => format!("Started {at} \u{b7} {folder}"),
            (Some(folder), None) => folder.clone(),
            (None, Some(at)) => format!("Started {at}"),
            (None, None) => "This computer".to_string(),
        },
        &["dl-secondary"],
    );
    let words = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(2)
        .hexpand(true)
        .valign(gtk::Align::Center)
        .build();
    words.append(&name);
    words.append(&origin);

    let view = screen_view(info, CARD_LINES);
    let lines = crate::terminal_previews::last_lines(&view.contents, usize::MAX);
    let here = attached.contains(&device.id);
    let waiting = info.exit_status.is_none() && waiting_for_input(&lines);
    let (status, state) = status_for(
        info.exit_status,
        waiting,
        here,
        attached.iter().any(|id| *id != device.id),
        &device.name,
    );
    // The tile: a tinted square with the terminal glyph.
    let tile = gtk::CenterBox::builder()
        .valign(gtk::Align::Center)
        .css_classes(["dl-tint-square", tile_tint(info.exit_status, status)])
        .center_widget(
            &gtk::Image::builder()
                .icon_name("desklink-terminal-symbolic")
                .accessible_role(gtk::AccessibleRole::Presentation)
                .build(),
        )
        .build();
    tile.set_widget_name(&format!("terminal-icon:{}", info.id));
    let head = gtk::Box::builder().spacing(12).build();
    head.append(&tile);
    head.append(&words);

    let pill = ui_kit::status_pill(status, &state);
    pill.set_widget_name(&format!("terminal-status:{}", info.id));
    words_wrap(&pill);

    // The mini terminal: a dark inset, mono, the last lines.
    let screen = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["dl-term-screen"])
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    screen.set_widget_name(&format!("terminal-lines:{}", info.id));
    for _ in 0..CARD_LINES {
        screen.append(
            &gtk::Label::builder()
                .use_markup(true)
                .xalign(0.0)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .single_line_mode(true)
                .css_classes(["dl-term-line"])
                .build(),
        );
    }
    fill_screen(
        &screen,
        &view.styled,
        info.exit_status.is_none(),
        preview_colour() && info.exit_status.is_none(),
    );

    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(10)
        .build();
    // The state and, at the end, what a click does.
    let state_row = gtk::Box::builder().spacing(8).build();
    pill.set_hexpand(false);
    pill.set_halign(gtk::Align::Start);
    state_row.append(&pill);
    state_row.append(&gtk::Box::builder().hexpand(true).build());
    let open = gtk::Box::builder()
        .spacing(4)
        .css_classes(["dl-term-open"])
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    open.append(&gtk::Label::new(Some("Open")));
    open.append(&ui_kit::icon("desklink-open-in-new-symbolic", 14));
    state_row.append(&open);
    content.append(&head);
    content.append(&state_row);
    content.append(&screen);
    let button = gtk::Button::builder()
        .child(&content)
        .css_classes(["dl-term-card"])
        .build();
    if info.exit_status.is_some() {
        button.add_css_class("ended");
    }
    button.set_widget_name(&format!("terminal-tile:{}", info.id));
    button.update_property(&[
        gtk::accessible::Property::Label(&card_label(&title, &state, &preview_line(&lines))),
        gtk::accessible::Property::Description(&state),
    ]);
    let id = info.id.clone();
    button.connect_clicked(move |_| {
        if let Some(window) = window.upgrade() {
            if let Some(page) = window.imp().terminals.borrow().as_ref() {
                page.open_detail(&window, &id);
            }
        }
    });
    button
}

/// One terminal: a slim bar and its screen on the left, who is attached and
/// its facts on the right. Narrow, the panel goes under the screen, folded
/// away behind "Details".
fn detail_skeleton(info: &SessionInfo) -> (gtk::Box, Detail) {
    let split = gtk::Box::builder().vexpand(true).build();
    split.set_widget_name("responsive");

    let screen = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .hexpand(true)
        .vexpand(true)
        .build();
    // The sessions as tabs (the canvas): a dot, the name; the open one chosen.
    let tabs = gtk::Box::builder()
        .spacing(8)
        .margin_end(16)
        .margin_bottom(12)
        .css_classes(["dl-term-tabs", "dl-term-edge"])
        .build();
    // Many sessions scroll sideways; they never widen the page.
    screen.append(
        &gtk::ScrolledWindow::builder()
            .child(&tabs)
            .hscrollbar_policy(gtk::PolicyType::Automatic)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .build(),
    );

    // The bar: Back, the name, the size, Details (narrow only), Open in
    // terminal window, End.
    let back = ui_kit::button(
        ButtonKind::Text,
        "All terminals",
        Some("desklink-arrow-back-symbolic"),
    );
    super::transfers::mark_compact(&back);
    back.set_tooltip_text(Some("Back to all terminals"));
    back.set_valign(gtk::Align::Center);
    back.connect_clicked(close_detail_from);
    let title = ellipsized(&display_title(&info.title), &["dl-term-name"]);
    title.set_hexpand(true);
    // The header carries the name when the window is compact.
    title.set_widget_name("compact-hide");
    let size = gtk::Label::builder()
        .css_classes(["dl-secondary", "dl-number"])
        .valign(gtk::Align::Center)
        .accessible_role(gtk::AccessibleRole::Status)
        .build();
    size.set_widget_name("compact-hide");
    let details = gtk::ToggleButton::builder()
        .label("Details")
        .valign(gtk::Align::Center)
        .css_classes(["dl-btn", "dl-btn-text"])
        .visible(false)
        .build();
    details.set_widget_name("terminal-details");
    let open = ui_kit::button(
        ButtonKind::Text,
        "Open in terminal window",
        Some("desklink-open-in-new-symbolic"),
    );
    super::transfers::mark_compact(&open);
    open.set_tooltip_text(Some("Open in terminal window"));
    open.set_valign(gtk::Align::Center);
    let id = info.id.clone();
    open.connect_clicked(move |_| crate::device_links::pty::desk::open_on_desktop(&id));
    let end = ui_kit::button(
        ButtonKind::Danger,
        "End",
        Some("desklink-stop-circle-symbolic"),
    );
    super::transfers::mark_compact(&end);
    end.set_tooltip_text(Some("End this session"));
    end.set_valign(gtk::Align::Center);
    let id = info.id.clone();
    end.connect_clicked(move |button| end_session(button, &id));
    // The name and Back on the left; the size and the actions on the right,
    // wrapping under on a compact window (a flow, not a squeeze).
    let left = gtk::Box::builder().spacing(8).hexpand(true).build();
    left.append(&back);
    left.append(&title);
    let actions = gtk::Box::builder()
        .spacing(8)
        .halign(gtk::Align::End)
        .valign(gtk::Align::Center)
        .build();
    for widget in [
        size.clone().upcast::<gtk::Widget>(),
        details.clone().upcast(),
        open.upcast(),
        end.upcast(),
    ] {
        actions.append(&widget);
    }
    let bar = gtk::Box::builder()
        .spacing(8)
        .margin_start(16)
        .margin_end(16)
        .margin_top(4)
        .margin_bottom(4)
        .css_classes(["dl-term-bar"])
        .build();
    // One line on a wide window; the name over the actions otherwise (the side
    // panel takes a share of a mid one).
    bar.set_widget_name("term-bar");
    bar.append(&left);
    bar.append(&actions);
    let frame = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .vexpand(true)
        .hexpand(true)
        .margin_end(16)
        .margin_bottom(16)
        .css_classes(["dl-term-frame", "dl-term-edge"])
        .build();
    // Inside the dark panel: its bar over the screen, the foot under it.
    frame.append(&bar);
    #[cfg(feature = "vte")]
    let terminal = {
        let terminal = super::terminal_view::TerminalView::new(info);
        terminal.root.set_vexpand(true);
        frame.append(&terminal.root);
        terminal
    };
    #[cfg(not(feature = "vte"))]
    frame.append(&preview_screen(info));
    let foot = gtk::Box::builder()
        .spacing(8)
        .css_classes(["dl-term-foot"])
        .build();
    let dot = gtk::Box::builder()
        .valign(gtk::Align::Center)
        .css_classes(["dl-dot", "ok"])
        .build();
    let note = gtk::Label::builder()
        .xalign(0.0)
        .hexpand(true)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .css_classes(["dl-micro", "dl-term-note"])
        .build();
    let use_desk = gtk::Button::builder()
        .label("Use desk size")
        .tooltip_text("Take the size back from the device")
        .valign(gtk::Align::Center)
        .css_classes(["dl-term-use-desk"])
        .visible(false)
        .build();
    {
        // The size this window has, not the session's: that is the phone's.
        #[cfg(feature = "vte")]
        use_desk.connect_clicked(terminal.size_taker());
    }
    foot.append(&dot);
    foot.append(&note);
    foot.append(&use_desk);
    frame.append(&foot);
    screen.append(&frame);
    split.append(&screen);

    let side = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(18)
        .width_request(250)
        .css_classes(["detail-side"])
        .build();
    split.append(&side);

    // Stacked (narrow), the panel is folded away unless asked for, so the
    // terminal keeps the height.
    let fold = {
        let (side, details) = (side.clone(), details.clone());
        move |split: &gtk::Box| {
            let stacked = split.orientation() == gtk::Orientation::Vertical;
            details.set_visible(stacked);
            side.set_visible(!stacked || details.is_active());
        }
    };
    fold(&split);
    split.connect_orientation_notify(fold.clone());
    let weak = split.downgrade();
    details.connect_toggled(move |_| {
        if let Some(split) = weak.upgrade() {
            fold(&split);
        }
    });

    let parts = Detail {
        id: info.id.clone(),
        title,
        size,
        side,
        tabs,
        note,
        dot,
        use_desk,
        #[cfg(feature = "vte")]
        terminal,
    };
    (split, parts)
}

/// End: asks, then ends the session and everything running in it.
fn end_session(button: &gtk::Button, id: &str) {
    let name = sessions()
        .into_iter()
        .find(|info| info.id == id)
        .map_or_else(
            || "this terminal".to_string(),
            |info| display_title(&info.title),
        );
    let id = id.to_string();
    let target = button.clone();
    confirm(
        button,
        &format!("End {name}?"),
        "Whatever runs in it stops, here and on every device.",
        "_End session",
        move || {
            crate::terminal_previews::close(&id);
            toast_from(&target, "Session ended");
            if let Some(window) = target.root().and_downcast::<DesklinkWindow>() {
                if let Some(page) = window.imp().terminals.borrow().as_ref() {
                    page.close_detail();
                }
                window.update_title();
                window.refresh_soon();
            }
        },
    );
}

/// The read-only screen: the session's lines at its own width, top first,
/// scrolled sideways rather than re-wrapped to the panel.
#[cfg_attr(feature = "vte", allow(dead_code))]
fn preview_screen(info: &SessionInfo) -> gtk::ScrolledWindow {
    let lines = gtk::Label::builder()
        .label(" ")
        .xalign(0.0)
        .yalign(0.0)
        .valign(gtk::Align::Start)
        .halign(gtk::Align::Start)
        .wrap(false)
        .width_chars(i32::from(info.cols.max(1)))
        .selectable(true)
        .css_classes(["mono", "term-detail-lines"])
        .build();
    lines.set_widget_name(&format!("terminal-detail:{}", info.id));
    lines.update_property(&[gtk::accessible::Property::Label("Terminal output")]);
    gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Automatic)
        .vexpand(true)
        .hexpand(true)
        .child(&lines)
        .build()
}

/// The size the bar says: "132 × 36" (columns by rows), and whose it is when
/// a phone holds the size claim (typing at the desk takes it back): that
/// phone's name, or "a device" when it is not a known one.
fn size_words(info: &SessionInfo, known: &[(String, String)]) -> String {
    let size = crate::bidi::ltr_run(&format!("{} \u{d7} {}", info.cols, info.rows));
    if !info.phone_size {
        return size;
    }
    let holder = info
        .phone_holder
        .as_ref()
        .and_then(|id| known.iter().find(|(known, _)| known == id))
        .map_or("a device", |(_, name)| name.as_str());
    format!("{size} \u{b7} set by {holder}")
}

/// The panel's foot: who shares the terminal and who holds its size.
fn fill_foot(
    parts: &Detail,
    known: &[(String, String)],
    device: &DeviceView,
    info: &SessionInfo,
    attached: &[String],
) {
    let shared = !attached.is_empty();
    // The device shown, when it is one of them; else whichever has it open.
    let who = if attached.contains(&device.id) {
        &device.name
    } else {
        (known.iter())
            .find(|(id, _)| attached.contains(id))
            .map_or("another device", |(_, name)| name)
    };
    parts.note.set_label(&if shared {
        format!(
            "Shared with {} \u{b7} {}",
            who,
            if info.phone_size {
                "phone holds the size"
            } else {
                "this computer holds the size"
            }
        )
    } else {
        "Only on this computer".to_string()
    });
    parts.dot.set_css_classes(if shared {
        &["dl-dot", "ok"]
    } else {
        &["dl-dot", "idle"]
    });
    // Without a terminal here there is no size to give it.
    parts
        .use_desk
        .set_visible(cfg!(feature = "vte") && info.phone_size);
}

/// The tabs over the panel: every session, the open one chosen.
fn fill_tabs(parts: &Detail, open: &SessionInfo) {
    while let Some(child) = parts.tabs.first_child() {
        parts.tabs.remove(&child);
    }
    for info in sessions() {
        let face = gtk::Box::builder().spacing(8).build();
        face.append(
            &gtk::Box::builder()
                .valign(gtk::Align::Center)
                .css_classes(if attached_devices(&info.id).is_empty() {
                    ["dl-dot", "idle"]
                } else {
                    ["dl-dot", "ok"]
                })
                .build(),
        );
        face.append(&ellipsized(&display_title(&info.title), &[]));
        let tab = gtk::ToggleButton::builder()
            .child(&face)
            .active(info.id == open.id)
            .css_classes(["dl-term-tab"])
            .build();
        let id = info.id.clone();
        if info.id != open.id {
            tab.connect_clicked(move |button| open_detail_from(button, &id));
        }
        parts.tabs.append(&tab);
    }
}

/// The bar's name and size.
fn fill_bar(parts: &Detail, known: &[(String, String)], info: &SessionInfo) {
    parts.title.set_label(&display_title(&info.title));
    parts.size.set_label(&size_words(info, known));
    parts.size.set_tooltip_text(Some(if info.phone_size {
        "The device sets this terminal's size. Typing here takes it back."
    } else {
        "Columns by rows"
    }));
}

/// The side panel: who has it open and its facts.
fn fill_side(
    win: &DesklinkWindow,
    side: &gtk::Box,
    device: &DeviceView,
    info: &SessionInfo,
    attached: &[String],
) {
    while let Some(child) = side.first_child() {
        side.remove(&child);
    }
    let who = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .build();
    who.append(&text("Open on", &["side-heading"]));
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list", "compact-list"])
        .build();
    list.append(&attached_row(
        "desklink-device-desktop-symbolic",
        "This computer",
        if info.desk_window {
            "In a terminal window"
        } else {
            "No window open"
        },
        None,
        None,
    ));
    let names: std::collections::HashMap<String, String> = win
        .daemon()
        .map(|daemon| {
            daemon
                .devices()
                .into_iter()
                .map(|known| (known.id, known.name))
                .collect()
        })
        .unwrap_or_default();
    for id in attached {
        let name = names
            .get(id)
            .cloned()
            .unwrap_or_else(|| "A device".to_string());
        let detach = ui_kit::button(ButtonKind::Text, "Detach", None);
        detach.set_valign(gtk::Align::Center);
        detach.set_tooltip_text(Some(&format!("Detach {name} from its terminals")));
        let (device_id, device_name) = (id.clone(), name.clone());
        detach.connect_clicked(move |button| detach_device(button, &device_id, &device_name));
        list.append(&attached_row(
            "desklink-device-phone-symbolic",
            &name,
            "Viewing",
            Some(&detach),
            Some(&presence_dot(&format!("{name} is attached"))),
        ));
    }
    who.append(&list);
    let public = crate::terminal_previews::is_public(&info.id);
    let switch = adw::SwitchRow::builder()
        .title("Public")
        .subtitle("Every paired phone can see it and type in it")
        .active(public)
        .build();
    let id = info.id.clone();
    switch.connect_active_notify(move |row| set_public(&id, row.is_active()));
    let sharing = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    sharing.append(&switch);
    who.append(&sharing);
    if public && !attached.contains(&device.id) {
        let note = text(
            &format!(
                "Not open on {}. It can join from its Terminals tab.",
                device.name
            ),
            &["dl-hint-line"],
        );
        note.set_wrap(true);
        who.append(&note);
    }
    side.append(&who);

    let facts = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list", "compact-list"])
        .build();
    for (label, value) in [
        (
            "Folder",
            info.cwd.clone().unwrap_or_else(|| "—".to_string()),
        ),
        (
            "Shell",
            info.shell
                .clone()
                .unwrap_or_else(|| info.title.trim_start_matches('-').to_string()),
        ),
        ("Started", started(&info.id).unwrap_or_default()),
        (
            "Size",
            crate::bidi::ltr_run(&format!("{}×{}", info.cols, info.rows)),
        ),
    ] {
        let row = gtk::Box::builder()
            .spacing(12)
            .css_classes(["fact-row"])
            .build();
        let name = text(label, &["text-dim", "body-small"]);
        name.set_hexpand(true);
        row.append(&name);
        // A folder keeps both its start and the folder it is in.
        let shown = ellipsized(&value, &["mono", "body-small"]);
        shown.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        row.append(&shown);
        facts.append(
            &gtk::ListBoxRow::builder()
                .activatable(false)
                .child(&row)
                .build(),
        );
    }
    side.append(&facts);
}

fn attached_row(
    icon: &str,
    title: &str,
    subtitle: &str,
    end: Option<&gtk::Button>,
    dot: Option<&gtk::Box>,
) -> gtk::ListBoxRow {
    let row = gtk::Box::builder()
        .spacing(10)
        .css_classes(["attached-row"])
        .build();
    row.append(
        &gtk::Image::builder()
            .icon_name(icon)
            .css_classes(["dl-glyph"])
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build(),
    );
    let words = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(1)
        .hexpand(true)
        .build();
    let name = gtk::Box::builder().spacing(6).build();
    name.append(&ellipsized(title, &["heading", "body-small"]));
    if let Some(dot) = dot {
        name.append(dot);
    }
    words.append(&name);
    words.append(&ellipsized(subtitle, &["text-dim", "caption"]));
    row.append(&words);
    if let Some(end) = end {
        row.append(end);
    }
    gtk::ListBoxRow::builder()
        .activatable(false)
        .child(&row)
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The words of a terminal's state, literally: the one list both apps say.
    #[test]
    fn a_terminals_state_has_the_one_set_of_words() {
        let phone = "Pixel 9";
        let words = |exit, waiting, here, elsewhere| {
            let (status, words) = status_for(exit, waiting, here, elsewhere, phone);
            (status.class(), words)
        };
        assert_eq!(
            words(None, false, true, false),
            ("live", "Open on Pixel 9".into())
        );
        assert_eq!(
            words(None, false, false, true),
            ("live", "Open on another device".into())
        );
        assert_eq!(
            words(None, false, false, false),
            ("idle", "Only on this computer".into())
        );
        assert_eq!(
            words(None, true, true, false),
            ("warn", "Waiting for your input".into()),
            "a prompt that needs the person comes before who has it open"
        );
        assert_eq!(words(Some(0), false, true, false), ("idle", "Ended".into()));
        assert_eq!(
            words(Some(2), true, false, false),
            ("err", "Exited (2)".into())
        );
    }

    /// A row's one line is the last line with something on it, squeezed.
    #[test]
    fn a_row_shows_the_last_line_with_words_on_it() {
        let lines = |all: &[&str]| all.iter().map(|l| l.to_string()).collect::<Vec<_>>();
        assert_eq!(
            preview_line(&lines(&[
                "a",
                "  test result:\tok.   1981 passed ",
                "",
                "  "
            ])),
            "test result: ok. 1981 passed"
        );
        assert_eq!(
            preview_line(&lines(&["echo hi", "hi", "[root@host ~]# ", ""])),
            "hi",
            "a bare prompt under the output says nothing"
        );
        assert_eq!(
            preview_line(&lines(&["", "[root@host ~]#"])),
            "[root@host ~]#",
            "a screen that is only a prompt shows it"
        );
        assert_eq!(preview_line(&lines(&["", " "])), "No output yet");
        assert_eq!(preview_line(&[]), "No output yet");
    }

    #[test]
    fn the_search_matches_the_shown_name_or_the_shell() {
        assert!(matches_query("-bash", ""));
        assert!(matches_query("-bash", "  BASH "));
        assert!(matches_query("claude", "cla"));
        assert!(!matches_query("-bash", "zsh"));
        assert_eq!(
            no_match_title(" zsh "),
            "Nothing matches \u{201c}zsh\u{201d}"
        );
    }

    fn session(cols: u16) -> SessionInfo {
        SessionInfo {
            id: "t1".into(),
            title: "-bash".into(),
            rows: 37,
            cols,
            exit_status: None,
            desk_window: false,
            phone_size: false,
            phone_holder: None,
            cwd: Some("~".into()),
            started_at: 0,
            shell: Some("bash".into()),
        }
    }

    #[test]
    fn the_bar_names_the_phone_that_holds_the_size_not_the_one_on_screen() {
        let phones = [
            ("a".to_string(), "Pixel 9".to_string()),
            ("b".to_string(), "Galaxy".to_string()),
        ];
        let mut info = session(132);
        info.rows = 36;
        assert_eq!(size_words(&info, &phones), "132 \u{d7} 36");
        info.phone_size = true;
        info.phone_holder = Some("b".into());
        assert_eq!(
            size_words(&info, &phones),
            "132 \u{d7} 36 \u{b7} set by Galaxy"
        );
        info.phone_holder = Some("a".into());
        assert_eq!(
            size_words(&info, &phones),
            "132 \u{d7} 36 \u{b7} set by Pixel 9"
        );
        info.phone_holder = Some("gone".into());
        assert_eq!(
            size_words(&info, &phones),
            "132 \u{d7} 36 \u{b7} set by a device"
        );
        info.phone_holder = None;
        assert_eq!(
            size_words(&info, &[]),
            "132 \u{d7} 36 \u{b7} set by a device"
        );
    }

    #[test]
    fn the_preview_keeps_the_sessions_own_width() {
        crate::test_display::run(|| {
            let scroll = preview_screen(&session(99));
            assert_eq!(scroll.hscrollbar_policy(), gtk::PolicyType::Automatic);
            let label = scroll
                .child()
                .and_then(|child| child.downcast::<gtk::Viewport>().ok())
                .and_then(|viewport| viewport.child())
                .and_then(|child| child.downcast::<gtk::Label>().ok())
                .expect("the preview's label");
            assert!(!label.wraps(), "never re-wrapped");
            assert_eq!(label.width_chars(), 99);
            assert_eq!(label.valign(), gtk::Align::Start, "no gap above the text");
        });
    }

    /// An open session's detail is a real terminal (or, built without VTE,
    /// the preview).
    #[test]
    fn an_open_session_gets_an_interactive_terminal() {
        crate::test_display::run(|| {
            let (split, parts) = detail_skeleton(&session(99));
            assert_eq!(parts.id, "t1");
            let live = named_widgets(split.upcast_ref(), "terminal-live:t1");
            #[cfg(feature = "vte")]
            {
                assert_eq!(live.len(), 1);
                assert!(live[0].is::<vte4::Terminal>());
                assert!(live[0].is_focusable());
                assert!(named_widgets(split.upcast_ref(), "terminal-detail:").is_empty());
            }
            #[cfg(not(feature = "vte"))]
            {
                assert!(live.is_empty());
                assert_eq!(
                    named_widgets(split.upcast_ref(), "terminal-detail:t1").len(),
                    1
                );
            }
        });
    }

    /// The desk starts shells only: New terminal's menu is the folders to
    /// start in (Claude Code and Codex start from the phone).
    #[test]
    fn the_desk_offers_one_new_terminal_and_no_agents() {
        crate::test_display::run(|| {
            let folders = gtk::gio::Menu::new();
            folders.append(Some("Home folder"), Some("win.new-terminal-in::~"));
            let button = new_terminal_button(&folders);
            let target = button.action_target_value().and_then(|v| v.get::<String>());
            assert_eq!(target.as_deref(), Some("shell"));
            let menu = button.menu_model().expect("a menu");
            assert_eq!(menu.n_items(), 1, "only the Start in section");
            assert_eq!(
                menu.item_link(0, gtk::gio::MENU_LINK_SECTION),
                Some(folders.upcast())
            );
        });
    }

    fn labels(widget: &gtk::Widget, out: &mut Vec<String>) {
        if let Some(button) = widget
            .downcast_ref::<gtk::Button>()
            .filter(|b| b.is_visible())
        {
            out.extend(button.label().map(String::from));
        }
        let mut child = widget.first_child();
        while let Some(next) = child {
            labels(&next, out);
            child = next.next_sibling();
        }
    }

    fn device(access: bool) -> DeviceView {
        let info = crate::device_links::device_info::DeviceInfo {
            id: "phone".into(),
            name: "Pixel 9".into(),
            device_type: "phone".into(),
            protocol_version: 9,
            incoming_capabilities: Vec::new(),
            outgoing_capabilities: Vec::new(),
            caps: Vec::new(),
            instance_id: None,
            app_version: None,
        };
        let mut view = DeviceView::from_info(&info, "127.0.0.1".into(), true);
        view.terminal_access = access;
        view
    }

    /// The empty page teaches (start one here, pick it up on the phone) and
    /// has one way to start; with access off it says so and still starts
    /// one; neither shows the other's words.
    #[test]
    fn the_empty_page_teaches_and_the_off_page_says_why() {
        crate::test_display::run(|| {
            let resources = crate::load_resources().expect("the bundled resources");
            gtk::gio::resources_register(&resources);
            let app = adw::Application::builder()
                .application_id("derx06.desklink.com.test")
                .build();
            let window = super::super::DesklinkWindow::new(&app);
            let page = Page::new(&window);
            // Shown (a page starts with its states hidden) so the visible
            // buttons count.
            page.empty.root.set_visible(true);
            page.off.root.set_visible(true);
            assert_eq!(page.empty.title.label(), "No terminals open");
            assert_eq!(
                page.empty.body.label(),
                "Start one here, or open one from the device. Both can type."
            );
            let mut found = Vec::new();
            labels(page.empty.root.upcast_ref(), &mut found);
            assert_eq!(found, ["New terminal"]);
            let mut found = Vec::new();
            labels(page.off.root.upcast_ref(), &mut found);
            assert_eq!(found, ["Allow terminals", "Open Settings"]);
        });
    }

    /// New terminal is the header's action on the list and gives it up (and
    /// its words) as the page needs: the one filled button at the title, an
    /// icon only on a compact window. (Needs a display.)
    #[test]
    fn new_terminal_is_the_titles_action_on_the_list_and_the_open_terminal() {
        use adw::subclass::prelude::ObjectSubclassIsExt;
        crate::test_display::run(|| {
            let resources = crate::load_resources().expect("the bundled resources");
            gtk::gio::resources_register(&resources);
            let app = adw::Application::builder()
                .application_id("derx06.desklink.com.test")
                .build();
            let window = super::super::DesklinkWindow::new(&app);
            let page = Page::new(&window);
            let held = || {
                let slot = window
                    .imp()
                    .title_actions
                    .borrow()
                    .clone()
                    .expect("the slot");
                let mut found = Vec::new();
                let mut child = slot.first_child();
                while let Some(widget) = child {
                    found.push(widget.widget_name().to_string());
                    child = widget.next_sibling();
                }
                found
            };
            page.install_actions(&window);
            assert_eq!(held(), ["new-terminal"]);
            assert_eq!(page.new_words.label(), "New terminal");
            window.imp().compact.set(true);
            page.install_actions(&window);
            assert_eq!(page.new_words.label(), "", "the icon alone when compact");
            window.imp().compact.set(false);
            page.detail_id.replace(Some("t1".into()));
            page.install_actions(&window);
            assert_eq!(held(), ["new-terminal"], "an open terminal keeps it");
        });
    }

    /// A card is one button: its name, its state and its last output are what
    /// a screen reader gets, its status says "Only on this computer" until a
    /// phone has it, and a click anywhere on it is the only way in (no
    /// hover-only control). The mini terminal has a line for each of the six.
    #[test]
    fn a_card_is_one_button_that_names_its_state() {
        crate::test_display::run(|| {
            let phone = device(true);
            let alone = card(Default::default(), &session(80), &[], &phone);
            assert_eq!(alone.widget_name(), "terminal-tile:t1");
            assert!(alone.is_focusable() && alone.has_css_class("dl-term-card"));
            let mut found = Vec::new();
            labels(alone.upcast_ref(), &mut found);
            assert!(found.is_empty(), "no inner button to miss: {found:?}");
            let pill = named_widgets(alone.upcast_ref(), "terminal-status:t1").remove(0);
            let words = |pill: &gtk::Widget| {
                pill.last_child()
                    .and_downcast::<gtk::Label>()
                    .map(|label| label.text().to_string())
                    .unwrap()
            };
            assert_eq!(words(&pill), "Only on this computer");
            // The shared wording is never cut.
            let label = pill.last_child().and_downcast::<gtk::Label>().unwrap();
            assert_eq!(label.ellipsize(), gtk::pango::EllipsizeMode::None);
            let open = card(Default::default(), &session(80), &["phone".into()], &phone);
            let pill = named_widgets(open.upcast_ref(), "terminal-status:t1").remove(0);
            assert_eq!(words(&pill), "Open on Pixel 9");
            // In place: the pill takes the new words and status and no other.
            let pill = pill.downcast::<gtk::Box>().unwrap();
            set_status(&pill, Status::Warn, "Waiting for your input");
            assert_eq!(words(pill.upcast_ref()), "Waiting for your input");
            assert!(pill.has_css_class("warn") && !pill.has_css_class("live"));
            // A session that printed nothing says so in the first of six lines.
            let screen = named_widgets(open.upcast_ref(), "terminal-lines:t1").remove(0);
            let mut lines = Vec::new();
            let mut child = screen.first_child();
            while let Some(line) = child {
                lines.push(
                    line.downcast_ref::<gtk::Label>()
                        .unwrap()
                        .text()
                        .to_string(),
                );
                child = line.next_sibling();
            }
            assert_eq!(lines.len(), CARD_LINES);
            assert_eq!(lines[0], "No output yet");
        });
    }

    /// The tile's tint and the screen reader's words, literally.
    #[test]
    fn a_card_has_a_tint_and_a_spoken_label() {
        assert_eq!(tile_tint(None, Status::Live), "dl-tint-blue");
        assert_eq!(tile_tint(None, Status::Warn), "dl-tint-amber");
        assert_eq!(tile_tint(None, Status::Idle), "dl-tint-green");
        assert_eq!(tile_tint(Some(0), Status::Idle), "dl-tint-grey");
        assert_eq!(tile_tint(Some(2), Status::Err), "dl-tint-pink");
        assert_eq!(
            card_label("Shell", "Only on this computer", "ls"),
            "Terminal Shell, only on this computer, last output: ls"
        );
        assert_eq!(
            card_label("bash", "Exited (2)", "No output yet"),
            "Terminal bash, exited (2), last output: No output yet"
        );
    }

    /// Output is drawn in colour on the dark panel, the cursor block follows a
    /// running terminal's last line, an ended one has none, and high contrast
    /// is plain text.
    #[test]
    fn the_mini_terminal_draws_colour_and_a_cursor_for_a_running_terminal() {
        crate::test_display::run(|| {
            let screen = gtk::Box::new(gtk::Orientation::Vertical, 0);
            for _ in 0..CARD_LINES {
                screen.append(&gtk::Label::builder().use_markup(true).build());
            }
            let mut parser = vt100::Parser::new(6, 40, 0);
            parser.process(b"\x1b[32mok\x1b[0m done\r\n\x1b[31mfail\x1b[0m");
            let rows = (0..6)
                .map(|r| spans::row_spans(parser.screen(), r, 120))
                .collect();
            let lines = spans::tail(rows, CARD_LINES);
            let text = |n: usize| {
                let mut child = screen.first_child();
                for _ in 0..n {
                    child = child.and_then(|c| c.next_sibling());
                }
                child
                    .and_downcast::<gtk::Label>()
                    .unwrap()
                    .text()
                    .to_string()
            };
            fill_screen(&screen, &lines, true, true);
            assert_eq!(text(0), "ok done");
            assert_eq!(text(1), "fail \u{2588}", "the cursor follows the last line");
            fill_screen(&screen, &lines, false, true);
            assert_eq!(text(1), "fail", "an ended terminal has no cursor");
            let first = screen.first_child().and_downcast::<gtk::Label>().unwrap();
            assert!(first.label().contains("foreground=\"#7ee787\""));
            fill_screen(&screen, &lines, false, false);
            assert!(
                !first.label().contains("foreground"),
                "plain in high contrast"
            );
        });
    }

    /// Stacked on a narrow window the panel folds behind "Details".
    #[test]
    fn the_side_panel_folds_away_when_narrow() {
        crate::test_display::run(|| {
            let (split, parts) = detail_skeleton(&session(80));
            let details = named_widgets(split.upcast_ref(), "terminal-details")
                .pop()
                .and_then(|widget| widget.downcast::<gtk::ToggleButton>().ok())
                .expect("the Details button");
            assert!(parts.side.is_visible() && !details.is_visible());
            split.set_orientation(gtk::Orientation::Vertical);
            assert!(!parts.side.is_visible() && details.is_visible());
            details.set_active(true);
            assert!(parts.side.is_visible());
            split.set_orientation(gtk::Orientation::Horizontal);
            assert!(parts.side.is_visible() && !details.is_visible());
        });
    }
}
