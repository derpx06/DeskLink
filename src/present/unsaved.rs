//! A sealed file (notes, contacts) that could not be read just now: what is typed meanwhile is kept in memory.

/// The headline for a page about `what` ("notes", "contacts").
pub(crate) fn title(what: &str) -> String {
    format!("Your {what} can't be saved yet")
}

/// What happened, and what happens meanwhile.
pub(crate) const DETAIL: &str = "Their file could not be read just now (the key or the disk). \
     Nothing was lost. What you type meanwhile is kept until DeskLink quits.";

/// What Try again says when it did not help.
pub(crate) const STILL: &str = "Still can't read it";

/// What is asked before the old file is given up.
pub(crate) const FRESH: (&str, &str, &str) = (
    "Start fresh?",
    "The old file is kept as a backup beside it. What you type from now on is saved.",
    "Start fresh",
);
