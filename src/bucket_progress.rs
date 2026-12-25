//! The clock of `present::progress`: how far the Bucket's files have got, sampled on the GTK main loop by one timer,
//! every [`BUSY_TICK`] while anything moves and every [`IDLE_TICK`] otherwise, for the window's live widgets and the
//! "up to date" notification. Sampling is a short lock on the board and arithmetic, never I/O.

use std::cell::RefCell;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;

use crate::present::messages::{self, Tell};
pub(crate) use crate::present::progress::*;

thread_local! {
    /// Called after each sample (the window's live widgets); `false` removes.
    static LISTENERS: RefCell<Vec<Box<dyn Fn() -> bool>>> = RefCell::new(Vec::new());
}

/// Runs `listener` on the main loop after every sample, until it says no.
pub(crate) fn on_tick(listener: impl Fn() -> bool + 'static) {
    LISTENERS.with(|listeners| listeners.borrow_mut().push(Box::new(listener)));
}

thread_local! {
    /// The sampler's wait now pending, and the application it samples for.
    static PENDING: RefCell<Option<glib::SourceId>> = const { RefCell::new(None) };
    static APP: RefCell<Option<glib::WeakRef<crate::application::DesklinkApplication>>> =
        const { RefCell::new(None) };
}

/// Starts sampling, for as long as the application runs.
pub(crate) fn start(app: &crate::application::DesklinkApplication) {
    APP.with(|slot| slot.replace(Some(app.downgrade())));
    // Who is reachable changed, or a window was shown: look now.
    crate::ticker::on_nudge(|| {
        let app = APP.with(|slot| slot.borrow().clone());
        let waiting = PENDING.with(|pending| pending.take());
        if let (Some(app), Some(waiting)) = (app, waiting) {
            waiting.remove();
            schedule(app, Duration::ZERO);
        }
    });
    schedule(app.downgrade(), IDLE_TICK);
}

fn schedule(app: glib::WeakRef<crate::application::DesklinkApplication>, delay: Duration) {
    let id = glib::timeout_add_local_once(delay, move || {
        PENDING.with(|pending| pending.take());
        let Some(strong) = app.upgrade() else {
            return;
        };
        let busy = crate::guard("bucket progress", false, || tick(&strong));
        // Idle: at the pace of the other tickers (every second while a window
        // shows or a phone is reachable, slowly with neither).
        let idle = Duration::from_secs(u64::from(crate::device_links::daemon::tick_seconds()))
            .max(IDLE_TICK);
        schedule(app, if busy { BUSY_TICK } else { idle });
    });
    PENDING.with(|pending| pending.replace(Some(id)));
}

/// One sample: the board, the listeners, the notification. Whether
/// anything is moving.
fn tick(app: &crate::application::DesklinkApplication) -> bool {
    let (ended, busy) = look();
    let listeners = LISTENERS.with(|listeners| listeners.take());
    let kept: Vec<_> = listeners
        .into_iter()
        .filter(|listener| listener())
        .collect();
    LISTENERS.with(|listeners| {
        let mut listeners = listeners.borrow_mut();
        let added = std::mem::take(&mut *listeners);
        *listeners = kept;
        listeners.extend(added);
    });
    // What an add left out (too deep, too big, full…): said in the window
    // when it is in front, else as a notification.
    while let Some(message) = crate::device_links::folders::take_report() {
        let window = app.windows().into_iter().find(|window| window.is_active());
        match window.and_downcast::<crate::DesklinkWindow>() {
            Some(window) => window.show_feature_toast(&message),
            None => app.tell(Tell::Say(messages::bucket_report(&message))),
        }
    }
    for sync in ended.iter().filter(|sync| announced(sync)) {
        // Not while the user is looking at DeskLink.
        if app.windows().iter().any(|window| window.is_active()) {
            continue;
        }
        let name = app
            .daemon_handle()
            .and_then(|daemon| {
                let mut devices = daemon.devices().into_iter();
                devices.find(|device| device.id == sync.device)
            })
            .map_or_else(|| "your device".to_string(), |device| device.name);
        app.tell(Tell::Say(messages::bucket_synced(sync, &name)));
    }
    busy
}

#[cfg(test)]
mod tests {
    /// One size formatter for the whole app (the phone says "MiB" too): no
    /// file shows a size through GLib's decimal one.
    #[test]
    fn no_size_is_shown_in_decimal_units() {
        let needle = ["glib::format", "_size("].concat();
        let mut found = Vec::new();
        let manifest = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let mut stack = vec![manifest.join("src"), manifest.join("core/src")];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|ext| ext == "rs")
                    && std::fs::read_to_string(&path).unwrap().contains(&needle)
                {
                    found.push(path);
                }
            }
        }
        assert!(found.is_empty(), "decimal sizes in {found:?}");
    }
}
