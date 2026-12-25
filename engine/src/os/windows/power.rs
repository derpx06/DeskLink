//! Staying awake, noticing a wake-up, and how long the computer has been left alone.

use std::cell::RefCell;
use std::ffi::c_void;
use std::time::Duration;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Power::{
    PowerClearRequest, PowerCreateRequest, PowerRegisterSuspendResumeNotification,
    PowerRequestDisplayRequired, PowerRequestExecutionRequired, PowerRequestSystemRequired,
    PowerSetRequest, DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, POWER_REQUEST_TYPE,
};
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::System::Threading::{
    POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows_sys::Win32::UI::WindowsAndMessaging::{DEVICE_NOTIFY_CALLBACK, PBT_APMRESUMEAUTOMATIC};

/// Alone for this long counts as idle (GNOME's default too).
const IDLE_AFTER: Duration = Duration::from_secs(300);

/// Keeps the computer, or its display, awake while it lives.
struct Awake(HANDLE, &'static [POWER_REQUEST_TYPE]);

// SAFETY: a power request handle may be used from any thread.
unsafe impl Send for Awake {}

impl Drop for Awake {
    fn drop(&mut self) {
        // SAFETY: our own handle, closed once.
        unsafe {
            for kind in self.1 {
                PowerClearRequest(self.0, *kind);
            }
            CloseHandle(self.0);
        }
    }
}

pub(super) fn stay_awake(why: &str) -> Result<impl std::any::Any + Send, String> {
    // The second one also holds on laptops with "modern standby".
    ask(
        why,
        &[PowerRequestSystemRequired, PowerRequestExecutionRequired],
    )
}

/// Windows stops drawing on a display it has turned off: a share would stand still.
pub(super) fn display_on(why: &str) -> Result<impl std::any::Any + Send, String> {
    ask(why, &[PowerRequestDisplayRequired])
}

fn ask(why: &str, kinds: &'static [POWER_REQUEST_TYPE]) -> Result<Awake, String> {
    let mut why = super::wide(why);
    let context = REASON_CONTEXT {
        Version: 0, // POWER_REQUEST_CONTEXT_VERSION
        Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
        Reason: REASON_CONTEXT_0 {
            SimpleReasonString: why.as_mut_ptr(),
        },
    };
    // SAFETY: the reason outlives the call, which copies it.
    let handle = unsafe { PowerCreateRequest(&context) };
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return Err(super::last_error("Windows refused a stay-awake request"));
    }
    let awake = Awake(handle, kinds);
    for (at, kind) in kinds.iter().enumerate() {
        // SAFETY: a live handle. Not every edition has the later ones; the first is what counts.
        if unsafe { PowerSetRequest(awake.0, *kind) } == 0 && at == 0 {
            return Err(super::last_error("Windows refused to stay awake"));
        }
    }
    Ok(awake)
}

pub(super) fn idle() -> Option<bool> {
    let mut last = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: a valid struct of the size it states.
    if unsafe { GetLastInputInfo(&mut last) } == 0 {
        return None;
    }
    // Both wrap after 49.7 days; their difference does not mind.
    let alone = unsafe { GetTickCount() }.wrapping_sub(last.dwTime);
    Some(Duration::from_millis(u64::from(alone)) >= IDLE_AFTER)
}

thread_local! {
    static ON_RESUME: RefCell<Vec<Box<dyn Fn()>>> = const { RefCell::new(Vec::new()) };
}

unsafe extern "system" fn power_changed(_: *const c_void, event: u32, _: *const c_void) -> u32 {
    if event == PBT_APMRESUMEAUTOMATIC {
        crate::guard("wake-up", (), || {
            gtk::glib::MainContext::default()
                .invoke(|| ON_RESUME.with(|hooks| hooks.borrow().iter().for_each(|hook| hook())));
        });
    }
    0
}

/// Runs `on_resume` on the engine's main loop (called there too) after every wake-up, for as long as the process lives.
pub(super) fn watch_resume(on_resume: Box<dyn Fn()>) {
    let first = ON_RESUME.with(|hooks| {
        hooks.borrow_mut().push(on_resume);
        hooks.borrow().len() == 1
    });
    if !first {
        return;
    }
    let subscription = Box::leak(Box::new(DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
        Callback: Some(power_changed),
        Context: std::ptr::null_mut(),
    }));
    let mut registration: *mut c_void = std::ptr::null_mut();
    // SAFETY: the subscription lives for ever; it is never unregistered.
    let status = unsafe {
        PowerRegisterSuspendResumeNotification(
            DEVICE_NOTIFY_CALLBACK,
            std::ptr::from_mut(subscription).cast(),
            &mut registration,
        )
    };
    if status != 0 {
        eprintln!("[DeskLink] Windows does not tell when it wakes up (error {status}); the link is checked by its own timers");
    }
}
