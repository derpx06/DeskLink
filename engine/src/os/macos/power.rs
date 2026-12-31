//! Staying awake, noticing a wake-up, and how long the Mac has been left alone.

use std::cell::RefCell;
use std::ptr::NonNull;

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2_app_kit::{NSWorkspace, NSWorkspaceDidWakeNotification};
use objc2_core_foundation::CFString;
use objc2_core_graphics::{CGEventSource, CGEventSourceStateID, CGEventType};
use objc2_foundation::NSNotification;
use objc2_io_kit::{
    kIOPMAssertionLevelOn, kIOReturnSuccess, IOPMAssertionCreateWithName, IOPMAssertionID,
    IOPMAssertionRelease,
};

/// Alone for this long counts as idle (GNOME's default too).
const IDLE_AFTER_SECONDS: f64 = 300.0;

/// Keeps the Mac, or its display, awake while it lives.
struct Awake(IOPMAssertionID);

impl Drop for Awake {
    fn drop(&mut self) {
        IOPMAssertionRelease(self.0);
    }
}

/// Against sleep from being left alone. A closed lid, Sleep in the Apple menu and an empty battery still put a Mac to
/// sleep: macOS lets no ordinary app prevent those, and the setting says so.
pub(super) fn stay_awake(why: &str) -> Result<impl std::any::Any + Send, String> {
    ask("PreventUserIdleSystemSleep", why)
}

/// A display that is off shows nothing to share.
pub(super) fn display_on(why: &str) -> Result<impl std::any::Any + Send, String> {
    ask("PreventUserIdleDisplaySleep", why)
}

fn ask(kind: &str, why: &str) -> Result<Awake, String> {
    let mut id: IOPMAssertionID = 0;
    // SAFETY: strings that outlive the call, and a valid place for the answer.
    let status = unsafe {
        IOPMAssertionCreateWithName(
            Some(&CFString::from_str(kind)),
            kIOPMAssertionLevelOn,
            Some(&CFString::from_str(why)),
            &mut id,
        )
    };
    if status == kIOReturnSuccess {
        Ok(Awake(id))
    } else {
        Err(format!("macOS refused to stay awake (error {status:#x})"))
    }
}

pub(super) fn idle() -> bool {
    // kCGAnyInputEventType: every bit set.
    let alone = CGEventSource::seconds_since_last_event_type(
        CGEventSourceStateID::HIDSystemState,
        CGEventType(u32::MAX),
    );
    alone >= IDLE_AFTER_SECONDS
}

thread_local! {
    static ON_RESUME: RefCell<Vec<Box<dyn Fn()>>> = const { RefCell::new(Vec::new()) };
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
    DispatchQueue::main().exec_async(|| {
        let woke = RcBlock::new(|_: NonNull<NSNotification>| {
            crate::guard("wake-up", (), || {
                gtk::glib::MainContext::default().invoke(|| {
                    ON_RESUME.with(|hooks| hooks.borrow().iter().for_each(|hook| hook()));
                });
            });
        });
        let center = NSWorkspace::sharedWorkspace().notificationCenter();
        // SAFETY: the notification's own name; the block takes what it documents and may run on any thread.
        let watcher = unsafe {
            center.addObserverForName_object_queue_usingBlock(
                Some(NSWorkspaceDidWakeNotification),
                None,
                None,
                &woke,
            )
        };
        // For as long as DeskLink runs.
        std::mem::forget(watcher);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mac_can_be_kept_awake_and_let_go() {
        let awake = stay_awake("DeskLink's test").expect("an assertion");
        drop(awake);
        let _ = idle();
    }
}
