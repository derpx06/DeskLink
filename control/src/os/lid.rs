//! Closing the lid does nothing while a phone keeps this computer awake. That is one setting of the power plan, so the
//! person's own choice is written down before it is changed, and put back afterwards: also at the next start, should
//! the computer have lost power in between.

use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::{LocalFree, ERROR_SUCCESS};
use windows_sys::Win32::System::Power::{
    PowerGetActiveScheme, PowerReadACValueIndex, PowerReadDCValueIndex, PowerSetActiveScheme,
    PowerWriteACValueIndex, PowerWriteDCValueIndex,
};

use super::{log, store};

const BUTTONS: GUID = GUID::from_u128(0x4f971e89_eebd_4455_a8de_9e59040e7347);
const LID: GUID = GUID::from_u128(0x5ca83367_6e45_459f_a27b_476b1d01c936);
const NOTHING: u32 = 0;

fn active() -> Option<GUID> {
    let mut found: *mut GUID = std::ptr::null_mut();
    // SAFETY: a valid out pointer; Windows' memory is copied and given back.
    unsafe {
        if PowerGetActiveScheme(std::ptr::null_mut(), &mut found) != ERROR_SUCCESS
            || found.is_null()
        {
            return None;
        }
        let scheme = *found;
        LocalFree(found.cast());
        Some(scheme)
    }
}

fn choice(scheme: &GUID) -> Option<(u32, u32)> {
    let (mut plugged, mut battery) = (0, 0);
    // SAFETY: valid ids and out pointers.
    let told = unsafe {
        PowerReadACValueIndex(std::ptr::null_mut(), scheme, &BUTTONS, &LID, &mut plugged)
            == ERROR_SUCCESS
            && PowerReadDCValueIndex(std::ptr::null_mut(), scheme, &BUTTONS, &LID, &mut battery)
                == ERROR_SUCCESS
    };
    told.then_some((plugged, battery))
}

fn choose(scheme: &GUID, (plugged, battery): (u32, u32)) -> bool {
    // SAFETY: valid ids.
    unsafe {
        PowerWriteACValueIndex(std::ptr::null_mut(), scheme, &BUTTONS, &LID, plugged) == ERROR_SUCCESS
            && PowerWriteDCValueIndex(std::ptr::null_mut(), scheme, &BUTTONS, &LID, battery) == ERROR_SUCCESS
            // Only now it counts. Whichever plan is on stays on.
            && active().is_none_or(|now| PowerSetActiveScheme(std::ptr::null_mut(), &now) == ERROR_SUCCESS)
    }
}

pub(super) fn does_nothing(on: bool) {
    if !on {
        return put_back();
    }
    if let Some(note) = store::lid() {
        if parse(&note)
            .is_some_and(|(plan, _)| active().is_some_and(|now| now.to_u128() == plan.to_u128()))
        {
            return;
        }
        // Another power plan is on (a battery saver, a maker's own tool): the one left gets its own choice back, and
        // the one on now is asked to do nothing instead.
        put_back();
        if store::lid().is_some() {
            return;
        }
    }
    let Some((scheme, own)) = active().and_then(|scheme| Some((scheme, choice(&scheme)?))) else {
        return log("no lid setting to change");
    };
    if own == (NOTHING, NOTHING) {
        return;
    }
    let note = format!("{:032x};{};{}", scheme.to_u128(), own.0, own.1);
    if let Err(error) = store::keep_lid(&note) {
        return log(&format!("the lid is left alone: {error}"));
    }
    if !choose(&scheme, (NOTHING, NOTHING)) {
        log("Windows did not take the lid setting");
        put_back();
    }
}

pub(super) fn put_back() {
    let Some((scheme, own)) = store::lid().as_deref().and_then(parse) else {
        return;
    };
    // The plan was deleted: there is nothing to put back, and its note must not stand in the way of the next one.
    let Some(now) = choice(&scheme) else {
        log("the power plan with the lid setting is gone");
        let _ = store::keep_lid("");
        return;
    };
    let after = given_back(now, own);
    if after != now && !choose(&scheme, after) {
        return log("the lid setting could not be put back; it is tried again at the next start");
    }
    let _ = store::keep_lid("");
}

/// Changed by the person meanwhile, plugged in or on battery: that one stands, the other goes back.
fn given_back(now: (u32, u32), own: (u32, u32)) -> (u32, u32) {
    let back = |now, own| if now == NOTHING { own } else { now };
    (back(now.0, own.0), back(now.1, own.1))
}

trait Number {
    fn to_u128(&self) -> u128;
}

impl Number for GUID {
    fn to_u128(&self) -> u128 {
        (u128::from(self.data1) << 96)
            | (u128::from(self.data2) << 80)
            | (u128::from(self.data3) << 64)
            | u128::from(u64::from_be_bytes(self.data4))
    }
}

fn parse(note: &str) -> Option<(GUID, (u32, u32))> {
    let mut parts = note.split(';');
    let scheme = GUID::from_u128(u128::from_str_radix(parts.next()?, 16).ok()?);
    Some((
        scheme,
        (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_made_meanwhile_stands() {
        assert_eq!(given_back((NOTHING, NOTHING), (1, 2)), (1, 2));
        assert_eq!(given_back((3, NOTHING), (1, 2)), (3, 2));
    }

    #[test]
    fn the_note_brings_the_setting_back() {
        assert_eq!(LID.to_u128(), 0x5ca83367_6e45_459f_a27b_476b1d01c936);
        let (scheme, own) = parse(&format!("{:032x};1;2", LID.to_u128())).unwrap();
        assert_eq!((scheme.to_u128(), own), (LID.to_u128(), (1, 2)));
        assert!(parse("").is_none() && parse("zz;1;2").is_none() && parse("1;2").is_none());
    }
}
