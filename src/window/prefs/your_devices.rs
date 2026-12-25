//! "Your devices" as a settings group; what it says is `present::your_devices`.

use super::*;
use crate::present::your_devices::{lines, offers, takes, OFFER_LINE};

/// What the group shows without the round trip, to know when to redraw it.
pub(super) fn signature(daemon: &DaemonHandle) -> String {
    let devices = daemon.devices();
    let mut lines = lines(&devices);
    for line in &mut lines {
        line.round_trip = None;
    }
    let offered = offered_now();
    format!("{lines:?}{:?}", offers(&devices, &takes, &offered))
}

thread_local! {
    /// Pairs offered since the window opened (ids sorted), so a click is
    /// not offered again at once.
    static OFFERED: std::cell::RefCell<Vec<((String, String), std::time::Instant)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// An offer nobody answered lapses on the other side after two minutes;
/// forget it here then, so the pair can be offered again.
fn offered_now() -> Vec<(String, String)> {
    OFFERED.with(|offered| {
        let mut offered = offered.borrow_mut();
        offered.retain(|(_, at)| at.elapsed() < std::time::Duration::from_secs(120));
        offered.iter().map(|(pair, _)| pair.clone()).collect()
    })
}

thread_local! {
    /// "Connect" buttons clicked a moment ago whose offer no error has answered yet.
    static PENDING: std::cell::RefCell<Vec<glib::WeakRef<gtk::Button>>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// An error came back: the offers sent just now are put back on their buttons to try again.
pub(in crate::window) fn offers_failed() {
    for button in PENDING.with(|pending| pending.take()) {
        if let Some(button) = button.upgrade() {
            button.set_label("Connect");
            button.set_sensitive(true);
        }
    }
}

/// The "Your devices" group.
pub(super) fn group(daemon: &DaemonHandle, words: &str) -> adw::PreferencesGroup {
    let devices = daemon.devices();
    let lines = lines(&devices);
    let group = groups::group("Your devices");
    group.set_description(Some(words));
    for line in &lines {
        let row = adw::ActionRow::builder()
            .title(esc(&line.name))
            .subtitle(esc(line.words()))
            .build();
        if let Some(text) = &line.round_trip {
            let chip = gtk::Label::new(Some(text));
            chip.add_css_class("dim-label");
            chip.set_valign(gtk::Align::Center);
            row.add_suffix(&chip);
        }
        group.add(&row);
    }
    let offered = offered_now();
    for offer in offers(&devices, &takes, &offered) {
        let row = adw::ActionRow::builder()
            .title(esc(offer.title()))
            .subtitle(OFFER_LINE)
            .build();
        let button = gtk::Button::with_label("Connect");
        button.set_valign(gtk::Align::Center);
        let (a, b) = (offer.a.0.clone(), offer.b.0.clone());
        let daemon = daemon.clone();
        button.connect_clicked(move |button| {
            daemon.send(DaemonCommand::Introduce(a.clone(), b.clone()));
            // "Offered" only once no error answered it; an error puts the button back.
            button.set_label("Offering\u{2026}");
            button.set_sensitive(false);
            let pair = (a.clone(), b.clone());
            let weak = button.downgrade();
            PENDING.with(|pending| pending.borrow_mut().push(weak.clone()));
            glib::timeout_add_local_once(std::time::Duration::from_secs(4), move || {
                let Some(button) = weak.upgrade() else { return };
                let still_pending = PENDING.with(|pending| {
                    let mut pending = pending.borrow_mut();
                    let before = pending.len();
                    pending.retain(|other| other != &weak);
                    pending.len() != before
                });
                if still_pending {
                    OFFERED.with(|offered| {
                        offered.borrow_mut().push((pair, std::time::Instant::now()))
                    });
                    button.set_label("Offered");
                }
            });
        });
        row.add_suffix(&button);
        group.add(&row);
    }
    group
}
