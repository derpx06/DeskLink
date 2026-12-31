//! The shared messages (`present::messages`) as this desktop's notifications.

use super::*;
use crate::present::messages::{Arg, Deed, Icon, Message, Tell, Weight};

impl DesklinkApplication {
    pub(crate) fn tell(&self, tell: Tell) {
        self::tell(self, tell);
    }
}

pub(crate) fn tell(app: &impl IsA<gio::Application>, tell: Tell) {
    match tell {
        Tell::Say(message) => app.send_notification(Some(&message.id), &notification(&message)),
        Tell::Unsay(id) => app.withdraw_notification(&id),
    }
}

fn notification(message: &Message) -> gio::Notification {
    use notice_text::{safe, MAX_BODY, MAX_TITLE};
    let markup = crate::device_links::asks::body_markup();
    // Only a body may be markup (the freedesktop spec): a title is plain text.
    let out = desk_notification(&safe(&message.title, MAX_TITLE, false));
    // GIO refuses a null body (a critical in the log): leave it unset.
    if !message.body.is_empty() {
        out.set_body(Some(&safe(&message.body, MAX_BODY, markup)));
    }
    out.set_priority(match message.weight {
        Weight::Low => gio::NotificationPriority::Low,
        Weight::Normal => gio::NotificationPriority::Normal,
        Weight::High => gio::NotificationPriority::High,
        Weight::Urgent => gio::NotificationPriority::Urgent,
    });
    match &message.icon {
        Icon::DeskLink => {}
        Icon::Call => out.set_icon(&gio::ThemedIcon::new("call-start-symbolic")),
        Icon::MissedCall => out.set_icon(&gio::ThemedIcon::new("call-missed-symbolic")),
        Icon::App(hash) => {
            if let Some(png) = crate::device_links::app_icons::png(hash) {
                out.set_icon(&gio::BytesIcon::new(&glib::Bytes::from(&*png)));
            }
        }
    }
    for button in &message.buttons {
        let (action, target) = action(&button.deed);
        out.add_button_with_target_value(&button.label, &action, target.as_ref());
    }
    // Explicit: GLib's freedesktop backend (Plasma, Xfce, MATE, Cinnamon, dunst) offers a click only for one.
    if let Some(deed) = &message.click {
        let (action, target) = action(deed);
        open_on_click(&out, &action, target.as_ref());
    }
    out
}

/// The application's action for `deed`, and its target: the one argument itself, or several as a tuple.
fn action(deed: &Deed) -> (String, Option<glib::Variant>) {
    let args: Vec<glib::Variant> = deed
        .args
        .iter()
        .map(|arg| match arg {
            Arg::Text(text) => text.to_variant(),
            Arg::Flag(flag) => flag.to_variant(),
        })
        .collect();
    let target = match args.as_slice() {
        [] => None,
        [one] => Some(one.clone()),
        _ => Some(glib::Variant::tuple_from_iter(args)),
    };
    (format!("app.{}", deed.action), target)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The targets have the types the actions were registered with.
    #[test]
    fn a_deed_has_the_target_its_action_takes() {
        let deed = |args: Vec<Arg>| Deed { action: "x", args };
        assert_eq!(action(&deed(vec![])), ("app.x".into(), None));
        assert_eq!(action(&deed(vec!["a".into()])).1, Some("a".to_variant()));
        assert_eq!(
            action(&deed(vec!["a".into(), "b".into(), true.into()])).1,
            Some(("a", "b", true).to_variant())
        );
    }
}
