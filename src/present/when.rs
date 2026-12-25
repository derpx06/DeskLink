//! When something was, in words.

use gtk::glib;

/// "Today", "Yesterday", a weekday within the week, else the date.
pub(crate) fn day_label(now: &glib::DateTime, when: &glib::DateTime) -> String {
    let midnight = |time: &glib::DateTime| {
        let (year, month, day) = time.ymd();
        glib::DateTime::from_local(year, month, day, 0, 0, 0.0).ok()
    };
    let days = match (midnight(now), midnight(when)) {
        // Rounded, so a day with a daylight-saving change still counts as one.
        (Some(today), Some(then)) => (today.difference(&then).as_seconds() + 43_200) / 86_400,
        _ => i64::MAX,
    };
    let format = match days {
        0 => return "Today".to_string(),
        1 => return "Yesterday".to_string(),
        2..=6 => "%A",
        _ => "%e %B",
    };
    when.format(format)
        .map(|text| text.trim().to_string())
        .unwrap_or_default()
}

/// "Just now", "12 min ago" and "3 h ago" for the last few hours, else the
/// clock time.
pub(crate) fn time_label(now: &glib::DateTime, when: &glib::DateTime) -> String {
    let seconds = now.difference(when).as_seconds();
    match seconds {
        ..60 => "Just now".to_string(),
        60..3600 => format!("{} min ago", seconds / 60),
        3600..14400 => format!("{} h ago", seconds / 3600),
        _ => when
            .format("%H:%M")
            .map(|text| text.to_string())
            .unwrap_or_default(),
    }
}

/// When a file came or went, for a row of the list: "12 min ago" for the
/// last hours, else the clock time today, or the day and the time ("Yesterday
/// 18:32", "Friday 09:10", "1 October 14:05").
pub(crate) fn when_words(now: &glib::DateTime, when: &glib::DateTime) -> String {
    let near = time_label(now, when);
    if now.difference(when).as_seconds() < 4 * 3600 {
        return near;
    }
    let day = day_label(now, when);
    if day == "Today" {
        near
    } else {
        format!("{day} {near}")
    }
}

/// [`when_words`] for a card, which has no room for a clock time past today:
/// "12 min ago", "Yesterday", "Friday".
pub(crate) fn when_short(now: &glib::DateTime, when: &glib::DateTime) -> String {
    if now.difference(when).as_seconds() < 4 * 3600 {
        return time_label(now, when);
    }
    match day_label(now, when) {
        day if day == "Today" => time_label(now, when),
        day => day,
    }
}

/// `unix` seconds as [`when_words`] says it now.
pub(crate) fn since(unix: u64) -> String {
    glib::DateTime::from_unix_local(unix as i64)
        .ok()
        .zip(glib::DateTime::now_local().ok())
        .map(|(when, now)| when_words(&now, &when))
        .unwrap_or_default()
}
