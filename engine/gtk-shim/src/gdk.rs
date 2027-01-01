//! A key by its keyval (X keysym), as GDK names it.
use glib::translate::{FromGlib, IntoGlib};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Key(u32);

macro_rules! keys {
    ($($name:ident = $value:literal),+ $(,)?) => {
        #[allow(non_upper_case_globals)]
        impl Key { $(pub const $name: Key = Key($value);)+ }
    };
}

keys! {
    a = 0x61, A = 0x41, BackSpace = 0xff08, Tab = 0xff09, Return = 0xff0d, KP_Enter = 0xff8d, Scroll_Lock = 0xff14,
    Sys_Req = 0xff15, Escape = 0xff1b, Home = 0xff50, Left = 0xff51, Up = 0xff52, Right = 0xff53, Down = 0xff54,
    Page_Up = 0xff55, Page_Down = 0xff56, End = 0xff57, Delete = 0xffff, F1 = 0xffbe, F2 = 0xffbf, F3 = 0xffc0,
    F4 = 0xffc1, F5 = 0xffc2, F6 = 0xffc3, F7 = 0xffc4, F8 = 0xffc5, F9 = 0xffc6, F10 = 0xffc7, F11 = 0xffc8,
    F12 = 0xffc9, ISO_Left_Tab = 0xfe20, Insert = 0xff63, KP_Home = 0xff95, KP_Left = 0xff96, KP_Up = 0xff97,
    KP_Right = 0xff98, KP_Down = 0xff99, KP_Page_Up = 0xff9a, KP_Page_Down = 0xff9b, KP_End = 0xff9c, KP_Insert = 0xff9e,
    KP_Delete = 0xff9f, KP_5 = 0xffb5,
}

impl Key {
    /// The key that types `character`.
    pub fn from_char(character: char) -> Self {
        match character as u32 {
            latin @ (0x20..=0x7e | 0xa0..=0xff) => Self(latin),
            other => Self(0x0100_0000 + other),
        }
    }

    pub fn to_unicode(self) -> Option<char> {
        match self.0 {
            latin @ (0x20..=0x7e | 0xa0..=0xff) => char::from_u32(latin),
            other @ 0x0100_0100..=0x0110_ffff => char::from_u32(other - 0x0100_0000),
            _ => None,
        }
    }
}

impl IntoGlib for Key {
    type GlibType = u32;
    fn into_glib(self) -> u32 {
        self.0
    }
}

impl FromGlib<u32> for Key {
    unsafe fn from_glib(value: u32) -> Self {
        Self(value)
    }
}
