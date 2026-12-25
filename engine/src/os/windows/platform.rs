//! The Windows adapters of `platform::Platform`.

use std::rc::Rc;
use std::sync::Arc;

use crate::core::caps::{NO_DND_CAP, NO_EXTEND_CAP, NO_MIC_CAP, NO_UNLOCK_CAP};
use crate::platform::*;

pub(crate) fn adapters() -> Platform {
    Platform {
        power: Arc::new(Windows),
        lock: Arc::new(Windows),
        notifier: Arc::new(Windows),
        media: Arc::new(Windows),
        clipboard: Arc::new(Windows),
        pty: Arc::new(Windows),
        capture: Arc::new(Windows),
        input: Arc::new(Windows),
        hands_free: Arc::new(Windows),
        full_control: Some(Arc::new(super::control::Helper)),
        lacks: &[NO_EXTEND_CAP, NO_MIC_CAP, NO_UNLOCK_CAP, NO_DND_CAP],
    }
}

struct Windows;

pub(crate) const NO_EXTEND: &str =
    "DeskLink for Windows cannot use your device as a second screen yet. Desk screen shows this one on it.";
pub(crate) const NO_CALLS: &str = "DeskLink for Windows cannot take your device's calls over Bluetooth yet. Answering, declining \
                        and texting back work without it.";

impl Power for Windows {
    fn inhibit_sleep(&self) -> Result<SleepGuard, String> {
        let awake = super::power::stay_awake("Staying reachable from your device")?;
        Ok(SleepGuard::new((awake, super::control::lid_open())))
    }
}

impl LockControl for Windows {
    fn locked(&self) -> Option<bool> {
        super::desktop_env::session_locked()
    }
    fn idle_hint(&self) -> Option<bool> {
        super::power::idle()
    }
    fn lock(&self) -> Result<(), String> {
        super::desktop_env::lock();
        Ok(())
    }
    fn unlock(&self) -> Result<(), String> {
        Err("Windows lets no app open its sign-in screen".into())
    }
    fn watch_resume(&self, on_resume: Box<dyn Fn() + 'static>) {
        super::power::watch_resume(on_resume);
    }
}

impl Notifier for Windows {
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
        super::ring::ring();
        true
    }
    fn hush(&self) {
        super::ring::hush();
    }
}

impl Media for Windows {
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

impl Clipboard for Windows {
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

impl Pty for Windows {
    fn start_watch(&self) {
        crate::device_links::pty::jobs::start_watch();
    }
    fn start_server(&self) {
        crate::device_links::pty::remote::start();
    }
}

impl Capture for Windows {
    fn screen_halves(&self) -> ScreenHalves {
        let _ = gst::init();
        let has = |name: &str| cfg!(test) || gst::ElementFactory::find(name).is_some();
        ScreenHalves {
            share: has("d3d11screencapturesrc") && has("vp8enc"),
            view: has("vp8dec") && has(super::desk_screen::PICTURE_SINK),
        }
    }
    fn virtual_display_supported(&self) -> bool {
        false
    }
}

impl InputInjector for Windows {
    fn available(&self) -> bool {
        true
    }
    fn preauthorize(&self, _device_id: &str) -> Result<bool, String> {
        // DeskLink asks for itself when a share starts; Windows has nothing to remember.
        Ok(true)
    }
    fn blocked(&self) -> Option<&'static str> {
        if self.asks_on_its_own_screen() {
            return Some(
                "Your computer is asking for permission, and Windows shows and answers that only at the computer. To \
                 do it from here, Full control must be on in DeskLink's settings on the computer.",
            );
        }
        super::elevated::in_front().then_some(
            "The window in front on your computer runs as administrator, and Windows takes clicks and keys for it only \
             at the computer. Switch to another window. To use this one from here, Full control must be on in DeskLink's settings \
             there.",
        )
    }
    fn asks_on_its_own_screen(&self) -> bool {
        !crate::desktop_env::locked() && super::elevated::asked()
    }
}

impl HandsFree for Windows {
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
