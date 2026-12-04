//! The fakes stand in for the OS: each service is used through `Platform`.

use super::fake::Fakes;
use std::sync::atomic::Ordering;

#[test]
fn power_is_held_while_wanted_and_released_by_drop() {
    let (fakes, platform) = Fakes::new();
    let guard = platform.power.inhibit_sleep().unwrap();
    assert_eq!(fakes.power.held.load(Ordering::SeqCst), 1);
    drop(guard);
    assert_eq!(fakes.power.held.load(Ordering::SeqCst), 0);
    *fakes.power.refuse.lock().unwrap() = Some("denied".into());
    assert!(platform.power.inhibit_sleep().is_err());
}

#[test]
fn lock_control_reports_and_changes_the_session() {
    let (fakes, platform) = Fakes::new();
    assert_eq!(platform.lock.locked(), None);
    platform.lock.lock().unwrap();
    assert_eq!(platform.lock.locked(), Some(true));
    platform.lock.unlock().unwrap();
    assert_eq!(platform.lock.locked(), Some(false));
    assert_eq!(*fakes.lock.calls.lock().unwrap(), ["lock", "unlock"]);
    let woke = std::rc::Rc::new(std::cell::Cell::new(false));
    let seen = woke.clone();
    platform.lock.watch_resume(Box::new(move || seen.set(true)));
    assert!(woke.get());
}

#[test]
fn notifier_media_pty_and_clipboard_record_their_calls() {
    let (fakes, platform) = Fakes::new();
    platform.notifier.start();
    platform.notifier.close("desk:1");
    assert_eq!(fakes.notifier.started.load(Ordering::SeqCst), 1);
    assert_eq!(*fakes.notifier.closed.lock().unwrap(), ["desk:1"]);

    fakes.media.playing.lock().unwrap().push("vlc".into());
    let paused = platform.media.pause_playing();
    platform.media.play(&paused);
    assert_eq!(*fakes.media.resumed.lock().unwrap(), ["vlc"]);

    platform.pty.start_watch();
    platform.pty.start_server();
    assert_eq!(fakes.pty.watching.load(Ordering::SeqCst), 1);
    assert_eq!(fakes.pty.serving.load(Ordering::SeqCst), 1);

    assert!(!platform.clipboard.is_password());
    platform.clipboard.set_text_from_peer("hi");
    assert_eq!(fakes.clipboard.text.lock().unwrap().as_deref(), Some("hi"));
}

#[test]
fn capture_and_input_answer_per_platform() {
    let (fakes, platform) = Fakes::new();
    assert!(platform.capture.screen_halves().share);
    assert!(!platform.capture.screen_halves().view);
    assert_eq!(platform.input.preauthorize("p9"), Ok(true));
    assert_eq!(*fakes.input.preauthorized.lock().unwrap(), ["p9"]);
}
