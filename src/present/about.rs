//! What every About window says: whose DeskLink is, where to go, what is new and the notices it owes.

pub(crate) const DEVELOPER: &str = "derpx06";
pub(crate) const COPYRIGHT: &str = "© 2026 derpx06 and the authors named in the source code";
pub(crate) const WEBSITE: &str = "https://github.com/derpx06/DeskLink";
pub(crate) const ISSUES: &str = "https://github.com/derpx06/DeskLink/issues";
pub(crate) const PRIVACY: &str = "https://github.com/derpx06/DeskLink#privacy";

/// What changed in this version, in plain words: the one line, then the list.
pub(crate) const NEWS: (&str, &[&str]) = (
    "The first public release, a beta: a steadier connection, notes and a calmer Home.",
    &[
        "Says \u{201c}Checking connection\u{2026}\u{201d} when the phone goes quiet, and recovers or gives up within seconds.",
        "Comes back by itself after sleep, a new network or a restart.",
        "File transfers pick up where they stopped and never arrive twice.",
        "A Notes card on Home, and a layout that uses a big window.",
        "Glide, sound both ways, and the phone's notes, snippets, contacts and calls here when you turn them on.",
        "Pairing from the phone brings the connection up by itself.",
    ],
);

/// Whose work comes with DeskLink: its name, its authors and its licence.
pub(crate) const NOTICES: &[(&str, Option<&str>, &str)] = &[
    (
        "JetBrains Mono",
        Some("© 2020 The JetBrains Mono Project Authors"),
        "The terminal font. SIL Open Font License, version 1.1: https://openfontlicense.org",
    ),
    (
        "Geist, Geist Mono and Instrument Serif",
        Some("© Vercel; © Instrument"),
        "The interface fonts. SIL Open Font License, version 1.1: https://openfontlicense.org",
    ),
    (
        "Material Symbols",
        Some("© Google LLC"),
        "Apache License, version 2.0: https://www.apache.org/licenses/LICENSE-2.0",
    ),
    (
        "Other libraries",
        None,
        "The Rust crates DeskLink is built from, each with its licence, are listed in THIRD_PARTY_LICENSES, installed with DeskLink.",
    ),
];
