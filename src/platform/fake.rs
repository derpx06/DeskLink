//! Test-only fakes of the [`super::services`] traits: they record what was
//! asked and answer from fields a test sets, so feature logic runs with no
//! bus, portal or display.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use super::services::*;
#[cfg(target_os = "linux")]
use crate::tray::{TrayActions, TrayEntry};

/// Counts grants and releases; can be told to refuse.
#[derive(Default)]
pub(crate) struct FakePower {
    pub(crate) refuse: Mutex<Option<String>>,
    pub(crate) held: Arc<AtomicUsize>,
    pub(crate) asked: AtomicUsize,
}

struct Held(Arc<AtomicUsize>);

impl Drop for Held {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Power for FakePower {
    fn inhibit_sleep(&self) -> Result<SleepGuard, String> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        if let Some(error) = self.refuse.lock().unwrap().clone() {
            return Err(error);
        }
        self.held.fetch_add(1, Ordering::SeqCst);
        Ok(SleepGuard::new(Held(Arc::clone(&self.held))))
    }
}

/// A session whose state a test sets; records lock and unlock.
#[derive(Default)]
pub(crate) struct FakeLock {
    pub(crate) locked: Mutex<Option<bool>>,
    pub(crate) idle: Mutex<Option<bool>>,
    pub(crate) calls: Mutex<Vec<&'static str>>,
}

impl LockControl for FakeLock {
    fn locked(&self) -> Option<bool> {
        *self.locked.lock().unwrap()
    }
    fn idle_hint(&self) -> Option<bool> {
        *self.idle.lock().unwrap()
    }
    fn lock(&self) -> Result<(), String> {
        self.calls.lock().unwrap().push("lock");
        *self.locked.lock().unwrap() = Some(true);
        Ok(())
    }
    fn unlock(&self) -> Result<(), String> {
        self.calls.lock().unwrap().push("unlock");
        *self.locked.lock().unwrap() = Some(false);
        Ok(())
    }
    fn watch_resume(&self, on_resume: Box<dyn Fn() + 'static>) {
        // A wake that happens at once, so a test sees the callback run.
        on_resume();
    }
}

#[derive(Default)]
pub(crate) struct FakeNotifier {
    pub(crate) started: AtomicUsize,
    pub(crate) closed: Mutex<Vec<String>>,
}

impl Notifier for FakeNotifier {
    fn start(&self) {
        self.started.fetch_add(1, Ordering::SeqCst);
    }
    fn unavailable(&self) -> Option<&'static str> {
        None
    }
    fn close(&self, id: &str) {
        self.closed.lock().unwrap().push(id.to_string());
    }
}

#[derive(Default)]
pub(crate) struct FakeMedia {
    pub(crate) playing: Mutex<Vec<String>>,
    pub(crate) resumed: Mutex<Vec<String>>,
}

impl Media for FakeMedia {
    fn start(&self) {}
    fn pause_playing(&self) -> Vec<String> {
        std::mem::take(&mut *self.playing.lock().unwrap())
    }
    fn play(&self, players: &[String]) {
        self.resumed.lock().unwrap().extend_from_slice(players);
    }
}

#[derive(Default)]
pub(crate) struct FakeClipboard {
    pub(crate) password: Mutex<bool>,
    pub(crate) text: Mutex<Option<String>>,
    pub(crate) images: Mutex<Vec<Vec<u8>>>,
}

impl Clipboard for FakeClipboard {
    fn is_password(&self) -> bool {
        *self.password.lock().unwrap()
    }
    fn set_text_from_peer(&self, text: &str) {
        *self.text.lock().unwrap() = Some(text.to_string());
    }
    fn set_image_from_peer(&self, png: &[u8], _asked: bool) {
        self.images.lock().unwrap().push(png.to_vec());
    }
}

#[derive(Default)]
pub(crate) struct FakePty {
    pub(crate) watching: AtomicUsize,
    pub(crate) serving: AtomicUsize,
}

impl Pty for FakePty {
    fn start_watch(&self) {
        self.watching.fetch_add(1, Ordering::SeqCst);
    }
    fn start_server(&self) {
        self.serving.fetch_add(1, Ordering::SeqCst);
    }
}

/// A desktop with no tray host: `show` fails, as on a bare window manager.
#[derive(Default)]
pub(crate) struct FakeTray {
    pub(crate) shown: AtomicUsize,
}

#[cfg(target_os = "linux")]
impl Tray for FakeTray {
    fn show(&self, _actions: TrayActions) -> Result<Box<dyn TrayHandle>, String> {
        self.shown.fetch_add(1, Ordering::SeqCst);
        Err("no tray host".to_string())
    }
}

#[allow(dead_code)]
pub(crate) struct FakeTrayHandle;

#[cfg(target_os = "linux")]
impl TrayHandle for FakeTrayHandle {
    fn hosted(&self) -> bool {
        false
    }
    fn update(&self, _: Vec<String>, _: String, _: Vec<TrayEntry>, _: &'static str, _: bool) {}
}

pub(crate) struct FakeCapture(pub(crate) ScreenHalves);

impl Capture for FakeCapture {
    fn screen_halves(&self) -> ScreenHalves {
        self.0
    }
    fn virtual_display_supported(&self) -> bool {
        false
    }
}

#[derive(Default)]
pub(crate) struct FakeInput {
    pub(crate) preauthorized: Mutex<Vec<String>>,
}

impl InputInjector for FakeInput {
    fn available(&self) -> bool {
        true
    }
    fn preauthorize(&self, device_id: &str) -> Result<bool, String> {
        self.preauthorized
            .lock()
            .unwrap()
            .push(device_id.to_string());
        Ok(true)
    }
}

/// Every service faked; the concrete fakes stay reachable for assertions.
pub(crate) struct Fakes {
    pub(crate) power: Arc<FakePower>,
    pub(crate) lock: Arc<FakeLock>,
    pub(crate) notifier: Arc<FakeNotifier>,
    pub(crate) media: Arc<FakeMedia>,
    pub(crate) clipboard: Arc<FakeClipboard>,
    pub(crate) pty: Arc<FakePty>,
    pub(crate) tray: Arc<FakeTray>,
    pub(crate) input: Arc<FakeInput>,
}

/// A computer without Bluetooth.
struct NoHandsFree;

impl HandsFree for NoHandsFree {
    fn status(&self, _: &str, _: Option<&str>) -> CallAudio {
        CallAudio::NoBluetooth
    }
    fn power_on(&self) -> Result<(), String> {
        Err("no Bluetooth".into())
    }
    fn connect(&self, _: &BluetoothPhone, _: bool) -> Result<(), String> {
        Err("no Bluetooth".into())
    }
    fn carrying(&self, _: &str) -> bool {
        false
    }
    fn pair(
        &self,
        _: &str,
        _: std::rc::Rc<dyn Fn(PairStep)>,
    ) -> Result<Box<dyn std::any::Any>, String> {
        Err("no Bluetooth".into())
    }
}

impl Fakes {
    pub(crate) fn new() -> (Self, Platform) {
        let fakes = Self {
            power: Arc::default(),
            lock: Arc::default(),
            notifier: Arc::default(),
            media: Arc::default(),
            clipboard: Arc::default(),
            pty: Arc::default(),
            tray: Arc::default(),
            input: Arc::default(),
        };
        let platform = Platform {
            power: fakes.power.clone(),
            lock: fakes.lock.clone(),
            notifier: fakes.notifier.clone(),
            media: fakes.media.clone(),
            clipboard: fakes.clipboard.clone(),
            pty: fakes.pty.clone(),
            #[cfg(target_os = "linux")]
            tray: fakes.tray.clone(),
            capture: Arc::new(FakeCapture(ScreenHalves {
                share: true,
                view: false,
            })),
            input: fakes.input.clone(),
            hands_free: Arc::new(NoHandsFree),
            full_control: None,
            lacks: &[],
        };
        (fakes, platform)
    }
}
