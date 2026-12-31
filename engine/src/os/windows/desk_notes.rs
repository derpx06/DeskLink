//! The notifications other Windows apps post, through the notification listener Windows offers. It needs the person's
//! yes (Settings > Privacy & security > Notifications) and an installed DeskLink (a package identity).

use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;

use windows::UI::Notifications::Management::{
    UserNotificationListener as Listener, UserNotificationListenerAccessStatus as Access,
};
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds, UserNotification};

use crate::device_links::desk_notifications::{
    added, is_ours, now_ms, removed, DeskNote, MAX_TEXT, MAX_TITLE,
};

/// Looked at this often: Windows' own "changed" event does not reach desktop apps.
const LOOK_EVERY: Duration = Duration::from_secs(2);

/// Windows' number for the notification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Origin(u32);

impl Origin {
    pub(crate) fn same_as(&self, other: &Self) -> bool {
        self == other
    }

    #[cfg(test)]
    pub(crate) fn for_test() -> Self {
        Self(1)
    }
}

/// What Windows said: 0 not asked yet, 1 yes, 2 the person said no, 3 it cannot be asked (not installed).
static ANSWER: AtomicU8 = AtomicU8::new(0);

pub(crate) fn unavailable() -> Option<&'static str> {
    match ANSWER.load(Ordering::Relaxed) {
        2 => Some("Windows keeps notifications from DeskLink. Turn it on in Settings > Privacy & security > Notifications"),
        3 => Some("Windows shares notifications only with an installed DeskLink. Install it instead of running it from a folder"),
        _ => None,
    }
}

pub(crate) fn start() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        let _ = std::thread::Builder::new()
            .name("desklink-notes".into())
            .spawn(|| {
                let mut known = None;
                loop {
                    match look(&mut known) {
                        Ok(()) => ANSWER.store(1, Ordering::Relaxed),
                        Err(answer) => ANSWER.store(answer, Ordering::Relaxed),
                    }
                    std::thread::sleep(LOOK_EVERY);
                }
            });
    });
}

/// One look: what is new is told, and what has gone.
fn look(known: &mut Option<HashMap<u32, i64>>) -> Result<(), u8> {
    let listener = Listener::Current().map_err(|_| 3u8)?;
    let access = match listener.GetAccessStatus().map_err(|_| 3u8)? {
        Access::Unspecified => listener
            .RequestAccessAsync()
            .and_then(|asked| asked.join())
            .unwrap_or(Access::Unspecified),
        decided => decided,
    };
    if access != Access::Allowed {
        return Err(2);
    }
    let Ok(now) = listener
        .GetNotificationsAsync(NotificationKinds::Toast)
        .and_then(|asked| asked.join())
    else {
        return Ok(()); // A busy moment is not "none": the last list stands.
    };
    let before = known.as_ref();
    let mut seen = HashMap::new();
    for index in 0..now.Size().unwrap_or(0) {
        let Ok(note) = now.GetAt(index) else { continue };
        let (Ok(id), Ok(at)) = (note.Id(), note.CreationTime()) else {
            continue;
        };
        seen.insert(id, at.UniversalTime);
        // Those already there at the first list Windows gives are not news.
        if before.is_some_and(|before| before.get(&id) != Some(&at.UniversalTime)) {
            added(read(id, &note));
        }
    }
    let gone: Vec<u32> = before
        .into_iter()
        .flat_map(HashMap::keys)
        .filter(|id| !seen.contains_key(id))
        .copied()
        .collect();
    if !gone.is_empty() {
        removed(|origin| gone.contains(&origin.0));
    }
    *known = Some(seen);
    Ok(())
}

fn read(id: u32, note: &UserNotification) -> Option<DeskNote> {
    let app = note.AppInfo().ok()?;
    let app_key = app.AppUserModelId().ok()?.to_string();
    let app_name = app
        .DisplayInfo()
        .and_then(|info| info.DisplayName())
        .map_or_else(|_| app_key.clone(), |n| n.to_string());
    if is_ours(&app_key, &app_name) {
        return None;
    }
    let texts = note
        .Notification()
        .and_then(|toast| {
            toast
                .Visual()?
                .GetBinding(&KnownNotificationBindings::ToastGeneric()?)?
                .GetTextElements()
        })
        .ok()?;
    let mut lines = (0..texts.Size().unwrap_or(0))
        .filter_map(|index| Some(texts.GetAt(index).ok()?.Text().ok()?.to_string()))
        .filter(|line| !line.trim().is_empty());
    // Plain text already: nothing in it is markup.
    let cut = |text: &str, max| text.trim().chars().take(max).collect::<String>();
    let title = cut(&lines.next()?, MAX_TITLE);
    let text = cut(&lines.collect::<Vec<_>>().join("\n"), MAX_TEXT);
    Some(DeskNote {
        id: String::new(),
        app_key,
        app_name,
        title,
        text,
        time: now_ms(),
        origin: Origin(id),
    })
}

pub(crate) fn close(origin: &Origin) {
    if let Err(error) =
        Listener::Current().and_then(|listener| listener.RemoveNotification(origin.0))
    {
        debug_log!("[Notifications] Could not close it here: {error}");
    }
}
