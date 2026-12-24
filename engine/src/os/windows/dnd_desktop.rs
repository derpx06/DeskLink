//! Windows' own Do Not Disturb. Windows has no public way to read or turn it, so none is claimed and the phone is told
//! nothing about it.

pub(crate) struct Switch;

impl Switch {
    pub(crate) fn open(_changed: fn()) -> Option<Self> {
        None
    }
}

impl crate::device_links::dnd::Banners for Switch {
    fn shown(&self) -> Option<bool> {
        None
    }
    fn set_shown(&mut self, _shown: bool) {}
}
