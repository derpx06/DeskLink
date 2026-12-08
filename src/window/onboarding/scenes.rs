//! The first run's pages and drawn scenes: the glance page, word boxes, and
//! the cards the tour's pictures (`draw`) are put in.
//!
//! Sibling edges: `steps` (the tour's words).

use super::*;

/// The welcome page's own buttons and page dots.
pub(super) struct Welcome {
    pub page: gtk::Box,
    /// "Pair a phone" (the one filled button) and "Take the tour".
    pub pair: gtk::Button,
    pub tour: gtk::Button,
    /// Welcome, the tour, "Set up this computer".
    pub dots: [gtk::Button; 3],
}

/// The welcome (the board's "2 Welcome"): the mark, the serif line, one
/// sentence and two buttons on the start side, floating device art on the
/// other (hidden when the window is narrow), and three page dots.
pub(super) fn glance_page(narrow: &dyn Fn(&gtk::Widget, &str, glib::Value)) -> Welcome {
    let words = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(16)
        .valign(gtk::Align::Center)
        .vexpand(true)
        .width_request(240)
        .build();
    let brand = gtk::Box::builder().spacing(12).build();
    brand.append(
        &gtk::Image::builder()
            .icon_name("desklink-mark")
            .pixel_size(46)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build(),
    );
    let version = format!("DESKLINK · {}", env!("CARGO_PKG_VERSION"));
    let kicker = label(&version, &["dl-mono", "ob-kicker"]);
    kicker.set_valign(gtk::Align::Center);
    kicker.set_wrap(false);
    brand.append(&kicker);
    words.append(&brand);
    // Two lines as the board has them, whatever the column's width: the comma
    // ends the first, the italic accent phrase is the second.
    let heading =
        crate::window::ui_kit::serif_title(&GLANCE_TITLE.replace(", ", ",\n|"), "ob-hero");
    heading.set_accessible_role(gtk::AccessibleRole::Heading);
    heading.update_property(&[gtk::accessible::Property::Level(1)]);
    words.append(&heading);
    let body = label(GLANCE_BODY, &["ob-body"]);
    body.set_max_width_chars(36);
    words.append(&body);
    words.append(&gtk::Box::builder().vexpand(true).build());

    let pair = button(ButtonKind::Primary, GLANCE_PAIR, None);
    let tour = button(ButtonKind::Tonal, GLANCE_START, None);
    for b in [&pair, &tour] {
        b.add_css_class("ob-big");
    }
    // "Take the tour →": the arrow is a small mono mark, as on the board.
    let arrow = gtk::Box::builder()
        .spacing(8)
        .halign(gtk::Align::Center)
        .build();
    arrow.append(&gtk::Label::new(Some(GLANCE_START)));
    arrow.append(&label("→", &["dl-mono", "ob-arrow"]));
    tour.set_child(Some(&arrow));
    tour.update_property(&[gtk::accessible::Property::Label(GLANCE_START)]);
    let buttons = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(10)
        .build();
    buttons.append(&pair);
    buttons.append(&tour);
    words.append(&buttons);

    let dots_row = gtk::Box::builder()
        .spacing(6)
        .margin_top(6)
        .accessible_role(gtk::AccessibleRole::Group)
        .build();
    let dots: [gtk::Button; 3] =
        [("Welcome", true), ("The tour", false), ("Set up", false)].map(|(name, on)| {
            let mark = gtk::Box::builder()
                .valign(gtk::Align::Center)
                .css_classes(if on {
                    vec!["ob-dot", "on"]
                } else {
                    vec!["ob-dot"]
                })
                .build();
            let dot = gtk::Button::builder()
                .child(&mark)
                .tooltip_text(name)
                .css_classes(["ob-dot-button"])
                .build();
            dot.update_property(&[gtk::accessible::Property::Label(&format!("Go to: {name}"))]);
            dots_row.append(&dot);
            dot
        });
    words.append(&dots_row);

    let page = gtk::Box::builder()
        .spacing(32)
        .valign(gtk::Align::Center)
        .vexpand(true)
        .build();
    words.set_size_request(340, -1);
    page.append(
        &adw::Clamp::builder()
            .maximum_size(440)
            .child(&words)
            .build(),
    );
    let art = welcome_art();
    page.append(&art);
    narrow(
        page.upcast_ref(),
        "orientation",
        gtk::Orientation::Vertical.to_value(),
    );
    narrow(art.upcast_ref(), "visible", false.to_value());
    Welcome {
        page,
        pair,
        tour,
        dots,
    }
}

/// The two floating cards of the welcome: a window on a computer and the
/// phone beside it, built from the tokens (the board's art, still).
fn welcome_art() -> gtk::Overlay {
    let canvas = gtk::Box::builder()
        .width_request(380)
        .height_request(440)
        .hexpand(true)
        .build();
    let overlay = gtk::Overlay::builder()
        .child(&canvas)
        .hexpand(true)
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    let block = |height: i32, classes: &[&str]| {
        gtk::Box::builder()
            .height_request(height)
            .css_classes(classes.to_vec())
            .build()
    };
    let chips = |height: i32| {
        let row = gtk::Box::builder().spacing(6).homogeneous(true).build();
        row.append(&block(height, &["ob-art-chip"]));
        row.append(&block(height, &["ob-art-chip"]));
        row
    };
    // The computer's window.
    let laptop = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(10)
        .halign(gtk::Align::Start)
        .valign(gtk::Align::Start)
        .margin_top(80)
        .margin_start(8)
        .width_request(300)
        .height_request(190)
        .css_classes(["ob-art-card"])
        .build();
    let bar = block(8, &["ob-art-bar"]);
    bar.set_halign(gtk::Align::Start);
    bar.set_width_request(70);
    laptop.append(&bar);
    laptop.append(&block(110, &["ob-art-hero"]));
    laptop.append(&chips(22));
    overlay.add_overlay(&laptop);
    // The phone.
    let phone = gtk::Box::builder()
        .halign(gtk::Align::End)
        .valign(gtk::Align::Start)
        .margin_top(190)
        .margin_end(8)
        .width_request(150)
        .height_request(300)
        .css_classes(["ob-art-phone"])
        .build();
    let screen = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(10)
        .hexpand(true)
        .vexpand(true)
        .css_classes(["ob-art-screen"])
        .build();
    let name = crate::window::ui_kit::serif_title("Your |phone", "ob-art-name");
    screen.append(&name);
    screen.append(&block(62, &["ob-art-hero"]));
    screen.append(&chips(38));
    phone.append(&screen);
    overlay.add_overlay(&phone);
    overlay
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
    // One picture width and one text column on every page (the words used
    // to decide it, so the card changed size from step to step). The look
    // step's choices need their own width, so only the others share half.
    let uniform = words_max <= 440;
    let layout = gtk::Box::builder()
        .spacing(56)
        .homogeneous(uniform)
        .valign(gtk::Align::Center)
        .build();
    layout.append(stage);
    layout.append(
        &adw::Clamp::builder()
            .maximum_size(words_max)
            .halign(if uniform {
                gtk::Align::Start
            } else {
                gtk::Align::Fill
            })
            .child(words)
            .build(),
    );
    let widget = layout.upcast_ref::<gtk::Widget>();
    if uniform {
        // Stacked: each takes the height it needs.
        narrow(widget, "homogeneous", false.to_value());
    }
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
        // Capped like the body: uncapped, a wrapping label's natural width is its whole sentence, which on a wider font made this page's
        // column (and so the picture's card) wider than every other page's.
        let text = label(note, &["dl-secondary", "ob-note-line"]);
        text.set_max_width_chars(46);
        line.append(&text);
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
