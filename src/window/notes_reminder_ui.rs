//! The Reminder form of a note (from the bell in the editor and the card's
//! menu): what it is about, when, how it repeats; for a meeting also its
//! length, where, and how long before to be told (twice at most). Save,
//! Remove, Snooze. The rules are in `notes_reminder`; this only asks.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use super::notes_local as local;
use super::notes_reminder::{self as rem, Kind, Reminder, Repeat};
use super::ui_kit::{self, ButtonKind};

fn now() -> i64 {
    glib::real_time() / 1_000_000
}

fn field(label: &str, widget: &impl IsA<gtk::Widget>) -> gtk::Box {
    let column = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(4)
        .build();
    column.append(&super::text(label, &["dl-section"]));
    column.append(widget);
    column
}

fn dropdown(words: &[String]) -> gtk::DropDown {
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    gtk::DropDown::from_strings(&words)
}

fn lead_choices(none_first: bool) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    if none_first {
        words.push("No second reminder".into());
    }
    words.extend(rem::LEADS.iter().map(|m| {
        let w = rem::lead_words(*m);
        let mut c = w.chars();
        c.next()
            .map(|f| f.to_uppercase().chain(c).collect())
            .unwrap_or(w)
    }));
    words
}

/// Opens the form for note `id` (titled `title`); `done` runs after a change.
pub(super) fn open(
    parent: &impl IsA<gtk::Widget>,
    id: &str,
    title: &str,
    done: impl Fn() + 'static,
) {
    let Some(window) = parent.root() else { return };
    let tz = glib::TimeZone::local();
    let clock12 = crate::desktop_env::clock_12h();
    let existing = local::read(|l| l.reminder(id));
    let start = existing.clone().unwrap_or_else(|| {
        // The next quarter hour after an hour from now.
        let t = (now() + 3600) / 900 * 900 + 900;
        Reminder::new(t)
    });
    let shown_at = existing.as_ref().map_or(start.at, |r| r.at);
    let when = glib::DateTime::from_unix_utc(shown_at)
        .and_then(|d| d.to_timezone(&tz))
        .unwrap_or_else(|_| glib::DateTime::now_local().expect("a clock"));

    // What.
    let what = gtk::Entry::builder()
        .text(if start.text.is_empty() {
            title
        } else {
            &start.text
        })
        .placeholder_text(title)
        .hexpand(true)
        .build();
    what.update_property(&[gtk::accessible::Property::Label("Remind me about")]);
    let what_label = super::text("Remind me about", &["dl-section"]);

    // The type.
    let meeting = Rc::new(Cell::new(start.kind == Kind::Meeting));
    let details = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .visible(meeting.get())
        .build();
    let when_label = super::text(
        if meeting.get() { "Meeting at" } else { "When" },
        &["dl-section"],
    );
    let kind = {
        let (what_label, when_label, details, meeting) = (
            what_label.clone(),
            when_label.clone(),
            details.clone(),
            Rc::clone(&meeting),
        );
        ui_kit::segmented(
            &["Reminder", "Meeting"],
            usize::from(meeting.get()),
            move |index| {
                meeting.set(index == 1);
                what_label.set_label(if index == 1 {
                    "Meeting about"
                } else {
                    "Remind me about"
                });
                when_label.set_label(if index == 1 { "Meeting at" } else { "When" });
                details.set_visible(index == 1);
            },
        )
    };
    kind.update_property(&[gtk::accessible::Property::Label("Type")]);
    what_label.set_label(if meeting.get() {
        "Meeting about"
    } else {
        "Remind me about"
    });

    // When: a date (calendar in a popover) and a time.
    let calendar = gtk::Calendar::new();
    calendar.select_day(&when);
    let date_button = gtk::MenuButton::builder()
        .popover(&gtk::Popover::builder().child(&calendar).build())
        .hexpand(true)
        .css_classes(["dl-btn", "dl-btn-outline"])
        .build();
    let date_words = |d: &glib::DateTime| {
        d.format("%a %-d %b %Y")
            .map(|s| s.to_string())
            .unwrap_or_default()
    };
    date_button.set_label(&date_words(&when));
    date_button.update_property(&[gtk::accessible::Property::Label("Date")]);
    {
        // Save takes the calendar's date, and its month and year arrows change
        // that too.
        let date_button = date_button.clone();
        let show = move |calendar: &gtk::Calendar| {
            date_button.set_label(&date_words(&calendar.date()));
        };
        calendar.connect_day_selected(show.clone());
        calendar.connect_next_month(show.clone());
        calendar.connect_prev_month(show.clone());
        calendar.connect_next_year(show.clone());
        calendar.connect_prev_year(show);
    }
    let (hour24, minute) = (when.hour() as u32, when.minute());
    let hour = if clock12 {
        gtk::SpinButton::with_range(1.0, 12.0, 1.0)
    } else {
        gtk::SpinButton::with_range(0.0, 23.0, 1.0)
    };
    hour.set_wrap(true);
    hour.set_value(f64::from(if clock12 {
        rem::to_12h(hour24).0
    } else {
        hour24
    }));
    hour.update_property(&[gtk::accessible::Property::Label("Hour")]);
    let mins = gtk::SpinButton::with_range(0.0, 59.0, 1.0);
    mins.set_wrap(true);
    mins.set_value(f64::from(minute));
    mins.update_property(&[gtk::accessible::Property::Label("Minute")]);
    for spin in [&hour, &mins] {
        // Two digits, like a clock.
        spin.connect_output(|spin| {
            spin.set_text(&format!("{:02}", spin.value() as i32));
            glib::Propagation::Stop
        });
    }
    let pm = gtk::DropDown::from_strings(&["AM", "PM"]);
    pm.set_selected(u32::from(rem::to_12h(hour24).1));
    pm.set_visible(clock12);
    pm.update_property(&[gtk::accessible::Property::Label("AM or PM")]);
    let time = gtk::Box::builder().spacing(6).build();
    let colon = gtk::Label::new(Some(":"));
    for widget in [
        hour.upcast_ref::<gtk::Widget>(),
        colon.upcast_ref(),
        mins.upcast_ref(),
        pm.upcast_ref(),
    ] {
        time.append(widget);
    }
    let date_row = gtk::Box::builder().spacing(8).build();
    date_row.append(&date_button);
    date_row.append(&time);

    // Repeat.
    let repeat = dropdown(&Repeat::ALL.map(|r| r.words().to_string()));
    repeat.set_selected(
        Repeat::ALL
            .iter()
            .position(|r| *r == start.repeat)
            .unwrap_or(0) as u32,
    );
    repeat.update_property(&[gtk::accessible::Property::Label("Repeat")]);

    // A meeting's extras.
    let length = dropdown(
        &rem::LENGTHS
            .iter()
            .map(|m| {
                if *m == 0 {
                    "No end time".to_string()
                } else {
                    format!("{m} min")
                }
            })
            .collect::<Vec<_>>(),
    );
    length.set_selected(
        rem::LENGTHS
            .iter()
            .position(|m| Some(*m) == start.minutes.or(Some(0)))
            .unwrap_or(0) as u32,
    );
    length.update_property(&[gtk::accessible::Property::Label("Length")]);
    let place = gtk::Entry::builder()
        .text(&start.place)
        .placeholder_text("Room, address or link")
        .build();
    place.update_property(&[gtk::accessible::Property::Label("Where or link")]);
    let first = dropdown(&lead_choices(false));
    let lead_index = |m: u32| rem::LEADS.iter().position(|l| *l == m).unwrap_or(0) as u32;
    first.set_selected(lead_index(start.lead.first().copied().unwrap_or(10)));
    first.update_property(&[gtk::accessible::Property::Label("Remind me")]);
    let second = dropdown(&lead_choices(true));
    second.set_selected(start.lead.get(1).map_or(0, |m| lead_index(*m) + 1));
    second.update_property(&[gtk::accessible::Property::Label("Also remind me")]);
    for (label, widget) in [
        ("Length", length.upcast_ref::<gtk::Widget>()),
        ("Where / link", place.upcast_ref()),
        ("Remind me", first.upcast_ref()),
        ("Also remind me", second.upcast_ref()),
    ] {
        details.append(&field(label, widget));
    }

    let error = gtk::Label::builder()
        .xalign(0.0)
        .wrap(true)
        .visible(false)
        .css_classes(["dl-error-text"])
        .accessible_role(gtk::AccessibleRole::Alert)
        .build();

    let column = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .margin_top(6)
        .margin_bottom(18)
        .margin_start(20)
        .margin_end(20)
        .build();
    column.append(&kind);
    let what_field = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(4)
        .build();
    what_field.append(&what_label);
    what_field.append(&what);
    column.append(&what_field);
    let when_field = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(4)
        .build();
    when_field.append(&when_label);
    when_field.append(&date_row);
    column.append(&when_field);
    column.append(&details);
    column.append(&field("Repeat", &repeat));
    column.append(&error);

    let done = Rc::new(done);
    let dialog = adw::Dialog::builder()
        .title("Reminder")
        .content_width(420)
        .build();
    let id = id.to_string();

    let collect: Rc<dyn Fn() -> Reminder> = {
        let (hour, mins, pm, calendar, what, place) = (
            hour.clone(),
            mins.clone(),
            pm.clone(),
            calendar.clone(),
            what.clone(),
            place.clone(),
        );
        let (repeat, length, first, second, meeting) = (
            repeat.clone(),
            length.clone(),
            first.clone(),
            second.clone(),
            Rc::clone(&meeting),
        );
        let (title, tz, old) = (title.to_string(), tz.clone(), existing.clone());
        Rc::new(move || {
            let date = calendar.date();
            let h = hour.value() as u32;
            let h24 = if clock12 {
                rem::from_12h(h, pm.selected() == 1)
            } else {
                h
            };
            let at = glib::DateTime::new(
                &tz,
                date.year(),
                date.month(),
                date.day_of_month(),
                h24 as i32,
                mins.value() as i32,
                0.0,
            )
            .map(|d| d.to_unix())
            .unwrap_or(0);
            let mut r = Reminder::new(at);
            let said = what.text().trim().to_string();
            r.text = if said == title { String::new() } else { said };
            r.repeat = Repeat::ALL[repeat.selected() as usize % Repeat::ALL.len()];
            if meeting.get() {
                r.kind = Kind::Meeting;
                r.minutes = Some(rem::LENGTHS[length.selected() as usize % rem::LENGTHS.len()])
                    .filter(|m| *m > 0);
                r.place = place.text().trim().to_string();
                r.lead
                    .push(rem::LEADS[first.selected() as usize % rem::LEADS.len()]);
                if second.selected() > 0 {
                    r.lead
                        .push(rem::LEADS[(second.selected() as usize - 1) % rem::LEADS.len()]);
                }
            }
            r.keep_told(old.as_ref(), now());
            r
        })
    };

    let save = ui_kit::button(ButtonKind::Primary, "Save", None);
    save.set_hexpand(true);
    {
        let (collect, error, dialog, id, done) = (
            Rc::clone(&collect),
            error.clone(),
            dialog.clone(),
            id.clone(),
            Rc::clone(&done),
        );
        save.connect_clicked(move |_| {
            let r = collect();
            if let Some(problem) = rem::problem(&r, now()) {
                error.set_label(problem);
                error.set_visible(true);
                return;
            }
            local::change(|l| l.set_reminder(&id, Some(r)));
            dialog.close();
            done();
        });
    }
    let buttons = gtk::Box::builder().spacing(8).build();
    buttons.append(&save);
    if existing.is_some() {
        let remove = ui_kit::button(ButtonKind::Text, "Remove", None);
        remove.add_css_class("destructive-action");
        let (dialog, id, done) = (dialog.clone(), id.clone(), Rc::clone(&done));
        remove.connect_clicked(move |_| {
            local::change(|l| l.set_reminder(&id, None));
            dialog.close();
            done();
        });
        buttons.append(&remove);
    }
    column.append(&buttons);
    if existing.is_some() {
        let row = gtk::Box::builder().spacing(8).build();
        row.append(&super::text("Snooze", &["dl-secondary"]));
        let tz2 = tz.clone();
        for (label, minutes) in [("5 min", 5), ("1 hour", 60), ("Tomorrow", 0)] {
            let b = ui_kit::button(ButtonKind::Tonal, label, None);
            let (dialog, id, done, tz) =
                (dialog.clone(), id.clone(), Rc::clone(&done), tz2.clone());
            b.connect_clicked(move |_| {
                let t = now();
                local::change(|l| {
                    l.with_reminder(&id, |r| {
                        if minutes == 0 {
                            r.snooze = rem::tomorrow_morning(t, &tz);
                        } else {
                            rem::snooze(r, t, minutes);
                        }
                    })
                });
                dialog.close();
                done();
            });
            row.append(&b);
        }
        column.append(&row);
    }
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        // Never taller than the window leaves room for: it scrolls instead.
        .max_content_height((window.upcast_ref::<gtk::Widget>().height() - 120).clamp(200, 640))
        .child(&column)
        .build();
    dialog.set_child(Some(&scroll));
    let _ = RefCell::new(());
    dialog.present(Some(&window));
    what.grab_focus();
}
