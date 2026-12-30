//! Notes & Clipboard: one page, three tabs (Notes | Snippets | Clipboard
//! history) switched in the header bar, with the tab's one filled action
//! beside the switcher (New note, Add a snippet). On a narrow window the
//! switcher drops under the header. The clipboard sharing switch is at the
//! head of the Clipboard tab (and in Settings). Replaces the Clipboard page
//! and the Notes page of earlier builds.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;

use super::ui_kit::{self, Tone};
use super::{clipboard, notes, DesklinkWindow};
use crate::device_links::daemon::DaemonCommand;
use crate::device_links::device::DeviceView;

/// The tabs, in order: (name, title, icon).
pub(super) const TABS: [(&str, &str, &str); 3] = [
    ("notes", "Notes", "desklink-edit-note-symbolic"),
    ("snippets", "Snippets", "desklink-keep-symbolic"),
    (
        "clipboard",
        "Clipboard history",
        "desklink-content-paste-symbolic",
    ),
];

/// What a tab says on the switcher under the header of a narrow window (the
/// third is shorter than its title).
fn short_label(name: &str, title: &'static str) -> &'static str {
    if name == "clipboard" {
        "Clipboard"
    } else {
        title
    }
}

/// The tab a (possibly old) page name opens: `clipboard` and `snippets` are
/// tabs of this page now.
pub(super) fn tab_of(name: &str) -> Option<&'static str> {
    TABS.iter()
        .find(|(tab, _, _)| *tab == name)
        .map(|(tab, _, _)| *tab)
}

#[derive(Debug)]
pub(super) struct Page {
    pub(super) root: gtk::Widget,
    pub(super) notes: notes::Page,
    vault: super::vault_banner::VaultBanner,
    stack: adw::ViewStack,
    /// What the header bar holds: the switcher, then each tab's own action
    /// (only the shown tab's is visible).
    header: Vec<gtk::Widget>,
    snippets: gtk::Box,
    history: gtk::Box,
    switch: gtk::Switch,
    share_row: adw::ActionRow,
    /// The notes generation the Snippets tab was drawn from.
    snippets_shown: Cell<u64>,
    /// What the Clipboard history tab was drawn from.
    history_shown: RefCell<String>,
    /// Set while the switch is being moved by code, not by a click.
    syncing: Rc<Cell<bool>>,
    /// The phone the sharing switch is about.
    device: Rc<RefCell<String>>,
}

/// A tab's body: scrolled, centred, with page margins.
fn tab_body(content: &gtk::Box) -> gtk::ScrolledWindow {
    content.set_margin_top(12);
    content.set_margin_bottom(28);
    content.set_margin_start(24);
    content.set_margin_end(24);
    gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .child(
            &adw::Clamp::builder()
                .maximum_size(720)
                .child(content)
                .build(),
        )
        .build()
}

/// Moves a switcher made by [`ui_kit::segmented`] to the `index`th choice.
fn pick(switcher: &gtk::Box, index: usize) {
    let mut child = switcher.first_child();
    for _ in 0..index {
        child = child.and_then(|widget| widget.next_sibling());
    }
    if let Some(segment) = child.and_downcast::<gtk::ToggleButton>() {
        segment.set_active(true);
    }
}

/// A switcher over the three tabs with `labels`; choosing one shows it.
fn switcher(labels: [&str; 3], stack: &adw::ViewStack) -> gtk::Box {
    let stack = stack.downgrade();
    let switcher = ui_kit::segmented(&labels, 0, move |index| {
        if let Some(stack) = stack.upgrade() {
            stack.set_visible_child_name(TABS[index].0);
        }
    });
    switcher.update_property(&[gtk::accessible::Property::Label(
        "Notes, snippets, clipboard",
    )]);
    switcher
}

impl Page {
    /// Saves a note being typed (the window is closing).
    pub(super) fn flush(&self) -> bool {
        self.notes.flush()
    }

    /// Puts the tab switcher and the tab's action in the header bar.
    pub(super) fn install_actions(&self, win: &DesklinkWindow) {
        // At the end of the serif title, the filled action last (the canvas).
        win.set_title_actions(&self.header);
    }

    pub(super) fn new(win: &DesklinkWindow) -> Self {
        let notes = notes::Page::new(win);
        let snippets = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .build();
        let history = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .build();

        // The sharing switch: the head of the Clipboard tab.
        let switch = gtk::Switch::builder().valign(gtk::Align::Center).build();
        switch.update_property(&[gtk::accessible::Property::Label("Share clipboard")]);
        let share_row = ui_kit::list_row(
            "desklink-content-paste-symbolic",
            Tone::Neutral,
            "Share clipboard",
            Some(clipboard::sharing_note()),
        );
        // The whole sentence, however narrow (a row cuts it at three lines).
        share_row.set_subtitle_lines(0);
        share_row.add_suffix(&switch);
        share_row.set_activatable_widget(Some(&switch));
        let clip_body = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(8)
            .build();
        let share_group = ui_kit::row_group(std::slice::from_ref(&share_row));
        share_group.add_css_class("dl-flat");
        clip_body.append(&share_group);
        clip_body.append(&history);

        let stack = adw::ViewStack::new();
        stack.add_titled_with_icon(&notes.root, Some(TABS[0].0), TABS[0].1, TABS[0].2);
        stack.add_titled_with_icon(&tab_body(&snippets), Some(TABS[1].0), TABS[1].1, TABS[1].2);
        stack.add_titled_with_icon(&tab_body(&clip_body), Some(TABS[2].0), TABS[2].1, TABS[2].2);

        // In the header bar; on a narrow window one under it (`apply_layout`
        // and `hide_for_narrow` show the one that fits).
        let in_header = switcher(TABS.map(|(_, title, _)| title), &stack);
        in_header.set_widget_name("tabs-switcher");
        // As wide as its words, not three of the widest: the header is full.
        in_header.set_homogeneous(false);
        let under = switcher(
            TABS.map(|(name, title, _)| short_label(name, title)),
            &stack,
        );
        let strip = gtk::Box::builder()
            .margin_start(12)
            .margin_end(12)
            .margin_top(8)
            .margin_bottom(4)
            .css_classes(["dl-page-edges"])
            .visible(false)
            .build();
        strip.set_widget_name("tabs-strip");
        under.set_hexpand(true);
        strip.append(&under);

        // "Add a snippet": takes you to the entry at the top of the list.
        let add_snippet = ui_kit::button(
            ui_kit::ButtonKind::Primary,
            "Add a snippet",
            Some("desklink-add-symbolic"),
        );
        super::transfers::mark_compact(&add_snippet);
        add_snippet.set_tooltip_text(Some("Add a snippet"));
        {
            let snippets = snippets.clone();
            add_snippet.connect_clicked(move |_| {
                for entry in super::named_widgets(snippets.upcast_ref(), "snippet-entry") {
                    entry.grab_focus();
                }
            });
        }
        // The filled action of the tab shown. One slot as wide as the widest,
        // so the switcher beside it stays where it is from tab to tab.
        let action = gtk::Stack::builder()
            .hhomogeneous(true)
            .transition_type(gtk::StackTransitionType::Crossfade)
            .build();
        action.add_named(&notes.bar, Some("notes"));
        let snippet_bar = gtk::Box::builder().spacing(6).build();
        snippet_bar.append(&notes::notebook_picker());
        snippet_bar.append(&add_snippet);
        action.add_named(&snippet_bar, Some("snippets"));
        action.add_named(
            &gtk::Box::new(gtk::Orientation::Horizontal, 0),
            Some("none"),
        );
        // The tab shown decides the switchers' choice and the action.
        {
            let (a, b) = (in_header.clone(), under.clone());
            let action = action.clone();
            stack.connect_visible_child_name_notify(move |stack| {
                let name = stack.visible_child_name();
                let index = TABS
                    .iter()
                    .position(|(tab, _, _)| Some(*tab) == name.as_deref())
                    .unwrap_or(0);
                pick(&a, index);
                pick(&b, index);
                action.set_visible_child_name(["notes", "snippets", "none"][index]);
            });
        }
        let header = vec![in_header.upcast(), action.upcast()];

        let root = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .build();
        let vault = super::vault_banner::VaultBanner::new(
            "notes",
            "notes and snippets",
            crate::device_links::notes::retry_blocked,
            crate::device_links::notes::start_fresh_blocked,
        );
        root.append(&vault.root);
        root.append(&strip);
        stack.set_vexpand(true);
        root.append(&stack);

        let page = Self {
            root: root.upcast(),
            notes,
            vault,
            stack,
            header,
            snippets,
            history,
            switch,
            share_row,
            snippets_shown: Cell::new(u64::MAX),
            history_shown: RefCell::default(),
            syncing: Rc::new(Cell::new(false)),
            device: Rc::default(),
        };
        let (window, syncing) = (win.downgrade(), Rc::clone(&page.syncing));
        let device = Rc::clone(&page.device);
        page.switch.connect_active_notify(move |switch| {
            if syncing.get() {
                return;
            }
            if let Some(window) = window.upgrade() {
                if let Some(daemon) = window.daemon() {
                    // The row names one phone: only its own choice changes.
                    daemon.send(DaemonCommand::SetPeerPref(
                        device.borrow().clone(),
                        crate::device_links::config::PeerPref::Clipboard,
                        switch.is_active(),
                    ));
                }
                window.refresh_soon();
            }
        });
        page
    }

    /// Shows one of the tabs.
    pub(super) fn show_tab(&self, tab: &str) {
        if tab_of(tab).is_some() {
            self.stack.set_visible_child_name(tab);
        }
    }

    pub(super) fn update(&self, device: &DeviceView) {
        self.device.replace(device.id.clone());
        let on = crate::device_links::config::app_settings().shares_clipboard_with(&device.id);
        self.share_row
            .set_title(&gtk::glib::markup_escape_text(&format!(
                "Share clipboard with {}",
                device.name
            )));
        self.share_row
            .set_subtitle(&gtk::glib::markup_escape_text(clipboard::sharing_note()));
        if self.switch.is_active() != on {
            self.syncing.set(true);
            self.switch.set_active(on);
            self.syncing.set(false);
        }
        self.notes.update();
        self.vault.update();
        let generation = crate::device_links::notes::generation();
        if self.snippets_shown.replace(generation) != generation {
            clipboard::fill_snippets(&self.snippets);
        }
        // Sharing on, nothing copied yet, and the phone has yet to allow it:
        // the empty state carries "Ask on device".
        let step = on
            .then(|| {
                super::requirements::phone_step(
                    &super::requirements::PhoneFacts::from_device(device),
                    "clipboard",
                )
            })
            .flatten();
        let key = clipboard::history_key(on, step.as_ref());
        if *self.history_shown.borrow() != key {
            self.history_shown.replace(key);
            while let Some(child) = self.history.first_child() {
                self.history.remove(&child);
            }
            let switch = self.switch.downgrade();
            self.history.append(&clipboard::history_box(
                on,
                step.as_ref(),
                Rc::new(move || {
                    if let Some(switch) = switch.upgrade() {
                        switch.set_active(true);
                    }
                }),
            ));
        }
        clipboard::refresh_times(self.history.upcast_ref());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The switcher in the header chooses the tab, the filled action follows
    /// the tab (New note, Add a snippet, none) in one slot that keeps its
    /// width, and the switcher moves with a tab chosen by code (Find
    /// anything, Ctrl+3). (Needs a display.)
    #[test]
    fn the_header_switches_the_tabs_and_shows_the_tabs_action() {
        use adw::subclass::prelude::ObjectSubclassIsExt;
        crate::test_display::run(|| {
            let resources = crate::load_resources().expect("the bundled resources");
            gtk::gio::resources_register(&resources);
            let app = adw::Application::builder()
                .application_id("derx06.desklink.com.test")
                .build();
            let window = DesklinkWindow::new(&app);
            let page = Page::new(&window);
            let [switcher, action]: [gtk::Widget; 2] = page.header.clone().try_into().unwrap();
            let switcher = switcher.downcast::<gtk::Box>().unwrap();
            let action = action.downcast::<gtk::Stack>().unwrap();
            assert_eq!(switcher.widget_name(), "tabs-switcher");
            assert!(action.is_hhomogeneous(), "the switcher does not move");
            let words = |switcher: &gtk::Box| {
                let mut out = Vec::new();
                let mut child = switcher.first_child();
                while let Some(widget) = child {
                    if let Some(segment) = widget.downcast_ref::<gtk::ToggleButton>() {
                        out.push((
                            segment.label().unwrap_or_default().to_string(),
                            segment.is_active(),
                        ));
                    }
                    child = widget.next_sibling();
                }
                out
            };
            let chosen = |switcher: &gtk::Box| {
                words(switcher)
                    .into_iter()
                    .find_map(|(label, on)| on.then_some(label))
            };
            assert_eq!(
                words(&switcher)
                    .iter()
                    .map(|(l, _)| l.as_str())
                    .collect::<Vec<_>>(),
                ["Notes", "Snippets", "Clipboard history"]
            );
            assert_eq!(chosen(&switcher).as_deref(), Some("Notes"));
            assert_eq!(action.visible_child_name().as_deref(), Some("notes"));
            assert_eq!(page.stack.visible_child_name().as_deref(), Some("notes"));

            // A click on the second segment.
            let second = switcher
                .first_child()
                .and_then(|w| w.next_sibling())
                .unwrap();
            second
                .downcast::<gtk::ToggleButton>()
                .unwrap()
                .set_active(true);
            assert_eq!(page.stack.visible_child_name().as_deref(), Some("snippets"));
            assert_eq!(action.visible_child_name().as_deref(), Some("snippets"));

            // A tab opened by code: the switcher and the action follow.
            page.show_tab("clipboard");
            assert_eq!(chosen(&switcher).as_deref(), Some("Clipboard history"));
            assert_eq!(action.visible_child_name().as_deref(), Some("none"));
            page.show_tab("notes");
            assert_eq!(chosen(&switcher).as_deref(), Some("Notes"));
            assert_eq!(action.visible_child_name().as_deref(), Some("notes"));

            // The window puts them at the end of the serif title.
            page.install_actions(&window);
            assert!(window
                .imp()
                .title_actions
                .borrow()
                .as_ref()
                .is_some_and(|slot| slot.first_child().is_some()));
        });
    }

    /// The switcher under the header (compact or crowded windows) says the
    /// third tab in one short word.
    #[test]
    fn the_switcher_under_the_header_has_a_short_word_for_the_third_tab() {
        assert_eq!(short_label("clipboard", "Clipboard history"), "Clipboard");
        assert_eq!(short_label("notes", "Notes"), "Notes");
    }

    /// With nothing copied and sharing off, the empty state teaches and has
    /// the one button that turns it on; on, it only says where things show.
    /// (Needs a display.)
    #[test]
    fn the_empty_history_has_turn_on_sharing_when_sharing_is_off() {
        crate::test_display::run(|| {
            let turned = Rc::new(Cell::new(0));
            let counted = Rc::clone(&turned);
            let off = clipboard::history_rows(
                Vec::new(),
                false,
                None,
                Rc::new(move || counted.set(counted.get() + 1)),
            );
            let mut found = Vec::new();
            let mut stack = vec![off.clone().upcast::<gtk::Widget>()];
            while let Some(widget) = stack.pop() {
                if let Some(label) = widget.downcast_ref::<gtk::Label>() {
                    found.push(label.label().to_string());
                }
                if let Some(button) = widget.downcast_ref::<gtk::Button>() {
                    if button.label().as_deref() == Some("Turn on sharing") {
                        button.emit_clicked();
                    }
                }
                let mut child = widget.first_child();
                while let Some(next) = child {
                    child = next.next_sibling();
                    stack.push(next);
                }
            }
            assert!(
                found.iter().any(|l| l == "Clipboard sharing is off"),
                "{found:?}"
            );
            assert_eq!(turned.get(), 1, "Turn on sharing asks for sharing on, once");

            let on = clipboard::history_rows(Vec::new(), true, None, Rc::new(|| {}));
            let mut found = Vec::new();
            let mut stack = vec![on.upcast::<gtk::Widget>()];
            while let Some(widget) = stack.pop() {
                if let Some(label) = widget.downcast_ref::<gtk::Label>() {
                    found.push(label.label().to_string());
                }
                assert!(
                    widget
                        .downcast_ref::<gtk::Button>()
                        .is_none_or(|b| b.label().as_deref() != Some("Turn on sharing")),
                    "no Turn on sharing while it is on"
                );
                let mut child = widget.first_child();
                while let Some(next) = child {
                    child = next.next_sibling();
                    stack.push(next);
                }
            }
            assert!(found.iter().any(|l| l == "Nothing copied yet"), "{found:?}");
        });
    }

    /// A history with items lists each with the phone or computer it came
    /// from, newest first, and a Pin and a Copy button that name the text.
    /// (Needs a display.)
    #[test]
    fn the_history_lists_its_items_newest_first_with_pin_and_copy() {
        use crate::device_links::daemon::clipboard::ClipboardItem;
        crate::test_display::run(|| {
            let now = gtk::glib::DateTime::now_local().unwrap().to_unix() as u64;
            let items = vec![
                ClipboardItem {
                    text: "482 913".into(),
                    from: Some("Pixel 9".into()),
                    device: None,
                    at: now - 300,
                },
                ClipboardItem {
                    text: "cargo test".into(),
                    from: None,
                    device: None,
                    at: now - 3 * 3600,
                },
            ];
            let list = clipboard::history_rows(items, true, None, Rc::new(|| {}));
            let mut titles = Vec::new();
            let mut tooltips = Vec::new();
            // Tree order, as drawn: first row at the top.
            fn walk(
                widget: &gtk::Widget,
                titles: &mut Vec<(String, String)>,
                tooltips: &mut Vec<String>,
            ) {
                if let Some(row) = widget.downcast_ref::<adw::ActionRow>() {
                    titles.push((row.title().to_string(), row.subtitle().unwrap().to_string()));
                }
                if let Some(button) = widget.downcast_ref::<gtk::Button>() {
                    tooltips.extend(button.tooltip_text().map(|t| t.to_string()));
                }
                let mut child = widget.first_child();
                while let Some(next) = child {
                    child = next.next_sibling();
                    walk(&next, titles, tooltips);
                }
            }
            walk(list.upcast_ref(), &mut titles, &mut tooltips);
            assert_eq!(
                titles,
                [
                    (
                        "482 913".to_string(),
                        "From Pixel 9 · 5 min ago".to_string()
                    ),
                    (
                        "cargo test".to_string(),
                        "From this computer · 3 h ago".to_string()
                    ),
                ],
                "newest first, as drawn"
            );
            tooltips.sort();
            assert_eq!(
                tooltips,
                ["Copy", "Copy", "Pin as a snippet", "Pin as a snippet"]
            );
        });
    }
}
