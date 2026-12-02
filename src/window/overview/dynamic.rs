//! What the hero's drawing and words are made of, as pure functions of the
//! device's data: the battery's colour step, the link bars, the status line,
//! the battery line, how big the drawing is, and how the hero reflows.
//!
//! Sibling edges: `hero`, `preview`.

/// The battery fill's colour step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BatteryStep {
    /// 40 % and up: the success colour.
    Good,
    /// 15 to 39 %: the warning colour.
    Low,
    /// Under 15 %: the error colour.
    Critical,
}

/// The step of a charge level in percent.
pub(super) fn battery_step(percent: i64) -> BatteryStep {
    match percent {
        40.. => BatteryStep::Good,
        15..=39 => BatteryStep::Low,
        _ => BatteryStep::Critical,
    }
}

/// How many of the three link bars are lit: none when it is not online; the
/// local network by its round trip (under 30 ms three, under 100 two, else
/// one; unknown counts as two); a relay is one bar fewer than the same
/// round trip would give on the LAN, never under one.
pub(super) fn link_bars(online: bool, relay: bool, rtt_ms: Option<i64>) -> usize {
    if !online {
        return 0;
    }
    let by_rtt = match rtt_ms {
        Some(ms) if ms < 30 => 3,
        Some(ms) if ms < 100 => 2,
        Some(_) => 1,
        None => 2,
    };
    if relay {
        (by_rtt - 1).max(1)
    } else {
        by_rtt
    }
}

/// How the link is described in the status line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Reach {
    Wifi,
    Relay,
    Connecting,
    Away,
}

/// The small-caps status line (upper case here, as it is shown):
/// "CONNECTED · OVER WI-FI · 9 MS", "CONNECTED · VIA RELAY",
/// "CONNECTING…", "CAN'T REACH · LAST SEEN 21:55".
pub(super) fn status_line(reach: Reach, rtt_ms: Option<i64>, last_seen: Option<&str>) -> String {
    match reach {
        Reach::Wifi => match rtt_ms {
            Some(ms) => format!("CONNECTED · OVER WI-FI · {ms} MS"),
            None => "CONNECTED · OVER WI-FI".to_string(),
        },
        Reach::Relay => "CONNECTED · VIA RELAY".to_string(),
        Reach::Connecting => "CONNECTING…".to_string(),
        Reach::Away => match last_seen {
            Some(seen) => format!("CAN'T REACH · LAST SEEN {}", seen.to_uppercase()),
            None => "CAN'T REACH".to_string(),
        },
    }
}

/// "48% · charging, full in 40 min", "48% · on battery",
/// "97% · fully charged" (a charger at 95 % and over, or a full report).
pub(super) fn battery_line(percent: i64, charging: bool, full_in_min: Option<i64>) -> String {
    if charging && percent >= 100 {
        return format!("{percent}% · fully charged");
    }
    if charging {
        return match full_in_min {
            Some(m) if m >= 60 => {
                format!("{percent}% · charging, full in {} h {} min", m / 60, m % 60)
            }
            Some(m) if m > 0 => format!("{percent}% · charging, full in {m} min"),
            _ => format!("{percent}% · charging"),
        };
    }
    format!("{percent}% · on battery")
}

/// How much to scale the drawing (1.0 is its own 96 px phone) for a hero
/// `width` px wide: 1.0 up to 420 px, 1.55 (about 150 px) from 1100 px, in
/// between continuously.
#[allow(dead_code)]
pub(super) fn drawing_scale(width: i32) -> f64 {
    let t = (f64::from(width) - 420.0) / (1100.0 - 420.0);
    1.0 + 0.55 * t.clamp(0.0, 1.0)
}

/// How the hero is arranged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum HeroMode {
    /// The drawing left, the words right.
    Side,
    /// The drawing above the words.
    Stacked,
    /// No drawing, a small battery and link chip instead.
    Chip,
}

/// The arrangement for a hero `width` px wide (and large text): side by side
/// from 600 px, stacked from 340, the chip under that; large text stacks.
pub(super) fn hero_mode(width: i32, large: bool) -> HeroMode {
    if width < 340 {
        HeroMode::Chip
    } else if large || width < 600 {
        HeroMode::Stacked
    } else {
        HeroMode::Side
    }
}

/// The notification cards drawn on the phone's screen: at most two, each the
/// app and the first words. The privacy rule: none unless this computer
/// shows this phone's notifications (the switch is on) and the link is live;
/// an empty app or text is not drawn.
#[allow(dead_code)]
pub(super) fn screen_cards(
    enabled: bool,
    link_up: bool,
    notes: &[(String, String)],
) -> Vec<(String, String)> {
    if !enabled || !link_up {
        return Vec::new();
    }
    let cut = |words: &str, max: usize| {
        let first = words.lines().next().unwrap_or_default().trim();
        if first.chars().count() > max {
            format!(
                "{}…",
                first.chars().take(max - 1).collect::<String>().trim_end()
            )
        } else {
            first.to_string()
        }
    };
    notes
        .iter()
        .filter(|(app, text)| !app.trim().is_empty() && !text.trim().is_empty())
        .take(2)
        .map(|(app, text)| (cut(app, 14), cut(text, 24)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_battery_steps_at_forty_and_fifteen() {
        assert_eq!(
            [100, 40, 39, 15, 14, 0].map(battery_step),
            [
                BatteryStep::Good,
                BatteryStep::Good,
                BatteryStep::Low,
                BatteryStep::Low,
                BatteryStep::Critical,
                BatteryStep::Critical
            ]
        );
    }

    #[test]
    fn the_bars_follow_the_round_trip_and_the_route() {
        assert_eq!(link_bars(false, false, Some(5)), 0);
        assert_eq!(
            [5, 29, 30, 99, 100, 400].map(|ms| link_bars(true, false, Some(ms))),
            [3, 3, 2, 2, 1, 1]
        );
        assert_eq!(link_bars(true, false, None), 2);
        assert_eq!(link_bars(true, true, Some(5)), 2);
        assert_eq!(
            link_bars(true, true, Some(400)),
            1,
            "never under one while online"
        );
    }

    #[test]
    fn the_status_line_says_where_the_phone_is() {
        assert_eq!(
            status_line(Reach::Wifi, Some(9), None),
            "CONNECTED · OVER WI-FI · 9 MS"
        );
        assert_eq!(
            status_line(Reach::Wifi, None, None),
            "CONNECTED · OVER WI-FI"
        );
        assert_eq!(
            status_line(Reach::Relay, Some(80), None),
            "CONNECTED · VIA RELAY"
        );
        assert_eq!(status_line(Reach::Connecting, None, None), "CONNECTING…");
        assert_eq!(
            status_line(Reach::Away, None, Some("21:55")),
            "CAN'T REACH · LAST SEEN 21:55"
        );
        assert_eq!(status_line(Reach::Away, None, None), "CAN'T REACH");
    }

    #[test]
    fn the_battery_line_says_what_the_charge_is_doing() {
        assert_eq!(
            battery_line(48, true, Some(40)),
            "48% · charging, full in 40 min"
        );
        assert_eq!(
            battery_line(48, true, Some(95)),
            "48% · charging, full in 1 h 35 min"
        );
        assert_eq!(battery_line(48, true, None), "48% · charging");
        assert_eq!(battery_line(48, false, Some(40)), "48% · on battery");
        assert_eq!(battery_line(100, true, None), "100% · fully charged");
    }

    #[test]
    fn the_drawing_scales_with_the_hero_width() {
        assert_eq!(drawing_scale(300), 1.0);
        assert_eq!(drawing_scale(420), 1.0);
        assert!((drawing_scale(760) - 1.275).abs() < 1e-9);
        assert!((drawing_scale(1100) - 1.55).abs() < 1e-9);
        assert_eq!(drawing_scale(2000), 1.55);
    }

    #[test]
    fn the_hero_reflows_by_width_and_text_size() {
        assert_eq!(
            [1200, 600, 599, 340, 339].map(|w| hero_mode(w, false)),
            [
                HeroMode::Side,
                HeroMode::Side,
                HeroMode::Stacked,
                HeroMode::Stacked,
                HeroMode::Chip
            ]
        );
        assert_eq!(hero_mode(1200, true), HeroMode::Stacked);
    }

    #[test]
    fn the_phone_screen_shows_cards_only_when_notifications_are_shown_and_live() {
        let notes = vec![
            (
                "WhatsApp".to_string(),
                "Anna: see you at six, the room is booked".to_string(),
            ),
            ("Signal".to_string(), "Hi".to_string()),
            ("Gmail".to_string(), "third".to_string()),
        ];
        assert!(
            screen_cards(false, true, &notes).is_empty(),
            "mirroring off"
        );
        assert!(screen_cards(true, false, &notes).is_empty(), "link down");
        assert_eq!(
            screen_cards(true, true, &notes),
            vec![
                (
                    "WhatsApp".to_string(),
                    "Anna: see you at six, t…".to_string()
                ),
                ("Signal".to_string(), "Hi".to_string())
            ]
        );
        assert!(screen_cards(true, true, &[(String::new(), "x".into())]).is_empty());
    }
}
