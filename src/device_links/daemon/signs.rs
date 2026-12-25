//! What the system says that touches the links: the network changed, the computer woke up. Watched on the main loop, for
//! as long as the process lives.

use std::cell::Cell;
use std::rc::Rc;

use gtk::gio::prelude::*;
use gtk::{gio, glib};

use super::DaemonCommand;
use crate::platform::Platform;

/// The network and the links need this long to come back.
const SETTLED: u32 = 2;

pub(crate) fn watch(platform: &Platform, send: impl Fn(DaemonCommand) + Clone + 'static) {
    let resumed = send.clone();
    platform.lock.watch_resume(Box::new(move || {
        // At once: the first click after a wake must not trust clocks that stood still.
        resumed(DaemonCommand::Resumed);
        let resumed = resumed.clone();
        glib::timeout_add_seconds_local_once(SETTLED, move || {
            resumed(DaemonCommand::NetworkChanged);
        });
    }));
    // One switch fires several signals, so the last counts; the daemon acts only on a real change.
    let pending: Rc<Cell<Option<glib::SourceId>>> = Rc::default();
    gio::NetworkMonitor::default().connect_network_changed(move |_, _| {
        if let Some(source) = pending.take() {
            source.remove();
        }
        let (send, waiting) = (send.clone(), pending.clone());
        pending.set(Some(glib::timeout_add_seconds_local_once(
            SETTLED,
            move || {
                waiting.set(None);
                send(DaemonCommand::NetworkMaybeChanged);
            },
        )));
    });
}

/// Whether the computer has any network at all.
pub(crate) fn online() -> bool {
    crate::device_links::walk_away::network_is_up(gio::NetworkMonitor::default().connectivity())
}
