//! The notifications other apps post. macOS shows them to no other app: there is no public way to read them, and
//! reading its notification database is something it forbids. So none are sent, and Settings says so.

/// Which notification it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Origin(());

impl Origin {
    pub(crate) fn same_as(&self, other: &Self) -> bool {
        self == other
    }

    #[cfg(test)]
    pub(crate) fn for_test() -> Self {
        Self(())
    }
}

pub(crate) fn unavailable() -> Option<&'static str> {
    Some("macOS lets no app read the notifications of other apps, so this Mac's cannot be shown on your devices")
}

pub(crate) fn start() {}

pub(crate) fn close(_origin: &Origin) {}
