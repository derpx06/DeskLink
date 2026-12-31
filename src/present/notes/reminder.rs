//! A note's reminder as a real object (what, when, repeat, lead times, place)
//! and the arithmetic of when it fires. Stored in `notes_local` (this
//! computer only). No widgets: every rule here is a unit test.
//!
//! A reminder has an *event* time (`at`, the first one) that repeats by a
//! rule. It fires at the event time minus each of its lead minutes (a
//! meeting: "10 min before", then "at the time"), and again at a snooze
//! time. `notified` is the last fire time already told, so a reminder missed
//! while the app was closed fires once at the next start, not once per
//! missed time, and a repeat that is told is not told again.
//!
//! Times of day are kept across clock changes: a daily 09:00 is 09:00 on the
//! day the clocks go forward, and a monthly one from the 31st is the 28th in
//! February and the 31st again in March (every occurrence is counted from the
//! first, not from the one before).

use gtk::glib::{DateTime, TimeZone};
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Kind {
    #[default]
    Reminder,
    Meeting,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Repeat {
    #[default]
    Never,
    Daily,
    Weekly,
    Monthly,
    Weekdays,
}

impl Repeat {
    pub(crate) const ALL: [Repeat; 5] = [
        Repeat::Never,
        Repeat::Daily,
        Repeat::Weekly,
        Repeat::Monthly,
        Repeat::Weekdays,
    ];

    pub(crate) fn words(self) -> &'static str {
        match self {
            Self::Never => "Never",
            Self::Daily => "Daily",
            Self::Weekly => "Weekly",
            Self::Monthly => "Monthly",
            Self::Weekdays => "Weekdays",
        }
    }
}

/// The lead times a meeting offers, in minutes before it.
pub(crate) const LEADS: [u32; 7] = [0, 5, 10, 15, 30, 60, 1440];
/// The lengths a meeting offers, in minutes (0: no end).
pub(crate) const LENGTHS: [u32; 6] = [0, 15, 30, 45, 60, 90];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Reminder {
    pub(crate) kind: Kind,
    /// What it is about; empty means the note's title.
    pub(crate) text: String,
    /// The first event time, unix seconds.
    pub(crate) at: i64,
    pub(crate) repeat: Repeat,
    /// Minutes before the event to tell (empty: at the time); at most two.
    pub(crate) lead: Vec<u32>,
    /// A meeting's length in minutes.
    pub(crate) minutes: Option<u32>,
    /// A meeting's place or link.
    pub(crate) place: String,
    /// The last fire time already told (0: none).
    pub(crate) notified: i64,
    /// An extra fire time, from Snooze.
    pub(crate) snooze: Option<i64>,
}

impl Reminder {
    pub(crate) fn new(at: i64) -> Self {
        Self {
            kind: Kind::Reminder,
            text: String::new(),
            at,
            repeat: Repeat::Never,
            lead: Vec::new(),
            minutes: None,
            place: String::new(),
            notified: 0,
            snooze: None,
        }
    }

    fn leads(&self) -> Vec<u32> {
        if self.lead.is_empty() {
            vec![0]
        } else {
            self.lead.clone()
        }
    }

    /// What of `old` stays when this replaces it at `now`: an unchanged time
    /// stays told and snoozed. A new time of a repeating one counts from now:
    /// its start may be in the past, and those times were never missed.
    pub(crate) fn keep_told(&mut self, old: Option<&Self>, now: i64) {
        match old
            .filter(|old| old.at == self.at && old.lead == self.lead && old.repeat == self.repeat)
        {
            Some(old) => (self.notified, self.snooze) = (old.notified, old.snooze),
            None if self.repeat != Repeat::Never => self.notified = now,
            None => {}
        }
    }
}

// ── The file format: the old `{"at":..,"fired":..}` still reads ───────────

#[derive(Serialize, Deserialize)]
struct Raw {
    at: i64,
    /// The old form's "the notification went out".
    #[serde(default, skip_serializing)]
    fired: bool,
    #[serde(default)]
    kind: Kind,
    #[serde(default)]
    text: String,
    #[serde(default)]
    repeat: Repeat,
    #[serde(default)]
    lead: Vec<u32>,
    #[serde(default)]
    minutes: Option<u32>,
    #[serde(default)]
    place: String,
    #[serde(default)]
    notified: i64,
    #[serde(default)]
    snooze: Option<i64>,
}

impl From<Raw> for Reminder {
    fn from(raw: Raw) -> Self {
        Self {
            kind: raw.kind,
            text: raw.text,
            at: raw.at,
            repeat: raw.repeat,
            lead: raw.lead.into_iter().take(2).collect(),
            minutes: raw.minutes,
            place: raw.place,
            // A reminder the old form had told is told at its own time.
            notified: if raw.fired {
                raw.at.max(raw.notified)
            } else {
                raw.notified
            },
            snooze: raw.snooze,
        }
    }
}

impl From<&Reminder> for Raw {
    fn from(r: &Reminder) -> Self {
        Self {
            at: r.at,
            fired: false,
            kind: r.kind,
            text: r.text.clone(),
            repeat: r.repeat,
            lead: r.lead.clone(),
            minutes: r.minutes,
            place: r.place.clone(),
            notified: r.notified,
            snooze: r.snooze,
        }
    }
}

impl Serialize for Reminder {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        Raw::from(self).serialize(s)
    }
}

impl<'de> Deserialize<'de> for Reminder {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Raw::deserialize(d).map(Reminder::from)
    }
}

// ── When it happens ───────────────────────────────────────────────────────

fn local(at: i64, tz: &TimeZone) -> Option<DateTime> {
    DateTime::from_unix_utc(at).ok()?.to_timezone(tz).ok()
}

/// Occurrence number `n` (0 is `base`), counted from `base`.
fn occurrence(base: &DateTime, repeat: Repeat, n: i32) -> Option<i64> {
    let moved = match repeat {
        Repeat::Never => base.clone(),
        Repeat::Daily | Repeat::Weekdays => base.add_days(n).ok()?,
        Repeat::Weekly => base.add_days(n.checked_mul(7)?).ok()?,
        Repeat::Monthly => base.add_months(n).ok()?,
    };
    Some(moved.to_unix())
}

/// The first event time at or after `t` (a one-off one: always `at`).
pub(crate) fn event_at_or_after(r: &Reminder, tz: &TimeZone, t: i64) -> i64 {
    let Some(base) = local(r.at, tz) else {
        return r.at;
    };
    if r.repeat == Repeat::Never || t <= r.at {
        return r.at;
    }
    let days = (t - r.at) / 86_400;
    let first = match r.repeat {
        Repeat::Daily | Repeat::Weekdays => days - 1,
        Repeat::Weekly => days / 7 - 1,
        _ => (t - r.at) / (32 * 86_400) - 1,
    }
    .clamp(0, 100_000) as i32;
    for n in first..first + 100_000 {
        let Some(at) = occurrence(&base, r.repeat, n) else {
            return r.at;
        };
        let weekend =
            r.repeat == Repeat::Weekdays && local(at, tz).is_some_and(|d| d.day_of_week() >= 6);
        if at >= t && !weekend {
            return at;
        }
    }
    r.at
}

/// The first time it fires after `after`, or `None` when it is finished.
pub(crate) fn next_fire(r: &Reminder, tz: &TimeZone, after: i64) -> Option<i64> {
    let mut best: Option<i64> = r.snooze.filter(|s| *s > after);
    for lead in r.leads() {
        let early = i64::from(lead) * 60;
        let event = if r.repeat == Repeat::Never {
            r.at
        } else {
            event_at_or_after(r, tz, after + early + 1)
        };
        let fire = event - early;
        if fire > after {
            best = Some(best.map_or(fire, |b| b.min(fire)));
        }
    }
    best
}

/// Whether it is due at `now`: the latest fire time not yet told that has
/// come (missed ones count as one), or `None`.
pub(crate) fn due(r: &Reminder, tz: &TimeZone, now: i64) -> Option<i64> {
    let mut found = None;
    let mut after = r.notified;
    for _ in 0..400 {
        match next_fire(r, tz, after) {
            Some(fire) if fire <= now => {
                found = Some(fire);
                after = fire;
            }
            _ => break,
        }
    }
    found
}

/// Records that the fire time `fire` was told.
pub(crate) fn mark_told(r: &mut Reminder, fire: i64) {
    r.notified = r.notified.max(fire);
    if r.snooze.is_some_and(|s| s <= fire) {
        r.snooze = None;
    }
}

/// The event's end: a meeting with a length ends then, anything else at `at`.
fn event_end(r: &Reminder, event: i64) -> i64 {
    event + i64::from(r.minutes.unwrap_or(0)) * 60
}

/// A one-off whose time has gone with nothing left to fire.
pub(crate) fn overdue(r: &Reminder, now: i64) -> bool {
    r.repeat == Repeat::Never && event_end(r, r.at) < now && r.snooze.is_none_or(|s| s <= now)
}

/// The event time to show: the next one, or the one that was missed.
pub(crate) fn shown_event(r: &Reminder, tz: &TimeZone, now: i64) -> i64 {
    if r.repeat == Repeat::Never {
        r.at
    } else {
        event_at_or_after(r, tz, now)
    }
}

/// Snooze: it fires again `minutes` from `now`.
pub(crate) fn snooze(r: &mut Reminder, now: i64, minutes: u32) {
    r.snooze = Some(now + i64::from(minutes) * 60);
}

/// 09:00 tomorrow, local.
pub(crate) fn tomorrow_morning(now: i64, tz: &TimeZone) -> Option<i64> {
    let day = local(now, tz)?.add_days(1).ok()?;
    Some(
        DateTime::new(tz, day.year(), day.month(), day.day_of_month(), 9, 0, 0.0)
            .ok()?
            .to_unix(),
    )
}

/// Why `r` cannot be saved at `now`, in words, or `None`. The time may be
/// up to a minute ago ("now"); a meeting's first reminder is the one that
/// counts (it is the earliest).
pub(crate) fn problem(r: &Reminder, now: i64) -> Option<&'static str> {
    let first = r.at - r.leads().into_iter().max().map_or(0, |m| i64::from(m) * 60);
    if r.at < now - 60 && r.repeat == Repeat::Never {
        return Some("That time has passed. Pick a time from now on.");
    }
    if first < now - 60 && r.repeat == Repeat::Never && r.at >= now - 60 {
        return Some("The reminder time before the meeting has passed. Pick a shorter lead.");
    }
    if r.kind == Kind::Meeting && r.lead.len() == 2 && r.lead[0] == r.lead[1] {
        return Some("The two reminders are the same. Pick two different times.");
    }
    None
}

// ── Words ─────────────────────────────────────────────────────────────────

pub(crate) fn lead_words(minutes: u32) -> String {
    match minutes {
        0 => "at the time".to_string(),
        60 => "1 hour before".to_string(),
        1440 => "1 day before".to_string(),
        m if m % 60 == 0 => format!("{} hours before", m / 60),
        m => format!("{m} min before"),
    }
}

/// "Today", "Tomorrow" or "Fri 20 Nov", and "17:00".
pub(crate) fn day_and_time(at: i64, now: i64, tz: &TimeZone, clock12: bool) -> String {
    let (Some(when), Some(today)) = (local(at, tz), local(now, tz)) else {
        return String::new();
    };
    let day = if when.ymd() == today.ymd() {
        "Today".to_string()
    } else if today.add_days(1).is_ok_and(|t| t.ymd() == when.ymd()) {
        "Tomorrow".to_string()
    } else {
        when.format("%a %-d %b")
            .map(|s| s.to_string())
            .unwrap_or_default()
    };
    let time = when
        .format(if clock12 { "%-I:%M %p" } else { "%H:%M" })
        .map(|s| s.to_string())
        .unwrap_or_default();
    format!("{day} {time}")
}

/// The chip: "Remind · Fri 17:00", "Meeting · Fri 17:00 · reminder 10 min
/// before", "Overdue · Fri 17:00", with "· daily" for a repeat.
pub(crate) fn chip_words(r: &Reminder, now: i64, tz: &TimeZone, clock12: bool) -> String {
    let when = day_and_time(shown_event(r, tz, now), now, tz, clock12);
    let mut out = if overdue(r, now) {
        format!("Overdue \u{b7} {when}")
    } else if r.kind == Kind::Meeting {
        format!("Meeting \u{b7} {when}")
    } else {
        format!("Remind \u{b7} {when}")
    };
    if r.kind == Kind::Meeting {
        let leads: Vec<String> = r
            .lead
            .iter()
            .filter(|m| **m > 0)
            .map(|m| lead_words(*m))
            .collect();
        if !leads.is_empty() {
            out.push_str(&format!(" \u{b7} reminder {}", leads.join(", ")));
        }
    }
    if r.repeat != Repeat::Never {
        out.push_str(&format!(" \u{b7} {}", r.repeat.words().to_lowercase()));
    }
    out
}

/// The notification: (title, body). The title is what it is about; a meeting's
/// body says when and where.
pub(crate) fn notification(
    r: &Reminder,
    note_title: &str,
    now: i64,
    tz: &TimeZone,
    clock12: bool,
    note_words: &str,
) -> (String, String) {
    let title = if r.text.trim().is_empty() {
        note_title
    } else {
        r.text.trim()
    };
    let body = if r.kind == Kind::Meeting {
        let at = shown_event(r, tz, now);
        let time = local(at, tz)
            .and_then(|d| d.format(if clock12 { "%-I:%M %p" } else { "%H:%M" }).ok())
            .map(|s| s.to_string())
            .unwrap_or_default();
        if r.place.trim().is_empty() {
            format!("Meeting at {time}")
        } else {
            format!("Meeting at {time} \u{b7} {}", r.place.trim())
        }
    } else if note_words.is_empty() {
        "Reminder".to_string()
    } else {
        note_words.to_string()
    };
    (title.to_string(), body)
}

/// Where a reminder is listed: Overdue, Today, Tomorrow, Later.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Group {
    Overdue,
    Today,
    Tomorrow,
    Later,
}

impl Group {
    pub(crate) fn words(self) -> &'static str {
        match self {
            Self::Overdue => "Overdue",
            Self::Today => "Today",
            Self::Tomorrow => "Tomorrow",
            Self::Later => "Later",
        }
    }
}

pub(crate) fn group_of(r: &Reminder, now: i64, tz: &TimeZone) -> Group {
    if overdue(r, now) {
        return Group::Overdue;
    }
    let event = shown_event(r, tz, now);
    let (Some(when), Some(today)) = (local(event, tz), local(now, tz)) else {
        return Group::Later;
    };
    if when.ymd() == today.ymd() {
        Group::Today
    } else if today.add_days(1).is_ok_and(|t| t.ymd() == when.ymd()) {
        Group::Tomorrow
    } else {
        Group::Later
    }
}

/// 24-hour `hour` as (1..=12, pm).
pub(crate) fn to_12h(hour: u32) -> (u32, bool) {
    (if hour % 12 == 0 { 12 } else { hour % 12 }, hour >= 12)
}

/// (1..=12, pm) as a 24-hour hour.
pub(crate) fn from_12h(hour: u32, pm: bool) -> u32 {
    hour % 12 + if pm { 12 } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[allow(deprecated)]
    fn berlin() -> TimeZone {
        // Windows has names of its own for the zones.
        TimeZone::new(Some(if cfg!(windows) {
            "W. Europe Standard Time"
        } else {
            "Europe/Berlin"
        }))
    }

    fn utc() -> TimeZone {
        TimeZone::utc()
    }

    /// Unix seconds of a local wall-clock time.
    fn at(tz: &TimeZone, y: i32, m: i32, d: i32, h: i32, min: i32) -> i64 {
        DateTime::new(tz, y, m, d, h, min, 0.0).unwrap().to_unix()
    }

    fn rem(base: i64, repeat: Repeat) -> Reminder {
        Reminder {
            repeat,
            ..Reminder::new(base)
        }
    }

    /// A one-off fires at its time, once; a meeting at each lead time.
    #[test]
    fn one_offs_and_lead_times() {
        let tz = utc();
        let t = at(&tz, 2026, 11, 20, 17, 0);
        let r = Reminder::new(t);
        assert_eq!(next_fire(&r, &tz, 0), Some(t));
        assert_eq!(next_fire(&r, &tz, t), None);
        let meeting = Reminder {
            kind: Kind::Meeting,
            lead: vec![10, 60],
            ..Reminder::new(t)
        };
        assert_eq!(next_fire(&meeting, &tz, 0), Some(t - 3600));
        assert_eq!(next_fire(&meeting, &tz, t - 3600), Some(t - 600));
        assert_eq!(next_fire(&meeting, &tz, t - 600), None);
        assert_eq!(due(&meeting, &tz, t - 3601), None);
        assert_eq!(due(&meeting, &tz, t - 3600), Some(t - 3600));
    }

    /// Told once: after it is marked, nothing is due; missed times are one.
    #[test]
    fn a_new_time_on_a_repeating_reminder_does_not_ring_for_the_past() {
        let tz = utc();
        let (nine, three) = (at(&tz, 2026, 11, 20, 9, 0), at(&tz, 2026, 11, 20, 15, 0));
        let mut daily = rem(nine, Repeat::Daily);
        daily.keep_told(None, three);
        assert_eq!(due(&daily, &tz, three + 60), None, "today's is not missed");
        let tomorrow = at(&tz, 2026, 11, 21, 9, 0);
        assert_eq!(due(&daily, &tz, tomorrow), Some(tomorrow));
        // The same time saved again keeps what was told and the snooze.
        daily.snooze = Some(three + 600);
        let mut again = rem(nine, Repeat::Daily);
        again.keep_told(Some(&daily), three + 60);
        assert_eq!((again.notified, again.snooze), (three, Some(three + 600)));
        // A one-off in the past is refused elsewhere, never marked told.
        let mut once = rem(nine, Repeat::Never);
        once.keep_told(None, three);
        assert_eq!(once.notified, 0);
    }

    #[test]
    fn missed_reminders_fire_once() {
        let tz = utc();
        let t = at(&tz, 2026, 11, 20, 17, 0);
        let mut meeting = Reminder {
            kind: Kind::Meeting,
            lead: vec![10, 60],
            ..Reminder::new(t)
        };
        // The app was closed past both lead times and the meeting itself.
        let fire = due(&meeting, &tz, t + 5000).expect("due");
        assert_eq!(fire, t - 600, "the latest of the missed fire times, once");
        mark_told(&mut meeting, fire);
        assert_eq!(due(&meeting, &tz, t + 9000), None);
        // A daily one missed for three days is one notification.
        let mut daily = rem(t, Repeat::Daily);
        let fire = due(&daily, &tz, t + 3 * 86_400 + 5).expect("due");
        assert_eq!(fire, t + 3 * 86_400);
        mark_told(&mut daily, fire);
        assert_eq!(due(&daily, &tz, t + 3 * 86_400 + 5), None);
        assert_eq!(next_fire(&daily, &tz, daily.notified), Some(t + 4 * 86_400));
    }

    /// Old files: `fired` true means told at its own time, false means not.
    #[test]
    fn the_old_file_format_reads() {
        let told: Reminder = serde_json::from_str(r#"{"at":100,"fired":true}"#).unwrap();
        assert_eq!(
            (told.at, told.notified, told.kind),
            (100, 100, Kind::Reminder)
        );
        assert_eq!(due(&told, &utc(), 500), None);
        let waiting: Reminder = serde_json::from_str(r#"{"at":100}"#).unwrap();
        assert_eq!(due(&waiting, &utc(), 500), Some(100));
        let json = serde_json::to_string(&Reminder::new(7)).unwrap();
        assert_eq!(
            json,
            r#"{"at":7,"kind":"reminder","text":"","repeat":"never","lead":[],"minutes":null,"place":"","notified":0,"snooze":null}"#
        );
        let back: Reminder = serde_json::from_str(&json).unwrap();
        assert_eq!(back, Reminder::new(7));
    }

    /// Daily and weekly keep the wall-clock time across the clocks going
    /// forward (Berlin, 29 March 2026) and back (25 October).
    #[test]
    fn repeats_keep_the_time_of_day_across_dst() {
        let tz = berlin();
        let base = at(&tz, 2026, 3, 28, 9, 0);
        let daily = rem(base, Repeat::Daily);
        let next = event_at_or_after(&daily, &tz, base + 1);
        assert_eq!(next, at(&tz, 2026, 3, 29, 9, 0));
        assert_eq!(next - base, 23 * 3600, "the short day");
        let after = event_at_or_after(&daily, &tz, next + 1);
        assert_eq!(after, at(&tz, 2026, 3, 30, 9, 0));
        let autumn = rem(at(&tz, 2026, 10, 24, 9, 0), Repeat::Daily);
        let next = event_at_or_after(&autumn, &tz, autumn.at + 1);
        assert_eq!(next - autumn.at, 25 * 3600, "the long day");
        let weekly = rem(at(&tz, 2026, 3, 27, 18, 30), Repeat::Weekly);
        assert_eq!(
            event_at_or_after(&weekly, &tz, weekly.at + 1),
            at(&tz, 2026, 4, 3, 18, 30)
        );
    }

    /// Monthly from the 31st: the last day of short months, the 31st again
    /// after them; a leap February has a 29th.
    #[test]
    fn monthly_repeats_clamp_to_the_month_end_and_come_back() {
        let tz = utc();
        let r = rem(at(&tz, 2027, 1, 31, 8, 0), Repeat::Monthly);
        let nth = |n: i64| event_at_or_after(&r, &tz, r.at + n * 20 * 86_400 + 1);
        // Walk the occurrences one by one.
        let mut t = r.at;
        let mut got = Vec::new();
        for _ in 0..5 {
            t = event_at_or_after(&r, &tz, t + 1);
            got.push(t);
        }
        assert_eq!(
            got,
            [
                at(&tz, 2027, 2, 28, 8, 0),
                at(&tz, 2027, 3, 31, 8, 0),
                at(&tz, 2027, 4, 30, 8, 0),
                at(&tz, 2027, 5, 31, 8, 0),
                at(&tz, 2027, 6, 30, 8, 0),
            ]
        );
        let _ = nth;
        let leap = rem(at(&tz, 2028, 1, 31, 8, 0), Repeat::Monthly);
        assert_eq!(
            event_at_or_after(&leap, &tz, leap.at + 1),
            at(&tz, 2028, 2, 29, 8, 0)
        );
        // A long gap lands on the right month without walking all of them.
        assert_eq!(
            event_at_or_after(&r, &tz, at(&tz, 2030, 6, 1, 0, 0)),
            at(&tz, 2030, 6, 30, 8, 0)
        );
    }

    /// Weekdays skip Saturday and Sunday.
    #[test]
    fn weekdays_skip_the_weekend() {
        let tz = utc();
        // Friday 20 November 2026.
        let r = rem(at(&tz, 2026, 11, 20, 9, 0), Repeat::Weekdays);
        assert_eq!(
            event_at_or_after(&r, &tz, r.at + 1),
            at(&tz, 2026, 11, 23, 9, 0),
            "Friday's next is Monday"
        );
        assert_eq!(
            event_at_or_after(&r, &tz, at(&tz, 2026, 11, 21, 12, 0)),
            at(&tz, 2026, 11, 23, 9, 0)
        );
        assert_eq!(event_at_or_after(&r, &tz, r.at), r.at, "the first counts");
    }

    /// A repeat with a lead fires before the event of each day; a snooze
    /// is one more fire time, and clears when it is told.
    #[test]
    fn snooze_adds_one_fire_time() {
        let tz = utc();
        let t = at(&tz, 2026, 11, 20, 17, 0);
        let mut r = Reminder {
            kind: Kind::Meeting,
            lead: vec![15],
            repeat: Repeat::Daily,
            ..Reminder::new(t)
        };
        assert_eq!(next_fire(&r, &tz, t - 901), Some(t - 900));
        assert_eq!(next_fire(&r, &tz, t - 900), Some(t + 86_400 - 900));
        let fire = due(&r, &tz, t - 900).unwrap();
        mark_told(&mut r, fire);
        snooze(&mut r, t - 800, 5);
        assert_eq!(r.snooze, Some(t - 500));
        assert_eq!(due(&r, &tz, t - 501), None);
        assert_eq!(due(&r, &tz, t - 500), Some(t - 500));
        mark_told(&mut r, t - 500);
        assert_eq!(r.snooze, None);
        assert_eq!(due(&r, &tz, t - 400), None);
        assert_eq!(tomorrow_morning(t, &tz), Some(at(&tz, 2026, 11, 21, 9, 0)));
    }

    #[test]
    fn overdue_and_groups() {
        let tz = utc();
        let now = at(&tz, 2026, 11, 20, 12, 0);
        let past = Reminder::new(now - 7200);
        assert!(overdue(&past, now));
        assert_eq!(group_of(&past, now, &tz), Group::Overdue);
        let mut snoozed = past.clone();
        snooze(&mut snoozed, now, 5);
        assert!(!overdue(&snoozed, now));
        // A meeting is on until it ends.
        let meeting = Reminder {
            kind: Kind::Meeting,
            minutes: Some(60),
            ..Reminder::new(now - 1800)
        };
        assert!(!overdue(&meeting, now));
        assert!(overdue(&meeting, now + 1801));
        // A repeat is never overdue; it is listed at its next time.
        let daily = rem(now - 5 * 86_400, Repeat::Daily);
        assert!(!overdue(&daily, now));
        assert_eq!(group_of(&daily, now, &tz), Group::Today);
        let at_group = |t| group_of(&Reminder::new(t), now, &tz);
        assert_eq!(at_group(now + 3600), Group::Today);
        assert_eq!(at_group(at(&tz, 2026, 11, 21, 8, 0)), Group::Tomorrow);
        assert_eq!(at_group(at(&tz, 2026, 11, 22, 8, 0)), Group::Later);
        assert!(Group::Overdue < Group::Today && Group::Tomorrow < Group::Later);
    }

    #[test]
    fn the_words() {
        let tz = utc();
        let now = at(&tz, 2026, 11, 18, 12, 0);
        let fri = at(&tz, 2026, 11, 20, 17, 0);
        let meeting = Reminder {
            kind: Kind::Meeting,
            lead: vec![10],
            place: " Room 4 ".into(),
            ..Reminder::new(fri)
        };
        assert_eq!(
            chip_words(&meeting, now, &tz, false),
            "Meeting \u{b7} Fri 20 Nov 17:00 \u{b7} reminder 10 min before"
        );
        assert_eq!(
            chip_words(&Reminder::new(now + 3600), now, &tz, false),
            "Remind \u{b7} Today 13:00"
        );
        assert_eq!(
            chip_words(&rem(now + 86_400, Repeat::Daily), now, &tz, true),
            "Remind \u{b7} Tomorrow 12:00 PM \u{b7} daily"
        );
        assert_eq!(
            chip_words(&Reminder::new(now - 3600), now, &tz, false),
            "Overdue \u{b7} Today 11:00"
        );
        assert_eq!(
            notification(&meeting, "Sprint", now, &tz, false, "words"),
            (
                "Sprint".to_string(),
                "Meeting at 17:00 \u{b7} Room 4".to_string()
            )
        );
        let named = Reminder {
            text: "Call the bank".into(),
            ..Reminder::new(fri)
        };
        assert_eq!(
            notification(&named, "Sprint", now, &tz, false, ""),
            ("Call the bank".to_string(), "Reminder".to_string())
        );
        assert_eq!(
            [0, 5, 60, 120, 1440].map(lead_words),
            [
                "at the time",
                "5 min before",
                "1 hour before",
                "2 hours before",
                "1 day before"
            ]
        );
    }

    #[test]
    fn validation_says_why() {
        let now = 1_000_000;
        assert_eq!(problem(&Reminder::new(now + 60), now), None);
        assert_eq!(problem(&Reminder::new(now - 30), now), None, "now is fine");
        assert!(problem(&Reminder::new(now - 120), now)
            .unwrap()
            .contains("passed"));
        let meeting = Reminder {
            kind: Kind::Meeting,
            lead: vec![60],
            ..Reminder::new(now + 600)
        };
        assert!(problem(&meeting, now)
            .unwrap()
            .contains("before the meeting"));
        let twice = Reminder {
            kind: Kind::Meeting,
            lead: vec![5, 5],
            ..Reminder::new(now + 3600)
        };
        assert!(problem(&twice, now).unwrap().contains("same"));
        // A repeat may start in the past: it rolls to its next time.
        assert_eq!(problem(&rem(now - 9999, Repeat::Daily), now), None);
    }

    #[test]
    fn twelve_hour_clock() {
        assert_eq!(
            [0, 1, 11, 12, 13, 23].map(to_12h),
            [
                (12, false),
                (1, false),
                (11, false),
                (12, true),
                (1, true),
                (11, true)
            ]
        );
        for hour in 0..24 {
            let (h, pm) = to_12h(hour);
            assert_eq!(from_12h(h, pm), hour);
        }
    }
}
