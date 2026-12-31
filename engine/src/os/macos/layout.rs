//! What the keys of this Mac's keyboard layout type. macOS gives the layout out on the main thread only, so a copy is
//! kept and made anew whenever the person changes it.

use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::{Once, PoisonError, RwLock};

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2_core_foundation::{CFData, CFRetained, CFString, CFType};
use objc2_foundation::{NSDistributedNotificationCenter, NSNotification, NSString};

/// Apple's `UCKeyboardLayout`, as it is.
static LAYOUT: RwLock<Option<Vec<u32>>> = RwLock::new(None);

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    static kTISPropertyUnicodeKeyLayoutData: &'static CFString;
    fn TISCopyCurrentKeyboardLayoutInputSource() -> Option<NonNull<CFType>>;
    fn TISGetInputSourceProperty(source: &CFType, key: &CFString) -> *const CFData;
    fn LMGetKbdType() -> u8;
    fn UCKeyTranslate(
        layout: *const c_void,
        key: u16,
        action: u16,
        modifiers: u32,
        keyboard: u32,
        options: u32,
        dead: *mut u32,
        room: usize,
        length: *mut usize,
        text: *mut u16,
    ) -> i32;
}

/// Starts keeping the layout; the first copy comes a moment later.
pub(crate) fn start() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        DispatchQueue::main().exec_async(|| {
            read();
            let changed = RcBlock::new(|_: NonNull<NSNotification>| {
                DispatchQueue::main().exec_async(read);
            });
            // SAFETY: the block takes what it documents.
            let watcher = unsafe {
                NSDistributedNotificationCenter::defaultCenter()
                    .addObserverForName_object_queue_usingBlock(
                        Some(&NSString::from_str(
                            "com.apple.Carbon.TISNotifySelectedKeyboardInputSourceChanged",
                        )),
                        None,
                        None,
                        &changed,
                    )
            };
            // For as long as DeskLink runs.
            std::mem::forget(watcher);
        });
    });
}

/// On the main thread only.
fn read() {
    // SAFETY: the main thread, and Apple's own names; what is copied is ours to let go, what is got is not.
    let bytes = unsafe {
        let Some(source) = TISCopyCurrentKeyboardLayoutInputSource() else {
            return;
        };
        let source = CFRetained::from_raw(source);
        TISGetInputSourceProperty(&source, kTISPropertyUnicodeKeyLayoutData)
            .as_ref()
            .map(CFData::to_vec)
    };
    let words = bytes.map(|bytes| {
        bytes
            .chunks(4)
            .map(|chunk| {
                let mut word = [0u8; 4];
                word[..chunk.len()].copy_from_slice(chunk);
                u32::from_ne_bytes(word)
            })
            .collect()
    });
    *LAYOUT.write().unwrap_or_else(PoisonError::into_inner) = words;
}

/// What a key types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Typed {
    Text(char),
    /// An accent for the next letter.
    Dead(char),
    Nothing,
}

/// `Carbon`'s marks for the keys held, as `UCKeyTranslate` wants them (`>> 8`).
const SHIFT: u32 = 2;
const CAPS: u32 = 4;
const OPTION: u32 = 8;

/// What the key at `code` types with these held; `None` while the layout is not known.
pub(crate) fn typed(code: u16, shift: bool, option: bool, caps: bool) -> Option<Typed> {
    let layout = LAYOUT.read().unwrap_or_else(PoisonError::into_inner);
    let layout = layout.as_ref()?;
    let hold = |on: bool, mark: u32| if on { mark } else { 0 };
    let held = hold(shift, SHIFT) | hold(option, OPTION) | hold(caps, CAPS);
    let mut dead = 0u32;
    let first = translate(layout, code, held, &mut dead);
    if let Some(character) = first {
        return Some(if character.is_control() {
            Typed::Nothing
        } else {
            Typed::Text(character)
        });
    }
    if dead == 0 {
        return Some(Typed::Nothing);
    }
    // The space bar after an accent gives the accent alone.
    Some(translate(layout, SPACE, 0, &mut dead).map_or(Typed::Nothing, Typed::Dead))
}

const SPACE: u16 = 49;

fn translate(layout: &[u32], code: u16, held: u32, dead: &mut u32) -> Option<char> {
    let (mut text, mut length) = ([0u16; 8], 0usize);
    // SAFETY: the layout as Apple gave it, and buffers of the sizes given.
    let status = unsafe {
        UCKeyTranslate(
            layout.as_ptr().cast(),
            code,
            0,
            held,
            u32::from(LMGetKbdType()),
            0,
            dead,
            text.len(),
            &mut length,
            text.as_mut_ptr(),
        )
    };
    let units = text.get(..length).filter(|_| status == 0)?;
    char::decode_utf16(units.iter().copied())
        .next()
        .and_then(Result::ok)
}

/// The key that types `character` without any other held; for a shortcut. Layouts without Latin letters (Russian, Greek)
/// have the shortcuts where a US keyboard has them, as macOS itself does.
pub(crate) fn key_for(character: char) -> Option<u16> {
    let wanted = character.to_lowercase().next().unwrap_or(character);
    (0..128u16)
        .find(|code| typed(*code, false, false, false) == Some(Typed::Text(wanted)))
        .or_else(|| us_key(wanted))
}

/// A key's place on a US keyboard.
fn us_key(character: char) -> Option<u16> {
    #[rustfmt::skip]
    const KEYS: [(char, u16); 47] = [
        ('a', 0), ('s', 1), ('d', 2), ('f', 3), ('h', 4), ('g', 5), ('z', 6), ('x', 7), ('c', 8), ('v', 9),
        ('b', 11), ('q', 12), ('w', 13), ('e', 14), ('r', 15), ('y', 16), ('t', 17), ('1', 18), ('2', 19), ('3', 20),
        ('4', 21), ('6', 22), ('5', 23), ('=', 24), ('9', 25), ('7', 26), ('-', 27), ('8', 28), ('0', 29), (']', 30),
        ('o', 31), ('u', 32), ('[', 33), ('i', 34), ('p', 35), ('l', 37), ('j', 38), ('\'', 39), ('k', 40), (';', 41),
        ('\\', 42), (',', 43), ('/', 44), ('n', 45), ('m', 46), ('.', 47), ('`', 50),
    ];
    KEYS.iter()
        .find(|(key, _)| *key == character)
        .map(|(_, code)| *code)
        .or((character == ' ').then_some(SPACE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shortcut_finds_its_key_before_the_layout_is_known() {
        assert_eq!(us_key('c'), Some(8));
        assert_eq!(us_key(' '), Some(SPACE));
        assert_eq!(us_key('я'), None);
        assert_eq!(key_for('Q'), key_for('q'));
    }
}
