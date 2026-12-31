//! "Find my computer": one of macOS' own sounds, so nothing has to be shipped.

use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, PoisonError};

const SOUND: &str = "/System/Library/Sounds/Submarine.aiff";
/// The sound is about a second long.
const TIMES: usize = 8;

static RINGING: Mutex<Option<Child>> = Mutex::new(None);

/// Starts the ring, from its beginning when it is still going. False: there is no sound here.
pub(super) fn ring() -> bool {
    hush();
    let mut ringing = RINGING.lock().unwrap_or_else(PoisonError::into_inner);
    // Each `afplay` runs in the shell's own group, so that all of it ends at once.
    let started =
        std::os::unix::process::CommandExt::process_group(&mut Command::new("/bin/sh"), 0)
            .args([
                "-c",
                "i=0; while [ $i -lt $1 ]; do /usr/bin/afplay \"$0\" || exit 1; i=$((i+1)); done",
                SOUND,
                &TIMES.to_string(),
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    match started {
        Ok(child) if std::path::Path::new(SOUND).exists() => {
            *ringing = Some(child);
            true
        }
        Ok(mut child) => {
            let _ = child.wait();
            false
        }
        Err(_) => false,
    }
}

pub(super) fn hush() {
    let ringing = RINGING
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    if let Some(mut child) = ringing {
        if matches!(child.try_wait(), Ok(None)) {
            // SAFETY: the group of our own child, which has not been waited for, so its number is still its own.
            unsafe { libc::killpg(child.id() as i32, libc::SIGTERM) };
            let _ = child.wait();
        }
    }
}
