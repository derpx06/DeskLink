//! The GObject implementation of `DesklinkWindow`: its template children,
//! the per-window state cells, and the class and widget setup.
//!
//! Sibling edges: `navigation`, `refresh`, `notices` (its own methods), `blocks`.

use super::*;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Default, gtk::CompositeTemplate)]
#[template(resource = "/derx06/desklink/com/window.ui")]
pub struct DesklinkWindow {
    #[template_child]
    pub main_stack: TemplateChild<gtk::Stack>,
    #[template_child]
    pub welcome_body: TemplateChild<gtk::Box>,
    #[template_child]
    pub split_view: TemplateChild<adw::NavigationSplitView>,
    #[template_child]
    pub sidebar_header: TemplateChild<adw::HeaderBar>,
    #[template_child]
    pub content_page: TemplateChild<adw::NavigationPage>,
    #[template_child]
    pub drop_hint: TemplateChild<gtk::Label>,
    #[template_child]
    pub content_header: TemplateChild<gtk::Box>,
    #[template_child]
    pub content_back: TemplateChild<gtk::Button>,
    /// Collapsed: opens the list of pages (the sidebar) from a page.
    #[template_child]
    pub content_pages: TemplateChild<gtk::Button>,
    #[template_child]
    pub content_search: TemplateChild<gtk::Button>,
    #[template_child]
    pub sidebar_menu: TemplateChild<gtk::MenuButton>,
    #[template_child]
    pub content_menu: TemplateChild<gtk::MenuButton>,
    #[template_child]
    pub sidebar_transfer: TemplateChild<gtk::DrawingArea>,
    #[template_child]
    pub sidebar_search: TemplateChild<gtk::Button>,
    #[template_child]
    pub device_card: TemplateChild<gtk::MenuButton>,
    #[template_child]
    pub nav_list: TemplateChild<gtk::ListBox>,
    #[template_child]
    pub sidebar_foot: TemplateChild<gtk::Box>,
    #[template_child]
    pub footer_list: TemplateChild<gtk::ListBox>,
    #[template_child]
    pub page_stack: TemplateChild<gtk::Stack>,
    #[template_child]
    pub error_banner: TemplateChild<adw::Banner>,
    #[template_child]
    pub call_bar: TemplateChild<gtk::Revealer>,
    #[template_child]
    pub narrow_breakpoint: TemplateChild<adw::Breakpoint>,
    #[template_child]
    pub compact_breakpoint: TemplateChild<adw::Breakpoint>,
    #[template_child]
    pub wide_breakpoint: TemplateChild<adw::Breakpoint>,
    #[template_child]
    pub rail_breakpoint: TemplateChild<adw::Breakpoint>,
    #[template_child]
    pub toast_overlay: TemplateChild<adw::ToastOverlay>,
    /// The header's title and the slot for the shown page's own actions
    /// (`build_header`, `set_page_actions`).
    pub header_title: RefCell<Option<gtk::Label>>,
    pub page_title: RefCell<Option<gtk::Label>>,
    pub header_actions: RefCell<Option<gtk::Box>>,
    /// The slot at the end of the serif title's row: a page's own actions
    /// (`set_title_actions`), the filled one last.
    pub title_actions: RefCell<Option<gtk::Box>>,
    /// The window is phone-narrow: grids go one to a line.
    pub narrow: Cell<bool>,
    /// The page area is under 760sp wide (window narrow, or the sidebar
    /// takes the room): rows stack.
    pub compact: Cell<bool>,
    /// The page area is 1200sp or wider: Home goes to two columns.
    pub wide: Cell<bool>,
    /// The window is under 1000sp but not collapsed: the sidebar is a rail.
    pub rail: Cell<bool>,
    pub daemon: RefCell<Option<DaemonHandle>>,
    pub selected_device_id: RefCell<Option<String>>,
    /// The device the person chose (or the remembered one); see
    /// [`device_to_show`].
    pub chosen_device_id: RefCell<Option<String>>,
    /// The page shown, one of [`PAGES`]' names.
    pub page: RefCell<String>,
    /// The pages shown before this one (the mouse's Back, Alt+Left), and the
    /// ones Back left (Forward, Alt+Right). `moving` is set while one of
    /// those is being shown, so it is not recorded as a new visit.
    pub back_pages: RefCell<Vec<String>>,
    pub forward_pages: RefCell<Vec<String>>,
    pub moving: std::cell::Cell<bool>,
    /// What each page was last drawn from; a page is redrawn only when
    /// this changes.
    pub snapshots: RefCell<HashMap<String, String>>,
    /// A mouse button or a finger is down on the window: nothing is
    /// redrawn under it (that would drop the click), but after it lifts.
    pub pointer_held: Cell<bool>,
    /// The simple pages' bodies, by page name.
    pub bodies: RefCell<HashMap<String, (gtk::ScrolledWindow, gtk::Box)>>,
    pub(super) sidebar: RefCell<Option<sidebar::Sidebar>>,
    pub(super) terminals: RefCell<Option<terminals::Page>>,
    pub(super) notifications: RefCell<Option<notifications::Page>>,
    pub(super) transfers: RefCell<Option<transfers::Page>>,
    pub(super) contacts: RefCell<Option<contacts::Page>>,
    pub(super) notes: RefCell<Option<notes_clipboard::Page>>,
    /// The phone whose notebook Notes last followed (`notes::follow_phone`).
    pub(super) notebook_for: RefCell<Option<String>>,
    /// Notes and Snippets on their own, with no phone to show pages for.
    pub(super) solo: RefCell<Option<notes::Solo>>,
    /// The welcome page's pairing code is on show.
    pub welcome_qr: RefCell<Option<std::rc::Rc<Cell<bool>>>>,
    /// When each device's active session started ("14:02"), by id.
    pub session_since: RefCell<HashMap<String, String>>,
    /// Devices whose remote-control approval is waiting on the portal.
    pub approving: RefCell<HashSet<String>>,
    /// The daemon's own words for the last error, behind "Details".
    pub last_raw_error: RefCell<String>,
    /// When a lasting error (offline) was last reported.
    pub banner_since: Cell<Option<std::time::Instant>>,
    /// The standing problem (`platform::sticky_notice`) the banner shows
    /// now, if any, and the ones the person dismissed this run.
    pub sticky_id: RefCell<Option<&'static str>>,
    /// The standing problem's install command: its banner button copies it.
    pub sticky_command: RefCell<Option<String>>,
    pub sticky_dismissed: RefCell<std::collections::HashSet<&'static str>>,
    /// The last error toast and when, so a repeating error toasts once.
    pub last_error_toast: RefCell<Option<(String, std::time::Instant)>>,
    /// The last feature toast ("Asking X to ring") and when: a click that
    /// then fails takes it down and is answered in its place.
    pub last_feature_toast: RefCell<Option<(glib::WeakRef<adw::Toast>, std::time::Instant)>>,
    pub notified_pair_requests: RefCell<HashSet<String>>,
    pub notified_remote_notifications: RefCell<messages::announce::Tracker>,
    /// Ringing calls ("device:callId") whose notification is up.
    pub ringing: RefCell<messages::calls::Ringing>,
    /// What the call bar was last drawn from.
    pub call_bar_key: RefCell<String>,
    /// The pairing dialog on screen for each incoming request, with the
    /// code it shows. A request whose code changes gets a fresh dialog, so
    /// Pair always confirms the code the user actually compared.
    pub pair_dialogs: RefCell<HashMap<String, (Option<String>, adw::AlertDialog)>>,
    /// Set while `refresh_devices` runs. Selecting a row emits its
    /// handler synchronously, and that handler refreshes again; the nested
    /// call must not redraw what the outer one is in the middle of.
    pub refreshing: Cell<bool>,
    /// The window has been shown before (its first frame is the layout
    /// alone; see `set_daemon`).
    pub shown_once: Cell<bool>,
    /// Debug builds only: devices injected by the `e2e` action's
    /// `fake-device` verb, for screenshots without a phone.
    #[cfg(debug_assertions)]
    pub fake_devices: RefCell<Vec<DeviceView>>,
    /// The welcome tour on show, if it is.
    pub(super) onboarding: RefCell<Option<std::rc::Rc<super::onboarding::Onboarding>>>,
    /// Whether this run has decided to show the first-run tour.
    pub onboarding_decided: Cell<bool>,
    /// The tour ended on the pairing page: it shows the last step's bar.
    pub onboarding_to_pairing: Cell<bool>,
}

#[glib::object_subclass]
impl ObjectSubclass for DesklinkWindow {
    const NAME: &'static str = "DesklinkWindow";
    type Type = super::DesklinkWindow;
    type ParentType = adw::ApplicationWindow;

    fn class_init(klass: &mut Self::Class) {
        klass.bind_template();
    }

    fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
        obj.init_template();
    }
}

impl ObjectImpl for DesklinkWindow {
    fn constructed(&self) {
        self.parent_constructed();
        let obj = self.obj();
        self.page.replace("home".to_string());
        let last = sidebar::load_last_device();
        // A phone was paired last time: the first frame is the real
        // layout (sidebar, an empty page) while the phones are read, not
        // an empty welcome page.
        if last.is_some() {
            self.main_stack.set_visible_child_name("devices");
            obj.update_title();
        }
        self.chosen_device_id.replace(last.clone());
        self.selected_device_id.replace(last);
        remember_window_size(&obj);
        // Window buttons or the window icon at the start (Xfce's
        // "icon,menu:minimize,maximize,close") sit in the sidebar's
        // header beside its two buttons: "DeskLink" no longer fits there
        // and read "Des…". The title is left out then; the window's own
        // title still says DeskLink.
        if let Some(settings) = gtk::Settings::default() {
            let header = self.sidebar_header.get();
            let fit = move |settings: &gtk::Settings| {
                let layout = settings.gtk_decoration_layout().unwrap_or_default();
                header.set_show_title(!crowded_start(&layout));
            };
            fit(&settings);
            settings.connect_gtk_decoration_layout_notify(fit);
            let window = obj.downgrade();
            settings.connect_gtk_decoration_layout_notify(move |_| {
                if let Some(window) = window.upgrade() {
                    sidebar::sync_header(&window);
                    window.sync_back();
                }
            });
        }

        calls::install_shortcuts(&obj);
        let window = obj.downgrade();
        self.narrow_breakpoint.connect_apply(move |_| {
            if let Some(window) = window.upgrade() {
                window.imp().narrow.set(true);
                window.apply_layout();
            }
        });
        let window = obj.downgrade();
        self.narrow_breakpoint.connect_unapply(move |_| {
            if let Some(window) = window.upgrade() {
                window.imp().narrow.set(false);
                window.apply_layout();
            }
        });
        for (apply, compact) in [(true, true), (false, false)] {
            let window = obj.downgrade();
            let changed = move |_: &adw::Breakpoint| {
                if let Some(window) = window.upgrade() {
                    window.imp().compact.set(compact);
                    window.apply_layout();
                }
            };
            if apply {
                self.compact_breakpoint.connect_apply(changed);
            } else {
                self.compact_breakpoint.connect_unapply(changed);
            }
        }
        for rail in [true, false] {
            let window = obj.downgrade();
            let changed = move |_: &adw::Breakpoint| {
                if let Some(window) = window.upgrade() {
                    window.imp().rail.set(rail);
                    window.apply_layout();
                }
            };
            if rail {
                self.rail_breakpoint.connect_apply(changed);
            } else {
                self.rail_breakpoint.connect_unapply(changed);
            }
        }
        for wide in [true, false] {
            let window = obj.downgrade();
            let changed = move |_: &adw::Breakpoint| {
                if let Some(window) = window.upgrade() {
                    window.imp().wide.set(wide);
                    window.apply_layout();
                }
            };
            if wide {
                self.wide_breakpoint.connect_apply(changed);
            } else {
                self.wide_breakpoint.connect_unapply(changed);
            }
        }

        // The sidebar is the whole window while collapsed: it carries the
        // main menu then (the content header has it otherwise).
        self.split_view
            .bind_property("collapsed", &*self.sidebar_menu, "visible")
            .sync_create()
            .build();
        // Back: to the pages while the sidebar is folded away, and from a
        // page that is a step down (All actions) to Home (`go_back`).
        {
            let window = obj.downgrade();
            self.content_back.connect_clicked(move |_| {
                if let Some(window) = window.upgrade() {
                    window.go_back();
                }
            });
        }
        {
            let window = obj.downgrade();
            self.content_pages.connect_clicked(move |_| {
                if let Some(window) = window.upgrade() {
                    window.imp().split_view.set_show_content(false);
                }
            });
        }
        // F10 opens the menu that is on screen: the sidebar's while it is the
        // whole window, the page header's otherwise.
        {
            let (content, sidebar) = (self.content_menu.get(), self.sidebar_menu.get());
            let window = obj.downgrade();
            self.split_view.connect_collapsed_notify(move |split| {
                let collapsed = split.is_collapsed();
                content.set_primary(!collapsed);
                sidebar.set_primary(collapsed);
                if let Some(window) = window.upgrade() {
                    sidebar::sync_header(&window);
                    window.sync_back();
                }
            });
        }
        obj.build_header();
        obj.sync_back();
        // The mouse's side buttons (8 Back, 9 Forward) and Alt+Left / Alt+Right
        // walk the pages visited, as in a browser.
        {
            let click = gtk::GestureClick::builder()
                .button(0)
                .propagation_phase(gtk::PropagationPhase::Capture)
                .build();
            let window = obj.downgrade();
            click.connect_pressed(move |gesture, _, _, _| {
                let forward = match gesture.current_button() {
                    8 => false,
                    9 => true,
                    _ => return,
                };
                if let Some(window) = window.upgrade() {
                    if window.step_through_pages(forward) {
                        gesture.set_state(gtk::EventSequenceState::Claimed);
                    }
                }
            });
            obj.add_controller(click);
            let keys = gtk::ShortcutController::new();
            keys.set_scope(gtk::ShortcutScope::Managed);
            for (trigger, forward) in [("<Alt>Left", false), ("<Alt>Right", true)] {
                let window = obj.downgrade();
                keys.add_shortcut(gtk::Shortcut::new(
                    gtk::ShortcutTrigger::parse_string(trigger),
                    Some(gtk::CallbackAction::new(move |_, _| {
                        window
                            .upgrade()
                            .map_or(glib::Propagation::Proceed, |window| {
                                if window.step_through_pages(forward)
                                    || (!forward && window.step_out())
                                {
                                    glib::Propagation::Stop
                                } else {
                                    glib::Propagation::Proceed
                                }
                            })
                    })),
                ));
            }
            // Escape: out of a step-down page, or (collapsed) to the list of
            // pages. A widget that wants Escape (search, editor, terminal) has
            // it first; this only sees what nothing took.
            let window = obj.downgrade();
            keys.add_shortcut(gtk::Shortcut::new(
                gtk::ShortcutTrigger::parse_string("Escape"),
                Some(gtk::CallbackAction::new(move |_, _| {
                    if window.upgrade().is_some_and(|window| window.step_out()) {
                        glib::Propagation::Stop
                    } else {
                        glib::Propagation::Proceed
                    }
                })),
            ));
            obj.add_controller(keys);
        }
        self.sidebar.replace(Some(sidebar::Sidebar::new(&obj)));
        sidebar::sync_header(&obj);
        sidebar::install_window_drop(&obj);
        obj.hold_redraws_while_pressed();
        // The tile row follows the window as it is resized.
        obj.connect_default_width_notify(|window| {
            let window = window.downgrade();
            glib::idle_add_local_once(move || {
                if let Some(window) = window.upgrade() {
                    // Home's grid and device card follow the page's width.
                    window.apply_layout();
                }
            });
        });
        for (name, _, _) in PAGES {
            let child: gtk::Widget = match *name {
                "terminals" => {
                    let page = terminals::Page::new(&obj);
                    let root = page.root.clone();
                    self.terminals.replace(Some(page));
                    root
                }
                "notifications" => {
                    let page = notifications::Page::new(&obj);
                    let root = page.root.clone();
                    self.notifications.replace(Some(page));
                    root
                }
                "files" => {
                    // What moves, then the Bucket and the phone's photos
                    // (the slot), then what fails and the history,
                    // in one scrolling column. The whole window takes
                    // drops (`sidebar::install_window_drop`).
                    let transfers = transfers::Page::new(&obj);
                    let slot = transfers.slot.clone();
                    let clamp = adw::Clamp::builder()
                        .maximum_size(FILES_WIDTH)
                        .child(&transfers.content)
                        .css_classes(["files-page"])
                        .build();
                    clamp.set_widget_name("files-clamp");
                    ui_kit::page_frame::apply(&clamp, ui_kit::page_frame::PageKind::Grid);
                    let scroll = gtk::ScrolledWindow::builder()
                        .hscrollbar_policy(gtk::PolicyType::Never)
                        .vexpand(true)
                        .child(&clamp)
                        .build();
                    self.bodies
                        .borrow_mut()
                        .insert("bucket".to_string(), (scroll.clone(), slot));
                    self.transfers.replace(Some(transfers));
                    scroll.upcast()
                }
                "notes" => {
                    let page = notes_clipboard::Page::new(&obj);
                    let root = page.root.clone();
                    self.notes.replace(Some(page));
                    root
                }
                "contacts" => {
                    let page = contacts::Page::new(&obj);
                    let root = page.root.clone();
                    self.contacts.replace(Some(page));
                    root
                }
                "actions" => {
                    // A search bar above the list (the header's toggle and
                    // Ctrl+F open it; `everything::update` puts the entry in).
                    let body = gtk::Box::builder()
                        .orientation(gtk::Orientation::Vertical)
                        .build();
                    let scroll = gtk::ScrolledWindow::builder()
                        .hscrollbar_policy(gtk::PolicyType::Never)
                        .vexpand(true)
                        .child(&body)
                        .build();
                    let bar = gtk::SearchBar::new();
                    bar.set_widget_name("actions-searchbar");
                    let root = gtk::Box::builder()
                        .orientation(gtk::Orientation::Vertical)
                        .build();
                    root.append(&bar);
                    root.append(&scroll);
                    self.bodies
                        .borrow_mut()
                        .insert(name.to_string(), (scroll, body));
                    root.upcast()
                }
                _ => {
                    let body = gtk::Box::builder()
                        .orientation(gtk::Orientation::Vertical)
                        .build();
                    let scroll = gtk::ScrolledWindow::builder()
                        .hscrollbar_policy(gtk::PolicyType::Never)
                        .vexpand(true)
                        .child(&body)
                        .build();
                    self.bodies
                        .borrow_mut()
                        .insert(name.to_string(), (scroll.clone(), body));
                    scroll.upcast()
                }
            };
            self.page_stack.add_named(&child, Some(name));
        }
        let solo = notes::Solo::new(&obj);
        self.main_stack.add_named(&solo.root, Some("solo"));
        self.solo.replace(Some(solo));

        obj.add_action_entries([
            // "Try Again" on a failed send's toast: the device, a newline, the file.
            gio::ActionEntry::builder("send-again")
                .parameter_type(Some(glib::VariantTy::STRING))
                .activate(|window: &super::DesklinkWindow, _, parameter| {
                    let Some(target) = parameter.and_then(|value| value.get::<String>()) else {
                        return;
                    };
                    // Only a retry this window offered: any other process on
                    // the session bus could call this action with a path.
                    if !take_retry(&target) {
                        return;
                    }
                    if let (Some((device, path)), Some(daemon)) =
                        (target.split_once('\n'), window.daemon())
                    {
                        daemon.send(DaemonCommand::SendFile(
                            device.to_string(),
                            std::path::PathBuf::from(path),
                        ));
                    }
                })
                .build(),
            // "Show in folder" on a received-file toast or row.
            gio::ActionEntry::builder("show-download")
                .parameter_type(Some(glib::VariantTy::STRING))
                .activate(|window: &super::DesklinkWindow, _, parameter| {
                    if let Some(path) = parameter.and_then(|value| value.get::<String>()) {
                        gtk::FileLauncher::new(Some(&gio::File::for_path(path)))
                            .open_containing_folder(
                                Some(window),
                                gio::Cancellable::NONE,
                                super::launched(
                                    Some(window.clone().upcast()),
                                    "the folder of the download",
                                ),
                            );
                    }
                })
                .build(),
            // "Details" on an error toast: the daemon's own text.
            gio::ActionEntry::builder("error-details")
                .parameter_type(Some(glib::VariantTy::STRING))
                .activate(|window: &super::DesklinkWindow, _, parameter| {
                    if let Some(raw) = parameter.and_then(|value| value.get::<String>()) {
                        window.show_error_details(&raw);
                    }
                })
                .build(),
            // A new shared shell here. The target ("shell") is kept for
            // the existing call sites; agents start from the phone only.
            gio::ActionEntry::builder("new-terminal")
                .parameter_type(Some(glib::VariantTy::STRING))
                .activate(|window: &super::DesklinkWindow, _, _| {
                    window.start_desk_terminal(
                        None,
                        None,
                        "Could not start a terminal",
                        |window| window.refresh_soon(),
                    );
                })
                .build(),
            // A new shell here, started in a folder ("~/api").
            gio::ActionEntry::builder("new-terminal-in")
                .parameter_type(Some(glib::VariantTy::STRING))
                .activate(|window: &super::DesklinkWindow, _, parameter| {
                    let Some(folder) = parameter.and_then(|value| value.get::<String>()) else {
                        return;
                    };
                    window.start_desk_terminal(
                        Some(folder),
                        None,
                        "Could not start a terminal there",
                        |window| window.refresh_soon(),
                    );
                })
                .build(),
            // Ctrl+1 to Ctrl+6: a page by name, from the keyboard only.
            gio::ActionEntry::builder("page-shortcut")
                .parameter_type(Some(glib::VariantTy::STRING))
                .activate(|window: &super::DesklinkWindow, _, parameter| {
                    let Some(page) = parameter.and_then(|value| value.get::<String>()) else {
                        return;
                    };
                    let paired = window.selected_is_paired();
                    if page_shortcut_applies(&page, window.visible_dialog().is_some(), paired) {
                        window.show_page(&page);
                    }
                })
                .build(),
            // Ctrl+O: choose files and send them to the selected phone.
            gio::ActionEntry::builder("send-files")
                .activate(|window: &super::DesklinkWindow, _, _| {
                    // Not over a dialog, as Ctrl+N is not.
                    if window.visible_dialog().is_some() {
                        return;
                    }
                    let (Some(daemon), Some(id)) = (window.daemon(), window.selected_id()) else {
                        window.show_feature_toast("Pair a device to send files");
                        return;
                    };
                    let device = window
                        .known_devices(&daemon)
                        .into_iter()
                        .find(|device| device.id == id);
                    match device {
                        Some(device)
                            if device.trusted
                                && can_send_feature(
                                    &device,
                                    crate::device_links::packet::PACKET_TYPE_SHARE_REQUEST,
                                ) =>
                        {
                            match unavailable_reason(&device) {
                                Some(reason) => window.show_feature_toast(&reason),
                                None => pick_and_send_files(&daemon, &id, window),
                            }
                        }
                        _ => window.show_feature_toast("Pair a device to send files"),
                    }
                })
                .build(),
            gio::ActionEntry::builder("discover")
                .activate(|window: &super::DesklinkWindow, _, _| {
                    if let Some(daemon) = window.imp().daemon.borrow().clone() {
                        daemon.send(DaemonCommand::Discover);
                        window.show_feature_toast("Searching for devices…");
                    }
                })
                .build(),
            // "Get started": what DeskLink does, one card each.
            gio::ActionEntry::builder("guide")
                .activate(|window: &super::DesklinkWindow, _, _| {
                    if window.visible_dialog().is_none() {
                        super::guide::show(window);
                    }
                })
                .build(),
            gio::ActionEntry::builder("welcome-tour")
                .activate(|window: &super::DesklinkWindow, _, _| {
                    window.start_onboarding(0);
                    window.refresh_devices();
                })
                .build(),
            gio::ActionEntry::builder("dial-pad")
                .activate(|window: &super::DesklinkWindow, _, _| window.show_dial_pad())
                .build(),
            // The main menu's "Remove this device…": the device shown.
            gio::ActionEntry::builder("remove-device")
                .activate(|window: &super::DesklinkWindow, _, _| {
                    let (Some(daemon), Some(id)) = (window.daemon(), window.selected_id()) else {
                        window.show_feature_toast("No device is shown to remove");
                        return;
                    };
                    match window
                        .paired_devices()
                        .into_iter()
                        .find(|device| device.id == id)
                    {
                        Some(device) => super::prefs::ask_remove(window, &daemon, &device),
                        None => window.show_feature_toast(
                            "This device is not paired, so there is nothing to remove",
                        ),
                    }
                })
                .build(),
            gio::ActionEntry::builder("pair-new")
                .activate(|window: &super::DesklinkWindow, _, _| window.show_discovery_dialog(true))
                .build(),
            // A page by name, e.g. from a card's "View All".
            gio::ActionEntry::builder("show-page")
                .parameter_type(Some(glib::VariantTy::STRING))
                .activate(|window: &super::DesklinkWindow, _, parameter| {
                    if let Some(page) = parameter.and_then(|value| value.get::<String>()) {
                        window.show_page(&page);
                    }
                })
                .build(),
            // Ctrl+F: search this page (`find`).
            gio::ActionEntry::builder("toggle-search")
                .activate(|window: &super::DesklinkWindow, _, _| find::search_this_page(window))
                .build(),
            // Ctrl+K: "Find anything".
            gio::ActionEntry::builder("palette")
                .activate(|window: &super::DesklinkWindow, _, _| palette::toggle(window, ""))
                .build(),
        ]);

        let window = obj.downgrade();
        self.error_banner.connect_button_clicked(move |_| {
            if let Some(window) = window.upgrade() {
                // A standing problem's button dismisses it; an error's
                // opens the details.
                if window.dismiss_sticky_notice() {
                    return;
                }
                let raw = window.imp().last_raw_error.borrow().clone();
                window.show_error_details(&raw);
            }
        });
    }
}
impl WidgetImpl for DesklinkWindow {}
impl WindowImpl for DesklinkWindow {}
impl ApplicationWindowImpl for DesklinkWindow {}
impl AdwApplicationWindowImpl for DesklinkWindow {}
