//! The macOS adapters of `platform::Platform`.

use std::rc::Rc;
use std::sync::Arc;

use crate::core::caps::{NO_DND_CAP, NO_EXTEND_CAP, NO_MIC_CAP, NO_UNLOCK_CAP};
use crate::platform::*;

pub(crate) fn adapters() -> Platform {
    Platform {
        power: Arc::new(Mac),
        lock: Arc::new(Mac),
        notifier: Arc::new(Mac),
        media: Arc::new(Mac),
        clipboard: Arc::new(Mac),
        pty: Arc::new(Mac),
        capture: Arc::new(Mac),
        input: Arc::new(Mac),
        hands_free: Arc::new(Mac),
        full_control: None,
        lacks: &[NO_EXTEND_CAP, NO_MIC_CAP, NO_UNLOCK_CAP, NO_DND_CAP],
    }
}

struct Mac;

pub(crate) const NO_EXTEND: &str =
    "macOS gives apps no way to add a display, so your device cannot be a second screen here. Desk screen shows this \
     one on it.";
pub(crate) const NO_CALLS: &str =
    "DeskLink for Mac cannot take your device's calls over Bluetooth. Answering, declining and texting back work \
     without it.";

impl Power for Mac {
    fn inhibit_sleep(&self) -> Result<SleepGuard, String> {
        super::power::stay_awake("Staying reachable from your device").map(SleepGuard::new)
    }
}

impl LockControl for Mac {
    fn locked(&self) -> Option<bool> {
        super::desktop_env::session_locked()
    }
    fn idle_hint(&self) -> Option<bool> {
        Some(super::power::idle())
    }
    fn lock(&self) -> Result<(), String> {
        super::desktop_env::lock();
        Ok(())
    }
    fn unlock(&self) -> Result<(), String> {
        Err("macOS lets no app open its lock screen".into())
    }
    fn watch_resume(&self, on_resume: Box<dyn Fn() + 'static>) {
        super::power::watch_resume(on_resume);
    }
}

impl Notifier for Mac {
    fn start(&self) {
        super::desk_notes::start();
    }
    fn unavailable(&self) -> Option<&'static str> {
        super::desk_notes::unavailable()
    }
    fn close(&self, id: &str) {
        crate::device_links::desk_notifications::close_from_phone(id);
    }
    fn ring(&self) -> bool {
        super::ring::ring()
    }
    fn hush(&self) {
        super::ring::hush();
    }
}

impl Media for Mac {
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

impl Clipboard for Mac {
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

impl Pty for Mac {
    fn start_watch(&self) {
        crate::device_links::pty::jobs::start_watch();
    }
    fn start_server(&self) {
        crate::device_links::pty::remote::start();
    }
}

impl Capture for Mac {
    fn screen_halves(&self) -> ScreenHalves {
        let _ = gst::init();
        let has = |name: &str| cfg!(test) || gst::ElementFactory::find(name).is_some();
        // Whether this Mac lets DeskLink see its screen is said when a share is asked for: it can change any moment.
        ScreenHalves {
            share: has("appsrc") && has("vp8enc"),
            view: has("vp8dec") && has(super::desk_screen::PICTURE_SINK),
        }
    }
    fn virtual_display_supported(&self) -> bool {
        false
    }
}

impl InputInjector for Mac {
    fn available(&self) -> bool {
        true
    }
    fn preauthorize(&self, _device_id: &str) -> Result<bool, String> {
        // DeskLink asks for itself when a share starts; what macOS wants once is on the Permissions page.
        Ok(true)
    }
    fn blocked(&self) -> Option<&'static str> {
        (!super::permissions::may_control()).then_some(
            "The Mac does not let DeskLink move the pointer or type yet. At the Mac, open System Settings, Privacy & \
             Security, Accessibility, and turn on DeskLink.",
        )
    }
}

impl HandsFree for Mac {
    fn status(&self, _phone_name: &str, _chosen: Option<&str>) -> CallAudio {
        CallAudio::NoHandsFree
    }
    fn power_on(&self) -> Result<(), String> {
        Err(NO_CALLS.into())
    }
    fn connect(&self, _phone: &BluetoothPhone, _on: bool) -> Result<(), String> {
        Err(NO_CALLS.into())
    }
    fn carrying(&self, _address: &str) -> bool {
        false
    }
    fn pair(
        &self,
        _phone_name: &str,
        _step: Rc<dyn Fn(PairStep)>,
    ) -> Result<Box<dyn std::any::Any>, String> {
        Err(NO_CALLS.into())
    }
}
