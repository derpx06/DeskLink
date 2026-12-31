//! Moving around the window (`impl DesklinkWindow`): which device and page
//! show, solo pages, onboarding, opening a note, a contact or the dial pad,
//! and the title.
//!
//! Sibling edges: `imp`, and `refresh`/`notices` (the same window type).

use super::*;

impl DesklinkWindow {
    /// Selects `device_id` and shows its overview (from the top-bar extension).
    pub fn show_device(&self, device_id: &str) {
        self.select_device(device_id);
        self.show_page("home");
    }

    /// A new note, open to type in (the + on Notes, the tray, the top bar).
    pub fn new_note(&self) {
        self.show_page("notes");
        let imp = self.imp();
        if imp.main_stack.visible_child_name().as_deref() == Some("solo") {
            if let Some(solo) = imp.solo.borrow().as_ref() {
                solo.notes.new_note();
            }
        } else if let Some(page) = imp.notes.borrow().as_ref() {
            page.show_tab("notes");
            page.notes.new_note();
        }
    }

    /// Notes or Snippets ("notes", "snippets") full-window, for when no
    /// paired phone has pages to show them in.
    fn show_solo(&self, which: &str) {
        let imp = self.imp();
        if let Some(solo) = imp.solo.borrow().as_ref() {
            solo.show(which);
        }
        imp.main_stack.set_visible_child_name("solo");
        self.apply_layout();
        self.refresh_soon();
    }

    /// Shows the welcome tour at `step` (a replay from the menu too). It ends
    /// in the pairing page when no phone is paired, else "Done" comes back.
    pub(super) fn start_onboarding(&self, step: usize) {
        let imp = self.imp();
        let Some(daemon) = self.daemon() else { return };
        if let Some(old) = imp.onboarding.take() {
            imp.main_stack.remove(&old.root);
        }
        let for_pairing = !self
            .known_devices(&daemon)
            .iter()
            .any(|device| device.trusted);
        let window = self.downgrade();
        let tour = onboarding::Onboarding::new(&daemon, for_pairing, step, move |exit| {
            if let Some(window) = window.upgrade() {
                // After the click that left it, not inside its handler.
                glib::idle_add_local_once(move || {
                    window.end_onboarding(true, true);
                    window.after_onboarding(exit, for_pairing);
                });
            }
        });
        imp.main_stack.add_named(&tour.root, Some("onboarding"));
        imp.main_stack.set_visible_child_name("onboarding");
        imp.onboarding.replace(Some(tour.clone()));
        tour.next.grab_focus();
        if let Some(stop) = imp.welcome_qr.take() {
            pairing::stop_welcome(&daemon, &stop);
        }
    }

    /// Takes the tour down; `seen` remembers it was seen (left by the person,
    /// or a phone paired). `redraw`: show what comes next now (the pairing
    /// page or the phones).
    pub(super) fn end_onboarding(&self, redraw: bool, seen: bool) {
        let imp = self.imp();
        let Some(tour) = imp.onboarding.take() else {
            return;
        };
        // Only Pair a phone (and Done) carry the pairing page's last step bar.
        imp.onboarding_to_pairing.set(
            tour.for_pairing
                && matches!(
                    tour.left_by.get(),
                    onboarding::Exit::Done | onboarding::Exit::Pair
                ),
        );
        if seen && !crate::device_links::config::app_settings().onboarding_seen {
            if let Some(daemon) = self.daemon() {
                daemon.send(DaemonCommand::SetOnboardingSeen(true));
            }
        }
        imp.main_stack.set_visible_child_name(if tour.for_pairing {
            "welcome"
        } else {
            "devices"
        });
        imp.main_stack.remove(&tour.root);
        imp.snapshots.borrow_mut().clear();
        if redraw {
            self.refresh_devices();
        }
    }

    /// What the three buttons of "You're all set" do once the tour is down:
    /// Pair a phone opens pairing (the welcome page already is it when no
    /// phone is paired), Open Settings opens Settings; looking around only
    /// leaves.
    fn after_onboarding(&self, exit: onboarding::Exit, for_pairing: bool) {
        match exit {
            onboarding::Exit::Pair if !for_pairing => {
                let _ = gtk::prelude::WidgetExt::activate_action(self, "win.pair-new", None);
            }
            onboarding::Exit::Settings => {
                if let Some(app) = self.application() {
                    gio::prelude::ActionGroupExt::activate_action(&app, "preferences", None);
                }
            }
            _ => {}
        }
    }

    /// Over the pairing page after the tour: the last of the step bars, and
    /// Back to "Set up this computer".
    pub(super) fn onboarding_last_step(&self) -> gtk::Widget {
        let row = gtk::Box::builder()
            .spacing(12)
            .css_classes(["ob-last-step"])
            .build();
        let back = ui_kit::button(
            ui_kit::ButtonKind::Text,
            "Back",
            Some("desklink-arrow-back-symbolic"),
        );
        back.set_tooltip_text(Some("Back to the last step of the tour"));
        let window = self.downgrade();
        back.connect_clicked(move |_| {
            if let Some(window) = window.upgrade() {
                window.imp().onboarding_to_pairing.set(false);
                window.start_onboarding(onboarding::LAST);
            }
        });
        row.append(&back);
        let bars = gtk::Box::builder()
            .spacing(6)
            .hexpand(true)
            .valign(gtk::Align::Center)
            .build();
        let count = onboarding::segment_count(true);
        for _ in 0..count {
            bars.append(
                &gtk::Box::builder()
                    .hexpand(true)
                    .css_classes(["ob-seg-bar", "on"])
                    .build(),
            );
        }
        bars.update_property(&[gtk::accessible::Property::Label(&format!(
            "Step {count} of {count}: Pair a device"
        ))]);
        row.append(&bars);
        adw::Clamp::builder()
            .maximum_size(960)
            .child(&row)
            .build()
            .upcast()
    }

    /// Back from [`Self::show_solo`]: the next refresh picks the welcome
    /// page or the devices.
    pub(super) fn leave_solo(&self) {
        let imp = self.imp();
        imp.main_stack.set_visible_child_name("welcome");
        imp.snapshots.borrow_mut().clear();
        self.refresh_soon();
    }

    /// Whether the selected device is a paired one, with pages to show.
    pub(super) fn selected_is_paired(&self) -> bool {
        let (Some(daemon), Some(id)) = (self.daemon(), self.selected_id()) else {
            return false;
        };
        self.known_devices(&daemon)
            .iter()
            .any(|device| device.id == id && device.trusted)
    }

    /// The paired phones, with the made-up ones of a debug build.
    pub(super) fn paired_devices(&self) -> Vec<DeviceView> {
        #[allow(unused_mut)]
        let mut devices = self
            .daemon()
            .map(|daemon| daemon.devices())
            .unwrap_or_default();
        #[cfg(debug_assertions)]
        devices.extend(self.imp().fake_devices.borrow().iter().cloned());
        devices.retain(|device| device.trusted);
        devices
    }

    /// Opens the note `id` in the notes list (from "Find anything").
    pub(crate) fn open_note(&self, id: &str) {
        self.show_page("notes");
        let imp = self.imp();
        if imp.main_stack.visible_child_name().as_deref() == Some("solo") {
            if let Some(solo) = imp.solo.borrow().as_ref() {
                solo.notes.open_id(id);
            }
        } else if let Some(page) = imp.notes.borrow().as_ref() {
            page.show_tab("notes");
            page.notes.open_id(id);
        }
    }

    /// Watches presses on the whole window (before any widget sees them,
    /// claiming nothing) for [`Self::refresh_devices`].
    pub(super) fn hold_redraws_while_pressed(&self) {
        let legacy = gtk::EventControllerLegacy::new();
        legacy.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = self.downgrade();
        legacy.connect_event(move |_, event| {
            use gtk::gdk::EventType;
            let held = match event.event_type() {
                EventType::ButtonPress | EventType::TouchBegin => true,
                EventType::ButtonRelease | EventType::TouchEnd | EventType::TouchCancel => false,
                // A release that went elsewhere (a drag and drop took it).
                EventType::MotionNotify
                    if !event.modifier_state().intersects(
                        gtk::gdk::ModifierType::BUTTON1_MASK
                            | gtk::gdk::ModifierType::BUTTON2_MASK
                            | gtk::gdk::ModifierType::BUTTON3_MASK,
                    ) && weak
                        .upgrade()
                        .is_some_and(|window| window.imp().pointer_held.get()) =>
                {
                    false
                }
                _ => return glib::Propagation::Proceed,
            };
            if let Some(window) = weak.upgrade() {
                window.imp().pointer_held.set(held);
                if !held {
                    window.refresh_soon();
                }
            }
            glib::Propagation::Proceed
        });
        self.add_controller(legacy);
    }

    /// Shows the All actions page with the feature row `id` on screen and
    /// its button focused (from "Find anything"), once the All actions page is drawn.
    pub(super) fn show_feature_row(&self, id: &str) {
        if !self.show_page("actions") {
            self.show_feature_toast("Pair a device to use that");
            return;
        }
        let (weak, id) = (self.downgrade(), id.to_string());
        glib::timeout_add_local_once(std::time::Duration::from_millis(250), move || {
            let Some(window) = weak.upgrade() else {
                return;
            };
            let Some((_, body)) = window.imp().bodies.borrow().get("actions").cloned() else {
                return;
            };
            let named = |root: &gtk::Widget, name: &str| {
                named_widgets(root, name)
                    .into_iter()
                    .find(|widget| widget.widget_name() == name)
            };
            let section = named(body.upcast_ref(), "everything");
            // The step's button when the row has one; the row itself (made
            // focusable for this) when it opens by a click on the whole row
            // or only says why it is off.
            let target = section.and_then(|section| {
                named(&section, &format!("everything-{id}"))
                    .filter(|button| button.is_focusable())
                    .or_else(|| named(&section, &id).inspect(|row| row.set_focusable(true)))
            });
            if let Some(target) = target {
                target.grab_focus();
            }
        });
    }

    /// The dial pad (Contacts page, Find anything, Ctrl+Shift+D).
    pub fn show_dial_pad(&self) {
        dialpad::show(self);
    }

    /// Shows one of `device_id`'s contacts (from GNOME search).
    pub fn show_contact(&self, device_id: &str, uid: &str) {
        self.select_device(device_id);
        self.show_page("contacts");
        if let Some(page) = self.imp().contacts.borrow().as_ref() {
            page.show_contact(self, device_id, uid);
        }
    }

    /// Makes `device_id` the device every page is about, and remembers it.
    pub(super) fn select_device(&self, device_id: &str) {
        let imp = self.imp();
        if imp.chosen_device_id.borrow().as_deref() != Some(device_id) {
            imp.chosen_device_id.replace(Some(device_id.to_string()));
            sidebar::save_last_device(device_id);
        }
        if imp.selected_device_id.borrow().as_deref() == Some(device_id) {
            return;
        }
        imp.selected_device_id.replace(Some(device_id.to_string()));
        imp.snapshots.borrow_mut().clear();
        if let Some(page) = imp.terminals.borrow().as_ref() {
            page.close_detail();
        }
        self.refresh_soon();
    }

    /// Shows page `name`; false while there is no device to show pages for.
    pub fn show_page(&self, name: &str) -> bool {
        let imp = self.imp();
        // Notes and snippets are the user's own, phone or not.
        if matches!(name, "notes" | "snippets")
            && (imp.main_stack.visible_child_name().as_deref() != Some("devices")
                || !self.selected_is_paired())
        {
            self.show_solo(name);
            return true;
        }
        // Earlier names, and the tabs of Notes & Clipboard.
        let (name, tab) = resolve_page(name);
        // The person went to a feature: a problem with it is worth a
        // notification (`fix_ask::Problems`).
        if let Some(id) = self.selected_id() {
            use crate::device_links::permissions::Key;
            for key in match name {
                "files" => &[Key::Files, Key::Photos][..],
                "notifications" => &[Key::Notifications],
                "terminals" => &[Key::Terminals],
                "contacts" => &[Key::Contacts, Key::Calls],
                _ => &[],
            } {
                crate::device_links::fix_ask::note_tried(&id, *key);
            }
        }
        // Settings is a searchable dialog (the inline page stays for tests and
        // for `DESKLINK_INLINE_SETTINGS`, which the debug verbs use).
        if name == "settings"
            && !cfg!(test)
            && std::env::var_os("DESKLINK_INLINE_SETTINGS").is_none()
            && imp.main_stack.visible_child_name().as_deref() == Some("devices")
        {
            if let (Some(daemon), Some(id)) = (self.daemon(), self.selected_id()) {
                if let Some(device) = self
                    .known_devices(&daemon)
                    .into_iter()
                    .find(|device| device.id == id)
                {
                    prefs::present_dialog(self, &daemon, &device);
                    return true;
                }
            }
        }
        if imp.main_stack.visible_child_name().as_deref() != Some("devices")
            || !PAGES.iter().any(|(page, _, _)| *page == name)
        {
            return false;
        }
        if let (Some(tab), Some(page)) = (tab, imp.notes.borrow().as_ref()) {
            page.show_tab(tab);
        }
        let before = imp.page.borrow().clone();
        if before != name && !imp.moving.get() {
            let mut back = imp.back_pages.borrow_mut();
            back.push(before);
            if back.len() > 50 {
                back.remove(0);
            }
            imp.forward_pages.borrow_mut().clear();
        }
        imp.page.replace(name.to_string());
        imp.page_stack.set_visible_child_name(name);
        // The setup banner belongs to Home and Settings only.
        self.assert_sticky_notice();
        if let Some(sidebar) = imp.sidebar.borrow().as_ref() {
            sidebar.select(name);
        }
        imp.split_view.set_show_content(true);
        imp.snapshots.borrow_mut().remove(name);
        self.update_title();
        // A page drawn while another was shown is laid out for the window's
        // width now (a big window's columns, wider list, more cards a line).
        self.apply_layout();
        self.refresh_soon();
        true
    }

    /// The header's title: the page's name, or the terminal being looked at.
    /// Pages that are a step down from another, not a place in the sidebar:
    /// they have a way back in their header.
    fn is_subscreen(page: &str) -> bool {
        page == "actions"
    }

    /// The header's "Show pages" button while the sidebar is folded away (it
    /// is the way to the list), and the back button on a page that is a step
    /// down. Also run when the window is resized across the breakpoint.
    pub(super) fn sync_back(&self) {
        let imp = self.imp();
        let down = Self::is_subscreen(imp.page.borrow().as_str());
        imp.content_pages.set_visible(imp.split_view.is_collapsed());
        imp.content_back.set_visible(down);
    }

    /// The mouse's Back button and Alt+Left: the page shown before this one
    /// (`forward` is the opposite, the mouse's Forward and Alt+Right).
    /// Returns whether there was one to go to.
    pub(super) fn step_through_pages(&self, forward: bool) -> bool {
        let imp = self.imp();
        let (from, to) = if forward {
            (&imp.forward_pages, &imp.back_pages)
        } else {
            (&imp.back_pages, &imp.forward_pages)
        };
        let Some(page) = from.borrow_mut().pop() else {
            return false;
        };
        let here = imp.page.borrow().clone();
        imp.moving.set(true);
        let shown = self.show_page(&page);
        imp.moving.set(false);
        if shown {
            to.borrow_mut().push(here);
        }
        shown
    }

    /// Back: from a page that is a step down, to Home; from a page while the
    /// sidebar is folded away, to the list of pages.
    /// One step out of where the window is (Escape, Alt+Left after the page
    /// history): a step-down page to Home, a collapsed page to the list.
    /// Returns whether there was a step to take.
    pub(super) fn step_out(&self) -> bool {
        let imp = self.imp();
        if imp.main_stack.visible_child_name().as_deref() != Some("devices") {
            return false;
        }
        let down = Self::is_subscreen(imp.page.borrow().as_str());
        let to_list = imp.split_view.is_collapsed() && imp.split_view.shows_content();
        self.go_back();
        down || to_list
    }

    pub(super) fn go_back(&self) {
        let imp = self.imp();
        let down = Self::is_subscreen(imp.page.borrow().as_str());
        if down {
            self.show_page("home");
        } else if imp.split_view.is_collapsed() {
            imp.split_view.set_show_content(false);
        }
    }

    pub(super) fn update_title(&self) {
        let imp = self.imp();
        self.sync_back();
        let page = imp.page.borrow().clone();
        let detail = (page == "terminals")
            .then(|| {
                imp.terminals
                    .borrow()
                    .as_ref()
                    .and_then(|page| page.detail_title())
            })
            .flatten();
        let title = detail.unwrap_or_else(|| {
            PAGES
                .iter()
                .find(|(name, _, _)| *name == page)
                .map_or("DeskLink", |(_, title, _)| title)
                .to_string()
        });
        imp.content_page.set_title(&title);
        // Notes' header has the tab switcher and its action beside the title:
        // it says "Notes" there (the sidebar and the page's name stay
        // "Notes & clipboard"), so the title is never the part that is cut.
        if let Some(label) = imp.header_title.borrow().as_ref() {
            label.set_label(if page == "notes" { "Notes" } else { &title });
        }
        // The serif title: Home's hero and Settings carry their own.
        if let Some(label) = imp.page_title.borrow().as_ref() {
            // A terminal's name goes in the header, never over the page's own.
            let text = match page.as_str() {
                "files" => "Files".to_string(),
                "notes" => "Notes".to_string(),
                "terminals" => "Terminals".to_string(),
                _ => title.clone(),
            };
            ui_kit::set_serif_title(label, &text);
            label.set_visible(!matches!(page.as_str(), "home" | "settings"));
        }
        // The All actions page has its own search (a toggle in the header
        // for the bar under it, put there when it draws); leaving it takes
        // the toggle away and closes the bar, which clears the filter.
        imp.content_search.set_visible(page != "actions");
        // Files puts its own actions in the header (it redraws them with
        // the page), Notes its tab switcher, Notifications its Clear
        // button, Terminals its New terminal and Contacts the Dial pad and
        // Refresh (put there now, so the last page's never show); every
        // other page but All actions has none.
        if !matches!(
            page.as_str(),
            "files" | "notes" | "notifications" | "terminals" | "contacts"
        ) {
            self.set_title_actions(&[]);
        }
        match page.as_str() {
            "actions" | "files" => {}
            "notes" => {
                if let Some(notes) = imp.notes.borrow().as_ref() {
                    notes.install_actions(self);
                }
            }
            "notifications" => {
                if let Some(notifications) = imp.notifications.borrow().as_ref() {
                    notifications.install_actions(self);
                }
            }
            "terminals" => {
                if let Some(terminals) = imp.terminals.borrow().as_ref() {
                    terminals.install_actions(self);
                }
            }
            "contacts" => {
                if let Some(contacts) = imp.contacts.borrow().as_ref() {
                    contacts.install_actions(self);
                }
            }
            _ => {
                if let Some(bar) = self.actions_bar() {
                    bar.set_search_mode(false);
                }
                if self.header_has_actions() {
                    self.set_page_actions(&[]);
                }
            }
        }
    }

    /// The header every page shares, 46 px: the page's title at the start
    /// ([`ui_kit::header_bar`]) with a slot for its own actions at its end,
    /// then Find anything, the main menu and the window buttons (`window.ui`).
    /// Built once.
    pub(super) fn build_header(&self) {
        let imp = self.imp();
        ui_kit::apply_look_flags(self);
        let slot = gtk::Box::builder().spacing(8).build();
        let bar = ui_kit::header_bar("", &[slot.clone().upcast()]);
        bar.set_hexpand(true);
        if let Some(label) = bar.first_child().and_downcast::<gtk::Label>() {
            imp.header_title.replace(Some(label));
        }
        imp.header_actions.replace(Some(slot));
        imp.content_header
            .insert_child_after(&bar, Some(&imp.content_back.get()));
        // The app's own icon at the start of every page's header.
        let mark = gtk::Image::builder()
            .icon_name("desklink-mark")
            .pixel_size(24)
            .margin_start(8)
            .margin_end(4)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .css_classes(["dl-header-mark"])
            .build();
        imp.content_header
            .insert_child_after(&mark, Some(&imp.content_back.get()));
        // One title per window: the serif line above the page. The header's
        // own title stays empty (it only holds the page's actions).
        if let Some(label) = imp.header_title.borrow().as_ref() {
            label.set_visible(false);
        }
        let title = ui_kit::serif_title("", "dl-page-title");
        title.set_margin_start(32);
        title.set_margin_end(32);
        title.set_margin_top(8);
        title.set_margin_bottom(8);
        title.set_visible(false);
        if let Some(bin) = imp.page_stack.parent().and_downcast::<adw::BreakpointBin>() {
            let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
            bin.set_child(Some(&column));
            // The title and the page's own actions share a row (the canvas).
            let row = gtk::Box::builder()
                .spacing(8)
                .valign(gtk::Align::End)
                .css_classes(["dl-title-row"])
                .build();
            title.set_hexpand(true);
            let actions = gtk::Box::builder()
                .spacing(8)
                .valign(gtk::Align::Center)
                .margin_end(32)
                .build();
            row.append(&title);
            row.append(&actions);
            // The page's own actions go under the title when beside it they
            // would not leave the title its own words (or push the page wider
            // than the window), and the edges tighten on a narrow window:
            // checked as the width changes.
            let (sides, words) = (actions.clone(), title.clone());
            let state = std::cell::Cell::new((false, false));
            row.add_tick_callback(move |row, _| {
                // The breakpoint bin's width, not the column's: the column grows
                // with this row, so it would always answer "it fits".
                let room = row
                    .parent()
                    .and_then(|column| column.parent())
                    .map_or(0, |bin| bin.width());
                if room > 0 {
                    let beside = words.measure(gtk::Orientation::Horizontal, -1).0
                        + sides.measure(gtk::Orientation::Horizontal, -1).0
                        + 8;
                    let now = (sides.is_visible() && beside > room, room < 480);
                    if state.replace(now) != now {
                        let (stacked, tight) = now;
                        row.set_orientation(if stacked {
                            gtk::Orientation::Vertical
                        } else {
                            gtk::Orientation::Horizontal
                        });
                        sides.set_halign(if stacked {
                            gtk::Align::Start
                        } else {
                            gtk::Align::Fill
                        });
                        let edge = if tight { 16 } else { 32 };
                        words.set_margin_start(edge);
                        words.set_margin_end(edge);
                        sides.set_margin_start(if stacked { edge } else { 0 });
                        sides.set_margin_end(edge);
                    }
                }
                glib::ControlFlow::Continue
            });
            imp.title_actions.replace(Some(actions));
            column.append(&row);
            column.append(&imp.page_stack.get());
        }
        imp.page_title.replace(Some(title));
        // The starting screen: the mark, the name and what is happening, over
        // the window for a moment while the first scan runs. It never takes
        // input (`can-target` off) and goes by itself.
        if let Some(toast) = imp.main_stack.parent().and_downcast::<adw::ToastOverlay>() {
            let splash = build_splash();
            let stack = imp.main_stack.get();
            toast.set_child(gtk::Widget::NONE);
            let overlay = gtk::Overlay::new();
            overlay.set_child(Some(&stack));
            overlay.add_overlay(&splash);
            toast.set_child(Some(&overlay));
            let weak = splash.downgrade();
            // Debug builds: DESKLINK_SPLASH_MS holds it longer, for screenshots.
            let shown_ms = if cfg!(debug_assertions) {
                std::env::var("DESKLINK_SPLASH_MS")
                    .ok()
                    .and_then(|ms| ms.parse().ok())
                    .unwrap_or(1400)
            } else {
                1400
            };
            glib::timeout_add_local_once(std::time::Duration::from_millis(shown_ms), move || {
                if let Some(splash) = weak.upgrade() {
                    splash.add_css_class("gone");
                    let weak = splash.downgrade();
                    glib::timeout_add_local_once(
                        std::time::Duration::from_millis(400),
                        move || {
                            if let Some(splash) = weak.upgrade() {
                                splash.set_visible(false);
                            }
                        },
                    );
                }
            });
        }

        self.update_title();
    }

    /// The search bar of the All actions page.
    pub(super) fn actions_bar(&self) -> Option<gtk::SearchBar> {
        named_widgets(self.imp().page_stack.upcast_ref(), "actions-searchbar")
            .into_iter()
            .find_map(|widget| widget.downcast::<gtk::SearchBar>().ok())
    }

    /// Whether the shown page put anything in the header's action slot.
    pub(super) fn header_has_actions(&self) -> bool {
        self.imp()
            .header_actions
            .borrow()
            .as_ref()
            .is_some_and(|slot| slot.first_child().is_some())
    }

    /// The All actions page's search entry (in its bar, shown or not; the
    /// bar holds it in a clamp, as wide as the page's column).
    pub(super) fn actions_entry(&self) -> Option<gtk::SearchEntry> {
        self.actions_bar()?
            .child()?
            .downcast::<adw::Clamp>()
            .ok()?
            .child()
            .and_downcast()
    }

    /// The All actions page's search entry, for tests.
    #[cfg(test)]
    pub(super) fn page_search_entry(&self) -> Option<gtk::SearchEntry> {
        self.actions_entry()
    }

    /// Puts `actions` (page actions, the primary one last) in the header,
    /// in place of the last page's. The same widgets again change nothing, so
    /// a page may ask on every redraw without losing the focus in them.
    pub(super) fn set_page_actions(&self, actions: &[gtk::Widget]) {
        let imp = self.imp();
        let slot = imp.header_actions.borrow().clone();
        if let Some(slot) = slot {
            let mut current = Vec::new();
            let mut child = slot.first_child();
            while let Some(widget) = child {
                child = widget.next_sibling();
                current.push(widget);
            }
            if current.as_slice() == actions {
                return;
            }
            for widget in &current {
                slot.remove(widget);
            }
            for action in actions {
                slot.append(action);
            }
        }
        self.hide_for_narrow();
    }

    /// Puts `actions` (the filled one last) at the end of the serif title's
    /// row, in place of the last page's, and takes the header bar's away:
    /// a header bar never carries a filled button. The same widgets again
    /// change nothing.
    pub(super) fn set_title_actions(&self, actions: &[gtk::Widget]) {
        if !actions.is_empty() {
            self.set_page_actions(&[]);
        }
        let slot = self.imp().title_actions.borrow().clone();
        if let Some(slot) = slot {
            let mut current = Vec::new();
            let mut child = slot.first_child();
            while let Some(widget) = child {
                child = widget.next_sibling();
                current.push(widget);
            }
            if current.as_slice() != actions {
                for widget in &current {
                    slot.remove(widget);
                }
                for action in actions {
                    slot.append(action);
                }
            }
            slot.set_visible(!actions.is_empty());
        }
        self.hide_for_narrow();
    }

    /// The words of header actions marked `narrow-hide` go on a narrow
    /// window, leaving the icon (the tooltip and the accessible name stay).
    pub(super) fn hide_for_narrow(&self) {
        let narrow = self.imp().narrow.get();
        // A button left with its icon alone is as wide as its icon wants.
        let bare = |label: &gtk::Widget, shown: bool| {
            label.set_visible(shown);
            if let Some(button) = label.ancestor(gtk::Button::static_type()) {
                let words = super::sidebar::labels_in(&button);
                if words.iter().any(|label| label.get_visible()) {
                    button.remove_css_class("dl-btn-bare");
                } else {
                    button.add_css_class("dl-btn-bare");
                }
            }
        };
        for label in named_widgets(self.imp().content_header.upcast_ref(), "narrow-hide") {
            bare(&label, !narrow);
        }
        // The page's own buttons that say their words in a wide window only.
        let compact = narrow || self.imp().compact.get();
        for label in named_widgets(self.imp().main_stack.upcast_ref(), "narrow-hide") {
            bare(&label, !narrow);
        }
        // Notes and Notifications have fuller headers: their words go when
        // the page is compact, and Notes' tab switcher is in the header, or
        // under it then.
        let header: &gtk::Widget = self.imp().content_header.upcast_ref();
        let pages: &gtk::Widget = self.imp().main_stack.upcast_ref();
        for root in [header, pages] {
            for label in named_widgets(root, "compact-hide") {
                bare(&label, !compact);
            }
        }
        // The switcher also drops under the header when it would not leave
        // room for the title, the action, Find anything, the menu and the
        // window buttons (about 460 px): large text in a window that is not
        // compact.
        // (Now beside the serif title: room for the title, the view switch and
        // New note, about 560 px.)
        let mut crowded = false;
        for (root, room) in [(header, 460), (pages, 560)] {
            let width = root.width();
            for switcher in named_widgets(root, "tabs-switcher") {
                // A hidden widget measures nothing: show it for the measure.
                switcher.set_visible(true);
                let wanted = switcher.measure(gtk::Orientation::Horizontal, -1).1;
                crowded |= width > 0 && wanted + room > width;
                switcher.set_visible(!compact && !crowded);
            }
        }
        for strip in named_widgets(pages, "tabs-strip") {
            strip.set_visible(compact || crowded);
        }
    }
}

/// The splash (`Splash` canvas): the mark, "Desk<i>Link</i>", what is
/// happening, a sliding bar and the version, on the window's own ground with
/// the board's two soft glows.
fn build_splash() -> gtk::Box {
    let column = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(18)
        .halign(gtk::Align::Fill)
        .valign(gtk::Align::Fill)
        .hexpand(true)
        .vexpand(true)
        .can_target(false)
        .css_classes(["dl-splash"])
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    column.append(&gtk::Box::builder().vexpand(true).build());
    let mark = gtk::Image::builder()
        .icon_name("desklink-mark")
        .pixel_size(112)
        .halign(gtk::Align::Center)
        .css_classes(["dl-splash-mark"])
        .build();
    column.append(&mark);
    let name = ui_kit::serif_title("Desk|Link", "dl-splash-name");
    name.set_halign(gtk::Align::Center);
    name.set_margin_top(10);
    column.append(&name);
    column.append(
        &gtk::Label::builder()
            .label("Looking for your devices…")
            .halign(gtk::Align::Center)
            .css_classes(["dl-splash-sub"])
            .build(),
    );
    // A bar that slides, not one that claims a percentage.
    let track = gtk::Box::builder()
        .halign(gtk::Align::Center)
        .width_request(200)
        .overflow(gtk::Overflow::Hidden)
        .css_classes(["dl-splash-track"])
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    track.append(
        &gtk::Box::builder()
            .halign(gtk::Align::Start)
            .width_request(88)
            .css_classes(["dl-splash-fill"])
            .build(),
    );
    column.append(&track);
    column.append(
        &gtk::Label::builder()
            .label(format!(
                "VERSION {} · PRIVATE ON YOUR WI-FI",
                env!("CARGO_PKG_VERSION")
            ))
            .halign(gtk::Align::Center)
            .margin_top(8)
            .css_classes(["dl-mono", "dl-splash-line"])
            .build(),
    );
    column.append(&gtk::Box::builder().vexpand(true).build());
    column
}
