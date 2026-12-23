//! "Talk on this computer": one row that takes a phone's calls onto this
//! computer's speaker and microphone over Bluetooth. It says the one thing
//! that is missing (Bluetooth off, the phone not paired) with the button that
//! does it, else it is a switch. Used in the Sound window and in Settings.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};

use super::{text, DeviceView};
use crate::device_links::daemon::{DaemonCommand, DaemonEvent, DaemonHandle};
use crate::platform::{BluetoothPhone, CallAudio, HandsFree, PairStep, Platform};

const TITLE: &str = "Talk on this computer during calls";

fn calls() -> std::sync::Arc<dyn HandsFree> {
    Platform::current().hands_free
}

/// What to type to get Bluetooth calls into the sound system here.
fn install() -> Option<String> {
    crate::platform::BLUETOOTH_CALLS.command(crate::platform::distro())
}

/// What the row says and offers for a state (`on`: the person turned it on).
fn words(state: &CallAudio, phone: &str, on: bool) -> (String, Option<&'static str>) {
    let (line, action): (String, _) = match state {
        CallAudio::NoBluetooth => ("This computer has no Bluetooth".into(), None),
        CallAudio::Off => ("Bluetooth is off here".into(), Some("Turn on")),
        CallAudio::NoHandsFree => (
            "This computer's sound system cannot take calls yet".into(),
            install().map(|_| "Copy command"),
        ),
        CallAudio::NotPaired | CallAudio::Which(_) => {
            ("Not paired over Bluetooth yet".into(), Some("Pair"))
        }
        CallAudio::Phone(found) if on && found.connected => {
            ("On: the sound of every call comes here".into(), None)
        }
        CallAudio::Phone(_) if on => (
            format!("On, and connects when {phone} is near with Bluetooth on"),
            None,
        ),
        CallAudio::Phone(_) => ("Over Bluetooth, like a car's hands-free".into(), None),
    };
    (line, action)
}

/// A phone that is another of this computer's devices is never offered as
/// `phone`: its calls would come here under the wrong name.
fn without_others(state: CallAudio, others: &[String]) -> CallAudio {
    let CallAudio::Which(mut phones) = state else {
        return state;
    };
    phones.retain(|found| {
        !others
            .iter()
            .any(|name| name.eq_ignore_ascii_case(&found.name))
    });
    if phones.is_empty() {
        CallAudio::NotPaired
    } else {
        CallAudio::Which(phones)
    }
}

struct Row {
    daemon: DaemonHandle,
    id: String,
    phone: String,
    /// Weakly: the widget keeps this.
    line: glib::WeakRef<adw::ActionRow>,
    /// Holds the control of the moment: a switch, a button or a spinner.
    end: gtk::Box,
}

/// "Talk here" on a call: a phone already paired over Bluetooth is connected
/// at once, and stays set up for its next calls. Anything else opens the
/// Sound window, whose row has the one missing step.
pub(super) fn talk_here(daemon: &DaemonHandle, device: &DeviceView, button: &gtk::Button) {
    let row = Rc::new(Row {
        daemon: daemon.clone(),
        id: device.id.clone(),
        phone: device.name.clone(),
        line: glib::WeakRef::new(),
        end: gtk::Box::default(),
    });
    let (phone, chosen, others) = (row.phone.clone(), row.chosen(), row.others());
    let (button, device) = (button.clone(), device.clone());
    button.set_sensitive(false);
    glib::spawn_future_local(async move {
        let state = gio::spawn_blocking(move || {
            without_others(calls().status(&phone, chosen.as_deref()), &others)
        })
        .await
        .unwrap_or(CallAudio::NoBluetooth);
        if let CallAudio::Phone(found) = state {
            let address = found.address.clone();
            let done = gio::spawn_blocking(move || calls().connect(&found, true))
                .await
                .unwrap_or_else(|_| Err("Bluetooth did not answer".into()));
            match done {
                Ok(()) => row
                    .daemon
                    .send(DaemonCommand::SetTalkHere(row.id.clone(), Some(address))),
                Err(why) => {
                    crate::device_links::webrtc::capture::notify(DaemonEvent::CallRefused {
                        message: why,
                    })
                }
            }
        } else if button.root().is_some() {
            super::sound::show(&row.daemon, &device, &button);
        }
        button.set_sensitive(true);
    });
}

/// The row, looking at Bluetooth as it is made.
pub(super) fn row(daemon: &DaemonHandle, device: &DeviceView) -> adw::ActionRow {
    let line = adw::ActionRow::builder()
        .title(TITLE)
        .subtitle("Looking at Bluetooth…")
        .build();
    line.set_widget_name("call-audio");
    super::prefs::with_icon(&line, "call-start-symbolic");
    let end = gtk::Box::builder().valign(gtk::Align::Center).build();
    line.add_suffix(&end);
    let row = Rc::new(Row {
        daemon: daemon.clone(),
        id: device.id.clone(),
        phone: device.name.clone(),
        line: line.downgrade(),
        end,
    });
    row.look();
    // The widget keeps the row; what the row starts holds it weakly.
    line.connect_destroy(move |_| {
        let _ = &row;
    });
    line
}

impl Row {
    fn chosen(&self) -> Option<String> {
        crate::device_links::config::app_settings()
            .talk_here
            .get(&self.id)
            .cloned()
    }

    /// The names of the other devices paired with DeskLink.
    fn others(&self) -> Vec<String> {
        let devices = self.daemon.devices().into_iter();
        devices
            .filter(|other| other.trusted && other.id != self.id && other.name != self.phone)
            .map(|other| other.name)
            .collect()
    }

    /// Runs `work` off the main thread, then `then` on the row if it is still there.
    fn off_thread<T: Send + 'static>(
        self: &Rc<Self>,
        work: impl FnOnce() -> T + Send + 'static,
        then: impl FnOnce(&Rc<Self>, T) + 'static,
    ) {
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            if let (Ok(done), Some(row)) = (gio::spawn_blocking(work).await, weak.upgrade()) {
                then(&row, done);
            }
        });
    }

    fn look(self: &Rc<Self>) {
        let (phone, chosen, others) = (self.phone.clone(), self.chosen(), self.others());
        self.off_thread(
            move || without_others(calls().status(&phone, chosen.as_deref()), &others),
            |row, state| row.show(&state),
        );
    }

    fn say(&self, words: &str) {
        if let Some(line) = self.line.upgrade() {
            line.set_subtitle(&glib::markup_escape_text(words));
        }
    }

    fn clear(container: &gtk::Box) {
        while let Some(child) = container.first_child() {
            container.remove(&child);
        }
    }

    fn busy(&self, words: &str) {
        self.say(words);
        Self::clear(&self.end);
        self.end
            .append(&gtk::Spinner::builder().spinning(true).build());
    }

    fn failed(self: &Rc<Self>, why: &str) {
        // The row looks again (its control comes back), then says why.
        let (phone, chosen, why) = (self.phone.clone(), self.chosen(), why.to_string());
        let others = self.others();
        self.off_thread(
            move || without_others(calls().status(&phone, chosen.as_deref()), &others),
            move |row, state| {
                row.show(&state);
                row.say(&why);
            },
        );
    }

    fn show(self: &Rc<Self>, state: &CallAudio) {
        let on = self.chosen().is_some();
        let (line, action) = words(state, &self.phone, on);
        self.say(&line);
        Self::clear(&self.end);
        if let CallAudio::Phone(found) = state {
            let switch = gtk::Switch::builder().active(on).build();
            switch.update_property(&[gtk::accessible::Property::Label(TITLE)]);
            switch.set_widget_name("switch:calls-here");
            let (weak, found) = (Rc::downgrade(self), found.clone());
            switch.connect_active_notify(move |switch| {
                if let Some(row) = weak.upgrade() {
                    row.turn(found.clone(), switch.is_active());
                }
            });
            self.end.append(&switch);
        }
        if let Some(action) = action {
            let button = super::ui_kit::button(super::ui_kit::ButtonKind::Outline, action, None);
            let (weak, state) = (Rc::downgrade(self), state.clone());
            button.connect_clicked(move |_| {
                let Some(row) = weak.upgrade() else { return };
                match &state {
                    CallAudio::Off => {
                        row.busy("Turning Bluetooth on…");
                        row.off_thread(
                            || calls().power_on(),
                            |row, done| match done {
                                Ok(()) => row.look(),
                                Err(why) => row.failed(&why),
                            },
                        );
                    }
                    CallAudio::Which(phones) => row.choose(phones),
                    CallAudio::NoHandsFree => {
                        if let Some(command) = install() {
                            row.end.clipboard().set_text(&command);
                            row.say("Copied. Run it in a terminal, then log out and in again");
                        }
                    }
                    _ => row.pair(),
                }
            });
            self.end.append(&button);
        }
    }

    /// The switch: the choice is kept once the phone's calls really moved.
    fn turn(self: &Rc<Self>, found: BluetoothPhone, on: bool) {
        self.busy(if on {
            "Connecting…"
        } else {
            "Giving calls back…"
        });
        if !on {
            // Off is off even when the phone is out of reach.
            self.daemon
                .send(DaemonCommand::SetTalkHere(self.id.clone(), None));
        }
        let address = found.address.clone();
        self.off_thread(
            move || calls().connect(&found, on),
            move |row, done| match done {
                Ok(()) if on => {
                    row.daemon
                        .send(DaemonCommand::SetTalkHere(row.id.clone(), Some(address)));
                    row.settle(on);
                }
                Ok(()) => row.settle(on),
                Err(why) => row.failed(&why),
            },
        );
    }

    /// Looks again once the setting has been saved (the daemon's thread).
    fn settle(self: &Rc<Self>, on: bool) {
        let weak = Rc::downgrade(self);
        let mut tries = 0;
        glib::timeout_add_local(std::time::Duration::from_millis(100), move || {
            tries += 1;
            let Some(row) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if row.chosen().is_some() == on || tries > 20 {
                row.look();
                return glib::ControlFlow::Break;
            }
            glib::ControlFlow::Continue
        });
    }

    /// Phones are paired and none has this one's name: most likely it is not
    /// paired yet, so that comes first. One of them only when the person says
    /// so: a wrong one would bring somebody else's calls here.
    fn choose(self: &Rc<Self>, phones: &[BluetoothPhone]) {
        let dialog = super::ui_kit::alert(
            Some(&format!("Pair {}", self.phone)),
            Some("Already paired under another name? Choose it here."),
        );
        // Stacked answers go up from the first: Cancel at the bottom.
        dialog.add_response("close", "Cancel");
        for (index, found) in phones.iter().enumerate().rev() {
            dialog.add_response(&index.to_string(), &found.name);
        }
        dialog.add_response("pair", "Pair now");
        dialog.set_response_appearance("pair", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("pair"));
        dialog.set_close_response("close");
        let (weak, phones) = (Rc::downgrade(self), phones.to_vec());
        dialog.connect_response(None, move |_, response| {
            let Some(row) = weak.upgrade() else { return };
            if response == "pair" {
                row.pair();
            } else if let Some(found) = response.parse().ok().and_then(|n: usize| phones.get(n)) {
                row.turn(found.clone(), true);
            }
        });
        dialog.present(Some(&self.end));
    }

    /// Pairing has its own window: the code to compare must not go with a
    /// click elsewhere.
    fn pair(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        pair_dialog(&self.end, &self.daemon, &self.id, &self.phone, move || {
            if let Some(row) = weak.upgrade() {
                row.look();
            }
        });
    }
}

/// "Pair over Bluetooth": what to tap on the phone, the code to compare, and
/// how it ended. The phone's calls are turned on here as soon as it is paired.
/// Closing it stops the pairing.
fn pair_dialog(
    parent: &impl IsA<gtk::Widget>,
    daemon: &DaemonHandle,
    id: &str,
    phone: &str,
    closed: impl Fn() + 'static,
) {
    use super::ui_kit::{alert, button, ButtonKind};
    type Answer = Rc<RefCell<Option<Box<dyn FnOnce(bool)>>>>;
    let dialog = alert(
        Some(&format!("Pair {phone} over Bluetooth")),
        Some("Getting ready…"),
    );
    dialog.add_response("close", "Cancel");
    dialog.set_close_response("close");
    let extra = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(16)
        .halign(gtk::Align::Center)
        .build();
    let spinner = gtk::Spinner::builder()
        .spinning(true)
        .width_request(24)
        .height_request(24)
        .halign(gtk::Align::Center)
        .build();
    let digits = text("", &["title-1", "numeric"]);
    digits.set_xalign(0.5);
    digits.set_selectable(false);
    digits.set_visible(false);
    let same = button(ButtonKind::Primary, "The codes match", None);
    same.set_visible(false);
    // Out of the alert's grey: this is the one answer that goes on.
    same.add_css_class("suggested");
    extra.append(&spinner);
    extra.append(&digits);
    extra.append(&same);
    dialog.set_extra_child(Some(&extra));

    let answer: Answer = Rc::default();
    let pairing: Rc<RefCell<Option<Box<dyn std::any::Any>>>> = Rc::default();
    same.connect_clicked({
        let (answer, spinner, digits) = (answer.clone(), spinner.clone(), digits.clone());
        let dialog = dialog.downgrade();
        move |same| {
            if let Some(dialog) = dialog.upgrade() {
                dialog.set_body("Pairing…");
            }
            if let Some(answer) = answer.take() {
                answer(true);
            }
            same.set_visible(false);
            digits.set_visible(false);
            spinner.set_visible(true);
        }
    });
    dialog.connect_closed({
        let (answer, pairing) = (answer.clone(), pairing.clone());
        move |_| {
            // Closed on an open question: the answer is no.
            if let Some(answer) = answer.take() {
                answer(false);
            }
            pairing.replace(None);
            closed();
        }
    });

    let weak = dialog.downgrade();
    let (daemon, id, phone) = (daemon.clone(), id.to_string(), phone.to_string());
    let name = phone.clone();
    // Weakly: the pairing owns this closure and is owned by the dialog.
    let held = Rc::downgrade(&pairing);
    let step = move |step: PairStep| {
        let Some(dialog) = weak.upgrade() else { return };
        let end = |words: &str| {
            spinner.set_visible(false);
            digits.set_visible(false);
            same.set_visible(false);
            dialog.set_body(words);
            dialog.set_response_label("close", "Done");
            if let Some(held) = held.upgrade() {
                held.replace(None);
            }
        };
        match step {
            PairStep::Waiting { computer } => dialog.set_body(&format!(
                "Open Bluetooth settings on {phone} and wait there: it will ask to pair with “{computer}”."
            )),
            PairStep::Code {
                code,
                answer: reply,
            } => {
                dialog.set_body(&format!("Does {phone} show this code? Tap Pair there too."));
                digits.set_label(&code);
                digits.set_visible(true);
                same.set_visible(true);
                spinner.set_visible(false);
                // A question replaced by a newer one is answered no.
                if let Some(old) = answer.replace(Some(reply)) {
                    old(false);
                }
                same.grab_focus();
            }
            PairStep::Paired(found) => {
                digits.set_visible(false);
                same.set_visible(false);
                spinner.set_visible(true);
                dialog.set_body(&format!("Paired. Bringing {phone}'s calls here…"));
                let (weak, daemon, id, phone) = (
                    dialog.downgrade(),
                    daemon.clone(),
                    id.clone(),
                    phone.clone(),
                );
                let (spinner, held) = (spinner.clone(), held.clone());
                glib::spawn_future_local(async move {
                    let address = found.address.clone();
                    let done = gio::spawn_blocking(move || calls().connect(&found, true))
                        .await
                        .unwrap_or_else(|_| Err("Bluetooth did not answer".into()));
                    // Kept even when it did not connect now: it is tried
                    // again when the phone is in a call.
                    daemon.send(DaemonCommand::SetTalkHere(id, Some(address)));
                    if let Some(held) = held.upgrade() {
                        held.replace(None);
                    }
                    let Some(dialog) = weak.upgrade() else { return };
                    spinner.set_visible(false);
                    dialog.set_response_label("close", "Done");
                    dialog.set_body(&match done {
                        // Android brings all of its sound to what it pairs with.
                        Ok(()) => format!(
                            "Done. You can talk here during {phone}'s calls.\n\nMusic from it plays here too. For calls only, turn off “Media audio” for this computer in its Bluetooth settings."
                        ),
                        Err(why) => format!("Paired, but calls did not come here yet. {why}."),
                    });
                });
            }
            PairStep::Ended(why) => end(&format!("{why}.")),
        }
    };
    let step: Rc<dyn Fn(PairStep)> = Rc::new(step);
    dialog.present(Some(parent));
    match calls().pair(&name, step.clone()) {
        Ok(handle) => {
            pairing.replace(Some(handle));
        }
        Err(why) => step(PairStep::Ended(why)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_row_names_the_one_missing_step_and_the_button_that_does_it() {
        let phone = |connected| {
            CallAudio::Phone(BluetoothPhone {
                path: "/p".into(),
                address: "AA".into(),
                name: "Pixel".into(),
                connected,
            })
        };
        let said = |state: &CallAudio, on| words(state, "Pixel", on);
        assert_eq!(said(&CallAudio::Off, false).1, Some("Turn on"));
        assert_eq!(said(&CallAudio::NotPaired, false).1, Some("Pair"));
        assert_eq!(said(&CallAudio::NoBluetooth, false).1, None);
        assert!(said(&CallAudio::NoHandsFree, false)
            .0
            .contains("sound system"));
        assert!(said(&phone(true), true).0.starts_with("On: the sound"));
        assert!(said(&phone(false), true)
            .0
            .contains("connects when Pixel is near"));
        assert!(said(&phone(true), false).0.contains("hands-free"));
    }

    /// Seen on a real tablet: the only Bluetooth phone was the owner's other
    /// device, and it was offered as the tablet.
    #[test]
    fn another_of_this_computers_devices_is_never_offered() {
        let found = |name: &str| BluetoothPhone {
            path: "/p".into(),
            address: name.into(),
            name: name.into(),
            connected: false,
        };
        let others = ["realme P3 5G".to_string()];
        let both = CallAudio::Which(vec![found("Realme P3 5G"), found("Mum's phone")]);
        assert_eq!(
            without_others(both, &others),
            CallAudio::Which(vec![found("Mum's phone")])
        );
        assert_eq!(
            without_others(CallAudio::Which(vec![found("realme P3 5G")]), &others),
            CallAudio::NotPaired
        );
        assert_eq!(without_others(CallAudio::Off, &others), CallAudio::Off);
    }
}
