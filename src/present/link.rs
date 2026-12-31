//! How a device is linked to this computer, and what that is called on every surface.

use crate::device_links::device::{DeviceStatus, DeviceView};

/// A state's mark: the shape beside its word (and its colour).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Status {
    /// Connected, done: a disc.
    Ok,
    /// Connecting, reconnecting, nothing yet: a ring.
    Idle,
    /// Can't reach, failed: a triangle.
    Err,
    /// Needs you: a diamond.
    Warn,
    /// The phone is using this computer: a square.
    Live,
}

impl Status {
    pub(crate) const ALL: [Status; 5] = [Self::Ok, Self::Idle, Self::Err, Self::Warn, Self::Live];

    pub(crate) fn class(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Idle => "idle",
            Self::Err => "err",
            Self::Warn => "warn",
            Self::Live => "live",
        }
    }
}

/// The device's path as the glyph may name it (see `device::shown_path`).
fn shown_path(device: &DeviceView) -> Option<&str> {
    device
        .connection_path
        .as_deref()
        .map(crate::device_links::device::shown_path)
}

/// How a device is linked to this computer, as the glyph's connector shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LinkState {
    /// Solid: over the local network, or straight over the internet.
    Direct,
    /// Dashed: through a TURN relay.
    Relay,
    /// Pulsing: reachable, the encrypted connection still being set up.
    Connecting,
    /// Pulsing: was connected, nothing heard for a few seconds; being checked.
    Checking,
    /// Broken: not reachable.
    Offline,
}

impl LinkState {
    pub(crate) fn of(device: &DeviceView) -> Self {
        if device.was_reinstalled() {
            return Self::Offline;
        }
        match device.status {
            DeviceStatus::Paired if device.gave_up() => Self::Offline,
            DeviceStatus::Paired if !device.feature_transport_ready => Self::Connecting,
            DeviceStatus::Paired if device.quiet => Self::Checking,
            DeviceStatus::Paired => match shown_path(device) {
                Some("turn") => Self::Relay,
                _ => Self::Direct,
            },
            DeviceStatus::Unreachable | DeviceStatus::Discovered => Self::Offline,
            _ => Self::Connecting,
        }
    }

    /// The link's round-trip time ("12 ms") while connected and measured;
    /// "asleep" while the phone reports it is dozing (the last number would
    /// be a stale one). Nothing while connecting, checking or away.
    pub(crate) fn round_trip(self, device: &DeviceView) -> Option<String> {
        if !matches!(self, Self::Direct | Self::Relay) {
            return None;
        }
        if device.dozing {
            return Some("screen off".to_string());
        }
        device
            .rtt_ms
            .map(|ms| crate::bidi::ltr_run(&format!("{ms} ms")))
    }
}

/// How good a round trip is: up to 40 ms good, up to 120 ms ok, else slow
/// (the card's link bars use the same limits). Shown as a class (colour) and
/// as a mark that does not need colour (a slow chip is underlined).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RttQuality {
    Good,
    Ok,
    Slow,
}

impl RttQuality {
    pub(crate) fn of(ms: u32) -> Self {
        match ms {
            0..=40 => Self::Good,
            41..=120 => Self::Ok,
            _ => Self::Slow,
        }
    }

    pub(crate) const fn css_class(self) -> &'static str {
        match self {
            Self::Good => "dl-rtt-good",
            Self::Ok => "dl-rtt-ok",
            Self::Slow => "dl-rtt-slow",
        }
    }

    pub(crate) const ALL: [Self; 3] = [Self::Good, Self::Ok, Self::Slow];
}

/// The compact latency chip beside a device's name: the text, its quality
/// (none for "asleep"), and the tooltip with the route.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RttChip {
    pub(crate) text: String,
    pub(crate) quality: Option<RttQuality>,
    pub(crate) tooltip: String,
}

/// The chip for `device`, `None` while there is nothing true to say: not
/// connected, "Checking connection…", or not measured yet.
pub(crate) fn rtt_chip(device: &DeviceView) -> Option<RttChip> {
    let state = LinkState::of(device);
    let text = state.round_trip(device)?;
    let route = match (state, shown_path(device)) {
        (LinkState::Relay, _) => "Internet (relayed)",
        (_, Some("direct")) => "Internet",
        _ => "LAN",
    };
    if device.dozing {
        return Some(RttChip {
            text,
            quality: None,
            tooltip: format!(
                "{}'s screen is off, so the connection speed is not measured until it wakes.",
                device.name
            ),
        });
    }
    let ms = device.rtt_ms?;
    Some(RttChip {
        text,
        quality: Some(RttQuality::of(ms)),
        tooltip: format!(
            "{route} \u{b7} {ms} ms round trip to {}, from the latest heartbeat",
            device.name
        ),
    })
}

/// How many of the card's three link-quality bars are lit (0 to 3): none
/// offline, one while setting up or checking, then by the round trip (3 up
/// to 40 ms or unmeasured, 2 up to 120 ms, else 1); a relay shows two at
/// most.
pub(crate) fn link_bars(device: &DeviceView) -> u8 {
    let state = LinkState::of(device);
    let by_rtt = match device.rtt_ms {
        Some(ms) if ms > 120 => 1,
        Some(ms) if ms > 40 => 2,
        _ => 3,
    };
    match state {
        LinkState::Offline => 0,
        LinkState::Connecting | LinkState::Checking => 1,
        LinkState::Direct => by_rtt,
        LinkState::Relay => by_rtt.min(2),
    }
}

/// What a device's state is called, in the words every surface shares (phone,
/// desk, top bar; `UI-REDESIGN.md` 3.0): a pill word, a longer detail line,
/// and a short detail for narrow places.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Presentation {
    pub(crate) status: Status,
    /// The pill: "Connected", "Connecting…", "Can't reach", "Needs your OK".
    pub(crate) word: &'static str,
    /// The state word for the narrow device card: never wider than
    /// "Connected" ("Checking" for "Checking connection…").
    pub(crate) card: &'static str,
    /// "over Wi-Fi · 9 ms", "Check that Pixel 9 is on and on your network".
    pub(crate) detail: String,
    /// "Wi-Fi · 9 ms": the same for a place that is 200 px wide.
    pub(crate) short: String,
}

impl Presentation {
    /// The words without the round-trip time, which changes with every
    /// reading: what a widget is drawn from, so it is not rebuilt for it.
    pub(crate) fn steady(device: &DeviceView) -> Self {
        Self::of(&DeviceView {
            rtt_ms: None,
            ..device.clone()
        })
    }

    pub(crate) fn of(device: &DeviceView) -> Self {
        let make = |status, word, detail: &str, short: &str| Self {
            status,
            word,
            card: word,
            detail: detail.to_string(),
            short: short.to_string(),
        };
        if !device.trusted {
            return match device.status {
                DeviceStatus::PairRequestedByPeer => make(
                    Status::Warn,
                    "Needs your OK",
                    "Wants to pair",
                    "Wants to pair",
                ),
                DeviceStatus::PairRequested if device.needs_code_check() => make(
                    Status::Warn,
                    "Needs your OK",
                    "Check the code",
                    "Check the code",
                ),
                DeviceStatus::PairRequested => {
                    // Its own kind: a tablet is not told about "the phone".
                    let noun = crate::peer_words::peer_noun(&device.device_type);
                    make(
                        Status::Idle,
                        "Waiting…",
                        &format!("Accept the request on the {noun}"),
                        &format!("Accept on the {noun}"),
                    )
                }
                DeviceStatus::Discovered | DeviceStatus::Connected => {
                    make(Status::Idle, "Nearby", "Not paired yet", "Not paired yet")
                }
                _ => make(Status::Idle, "Connecting…", "", ""),
            };
        }
        let state = LinkState::of(device);
        match state {
            LinkState::Direct | LinkState::Relay => {
                // The internet, direct or through the relay, reads the same:
                // end to end encrypted either way.
                let (route, short_route) = match (state, shown_path(device)) {
                    (LinkState::Relay, _) | (_, Some("direct")) => {
                        ("over the internet · encrypted", "Internet")
                    }
                    _ => ("over Wi-Fi", "Wi-Fi"),
                };
                let rtt = state.round_trip(device);
                let with_rtt = |text: &str| match &rtt {
                    Some(rtt) => format!("{text} · {rtt}"),
                    None => text.to_string(),
                };
                Self {
                    status: Status::Ok,
                    word: "Connected",
                    card: "Connected",
                    detail: with_rtt(route),
                    short: with_rtt(short_route),
                }
            }
            LinkState::Connecting => make(
                Status::Idle,
                "Connecting…",
                "Setting up a secure connection",
                "Setting up",
            ),
            LinkState::Checking => Self {
                card: "Checking",
                ..make(
                    Status::Idle,
                    "Checking connection…",
                    "Not heard from for a moment",
                    "Checking",
                )
            },
            LinkState::Offline if device.was_reinstalled() => Self {
                status: Status::Err,
                word: "Reset or reinstalled",
                card: "Reinstalled",
                detail: reinstalled_words(&device.name),
                short: "Pair again, or Remove".to_string(),
            },
            LinkState::Offline => Self {
                status: Status::Err,
                word: "Can't reach",
                card: "Can't reach",
                detail: format!("Check both devices are on the same Wi-Fi and that DeskLink is open on {}. We keep trying.", device.name),
                short: "Not on your network".to_string(),
            },
        }
    }

    /// "Connected over Wi-Fi · 9 ms": a screen reader's and a tooltip's words.
    pub(crate) fn spoken(&self) -> String {
        if self.detail.is_empty() {
            self.word.to_string()
        } else {
            // Without the bidi marks an RTL window puts around "12 ms": a
            // screen reader reads words, not controls.
            crate::bidi::strip_isolates(&format!("{} {}", self.word, self.detail))
        }
    }
}

/// What a paired phone that was reset or reinstalled says, everywhere.
pub(crate) fn reinstalled_words(name: &str) -> String {
    format!(
        "{name} was reset or reinstalled: a new {name} answers at its address. Pair again, or Remove this one."
    )
}

/// The one line of the tray: "Connected · 82% · charging", "last seen 14:02", "Connecting…".
pub(crate) fn status_words(device: &DeviceView) -> String {
    if device.feature_transport_ready && device.quiet {
        return "Checking connection…".to_string();
    }
    if device.feature_transport_ready {
        let mut parts = vec!["Connected".to_string()];
        if let Some(battery) = device.battery_status.as_ref() {
            parts.push(format!("{}%", battery.current_charge));
            if battery.is_charging {
                parts.push("charging".to_string());
            }
        }
        return parts.join(" · ");
    }
    if device.was_reinstalled() {
        return "Reset or reinstalled · Pair again or Remove".to_string();
    }
    if device.gave_up() {
        return "Can't reach · Try again".to_string();
    }
    if matches!(device.status, DeviceStatus::Paired) {
        return "Connecting…".to_string();
    }
    super::when::last_seen_words(device).unwrap_or_else(|| "Not connected".to_string())
}

/// The indicator's line for `device`, if it is using this computer.
pub(crate) fn session_line(device: &DeviceView) -> Option<String> {
    use crate::device_links::device::DesktopSession;
    let screen = match device.desktop_session {
        DesktopSession::None => None,
        DesktopSession::Viewing => Some("viewing the screen"),
        DesktopSession::Controlling => Some("controlling the screen"),
    };
    let terminals = match device.terminal_sessions_attached {
        0 => None,
        1 => Some("1 terminal".to_string()),
        count => Some(format!("{count} terminals")),
    };
    // Sound is a use of this computer too: its sound or microphone going to
    // the phone, or the phone's playing here. With the window closed the
    // top bar and the tray are all that say so.
    let sound = device.sound.as_ref().and_then(|sound| {
        match (sound.sending.as_deref(), sound.hearing.as_deref()) {
            (Some("mic"), _) => Some("hearing this computer's microphone"),
            (Some(_), _) => Some("playing this computer's sound"),
            (None, Some("mic")) if sound.hearing_live => Some("the microphone here"),
            (None, Some(_)) if sound.hearing_live => Some("playing its sound here"),
            _ => None,
        }
    });
    // An Insert waiting on the phone (a photo, a scan) is a use too.
    let capture = device
        .capture
        .as_ref()
        .map(|capture| match capture.kind.as_str() {
            "scan" => "waiting for a scan",
            "text" => "waiting for text from a picture",
            "qr" => "waiting for a QR code",
            _ => "waiting for a photo",
        });
    let mut parts: Vec<String> = Vec::new();
    parts.extend(screen.map(str::to_string));
    if let Some(terminals) = terminals {
        parts.push(if screen.is_some() {
            terminals
        } else {
            format!("using {terminals}")
        });
    }
    parts.extend(sound.map(str::to_string));
    parts.extend(capture.map(str::to_string));
    if parts.is_empty() {
        return None;
    }
    Some(format!("{} is {}", device.name, parts.join(", ")))
}

/// Why an action on `device` cannot run now, if it cannot.
pub(crate) fn unavailable_reason(device: &DeviceView) -> Option<String> {
    if device.was_reinstalled() {
        return Some(reinstalled_words(&device.name));
    }
    match device.status {
        DeviceStatus::Paired if device.gave_up() => Some(format!("Can't reach {}", device.name)),
        DeviceStatus::Paired if device.feature_transport_ready && device.quiet => {
            Some(format!("Checking the connection to {}…", device.name))
        }
        DeviceStatus::Paired if device.feature_transport_ready => None,
        DeviceStatus::Paired => Some(format!("Connecting to {}…", device.name)),
        _ => Some(format!("{} is offline", device.name)),
    }
}

/// Whether `what` is on for this phone (asked or flowing).
pub(crate) fn sound_is_on(device: &DeviceView, what: &str) -> bool {
    let Some(sound) = device.sound.as_ref() else {
        return false;
    };
    match what {
        "desk-sound" => sound.sending.is_some(),
        "phone-mic" => sound.hearing.as_deref() == Some("mic"),
        _ => sound.hearing.as_deref() == Some("system"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_links::device_info::DeviceInfo;

    fn device() -> DeviceView {
        let info = DeviceInfo {
            id: "0123456789abcdef0123456789abcdef".to_string(),
            name: "Pixel".to_string(),
            device_type: "phone".to_string(),
            protocol_version: 9,
            incoming_capabilities: Vec::new(),
            outgoing_capabilities: Vec::new(),
            caps: Vec::new(),
            instance_id: None,
            app_version: None,
        };
        DeviceView::from_info(&info, String::new(), true)
    }

    /// A paired phone that was reset or reinstalled reads as away, with what
    /// to do, in the pill, the tray and top-bar words and the shell model.
    #[test]
    fn a_reinstalled_phone_reads_as_away_with_what_to_do_everywhere() {
        let mut phone = device();
        phone.status = DeviceStatus::Unreachable;
        phone.reinstalled_as = Some("new-id".into());
        assert_eq!(LinkState::of(&phone), LinkState::Offline);
        let words = Presentation::of(&phone);
        assert_eq!(words.word, "Reset or reinstalled");
        assert!(
            words.detail.contains("Pair again, or Remove"),
            "{}",
            words.detail
        );
        assert_eq!(
            status_words(&phone),
            "Reset or reinstalled · Pair again or Remove"
        );
        // Even with a LAN socket that answers, it is not "Connecting…".
        phone.status = DeviceStatus::Paired;
        assert_eq!(LinkState::of(&phone), LinkState::Offline);
    }

    /// CONNECTION-1: after the last rung with a live LAN socket the pill, the
    /// blockers and the tray all say away, not "Connecting…" forever.
    #[test]
    fn a_ladder_that_gave_up_reads_as_away_everywhere() {
        let mut phone = device();
        phone.status = DeviceStatus::Paired;
        phone.last_error = Some(crate::device_links::webrtc::coordinator::unavailable_words(
            "Pixel",
        ));
        assert_eq!(LinkState::of(&phone), LinkState::Offline);
        assert_eq!(
            crate::present::needs::PhoneFacts::from_device(&phone).reach,
            crate::present::needs::Reach::Offline
        );
        assert_eq!(status_words(&phone), "Can't reach · Try again");
        // A link that came back is not away, whatever the old error says.
        phone.feature_transport_ready = true;
        assert_eq!(LinkState::of(&phone), LinkState::Direct);
    }

    #[test]
    fn the_connector_shows_how_the_phone_is_reached() {
        let mut phone = device();
        phone.status = DeviceStatus::Unreachable;
        assert_eq!(LinkState::of(&phone), LinkState::Offline);

        phone.status = DeviceStatus::Paired;
        assert_eq!(
            LinkState::of(&phone),
            LinkState::Connecting,
            "handover not done"
        );

        phone.feature_transport_ready = true;
        phone.connection_path = Some("lan".into());
        assert_eq!(LinkState::of(&phone), LinkState::Direct);
        // Silent for a few seconds: said so, not "Connected".
        phone.quiet = true;
        assert_eq!(LinkState::of(&phone), LinkState::Checking);
        let words = Presentation::of(&phone);
        assert_eq!(
            (words.status, words.word),
            (Status::Idle, "Checking connection…")
        );
        phone.quiet = false;
        let words = Presentation::of(&phone);
        assert_eq!((words.status, words.word), (Status::Ok, "Connected"));
        assert_eq!(words.detail, "over Wi-Fi");
        phone.rtt_ms = Some(9);
        assert_eq!(Presentation::of(&phone).detail, "over Wi-Fi · 9 ms");
        assert_eq!(Presentation::of(&phone).short, "Wi-Fi · 9 ms");
        assert_eq!(
            Presentation::of(&phone).spoken(),
            "Connected over Wi-Fi · 9 ms"
        );

        // The internet reads the same direct or through the relay, and the
        // words never say "relay". With the relay compiled out nothing says
        // "internet" either: every link began on the LAN.
        let internet = if crate::device_links::relay_link::RELAY_ENABLED {
            "over the internet · encrypted · 9 ms"
        } else {
            "over Wi-Fi · 9 ms"
        };
        for path in ["direct", "turn"] {
            phone.connection_path = Some(path.into());
            let words = Presentation::of(&phone);
            assert_eq!(words.detail, internet);
            assert!(!words.detail.to_lowercase().contains("relay"));
        }
        phone.connection_path = Some("turn".into());
        assert_eq!(
            LinkState::of(&phone) == LinkState::Relay,
            crate::device_links::relay_link::RELAY_ENABLED
        );
    }

    /// The same words as the phone's and the shell menu's (3.0): one word per
    /// state, a shape per word, and never "Connected" for a link that is not
    /// feature-ready.
    #[test]
    fn every_state_has_its_shared_word_and_unreachable_is_never_connected() {
        let mut phone = device();
        phone.status = DeviceStatus::Paired;
        let connecting = Presentation::of(&phone);
        assert_eq!(
            (connecting.status, connecting.word),
            (Status::Idle, "Connecting…")
        );

        phone.status = DeviceStatus::Unreachable;
        let away = Presentation::of(&phone);
        assert_eq!((away.status, away.word), (Status::Err, "Can't reach"));
        assert_eq!(
            away.detail,
            "Check both devices are on the same Wi-Fi and that DeskLink is open on Pixel. We keep trying."
        );

        phone.trusted = false;
        phone.status = DeviceStatus::PairRequestedByPeer;
        let asks = Presentation::of(&phone);
        assert_eq!((asks.status, asks.word), (Status::Warn, "Needs your OK"));
        phone.status = DeviceStatus::Discovered;
        assert_eq!(Presentation::of(&phone).word, "Nearby");
        phone.status = DeviceStatus::PairRequested;
        assert_eq!(Presentation::of(&phone).status, Status::Idle);
    }

    /// A screen reader's words carry no bidi marks, though the visible
    /// "9 ms" of an RTL window is isolated; the plain readout is unchanged.
    #[test]
    fn the_spoken_words_have_no_bidi_marks_and_the_ltr_round_trip_is_unchanged() {
        let words = Presentation {
            status: Status::Ok,
            word: "Connected",
            card: "Connected",
            detail: crate::bidi::ltr_run_for("over Wi-Fi · 9 ms", true),
            short: String::new(),
        };
        assert!(words.detail.contains('\u{2066}'));
        assert_eq!(words.spoken(), "Connected over Wi-Fi · 9 ms");
        // (On a plain thread, which is LTR, `the_connector_shows_how_the_phone_is_reached`
        // pins "over Wi-Fi · 9 ms" exactly.)
    }

    /// The card's three bars: none offline, one while setting up, then the
    /// round trip decides; a relay lights two at most.
    /// The chip: "9 ms" with its quality by the card's own limits, the route in the
    /// tooltip, "asleep" for a dozing phone (never its stale number), and nothing
    /// while connecting, checking or away.
    #[test]
    fn the_latency_chip_says_only_what_is_true() {
        let mut device = device();
        device.status = DeviceStatus::Paired;
        device.feature_transport_ready = true;
        device.connection_path = Some("lan".into());
        device.rtt_ms = Some(9);
        let chip = rtt_chip(&device).expect("a measured live link");
        assert_eq!(chip.text, crate::bidi::ltr_run("9 ms"));
        assert_eq!(chip.quality, Some(RttQuality::Good));
        assert!(chip.tooltip.starts_with("LAN"), "{}", chip.tooltip);
        for (ms, quality) in [
            (0, RttQuality::Good),
            (40, RttQuality::Good),
            (41, RttQuality::Ok),
            (120, RttQuality::Ok),
            (121, RttQuality::Slow),
            (900, RttQuality::Slow),
        ] {
            assert_eq!(RttQuality::of(ms), quality, "{ms} ms");
            device.rtt_ms = Some(ms);
            assert_eq!(rtt_chip(&device).unwrap().quality, Some(quality));
        }
        // The chip's limits are the link bars' (3 up to 40, 2 up to 120, else 1).
        for (ms, bars) in [(40, 3), (120, 2), (121, 1)] {
            device.rtt_ms = Some(ms);
            assert_eq!(link_bars(&device), bars);
        }
        device.rtt_ms = Some(30);
        if crate::device_links::relay_link::RELAY_ENABLED {
            device.connection_path = Some("turn".into());
            assert!(rtt_chip(&device)
                .unwrap()
                .tooltip
                .starts_with("Internet (relayed)"));
        }
        device.connection_path = Some("lan".into());
        device.quiet = true;
        assert_eq!(rtt_chip(&device), None, "Checking connection: no number");
        device.quiet = false;
        device.feature_transport_ready = false;
        assert_eq!(rtt_chip(&device), None, "connecting: no number");
        device.feature_transport_ready = true;
        device.rtt_ms = None;
        assert_eq!(rtt_chip(&device), None, "not measured: nothing");
        device.rtt_ms = Some(30);
        device.dozing = true;
        let asleep = rtt_chip(&device).unwrap();
        assert_eq!((asleep.text.as_str(), asleep.quality), ("screen off", None));
        assert!(
            asleep.tooltip.contains("screen is off"),
            "{}",
            asleep.tooltip
        );
        device.status = DeviceStatus::Unreachable;
        assert_eq!(rtt_chip(&device), None, "away: nothing");
    }

    #[test]
    fn the_link_bars_follow_the_state_and_the_round_trip() {
        let info = crate::device_links::device_info::DeviceInfo::local("p".into(), "Pixel".into());
        let mut phone = DeviceView::from_info(&info, "10.0.0.2".into(), true);
        phone.status = DeviceStatus::Unreachable;
        assert_eq!(link_bars(&phone), 0);
        phone.status = DeviceStatus::Paired;
        assert_eq!(link_bars(&phone), 1, "setting up");
        phone.feature_transport_ready = true;
        assert_eq!(link_bars(&phone), 3, "not measured yet");
        for (ms, bars) in [(9, 3), (40, 3), (41, 2), (120, 2), (121, 1)] {
            phone.rtt_ms = Some(ms);
            assert_eq!(link_bars(&phone), bars, "{ms} ms");
        }
        // A relay shows two at most (when it is compiled in: otherwise every
        // path but "lan" reads as unknown, and the link as direct).
        if crate::device_links::relay_link::RELAY_ENABLED {
            phone.rtt_ms = Some(9);
            phone.connection_path = Some("turn".into());
            assert_eq!(link_bars(&phone), 2, "a relay");
        }
        phone.quiet = true;
        assert_eq!(link_bars(&phone), 1, "being checked");
    }

    /// An Insert waiting on the phone shows in the indicator too, so the tray
    /// and the notification offer to end it.
    #[test]
    fn the_session_line_includes_a_capture_waiting_on_the_phone() {
        use crate::device_links::device::{CaptureUse, DeviceView};
        let info = crate::device_links::device_info::DeviceInfo::local("p".into(), "Pixel".into());
        let mut device = DeviceView::from_info(&info, "10.0.0.2".into(), true);
        device.capture = Some(CaptureUse {
            kind: "scan".into(),
            receiving: false,
        });
        assert_eq!(
            session_line(&device).as_deref(),
            Some("Pixel is waiting for a scan")
        );
        device.capture = Some(CaptureUse {
            kind: "photo".into(),
            receiving: true,
        });
        assert_eq!(
            session_line(&device).as_deref(),
            Some("Pixel is waiting for a photo")
        );
    }

    /// The indicator also says when this computer's sound or microphone goes
    /// to a phone, or the phone's sound plays here (not only the screen and
    /// terminals), so a closed window does not hide it.
    #[test]
    fn the_session_line_includes_sound() {
        use crate::device_links::device::{DeviceView, SoundUse};
        let info = crate::device_links::device_info::DeviceInfo::local("p".into(), "Pixel".into());
        let mut device = DeviceView::from_info(&info, "10.0.0.2".into(), true);
        assert_eq!(session_line(&device), None);
        device.sound = Some(SoundUse {
            sending: Some("mic".into()),
            hearing: None,
            hearing_live: false,
            muted: false,
        });
        assert_eq!(
            session_line(&device).as_deref(),
            Some("Pixel is hearing this computer's microphone")
        );
        device.sound = Some(SoundUse {
            sending: Some("system".into()),
            hearing: None,
            hearing_live: false,
            muted: false,
        });
        assert_eq!(
            session_line(&device).as_deref(),
            Some("Pixel is playing this computer's sound")
        );
        device.sound = Some(SoundUse {
            sending: None,
            hearing: Some("system".into()),
            hearing_live: true,
            muted: false,
        });
        device.terminal_sessions_attached = 2;
        assert_eq!(
            session_line(&device).as_deref(),
            Some("Pixel is using 2 terminals, playing its sound here")
        );
        // Asked for but not flowing yet: nothing to indicate.
        device.terminal_sessions_attached = 0;
        device.sound = Some(SoundUse {
            sending: None,
            hearing: Some("system".into()),
            hearing_live: false,
            muted: false,
        });
        assert_eq!(session_line(&device), None);
    }
}
