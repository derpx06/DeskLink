//! The Contacts page (F5): the contacts the phone shares with this computer,
//! searchable, in alphabetical sections, each with Call (asked first, the
//! phone places it), Message (opens the phone's messaging app) and Copy.
//!
//! A flat list of initials (a photo when there is one) and names, the chosen
//! contact beside it on a wide window; a window that is not wide shows the
//! list, then the contact with Back. The header holds the Dial pad and
//! Refresh. The states: asking the phone (skeleton rows), no contacts yet
//! (with Ask on the phone), no match, none chosen, and the phone away (Call,
//! Message and Refresh off, with the reason said).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use adw::prelude::*;
use adw::subclass::prelude::ObjectSubclassIsExt;
use gtk::{gdk, glib};

use super::ui_kit::{self, ButtonKind};
use super::{can_send_feature, clipboard, text, toast_from, wrapped, DesklinkWindow};
use crate::device_links::contacts::{self, Contact};
use crate::device_links::daemon::{DaemonCommand, DaemonHandle};
use crate::device_links::device::DeviceView;
use crate::device_links::packet::{
    PACKET_TYPE_CONTACTS_REQUEST_ALL_UIDS_TIMESTAMPS, PACKET_TYPE_TELEPHONY_REQUEST,
};

#[derive(Debug)]
pub(super) struct Page {
    pub(super) root: gtk::Widget,
    search: gtk::SearchEntry,
    refresh: gtk::Button,
    search_row: gtk::Box,
    dial: gtk::Button,
    count: gtk::Label,
    list: gtk::ListBox,
    /// "list" or "skeleton" (the phone is being asked, nothing to show yet).
    list_stack: gtk::Stack,
    /// "split" (the list and the contact) or "empty" (no contacts).
    shell: gtk::Stack,
    /// "contact" (or its words before one is chosen) or "asking".
    content: gtk::Stack,
    split: adw::NavigationSplitView,
    empty: clipboard::EmptyState,
    /// Ask the phone again, from the empty page (no step to take first).
    ask: gtk::Button,
    /// What is shown: the device, its name, the cache generation, whether it
    /// can call, the step, whether it is reachable and whether it is asked.
    shown: Rc<RefCell<Shown>>,
    /// Every contact by uid, for the details (the list draws only some).
    contacts: Rc<RefCell<HashMap<String, Contact>>>,
    /// Every contact in order, the phone's name, and the search terms: what
    /// the list is drawn from.
    source: Rc<RefCell<Source>>,
    /// The device the details act for: id, whether it can call, its name.
    device: Rc<RefCell<(String, bool, String)>>,
    vault: Rc<super::vault_banner::VaultBanner>,
    /// The chosen contact's card.
    detail: gtk::Box,
    /// The contact in the pane: its phone's id and uid.
    opened: Rc<RefCell<Option<(String, String)>>>,
    /// Refresh was pressed and nothing has come back yet.
    asking: Rc<Cell<bool>>,
    /// [`contacts::answers`] when Refresh was pressed.
    answered: Rc<Cell<u64>>,
}

type Shown = (
    String,
    String,
    u64,
    bool,
    bool,
    bool,
    Option<super::requirements::Need>,
);

/// What a search term is matched against: name, numbers (digits too),
/// emails and company, lowercased.
fn haystack(contact: &Contact) -> String {
    let mut words = vec![contact.name.clone()];
    for phone in &contact.phones {
        words.push(phone.number.clone());
        words.push(phone.number.chars().filter(char::is_ascii_digit).collect());
    }
    words.extend(contact.emails.iter().cloned());
    words.extend(contact.org.iter().cloned());
    words.join(" ").to_lowercase()
}

/// Rows built at once. A phone may share twenty thousand contacts, and a row
/// is a dozen widgets: only this many are drawn, and a search draws the
/// first of what matches.
const MAX_ROWS: usize = 300;
/// The count line while a refresh is out; cleared after 10 s without an answer.
const ASKING: &str = "Asking the phone…";

/// The contacts to draw for `terms` (lowercased, space-separated: every one
/// must match), at most [`MAX_ROWS`], and how many matched in all.
#[cfg(test)]
fn select<'a>(all: &'a [Contact], terms: &str) -> (Vec<&'a Contact>, usize) {
    let haystacks: Vec<String> = all.iter().map(haystack).collect();
    select_in(all, &haystacks, terms)
}

/// [`select`] with each contact's search text already built (once per list,
/// not once per keystroke).
fn select_in<'a>(
    all: &'a [Contact],
    haystacks: &[String],
    terms: &str,
) -> (Vec<&'a Contact>, usize) {
    let words: Vec<&str> = terms.split_whitespace().collect();
    let mut matched = 0;
    let mut shown = Vec::new();
    for (contact, haystack) in all.iter().zip(haystacks) {
        if !words.is_empty() && !words.iter().all(|word| haystack.contains(word)) {
            continue;
        }
        matched += 1;
        if shown.len() < MAX_ROWS {
            shown.push(contact);
        }
    }
    (shown, matched)
}

/// "300 of 1,204 contacts from Pixel 9. Search to find the rest." and its
/// shorter forms.
fn count_words(shown: usize, matched: usize, total: usize, searching: bool, phone: &str) -> String {
    if searching {
        return match (matched, shown < matched) {
            (0, _) => String::new(),
            (1, _) => "1 match".to_string(),
            (_, false) => format!("{matched} matches"),
            (_, true) => format!("{shown} of {matched} matches. Type more to narrow it down."),
        };
    }
    match (total, shown < total) {
        (1, _) => format!("1 contact from {phone}"),
        (_, false) => format!("{total} contacts from {phone}"),
        (_, true) => format!("{shown} of {total} contacts from {phone}. Search to find the rest."),
    }
}

/// The section a name sorts under: its first letter, or "#".
fn section(name: &str) -> String {
    name.chars()
        .next()
        .filter(|c| c.is_alphabetic())
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_else(|| "#".to_string())
}

/// A contact's initials for its avatar: the first letters of its first and
/// last words, or "#" for a name that starts with a digit or a symbol.
fn initials(name: &str) -> String {
    let letter = |word: &str| word.chars().next().filter(|c| c.is_alphabetic());
    let words: Vec<&str> = name.split_whitespace().collect();
    let first = words.first().and_then(|word| letter(word));
    let last = words
        .last()
        .filter(|_| words.len() > 1)
        .and_then(|word| letter(word));
    match (first, last) {
        (Some(a), Some(b)) => format!("{}{}", a.to_uppercase(), b.to_uppercase()),
        (Some(a), None) => a.to_uppercase().to_string(),
        _ => "#".to_string(),
    }
}

/// Whether an avatar can show an initial: only a name that starts with a
/// letter. A number or symbol gets the neutral person glyph instead.
fn has_initial(name: &str) -> bool {
    initials(name) != "#"
}

/// The subtitle to show under `name`: none when it only repeats it (a contact
/// saved as its own number), ignoring spaces, dashes and brackets.
fn subtitle_for(name: &str, subtitle: Option<String>) -> Option<String> {
    let bare = |text: &str| -> String {
        text.chars()
            .filter(|c| !c.is_whitespace() && !"-().\u{a0}".contains(*c))
            .collect()
    };
    subtitle.filter(|subtitle| bare(subtitle) != bare(name))
}

/// The palette slot (0..6) of a name: FNV-1a of the case-folded name, as the
/// Home notification tiles do, so a contact keeps its colour.
fn avatar_slot(name: &str) -> usize {
    let hash = name
        .trim()
        .to_lowercase()
        .bytes()
        .fold(0x811c_9dc5_u32, |h, b| {
            (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
        });
    hash as usize % 6
}

/// The contact's picture: its photo, or its initials on one of the six
/// initial-tile colours (white text, 4.5:1).
fn avatar(contact: &Contact, size: i32) -> gtk::Widget {
    // A photo is a phone's data: decoded only within bounds (a few KB of
    // JPEG can claim gigapixels).
    if let Some(texture) = contact
        .photo_bytes()
        .and_then(|bytes| {
            crate::image_limits::decode(&bytes, None, crate::image_limits::MAX_ART_PIXELS)
        })
        .map(|pixbuf| gdk::Texture::for_pixbuf(&pixbuf))
    {
        let avatar = adw::Avatar::new(size, Some(&contact.name), false);
        avatar.set_custom_image(Some(&texture));
        avatar.set_valign(gtk::Align::Center);
        return avatar.upcast();
    }
    if !has_initial(&contact.name) {
        let glyph = gtk::Image::builder()
            .icon_name("desklink-person-symbolic")
            .pixel_size(size * 11 / 20)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build();
        let disc = gtk::CenterBox::builder()
            .width_request(size)
            .height_request(size)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .css_classes(["dl-avatar-none"])
            .accessible_role(gtk::AccessibleRole::Presentation)
            .center_widget(&glyph)
            .build();
        return disc.upcast();
    }
    gtk::Label::builder()
        .label(initials(&contact.name))
        .width_request(size)
        .height_request(size)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .css_classes([
            "dl-avatar".to_string(),
            format!("dl-avatar-c{}", avatar_slot(&contact.name)),
            if size >= 64 {
                "dl-avatar-lg".to_string()
            } else {
                "dl-avatar-sm".to_string()
            },
        ])
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build()
        .upcast()
}

/// What the list is drawn from.
#[derive(Debug, Default)]
struct Source {
    all: Vec<Contact>,
    /// `haystack` of each of `all`, in step with it.
    haystacks: Vec<String>,
    phone: String,
    terms: String,
    /// The device a Call acts for, and whether it can place one now.
    device_id: String,
    can_call: bool,
    win: glib::WeakRef<DesklinkWindow>,
    /// The no-match state's title (it says what was searched).
    none_title: gtk::Label,
}

/// What the no-match state says.
fn no_match_words(terms: &str) -> String {
    ui_kit::search::nothing_matches(terms)
}

/// Rebuilds the rows for the terms: at most [`MAX_ROWS`], in order.
fn draw(list: &gtk::ListBox, count: &gtk::Label, source: &Source) {
    // Rows only: `first_child` can be the list's placeholder.
    while let Some(row) = list.row_at_index(0) {
        list.remove(&row);
    }
    source.none_title.set_label(&no_match_words(&source.terms));
    let (shown, matched) = select_in(&source.all, &source.haystacks, &source.terms);
    for contact in &shown {
        // What was typed is marked in the name.
        let row = adw::ActionRow::builder()
            .title(ui_kit::search::highlighted(&contact.name, &source.terms))
            .use_markup(true)
            .activatable(true)
            .css_classes(["dl-contact"])
            .build();
        let first_number = contact.phones.first().map(|phone| phone.number.clone());
        let subtitle = first_number
            .clone()
            .or_else(|| contact.emails.first().cloned())
            .or_else(|| contact.org.clone());
        if let Some(subtitle) = subtitle_for(&contact.name, subtitle) {
            row.set_subtitle(&subtitle);
        }
        row.add_prefix(&avatar(contact, 40));
        // Call, from the list: the phone places it, after asking. It shows
        // with the pointer, the keyboard focus or the selection (its room is
        // always kept) and not on a narrow window, where the contact's own
        // Call is one tap away.
        if let Some(number) = first_number {
            let call = ui_kit::icon_button("desklink-call-symbolic", "Call");
            call.add_css_class("dl-row-call");
            call.set_widget_name("narrow-hide");
            call.update_property(&[gtk::accessible::Property::Label(&format!(
                "Call {} on the phone",
                contact.name
            ))]);
            call.set_valign(gtk::Align::Center);
            call.set_sensitive(source.can_call);
            if !source.can_call {
                call.set_tooltip_text(Some("Connect the phone to call from here"));
            }
            let (win, id) = (source.win.clone(), source.device_id.clone());
            call.connect_clicked(move |_| {
                if let Some(win) = win.upgrade() {
                    super::confirm_dial(&win, &number, Some(&id));
                }
            });
            row.add_suffix(&call);
        }
        row.set_widget_name(&contact.uid);
        list.append(&row);
    }
    list.invalidate_headers();
    count.set_label(&if source.all.is_empty() {
        String::new()
    } else {
        count_words(
            shown.len(),
            matched,
            source.all.len(),
            !source.terms.is_empty(),
            &source.phone,
        )
    });
    if let Some(win) = source.win.upgrade() {
        win.hide_for_narrow();
    }
}

/// Skeleton rows: where the contacts will be while the phone is asked.
fn skeleton() -> gtk::Box {
    let rows = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(14)
        .margin_top(8)
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    for _ in 0..6 {
        let line = gtk::Box::builder()
            .spacing(12)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build();
        line.append(
            &gtk::Box::builder()
                .width_request(40)
                .height_request(40)
                .css_classes(["dl-skeleton", "dl-skeleton-dot"])
                .accessible_role(gtk::AccessibleRole::Presentation)
                .build(),
        );
        let bars = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(8)
            .valign(gtk::Align::Center)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build();
        for width in [150, 96] {
            bars.append(
                &gtk::Box::builder()
                    .width_request(width)
                    .height_request(10)
                    .halign(gtk::Align::Start)
                    .css_classes(["dl-skeleton"])
                    .accessible_role(gtk::AccessibleRole::Presentation)
                    .build(),
            );
        }
        line.append(&bars);
        rows.append(&line);
    }
    rows
}

/// Contacts are off on the phone: the need with Ask on phone (a request on
/// the phone; the person allows it there), or where the ask stands.
fn contacts_step(device: &DeviceView) -> Option<super::requirements::Need> {
    super::requirements::phone_step(
        &super::requirements::PhoneFacts::from_device(device),
        "contacts",
    )
}

/// The empty page's words. With a step its words and button come from it;
/// without one the phone shares them, or cannot be asked (an older build).
fn empty_words(phone: &str, step: bool, reachable: bool) -> String {
    if step {
        String::new()
    } else if !reachable {
        format!("{phone} is away. Its contacts show here once it is back and shares them.")
    } else {
        // Allowed, or a build that cannot be asked: both read right.
        format!("{phone} has no contacts, or does not share them.")
    }
}

impl Page {
    pub(super) fn new(win: &DesklinkWindow) -> Self {
        let search = ui_kit::search::search_entry("Search contacts");
        super::find::register(&search);
        let refresh = ui_kit::icon_button("desklink-refresh-symbolic", "Refresh from the phone");
        refresh.set_valign(gtk::Align::Center);
        let dial = ui_kit::button(
            ButtonKind::Text,
            "Dial pad",
            Some("desklink-keyboard-symbolic"),
        );
        dial.set_valign(gtk::Align::Center);
        super::transfers::mark_compact(&dial);
        dial.set_tooltip_text(Some("Dial a number (Ctrl+Shift+D)"));
        let weak = win.downgrade();
        dial.connect_clicked(move |_| {
            if let Some(win) = weak.upgrade() {
                win.show_dial_pad();
            }
        });
        let count = wrapped("", &["dl-secondary"]);
        count.set_xalign(0.0);
        count.set_margin_start(4);

        let list = gtk::ListBox::builder()
            // Single: the contact open beside the list is marked in it.
            .selection_mode(gtk::SelectionMode::Single)
            .css_classes(["dl-contact-list"])
            .valign(gtk::Align::Start)
            .build();
        list.update_property(&[gtk::accessible::Property::Label("Contacts")]);
        let none = ui_kit::banner::empty_state_illustrated(
            ui_kit::empty_scenes::EmptyKind::NoResults,
            "No contacts match",
            "Try another name or number.",
        );
        none.root.set_margin_top(32);
        ui_kit::search::follow(&search, &none.title, &none.root);
        list.set_placeholder(Some(&none.root));
        let list_stack = gtk::Stack::builder()
            .hhomogeneous(false)
            .vhomogeneous(false)
            .transition_type(gtk::StackTransitionType::Crossfade)
            .build();
        list_stack.add_named(&list, Some("list"));
        list_stack.add_named(&skeleton(), Some("skeleton"));
        let list_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&list_stack)
            .build();
        let sidebar = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(8)
            .margin_top(8)
            .margin_start(12)
            .margin_end(12)
            .build();
        // The search, and Refresh beside it when the header has no room for it.
        let search_row = gtk::Box::builder()
            .spacing(4)
            .css_classes(["dl-contacts-search"])
            .build();
        search_row.append(&search);
        sidebar.append(&search_row);
        sidebar.append(&count);
        sidebar.append(&list_scroll);

        // The contact beside the list; "Back" to the list when only one fits.
        let detail = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .build();
        detail.set_widget_name("contacts-detail");
        detail.update_property(&[gtk::accessible::Property::Label("Contact")]);
        detail.append(&pick_a_contact());
        let back = ui_kit::button(
            ButtonKind::Text,
            "All contacts",
            Some("desklink-arrow-back-symbolic"),
        );
        back.set_halign(gtk::Align::Start);
        back.set_margin_start(8);
        back.set_margin_top(8);
        let pane = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(
                &adw::Clamp::builder()
                    .maximum_size(520)
                    .tightening_threshold(420)
                    .child(&detail)
                    .build(),
            )
            .build();
        let contact_box = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .build();
        contact_box.append(&back);
        contact_box.append(&pane);
        let asking_state = gtk::Box::builder()
            .spacing(10)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .build();
        asking_state.append(&gtk::Spinner::builder().spinning(true).build());
        asking_state.append(
            &gtk::Label::builder()
                .label(ASKING)
                .css_classes(["dl-secondary"])
                .accessible_role(gtk::AccessibleRole::Status)
                .build(),
        );
        let content = gtk::Stack::builder()
            .hhomogeneous(false)
            .transition_type(gtk::StackTransitionType::Crossfade)
            .build();
        content.add_named(&contact_box, Some("contact"));
        content.add_named(&asking_state, Some("asking"));

        let split = adw::NavigationSplitView::builder()
            .sidebar(&adw::NavigationPage::new(&sidebar, "Contacts"))
            .content(&adw::NavigationPage::new(&content, "Contact"))
            .min_sidebar_width(260.0)
            .max_sidebar_width(360.0)
            .build();
        split.set_widget_name("contacts-split");
        split
            .bind_property("collapsed", &back, "visible")
            .sync_create()
            .build();
        {
            let split = split.downgrade();
            back.connect_clicked(move |_| {
                if let Some(split) = split.upgrade() {
                    split.set_show_content(false);
                }
            });
        }

        let empty = clipboard::empty_state(
            ui_kit::empty_scenes::EmptyKind::Contacts,
            "No contacts yet",
            "Allow contacts on your phone and they sync over your Wi-Fi.",
        );
        let ask = ui_kit::button(ButtonKind::Tonal, "Ask the phone", None);
        ask.set_halign(gtk::Align::Center);
        ask.set_visible(false);
        empty.root.append(&ask);
        let shell = gtk::Stack::builder()
            .hhomogeneous(false)
            .vhomogeneous(false)
            .transition_type(gtk::StackTransitionType::Crossfade)
            .build();
        let panes = ui_kit::split::attach(&split, &ui_kit::split::CONTACTS);
        panes.add_css_class("dl-page-edges");
        shell.add_named(&panes, Some("split"));
        shell.add_named(&empty.root, Some("empty"));
        let vault = Rc::new(super::vault_banner::VaultBanner::new(
            "contacts",
            "contacts",
            crate::device_links::contacts::retry_blocked,
            crate::device_links::contacts::start_fresh_blocked,
        ));
        let root = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .build();
        vault.root.set_margin_start(16);
        vault.root.set_margin_end(16);
        root.append(&vault.root);
        shell.set_vexpand(true);
        root.append(&shell);

        let contacts: Rc<RefCell<HashMap<String, Contact>>> = Rc::default();
        let source: Rc<RefCell<Source>> = Rc::default();
        source.borrow().win.set(Some(win));
        source.borrow_mut().none_title = none.title.clone();
        list.set_header_func(|row, before| {
            let title = |row: &gtk::ListBoxRow| {
                row.downcast_ref::<adw::ActionRow>().map(|row| {
                    // The title is markup (the marked match).
                    let title = row.title();
                    let plain = gtk::pango::parse_markup(&title, '\0')
                        .map_or_else(|_| title.to_string(), |(_, text, _)| text.to_string());
                    section(&plain)
                })
            };
            let letter = title(row);
            if before.and_then(title) == letter {
                row.set_header(None::<&gtk::Widget>);
            } else if let Some(letter) = letter {
                let heading = text(&letter, &["dl-letter"]);
                row.set_header(Some(&heading));
            }
        });
        {
            let (list, count, source) = (list.clone(), count.clone(), Rc::clone(&source));
            search.connect_search_changed(move |entry| {
                source.borrow_mut().terms = entry.text().trim().to_lowercase();
                draw(&list, &count, &source.borrow());
            });
        }
        {
            // Enter: the first contact found opens.
            let list = list.clone();
            search.connect_activate(move |_| {
                if let Some(row) = list.row_at_index(0) {
                    row.emit_activate();
                }
            });
        }
        let device: Rc<RefCell<(String, bool, String)>> = Rc::default();
        let opened: Rc<RefCell<Option<(String, String)>>> = Rc::default();
        {
            let (contacts, device, win, detail, opened, split) = (
                Rc::clone(&contacts),
                Rc::clone(&device),
                win.downgrade(),
                detail.clone(),
                Rc::clone(&opened),
                split.clone(),
            );
            list.connect_row_activated(move |_, row| {
                let Some(win) = win.upgrade() else {
                    return;
                };
                let contact = contacts.borrow().get(row.widget_name().as_str()).cloned();
                if let Some(contact) = contact {
                    let (id, can_call, phone) = device.borrow().clone();
                    opened.replace(Some((id.clone(), contact.uid.clone())));
                    show_details(&win, &id, can_call, &phone, &contact, &detail);
                    split.set_show_content(true);
                }
            });
        }
        let page = Self {
            root: root.upcast(),
            detail,
            split,
            opened,
            search,
            refresh,
            search_row,
            dial,
            count,
            list,
            list_stack,
            shell,
            content,
            empty,
            ask,
            shown: Rc::default(),
            contacts,
            source,
            device,
            vault,
            asking: Rc::default(),
            answered: Rc::default(),
        };
        let ask_phone = {
            let device = Rc::clone(&page.device);
            let (count, list, source) = (
                page.count.clone(),
                page.list.clone(),
                Rc::clone(&page.source),
            );
            let (asking, shown) = (Rc::clone(&page.asking), Rc::clone(&page.shown));
            let answered = Rc::clone(&page.answered);
            move |button: &gtk::Button| {
                let id = device.borrow().0.clone();
                let Some(win) = button.root().and_downcast::<DesklinkWindow>() else {
                    return;
                };
                if let Some(daemon) = win.daemon() {
                    daemon.send(DaemonCommand::RequestContacts(id.clone()));
                }
                count.set_label(ASKING);
                toast_from(button, "Asked the phone for its contacts");
                asking.set(true);
                answered.set(contacts::answers(&id));
                // Drawn again now (the skeleton when there is nothing yet).
                shown.replace(Shown::default());
                win.refresh_soon();
                // A phone that does not share contacts never answers: the
                // words go back to the count instead of asking forever.
                let (count, list, source) = (count.clone(), list.clone(), Rc::clone(&source));
                let (asking, shown) = (Rc::clone(&asking), Rc::clone(&shown));
                let weak = win.downgrade();
                let phone = device.borrow().2.clone();
                let answered = Rc::clone(&answered);
                glib::timeout_add_seconds_local_once(10, move || {
                    if asking.replace(false) && contacts::answers(&id) == answered.get() {
                        shown.replace(Shown::default());
                        draw(&list, &count, &source.borrow());
                        if let Some(win) = weak.upgrade() {
                            win.show_feature_toast(&format!(
                                "{phone} did not answer. Contacts may be off on the phone."
                            ));
                            win.refresh_soon();
                        }
                    }
                });
            }
        };
        page.refresh.connect_clicked(ask_phone.clone());
        page.ask.connect_clicked(ask_phone);
        page
    }

    /// Puts Dial pad and Refresh in the header bar; on a compact window,
    /// where the header has no room for the title and both, Refresh goes
    /// beside the search instead.
    pub(super) fn install_actions(&self, win: &DesklinkWindow) {
        let compact = win.imp().narrow.get() || win.imp().compact.get();
        let in_row = self.refresh.parent().as_ref() == Some(self.search_row.upcast_ref());
        if in_row && !compact {
            self.search_row.remove(&self.refresh);
        }
        if compact {
            win.set_title_actions(&[self.dial.clone().upcast()]);
            if self.refresh.parent().is_none() {
                self.search_row.append(&self.refresh);
            }
        } else {
            win.set_title_actions(&[self.dial.clone().upcast(), self.refresh.clone().upcast()]);
        }
    }

    pub(super) fn update(&self, win: &DesklinkWindow, _daemon: &DaemonHandle, device: &DeviceView) {
        self.vault.update();
        self.install_actions(win);
        let ready = device.feature_transport_ready;
        let can_refresh =
            ready && can_send_feature(device, PACKET_TYPE_CONTACTS_REQUEST_ALL_UIDS_TIMESTAMPS);
        self.refresh.set_sensitive(can_refresh);
        // The reason a button is off is its tooltip, and said on the page.
        self.refresh.set_tooltip_text(Some(&if can_refresh {
            "Refresh from the phone".to_string()
        } else {
            format!("Connect {} to refresh its contacts", device.name)
        }));
        let can_call = ready && can_send_feature(device, PACKET_TYPE_TELEPHONY_REQUEST);
        self.device
            .replace((device.id.clone(), can_call, device.name.clone()));
        let generation = contacts::generation();
        // What came back ends the asking, the same contacts as before included.
        if contacts::answers(&device.id) != self.answered.get() {
            self.asking.set(false);
        }
        let step = contacts_step(device);
        let shown = (
            device.id.clone(),
            device.name.clone(),
            generation,
            can_call,
            ready,
            self.asking.get(),
            step.clone(),
        );
        if *self.shown.borrow() == shown {
            return;
        }
        if self.shown.borrow().0 != device.id {
            self.search.set_text("");
        }
        self.shown.replace(shown);

        let list = contacts::list(&device.id);
        let by_uid: HashMap<String, Contact> = list
            .iter()
            .map(|contact| (contact.uid.clone(), contact.clone()))
            .collect();
        // The contact beside the list belongs to the phone and the list it was
        // chosen from: another phone, a contact gone, or a phone that can no
        // longer call put the pane back or redraw it (its Call and Message
        // were bound to the old phone and the old state).
        let opened = self.opened.borrow().clone();
        match opened_contact(opened, &device.id, &by_uid) {
            Some(contact) => {
                show_details(
                    win,
                    &device.id,
                    can_call,
                    &device.name,
                    &contact,
                    &self.detail,
                );
            }
            None => reset_pane(&self.detail, &self.opened, &self.list),
        }
        self.contacts.replace(by_uid);
        {
            let mut source = self.source.borrow_mut();
            source.haystacks = list.iter().map(haystack).collect();
            source.all = list.clone();
            source.phone = device.name.clone();
            source.device_id = device.id.clone();
            source.can_call = can_call;
        }
        draw(&self.list, &self.count, &self.source.borrow());
        self.search.set_placeholder_text(Some(&match list.len() {
            0 => "Search contacts".to_string(),
            1 => "Search 1 contact".to_string(),
            n => format!("Search {n} contacts"),
        }));
        // The contact open beside the list stays marked in the redrawn list.
        if let Some((_, uid)) = self.opened.borrow().as_ref() {
            let mut child = self.list.first_child();
            while let Some(row) = child {
                if row.widget_name() == uid.as_str() {
                    if let Some(row) = row.downcast_ref::<gtk::ListBoxRow>() {
                        self.list.select_row(Some(row));
                    }
                }
                child = row.next_sibling();
            }
        }

        if list.is_empty() && !self.asking.get() {
            self.empty.title.set_label("No contacts yet");
            self.empty
                .body
                .set_label(&empty_words(&device.name, step.is_some(), ready));
            self.empty.set_step(step.as_ref());
            // With no step to take first, the empty page can just ask again
            // (when the phone is there to ask).
            self.ask.set_visible(step.is_none() && can_refresh);
            self.shell.set_visible_child_name("empty");
        } else {
            self.shell.set_visible_child_name("split");
            let waiting = list.is_empty();
            self.list_stack
                .set_visible_child_name(if waiting { "skeleton" } else { "list" });
            self.content
                .set_visible_child_name(if waiting { "asking" } else { "contact" });
        }
    }

    /// Debug builds: the search says `words` (screenshots).
    #[cfg(debug_assertions)]
    pub(super) fn debug_search(&self, words: &str) {
        self.search.set_text(words);
    }

    /// Debug builds: the page as if Refresh were pressed (screenshots).
    #[cfg(debug_assertions)]
    pub(super) fn debug_ask(&self) {
        self.refresh.emit_clicked();
    }

    /// Opens `uid`'s details (from search), once the page shows `device_id`.
    pub(super) fn show_contact(&self, win: &DesklinkWindow, device_id: &str, uid: &str) {
        if let Some(contact) = contacts::by_uid(device_id, uid) {
            let (id, can_call, phone) = self.device.borrow().clone();
            let can_call = can_call && id == device_id;
            self.opened
                .replace(Some((device_id.to_string(), uid.to_string())));
            show_details(win, device_id, can_call, &phone, &contact, &self.detail);
            self.split.set_show_content(true);
        }
    }
}

/// The contact the pane shows, if it is still the one it was opened for:
/// the same phone, and still in that phone's list.
fn opened_contact(
    opened: Option<(String, String)>,
    device_id: &str,
    by_uid: &HashMap<String, Contact>,
) -> Option<Contact> {
    let (id, uid) = opened?;
    (id == device_id)
        .then(|| by_uid.get(&uid).cloned())
        .flatten()
}

/// The pane back to its words, nothing chosen.
fn reset_pane(pane: &gtk::Box, opened: &RefCell<Option<(String, String)>>, list: &gtk::ListBox) {
    opened.replace(None);
    list.unselect_all();
    while let Some(child) = pane.first_child() {
        pane.remove(&child);
    }
    pane.append(&pick_a_contact());
}

/// The pane's words before a contact is chosen.
fn pick_a_contact() -> gtk::Widget {
    let empty = clipboard::empty_state(
        ui_kit::empty_scenes::EmptyKind::Contacts,
        "No contact chosen",
        "Choose one in the list to see its numbers and call or message from here.",
    );
    empty.root.set_valign(gtk::Align::Center);
    empty.root.set_vexpand(true);
    empty.root.upcast()
}

/// The canvas's fields card: one boxed list, a label at the start of each
/// row and its value, in mono, at the end.
fn fields_card(rows: &[&adw::ActionRow]) -> gtk::ListBox {
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["dl-row-group", "dl-flat", "dl-contact-fields"])
        .build();
    for row in rows {
        row.set_activatable(false);
        list.append(*row);
    }
    list
}

/// A row's value: mono, selectable, at the end of the row.
fn field_value(value: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(value)
        .selectable(true)
        // A very long address must not widen the card; selecting still copies all of it.
        .ellipsize(gtk::pango::EllipsizeMode::Middle)
        .max_width_chars(32)
        .tooltip_text(value)
        .valign(gtk::Align::Center)
        .css_classes(["dl-contact-value"])
        .build()
}

/// The contact's card: photo, name, Call on phone, Message and Copy for its
/// first number, then its numbers, emails, company and note. Replaces what
/// `pane` holds. With the phone away Call and Message are off and the page
/// says why.
fn show_details(
    win: &DesklinkWindow,
    device_id: &str,
    can_call: bool,
    phone_name: &str,
    contact: &Contact,
    pane: &gtk::Box,
) {
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(14)
        .margin_top(36)
        .margin_bottom(24)
        .margin_start(40)
        .margin_end(40)
        .css_classes(["dl-contact-detail"])
        .build();
    let top = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(10)
        .halign(gtk::Align::Start)
        .build();
    let picture = avatar(contact, 96);
    picture.set_halign(gtk::Align::Start);
    top.append(&picture);
    // The canvas: the name in serif, the last word italic in the accent.
    let name = ui_kit::serif_title(&contact.name.replace('|', "\u{ff5c}"), "dl-contact-name");
    name.set_margin_top(4);
    top.append(&name);
    if let Some(org) = &contact.org {
        let org = text(&org.to_uppercase(), &["dl-micro"]);
        org.set_wrap(true);
        org.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        org.set_xalign(0.0);
        top.append(&org);
    }
    content.append(&top);

    let copy_button = |value: String, what: &'static str| {
        let button = ui_kit::icon_button("desklink-content-copy-symbolic", &format!("Copy {what}"));
        button.set_valign(gtk::Align::Center);
        button.connect_clicked(move |button| {
            button.clipboard().set_text(&value);
            toast_from(button, &format!("Copied {what}"));
        });
        button
    };
    let why = format!("Connect {phone_name} to call or message from here");
    // Message goes through the same check and question as Call (a number
    // that is not one is refused, the phone is named).
    let message_on_phone = {
        let (win, id) = (win.downgrade(), device_id.to_string());
        move |number: String| {
            let win = win.clone();
            let id = id.clone();
            move |_: &gtk::Button| {
                if let Some(win) = win.upgrade() {
                    super::confirm_message(&win, &number, Some(&id));
                }
            }
        }
    };
    let call_on_phone = {
        let (win, id) = (win.downgrade(), device_id.to_string());
        move |number: String| {
            let win = win.clone();
            let id = id.clone();
            move |_: &gtk::Button| {
                if let Some(win) = win.upgrade() {
                    super::confirm_dial(&win, &number, Some(&id));
                }
            }
        }
    };
    if let Some(first) = contact.phones.first() {
        // The three things to do with the first number.
        let actions = gtk::FlowBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .min_children_per_line(1)
            .max_children_per_line(3)
            .homogeneous(false)
            .column_spacing(8)
            .row_spacing(8)
            .halign(gtk::Align::Start)
            .build();
        let call = ui_kit::button(
            ButtonKind::Primary,
            "Call on phone",
            Some("desklink-call-symbolic"),
        );
        call.set_sensitive(can_call);
        call.connect_clicked(call_on_phone(first.number.clone()));
        let message = ui_kit::button(ButtonKind::Tonal, "Message", Some("desklink-chat-symbolic"));
        message.set_sensitive(can_call);
        message.connect_clicked(message_on_phone(first.number.clone()));
        // The canvas has two buttons; the copy is a round one beside them.
        let copy = ui_kit::icon_button("desklink-content-copy-symbolic", "Copy number");
        copy.set_valign(gtk::Align::Center);
        copy.update_property(&[gtk::accessible::Property::Label("Copy number")]);
        let number = first.number.clone();
        copy.connect_clicked(move |button| {
            button.clipboard().set_text(&number);
            toast_from(button, "Copied number");
        });
        if !can_call {
            call.set_tooltip_text(Some(&why));
            message.set_tooltip_text(Some(&why));
        }
        for button in [&call, &message, &copy] {
            actions.append(button);
        }
        for index in 0..3 {
            if let Some(child) = actions.child_at_index(index) {
                child.set_focusable(false);
            }
        }
        content.append(&actions);
        if !can_call {
            let reason = wrapped(&why, &["dl-secondary", "dl-contact-why"]);
            reason.set_halign(gtk::Align::Start);
            content.append(&reason);
        }
    }
    let mut fields: Vec<adw::ActionRow> = Vec::new();
    let several = contact.phones.len() > 1;
    for phone in &contact.phones {
        let row = adw::ActionRow::builder()
            .title(if phone.kind.is_empty() {
                "Phone"
            } else {
                phone.kind.as_str()
            })
            .use_markup(false)
            .build();
        row.add_suffix(&field_value(&phone.number));
        // With several numbers each has its own three; with one they are the
        // buttons above.
        if several {
            let call = ui_kit::icon_button("desklink-call-symbolic", "Call");
            call.set_valign(gtk::Align::Center);
            call.set_sensitive(can_call);
            call.update_property(&[gtk::accessible::Property::Label(&format!(
                "Call {}",
                phone.number
            ))]);
            call.connect_clicked(call_on_phone(phone.number.clone()));
            let message = ui_kit::icon_button("desklink-chat-symbolic", "Message on the phone");
            message.set_valign(gtk::Align::Center);
            message.set_sensitive(can_call);
            message.update_property(&[gtk::accessible::Property::Label(&format!(
                "Message {} on the phone",
                phone.number
            ))]);
            message.connect_clicked(message_on_phone(phone.number.clone()));
            if !can_call {
                call.set_tooltip_text(Some(&why));
                message.set_tooltip_text(Some(&why));
            }
            row.add_suffix(&call);
            row.add_suffix(&message);
            row.add_suffix(&copy_button(phone.number.clone(), "number"));
        }
        fields.push(row);
    }
    for email in &contact.emails {
        let row = adw::ActionRow::builder()
            .title("Email")
            .use_markup(false)
            .build();
        row.add_suffix(&field_value(email));
        row.add_suffix(&copy_button(email.clone(), "address"));
        fields.push(row);
    }
    if !fields.is_empty() {
        content.append(&fields_card(&fields.iter().collect::<Vec<_>>()));
    }
    if let Some(note) = &contact.note {
        let label = text(note, &[]);
        label.set_wrap(true);
        // A link with no spaces would otherwise make the pane as wide as the link.
        label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        label.set_xalign(0.0);
        label.set_selectable(true);
        let section = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(4)
            .build();
        section.append(&ui_kit::section_header("Note"));
        section.append(&label);
        content.append(&section);
    }
    while let Some(child) = pane.first_child() {
        pane.remove(&child);
    }
    pane.append(&content);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn many(count: usize) -> Vec<Contact> {
        (0..count)
            .map(|index| {
                contacts::parse_vcard(
                    &format!("u{index}"),
                    &format!("FN:Person {index:05}\nTEL:555{index:05}"),
                )
                .unwrap()
            })
            .collect()
    }

    /// Twenty thousand contacts draw 300 rows, and a search draws the first
    /// 300 of what matches, counting all of it.
    #[test]
    fn a_huge_address_book_draws_a_bounded_list() {
        let all = many(20_000);
        let (shown, matched) = select(&all, "");
        assert_eq!((shown.len(), matched), (MAX_ROWS, 20_000));
        // Names Person 01230..01239, and the numbers that hold 0123 too.
        let (shown, matched) = select(&all, "person 0123");
        assert_eq!(shown.len(), matched);
        assert!((10..30).contains(&matched), "{matched}");
        let (shown, matched) = select(&all, "person");
        assert_eq!((shown.len(), matched), (MAX_ROWS, 20_000));
        let (shown, matched) = select(&all, "nobody");
        assert_eq!((shown.len(), matched), (0, 0));
    }

    #[test]
    fn the_count_says_what_is_hidden() {
        assert_eq!(
            count_words(3, 3, 3, false, "Pixel"),
            "3 contacts from Pixel"
        );
        assert_eq!(count_words(1, 1, 1, false, "Pixel"), "1 contact from Pixel");
        assert!(count_words(300, 300, 1204, false, "Pixel").contains("300 of 1204"));
        assert_eq!(count_words(2, 2, 50, true, "Pixel"), "2 matches");
        assert_eq!(count_words(1, 1, 50, true, "Pixel"), "1 match");
        assert_eq!(count_words(0, 0, 50, true, "Pixel"), "");
        assert!(count_words(300, 900, 5000, true, "Pixel").contains("narrow"));
    }

    #[test]
    fn contacts_sort_into_letter_sections_and_match_any_field() {
        assert_eq!(section("mara"), "M");
        assert_eq!(section("Åsa"), "Å");
        assert_eq!(section("+46 70"), "#");
        assert_eq!(section(""), "#");
        let contact = contacts::parse_vcard(
            "u",
            "FN:Mara Lindqvist\nTEL:+46 70-123\nEMAIL:mara@example.org\nORG:Acme",
        )
        .unwrap();
        let found = haystack(&contact);
        for term in ["mara", "lindq", "4670123", "70-123", "example.org", "acme"] {
            assert!(found.contains(term), "{term}");
        }
    }

    /// A chosen contact's card takes the pane's place (its words before one is
    /// chosen go), and the next contact's card replaces it rather than
    /// stacking under it. (Needs a display.)
    #[test]
    fn a_contacts_card_replaces_the_pane() {
        crate::test_display::run(|| {
            let resources = crate::load_resources().expect("the bundled resources");
            gtk::gio::resources_register(&resources);
            let app = adw::Application::builder()
                .application_id("derx06.desklink.com.test")
                .build();
            let window = super::super::DesklinkWindow::new(&app);
            let pane = gtk::Box::new(gtk::Orientation::Vertical, 0);
            pane.append(&pick_a_contact());
            show_details(&window, "d", true, "Pixel 9", &many(1).remove(0), &pane);
            let shown = pane.first_child().expect("the contact");
            assert!(shown.has_css_class("dl-contact-detail"));
            assert!(shown.next_sibling().is_none(), "the placeholder is gone");
            show_details(&window, "d", true, "Pixel 9", &many(2).remove(1), &pane);
            assert_eq!(
                pane.observe_children().n_items(),
                1,
                "replaced, not stacked"
            );
            assert_ne!(pane.first_child().as_ref(), Some(&shown));
        });
    }

    /// The card names what can be done with the first number: Call on phone
    /// (the one filled button), Message and Copy number; a second number has
    /// its own three small buttons. (Needs a display.)
    #[test]
    fn the_card_has_call_message_and_copy_and_a_number_its_own() {
        crate::test_display::run(|| {
            let resources = crate::load_resources().expect("the bundled resources");
            gtk::gio::resources_register(&resources);
            let app = adw::Application::builder()
                .application_id("derx06.desklink.com.test")
                .build();
            let window = super::super::DesklinkWindow::new(&app);
            let labels = |pane: &gtk::Box| {
                let mut found = Vec::new();
                let mut stack = vec![pane.clone().upcast::<gtk::Widget>()];
                while let Some(widget) = stack.pop() {
                    if let Some(button) = widget.downcast_ref::<gtk::Button>() {
                        // Words and icon: the label inside; icon only: the tooltip.
                        let inner = button
                            .child()
                            .and_then(|child| child.last_child())
                            .and_downcast::<gtk::Label>()
                            .map(|label| label.text().to_string());
                        found.push(
                            inner
                                .or_else(|| button.tooltip_text().map(String::from))
                                .unwrap_or_default(),
                        );
                    }
                    let mut child = widget.first_child();
                    while let Some(next) = child {
                        child = next.next_sibling();
                        stack.push(next);
                    }
                }
                found.sort();
                found
            };
            let one = contacts::parse_vcard("u", "FN:Mara Lindqvist\nTEL:+46 70 123").unwrap();
            let pane = gtk::Box::new(gtk::Orientation::Vertical, 0);
            show_details(&window, "d", true, "Pixel 9", &one, &pane);
            assert_eq!(labels(&pane), ["Call on phone", "Copy number", "Message"]);
            let two =
                contacts::parse_vcard("u", "FN:Mara\nTEL:+46 70 123\nTEL;TYPE=WORK:08-123 456")
                    .unwrap();
            show_details(&window, "d", true, "Pixel 9", &two, &pane);
            assert_eq!(
                labels(&pane),
                [
                    "Call",
                    "Call",
                    "Call on phone",
                    "Copy number",
                    "Copy number",
                    "Copy number",
                    "Message",
                    "Message on the phone",
                    "Message on the phone"
                ]
            );
        });
    }

    /// Dial pad and Refresh are the header's actions; a compact header has no
    /// room for the title and both, so Refresh goes beside the search and
    /// comes back. (Needs a display.)
    #[test]
    fn the_header_holds_dial_pad_and_refresh_and_refresh_moves_when_compact() {
        use adw::subclass::prelude::ObjectSubclassIsExt;
        crate::test_display::run(|| {
            let resources = crate::load_resources().expect("the bundled resources");
            gtk::gio::resources_register(&resources);
            let app = adw::Application::builder()
                .application_id("derx06.desklink.com.test")
                .build();
            let window = super::super::DesklinkWindow::new(&app);
            let page = Page::new(&window);
            let held = || {
                let slot = window
                    .imp()
                    .title_actions
                    .borrow()
                    .clone()
                    .expect("the slot");
                slot.observe_children().n_items()
            };
            page.install_actions(&window);
            assert_eq!(held(), 2, "Dial pad and Refresh");
            assert_eq!(page.refresh.parent().as_ref(), page.dial.parent().as_ref());
            window.imp().compact.set(true);
            page.install_actions(&window);
            assert_eq!(held(), 1, "Dial pad alone");
            assert_eq!(
                page.refresh.parent().as_ref(),
                Some(page.search_row.upcast_ref()),
                "Refresh beside the search"
            );
            window.imp().compact.set(false);
            page.install_actions(&window);
            assert_eq!(held(), 2);
            assert_ne!(
                page.refresh.parent().as_ref(),
                Some(page.search_row.upcast_ref())
            );
        });
    }

    /// Nothing on this page sends a telephony command itself: Call and Message
    /// both go through the one check-and-ask in `calls.rs`.
    #[test]
    fn call_and_message_go_through_the_one_confirmation() {
        let production = crate::source_scan::production(include_str!("contacts.rs"));
        assert!(!production.contains("Telephony("));
        assert!(production.contains("confirm_dial(") && production.contains("confirm_message("));
    }

    #[test]
    fn an_avatar_is_the_first_and_last_initials_or_a_hash() {
        assert_eq!(initials("Aashlesh Wawge"), "AW");
        assert_eq!(initials("mara"), "M");
        assert_eq!(initials("Åsa Berg Lindqvist"), "ÅL");
        assert_eq!(initials("+46 70 123"), "#");
        assert_eq!(initials(""), "#");
        assert_eq!(initials("  Dad "), "D");
        assert!(!has_initial("+917669551884") && !has_initial("97#") && has_initial("Dad"));
    }

    #[test]
    fn a_number_that_is_its_own_name_is_shown_once() {
        let some = |text: &str| Some(text.to_string());
        assert_eq!(
            subtitle_for("+1-650-460-3230", some("+1 650 460 3230")),
            None
        );
        assert_eq!(subtitle_for("82082 67328", some("82082 67328")), None);
        assert_eq!(
            subtitle_for("A Didu", some("+919405889256")),
            some("+919405889256")
        );
        assert_eq!(subtitle_for("Dad", None), None);
    }

    #[test]
    fn the_empty_and_no_match_words_say_why_and_what_to_do() {
        assert_eq!(
            no_match_words(" zed "),
            "Nothing matches \u{201c}zed\u{201d}"
        );
        assert!(empty_words("Pixel 9", false, true).starts_with("Pixel 9 has no contacts"));
        assert_eq!(
            empty_words("Pixel 9", false, false),
            "Pixel 9 is away. Its contacts show here once it is back and shares them."
        );
        assert_eq!(
            empty_words("Pixel 9", true, false),
            "",
            "a step has its own words"
        );
    }

    /// The pane belongs to the phone and the contact it was opened for: it
    /// goes back to its words for another phone or a contact that is gone,
    /// and a phone that cannot call leaves Call and Message dead. (Needs a
    /// display for the last part.)
    #[test]
    fn the_pane_follows_its_phone_and_its_contact() {
        let list = many(2);
        let by_uid: HashMap<String, Contact> =
            list.iter().map(|c| (c.uid.clone(), c.clone())).collect();
        let open = Some(("phone-a".to_string(), "u1".to_string()));
        assert!(opened_contact(open.clone(), "phone-a", &by_uid).is_some());
        assert!(
            opened_contact(open.clone(), "phone-b", &by_uid).is_none(),
            "another phone"
        );
        let mut gone = by_uid.clone();
        gone.remove("u1");
        assert!(
            opened_contact(open, "phone-a", &gone).is_none(),
            "contact deleted"
        );
        assert!(opened_contact(None, "phone-a", &by_uid).is_none());

        crate::test_display::run(|| {
            let resources = crate::load_resources().expect("the bundled resources");
            gtk::gio::resources_register(&resources);
            let app = adw::Application::builder()
                .application_id("derx06.desklink.com.test")
                .build();
            let window = super::super::DesklinkWindow::new(&app);
            let contact = many(1).remove(0);
            let pane = gtk::Box::new(gtk::Orientation::Vertical, 0);
            let opened = RefCell::new(Some(("phone-a".to_string(), "u0".to_string())));
            let rows = gtk::ListBox::new();
            // Offline: Call and Message are there but dead.
            show_details(&window, "phone-a", false, "Pixel 9", &contact, &pane);
            let mut dead = 0;
            let mut stack = vec![pane.clone().upcast::<gtk::Widget>()];
            while let Some(widget) = stack.pop() {
                if let Some(button) = widget.downcast_ref::<gtk::Button>() {
                    if button
                        .tooltip_text()
                        .is_some_and(|t| t == "Connect Pixel 9 to call or message from here")
                    {
                        assert!(!button.is_sensitive());
                        dead += 1;
                    }
                }
                let mut child = widget.first_child();
                while let Some(next) = child {
                    child = next.next_sibling();
                    stack.push(next);
                }
            }
            assert_eq!(dead, 2, "Call and Message");
            reset_pane(&pane, &opened, &rows);
            assert!(opened.borrow().is_none());
            assert_eq!(pane.observe_children().n_items(), 1, "only the words");
        });
    }
}
