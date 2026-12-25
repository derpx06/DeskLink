//! Transfers that failed: the last few kept to show, their plain-words
//! reasons, and their rows with Try again.
//!
//! Sibling edges: none (the parent's helpers).

use super::*;

/// The failures part of the page.
pub(super) struct FailureList {
    pub(super) list: gtk::Box,
    pub(super) kept: RefCell<Failures>,
    /// What is drawn now, so the list is rebuilt only when it changes.
    /// `None`: nothing drawn that can be trusted (the next sync redraws).
    drawn: RefCell<Option<Vec<Failure>>>,
}

impl FailureList {
    pub(super) fn new() -> Rc<Self> {
        let list = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(8)
            .visible(false)
            .build();
        list.update_property(&[gtk::accessible::Property::Label("Failed transfers")]);
        Rc::new(Self {
            list,
            kept: RefCell::new(Failures::from_now()),
            drawn: RefCell::default(),
        })
    }

    /// Reads the outcomes since last time and redraws when the list changed.
    pub(super) fn sync(self: &Rc<Self>, daemon: &DaemonHandle, device: &str) {
        self.kept.borrow_mut().read();
        #[allow(unused_mut)]
        let mut shown: Vec<Failure> = self
            .kept
            .borrow()
            .all()
            .iter()
            .filter(|failure| failure.device_id == device)
            .cloned()
            .collect();
        #[cfg(debug_assertions)]
        shown.extend(debug_failures(device));
        if self.drawn.borrow().as_ref() == Some(&shown) {
            return;
        }
        while let Some(child) = self.list.first_child() {
            self.list.remove(&child);
        }
        for failure in shown.iter().rev() {
            self.list.append(&failed_row(self, daemon, failure));
        }
        self.list.set_visible(!shown.is_empty());
        self.drawn.replace(Some(shown));
        // A notice drawn now stacks its buttons under its words on a narrow
        // window (the layout pass is what does it).
        if let Some(window) = self.list.root().and_downcast::<DesklinkWindow>() {
            window.apply_layout();
        }
    }

    pub(super) fn forget(&self, id: &str) {
        self.kept.borrow_mut().forget(id);
        self.drawn.replace(None);
    }
}

/// A failed transfer, as a flat error notice: what did not go, why, what to
/// do about it, and Try again when the file is still known.
fn failed_row(failures: &Rc<FailureList>, daemon: &DaemonHandle, failure: &Failure) -> gtk::Box {
    let verb = if failure.incoming { "receive" } else { "send" };
    let (title, detail) = (failure.title(), failure.detail());
    let notice = ui_kit::banner::banner(
        ui_kit::banner::BannerKind::Error,
        "desklink-error-symbolic",
        &title,
        Some(&detail),
    );
    notice.root.add_css_class("files-notice");
    if let (Some(path), false) = (&failure.retry, failure.device_id.is_empty()) {
        let again = ui_kit::button(ButtonKind::Tonal, "Try again", None);
        again.set_tooltip_text(Some("Send this file again"));
        again.update_property(&[gtk::accessible::Property::Label(&format!(
            "Try sending {} again",
            failure.name
        ))]);
        let (failures, daemon, device, path, id) = (
            Rc::downgrade(failures),
            daemon.clone(),
            failure.device_id.clone(),
            path.clone(),
            failure.id.clone(),
        );
        again.connect_clicked(move |button| {
            // Once is enough: the row goes at the next sync, and a second
            // activation before then asks for nothing.
            if !button.is_sensitive() {
                return;
            }
            button.set_sensitive(false);
            daemon.send(DaemonCommand::SendFile(device.clone(), path.clone()));
            if let Some(failures) = failures.upgrade() {
                failures.forget(&id);
            }
        });
        notice.add_action(&again);
    }
    let dismiss = ui_kit::button(ButtonKind::Text, "Dismiss", None);
    dismiss.update_property(&[gtk::accessible::Property::Label(&format!(
        "Dismiss the failed {verb} of {}",
        failure.name
    ))]);
    {
        let (failures, id) = (Rc::downgrade(failures), failure.id.clone());
        dismiss.connect_clicked(move |_| {
            if let Some(failures) = failures.upgrade() {
                failures.forget(&id);
            }
        });
    }
    notice.add_action(&dismiss);
    // The banner's spoken text is its title and detail; the verb stays for
    // the label tests and readers pin ("could not send").
    notice
        .root
        .update_property(&[gtk::accessible::Property::Label(&format!(
            "{}: could not {verb}. {}",
            failure.name, detail
        ))]);
    notice.root
}
