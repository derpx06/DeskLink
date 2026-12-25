//! "Get started": what DeskLink does, one card each, with the button that
//! does it or opens the right place. The phone's Get started guide is the
//! same list in the same words, said from the phone's side.
//!
//! The cards are `present::guide`'s; [`show`] draws them in a dialog and
//! [`run`] maps a button onto what the palette, the setup rows and the menu
//! already do.

use adw::prelude::*;
#[cfg(test)]
use gtk::gio;
use gtk::glib;

use super::palette_model::{Action, Target};
use super::requirements::{self, Fix, PhoneFacts};
use super::ui_kit::{self, ButtonKind};
use super::DesklinkWindow;
pub(super) use crate::present::guide::{
    cards, settings, settings_part, Card, Do, Facts, REPLAY, SUBTITLE, TITLE,
};
use crate::shell_dbus::ExtensionStatus;

/// DeskLink's menu in GNOME's top bar; `None` where GNOME is not running.
fn top_bar(extension: Option<ExtensionStatus>) -> Card {
    let top_bar = "DeskLink in GNOME's top bar: send files, ring or lock in one click.";
    let (how, not_now, buttons) = match extension {
        None => (
            top_bar.to_string(),
            Some("Only on GNOME. Here, use this window or DeskLink's tray icon.".to_string()),
            Vec::new(),
        ),
        Some(ExtensionStatus::Off) => (
            format!("{top_bar} {}", requirements::EXTENSION_NOTE),
            None,
            vec![("Turn on".to_string(), Do::Fix(Fix::TurnOnExtension))],
        ),
        Some(ExtensionStatus::NeedsLogin) => (
            top_bar.to_string(),
            Some("Log out and back in to see it.".to_string()),
            vec![("Log out…".to_string(), Do::Fix(Fix::LogOut))],
        ),
        Some(ExtensionStatus::Active) => (format!("{top_bar} It is on."), None, Vec::new()),
        Some(ExtensionStatus::OutOfDate) => (
            top_bar.to_string(),
            Some("This GNOME is newer than the menu supports. Update DeskLink.".to_string()),
            Vec::new(),
        ),
    };
    Card {
        id: "top-bar",
        icon: "desklink-more-horiz-symbolic",
        title: "Top bar menu",
        how,
        not_now,
        buttons,
    }
}

/// The command that opens DeskLink's ports (TCP 1716 to 1764, UDP 1716 and
/// mDNS) in the firewall this computer has, if it has one we know.
fn firewall_command() -> Option<String> {
    // ponytail: the ports are `daemon::network`'s; keep them in step if they move.
    if glib::find_program_in_path("firewall-cmd").is_some() {
        Some(
            "sudo firewall-cmd --permanent --add-port=1716-1764/tcp --add-port=1716/udp \
             --add-service=mdns && sudo firewall-cmd --reload"
                .into(),
        )
    } else if glib::find_program_in_path("ufw").is_some() {
        Some(
            "sudo ufw allow 1716:1764/tcp && sudo ufw allow 1716/udp && sudo ufw allow \
             5353/udp"
                .into(),
        )
    } else {
        None
    }
}

/// This computer and the selected paired phone, as they are now.
fn facts_now(window: &DesklinkWindow) -> Facts {
    let paired = window.paired_devices();
    let selected = window.selected_id();
    let phone = paired
        .iter()
        .find(|device| Some(&device.id) == selected.as_ref())
        .or_else(|| paired.first())
        .map(PhoneFacts::from_device);
    let extension = if cfg!(test) {
        None
    } else {
        crate::shell_dbus::extension_possible().then(crate::shell_dbus::extension_status)
    };
    Facts {
        phone,
        corner: Some(top_bar(extension)),
        displays: glib::find_program_in_path("gnome-control-center").is_some(),
        firewall: firewall_command(),
        ..Facts::default()
    }
}

/// Does what a card's button says.
pub(super) fn run(window: &DesklinkWindow, what: &Do) {
    match what {
        Do::Run(target) => super::palette::run(window, target),
        Do::Fix(fix) => requirements::run(
            window,
            &requirements::Need {
                id: "guide",
                on_phone: false,
                title: String::new(),
                detail: String::new(),
                fix: fix.clone(),
                allow: None,
            },
        ),
        Do::Discover => {
            gtk::prelude::WidgetExt::activate_action(window, "win.discover", None).ok();
        }
        Do::Displays => open_display_settings(),
        Do::SystemPage(_) => {}
    }
}

/// The desktop's display settings, in their own window. Reaped when it is
/// closed, so it never lingers as a zombie of DeskLink (F23).
pub(super) fn open_display_settings() {
    if let Some(settings) = glib::find_program_in_path("gnome-control-center") {
        spawn_reaped(std::process::Command::new(settings).arg("display"));
    }
}

/// Starts `command` and waits for it on its own thread; its pid, if it started.
fn spawn_reaped(command: &mut std::process::Command) -> Option<u32> {
    let mut child = command.spawn().ok()?;
    let pid = child.id();
    std::thread::spawn(move || drop(child.wait()));
    Some(pid)
}

fn label(text: &str, classes: &[&str]) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .xalign(0.0)
        .css_classes(classes)
        .build()
}

/// One card as a row of the flat list: icon, title, how, and (a card that
/// cannot run now) why; its first button is pressed by the whole row. That
/// button is a chevron, or, when the card needs a step first, the step's words.
/// The others sit under the words. Closes the guide, then does its thing.
fn card_row(
    card: &Card,
    dialog: &adw::Dialog,
    window: &DesklinkWindow,
) -> (gtk::ListBoxRow, Option<gtk::Button>) {
    let glyph = ui_kit::icon_square(card.icon, ui_kit::Tone::Neutral);
    glyph.set_valign(gtk::Align::Start);
    let text = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(2)
        .hexpand(true)
        .valign(gtk::Align::Center)
        .build();
    let title = label(card.title, &["dl-need-title"]);
    title.set_accessible_role(gtk::AccessibleRole::Heading);
    title.update_property(&[gtk::accessible::Property::Level(2)]);
    text.append(&title);
    text.append(&label(&card.how, &["dl-secondary"]));
    let mut spoken = format!("{}. {}", card.title, card.how);
    if let Some(why) = &card.not_now {
        let line = gtk::Box::builder()
            .spacing(6)
            .css_classes(["dl-guide-not-now"])
            .build();
        line.append(
            &gtk::Image::builder()
                .icon_name("desklink-info-symbolic")
                .pixel_size(16)
                .valign(gtk::Align::Start)
                .accessible_role(gtk::AccessibleRole::Presentation)
                .build(),
        );
        line.append(&label(why, &[]));
        text.append(&line);
        spoken = format!("{spoken} {why}");
    }
    let head = gtk::Box::builder().spacing(12).build();
    head.append(&glyph);
    head.append(&text);
    let mut first = None;
    let extra = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .homogeneous(false)
        .max_children_per_line(3)
        .column_spacing(8)
        .row_spacing(8)
        .halign(gtk::Align::Start)
        .build();
    for (index, (words, what)) in card.buttons.iter().enumerate() {
        // "Pair a device first." says the step in the row: its button is the
        // row's chevron, not the same button on every row of the list.
        let pairs = matches!(what, Do::Run(Target::Action(Action::PairAnother)));
        let button = match (index, card.not_now.is_some() && !pairs) {
            (0, false) => {
                // Not a Tab stop of its own: the row is.
                let chevron = ui_kit::icon_button("desklink-chevron-right-symbolic", words);
                chevron.set_focusable(false);
                chevron
            }
            (0, true) => ui_kit::button(ButtonKind::Tonal, words, None),
            _ => ui_kit::button(ButtonKind::Outline, words, None),
        };
        button.set_valign(gtk::Align::Center);
        button.set_widget_name(&format!("guide-{}-{index}", card.id));
        button.update_property(&[
            gtk::accessible::Property::Label(&format!("{words}: {}", card.title)),
            gtk::accessible::Property::Description(&spoken),
        ]);
        let (what, dialog, window) = (what.clone(), dialog.downgrade(), window.downgrade());
        button.connect_clicked(move |_| {
            if let Some(dialog) = dialog.upgrade() {
                dialog.close();
            }
            if let Some(window) = window.upgrade() {
                run(&window, &what);
            }
        });
        if index == 0 {
            // A chevron ends the words; a step's own button goes under
            // them (beside a long reason it squeezed the words).
            if button.label().is_none() {
                head.append(&button);
            } else {
                super::transfers::add_card(&extra, &button);
            }
            first = Some(button);
        } else {
            super::transfers::add_card(&extra, &button);
        }
    }
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .build();
    content.append(&head);
    if extra.first_child().is_some() {
        // Under the words, not the glyph (20 px and the 12 px gap).
        extra.set_margin_start(32);
        content.append(&extra);
    }
    let row = gtk::ListBoxRow::builder()
        .activatable(first.is_some())
        .child(&content)
        .build();
    row.set_widget_name(card.id);
    row.update_property(&[gtk::accessible::Property::Label(&spoken)]);
    (row, first)
}

/// Opens the guide over `window`.
pub(super) fn show(window: &DesklinkWindow) {
    let cards = cards(&facts_now(window));
    let dialog = adw::Dialog::builder()
        .title(TITLE)
        .content_width(720)
        .content_height(760)
        .build();
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["dl-actions-list"])
        .build();
    let mut presses = Vec::new();
    for card in &cards {
        let (row, press) = card_row(card, &dialog, window);
        list.append(&row);
        presses.push(press);
    }
    // Pressing the row presses its button.
    list.connect_row_activated(move |_, row| {
        let press = usize::try_from(row.index())
            .ok()
            .and_then(|at| presses.get(at))
            .and_then(Option::as_ref);
        if let Some(press) = press {
            press.emit_clicked();
        }
    });
    let page = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .css_classes(["dl-guide"])
        .build();
    page.append(&label(SUBTITLE, &["dl-secondary"]));
    page.append(&list);
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .child(&adw::Clamp::builder().maximum_size(680).child(&page).build())
        .build();
    let view = adw::ToolbarView::builder().content(&scroll).build();
    let header = adw::HeaderBar::new();
    let replay = ui_kit::button(ButtonKind::Text, REPLAY, None);
    replay.set_widget_name("guide-replay");
    {
        let (dialog, window) = (dialog.downgrade(), window.downgrade());
        replay.connect_clicked(move |_| {
            if let Some(dialog) = dialog.upgrade() {
                dialog.close();
            }
            if let Some(window) = window.upgrade() {
                gtk::prelude::WidgetExt::activate_action(&window, "win.welcome-tour", None).ok();
            }
        });
    }
    header.pack_start(&replay);
    view.add_top_bar(&header);
    dialog.set_child(Some(&view));
    dialog.set_widget_name("guide");
    dialog.present(Some(window));
}

#[cfg(test)]
mod tests {
    /// A program it starts is reaped when it exits, not left a zombie (F23).
    #[test]
    fn a_program_started_for_the_user_is_reaped_when_it_exits() {
        let pid = super::spawn_reaped(&mut std::process::Command::new("true")).unwrap();
        let proc_dir = format!("/proc/{pid}");
        let started = std::time::Instant::now();
        while std::path::Path::new(&proc_dir).exists() {
            assert!(
                started.elapsed() < std::time::Duration::from_secs(5),
                "{pid} is still there: {:?}",
                std::fs::read_to_string(format!("{proc_dir}/stat"))
            );
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    use super::*;
    use crate::present::guide::pair_button;
    use crate::present::needs::Reach;

    fn phone(reach: Reach) -> PhoneFacts {
        PhoneFacts {
            id: "p".into(),
            name: "Pixel 9".into(),
            reach,
            incoming: crate::device_links::features::FeatureRegistry::desktop()
                .outgoing_capabilities()
                .to_vec(),
            ..PhoneFacts::default()
        }
    }

    fn facts(phone: Option<PhoneFacts>) -> Facts {
        Facts {
            phone,
            corner: Some(top_bar(Some(ExtensionStatus::Off))),
            displays: true,
            firewall: Some("sudo ufw allow".into()),
            ..Facts::default()
        }
    }

    /// The cards and their titles are the phone's, in the phone's order
    /// (`COPY.txt`, the desk's wording of the first).
    #[test]
    fn the_cards_are_the_shared_list() {
        let titles: Vec<&str> = cards(&facts(None)).iter().map(|card| card.title).collect();
        assert_eq!(
            titles,
            [
                "Pair a device",
                "Send a file",
                "Copy on one, paste on the other",
                "See your computer's screen on the device",
                "Use the device as a second screen",
                "Share your device's screen to the computer",
                "Device notifications on the computer",
                "Terminals on both",
                "Notes on both",
                "Find my phone",
                "Lock and unlock",
                "Glide: the mouse moves onto the device",
                "Widgets and Quick Settings tiles",
                "Top bar menu",
                "Can't connect?",
            ]
        );
        assert_eq!(TITLE, "Get started");
        assert_eq!(SUBTITLE, "What DeskLink can do, and how to start each one.");
    }

    /// Never hidden: without a phone what needs one says so and offers
    /// pairing; an unreachable phone says so and offers Try again; a ready
    /// phone gets the button that does it.
    #[test]
    fn what_cannot_run_says_why_with_the_fix() {
        let unpaired = cards(&facts(None));
        assert_eq!(unpaired.len(), 15);
        for id in [
            "send",
            "clipboard",
            "desk-screen",
            "phone-screen",
            "ring",
            "lock",
            "glide",
        ] {
            let card = unpaired.iter().find(|card| card.id == id).unwrap();
            assert_eq!(
                card.not_now.as_deref(),
                Some("Pair a device first."),
                "{id}"
            );
            assert_eq!(
                card.buttons,
                [pair_button(false)],
                "{id}: the fix is to pair"
            );
        }
        let away = cards(&facts(Some(phone(Reach::Offline))));
        let send = away.iter().find(|card| card.id == "send").unwrap();
        assert!(send
            .not_now
            .as_deref()
            .unwrap()
            .starts_with("Can't reach Pixel 9. "));
        assert_eq!(send.buttons[0].0, "Try again");
        let trouble = away.iter().find(|card| card.id == "trouble").unwrap();
        assert_eq!(trouble.buttons[0].0, "Try again");
        let ready = cards(&facts(Some(phone(Reach::Ready))));
        let send = ready.iter().find(|card| card.id == "send").unwrap();
        assert!(send.not_now.is_none());
        assert_eq!(
            send.buttons,
            [(
                "Choose files".to_string(),
                Do::Run(Target::PhoneAction("p".into(), Action::SendFiles))
            )]
        );
        let pair = &ready[0];
        assert_eq!(pair.buttons, [pair_button(true)]);
        assert!(pair.how.starts_with("Paired with Pixel 9."));
    }

    /// Every button goes somewhere real: a Settings page that exists, a page
    /// of the window, an action the palette runs, a fix with a button.
    /// Only the phone-side widgets card and a top bar that is already on
    /// have no button, and those say where instead.
    #[test]
    fn every_button_resolves_to_a_real_place() {
        let states = [
            facts(None),
            facts(Some(phone(Reach::Ready))),
            facts(Some(phone(Reach::Offline))),
            facts(Some(phone(Reach::Connecting))),
            Facts {
                corner: Some(top_bar(Some(ExtensionStatus::NeedsLogin))),
                ..facts(None)
            },
        ];
        for facts in &states {
            for card in cards(facts) {
                for (words, what) in &card.buttons {
                    assert!(!words.is_empty());
                    match what {
                        Do::Run(Target::Settings(index)) => {
                            let index = super::super::prefs::section_of(*index);
                            assert!(index < super::super::prefs::GROUPS.len());
                            assert_ne!(index, 0, "{words}: a named page, not the first");
                        }
                        Do::Run(Target::Page(page)) => {
                            assert!(super::super::PAGES.iter().any(|(name, _, _)| name == page))
                        }
                        Do::Run(Target::Action(_) | Target::PhoneAction(..)) => {}
                        Do::Fix(fix) => assert!(fix.label().is_some(), "{words}"),
                        Do::Discover | Do::Displays | Do::SystemPage(_) => {}
                        Do::Run(other) => panic!("{other:?}"),
                    }
                }
                let connecting = facts.phone.as_ref().map(|p| p.reach) == Some(Reach::Connecting);
                if card.buttons.is_empty() && !connecting {
                    assert!(
                        matches!(card.id, "widgets" | "top-bar"),
                        "{}: a button or where to go",
                        card.id
                    );
                }
            }
        }
        let off_gnome = cards(&Facts {
            corner: Some(top_bar(None)),
            ..facts(None)
        });
        let top = off_gnome.iter().find(|card| card.id == "top-bar").unwrap();
        assert!(top.not_now.as_deref().unwrap().starts_with("Only on GNOME"));
    }

    /// Plain words, and nothing promises use off this network (0.3).
    #[test]
    fn the_words_are_plain() {
        for facts in [facts(None), facts(Some(phone(Reach::Offline)))] {
            for card in cards(&facts) {
                let mut all = vec![card.title.to_string(), card.how.clone()];
                all.extend(card.not_now.clone());
                all.extend(card.buttons.iter().map(|(words, _)| words.clone()));
                for words in all {
                    super::super::onboarding::assert_plain(&words);
                }
            }
        }
    }

    // ---- Widget tests (on the dedicated test display) -----------------------

    use adw::subclass::prelude::ObjectSubclassIsExt;

    fn window() -> (
        DesklinkWindow,
        std::sync::mpsc::Receiver<crate::device_links::daemon::DaemonCommand>,
    ) {
        let resources = crate::load_resources().expect("the bundled resources");
        gio::resources_register(&resources);
        let app = adw::Application::builder()
            .application_id("derx06.desklink.com.test")
            .build();
        let window = DesklinkWindow::new(&app);
        let (daemon, commands) = crate::device_links::daemon::DaemonHandle::detached();
        daemon.set_load_state_for_tests(crate::device_links::daemon::handle::LOAD_KNOWN);
        window.set_daemon(daemon);
        (window, commands)
    }

    fn guide_open(window: &DesklinkWindow) -> bool {
        window
            .visible_dialog()
            .is_some_and(|dialog| dialog.widget_name() == "guide")
    }

    fn pump() {
        let context = glib::MainContext::default();
        while context.iteration(false) {}
    }

    /// Lets a dialog finish presenting. libadwaita 1.5 (Ubuntu 24.04) drops a close that arrives in
    /// the same main-loop turn as the present, and leaves the dialog up for good; no person can
    /// click that fast, so the tests wait out the opening before they press anything.
    fn settle() {
        let context = glib::MainContext::default();
        for _ in 0..30 {
            while context.iteration(false) {}
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    /// The main menu, Find anything and Settings each open it, and a card's
    /// button closes it and does what it says.
    #[test]
    fn the_guide_opens_from_the_menu_the_palette_and_settings() {
        assert!(
            include_str!("../window.ui")
                .contains("<attribute name=\"action\">win.guide</attribute>"),
            "in the main menu"
        );
        assert!(super::super::palette_model::offered_actions(None).contains(&Action::Guide));
        crate::test_display::run(|| {
            let (window, _commands) = window();
            window.present();
            window.refresh_devices();
            // Past the first-run tour (it has no menu): the pairing page.
            window.end_onboarding(false, false);
            gtk::prelude::WidgetExt::activate_action(&window, "win.guide", None)
                .expect("the menu's action");
            assert!(guide_open(&window), "from the menu");
            let cards = super::super::named_widgets(
                window.visible_dialog().unwrap().upcast_ref(),
                "guide-",
            );
            assert!(!cards.is_empty(), "buttons on the cards");
            window.visible_dialog().unwrap().close();
            pump();

            super::super::palette::run(&window, &Target::Action(Action::Guide));
            assert!(guide_open(&window), "from Find anything");
            // "New note" leaves the guide for a note to type in.
            let new_note = super::super::named_widgets(
                window.visible_dialog().unwrap().upcast_ref(),
                "guide-notes-0",
            )
            .into_iter()
            .next()
            .and_downcast::<gtk::Button>()
            .expect("the Notes card's button");
            new_note.emit_clicked();
            pump();
            assert!(!guide_open(&window), "the guide closed");
            assert_eq!(
                window.imp().main_stack.visible_child_name().as_deref(),
                Some("solo"),
                "a new note"
            );

            window.leave_solo();
            let phone = super::super::debug_fake_device("paired", "Pixel 9");
            window.imp().fake_devices.borrow_mut().push(phone);
            window.refresh_devices();
            assert!(window.show_page("settings"));
            pump();
            let row = super::super::named_widgets(window.upcast_ref(), "settings-guide")
                .into_iter()
                .next()
                .and_downcast::<adw::ActionRow>()
                .expect("Settings' Get started row");
            adw::prelude::ActionRowExt::activate(&row);
            pump();
            assert!(guide_open(&window), "from Settings");
            window.close();
        });
    }

    /// The list is flat (one row a card) and the whole row presses the
    /// card's button; "Pair a device first." is said on the row, and its
    /// step is the row's chevron, not a "Pair a device" button on every row.
    #[test]
    fn a_row_is_one_press_and_unpaired_rows_do_not_repeat_the_button() {
        crate::test_display::run(|| {
            let (window, _commands) = window();
            window.present();
            window.refresh_devices();
            window.end_onboarding(false, false);
            gtk::prelude::WidgetExt::activate_action(&window, "win.guide", None).unwrap();
            let dialog = window.visible_dialog().expect("the guide");
            settle();
            let all = super::super::named_widgets(dialog.upcast_ref(), "");
            let rows: Vec<_> = all
                .iter()
                .filter_map(|widget| widget.downcast_ref::<gtk::ListBoxRow>())
                .collect();
            assert_eq!(
                rows.len(),
                cards(&facts_now(&window)).len(),
                "one row a card"
            );
            let send = super::super::named_widgets(dialog.upcast_ref(), "guide-send-0")
                .into_iter()
                .next()
                .and_downcast::<gtk::Button>()
                .expect("Send a file's button");
            assert_eq!(send.label(), None, "a chevron, not words");
            assert_eq!(
                send.tooltip_text().as_deref(),
                Some("Pair a device"),
                "named for who points at it"
            );
            let texts: Vec<String> = all
                .iter()
                .filter_map(|widget| widget.downcast_ref::<gtk::Label>())
                .map(|label| label.label().to_string())
                .collect();
            assert!(texts.iter().any(|text| text == "Pair a device first."));
            assert!(
                super::super::named_widgets(dialog.upcast_ref(), "guide-replay")
                    .iter()
                    .any(|button| button
                        .downcast_ref::<gtk::Button>()
                        .is_some_and(|b| b.label().as_deref() == Some(REPLAY))),
                "the tour can be replayed from here"
            );
            // Pressing the Notes row (not its button) leaves the guide for a note.
            let list = rows[0].parent().and_downcast::<gtk::ListBox>().unwrap();
            let notes = rows
                .iter()
                .find(|row| row.widget_name() == "notes")
                .expect("the Notes row");
            list.emit_by_name::<()>("row-activated", &[notes]);
            pump();
            assert!(!guide_open(&window), "the guide closed");
            assert_eq!(
                window.imp().main_stack.visible_child_name().as_deref(),
                Some("solo")
            );
            window.close();
        });
    }
}
