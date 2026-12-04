//! "Finish setting up" (the board's "5 Setup"): this computer's setup as one
//! full layout, a ring and the words on the start side, one row a step on the
//! other, each with one tonal action or "Done". The first run shows it as a
//! page of the tour; the Home setup card's "See all steps" shows it in a
//! dialog ([`show_dialog`]).
//!
//! Sibling edges: `steps` (the rows and their facts).

use super::*;

/// The setup layout and what it draws from the probe.
pub(in crate::window) struct SetupView {
    pub root: gtk::Box,
    body: gtk::Box,
    title: gtk::Label,
    blurb: gtk::Label,
    ring: gtk::DrawingArea,
    primary: gtk::Button,
    later: gtk::Button,
    /// Rows done and rows in all, as last drawn.
    counts: Cell<(usize, usize)>,
    /// What "Allow all" turns on, as last drawn (empty: the button is Continue).
    allow: RefCell<Vec<SetupRow>>,
    continue_words: &'static str,
    daemon: DaemonHandle,
    /// Set when it is torn down: the setup poll stops.
    pub(super) closed: Rc<Cell<bool>>,
    /// The latest setup poll: an older one (an earlier Check again) stops.
    pub(super) poll: Cell<u64>,
}

impl SetupView {
    /// `on_continue` runs for "Do this later" and, when nothing is left to
    /// allow, for the primary button (named `continue_words`).
    pub(in crate::window) fn new(
        daemon: &DaemonHandle,
        continue_words: &'static str,
        on_continue: impl Fn() + Clone + 'static,
    ) -> Rc<Self> {
        let left = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(14)
            .width_request(264)
            .css_classes(["ob-setup-left"])
            .build();
        let ring = gtk::DrawingArea::builder()
            .content_width(132)
            .content_height(132)
            .halign(gtk::Align::Start)
            .css_classes(["ob-setup-ring"])
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build();
        left.append(&ring);
        let title = crate::window::ui_kit::serif_title("Almost |there.", "pair-title");
        title.set_max_width_chars(12);
        left.append(&title);
        let blurb = label("", &["ob-body"]);
        left.append(&blurb);
        let primary = button(ButtonKind::Primary, continue_words, None);
        primary.add_css_class("ob-big");
        let later = button(ButtonKind::Text, "Do this later", None);
        primary.set_margin_top(12);
        left.append(&primary);
        left.append(&later);

        let right = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(12)
            .hexpand(true)
            .css_classes(["ob-setup-right"])
            .build();
        right.append(&label("SETUP · THIS COMPUTER", &["dl-micro"]));
        let body = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(12)
            .build();
        right.append(&body);
        right.append(&label(
            "Screen sharing asks you once per session. Nothing here lets a phone act without your say.",
            &["dl-secondary", "dl-caption"],
        ));

        left.set_valign(gtk::Align::Start);
        let root = gtk::Box::builder().spacing(24).build();
        root.append(&left);
        root.append(&right);
        let this = Rc::new(Self {
            root,
            body,
            title,
            blurb,
            ring,
            primary,
            later,
            counts: Cell::new((0, 0)),
            allow: RefCell::new(Vec::new()),
            continue_words,
            daemon: daemon.clone(),
            closed: Rc::new(Cell::new(false)),
            poll: Cell::new(0),
        });
        let weak = Rc::downgrade(&this);
        this.ring.set_draw_func(move |area, cr, w, h| {
            let Some(this) = weak.upgrade() else { return };
            let (done, total) = this.counts.get();
            let colour = area.color();
            let (cx, cy) = (f64::from(w) / 2.0, f64::from(h) / 2.0);
            let radius = cx.min(cy) - 6.0;
            let rgb = (
                f64::from(colour.red()),
                f64::from(colour.green()),
                f64::from(colour.blue()),
            );
            cr.set_line_width(8.0);
            cr.set_source_rgba(rgb.0, rgb.1, rgb.2, 0.22);
            cr.arc(cx, cy, radius, 0.0, std::f64::consts::TAU);
            let _ = cr.stroke();
            if total > 0 && done > 0 {
                cr.set_source_rgba(rgb.0, rgb.1, rgb.2, 1.0);
                cr.set_line_cap(gtk::cairo::LineCap::Round);
                cr.arc(
                    cx,
                    cy,
                    radius,
                    -std::f64::consts::FRAC_PI_2,
                    -std::f64::consts::FRAC_PI_2
                        + std::f64::consts::TAU * done as f64 / total as f64,
                );
                let _ = cr.stroke();
            }
            cr.select_font_face(
                "Geist Mono",
                gtk::cairo::FontSlant::Normal,
                gtk::cairo::FontWeight::Normal,
            );
            cr.set_font_size(24.0);
            cr.set_source_rgba(rgb.0, rgb.1, rgb.2, 1.0);
            let text = format!("{done} / {total}");
            if let Ok(extents) = cr.text_extents(&text) {
                cr.move_to(
                    cx - extents.width() / 2.0 - extents.x_bearing(),
                    cy + extents.height() / 2.0,
                );
                let _ = cr.show_text(&text);
            }
        });
        this.later.connect_clicked({
            let go = on_continue.clone();
            move |_| go()
        });
        let weak = Rc::downgrade(&this);
        this.primary.connect_clicked(move |button| {
            let Some(this) = weak.upgrade() else { return };
            if this.allow.borrow().is_empty() {
                on_continue();
            } else {
                this.allow_all(button);
            }
        });
        this
    }

    /// "Allow all on this computer": asks once, listing what it turns on.
    fn allow_all(self: &Rc<Self>, anchor: &gtk::Button) {
        let rows = self.allow.borrow().clone();
        let lines = rows
            .iter()
            .map(|row| format!("• {}", row.title))
            .collect::<Vec<_>>()
            .join("\n");
        let dialog = crate::window::ui_kit::alert(
            Some("Allow all on this computer?"),
            Some(&format!("DeskLink turns these on:\n{lines}")),
        );
        dialog.add_response("cancel", "Cancel");
        dialog.add_response("allow", "Allow all");
        dialog.set_response_appearance("allow", adw::ResponseAppearance::Suggested);
        dialog.set_close_response("cancel");
        let weak = Rc::downgrade(self);
        let anchor_weak = anchor.downgrade();
        dialog.connect_response(Some("allow"), move |_, _| {
            let Some(this) = weak.upgrade() else { return };
            for row in &rows {
                match row.fix {
                    Fix::Switch(false) => this.daemon.send(DaemonCommand::SetStartAtLogin(true)),
                    Fix::TurnOnExtension => {
                        if let Some(anchor) = anchor_weak.upgrade() {
                            crate::window::turn_on_top_bar_menu(&anchor);
                        }
                    }
                    _ => {}
                }
            }
            let again = weak.clone();
            glib::timeout_add_local_once(std::time::Duration::from_millis(400), move || {
                if let Some(this) = again.upgrade() {
                    this.draw(false);
                }
            });
        });
        dialog.present(Some(anchor));
    }

    /// The probe's answer as rows, or "Checking…" until it comes. The probe
    /// runs again each time (the step is shown, Check again).
    pub(super) fn refresh(self: &Rc<Self>) {
        let before = crate::platform::generation();
        // Tests fake the report and never probe the session they run in.
        if !cfg!(test) {
            crate::platform::refresh();
        }
        self.draw(false);
        let ticket = self.poll.get() + 1;
        self.poll.set(ticket);
        let started = std::time::Instant::now();
        let weak = Rc::downgrade(self);
        glib::timeout_add_local(std::time::Duration::from_millis(300), move || {
            let Some(this) = weak
                .upgrade()
                .filter(|this| !this.closed.get() && this.poll.get() == ticket)
            else {
                return glib::ControlFlow::Break;
            };
            if crate::platform::generation() > before {
                this.draw(false);
                glib::ControlFlow::Break
            } else if started.elapsed() > std::time::Duration::from_secs(20) {
                this.draw(true);
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
    }

    /// Which setup control has the keyboard focus: its row's id, or
    /// "check-again"; `None` when the focus is elsewhere.
    fn focus(&self) -> Option<String> {
        let focus = self.root.root().and_then(|root| root.focus())?;
        if !focus.is_ancestor(&self.body) {
            return None;
        }
        if focus.widget_name() == "check-again" {
            return Some("check-again".into());
        }
        focus
            .ancestor(gtk::ListBoxRow::static_type())
            .map(|row| row.widget_name().to_string())
    }

    /// Puts the focus back on the control `id` had before a redraw.
    fn restore_focus(&self, id: &str) {
        let Some(holder) = crate::window::named_widgets(self.body.upcast_ref(), id)
            .into_iter()
            .next()
        else {
            return;
        };
        let control = crate::window::named_widgets(&holder, "")
            .into_iter()
            .find(|widget| widget.is::<gtk::Button>() || widget.is::<gtk::Switch>());
        if let Some(control) = control {
            control.grab_focus();
        }
    }

    fn draw(self: &Rc<Self>, gave_up: bool) {
        // Redrawn in place of the old rows: the focus goes back to the same
        // row's control, not to the window.
        let focused = self.focus();
        self.fill(gave_up);
        if let Some(id) = focused {
            self.restore_focus(&id);
        }
    }

    fn fill(self: &Rc<Self>, gave_up: bool) {
        while let Some(child) = self.body.first_child() {
            self.body.remove(&child);
        }
        let Some((checks, start_at_login, extension)) = real_facts() else {
            self.body.append(
                &gtk::Label::builder()
                    .label(if gave_up {
                        "DeskLink could not check this computer in time. You can go on, and \
                         see the full list later in Settings, Advanced, System check."
                    } else {
                        "Checking this computer…"
                    })
                    .wrap(true)
                    .xalign(0.0)
                    .css_classes(["dl-secondary"])
                    .accessible_role(gtk::AccessibleRole::Status)
                    .build(),
            );
            return;
        };
        let rows = setup_rows(&SetupFacts {
            checks: &checks,
            start_at_login,
            extension,
            gnome: gnome(),
            distro: crate::platform::distro(),
        });
        let done = rows.iter().filter(|row| row.status == Status::Ok).count();
        self.counts.set((done, rows.len()));
        self.ring.queue_draw();
        let left = rows.len() - done;
        let allow: Vec<SetupRow> = rows
            .iter()
            .filter(|row| matches!(row.fix, Fix::Switch(false) | Fix::TurnOnExtension))
            .cloned()
            .collect();
        crate::window::ui_kit::set_serif_title(
            &self.title,
            if left == 0 {
                "All |set."
            } else {
                "Almost |there."
            },
        );
        self.blurb.set_label(&match left {
            0 => "Everything DeskLink needs is on. You can change any of this later.".to_string(),
            1 => "One thing left. Allow only what you use. You can change any of this later."
                .to_string(),
            n => format!(
                "{n} things left. Allow only what you use. You can change any of this later."
            ),
        });
        self.primary.set_label(if allow.is_empty() {
            self.continue_words
        } else {
            "Allow all on this computer"
        });
        self.later.set_visible(!allow.is_empty() || left > 0);
        *self.allow.borrow_mut() = allow;

        let list = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .overflow(gtk::Overflow::Hidden)
            .css_classes(["ob-setup-list"])
            .build();
        // The rows are real list rows (named by id) so a redraw restores focus.
        let rows_box = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["ob-setup"])
            .build();
        for row in &rows {
            rows_box.append(&self.row(row));
        }
        list.append(&rows_box);
        self.body.append(&list);
        let again = button(
            ButtonKind::Text,
            "Check again",
            Some("desklink-refresh-symbolic"),
        );
        again.set_halign(gtk::Align::Start);
        again.set_margin_bottom(8);
        again.set_widget_name("check-again");
        let weak = Rc::downgrade(self);
        again.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.refresh();
            }
        });
        self.body.append(&again);
    }

    /// One step: its tile, its words, and one tonal action or "Done".
    fn row(self: &Rc<Self>, row: &SetupRow) -> gtk::ListBoxRow {
        let done = row.status == Status::Ok;
        let tile = icon_square(row.icon, if done { Tone::Accent } else { Tone::Neutral });
        tile.set_valign(gtk::Align::Center);
        let text = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(2)
            .hexpand(true)
            .valign(gtk::Align::Center)
            .build();
        text.set_size_request(0, -1);
        text.append(&label(row.title, &["ob-row-title"]));
        // Wraps to the room the row has (never ellipsised, never wider than
        // its column): the width the label asks for is capped, its minimum is
        // one word.
        let detail = label(&row.detail, &["dl-secondary"]);
        detail.set_ellipsize(gtk::pango::EllipsizeMode::None);
        detail.set_max_width_chars(56);
        detail.set_hexpand(true);
        // Copied with the mouse (install commands), never a Tab stop.
        detail.set_selectable(true);
        detail.set_focusable(false);
        text.append(&detail);
        let end = gtk::Box::builder()
            .spacing(8)
            .valign(gtk::Align::Center)
            .build();
        if let Some(action) = self.action(row) {
            end.append(&action);
        }
        end.append(&chip(row, done));
        let line = gtk::Box::builder()
            .spacing(14)
            .css_classes(["ob-row"])
            .build();
        line.append(&tile);
        line.append(&text);
        line.append(&end);
        let list_row = gtk::ListBoxRow::builder()
            .activatable(false)
            .focusable(false)
            .child(&line)
            .build();
        list_row.set_widget_name(row.id);
        list_row.update_property(&[gtk::accessible::Property::Label(&format!(
            "{}: {}",
            row.title, row.status_words
        ))]);
        list_row
    }

    /// The step's one action, if it has one (a step already done keeps only
    /// "Send a test" for notifications).
    fn action(self: &Rc<Self>, row: &SetupRow) -> Option<gtk::Button> {
        let weak = Rc::downgrade(self);
        let redraw = move || {
            if let Some(this) = weak.upgrade() {
                this.draw(false);
            }
        };
        let tonal = |words: &str| button(ButtonKind::Tonal, words, None);
        Some(match &row.fix {
            Fix::None => return None,
            // Off: one tap turns it on. On: the row says Done.
            Fix::Switch(true) => return None,
            Fix::Switch(false) => {
                let on = tonal("Turn on");
                on.update_property(&[gtk::accessible::Property::Label("Turn on start at login")]);
                let daemon = self.daemon.clone();
                on.connect_clicked(move |_| {
                    daemon.send(DaemonCommand::SetStartAtLogin(true));
                    // The settings change on the daemon thread; redraw after.
                    let redraw = redraw.clone();
                    glib::timeout_add_local_once(std::time::Duration::from_millis(300), redraw);
                });
                on
            }
            Fix::TestNotification => {
                let test = button(ButtonKind::Text, "Send a test", None);
                test.connect_clicked(|button| {
                    let Some(app) = gio::Application::default().filter(|app| app.is_registered())
                    else {
                        crate::window::toast_from(button, "Could not send a test notification");
                        return;
                    };
                    let notification = gio::Notification::new("DeskLink can show notifications");
                    notification
                        .set_body(Some("Your device's notifications will appear like this."));
                    app.send_notification(Some("onboarding-test"), &notification);
                    crate::window::toast_from(button, "Test notification sent");
                });
                test
            }
            Fix::TurnOnExtension => {
                let on = tonal("Turn on");
                on.update_property(&[gtk::accessible::Property::Label("Turn on the top bar menu")]);
                on.connect_clicked(move |button| {
                    crate::window::turn_on_top_bar_menu(button);
                    redraw();
                });
                on
            }
            Fix::LogOut => {
                let out = tonal("Log out…");
                out.set_tooltip_text(Some("GNOME asks you to confirm"));
                out.connect_clicked(|_| crate::shell_dbus::log_out());
                out
            }
            Fix::Copy(command) => {
                let copy = tonal("Copy command");
                let command = command.clone();
                copy.connect_clicked(move |button| {
                    button.display().clipboard().set_text(&command);
                    crate::window::toast_from(button, "Command copied");
                });
                copy
            }
        })
    }
}

impl Drop for SetupView {
    fn drop(&mut self) {
        self.closed.set(true);
    }
}

/// The end of a row: "Done" in the accent's tint, or what the state is in
/// words (never an amber badge: the accent's own tint, or the error's).
fn chip(row: &SetupRow, done: bool) -> gtk::Box {
    let chip = gtk::Box::builder()
        .spacing(6)
        .valign(gtk::Align::Center)
        .css_classes(if row.status == Status::Err {
            ["ob-chip", "err"]
        } else {
            ["ob-chip", "ok"]
        })
        .build();
    if done {
        chip.append(&crate::window::ui_kit::icon("desklink-check-symbolic", 13));
        chip.append(&gtk::Label::new(Some("Done")));
    } else if row.fix == Fix::None || matches!(row.fix, Fix::Copy(_)) {
        chip.append(&gtk::Label::new(Some(row.status_words)));
    } else {
        chip.set_visible(false);
    }
    chip
}

/// The dialog's content: the layout in a scroller. The rows
/// wrap to the room they have; a window too narrow even for that scrolls
/// sideways instead of cutting a row off. No
/// `BreakpointBin` here: it hands its child more than its own width and the
/// rows were cut off at the right.
pub(super) fn dialog_content(view: &SetupView) -> gtk::ScrolledWindow {
    view.root.set_margin_top(24);
    view.root.set_margin_bottom(32);
    view.root.set_margin_start(24);
    view.root.set_margin_end(24);
    gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Automatic)
        .propagate_natural_height(true)
        .vexpand(true)
        .child(&view.root)
        .build()
}

/// The Home setup card's "See all steps": the layout in a dialog.
pub(in crate::window) fn show_dialog(daemon: &DaemonHandle, parent: &impl IsA<gtk::Widget>) {
    let dialog = adw::Dialog::builder()
        .title("Finish setting up")
        .content_width(900)
        .content_height(640)
        .build();
    // Weak: the view outlives the dialog's closed handler below, and a strong
    // reference here would make dialog and view keep each other alive.
    let view = SetupView::new(daemon, "Close", {
        let dialog = dialog.downgrade();
        move || {
            if let Some(dialog) = dialog.upgrade() {
                dialog.close();
            }
        }
    });
    dialog.set_child(Some(&dialog_content(&view)));
    view.refresh();
    let keep = view.clone();
    dialog.connect_closed(move |_| keep.closed.set(true));
    dialog.present(Some(parent));
}
