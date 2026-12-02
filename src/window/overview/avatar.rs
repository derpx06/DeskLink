//! The avatar of a Home notification row: the app's own icon when the phone
//! sent one, else its initial on one of six colours, the same colour for the
//! same app every time (`dl_av_*` tokens, white text >= 4.5:1).
//!
//! Sibling edges: none.

use super::*;
use crate::device_links::device::DeviceNotification;

/// The palette slot (0..6) of an app: a hash of its name, case folded, so it
/// never changes between runs, windows or builds.
pub(in crate::window) fn palette_slot(app: &str) -> usize {
    // FNV-1a, 32 bit.
    let hash = app
        .trim()
        .to_lowercase()
        .bytes()
        .fold(0x811c_9dc5_u32, |h, b| {
            (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
        });
    hash as usize % 6
}

/// The first letter or digit of the app (else of the title), upper case;
/// "?" when there is none, so a tile is never blank.
pub(super) fn initial(app: &str, title: &str) -> String {
    [app, title]
        .into_iter()
        .find_map(|words| words.chars().find(|c| c.is_alphanumeric()))
        .map_or("?".to_string(), |c| c.to_uppercase().collect())
}

/// The 36 px rounded square at the start of a row.
pub(super) fn avatar(notification: &DeviceNotification) -> gtk::Widget {
    let widget: gtk::Widget = match crate::window::notifications::app_texture(notification) {
        // The phone's icon on a plate of its own: a round or cut-out icon
        // (most are) is never a disc floating on the card, every row's mark
        // is the same 36 px rounded square.
        Some(texture) => {
            let plate = gtk::Box::builder()
                .halign(gtk::Align::Start)
                .hexpand(false)
                .width_request(36)
                .height_request(36)
                .css_classes(["home-av-plate"])
                .overflow(gtk::Overflow::Hidden)
                .accessible_role(gtk::AccessibleRole::Presentation)
                .build();
            plate.append(
                &gtk::Image::builder()
                    .paintable(&texture)
                    .pixel_size(28)
                    .hexpand(true)
                    .halign(gtk::Align::Center)
                    .valign(gtk::Align::Center)
                    .accessible_role(gtk::AccessibleRole::Presentation)
                    .build(),
            );
            plate.upcast()
        }
        None => {
            let tile = gtk::Box::builder()
                .halign(gtk::Align::Start)
                .hexpand(false)
                .width_request(36)
                .height_request(36)
                .css_classes([
                    "home-av".to_string(),
                    format!("home-av-{}", palette_slot(&notification.app_name)),
                ])
                .accessible_role(gtk::AccessibleRole::Presentation)
                .build();
            tile.append(
                &gtk::Label::builder()
                    .label(initial(&notification.app_name, &notification.title))
                    .hexpand(true)
                    .halign(gtk::Align::Center)
                    .build(),
            );
            tile.upcast()
        }
    };
    widget.set_valign(gtk::Align::Start);
    widget
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_keeps_its_colour_and_the_palette_is_used() {
        assert_eq!(palette_slot("WhatsApp"), palette_slot(" whatsapp "));
        // Pinned: a changed hash would recolour every app.
        assert_eq!(
            ["WhatsApp", "Signal", "GitHub", "Gmail", "Slack", "Maps"].map(palette_slot),
            [1, 3, 2, 1, 1, 0]
        );
        let used: std::collections::HashSet<_> =
            (0..60).map(|i| palette_slot(&format!("app {i}"))).collect();
        assert_eq!(used.len(), 6, "every slot is reachable");
    }

    #[test]
    fn the_initial_is_never_blank() {
        assert_eq!(initial("signal", ""), "S");
        assert_eq!(initial("", "Mara"), "M");
        assert_eq!(initial("…", ""), "?");
        assert_eq!(initial("élan", ""), "É");
    }
}
