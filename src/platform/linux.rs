//! The Linux adapters of the [`super::services`] traits: each one delegates to
//! the code that already did the work (logind, the XDG portals, the
//! freedesktop bus services), unchanged.
//!
//! May depend on: the OS-facing modules it wraps.

use std::os::fd::{FromRawFd, OwnedFd};
use std::sync::Arc;

use gtk::gio;
use gtk::gio::prelude::*;
use gtk::glib::variant::ToVariant;

use super::services::*;
use crate::tray::{Tray as GnomeTray, TrayActions, TrayEntry};

pub(super) fn platform() -> Platform {
    Platform {
        power: Arc::new(LogindPower),
        lock: Arc::new(Logind),
        notifier: Arc::new(BusNotifications),
        media: Arc::new(Mpris),
        clipboard: Arc::new(DesktopClipboard),
        pty: Arc::new(OwnPty),
        tray: Arc::new(StatusNotifier),
        capture: Arc::new(PortalCapture),
        input: Arc::new(PortalInput),
        hands_free: Arc::new(BluezCalls),
        full_control: None,
        lacks: &[],
    }
}

struct BluezCalls;

impl HandsFree for BluezCalls {
    fn status(&self, phone_name: &str, chosen: Option<&str>) -> CallAudio {
        crate::bluetooth_calls::status(phone_name, chosen)
    }
    fn power_on(&self) -> Result<(), String> {
        crate::bluetooth_calls::power_on()
    }
    fn connect(&self, phone: &BluetoothPhone, on: bool) -> Result<(), String> {
        crate::bluetooth_calls::connect(phone, on)
    }
    fn carrying(&self, address: &str) -> bool {
        crate::bluetooth_calls::carrying(address)
    }
    fn pair(
        &self,
        phone_name: &str,
        step: std::rc::Rc<dyn Fn(PairStep)>,
    ) -> Result<Box<dyn std::any::Any>, String> {
        crate::bluetooth_calls::pair(phone_name, step)
    }
}

const WHAT: &str = "sleep:idle:handle-lid-switch";
const WHY: &str = "Staying reachable from your device";

/// logind's `block` inhibitor on `sleep:idle:handle-lid-switch`: it lasts
/// exactly as long as the file descriptor logind hands back is held.
struct LogindPower;

impl Power for LogindPower {
    fn inhibit_sleep(&self) -> Result<SleepGuard, String> {
        let bus = gio::bus_get_sync(gio::BusType::System, None::<&gio::Cancellable>)
            .map_err(|error| error.to_string())?;
        let (reply, fds) = bus
            .call_with_unix_fd_list_sync(
                Some("org.freedesktop.login1"),
                "/org/freedesktop/login1",
                "org.freedesktop.login1.Manager",
                "Inhibit",
                Some(&(WHAT, "DeskLink", WHY, "block").to_variant()),
                Some(gtk::glib::VariantTy::new("(h)").map_err(|error| error.to_string())?),
                gio::DBusCallFlags::NONE,
                5000,
                None::<&gio::UnixFDList>,
                None::<&gio::Cancellable>,
            )
            .map_err(|error| error.to_string())?;
        let index = reply
            .try_child_value(0)
            .and_then(|handle| handle.get::<gtk::glib::variant::Handle>())
            .ok_or("logind answered without a handle")?;
        let fd = fds
            .ok_or("logind answered without a file descriptor")?
            .get(index.0)
            .map_err(|error| error.to_string())?;
        // SAFETY: `UnixFDList::get` returns a fresh duplicate owned by the caller.
        Ok(SleepGuard::new(unsafe { OwnedFd::from_raw_fd(fd) }))
    }
}

struct Logind;

impl LockControl for Logind {
    fn locked(&self) -> Option<bool> {
        crate::device_links::logind::locked()
    }
    fn idle_hint(&self) -> Option<bool> {
        crate::device_links::logind::idle_hint()
    }
    fn lock(&self) -> Result<(), String> {
        crate::device_links::logind::lock()
    }
    fn unlock(&self) -> Result<(), String> {
        crate::device_links::logind::unlock()
    }
    fn watch_resume(&self, on_resume: Box<dyn Fn() + 'static>) {
        crate::device_links::logind::watch_resume(on_resume);
    }
}

struct BusNotifications;

impl Notifier for BusNotifications {
    fn start(&self) {
        crate::device_links::desk_notes::start();
    }
    fn unavailable(&self) -> Option<&'static str> {
        crate::device_links::desk_notes::unavailable()
    }
    fn close(&self, id: &str) {
        crate::device_links::desk_notifications::close_from_phone(id);
    }
}

struct Mpris;

impl Media for Mpris {
    fn start(&self) {
        crate::device_links::mpris::start();
    }
    fn pause_playing(&self) -> Vec<String> {
        crate::device_links::mpris::pause_playing()
    }
    fn play(&self, players: &[String]) {
        crate::device_links::mpris::play(players);
    }
}

struct DesktopClipboard;

impl Clipboard for DesktopClipboard {
    fn is_password(&self) -> bool {
        crate::device_links::daemon::clipboard::clipboard_is_password()
    }
    fn set_text_from_peer(&self, text: &str) {
        crate::device_links::daemon::clipboard::set_clipboard_text_from_remote(text);
    }
    fn set_image_from_peer(&self, png: &[u8], asked: bool) {
        crate::device_links::daemon::clipboard::image_from_phone(png, asked);
    }
}

struct OwnPty;

impl Pty for OwnPty {
    fn start_watch(&self) {
        crate::device_links::pty::jobs::start_watch();
    }
    fn start_server(&self) {
        crate::device_links::pty::remote::start();
    }
}

struct StatusNotifier;

impl Tray for StatusNotifier {
    fn show(&self, actions: TrayActions) -> Result<Box<dyn TrayHandle>, String> {
        GnomeTray::new(actions).map(|tray| Box::new(tray) as Box<dyn TrayHandle>)
    }
}

impl TrayHandle for GnomeTray {
    fn hosted(&self) -> bool {
        GnomeTray::hosted(self)
    }
    fn update(
        &self,
        lines: Vec<String>,
        summary: String,
        entries: Vec<TrayEntry>,
        icon: &'static str,
        passive: bool,
    ) {
        GnomeTray::update(self, lines, summary, entries, icon, passive);
    }
}

struct PortalCapture;

impl Capture for PortalCapture {
    fn screen_halves(&self) -> ScreenHalves {
        probe_screen_halves()
    }
    fn virtual_display_supported(&self) -> bool {
        crate::device_links::webrtc::virtual_display::supported()
    }
}

struct PortalInput;

impl InputInjector for PortalInput {
    fn available(&self) -> bool {
        crate::device_links::webrtc::remote_desktop_portal::portal_available()
    }
    fn preauthorize(&self, device_id: &str) -> Result<bool, String> {
        crate::device_links::webrtc::remote_desktop_portal::preauthorize_remote_control(device_id)
    }
}

/// What screen media this computer can do: the GStreamer elements the share
/// (VP8 encode) and the view (VP8 decode and the GTK sink) need.
fn probe_screen_halves() -> ScreenHalves {
    let _ = gst::init();
    // The viewer's sink is compiled into DeskLink where the distribution has none
    // (Ubuntu, Debian, Fedora, openSUSE): look only after registering it, or this
    // computer would say it cannot show another screen when it can.
    if !cfg!(test) {
        crate::device_links::webrtc::desk_screen::register_picture_sink();
    }
    let found = |name: &str| cfg!(test) || gst::ElementFactory::find(name).is_some();
    ScreenHalves {
        share: found("vp8enc"),
        view: found("vp8dec") && found("gtk4paintablesink"),
    }
}

/// See [`super::cancel_preauthorize`].
pub(super) fn cancel_preauthorize() {
    crate::device_links::webrtc::remote_desktop_portal::cancel_preauthorize();
}
