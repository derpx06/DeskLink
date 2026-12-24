//! Finding a setting: the rows of each group with their search words and
//! synonyms (`ROWS`, `GROUPS`), and filtering the groups by a query.
//!
//! Sibling edges: none.

use super::*;

/// Every settings row inside `widget`.
pub(super) fn rows_in(widget: &gtk::Widget, found: &mut Vec<adw::PreferencesRow>) {
    if let Some(row) = widget.downcast_ref::<adw::PreferencesRow>() {
        found.push(row.clone());
    }
    let mut child = widget.first_child();
    while let Some(next) = child {
        rows_in(&next, found);
        child = next.next_sibling();
    }
}

/// The widget name of a row whose visibility is its own state (the glide
/// arrangement follows the glide switch): the search leaves it alone.
pub(super) const OWN_VISIBILITY: &str = "own-visibility";

/// A markup string as the plain text it shows ("Privacy &amp; security" is
/// "Privacy & security"); text that is not markup is itself.
pub(super) fn plain(markup: &str) -> String {
    gtk::pango::parse_markup(markup, '\0')
        .map_or_else(|_| markup.to_string(), |(_, text, _)| text.to_string())
}

/// A group as the search sees it: the group, its rows, and which of them
/// were shown before any search (a row hidden on purpose stays hidden).
pub(super) struct Searchable {
    group: adw::PreferencesGroup,
    rows: Vec<(adw::PreferencesRow, bool)>,
    shown: bool,
}

pub(super) fn searchable(groups: &[adw::PreferencesGroup]) -> Vec<Searchable> {
    groups
        .iter()
        .map(|group| {
            let mut rows = Vec::new();
            rows_in(group.upcast_ref(), &mut rows);
            Searchable {
                group: group.clone(),
                rows: rows
                    .into_iter()
                    .filter(|row| row.widget_name() != OWN_VISIBILITY)
                    .map(|row| {
                        let shown = row.is_visible();
                        (row, shown)
                    })
                    .collect(),
                shown: group.is_visible(),
            }
        })
        .collect()
}

/// Shows only the rows (and groups) whose title, line or search words hold
/// every word of `query`; a group whose own title does shows whole. True
/// when anything shows.
pub(super) fn filter_groups(groups: &[Searchable], query: &str) -> bool {
    // Typed text against the plain words of the rows, not their markup.
    let query = query.trim().to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    let all_in = |text: &str| words.iter().all(|word| text.contains(word));
    let mut any = false;
    for Searchable { group, rows, shown } in groups {
        let whole = query.is_empty() || all_in(&plain(&group.title()).to_lowercase());
        let mut matching = 0;
        for (row, was_shown) in rows {
            let title = plain(&row.title());
            let mut text = format!("{title} {}", keywords_of(&title)).to_lowercase();
            if let Some(subtitle) = row
                .downcast_ref::<adw::ActionRow>()
                .and_then(|action| action.subtitle())
            {
                text.push(' ');
                text.push_str(&plain(&subtitle).to_lowercase());
            }
            let matches = whole || all_in(&text);
            row.set_visible(*was_shown && matches);
            matching += usize::from(*was_shown && matches);
        }
        let visible = *shown && (matching > 0 || rows.is_empty());
        group.set_visible(visible);
        any |= visible;
    }
    any
}

/// The setting an everyday word means ("startup": Start at login). A row that
/// names the device is given by the part before its name, which finds it.
pub(super) fn meant(query: &str) -> Option<&'static str> {
    let query = query.trim().to_lowercase();
    if query.len() < 3 {
        return None;
    }
    ROWS.iter()
        .find(|row| row.words.contains(&query))
        .map(|row| {
            row.title
                .split("{phone}")
                .next()
                .unwrap_or(row.title)
                .trim()
        })
        .filter(|title| !title.is_empty())
}

/// One setting as Settings search and Find anything know it.
pub(in crate::window) struct SettingRow {
    /// An index into [`GROUPS`].
    pub(in crate::window) group: usize,
    /// The row's title; `{phone}` is the phone's name.
    pub(in crate::window) title: &'static str,
    /// Shown only with a paired phone.
    pub(in crate::window) phone: bool,
    /// Words people type for it that the row does not say (never shown).
    pub(in crate::window) words: &'static str,
}

const fn row(group: usize, title: &'static str, phone: bool, words: &'static str) -> SettingRow {
    SettingRow {
        group,
        title,
        phone,
        words,
    }
}

/// Every setting, group by group: the same titles as
/// `testdata/settings_rows.json` (a test keeps the two in step).
pub(in crate::window) const ROWS: [SettingRow; 47] = [
    row(0, "Keep this computer awake while a device is connected", false, "sleep suspend lid closed battery power stay awake caffeine"),
    row(0, "Let this device keep the computer awake", true, "sleep suspend lid battery power stay awake allow"),
    row(0, "Start at login", false, "startup start at login autostart boot launch open automatically restart"),
    row(0, "This computer's name", false, "rename name computer name hostname what devices see"),
    row(0, "Pair another device…", false, "pair add new phone connect second device qr code tablet"),
    row(0, "Style", false, "dark mode light theme night colours colors appearance"),
    row(0, "Accent colour", false, "accent color colour theme highlight blue red green purple pink orange teal amber graphite swatch buttons links selection"),
    row(0, "Serif titles", false, "serif titles headings big names font typeface appearance"),
    row(0, "Compact density", false, "compact density tighter rows small windows spacing appearance"),
    row(0, "Tray icon", false, "status icon top bar panel system tray indicator"),
    row(0, "GNOME extension", false, "top bar menu panel quick settings lock screen"),
    row(0, "Phone in the top bar", false, "top bar panel indicator icon"),
    row(1, "Show {phone}'s notifications here", true, "alerts messages banners reply mirror popups"),
    row(1, "Command alerts", true, "terminal finished done long running command notify notifications"),
    row(1, "Send this computer's notifications to the device", true, "forward desktop notifications alerts apps"),
    row(1, "Send this computer's notifications to {phone}", true, "forward desktop notifications alerts apps this device only own choice"),
    row(1, "Share Do Not Disturb with {phone}", true, "dnd silent quiet mute focus banners notifications"),
    row(1, "Share this computer's clipboard with devices", true, "copy paste sync clipboard text"),
    row(1, "Share the clipboard with {phone}", true, "copy paste sync clipboard text this device only own choice"),
    row(1, "Talk on this computer during calls", true, "bluetooth phone call hands-free handsfree headset speaker microphone sound audio pair"),
    row(1, "Pause music during calls", true, "media player music pause stop audio sound ring phone call"),
    row(1, "Show calls on this computer", true, "phone call incoming answer decline ring bar notification missed calls"),
    row(1, "Show caller names on the lock screen", true, "privacy lock screen locked caller id name number hide show incoming call"),
    row(1, "Ring on this computer", true, "ring sound chime tone phone call volume quiet silent"),
    row(1, "Name callers from {phone}'s contacts", true, "caller id contacts names numbers people who is calling"),
    row(1, "Devices may hear this computer's microphone", true, "mic microphone audio voice record sound listen"),
    row(1, "{phone} may hear this computer's microphone", true, "mic microphone audio voice record sound listen this device only own choice"),
    row(1, "Bucket with {phone}", true, "shared folder files sync drop share"),
    row(1, "Downloads folder", true, "download location save where files go received folder open"),
    row(1, "Show Send to phone in the file manager", true, "right click context menu files nautilus dolphin nemo thunar send to open with"),
    row(1, "Accept photos and screenshots from {phone}", true, "photos pictures images gallery camera screenshots automatic files"),
    row(2, "Glide onto {phone}", true, "mouse keyboard pointer cursor trackpad touchpad edge move control screen edge"),
    row(2, "Let the device control mouse and keyboard", true, "remote control share screen screen sharing mouse keyboard trackpad touchpad approve allow permissions"),
    row(2, "Don't ask again on this computer", true, "remember approval permission prompt unattended remote control screen share restart"),
    row(3, "Ask before terminal and screen access", false, "password session password pin lock secure protect screen sharing terminal privacy"),
    row(3, "Terminal access", true, "terminal shell command line console allow permissions"),
    row(3, "Unlock with {phone} nearby", true, "unlock lock screen login password nearby proximity"),
    row(3, "Lock when I walk away with {phone}", true, "lock away leave walk screen lock security"),
    row(3, "Unpair {phone}…", true, "unpair forget remove phone disconnect delete pair"),
    row(4, "Check for updates", false, "update updates new version release check latest upgrade"),
    row(4, "Check automatically", false, "update updates automatic daily background check"),
    row(4, "Update channel", false, "update updates stable beta channel release preview"),
    row(4, "All versions", false, "update updates download changelog release notes github older"),
    row(5, "Connection history", false, "log logs sessions past connections when activity"),
    row(5, "System check", false, "requirements install missing problems troubleshoot diagnose fix permissions"),
    row(5, "Crash reports", false, "logs bug report crash folder problems"),
    row(5, "About", false, "about version credits licence license developer new release notes problem"),
];

/// Whether `title` is `template` with the phone's name in place of `{phone}`.
pub(in crate::window) fn fits(template: &str, title: &str) -> bool {
    match template.split_once("{phone}") {
        Some((head, tail)) => {
            title.len() > head.len() + tail.len()
                && title.starts_with(head)
                && title.ends_with(tail)
        }
        None => template == title,
    }
}

/// What people type, and the setting it must find (Settings search and
/// Find anything both).
#[cfg(test)]
pub(in crate::window) const SYNONYMS: [(&str, &str); 38] = [
    (
        "battery",
        "Keep this computer awake while a device is connected",
    ),
    ("notifications", "Show {phone}'s notifications here"),
    ("lock", "Lock when I walk away with {phone}"),
    ("unlock", "Unlock with {phone} nearby"),
    ("files", "Bucket with {phone}"),
    ("folder", "Downloads folder"),
    ("download location", "Downloads folder"),
    ("keyboard", "Let the device control mouse and keyboard"),
    ("mouse", "Glide onto {phone}"),
    ("trackpad", "Glide onto {phone}"),
    ("screen", "Ask before terminal and screen access"),
    ("share screen", "Let the device control mouse and keyboard"),
    ("dark mode", "Style"),
    ("sound", "Devices may hear this computer's microphone"),
    ("microphone", "Devices may hear this computer's microphone"),
    ("password", "Ask before terminal and screen access"),
    ("pair", "Pair another device…"),
    ("unpair", "Unpair {phone}…"),
    ("forget", "Unpair {phone}…"),
    ("rename", "This computer's name"),
    ("startup", "Start at login"),
    ("start at login", "Start at login"),
    ("privacy", "Ask before terminal and screen access"),
    ("permissions", "Terminal access"),
    ("gallery", "Accept photos and screenshots from {phone}"),
    ("pictures", "Accept photos and screenshots from {phone}"),
    ("touchpad", "Glide onto {phone}"),
    ("copy paste", "Share this computer's clipboard with devices"),
    ("alerts", "Show {phone}'s notifications here"),
    ("calls", "Show calls on this computer"),
    ("shell", "Terminal access"),
    ("remove phone", "Unpair {phone}…"),
    ("contacts", "Name callers from {phone}'s contacts"),
    ("computer", "This computer's name"),
    ("version", "Check for updates"),
    ("beta", "Update channel"),
    ("upgrade", "Check for updates"),
    ("logs", "Crash reports"),
];

/// The search words of the row titled `title` ("" for one not in [`ROWS`]).
fn keywords_of(title: &str) -> &'static str {
    ROWS.iter()
        .find(|row| fits(row.title, title))
        .map_or("", |row| row.words)
}

/// The six sections of Settings, in the order the phone uses too
/// (`testdata/settings_rows.json`, spec "Settings in 6 sections"): each is
/// the old groups folded in order. This device = Connection + Appearance;
/// Sharing = Notifications, Clipboard, Calls, Sound and Files; Screen and
/// control = Control; Privacy and security; Updates; Advanced.
pub(in crate::window) const GROUPS: [&str; 6] = [
    "This device",
    "Sharing",
    "Screen and control",
    "Privacy and security",
    "Updates",
    "Advanced",
];
