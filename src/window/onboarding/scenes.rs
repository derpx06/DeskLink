//! The first run's pages and drawn scenes: the glance page, word boxes, and
//! the cards the tour's pictures (`draw`) are put in.
//!
//! Sibling edges: `steps` (the tour's words).

use super::*;

/// The glance: the welcome. The big picture (`stage`) beside what DeskLink
/// does in three lines, and the three steps to start as numbered chips in a
/// strip under them (one column, the picture on top, when narrow).
pub(super) fn glance_page(
    narrow: &dyn Fn(&gtk::Widget, &str, glib::Value),
    stage: &gtk::Widget,
) -> gtk::Box {
    let words = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .valign(gtk::Align::Center)
        .build();
    words.append(&label(GLANCE_KICKER, &["ob-kicker"]));
    let heading = crate::window::ui_kit::serif_title(GLANCE_TITLE, "ob-title");
    heading.set_accessible_role(gtk::AccessibleRole::Heading);
    heading.update_property(&[gtk::accessible::Property::Level(1)]);
    words.append(&heading);
    let lines = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(14)
        .margin_top(12)
        .build();
    for (icon, line) in GLANCE_LINES {
        let row = gtk::Box::builder().spacing(14).build();
        let square = icon_square(icon, Tone::Accent);
        square.set_valign(gtk::Align::Center);
        row.append(&square);
        let words = label(line, &["ob-body", "ob-glance-line"]);
        words.set_valign(gtk::Align::Center);
        // Wraps at a comfortable measure, not at the narrowest.
        words.set_width_chars(28);
        words.set_max_width_chars(40);
        row.append(&words);
        lines.append(&row);
    }
    words.append(&lines);

    let strip = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .css_classes(["ob-strip"])
        .build();
    let title = label(GLANCE_STEPS_TITLE, &["ob-steps-title"]);
    title.set_accessible_role(gtk::AccessibleRole::Heading);
    title.update_property(&[gtk::accessible::Property::Level(2)]);
    strip.append(&title);
    let list = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .homogeneous(true)
        .min_children_per_line(1)
        .max_children_per_line(3)
        .row_spacing(10)
        .column_spacing(10)
        .accessible_role(gtk::AccessibleRole::List)
        .build();
    for (index, step) in GLANCE_STEPS.iter().enumerate() {
        let chip = gtk::Box::builder()
            .spacing(12)
            .css_classes(["ob-step-chip"])
            .build();
        let number = gtk::Label::builder()
            .label((index + 1).to_string())
            .valign(gtk::Align::Center)
            .css_classes(["ob-step-num"])
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build();
        chip.append(&number);
        let words = label(step, &["ob-step"]);
        words.set_valign(gtk::Align::Center);
        words.set_hexpand(true);
        words.set_width_chars(14);
        chip.append(&words);
        let item = gtk::FlowBoxChild::builder()
            .focusable(false)
            .child(&chip)
            .accessible_role(gtk::AccessibleRole::ListItem)
            .build();
        item.update_property(&[gtk::accessible::Property::Label(&format!(
            "Step {}: {step}",
            index + 1
        ))]);
        list.append(&item);
    }
    strip.append(&list);
    let footer = label(GLANCE_FOOTER, &["ob-body", "ob-glance-footer"]);
    strip.append(&footer);

    let page = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(28)
        .valign(gtk::Align::Center)
        .vexpand(true)
        .build();
    page.append(&page_layout(narrow, stage, &words));
    page.append(&strip);
    page
}

/// The picture and the words side by side, centred together (the picture
/// first, so it is on the start side); stacked, picture on top, when narrow.
pub(super) fn page_layout(
    narrow: &dyn Fn(&gtk::Widget, &str, glib::Value),
    stage: &gtk::Widget,
    words: &gtk::Box,
) -> gtk::Box {
    page_layout_in(narrow, stage, words, 440)
}

/// [`page_layout`] with words up to `words_max` px wide (the look step's
/// choices need three cards across).
pub(super) fn page_layout_in(
    narrow: &dyn Fn(&gtk::Widget, &str, glib::Value),
    stage: &gtk::Widget,
    words: &gtk::Box,
    words_max: i32,
) -> gtk::Box {
    words.set_valign(gtk::Align::Center);
    let layout = gtk::Box::builder()
        .spacing(56)
        .valign(gtk::Align::Center)
        .build();
    layout.append(stage);
    layout.append(
        &adw::Clamp::builder()
            .maximum_size(words_max)
            .child(words)
            .build(),
    );
    let widget = layout.upcast_ref::<gtk::Widget>();
    narrow(widget, "orientation", gtk::Orientation::Vertical.to_value());
    narrow(widget, "spacing", 24.to_value());
    layout
}

/// The card a page's picture sits in: at most 640 px wide, taking the width
/// the words leave. Its drawing is put in by `Onboarding::draw_scene`.
pub(super) fn stage_card() -> (gtk::Widget, gtk::Box) {
    let card = gtk::Box::builder()
        .valign(gtk::Align::Center)
        .css_classes(["ob-stage"])
        .build();
    // The pictures are decoration; the card is not announced.
    card.set_accessible_role(gtk::AccessibleRole::Presentation);
    let outer = adw::Clamp::builder()
        .maximum_size(640)
        .tightening_threshold(640)
        .hexpand(true)
        .valign(gtk::Align::Center)
        .child(&card)
        .build();
    (outer.upcast(), card)
}

/// The kicker, the title (a level 1 heading) and the body of a page.
pub(super) fn words_box(kicker: &str, title: &str, body: &str) -> gtk::Box {
    let words = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .build();
    words.append(&label(kicker, &["ob-kicker"]));
    let heading = crate::window::ui_kit::serif_title(title, "ob-title");
    heading.set_accessible_role(gtk::AccessibleRole::Heading);
    heading.update_property(&[gtk::accessible::Property::Level(1)]);
    words.append(&heading);
    let body = label(body, &["ob-body"]);
    body.set_max_width_chars(46);
    words.append(&body);
    words
}

/// A page of desktop-only words: the kicker, the title, the body and, if it
/// has one, a quiet note with an info mark beside it.
pub(super) fn desk_words(page: &DeskPage) -> gtk::Box {
    let words = words_box(page.kicker, page.title, page.body);
    if let Some(note) = page.note {
        let line = gtk::Box::builder().spacing(8).margin_top(10).build();
        // A mark beside the sentence: the sentence is the content.
        let mark = crate::window::ui_kit::icon("desklink-info-symbolic", 16);
        mark.set_accessible_role(gtk::AccessibleRole::Presentation);
        mark.set_valign(gtk::Align::Start);
        mark.add_css_class("ob-note-mark");
        line.append(&mark);
        line.append(&label(note, &["dl-secondary", "ob-note-line"]));
        words.append(&line);
    }
    words
}

/// The "Try it" card: each shortcut as its key caps and what it does.
pub(super) fn keys_list() -> gtk::Box {
    let list = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(18)
        .valign(gtk::Align::Center)
        .halign(gtk::Align::Center)
        .margin_top(36)
        .margin_bottom(36)
        .margin_start(28)
        .margin_end(28)
        .accessible_role(gtk::AccessibleRole::List)
        .build();
    for (keys, what) in DESKTOP_KEYS {
        let row = gtk::Box::builder()
            .spacing(14)
            .accessible_role(gtk::AccessibleRole::ListItem)
            .build();
        let caps = gtk::Box::builder()
            .spacing(6)
            .valign(gtk::Align::Center)
            .width_request(92)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build();
        caps.set_direction(gtk::TextDirection::Ltr);
        for key in keys {
            caps.append(
                &gtk::Label::builder()
                    .label(*key)
                    .css_classes(["ob-keycap"])
                    .accessible_role(gtk::AccessibleRole::Presentation)
                    .build(),
            );
        }
        row.append(&caps);
        let words = label(what, &["ob-body", "ob-key-words"]);
        words.set_valign(gtk::Align::Center);
        row.append(&words);
        row.update_property(&[gtk::accessible::Property::Label(&format!(
            "{what}: {}",
            keys.join(" ")
        ))]);
        list.append(&row);
    }
    list
}

/// "Choose your look": the live preview (in `stage`) beside the words and the
/// Settings' own Style, Theme and Accent choices, which apply as they are
/// chosen and are kept exactly as in Settings.
pub(super) fn look_page(
    narrow: &dyn Fn(&gtk::Widget, &str, glib::Value),
    stage: &gtk::Widget,
) -> gtk::Box {
    use crate::window::prefs::{accent_row, appearance_row};
    let words = words_box(LOOK_KICKER, LOOK_TITLE, LOOK_BODY);
    let choices = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["dl-row-group", "ob-look"])
        .margin_top(12)
        .build();
    choices.append(&appearance_row());
    choices.append(&accent_row());
    words.append(&choices);
    page_layout_in(narrow, stage, &words, 540)
}

/// "You're all set": the picture beside the words, the three next steps as
/// buttons (Pair a phone, Open Settings, Take a look around) and a quiet note.
pub(super) fn all_set_page(
    narrow: &dyn Fn(&gtk::Widget, &str, glib::Value),
    stage: &gtk::Widget,
) -> (gtk::Box, [gtk::Button; 3]) {
    let words = words_box(ALL_SET_KICKER, ALL_SET_TITLE, ALL_SET_BODY);
    let pair = button(ButtonKind::Primary, ALL_SET_PAIR, None);
    let settings = button(ButtonKind::Tonal, ALL_SET_SETTINGS, None);
    let around = button(ButtonKind::Text, ALL_SET_AROUND, None);
    let row = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .margin_top(14)
        .halign(gtk::Align::Start)
        .build();
    for b in [&pair, &settings, &around] {
        row.append(b);
    }
    words.append(&row);
    let replay = label(ALL_SET_REPLAY, &["dl-secondary", "ob-note-line"]);
    replay.set_margin_top(10);
    words.append(&replay);
    (page_layout(narrow, stage, &words), [pair, settings, around])
}

/// A feature page: [`page_layout`], taking the height there is so the
/// picture and the words are centred together.
pub(super) fn tour_layout(
    narrow: &dyn Fn(&gtk::Widget, &str, glib::Value),
    stage: &gtk::Widget,
    words: &gtk::Box,
) -> gtk::Box {
    let layout = page_layout(narrow, stage, words);
    layout.set_vexpand(true);
    layout
}
