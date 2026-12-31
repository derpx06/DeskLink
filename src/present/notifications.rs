//! A device's notifications as every window lists them: the filters, the groups by app, the words of an empty list.

use crate::device_links::device::{DeviceNotification, DeviceView};

/// Which notifications the page shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Filter {
    #[default]
    All,
    /// The ones that take a reply (a chat, often an email too).
    CanReply,
    Other,
}

impl Filter {
    pub(crate) const CHIPS: [(Filter, &'static str); 3] = [
        (Filter::All, "All"),
        (Filter::CanReply, "Can reply"),
        (Filter::Other, "Other"),
    ];

    pub(crate) fn shows(self, notification: &DeviceNotification) -> bool {
        let message = notification.request_reply_id.is_some();
        match self {
            Self::All => true,
            Self::CanReply => message,
            Self::Other => !message,
        }
    }
}

/// The name an app's heading says ("Other app" when the phone sent none).
pub(crate) fn app_label(app: &str) -> &str {
    if app.trim().is_empty() {
        "Other app"
    } else {
        app
    }
}

/// What `filter` shows, by app, in the order of each app's newest (the list
/// comes newest first), the app's own in their order: (app, ids).
pub(crate) fn by_app(
    notifications: &[DeviceNotification],
    filter: Filter,
) -> Vec<(String, Vec<String>)> {
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    for notification in notifications.iter().filter(|n| filter.shows(n)) {
        let app = app_label(&notification.app_name);
        match groups.iter_mut().find(|(name, _)| name == app) {
            Some((_, ids)) => ids.push(notification.id.clone()),
            None => groups.push((app.to_string(), vec![notification.id.clone()])),
        }
    }
    groups
}

/// What Clear all dismisses with `filter` on: what it shows, if the phone
/// lets it be cleared.
pub(crate) fn to_clear(notifications: &[DeviceNotification], filter: Filter) -> Vec<String> {
    notifications
        .iter()
        .filter(|n| n.is_clearable && filter.shows(n))
        .map(|n| n.id.clone())
        .collect()
}

/// Whether the phone hid the notification's words (Android's own line for a
/// private notification).
pub(crate) fn is_hidden_content(text: &str) -> bool {
    text.trim().to_lowercase().contains("content hidden")
}

/// What the empty list says: an empty list with the phone connected may also
/// mean the phone never got notification access (J11), which nothing else
/// shows.
pub(crate) fn empty_line(phone: &str, kind: &str, connected: bool, access: Option<bool>) -> String {
    if access == Some(false) {
        format!("Turn on notification access in DeskLink on {phone}.")
    } else if connected && crate::peer_words::is_computer(kind) {
        // A computer has no such permission: it has a switch of its own.
        format!(
            "{phone}'s notifications show up here. Nothing yet? Turn on sending notifications in \
             DeskLink's settings on {phone}."
        )
    } else if connected {
        format!(
            "{phone}'s notifications show up here. Nothing yet? Allow notification access in \
             DeskLink on {phone}."
        )
    } else {
        format!("{phone}'s notifications land here once it is back.")
    }
}

/// What the notification says. Its one-line form starts with the title, which is shown above it already.
pub(crate) fn body(notification: &DeviceNotification) -> &str {
    if !notification.text.is_empty() {
        return &notification.text;
    }
    match notification.ticker.strip_prefix(&notification.title) {
        Some("") => "",
        Some(rest) => rest.strip_prefix(": ").unwrap_or(&notification.ticker),
        None => &notification.ticker,
    }
}

/// One paragraph: blank lines dropped and every run of spaces and line
/// breaks one space. Pango caps lines per paragraph, so a message of ten
/// short paragraphs was never cut (the owner's 15-line WhatsApp card).
pub(crate) fn one_paragraph(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// "Cleared 12 on Pixel 9".
pub(crate) fn cleared_words(count: usize, device: &str) -> String {
    format!("Cleared {count} on {device}")
}

/// What the page's count says while the phone's notifications are off here.
pub(crate) fn hidden_words(waiting: usize) -> String {
    match waiting {
        0 => "Hidden on this computer".to_string(),
        n => format!("{n} hidden on this computer"),
    }
}

/// Clear all asks first above this many.
pub(crate) const CLEAR_WITHOUT_ASKING: usize = 5;

/// What a list without a notification says under `filter`: a title and a line.
pub(crate) fn empty_words(device: &DeviceView, filter: Filter) -> (String, String) {
    let name = &device.name;
    if !device.notifications.is_empty() {
        let title = if filter == Filter::CanReply {
            "Nothing to reply to"
        } else {
            "Nothing else"
        };
        return (title.into(), "Choose All to see every notification.".into());
    }
    if device.notification_access == Some(false) {
        return (
            format!("Turn on notification access in DeskLink on {name}"),
            format!("Until you do, {name}'s notifications can't show up here."),
        );
    }
    (
        "All quiet".into(),
        empty_line(
            name,
            &device.device_type,
            device.feature_transport_ready,
            device.notification_access,
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_title_is_not_said_twice() {
        let said = |title: &str, text: &str, ticker: &str| {
            body(&DeviceNotification {
                id: "1".into(),
                app_name: "Mail".into(),
                title: title.into(),
                text: text.into(),
                ticker: ticker.into(),
                is_clearable: true,
                request_reply_id: None,
                actions: Vec::new(),
                silent: false,
                time: 0,
                app_icon: None,
            })
            .to_string()
        };
        assert_eq!(said("Asha", "Hi", "Asha: Hi"), "Hi");
        assert_eq!(said("Asha", "", "Asha: Hi"), "Hi");
        assert_eq!(said("Asha", "", "Asha"), "");
        assert_eq!(said("Asha", "", "Ashar: Hi"), "Ashar: Hi");
        assert_eq!(said("", "", "Hi"), "Hi");
    }
}
