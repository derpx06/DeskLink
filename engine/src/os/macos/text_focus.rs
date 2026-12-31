//! Knowing that a text field has the focus, so the phone brings its keyboard up. Not on a Mac yet, as on Windows: the
//! phone's keyboard button does it.

pub(crate) struct TextFocusWatcher;

impl TextFocusWatcher {
    pub(crate) fn start(_on_change: impl Fn(bool) + Send + 'static) -> Self {
        Self
    }
    pub(crate) fn clicked(&self, _spot: (f64, f64)) {}
}

pub(crate) fn hold_accessibility(_holder: &str, _wanted: bool) {}

/// macOS needs no program started again for this.
pub(crate) fn take_restart_hint() -> bool {
    false
}
