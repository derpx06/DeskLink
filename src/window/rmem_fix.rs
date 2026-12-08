//! System check: "Screen sharing quality is limited by a system setting".
//!
//! The kernel caps a socket's receive buffer at twice `net.core.rmem_max`
//! (212992 by default, so 416 KiB), and a phone's screen at 24 Mbps is what
//! that holds. A bigger `rmem_max` lets DeskLink tell the phone it may send up
//! to 40 Mbps. The row is shown only when the grant read back from a live
//! connection is below that; the Fix runs one `pkexec` command on an explicit
//! click, never by itself, and never on a Flatpak (no host access: words only).

use adw::prelude::*;
use gtk::{gio, glib};

use super::ui_kit::{button, ButtonKind};

/// The value the package's sysctl drop-in sets too (`data/60-desklink.conf`).
const RMEM_MAX: u32 = 8_388_608;

/// The exact command the Fix runs, as shown before it is asked for.
pub(crate) fn fix_command() -> [String; 4] {
    [
        "pkexec".into(),
        "sysctl".into(),
        "-w".into(),
        format!("net.core.rmem_max={RMEM_MAX}"),
    ]
}

/// What the row says, and what its button changes.
pub(crate) fn words(flatpak: bool) -> String {
    let command = fix_command().join(" ");
    let permanent = "Distribution packages of DeskLink keep it after a restart (/usr/lib/sysctl.d/60-desklink.conf); otherwise add the line net.core.rmem_max = 8388608 to a file in /etc/sysctl.d/.";
    if flatpak {
        format!(
            "Screen sharing quality is limited by a system setting: this computer's network receive buffer \
             (net.core.rmem_max) is small, so the phone's picture is held to 24 Mbps. A Flatpak cannot change \
             it. On the host, run: sudo sysctl -w net.core.rmem_max={RMEM_MAX}. {permanent}"
        )
    } else {
        format!(
            "Screen sharing quality is limited by a system setting: this computer's network receive buffer \
             (net.core.rmem_max) is small, so the phone's picture is held to 24 Mbps. Fix runs \"{command}\" \
             after you confirm your password. It only raises that one value, lasts until this computer restarts, \
             and applies to the next connection. {permanent}"
        )
    }
}

/// The words to show after the Fix ran with `code` (`None`: killed by a signal) and `stderr`.
pub(crate) fn outcome(code: Option<i32>, stderr: &str) -> String {
    match code {
        Some(0) => {
            "Receive buffer raised until restart. Reconnect the phone for it to apply.".into()
        }
        // pkexec: 126 = not authorised, 127 = the dialog was dismissed.
        Some(126) | Some(127) => "Cancelled: nothing was changed.".into(),
        _ => format!(
            "The change failed: {}",
            stderr.trim().lines().last().unwrap_or("no reason given")
        ),
    }
}

/// The row, or `None` when the grant is large enough (or not read yet).
pub(crate) fn row() -> Option<gtk::Widget> {
    if !crate::device_links::webrtc::receive_buffer_is_small() {
        return None;
    }
    let flatpak = crate::device_links::pty::host::in_flatpak();
    let column = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .margin_top(12)
        .build();
    column.append(
        &gtk::Label::builder()
            .label(words(flatpak))
            .wrap(true)
            .xalign(0.0)
            .selectable(true)
            .css_classes(["dl-secondary", "sc-sub"])
            .build(),
    );
    if !flatpak {
        let fix = button(ButtonKind::Tonal, "Fix", None);
        fix.set_halign(gtk::Align::Start);
        fix.connect_clicked(|fix| {
            fix.set_sensitive(false);
            let fix = fix.clone();
            glib::spawn_future_local(async move {
                let command = fix_command();
                let result = gio::spawn_blocking(move || {
                    std::process::Command::new(&command[0])
                        .args(&command[1..])
                        .output()
                })
                .await;
                let said = match result {
                    Ok(Ok(output)) => outcome(
                        output.status.code(),
                        &String::from_utf8_lossy(&output.stderr),
                    ),
                    Ok(Err(error)) => format!("The change failed: {error} (is pkexec installed?)"),
                    Err(_) => "The change failed: it did not finish.".into(),
                };
                super::toast_from(&fix, &said);
                fix.set_sensitive(true);
            });
        });
        column.append(&fix);
    }
    Some(column.upcast())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fix_is_one_visible_command_that_only_sets_one_value() {
        assert_eq!(
            fix_command().join(" "),
            "pkexec sysctl -w net.core.rmem_max=8388608"
        );
        let shown = words(false);
        assert!(shown.contains(&fix_command().join(" ")));
        assert!(shown.contains("until this computer restarts"));
    }

    #[test]
    fn a_flatpak_gets_the_explanation_and_no_pkexec() {
        let shown = words(true);
        assert!(!shown.contains("pkexec"));
        assert!(shown.contains("sudo sysctl -w net.core.rmem_max=8388608"));
    }

    #[test]
    fn every_outcome_is_said() {
        assert!(outcome(Some(0), "").contains("raised"));
        assert!(outcome(Some(126), "").contains("nothing was changed"));
        assert!(outcome(Some(127), "").contains("nothing was changed"));
        assert!(outcome(Some(1), "boom\n").contains("boom"));
        assert!(outcome(None, "").contains("failed"));
    }
}
