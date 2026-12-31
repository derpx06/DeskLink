//! The OS services DeskLink needs, as traits, and the [`Platform`] that holds
//! one implementation of each.
//!
//! Feature code asks a service for what it wants ("keep the computer awake",
//! "lock the session") and never names a portal, a bus or a library. An OS
//! port is then a new set of adapters: `linux` here, the others in
//! `engine/src/os/<system>/platform.rs`; `fake` (tests) records calls. A service an OS cannot offer is simply not
//! advertised to peers, which grey the feature with the reason
//! (`docs/ADDING-A-PLATFORM.md`).
//!
//! One [`Platform`] is built once (`Platform::current()`); the daemon is
//! handed it, and callers with no context of their own ask for it. Every trait is
//! `Send + Sync` and every method may be called from any thread unless its
//! doc says otherwise. Methods never panic on a missing OS facility: they
//! return `None`, `false` or an `Err` with words for the person.
//!
//! May depend on: std, `crate::tray` data types (menu entries, actions; Linux only: elsewhere
//! the app's own language draws its tray).

use std::any::Any;
use std::sync::Arc;

#[cfg(target_os = "linux")]
use crate::tray::{TrayActions, TrayEntry};

/// A held "do not sleep" request: dropping it releases the request, so a
/// crash can never leave the computer unable to sleep.
pub struct SleepGuard(#[allow(dead_code)] Box<dyn Any + Send>);

impl SleepGuard {
    pub fn new(held: impl Any + Send) -> Self {
        Self(Box::new(held))
    }
}

/// Keeping the computer reachable.
pub trait Power: Send + Sync {
    /// Stops suspend, idle sleep and a lid-close sleep for as long as the
    /// returned guard lives. `Err` carries the OS's refusal; an
    /// "operation in progress" refusal (a suspend is under way) is retried by
    /// the caller, so it must stay in the text.
    fn inhibit_sleep(&self) -> Result<SleepGuard, String>;
}

/// The user's graphical session: lock state, locking and unlocking, waking.
pub trait LockControl: Send + Sync {
    /// Whether the session is locked; `None` when the OS cannot say.
    fn locked(&self) -> Option<bool>;
    /// Whether the session is idle; `None` when the OS cannot say.
    fn idle_hint(&self) -> Option<bool>;
    /// Locks the session. Only our own session is ever touched.
    fn lock(&self) -> Result<(), String>;
    /// Unlocks it. The caller has checked consent and the nonce; this only
    /// does it.
    fn unlock(&self) -> Result<(), String>;
    /// Calls `on_resume` on the UI's main loop whenever the computer wakes
    /// from sleep. Main thread only; lives as long as the process.
    fn watch_resume(&self, on_resume: Box<dyn Fn() + 'static>);
}

/// This computer's notifications, mirrored to a peer.
pub trait Notifier: Send + Sync {
    /// Starts watching the notifications other apps post (once; later calls
    /// do nothing).
    fn start(&self);
    /// Why watching cannot work here, in words for Settings, or `None`.
    fn unavailable(&self) -> Option<&'static str>;
    /// Closes the notification with `id` (a peer dismissed it).
    fn close(&self, id: &str);
    /// Rings once so the computer is found; `false`: this system has no ring of its own, the shared players are tried.
    fn ring(&self) -> bool {
        false
    }
    /// Ends a ring still sounding.
    fn hush(&self) {}
}

/// The local media players (the computer's Now Playing).
pub trait Media: Send + Sync {
    /// Starts reading the local players (once).
    fn start(&self);
    /// Pauses every player that is playing; returns their names so
    /// [`Media::play`] can resume exactly those.
    fn pause_playing(&self) -> Vec<String>;
    fn play(&self, players: &[String]);
}

/// The system clipboard as DeskLink uses it for what peers send.
pub trait Clipboard: Send + Sync {
    /// Whether the clipboard holds a password. Unknown counts as `true`:
    /// sharing waits rather than leaks.
    fn is_password(&self) -> bool;
    /// Places text a peer sent.
    fn set_text_from_peer(&self, text: &str);
    /// Places a PNG a peer sent (`asked`: the person asked for it).
    fn set_image_from_peer(&self, png: &[u8], asked: bool);
}

/// Shared terminals: the host that owns the PTYs.
pub trait Pty: Send + Sync {
    /// Starts the background watch over running terminal jobs (once).
    fn start_watch(&self);
    /// Starts the desk side of shared terminals (the terminal host and its
    /// attach socket); leaves another instance's socket alone.
    fn start_server(&self);
}

/// The notification-area indicator.
#[cfg(target_os = "linux")]
pub trait Tray: Send + Sync {
    /// Shows the indicator; `Err` when this desktop has no way to.
    /// The returned handle is main-thread only.
    fn show(&self, actions: TrayActions) -> Result<Box<dyn TrayHandle>, String>;
}

/// One shown indicator (main thread).
#[cfg(target_os = "linux")]
pub trait TrayHandle {
    /// Whether a host is actually showing it on screen.
    fn hosted(&self) -> bool;
    /// Shows `lines` (the tooltip), else `summary`, the menu `entries` and the
    /// `icon`; signals only on change.
    fn update(
        &self,
        lines: Vec<String>,
        summary: String,
        entries: Vec<TrayEntry>,
        icon: &'static str,
        passive: bool,
    );
}

/// What screen media this OS can do; found out once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenHalves {
    /// It can encode its screen to share.
    pub share: bool,
    /// It can decode and show a peer's screen.
    pub view: bool,
}

/// Capturing the screen to share.
pub trait Capture: Send + Sync {
    /// Which halves of screen sharing this OS can do (decides the `screen.*`
    /// caps it advertises).
    fn screen_halves(&self) -> ScreenHalves;
    /// Whether a virtual monitor can be added for an extended display.
    fn virtual_display_supported(&self) -> bool;
}

/// Injecting a peer's pointer and keys (the live, per-share session is a
/// `DesktopSession`; this is the OS-wide part).
pub trait InputInjector: Send + Sync {
    /// Whether the OS can take injected input through its approval flow.
    fn available(&self) -> bool;
    /// Asks the OS once, ahead of time, for permission to control this
    /// computer for `device_id`; `Ok(true)` when remembered.
    fn preauthorize(&self, device_id: &str) -> Result<bool, String>;
    /// Why the window in front takes no input from a peer though the OS says nothing, in words for the peer.
    fn blocked(&self) -> Option<&'static str> {
        None
    }
    /// The OS asks for permission on a screen of its own, which gives a peer no picture and takes nothing from it.
    fn asks_on_its_own_screen(&self) -> bool {
        false
    }
}

/// A phone paired with this computer over Bluetooth.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BluetoothPhone {
    /// The OS's own handle for it.
    pub path: String,
    pub address: String,
    pub name: String,
    pub connected: bool,
}

/// What stands between a phone's calls and this computer's speaker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallAudio {
    /// No adapter, or no Bluetooth service.
    NoBluetooth,
    /// The adapter is switched off.
    Off,
    /// The sound system cannot act as a hands-free kit.
    NoHandsFree,
    /// No phone is paired over Bluetooth.
    NotPaired,
    /// Phones are paired, none surely this one: the person picks.
    Which(Vec<BluetoothPhone>),
    Phone(BluetoothPhone),
}

/// What happens while a phone is being paired over Bluetooth.
pub enum PairStep {
    /// This computer can be found, under this name.
    Waiting {
        computer: String,
    },
    /// Compare this code with the phone's, then answer.
    Code {
        code: String,
        answer: Box<dyn FnOnce(bool)>,
    },
    Paired(BluetoothPhone),
    /// It ended, and why.
    Ended(String),
}

/// A phone's calls on this computer's speaker and microphone, over Bluetooth.
/// Everything but `pair` blocks: never on the main thread.
pub trait HandsFree: Send + Sync {
    /// Where the phone with this name stands (`chosen`: the address picked before).
    fn status(&self, phone_name: &str, chosen: Option<&str>) -> CallAudio;
    fn power_on(&self) -> Result<(), String>;
    /// Moves the phone's calls here, or gives them back.
    fn connect(&self, phone: &BluetoothPhone, on: bool) -> Result<(), String>;
    /// Whether the phone at this address has its calls here now.
    fn carrying(&self, address: &str) -> bool;
    /// Lets a phone pair (main thread) until the returned handle is dropped.
    fn pair(
        &self,
        phone_name: &str,
        step: std::rc::Rc<dyn Fn(PairStep)>,
    ) -> Result<Box<dyn std::any::Any>, String>;
}

/// A helper that reaches what the OS keeps from ordinary programs: administrator windows, permission prompts, the lock
/// screen (docs/FULL-CONTROL.md). The device seals its input for the helper; this side only carries it.
pub trait FullControl: Send + Sync {
    /// Whether it was turned on for this device, as it is paired now.
    fn allowed(&self, device_id: &str) -> bool;
    /// A share to this device needs the helper. False when it may not or the helper does not answer; harmless twice.
    fn begin(&self, device_id: &str) -> bool;
    /// The device can take part now: it is asked to prove itself.
    fn greet(&self, device_id: &str);
    fn end(&self, device_id: &str);
    /// The device's part of proving who is who.
    fn heed(&self, device_id: &str, body: &serde_json::Map<String, serde_json::Value>);
    fn sealed(&self, device_id: &str, number: i64, sealed: &str) -> Result<(), String>;
    /// The device no longer holds input: no key or button stays down.
    fn let_go(&self, device_id: &str);
    fn show_screen(&self, device_id: &str, number: usize);
    /// Whether the OS's own screen is in front, which only the helper sees. `None` while there is no helper.
    fn secure(&self, device_id: &str) -> Option<bool>;
    /// Whether device and helper have proved themselves to each other: until then the helper shows and takes nothing.
    fn linked(&self, device_id: &str) -> bool;
    /// The device may no longer: it was unpaired, or the person turned it off.
    fn forget(&self, device_id: &str);
}

/// One implementation of every service, built once at start-up.
#[derive(Clone)]
pub struct Platform {
    pub power: Arc<dyn Power>,
    pub lock: Arc<dyn LockControl>,
    pub notifier: Arc<dyn Notifier>,
    pub media: Arc<dyn Media>,
    pub clipboard: Arc<dyn Clipboard>,
    pub pty: Arc<dyn Pty>,
    #[cfg(target_os = "linux")]
    pub tray: Arc<dyn Tray>,
    pub capture: Arc<dyn Capture>,
    pub input: Arc<dyn InputInjector>,
    pub hands_free: Arc<dyn HandsFree>,
    /// Where the OS needs one.
    pub full_control: Option<Arc<dyn FullControl>>,
    /// What this system can never do, as said in the identity's `caps` (`extend.none`): peers say so instead of
    /// offering it.
    pub lacks: &'static [&'static str],
}

impl Platform {
    /// The process's one platform: the adapters of the OS this build runs
    /// on, built on first use. The application, the daemon and every caller
    /// without a context of its own (a window row, a worker thread, a free
    /// function) get the same instance, so no service is built twice.
    pub fn current() -> Self {
        static CURRENT: std::sync::OnceLock<Platform> = std::sync::OnceLock::new();
        CURRENT.get_or_init(super::adapters).clone()
    }
}
