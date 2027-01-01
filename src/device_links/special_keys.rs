//! The numbers the wire gives keys that type nothing (KDE Connect's `specialKey`).

use gtk::gdk::Key;

/// `keyval`'s number, 0 when it has none.
pub(crate) fn map_gdk_key_to_special(keyval: Key) -> i32 {
    match keyval {
        Key::BackSpace => 1,
        Key::Tab | Key::ISO_Left_Tab => 2,
        Key::Left | Key::KP_Left => 4,
        Key::Up | Key::KP_Up => 5,
        Key::Right | Key::KP_Right => 6,
        Key::Down | Key::KP_Down => 7,
        Key::Page_Up | Key::KP_Page_Up => 8,
        Key::Page_Down | Key::KP_Page_Down => 9,
        Key::Home | Key::KP_Home => 10,
        Key::End | Key::KP_End => 11,
        Key::Return | Key::KP_Enter => 12,
        Key::Delete | Key::KP_Delete => 13,
        Key::Escape => 14,
        Key::Sys_Req => 15,
        Key::Scroll_Lock => 16,
        Key::Insert | Key::KP_Insert => 17,
        Key::F1 => 21,
        Key::F2 => 22,
        Key::F3 => 23,
        Key::F4 => 24,
        Key::F5 => 25,
        Key::F6 => 26,
        Key::F7 => 27,
        Key::F8 => 28,
        Key::F9 => 29,
        Key::F10 => 30,
        Key::F11 => 31,
        Key::F12 => 32,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shift+Tab, Insert and the keypad without Num Lock are keys the phone knows.
    #[test]
    fn a_keypad_and_a_back_tab_have_the_numbers_of_the_plain_keys() {
        for (key, number) in [
            (Key::ISO_Left_Tab, 2),
            (Key::KP_Left, 4),
            (Key::KP_Up, 5),
            (Key::KP_Right, 6),
            (Key::KP_Down, 7),
            (Key::KP_Page_Up, 8),
            (Key::KP_Page_Down, 9),
            (Key::KP_Home, 10),
            (Key::KP_End, 11),
            (Key::KP_Delete, 13),
            (Key::Insert, 17),
            (Key::KP_Insert, 17),
            (Key::a, 0),
            (Key::KP_5, 0),
        ] {
            assert_eq!(map_gdk_key_to_special(key), number, "{key:?}");
        }
    }
}
