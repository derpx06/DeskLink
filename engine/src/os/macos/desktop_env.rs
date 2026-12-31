//! The lock screen, the accent colour and the clock. macOS lets no app take its lock screen down, so an unlock is
//! refused with its reason.

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use objc2_app_kit::{NSColor, NSColorSpace};
use objc2_core_foundation::{CFBoolean, CFRetained, CFString, CFType};
use objc2_core_graphics::CGSessionCopyCurrentDictionary;
use objc2_foundation::{NSDateFormatter, NSLocale, NSString};

/// How the lock screen would be taken down.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Route {
    Cannot(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum UnlockError {
    Unsupported(String),
    Failed(String),
}

pub(crate) fn running_lockers() -> Vec<(i32, String)> {
    Vec::new()
}

pub(crate) fn route(_running: &[(i32, String)]) -> Route {
    Route::Cannot("The Mac's lock screen".into())
}

pub(crate) fn unlock() -> Result<Route, UnlockError> {
    let Route::Cannot(name) = route(&[]);
    Err(UnlockError::Unsupported(name))
}

pub(crate) fn unlockable_cached() -> bool {
    false
}

/// `None` when macOS does not say: nobody is logged in at the screen.
pub(super) fn session_locked() -> Option<bool> {
    // The key is there only while the lock screen is up.
    const LOCKED: &str = "CGSSessionScreenIsLocked";
    let session = CGSessionCopyCurrentDictionary()?;
    // SAFETY: macOS documents this dictionary to have names for keys.
    let session = unsafe {
        CFRetained::cast_unchecked::<objc2_core_foundation::CFDictionary<CFString, CFType>>(session)
    };
    Some(
        session
            .get(&CFString::from_static_str(LOCKED))
            .is_some_and(|locked| match locked.downcast_ref::<CFBoolean>() {
                Some(locked) => locked.as_bool(),
                None => true,
            }),
    )
}

pub(crate) fn locked() -> bool {
    session_locked() == Some(true)
}

/// Reading it costs microseconds here, so there is no sample to keep.
pub(crate) fn locked_sampled() -> Option<bool> {
    session_locked()
}

pub(crate) fn refresh_locked_soon() {}

/// The accent colour macOS is set to, as `#rrggbb`.
pub(crate) fn accent() -> Option<String> {
    objc2::rc::autoreleasepool(|_| {
        let colour =
            NSColor::controlAccentColor().colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())?;
        let part = |value: f64| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
        Some(format!(
            "#{:02x}{:02x}{:02x}",
            part(colour.redComponent()),
            part(colour.greenComponent()),
            part(colour.blueComponent())
        ))
    })
}

/// Whether the clock has 12 hours: as the person's region (or their own choice in System Settings) has it.
pub(crate) fn clock_12h() -> bool {
    static KNOWN: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((at, twelve)) = *known {
        // Asked for every time on a page.
        if at.elapsed() < Duration::from_secs(5) {
            return twelve;
        }
    }
    let twelve = objc2::rc::autoreleasepool(|_| {
        NSDateFormatter::dateFormatFromTemplate_options_locale(
            &NSString::from_str("j"),
            0,
            Some(&NSLocale::currentLocale()),
        )
        .is_some_and(|pattern| twelve_hours(&pattern.to_string()))
    });
    *known = Some((Instant::now(), twelve));
    twelve
}

/// Whether a time written as `pattern` has a mark for morning and afternoon. Words in it are quoted, as in `H 'Uhr'`.
fn twelve_hours(pattern: &str) -> bool {
    pattern
        .split('\'')
        .step_by(2)
        .any(|part| part.contains(['a', 'b', 'B']))
}

/// How the time of day is written here, for `DateTime::format`.
pub(crate) fn clock_format() -> &'static str {
    if clock_12h() {
        "%-I:%M %p"
    } else {
        "%H:%M"
    }
}

/// How long the lock screen may take to come up.
const LOCKS_WITHIN: Duration = Duration::from_secs(3);

/// macOS has no call for this. The keys for it (Control-Command-Q) are pressed when DeskLink may press keys; turning
/// the display off locks too, unless the person set that to need no password. Either way DeskLink looks whether the
/// lock screen came up, and says so when it did not.
pub(crate) fn lock() {
    // The lock screen keeps the keys: a pointer still on the phone would leave this computer without any afterwards.
    crate::device_links::glide::take_back_now();
    let _ = std::thread::Builder::new()
        .name("desklink-lock".into())
        .spawn(|| {
            let came_up = || {
                let until = Instant::now() + LOCKS_WITHIN;
                while Instant::now() < until {
                    if locked() {
                        return true;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                false
            };
            if locked() || (super::input::press_lock_keys().is_ok() && came_up()) {
                return;
            }
            let _ = std::process::Command::new("/usr/bin/pmset")
                .arg("displaysleepnow")
                .status();
            if !came_up() {
                super::notice(
                    "This Mac did not lock. Allow DeskLink in System Settings, Privacy & Security, Accessibility, or \
                     set \u{201c}Require password after display is turned off\u{201d} to Immediately under Lock Screen.",
                );
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quoted_a_is_a_word_not_the_morning() {
        assert!(twelve_hours("h a") && twelve_hours("a h"));
        assert!(!twelve_hours("HH") && !twelve_hours("H 'hodina'"));
    }

    #[test]
    fn an_unlock_is_refused_with_its_reason() {
        assert_eq!(
            unlock(),
            Err(UnlockError::Unsupported("The Mac's lock screen".into()))
        );
        assert!(!unlockable_cached());
    }

    #[test]
    fn the_accent_is_a_colour() {
        let accent = accent().expect("a colour");
        assert!(accent.starts_with('#') && accent.len() == 7, "{accent}");
    }
}
