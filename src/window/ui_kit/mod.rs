//! The DeskLink UI kit: the components of `docs/UI-REDESIGN.md` 2.8 as small
//! GTK builders, styled by `src/ui-kit.css` and the `dl_*` tokens in
//! [`tokens`]. The phone has the same set as composables.
//!
//! Nothing here changes behaviour: a builder returns a widget with the right
//! classes, accessible name and size, and the caller connects it. The
//! redesign waves (D2 to D8) use these instead of ad hoc CSS classes.
//!
//! - Colours are tokens, never hex; sizes are the scale in `ui-kit.css`.
//! - Desk hit targets are 40 px (`UI-REDESIGN.md` 2.4): [`MIN_HIT`]. A chip
//!   is a 32 px face on a 40 px hit box.
//! - Icons are `desklink-<name>-symbolic` (Material Symbols Rounded, the
//!   phone's `sym_<name>` set); [`icons`] lists them.
//! - The older classes (`round-action`, `soft-button`, ...) keep working
//!   until the last screen wave moves its users over; `.dl-card` becomes the
//!   kit's card then (today the kit's is `.dl-card.dl-card-new`).

// The waves that use the kit land after it.
#![allow(dead_code)]

pub(crate) mod accent;
pub(crate) mod banner;
pub(crate) mod device_art;
pub(crate) mod empty_scenes;
pub(crate) mod file_row;
pub(crate) mod grid;
pub(crate) mod icons;
pub(crate) mod illustration;
pub(crate) mod masonry;
pub(crate) mod page_frame;
pub(crate) mod search;
mod sheet;
pub(crate) mod split;
pub(crate) mod tokens;

#[cfg(debug_assertions)]
pub(crate) use sheet::{present_empties, present_sheet};

use adw::prelude::*;
use gtk::glib;

/// The spacing scale (px, 4-pt grid).
pub(crate) const SPACING: [i32; 7] = [4, 8, 12, 16, 24, 32, 48];

/// Smallest height and width of anything clickable on the desk.
pub(crate) const MIN_HIT: i32 = 40;

/// The radii of the shape scale (px): controls, rows and tiles, panels; 3 is
/// a progress bar, 999 a stadium.
pub(crate) const RADII: [i32; 6] = [3, 8, 12, 16, 24, 999];

/// The shape scale of the computer app (px): controls 8, rows and tiles 12,
/// cards and groups 16, the hero and panels 24.
pub(crate) const RADII_V2: [i32; 4] = [8, 12, 16, 24];

/// The type scale (px at a 14 px window font; stylesheets write it in `em`
/// of the window font, so 13 px is `0.93em`). The table is at the top of
/// `ui-kit.css`.
pub(crate) const FONT_PX: [f64; 8] = [11.2, 12.0, 13.0, 14.0, 20.0, 28.0, 44.0, 56.0];

/// Sizes outside the scale where a canvas element needs an exact one, in
/// `em`: the rail's 14 px count badge and the Home hero title (68 px).
pub(crate) const FONT_EXCEPTIONS_EM: [f64; 2] = [0.7, 4.857];

/// The font weights (Geist is bundled in these three).
pub(crate) const WEIGHTS: [i32; 3] = [400, 500, 600];

/// The window font size `em` sizes are measured against, px.
pub(crate) const BASE_FONT_PX: f64 = 14.0;

/// Which button (`UI-REDESIGN.md` 2.8.1 to 2.8.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ButtonKind {
    /// Filled accent. At most one per screen or dialog.
    Primary,
    /// Accent container fill.
    Tonal,
    /// Outlined, accent text.
    Outline,
    /// No box: accent text.
    Text,
    /// Error container fill ("Unpair…", "Delete").
    Danger,
    /// The solid red confirm button of a destructive dialog.
    DangerSolid,
}

impl ButtonKind {
    pub(crate) fn classes(self) -> &'static [&'static str] {
        match self {
            Self::Primary => &["dl-btn", "dl-btn-primary"],
            Self::Tonal => &["dl-btn", "dl-btn-tonal"],
            Self::Outline => &["dl-btn", "dl-btn-outline"],
            Self::Text => &["dl-btn", "dl-btn-text"],
            Self::Danger => &["dl-btn", "dl-btn-danger"],
            Self::DangerSolid => &["dl-btn", "dl-btn-danger", "solid"],
        }
    }
}

pub(crate) use crate::present::Status;

/// The 6 px coral dot: another device is using this right now.
pub(crate) fn presence_dot(accessible: &str) -> gtk::Box {
    let dot = gtk::Box::builder()
        .valign(gtk::Align::Center)
        .css_classes(["dot", "coral"])
        .accessible_role(gtk::AccessibleRole::Img)
        .tooltip_text(accessible)
        .build();
    dot.update_property(&[gtk::accessible::Property::Label(accessible)]);
    dot
}

/// How a tile looks (`UI-REDESIGN.md` 2.8.7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TileKind {
    Normal,
    /// The one filled tile of a screen.
    Primary,
    /// A toggle that is on.
    On,
}

impl TileKind {
    pub(crate) fn classes(self) -> &'static [&'static str] {
        match self {
            Self::Normal => &["dl-tile"],
            Self::Primary => &["dl-tile", "primary"],
            Self::On => &["dl-tile", "on"],
        }
    }
}

/// The colour of an icon square.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tone {
    Neutral,
    Accent,
    Success,
    Warn,
    Error,
    Live,
}

impl Tone {
    pub(crate) fn classes(self) -> &'static [&'static str] {
        match self {
            Self::Neutral => &["dl-icon-square"],
            Self::Accent => &["dl-icon-square", "accent"],
            Self::Success => &["dl-icon-square", "success"],
            Self::Warn => &["dl-icon-square", "warn"],
            Self::Error => &["dl-icon-square", "error"],
            Self::Live => &["dl-icon-square", "live"],
        }
    }
}

/// The classes of a pill: the base and the state.
pub(crate) fn pill_classes(status: Status) -> [&'static str; 2] {
    ["dl-pill", status.class()]
}

/// "42%": the text beside a progress bar (always determinate, always with
/// the number). Clamped to 0 to 100.
pub(crate) fn percent_text(fraction: f64) -> String {
    format!("{}%", (fraction.clamp(0.0, 1.0) * 100.0).round() as u32)
}

fn label_property(widget: &impl IsA<gtk::Accessible>, label: &str) {
    widget.update_property(&[gtk::accessible::Property::Label(label)]);
}

pub(crate) fn icon(name: &str, size: i32) -> gtk::Image {
    gtk::Image::builder()
        .icon_name(name)
        .pixel_size(size)
        .css_classes(["dl-glyph"])
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build()
}

/// A button of one kind, with an optional 20 px icon before the label.
pub(crate) fn button(kind: ButtonKind, label: &str, icon_name: Option<&str>) -> gtk::Button {
    let button = gtk::Button::builder().css_classes(kind.classes()).build();
    match icon_name {
        None => button.set_label(label),
        Some(name) => {
            let content = gtk::Box::builder()
                .spacing(8)
                .halign(gtk::Align::Center)
                .css_classes(["dl-btn-content"])
                .build();
            content.append(&icon(name, 20));
            content.append(&gtk::Label::new(Some(label)));
            button.set_child(Some(&content));
            label_property(&button, label);
        }
    }
    button
}

/// A round, flat 40 px icon button. Icon-only, so the tooltip is also its
/// accessible name.
pub(crate) fn icon_button(icon_name: &str, tooltip: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .icon_name(icon_name)
        .tooltip_text(tooltip)
        .css_classes(["dl-icon-btn"])
        .build();
    label_property(&button, tooltip);
    button
}

/// A filter chip (a toggle). Group several with `set_group` for a single choice.
pub(crate) fn chip(label: &str, icon_name: Option<&str>, selected: bool) -> gtk::ToggleButton {
    let face = gtk::Box::builder()
        .spacing(6)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .css_classes(["dl-chip-face"])
        .build();
    if let Some(name) = icon_name {
        face.append(&icon(name, 18));
    }
    // A tag comes from the phone and can be any length: cut it, whole text in the tooltip.
    let text = gtk::Label::builder()
        .label(label)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        // Its own width, so a row of chips scrolls sideways rather than
        // squeezing every word to "..." (only a very long tag is cut).
        .width_chars(label.chars().count().min(24) as i32)
        .max_width_chars(24)
        .tooltip_text(label)
        .build();
    face.append(&text);
    let chip = gtk::ToggleButton::builder()
        .css_classes(["dl-chip"])
        .child(&face)
        .active(selected)
        .build();
    label_property(&chip, label);
    chip
}

/// The status dot: a disc, ring, triangle, diamond or square by state.
/// Decoration: the word beside it carries the meaning.
pub(crate) fn status_dot(status: Status) -> gtk::Widget {
    if status == Status::Err {
        return gtk::Image::builder()
            .icon_name("desklink-warning-symbolic")
            .pixel_size(12)
            .css_classes(["dl-dot", "err"])
            .valign(gtk::Align::Center)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build()
            .upcast();
    }
    gtk::Box::builder()
        .css_classes(["dl-dot", status.class()])
        .valign(gtk::Align::Center)
        .halign(gtk::Align::Center)
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build()
        .upcast()
}

/// The status pill: dot and word. It is a polite live region, so a screen
/// reader says the new word when it changes ([`update_pill`]).
pub(crate) fn status_pill(status: Status, text: &str) -> gtk::Box {
    let pill = gtk::Box::builder()
        .spacing(8)
        .halign(gtk::Align::Start)
        .valign(gtk::Align::Center)
        .css_classes(pill_classes(status))
        .accessible_role(gtk::AccessibleRole::Status)
        .build();
    pill.append(&status_dot(status));
    pill.append(&gtk::Label::new(Some(text)));
    label_property(&pill, text);
    pill
}

/// Changes a pill made by [`status_pill`].
pub(crate) fn update_pill(pill: &gtk::Box, status: Status, text: &str) {
    for known in Status::ALL {
        pill.remove_css_class(known.class());
    }
    pill.add_css_class(status.class());
    if let Some(dot) = pill.first_child() {
        pill.remove(&dot);
    }
    pill.prepend(&status_dot(status));
    if let Some(label) = pill.last_child().and_downcast::<gtk::Label>() {
        label.set_text(text);
    }
    label_property(pill, text);
}

/// A segmented control: one choice of a few, as a tab list. `on_change` gets
/// the index when the choice changes (not for the initial one).
pub(crate) fn segmented(
    labels: &[&str],
    selected: usize,
    on_change: impl Fn(usize) + 'static,
) -> gtk::Box {
    let track = gtk::Box::builder()
        .spacing(4)
        .homogeneous(true)
        .css_classes(["dl-segmented"])
        .accessible_role(gtk::AccessibleRole::TabList)
        .build();
    let on_change = std::rc::Rc::new(on_change);
    let mut first: Option<gtk::ToggleButton> = None;
    for (index, label) in labels.iter().enumerate() {
        let segment = gtk::ToggleButton::builder()
            .label(*label)
            .css_classes(["dl-segment"])
            .accessible_role(gtk::AccessibleRole::Tab)
            .build();
        // A long word ends in an ellipsis rather than widening the page.
        if let Some(words) = segment.child().and_downcast::<gtk::Label>() {
            words.set_ellipsize(gtk::pango::EllipsizeMode::End);
        }
        match &first {
            Some(first) => segment.set_group(Some(first)),
            None => first = Some(segment.clone()),
        }
        segment.set_active(index == selected);
        segment.update_state(&[gtk::accessible::State::Selected(Some(index == selected))]);
        let on_change = on_change.clone();
        segment.connect_toggled(move |segment| {
            segment.update_state(&[gtk::accessible::State::Selected(Some(segment.is_active()))]);
            if segment.is_active() {
                on_change(index);
            }
        });
        track.append(&segment);
    }
    track
}

/// One segment of an icon-only segmented switch: a toggle with a tooltip and
/// an accessible name (group the segments with `set_group`).
pub(crate) fn segment_icon(icon_name: &str, name: &str) -> gtk::ToggleButton {
    let segment = gtk::ToggleButton::builder()
        .icon_name(icon_name)
        .tooltip_text(name)
        .css_classes(["dl-segment", "dl-segment-icon"])
        .build();
    label_property(&segment, name);
    segment
}

/// A quick-action tile: icon, title, one line of hint (the reason, when the
/// tile is insensitive).
pub(crate) fn tile(
    icon_name: &str,
    title: &str,
    hint: Option<&str>,
    kind: TileKind,
) -> gtk::Button {
    let words = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .valign(gtk::Align::Center)
        .hexpand(true)
        .build();
    words.append(
        &gtk::Label::builder()
            .label(title)
            .xalign(0.0)
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .lines(2)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes(["dl-tile-title"])
            .build(),
    );
    if let Some(hint) = hint {
        words.append(
            &gtk::Label::builder()
                .label(hint)
                .xalign(0.0)
                .wrap(true)
                .wrap_mode(gtk::pango::WrapMode::WordChar)
                .lines(2)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .css_classes(["dl-tile-hint"])
                .build(),
        );
    }
    let content = gtk::Box::builder().spacing(12).build();
    content.append(
        &gtk::Image::builder()
            .icon_name(icon_name)
            .valign(gtk::Align::Center)
            .css_classes(["dl-tile-icon"])
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build(),
    );
    content.append(&words);
    let tile = gtk::Button::builder()
        .css_classes(kind.classes())
        .child(&content)
        .build();
    label_property(&tile, title);
    if let Some(hint) = hint {
        tile.update_property(&[gtk::accessible::Property::Description(hint)]);
    }
    tile
}

/// The class that gives a feature's icon its own colour, the same wherever
/// it is shown and the same as on the phone (`IconHues`); grey for the rest.
pub(crate) fn hue(icon_name: &str) -> &'static str {
    let name = icon_name
        .trim_start_matches("desklink-")
        .trim_end_matches("-symbolic");
    match name {
        "content-paste"
        | "device-desktop"
        | "desktop-windows"
        | "device-phone"
        | "person"
        | "mobile-screen-share"
        | "devices"
        | "wifi"
        | "palette" => "hue-blue",
        "upload-file" | "link" | "share" | "globe" | "mouse" | "input-mouse"
        | "qr-code-scanner" | "download" => "hue-teal",
        "edit-note" | "notifications" | "coffee" | "keep" | "description" => "hue-amber",
        "folder" | "terminal" | "music-note" | "directory-sync" | "keyboard" => "hue-violet",
        "lock-open" | "fingerprint" | "photo-camera" | "photo-library" | "image" => "hue-sky",
        "ring-volume" | "notifications-active" | "vibration" => "hue-rose",
        "lock" | "call" => "hue-green",
        "volume-up" | "mic" => "hue-orange",
        _ => "hue-grey",
    }
}

/// A 40 px rounded square with a 24 px glyph, for list rows and banners; in
/// the feature's own colour ([`hue`]) unless the tone already says something.
pub(crate) fn icon_square(icon_name: &str, tone: Tone) -> gtk::CenterBox {
    let square = gtk::CenterBox::builder()
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .css_classes(tone.classes())
        .center_widget(&icon(icon_name, 24))
        .build();
    if matches!(tone, Tone::Neutral) {
        square.add_css_class(hue(icon_name));
    }
    square
}

/// A list row: icon square, title (wraps), up to three lines of secondary
/// text. Put the trailing widget (chevron, switch, value, button) with
/// `add_suffix`.
pub(crate) fn list_row(
    icon_name: &str,
    tone: Tone,
    title: &str,
    subtitle: Option<&str>,
) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(glib::markup_escape_text(title))
        .css_classes(["dl-row"])
        .build();
    if let Some(subtitle) = subtitle {
        row.set_subtitle(&glib::markup_escape_text(subtitle));
        row.set_subtitle_lines(3);
    }
    row.add_prefix(&icon_square(icon_name, tone));
    row
}

/// Rows in one card, with hairline dividers between them.
pub(crate) fn row_group(rows: &[adw::ActionRow]) -> gtk::ListBox {
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["dl-row-group"])
        .build();
    for row in rows {
        list.append(row);
    }
    list
}

/// A card: a vertical box on `surface`, with an optional title.
pub(crate) fn card(title: Option<&str>) -> gtk::Box {
    let card = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .css_classes(["dl-card", "dl-card-new"])
        .build();
    if let Some(title) = title {
        card.append(
            &gtk::Label::builder()
                .label(title)
                .xalign(0.0)
                .wrap(true)
                .css_classes(["dl-card-title"])
                .accessible_role(gtk::AccessibleRole::Heading)
                .build(),
        );
    }
    card
}

/// The header of a page or a dialog: a title (a level 1 heading) and, at the
/// end, the page's actions (icon buttons, at most one filled button).
pub(crate) fn header_bar(title: &str, actions: &[gtk::Widget]) -> gtk::Box {
    let bar = gtk::Box::builder()
        .spacing(8)
        .css_classes(["dl-header"])
        .build();
    let heading = gtk::Label::builder()
        .label(title)
        .xalign(0.0)
        .hexpand(true)
        .valign(gtk::Align::Center)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .css_classes(["dl-header-title"])
        .accessible_role(gtk::AccessibleRole::Heading)
        .build();
    heading.update_property(&[gtk::accessible::Property::Level(1)]);
    bar.append(&heading);
    for action in actions {
        action.set_valign(gtk::Align::Center);
        bar.append(action);
    }
    bar
}

/// A quick action: an 18 px icon and a one-line label side by side, on a
/// 1 px edge. For the row of the few things done most often (Phone screen,
/// Insert, Sound). `.on` fills it with the accent container.
pub(crate) fn quick_action(icon_name: &str, label: &str) -> gtk::Button {
    let content = gtk::Box::builder()
        .spacing(8)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .build();
    content.append(
        &gtk::Image::builder()
            .icon_name(icon_name)
            .css_classes(["dl-quick-icon"])
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build(),
    );
    content.append(
        &gtk::Label::builder()
            .label(label)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes(["dl-quick-label"])
            .build(),
    );
    let button = gtk::Button::builder()
        .css_classes(["dl-quick"])
        .child(&content)
        .build();
    label_property(&button, label);
    button
}

/// A quick-action tile (Home): a 34 px square in a soft `tint` (one of
/// `blue pink green amber purple grey`, the `dl_tint_*` tokens) with the
/// icon, and the label under it, on a 12 px surface tile.
pub(crate) fn quick_tile(icon_name: &str, label: &str, tint: &str) -> gtk::Button {
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .halign(gtk::Align::Center)
        .build();
    let square = gtk::Box::builder()
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Start)
        .hexpand(false)
        .width_request(52)
        .height_request(52)
        .css_classes(["dl-tint-square", &format!("dl-tint-{tint}")])
        .build();
    square.append(
        &gtk::Image::builder()
            .icon_name(icon_name)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .hexpand(true)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build(),
    );
    content.append(&square);
    content.append(
        &gtk::Label::builder()
            .label(label)
            .xalign(0.5)
            .justify(gtk::Justification::Center)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes(["dl-quick-label"])
            .build(),
    );
    let button = gtk::Button::builder()
        .css_classes(["dl-quick-tile"])
        .child(&content)
        .build();
    label_property(&button, label);
    button
}

/// A device band: the device's icon (48 px), its name (22/600), a status
/// pill with a line of detail beside it, and room at the end for actions
/// ([`DeviceBand::actions`]). Flat: one hairline under it, no card.
///
/// Layout: `root` holds the identity (icon and [`DeviceBand::words`]) and
/// the actions; a page may stack the two for a narrow window by turning
/// `root` vertical (`responsive`).
#[derive(Clone, Debug)]
pub(crate) struct DeviceBand {
    pub(crate) root: gtk::Box,
    pub(crate) name: gtk::Label,
    pub(crate) pill: gtk::Box,
    pub(crate) detail: gtk::Label,
    /// The row the pill and detail sit in: more can follow them (a round
    /// trip, a battery).
    pub(crate) line: gtk::Box,
    /// The column under the icon: name, line, then what a page adds.
    pub(crate) words: gtk::Box,
    pub(crate) actions: gtk::Box,
}

pub(crate) fn device_band(
    icon_name: &str,
    name: &str,
    status: Status,
    status_text: &str,
    detail: &str,
) -> DeviceBand {
    let root = gtk::Box::builder()
        .spacing(16)
        .css_classes(["dl-band"])
        .build();
    let identity = gtk::Box::builder().spacing(16).hexpand(true).build();
    identity.append(
        &gtk::Image::builder()
            .icon_name(icon_name)
            .pixel_size(34)
            .valign(gtk::Align::Center)
            .css_classes(["dl-band-glyph"])
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build(),
    );
    let words = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(6)
        .hexpand(true)
        .valign(gtk::Align::Center)
        .build();
    let name = gtk::Label::builder()
        .label(name)
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .css_classes(["dl-band-name"])
        .accessible_role(gtk::AccessibleRole::Heading)
        .build();
    let pill = status_pill(status, status_text);
    let detail = gtk::Label::builder()
        .label(detail)
        .xalign(0.0)
        .wrap(true)
        .valign(gtk::Align::Center)
        .css_classes(["dl-secondary"])
        .visible(!detail.is_empty())
        .build();
    let line = gtk::Box::builder().spacing(10).build();
    line.append(&pill);
    line.append(&detail);
    words.append(&name);
    words.append(&line);
    identity.append(&words);
    root.append(&identity);
    let actions = gtk::Box::builder()
        .spacing(8)
        .valign(gtk::Align::Center)
        .build();
    root.append(&actions);
    DeviceBand {
        root,
        name,
        pill,
        detail,
        line,
        words,
        actions,
    }
}

/// A card's head: its title and a line under it on the left, an optional
/// widget (a button, a chip) at the end. Titles that do not fit are cut.
pub(crate) fn card_header(title: &str, subtitle: &str, end: Option<&gtk::Widget>) -> gtk::Box {
    let head = gtk::Box::builder().spacing(12).build();
    let words = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(2)
        .hexpand(true)
        .valign(gtk::Align::Center)
        .build();
    let line = |text: &str, class: &str| {
        let label = gtk::Label::builder()
            .label(text)
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes([class])
            .build();
        label.set_tooltip_text(Some(text));
        label
    };
    let heading = line(title, "dl-card-title");
    heading.set_accessible_role(gtk::AccessibleRole::Heading);
    words.append(&heading);
    words.append(&line(subtitle, "dl-secondary"));
    head.append(&words);
    if let Some(end) = end {
        head.append(end);
    }
    head
}

/// A serif page title. With two words or more the last one is the accent
/// word, italic in `dl_accent_text`; one word stays roman (`DESKTOP-SPEC`
/// 13.3, the canvas). The accent is read from the tokens and re-read when the
/// style changes ([`set_serif_title`] changes the text later).
pub(crate) fn serif_title(text: &str, css_class: &str) -> gtk::Label {
    let label = gtk::Label::builder()
        .xalign(0.0)
        .wrap(true)
        // Never broken inside a word (no "Fi-les"): it wraps at spaces, up to two lines, then ends in an ellipsis. Ellipsizing also
        // keeps a long word from setting the page's least width (it was 410 px on a wider fallback font).
        .wrap_mode(gtk::pango::WrapMode::Word)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .lines(2)
        .css_classes(["dl-serif", css_class])
        .accessible_role(gtk::AccessibleRole::Heading)
        .build();
    label.update_property(&[gtk::accessible::Property::Level(1)]);
    set_serif_title(&label, text);
    // Drawn again when shown (an accent change leaves the label as it was).
    label.connect_map(|label| {
        let text = label.widget_name().to_string();
        set_serif_title(label, &text);
    });
    let weak = label.downgrade();
    let manager = adw::StyleManager::default();
    let id = manager.connect_dark_notify(move |_| {
        if let Some(label) = weak.upgrade() {
            // The text is kept in the name so a restyle can redraw it.
            let text = label.widget_name().to_string();
            set_serif_title(&label, &text);
        }
    });
    // The manager is global: the handler goes with the label.
    let id = std::cell::Cell::new(Some(id));
    label.connect_destroy(move |_| {
        if let Some(id) = id.take() {
            manager.disconnect(id);
        }
    });
    label
}

/// Sets the text of a [`serif_title`] label (and keeps it for a restyle).
pub(crate) fn set_serif_title(label: &gtk::Label, text: &str) {
    label.set_widget_name(text);
    // A word joiner after each hyphen of the accent words keeps "Wi-Fi" from
    // breaking as "Wi-" / "Fi" (invisible, zero width).
    let whole = |words: &str| glib::markup_escape_text(&words.replace('-', "-\u{2060}"));
    let manager = adw::StyleManager::default();
    let accent = tokens::value(
        "dl_accent_text",
        manager.is_dark(),
        manager.is_high_contrast(),
    )
    .unwrap_or("#3b47d1");
    let text = text.trim_end();
    // "head |accent words": an explicit accent phrase (the canvas titles).
    if let Some((head, accent_words)) = text.split_once('|') {
        label.set_markup(&format!(
            "{}<i><span foreground=\"{accent}\">{}</span></i>",
            glib::markup_escape_text(head),
            whole(accent_words)
        ));
        return;
    }
    // A comma sets the accent phrase off ("Your phone, on your desk.").
    if let Some((head, accent_words)) = text.rsplit_once(", ") {
        label.set_markup(&format!(
            "{}, <i><span foreground=\"{accent}\">{}</span></i>",
            glib::markup_escape_text(head),
            whole(accent_words)
        ));
        return;
    }
    match text.rsplit_once(' ') {
        Some((head, word)) => label.set_markup(&format!(
            "{} <i><span foreground=\"{accent}\">{}</span></i>",
            glib::markup_escape_text(head),
            whole(word)
        )),
        None => label.set_markup(&glib::markup_escape_text(text)),
    }
}

/// A section header: 13/600 dim, a level 2 heading for screen readers.
pub(crate) fn section_header(text: &str) -> gtk::Label {
    let header = gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .wrap(true)
        .css_classes(["dl-section"])
        .accessible_role(gtk::AccessibleRole::Heading)
        .build();
    header.update_property(&[gtk::accessible::Property::Level(2)]);
    header
}

/// The kit's `AdwAlertDialog`: one footer convention (Cancel left, the action
/// right; `dialog_tests`). The dialog sits side by side while both labels
/// fit its width (about 300 px: keep response labels to a few words) and
/// stacks itself when the window is narrow or the text large.
pub(crate) fn alert(heading: Option<&str>, body: Option<&str>) -> adw::AlertDialog {
    adw::AlertDialog::new(heading, body)
}

/// An `AdwToast` as the kit has it: 4 s, plain text. Say what happened in
/// the past tense, no full stop: "File sent to arch-desk".
pub(crate) fn toast(text: &str) -> adw::Toast {
    adw::Toast::builder()
        .title(text)
        .use_markup(false)
        .timeout(4)
        .build()
}

/// The toast's look as a plain widget (the component sheet; an `AdwToast`
/// cannot be shown on its own).
pub(crate) fn toast_preview(text: &str) -> gtk::Box {
    let preview = gtk::Box::builder()
        .halign(gtk::Align::Start)
        .css_classes(["dl-toast"])
        .build();
    preview.append(&gtk::Label::new(Some(text)));
    preview
}

/// A determinate progress bar, 6 px high.
pub(crate) fn progress(fraction: f64) -> gtk::ProgressBar {
    let bar = gtk::ProgressBar::builder()
        .valign(gtk::Align::Center)
        .hexpand(true)
        .css_classes(["dl-progress"])
        .build();
    set_progress(&bar, fraction);
    bar
}

/// Moves the bar to `fraction`: gliding when it goes forward on screen, at
/// once when it goes back (a restart), is hidden, or animations are off.
pub(crate) fn glide_to(bar: &gtk::ProgressBar, fraction: f64) {
    /// Under the 250 ms between two looks at a transfer, so one glide ends
    /// before the next begins.
    const GLIDE_MS: u32 = 220;
    let from = bar.fraction();
    if !bar.is_mapped() || fraction <= from {
        bar.set_fraction(fraction);
        return;
    }
    adw::TimedAnimation::new(
        bar,
        from,
        fraction,
        GLIDE_MS,
        adw::PropertyAnimationTarget::new(bar, "fraction"),
    )
    .play();
}

/// Sets the fraction; at 100% the bar turns success-coloured, and screen
/// readers get the percentage as the value text.
pub(crate) fn set_progress(bar: &gtk::ProgressBar, fraction: f64) {
    let fraction = fraction.clamp(0.0, 1.0);
    glide_to(bar, fraction);
    if fraction >= 1.0 {
        bar.add_css_class("done");
    } else {
        bar.remove_css_class("done");
    }
    bar.update_property(&[gtk::accessible::Property::ValueText(&percent_text(
        fraction,
    ))]);
}

/// A bar with its `NN%` beside it, in mono with tabular figures.
pub(crate) fn progress_row(fraction: f64) -> gtk::Box {
    let row = gtk::Box::builder().spacing(12).build();
    row.append(&progress(fraction));
    row.append(
        &gtk::Label::builder()
            .label(percent_text(fraction))
            .width_chars(4)
            .xalign(1.0)
            .css_classes(["dl-progress-text"])
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build(),
    );
    row
}

/// Puts the Serif titles choice on `window` as a class (`dl-plain-titles`
/// when off) for the stylesheets.
pub(crate) fn apply_look_flags(window: &impl gtk::prelude::IsA<gtk::Widget>) {
    use gtk::prelude::WidgetExt;
    if accent::load_flag("serif", true) {
        window.remove_css_class("dl-plain-titles");
    } else {
        window.add_css_class("dl-plain-titles");
    }
}

#[cfg(test)]
mod tests;
