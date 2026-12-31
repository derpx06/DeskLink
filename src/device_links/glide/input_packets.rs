//! Input as the phone receives it: held modifiers ([`Mods`]) and evdev button
//! codes, the mouse, scroll and key packets, and the keymap cache the
//! worker's lookup fills.
//!
//! Sibling edges: none (the parent's limits only).

use super::*;

pub(super) fn mousepad(build: impl FnOnce(&mut NetworkPacket)) -> NetworkPacket {
    let mut packet = NetworkPacket::new(PACKET_TYPE_MOUSEPAD_REQUEST);
    build(&mut packet);
    packet
}

pub(super) fn scroll(dx: f64, dy: f64) -> NetworkPacket {
    mousepad(|packet| {
        packet.set("scroll", true);
        packet.set("dx", dx);
        packet.set("dy", dy);
    })
}

/// A key press for the phone: a special key's number or the text it types,
/// with the modifiers held.
pub(super) fn key_packet(key: gdk::Key, mods: Mods) -> Option<NetworkPacket> {
    let special = crate::device_links::special_keys::map_gdk_key_to_special(key);
    let text = key
        .to_unicode()
        .filter(|character| !character.is_control())
        .map(|character| character.to_string());
    if special == 0 && text.is_none() {
        return None;
    }
    Some(mousepad(|packet| {
        if special != 0 {
            packet.set("specialKey", special);
        } else if let Some(text) = text {
            packet.set("key", text);
        }
        packet.set("shift", mods.shift);
        packet.set("ctrl", mods.ctrl);
        packet.set("alt", mods.alt);
        packet.set("super", mods.meta);
    }))
}

/// The accents a keyboard types before their letter: the keyval, the accent put on a letter, and it alone.
const ACCENTS: [(u32, char, char); 13] = [
    (0xfe50, '\u{300}', '`'),
    (0xfe51, '\u{301}', '\''),
    (0xfe52, '\u{302}', '^'),
    (0xfe53, '\u{303}', '~'),
    (0xfe54, '\u{304}', '\u{af}'),
    (0xfe55, '\u{306}', '\u{2d8}'),
    (0xfe56, '\u{307}', '\u{2d9}'),
    (0xfe57, '\u{308}', '"'),
    (0xfe58, '\u{30a}', '\u{b0}'),
    (0xfe59, '\u{30b}', '\u{2dd}'),
    (0xfe5a, '\u{30c}', '\u{2c7}'),
    (0xfe5b, '\u{327}', '\u{b8}'),
    (0xfe5c, '\u{328}', '\u{2db}'),
];

/// The keyval of a character: Latin-1 as it is, the rest as `0x01000000 + code point`.
pub(super) fn key_of(character: char) -> gdk::Key {
    let code = u32::from(character);
    let keyval = if code < 0x100 {
        code
    } else {
        code + 0x0100_0000
    };
    // SAFETY: any u32 is a valid GDK keyval number.
    unsafe { glib::translate::from_glib(keyval) }
}

/// What `key` types after the accent that waited, and the accent that waits now. The phone is sent whole letters: a dead
/// key alone means nothing there, and "ação" arrived as "acao".
pub(super) fn accented(
    waiting: Option<gdk::Key>,
    key: gdk::Key,
) -> (Vec<gdk::Key>, Option<gdk::Key>) {
    use glib::translate::IntoGlib;
    let find = |key: gdk::Key| {
        let value = key.into_glib();
        ACCENTS.iter().find(|(dead, ..)| *dead == value)
    };
    let Some((_, mark, alone)) = waiting.and_then(find) else {
        return match find(key) {
            Some(_) => (Vec::new(), Some(key)),
            None => (vec![key], None),
        };
    };
    let alone = key_of(*alone);
    if let Some((_, _, next)) = find(key) {
        // The same accent twice, or another one: both as they are.
        return (vec![alone, key_of(*next)], None);
    }
    let Some(letter) = key.to_unicode().filter(|letter| !letter.is_control()) else {
        // Escape, Backspace: the accent is given up.
        return (vec![key], None);
    };
    if letter == ' ' {
        return (vec![alone], None);
    }
    let one = glib::normalize(
        format!("{letter}{mark}"),
        glib::NormalizeMode::DefaultCompose,
    );
    let mut one = one.chars();
    match (one.next(), one.next()) {
        (Some(letter), None) => (vec![key_of(letter)], None),
        _ => (vec![alone, key], None),
    }
}

/// What the keymap said for each (key, level), for [`KEY_TTL`] (the user may
/// switch layout), at most [`KEY_CACHE_MAX`] of them.
#[derive(Default)]
pub(super) struct KeyCache(pub(super) HashMap<(u32, Mods), (Option<u32>, Instant)>);

/// How long a keymap answer is kept.
pub(super) const KEY_TTL: Duration = Duration::from_secs(30);

impl KeyCache {
    pub(super) fn get(&self, key: (u32, Mods), now: Instant) -> Option<Option<u32>> {
        self.0
            .get(&key)
            .filter(|(_, at)| now.duration_since(*at) < KEY_TTL)
            .map(|(found, _)| *found)
    }

    pub(super) fn put(&mut self, key: (u32, Mods), found: Option<u32>, now: Instant) {
        if self.0.len() >= KEY_CACHE_MAX {
            self.0.clear();
        }
        self.0.insert(key, (found, now));
    }
}

/// Held modifiers, from the captured keys themselves.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(super) struct Mods {
    pub(super) shift: bool,
    pub(super) ctrl: bool,
    pub(super) alt: bool,
    pub(super) altgr: bool,
    pub(super) meta: bool,
    pub(super) caps: bool,
    /// Held down: half of the shortcut that brings the pointer back.
    pub(super) esc: bool,
}

/// evdev codes.
pub(super) const KEY_ESC: u32 = 1;
pub(super) const BTN_LEFT: u32 = 0x110;
pub(super) const BTN_RIGHT: u32 = 0x111;
pub(super) const BTN_MIDDLE: u32 = 0x112;
pub(super) const BTN_SIDE: u32 = 0x113;
pub(super) const BTN_EXTRA: u32 = 0x114;

impl Mods {
    /// Updates for a modifier key; false when `code` is not one.
    pub(super) fn update(&mut self, code: u32, pressed: bool) -> bool {
        if code == KEY_ESC {
            self.esc = pressed;
        }
        let held = match code {
            42 | 54 => &mut self.shift,
            29 | 97 => &mut self.ctrl,
            56 => &mut self.alt,
            100 => &mut self.altgr,
            125 | 126 => &mut self.meta,
            58 => return true, // Caps Lock: its state comes as `Locked`.
            _ => return false,
        };
        *held = pressed;
        true
    }

    /// This press (already in [`Mods::update`]) completes Super+Esc, whichever of the two went down first.
    pub(super) fn comes_back(&self, code: u32, pressed: bool) -> bool {
        pressed && self.meta && self.esc && matches!(code, KEY_ESC | 125 | 126)
    }
}
