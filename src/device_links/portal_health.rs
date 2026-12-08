//! Whether the desktop portals can be trusted to answer: the frontend
//! (`org.freedesktop.portal.Desktop`) and, on GNOME, its backend. After a
//! login where the backend started late the frontend can keep reporting "no
//! capabilities" for the whole session while the backend has them; a check
//! made once would then hide Glide and Extend until DeskLink restarts.
//!
//! [`classify`] and [`retry_delay`] are pure; [`check`] reads the bus.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use gtk::gio;
use gtk::glib::{self, prelude::*};

pub(crate) const FRONTEND_BUS: &str = "org.freedesktop.portal.Desktop";
pub(crate) const GNOME_BACKEND_BUS: &str = "org.freedesktop.impl.portal.desktop.gnome";
pub(crate) const KDE_BACKEND_BUS: &str = "org.freedesktop.impl.portal.desktop.kde";
const PATH: &str = "/org/freedesktop/portal/desktop";
const CALL_TIMEOUT_MS: i32 = 3_000;

/// Shown when [`Health::FrontendStale`], naming the desktop.
pub(crate) fn stale_words_for(desktop: crate::desktop_env::Desktop) -> &'static str {
    use crate::desktop_env::Desktop;
    match desktop {
        Desktop::Gnome => "GNOME's screen sharing service started incompletely",
        Desktop::Kde => "Plasma's screen sharing service started incompletely",
        _ => "The desktop's screen sharing service started incompletely",
    }
}

pub(crate) fn stale_words() -> &'static str {
    stale_words_for(crate::desktop_env::current())
}

/// Whether `words` are one of the stale texts.
pub(crate) fn is_stale_words(words: &str) -> bool {
    use crate::desktop_env::Desktop::{Gnome, Kde, Other};
    [Gnome, Kde, Other]
        .into_iter()
        .any(|desktop| stale_words_for(desktop) == words)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Health {
    /// The frontend offers every wanted bit.
    Healthy,
    /// A healthy portal that really lacks them: final.
    Unsupported,
    /// The frontend says no while the GNOME backend has them: it started
    /// incompletely; restarting the frontend fixes it.
    FrontendStale,
    /// The desktop's backend is not on the bus (yet): try again.
    BackendMissing,
    /// The frontend says no and this desktop's backend is not one we can ask
    /// (not GNOME or Plasma): neither stale nor known unsupported. Try again.
    Unknown,
    /// The bus did not answer: try again.
    BusError,
}

impl Health {
    /// Worth asking again later.
    pub(crate) fn transient(self) -> bool {
        matches!(
            self,
            Self::FrontendStale | Self::BackendMissing | Self::BusError | Self::Unknown
        )
    }
}

/// What the desktop's own portal backend (GNOME's or Plasma's) said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Backend {
    /// No backend we know to ask on this desktop.
    Unknown,
    NoOwner,
    Error,
    Value(u32),
}

/// The bus name of the backend that serves portals on `desktop`, if known.
pub(crate) fn backend_bus(desktop: crate::desktop_env::Desktop) -> Option<&'static str> {
    use crate::desktop_env::Desktop;
    match desktop {
        Desktop::Gnome => Some(GNOME_BACKEND_BUS),
        Desktop::Kde => Some(KDE_BACKEND_BUS),
        _ => None,
    }
}

/// `frontend`: the property as the frontend reported it (`None`: no answer).
pub(crate) fn classify(bits: u32, frontend: Option<u32>, backend: Backend) -> Health {
    let Some(frontend) = frontend else {
        return Health::BusError;
    };
    if frontend & bits == bits {
        return Health::Healthy;
    }
    match backend {
        Backend::Unknown => Health::Unknown,
        Backend::NoOwner => Health::BackendMissing,
        Backend::Error => Health::BusError,
        Backend::Value(value) if value & bits == bits => Health::FrontendStale,
        Backend::Value(_) => Health::Unsupported,
    }
}

/// How long to wait before the `attempt`th (from 0) re-check: 2 s, 5 s, 15 s,
/// then every minute.
pub(crate) fn retry_delay(attempt: u32) -> Duration {
    Duration::from_secs(match attempt {
        0 => 2,
        1 => 5,
        2 => 15,
        _ => 60,
    })
}

fn read(
    bus: &gio::DBusConnection,
    name: &str,
    interface: &str,
    property: &str,
) -> Result<u32, glib::Error> {
    let reply = bus.call_sync(
        Some(name),
        PATH,
        "org.freedesktop.DBus.Properties",
        "Get",
        Some(&(interface, property).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        CALL_TIMEOUT_MS,
        None::<&gio::Cancellable>,
    )?;
    reply
        .child_value(0)
        .as_variant()
        .and_then(|value| value.get::<u32>())
        .ok_or_else(|| glib::Error::new(gio::IOErrorEnum::InvalidData, "not a number"))
}

/// Reads `interface`'s `property` (a bit set, e.g. InputCapture
/// `SupportedCapabilities`) from the frontend and, on GNOME or Plasma, from the
/// backend, and classifies it against `bits`.
pub(crate) fn check(
    bus: &gio::DBusConnection,
    interface: &str,
    property: &str,
    bits: u32,
) -> Health {
    let frontend = read(bus, FRONTEND_BUS, interface, property).ok();
    if frontend.is_some_and(|value| value & bits == bits) {
        return Health::Healthy;
    }
    let backend = if let Some(name) = backend_bus(crate::desktop_env::current()) {
        let impl_interface = interface.replacen("portal.", "impl.portal.", 1);
        match read(bus, name, &impl_interface, property) {
            Ok(value) => Backend::Value(value),
            Err(error) if error.matches(gio::DBusError::ServiceUnknown) => Backend::NoOwner,
            Err(error) if error.matches(gio::DBusError::NameHasNoOwner) => Backend::NoOwner,
            Err(_) => Backend::Error,
        }
    } else {
        Backend::Unknown
    };
    classify(bits, frontend, backend)
}

/// Sets the returned flag whenever the frontend or a desktop backend changes
/// owner (it started, or restarted). Dispatched on the calling thread's
/// default main context; keep the subscriptions to stay subscribed.
pub(crate) fn watch(
    bus: &gio::DBusConnection,
) -> (Arc<AtomicBool>, Vec<gio::SignalSubscriptionId>) {
    let changed = Arc::new(AtomicBool::new(false));
    let ids = [FRONTEND_BUS, GNOME_BACKEND_BUS, KDE_BACKEND_BUS]
        .into_iter()
        .map(|name| {
            let flag = Arc::clone(&changed);
            bus.signal_subscribe(
                Some("org.freedesktop.DBus"),
                Some("org.freedesktop.DBus"),
                Some("NameOwnerChanged"),
                Some("/org/freedesktop/DBus"),
                Some(name),
                gio::DBusSignalFlags::NONE,
                move |_, _, _, _, _, _| flag.store(true, Ordering::Release),
            )
        })
        .collect();
    (changed, ids)
}

/// Whether [`restart`] can work: not in a sandbox, and a systemd user session.
pub(crate) fn can_restart() -> bool {
    !std::path::Path::new("/.flatpak-info").exists()
        && std::env::var_os("XDG_RUNTIME_DIR")
            .is_some_and(|dir| std::path::Path::new(&dir).join("systemd/private").exists())
}

/// Restarts the portal frontend (off the caller's thread). The bus then
/// reports the new owner, which the watchers re-check on.
pub(crate) fn restart() {
    let _ = std::thread::Builder::new()
        .name("desklink-portal-restart".into())
        .spawn(|| {
            let _ = std::process::Command::new("systemctl")
                .args(["--user", "restart", "xdg-desktop-portal.service"])
                .status();
            crate::platform::refresh();
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classification() {
        use Backend::*;
        use Health::*;
        assert_eq!(classify(3, Some(15), Value(15)), Healthy);
        assert_eq!(classify(3, Some(15), Backend::Unknown), Healthy);
        assert_eq!(classify(3, Some(7), Value(0)), Healthy);
        // The frontend says 0 while the backend has it: started incompletely.
        assert_eq!(classify(3, Some(0), Value(15)), FrontendStale);
        assert_eq!(classify(4, Some(3), Value(7)), FrontendStale);
        // A healthy GNOME portal that lacks the bit, or another desktop.
        assert_eq!(classify(3, Some(0), Value(0)), Unsupported);
        assert_eq!(classify(4, Some(3), Value(3)), Unsupported);
        // Another desktop: no backend to compare with, so never stale or final.
        assert_eq!(classify(3, Some(0), Backend::Unknown), Health::Unknown);
        assert!(Health::Unknown.transient());
        // Transient.
        assert_eq!(classify(3, Some(0), NoOwner), BackendMissing);
        assert_eq!(classify(3, Some(0), Error), BusError);
        assert_eq!(classify(3, None, Value(15)), BusError);
        assert!(FrontendStale.transient() && BusError.transient() && !Unsupported.transient());
    }

    #[test]
    fn the_backend_asked_follows_the_desktop() {
        use crate::desktop_env::Desktop::*;
        assert_eq!(backend_bus(Gnome), Some(GNOME_BACKEND_BUS));
        assert_eq!(backend_bus(Kde), Some(KDE_BACKEND_BUS));
        for other in [Sway, Hyprland, Xfce, Cosmic, Other] {
            assert_eq!(backend_bus(other), None);
        }
    }

    #[test]
    fn the_stale_words_name_the_desktop() {
        use crate::desktop_env::Desktop::*;
        assert_eq!(
            stale_words_for(Gnome),
            "GNOME's screen sharing service started incompletely"
        );
        assert_eq!(
            stale_words_for(Kde),
            "Plasma's screen sharing service started incompletely"
        );
        for other in [Sway, Xfce, Other] {
            assert_eq!(
                stale_words_for(other),
                "The desktop's screen sharing service started incompletely"
            );
        }
        assert!(is_stale_words(stale_words_for(Kde)) && !is_stale_words("Glide"));
    }

    #[test]
    fn retries_back_off_to_a_minute() {
        let secs: Vec<u64> = (0..6).map(|n| retry_delay(n).as_secs()).collect();
        assert_eq!(secs, [2, 5, 15, 60, 60, 60]);
    }
}
