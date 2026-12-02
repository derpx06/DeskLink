//! Settings -> Advanced -> System check: what works on this computer and what
//! is missing, with the package that provides it on each distribution family.
//! The facts come from [`crate::platform`].

use adw::prelude::*;
use gtk::glib;

use super::ui_kit::{button, ButtonKind};
use crate::platform::{Check, Level};

/// How long the dialog waits for a probe before it says it could not check.
const POLL_LIMIT: std::time::Duration = std::time::Duration::from_secs(20);

/// The dot and chip of a row. A shape and a word as well as a colour, and
/// only the accent, a neutral or the error's: no fixed hue.
fn look(level: Level) -> (&'static str, &'static str) {
    match level {
        Level::Ok => ("ok", "OK"),
        Level::Limited => ("limited", "Limited"),
        Level::Missing => ("missing", "Missing"),
    }
}

fn level_words(level: Level) -> &'static str {
    match level {
        Level::Ok => "Works",
        Level::Limited => "Works with a limit",
        Level::Missing => "Not available",
    }
}

/// "GNOME · WAYLAND": this desktop and session, as the checks read them.
fn session_words() -> String {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let desktop = desktop.split(':').next().unwrap_or_default().to_string();
    let session = std::env::var("XDG_SESSION_TYPE").unwrap_or_default();
    [desktop, session]
        .into_iter()
        .filter(|part| !part.is_empty())
        .map(|part| part.to_uppercase())
        .collect::<Vec<_>>()
        .join(" · ")
}

/// `compact`: a narrow window or large text. "Copy command" is then an icon
/// beside the words (named "Copy command" for a screen reader and the
/// pointer), so the words keep a readable column instead of a sliver.
fn list(rows: &[Check], compact: bool) -> gtk::ListBox {
    let distro = crate::platform::distro();
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["sc-list"])
        .build();
    for row in rows {
        // The package names are what people copy, so they sit behind
        // "Copy command" (and in its tooltip); the row says it in words.
        let command = row
            .install
            .filter(|_| row.level != Level::Ok)
            .map(|packages| packages.command(distro));
        let subtitle = match &command {
            Some(_) => format!("{}\n\n{}", row.detail, super::INSTALL_HINT),
            None => row.detail.clone(),
        };
        let (class, chip_words) = look(row.level);
        let line = gtk::Box::builder()
            .spacing(12)
            .css_classes(["sc-row"])
            .build();
        line.append(
            &gtk::Box::builder()
                .valign(gtk::Align::Center)
                .css_classes(["sc-dot", class])
                .accessible_role(gtk::AccessibleRole::Presentation)
                .build(),
        );
        let words = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .hexpand(true)
            .build();
        words.append(
            &gtk::Label::builder()
                .label(row.title)
                .xalign(0.0)
                .wrap(true)
                .css_classes(["sc-title"])
                .build(),
        );
        // The whole text, to read and to copy.
        words.append(
            &gtk::Label::builder()
                .label(&subtitle)
                .xalign(0.0)
                .wrap(true)
                .selectable(true)
                .focusable(false)
                .css_classes(["dl-secondary", "sc-sub"])
                .build(),
        );
        line.append(&words);
        if let Some(command) = command {
            let copy = if compact {
                super::ui_kit::icon_button("desklink-content-copy-symbolic", "Copy command")
            } else {
                button(ButtonKind::Tonal, "Copy command", None)
            };
            copy.set_valign(gtk::Align::Center);
            if !compact {
                copy.set_tooltip_text(Some(&command));
            }
            copy.connect_clicked(move |button| {
                button.display().clipboard().set_text(&command);
                super::toast_from(button, "Command copied");
            });
            line.append(&copy);
        }
        let chip = gtk::Label::builder()
            .label(chip_words)
            .valign(gtk::Align::Center)
            .css_classes(["sc-chip", class])
            .build();
        line.append(&chip);
        let widget = gtk::ListBoxRow::builder()
            .activatable(false)
            .focusable(false)
            .child(&line)
            .build();
        widget.set_tooltip_text(Some(level_words(row.level)));
        widget.update_property(&[
            gtk::accessible::Property::Label(row.title),
            gtk::accessible::Property::Description(level_words(row.level)),
        ]);
        list.append(&widget);
    }
    list
}

/// The summary ring: how many of the checks work, as a count of the whole.
fn ring(done: usize, total: usize) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder()
        .content_width(56)
        .content_height(56)
        .valign(gtk::Align::Center)
        .css_classes(["sc-ring"])
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    area.set_draw_func(move |area, cr, w, h| {
        let colour = area.color();
        let rgb = (
            f64::from(colour.red()),
            f64::from(colour.green()),
            f64::from(colour.blue()),
        );
        let (cx, cy) = (f64::from(w) / 2.0, f64::from(h) / 2.0);
        let radius = cx.min(cy) - 4.0;
        cr.set_line_width(5.0);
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
                -std::f64::consts::FRAC_PI_2 + std::f64::consts::TAU * done as f64 / total as f64,
            );
            let _ = cr.stroke();
        }
        cr.select_font_face(
            "Geist Mono",
            gtk::cairo::FontSlant::Normal,
            gtk::cairo::FontWeight::Normal,
        );
        cr.set_font_size(13.0);
        cr.set_source_rgba(rgb.0, rgb.1, rgb.2, 1.0);
        let text = format!("{done}/{total}");
        if let Ok(extents) = cr.text_extents(&text) {
            cr.move_to(
                cx - extents.width() / 2.0 - extents.x_bearing(),
                cy + extents.height() / 2.0,
            );
            let _ = cr.show_text(&text);
        }
    });
    area
}

/// Shows the dialog. The probe runs once, in the background at start-up; if
/// it has not finished, the dialog says so and fills in when it has.
pub(crate) fn show_dialog(parent: &impl IsA<gtk::Widget>) {
    let compact =
        super::refresh::large_text() || parent.root().is_some_and(|root| root.width() < 900);
    let holder = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(12)
        .margin_end(12)
        .build();
    let copy = button(ButtonKind::Outline, "Copy report", None);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    holder.append(&body);

    // The probe runs again every time the dialog opens (a portal or PipeWire
    // may have started since); what is known already shows at once and is
    // replaced when the new answer arrives.
    let before = crate::platform::generation();
    crate::platform::refresh();
    let fill = {
        let (body, copy) = (body.clone(), copy.clone());
        move |gave_up: bool| {
            while let Some(child) = body.first_child() {
                body.remove(&child);
            }
            let Some(rows) = crate::platform::report() else {
                let words = if gave_up {
                    "DeskLink could not check this computer in time. Close this and open it again."
                } else {
                    "Checking this computer…"
                };
                // A status, so a screen reader says it when the dialog opens.
                body.append(
                    &gtk::Label::builder()
                        .label(words)
                        .wrap(true)
                        .xalign(0.0)
                        .accessible_role(gtk::AccessibleRole::Status)
                        .build(),
                );
                copy.set_sensitive(false);
                return;
            };
            // The summary: the ring (checks that work, of all) and how many
            // need a look, with this desktop's name.
            let to_look_at = rows.iter().filter(|row| row.level != Level::Ok).count();
            let summary = gtk::Box::builder()
                .spacing(14)
                .margin_bottom(10)
                .accessible_role(gtk::AccessibleRole::Group)
                .build();
            summary.append(&ring(rows.len() - to_look_at, rows.len()));
            let caption = [
                session_words(),
                if to_look_at == 0 {
                    "ALL GOOD".to_string()
                } else {
                    format!("{to_look_at} TO LOOK AT")
                },
            ]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
            summary.append(
                &gtk::Label::builder()
                    .label(&caption)
                    .xalign(0.0)
                    .valign(gtk::Align::Center)
                    .css_classes(["dl-micro"])
                    .build(),
            );
            body.append(&summary);
            body.append(&list(&rows, compact));
            copy.set_sensitive(true);
        }
    };
    fill(false);
    let started = std::time::Instant::now();
    // Set when the dialog closes: the poll stops with it.
    let closed = std::rc::Rc::new(std::cell::Cell::new(false));
    glib::timeout_add_local(std::time::Duration::from_millis(300), {
        let fill = fill.clone();
        let closed = closed.clone();
        move || {
            if closed.get() {
                glib::ControlFlow::Break
            } else if crate::platform::generation() > before {
                fill(false);
                glib::ControlFlow::Break
            } else if started.elapsed() > POLL_LIMIT {
                // Never poll for good: say what is known, or that nothing is.
                fill(true);
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        }
    });
    copy.connect_clicked(|button| {
        if let Some(rows) = crate::platform::report() {
            button
                .display()
                .clipboard()
                .set_text(&crate::platform::as_text(&rows, crate::platform::distro()));
            super::toast_from(button, "Report copied");
        }
    });
    // The board's card: the serif title, the summary and rows, then Copy
    // report (quiet) and Close (the one filled button).
    let dialog = adw::Dialog::builder()
        .title("System check")
        .content_width(600)
        .content_height(640)
        .build();
    let column = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .margin_top(26)
        .margin_start(26)
        .margin_end(26)
        .build();
    column.append(&super::ui_kit::serif_title("System |check", "pair-title"));
    column.append(&holder);
    let close = button(ButtonKind::Primary, "Close", None);
    close.connect_clicked({
        let dialog = dialog.clone();
        move |_| {
            dialog.close();
        }
    });
    let foot = gtk::Box::builder()
        .spacing(12)
        .margin_top(8)
        .margin_bottom(20)
        .margin_start(26)
        .margin_end(26)
        .build();
    copy.set_hexpand(true);
    copy.set_halign(gtk::Align::Start);
    foot.append(&copy);
    foot.append(&close);
    let page = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .build();
    page.append(
        &gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&column)
            .build(),
    );
    page.append(&foot);
    dialog.set_child(Some(&page));
    dialog.connect_closed(move |_| closed.set(true));
    dialog.present(Some(parent));
}
