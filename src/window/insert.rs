//! The phone's camera in the window: the overview's Camera action, a
//! popover with Insert from the phone (F3) — a photo, a scanned document,
//! the text in a picture or a QR code — and a bar while a capture waits for
//! the phone, with Cancel.

use adw::prelude::*;

use super::DeviceView;
use crate::device_links::daemon::{DaemonCommand, DaemonHandle};

pub(crate) use crate::present::capture::{offered, CAPTURES};

fn row(icon: &str, label: &str) -> gtk::Button {
    let content = gtk::Box::builder().spacing(12).build();
    content.append(&gtk::Image::from_icon_name(icon));
    content.append(&gtk::Label::builder().label(label).xalign(0.0).build());
    gtk::Button::builder()
        .child(&content)
        .css_classes(["flat"])
        .build()
}

/// Attaches the Camera popover to the overview's round action.
pub(super) fn attach_menu(daemon: &DaemonHandle, device: &DeviceView, button: &gtk::Button) {
    let list = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(2)
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(6)
        .margin_end(6)
        .build();
    let popover = gtk::Popover::builder().child(&list).build();
    for (_, (kind, target, label, icon)) in offered(&device.id) {
        let item = row(icon, label);
        // Weakly: the popover owns this button, which owns this closure; a
        // strong reference back kept every rebuilt page's menu alive.
        let (daemon, id, popover) = (daemon.clone(), device.id.clone(), popover.downgrade());
        item.connect_clicked(move |_| {
            if let Some(popover) = popover.upgrade() {
                popover.popdown();
            }
            daemon.send(DaemonCommand::Capture(
                id.clone(),
                (*kind).into(),
                (*target).into(),
            ));
        });
        list.append(&item);
    }
    popover.set_parent(button);
    button.connect_destroy({
        let popover = popover.clone();
        move |_| popover.unparent()
    });
    let popover = popover.downgrade();
    button.connect_clicked(move |_| {
        if let Some(popover) = popover.upgrade() {
            popover.popup();
        }
    });
}

/// The bar while a capture waits for the phone.
pub(super) fn bar(daemon: &DaemonHandle, device: &DeviceView) -> Option<gtk::Box> {
    let capture = device.capture.as_ref()?;
    let what = match capture.kind.as_str() {
        "scan" => "a scanned document",
        "text" => "the text in a picture",
        "qr" => "a QR code",
        _ => "a photo",
    };
    let (headline, detail) = if capture.receiving {
        (
            format!("Receiving {what} from {}…", device.name),
            String::new(),
        )
    } else {
        (
            format!("Asking {} for {what}…", device.name),
            "Continue on the device".to_string(),
        )
    };
    let bar = super::ui_kit::banner::banner(
        super::ui_kit::banner::BannerKind::Info,
        "camera-photo-symbolic",
        &headline,
        (!detail.is_empty()).then_some(detail.as_str()),
    );
    let cancel = super::ui_kit::button(super::ui_kit::ButtonKind::Tonal, "Cancel", None);
    cancel.set_valign(gtk::Align::Center);
    let (daemon, id) = (daemon.clone(), device.id.clone());
    cancel.connect_clicked(move |_| {
        daemon.send(DaemonCommand::Capture(
            id.clone(),
            "cancel".into(),
            String::new(),
        ))
    });
    bar.add_action(&cancel);
    Some(bar.root)
}
