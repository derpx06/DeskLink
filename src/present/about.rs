//! What every About window says: whose DeskLink is, where to go, what is new and the notices it owes.

pub(crate) const DEVELOPER: &str = "derpx06";
/// Who made it, on GitHub.
pub(crate) const PROFILE: &str = "https://github.com/derpx06";
pub(crate) const COPYRIGHT: &str = "© 2026 derpx06 and the authors named in the source code";
pub(crate) const WEBSITE: &str = "https://desklink.derpx06.com";
/// Where the code is: what "Star on GitHub" opens.
pub(crate) const REPO: &str = "https://github.com/derpx06/DeskLink";
pub(crate) const STAR: &str = "Star on GitHub";
/// The invitation, and where it leads: how to help, for who comes new.
pub(crate) const INVITE: &str = "Want to contribute?";
pub(crate) const CONTRIBUTE: &str =
    "https://github.com/derpx06/DeskLink/blob/master/CONTRIBUTING.md";
pub(crate) const ISSUES: &str = "https://github.com/derpx06/DeskLink/issues";
pub(crate) const PRIVACY: &str = "https://github.com/derpx06/DeskLink#privacy";

/// What changed in this version, in plain words: the one line, then the list.
pub(crate) const NEWS: (&str, &[&str]) = (
    "A beta: smoother screen sharing, calmer pages, a new icon and a round of fixes.",
    &[
        "Screen sharing is steadier on weak Wi-Fi, and a short drop no longer ends it.",
        "Search, All tools and pairing fit small windows and large text.",
        "Files carry on after a bad moment.",
        "A computer that is only switched off is not said to need an update.",
        "About is easy to find, with links to star DeskLink or help build it.",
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
