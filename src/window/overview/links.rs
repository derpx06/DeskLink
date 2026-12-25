//! Sending a link to the phone: the dialog. What counts as a link is `present::links`.
//!
//! Sibling edges: none.

use super::*;
pub(crate) use crate::present::links::link_to_send;
use crate::present::links::SEND_A_LINK;

/// "Send a link": a URL to open on the phone.
pub(in crate::window) fn show_send_link_dialog(
    daemon: DaemonHandle,
    device_id: String,
    device_name: &str,
    parent: &impl IsA<gtk::Widget>,
) {
    let entry = adw::EntryRow::builder()
        .title(SEND_A_LINK.1)
        .input_purpose(gtk::InputPurpose::Url)
        .activates_default(true)
        .build();
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    list.append(&entry);
    list.set_width_request(280);
    let dialog = crate::window::ui_kit::alert(
        Some(SEND_A_LINK.0),
        Some(&crate::present::links::opens_on(device_name)),
    );
    dialog.add_responses(&[("cancel", "_Cancel"), ("send", "_Send")]);
    dialog.set_response_appearance("send", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("send"));
    dialog.set_close_response("cancel");
    dialog.set_response_enabled("send", false);
    dialog.set_extra_child(Some(&list));
    {
        let dialog = dialog.downgrade();
        entry.connect_changed(move |entry| {
            if let Some(dialog) = dialog.upgrade() {
                dialog.set_response_enabled("send", link_to_send(&entry.text()).is_some());
            }
        });
    }
    let toast_target = parent.as_ref().clone();
    dialog.choose(parent, gtk::gio::Cancellable::NONE, move |response| {
        if response != "send" {
            return;
        }
        if let Some(link) = link_to_send(&entry.text()) {
            daemon.send(DaemonCommand::SendShareText(device_id.clone(), link));
            toast_from(&toast_target, SEND_A_LINK.2);
        }
    });
}
