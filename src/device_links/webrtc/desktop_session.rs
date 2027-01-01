//! What a shared desktop is to the engine, whatever system runs it: the shared
//! screen, the phone's input as actions, and the words a failure is told in.
//! Each system implements [`DesktopSession`] with its own calls.

use std::sync::atomic::AtomicBool;

use super::screen::MAX_SCREEN_SIDE;

/// Largest screen dimension accepted anywhere in the remote-desktop path.
const MAX_SCREEN_DIMENSION: f64 = MAX_SCREEN_SIDE as f64;

/// Longest run of typed text one input packet may carry.
const MAX_TYPED_TEXT_BYTES: usize = 1024;

/// One shared screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PortalStream {
    pub node_id: u32,
    pub width: i32,
    pub height: i32,
    pub pipewire_serial: Option<u64>,
}

impl PortalStream {
    /// The number the active screen has once this computer's screens are not the ones the share was opened with (a
    /// monitor was unplugged): the share is opened again. PipeWire gives no stream this number.
    pub(crate) const SCREENS_CHANGED: u32 = u32::MAX;
}

/// What `start` says when the portal granted no screen: with a restore
/// token, usually a token for a screen layout that no longer exists.
pub(crate) const NO_SCREEN_STREAM: &str = "Desktop portal returned no screen stream";

/// What the phone is told when the portal offers no screens at all.
pub(crate) const PORTAL_NOT_RESPONDING: &str =
    "This computer's screen-sharing service isn't responding";

/// A portal or D-Bus error as words for the phone. Raw GDBus text never
/// leaves this computer; it stays in the desk's log.
/// The same, once DeskLink has restarted that service.
pub(crate) const PORTAL_RESTARTING: &str =
    "This computer's screen-sharing service isn't responding — restarting it";
/// The phone's reason when the person at this computer said no.
pub(crate) const DECLINED_HERE: &str = "Screen sharing was declined on the computer";

/// The phone's reason when the portal refused because this computer is locked
/// (GNOME denies `CreateSession` under the lock screen; nobody said no).
pub(crate) const LOCKED_HERE: &str = "The computer is locked. Unlock it and try again";

/// [`plain_portal_error`], said as a locked computer when it is one.
pub(crate) fn plain_portal_error_when(error: &str, locked: bool) -> String {
    let plain = plain_portal_error(error);
    if locked && plain == DECLINED_HERE {
        LOCKED_HERE.to_string()
    } else {
        plain
    }
}

pub(crate) fn plain_portal_error(error: &str) -> String {
    let lower = error.to_ascii_lowercase();
    if error.starts_with(PORTAL_NOT_RESPONDING) {
        return error.to_string();
    }
    if lower.starts_with("desktop permission request") {
        return DECLINED_HERE.to_string();
    }
    if lower.contains("timed out") {
        return "Nobody answered the screen-sharing prompt on this computer".to_string();
    }
    if error == NO_SCREEN_STREAM {
        return "No screen was chosen on this computer".to_string();
    }
    if lower.contains("cursor mode")
        || lower.contains("serviceunknown")
        || lower.contains("unknownmethod")
        || lower.contains("connect to the desktop portal")
        || lower.contains("noreply")
    {
        return PORTAL_NOT_RESPONDING.to_string();
    }
    if lower.contains("gdbus")
        || lower.contains("org.freedesktop")
        || lower.contains("desktop portal")
        || lower.contains("pipewire")
        || lower.contains("invalidargument")
    {
        return "This computer could not start screen sharing".to_string();
    }
    // GStreamer's own words ("Failed to sync state with parent", a pad, an
    // element) mean nothing to the person holding the phone.
    if [
        "gstreamer",
        "screen capture",
        "screen track",
        "screen encoder",
        "sync state",
        "pad",
        "element",
        "webrtc",
        "negotiat",
    ]
    .iter()
    .any(|word| lower.contains(word))
    {
        return CAPTURE_FAILED.to_string();
    }
    error.to_string()
}

/// A capture that would not start, in words for the person holding the phone.
pub(crate) const CAPTURE_FAILED: &str = "The computer could not start sharing its screen. Try again; if it keeps happening, restart DeskLink on the computer.";

/// The remembered "approved at the desk" grant where the system has no dialog
/// of its own, stored where a portal restore token would be
/// (`config::remote_desktop_token`).
pub(crate) const DESK_APPROVAL: &str = "desklink-x11-desk-approval";

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum PortalInputAction {
    RelativeMotion(f64, f64),
    AbsoluteMotion(f64, f64),
    /// A place as fractions (0..=1) of the active screen: the drawing pad,
    /// which knows its own size but not the screen's.
    NormalizedMotion(f64, f64),
    Button {
        evdev_code: i32,
        pressed: bool,
    },
    Scroll(f64, f64),
    Key {
        keysym: i32,
        pressed: bool,
    },
    TypeText {
        text: String,
        modifiers: u32,
    },
}

/// What a desktop share needs from the system whose screen it shares: the
/// XDG portal session ([`RemoteDesktopPortal`]) or, on X11 desktops without
/// one, [`super::x11_desktop::X11Desktop`]. Every call comes from the share's
/// worker thread, after the coordinator has checked the phone's input lease.
pub(crate) trait DesktopSession {
    /// The screen being shown and controlled.
    fn active(&self) -> PortalStream;
    /// How many screens are shared.
    fn stream_count(&self) -> usize;
    /// Makes the next shared screen the active one and returns it.
    fn next_stream(&self) -> PortalStream;
    fn knows_active_pixels(&self) -> bool;
    /// Waits for the share's input to be usable (an extended display's EIS
    /// region); run after `screen-ready` is sent, since only the first tap
    /// needs it. Nothing to wait for by default.
    fn settle_input(&self, _cancel: &AtomicBool) {}
    /// Records the active screen's real pixel size (from the capture).
    fn set_active_pixels(&self, size: (i32, i32));
    /// Whether the session ended underneath the share (revoked, X server gone).
    fn is_session_closed(&self) -> bool;
    fn pointer_motion(&self, dx: f64, dy: f64) -> Result<(), String>;
    /// `(x, y)` in the active screen's logical coordinates.
    fn pointer_motion_absolute(&self, x: f64, y: f64) -> Result<(), String>;
    fn pointer_button(&self, evdev_button: i32, pressed: bool) -> Result<(), String>;
    fn pointer_axis(&self, dx: f64, dy: f64, finish: bool) -> Result<(), String>;
    fn keyboard_keysym(&self, keysym: i32, pressed: bool) -> Result<(), String>;
    /// Several key events, in order: each is answered before the next is sent.
    /// The portal handles calls side by side, so a release sent early can
    /// overtake its press and leave the key held. An error is the first one any
    /// call gave, the later calls having been made all the same.
    fn keyboard_keysyms(&self, keys: &[(i32, bool)]) -> Result<(), String> {
        let mut first = Ok(());
        for (keysym, pressed) in keys {
            let result = self.keyboard_keysym(*keysym, *pressed);
            first = first.and(result);
        }
        first
    }

    fn apply(&self, action: PortalInputAction) -> Result<(), String> {
        match action {
            PortalInputAction::RelativeMotion(dx, dy) => self.pointer_motion(dx, dy),
            PortalInputAction::AbsoluteMotion(x, y) => self.pointer_motion_absolute(x, y),
            PortalInputAction::NormalizedMotion(x, y) => {
                let stream = self.active();
                self.pointer_motion_absolute(
                    x.clamp(0.0, 1.0) * f64::from(stream.width),
                    y.clamp(0.0, 1.0) * f64::from(stream.height),
                )
            }
            PortalInputAction::Button {
                evdev_code,
                pressed,
            } => self.pointer_button(evdev_code, pressed),
            // One open gesture while the fingers move; the service loop
            // finishes it once they stop (see `SCROLL_FINISH_AFTER`). Finishing
            // every step made each one a separate fling.
            PortalInputAction::Scroll(dx, dy) => self.pointer_axis(dx, dy, false),
            PortalInputAction::Key { keysym, pressed } => self.keyboard_keysym(keysym, pressed),
            PortalInputAction::TypeText { text, modifiers } => {
                if type_text(self, &text, modifiers)? > 0 {
                    let thread = std::thread::current();
                    if let Some(device_id) = thread.name().and_then(share_device) {
                        tell_peer(device_id, NOT_TYPED);
                    }
                }
                Ok(())
            }
        }
    }

    fn release_all(&self) {
        // The service loop tracks keys/buttons it pressed and passes explicit
        // releases. This neutral motion/axis finish ensures a final scroll
        // gesture is closed when a lease or transport disappears.
        let _ = self.pointer_axis(0.0, 0.0, true);
    }
}

pub(crate) fn input_actions(
    packet: &crate::device_links::packet::NetworkPacket,
) -> Result<Vec<PortalInputAction>, String> {
    use PortalInputAction as Action;

    let bounded = |name: &str, low: f64, high: f64| -> Result<f64, String> {
        let value = packet
            .body
            .get(name)
            .and_then(serde_json::Value::as_f64)
            .unwrap_or(0.0);
        if value.is_finite() {
            Ok(value.clamp(low, high))
        } else {
            Err(format!("DeskLink remote input {name} is not finite"))
        }
    };
    // A relative delta is a per-event nudge; a position is a place on screen.
    // Clamping positions like deltas pinned taps on any desktop wider than 2000
    // logical pixels.
    let number = |name: &str| bounded(name, -2000.0, 2000.0);
    let position = |name: &str| bounded(name, 0.0, MAX_SCREEN_DIMENSION);
    let dx = number("dx")?;
    let dy = number("dy")?;
    let has_x = packet.body.contains_key("x");
    let has_y = packet.body.contains_key("y");
    if has_x != has_y {
        return Err("DeskLink absolute pointer input needs both x and y".to_string());
    }
    let mut actions = Vec::new();
    if has_x {
        actions.push(Action::AbsoluteMotion(position("x")?, position("y")?));
    }

    if packet.get_bool("scroll").unwrap_or(false) {
        actions.push(Action::Scroll(dx, dy));
    } else if packet.get_bool("singleclick").unwrap_or(false) {
        actions.extend(click_actions(0x110, 1)); // BTN_LEFT
    } else if packet.get_bool("doubleclick").unwrap_or(false) {
        actions.extend(click_actions(0x110, 2));
    } else if packet.get_bool("middleclick").unwrap_or(false) {
        actions.extend(click_actions(0x112, 1)); // BTN_MIDDLE
    } else if packet.get_bool("rightclick").unwrap_or(false) {
        actions.extend(click_actions(0x111, 1)); // BTN_RIGHT
    } else if packet.get_bool("singlehold").unwrap_or(false) {
        actions.push(Action::Button {
            evdev_code: 0x110,
            pressed: true,
        });
    } else if packet.get_bool("singlerelease").unwrap_or(false) {
        actions.push(Action::Button {
            evdev_code: 0x110,
            pressed: false,
        });
    } else if let Some(key) = packet.get_str("key") {
        if key.len() > MAX_TYPED_TEXT_BYTES {
            return Err("DeskLink remote keyboard input is too long".to_string());
        }
        actions.push(Action::TypeText {
            text: key.to_string(),
            modifiers: modifier_mask(packet),
        });
    } else if let Some(key) = packet.get_i64("specialKey") {
        // A key this build does not know is said, never dropped in silence.
        let Some(keysym) = special_key_to_keysym(key) else {
            return Err(format!(
                "This computer does not know a key your device sent (code {key}). Update DeskLink on this computer."
            ));
        };
        {
            let modifiers = modifier_keysyms(modifier_mask(packet));
            for modifier in &modifiers {
                actions.push(Action::Key {
                    keysym: *modifier,
                    pressed: true,
                });
            }
            actions.push(Action::Key {
                keysym,
                pressed: true,
            });
            actions.push(Action::Key {
                keysym,
                pressed: false,
            });
            for modifier in modifiers.into_iter().rev() {
                actions.push(Action::Key {
                    keysym: modifier,
                    pressed: false,
                });
            }
        }
    }

    if actions.is_empty() && (dx != 0.0 || dy != 0.0) {
        actions.push(Action::RelativeMotion(dx, dy));
    }
    Ok(actions)
}

fn click_actions(evdev_code: i32, click_count: u8) -> Vec<PortalInputAction> {
    let mut actions = Vec::with_capacity(click_count as usize * 2);
    for _ in 0..click_count {
        actions.push(PortalInputAction::Button {
            evdev_code,
            pressed: true,
        });
        actions.push(PortalInputAction::Button {
            evdev_code,
            pressed: false,
        });
    }
    actions
}

fn modifier_mask(packet: &crate::device_links::packet::NetworkPacket) -> u32 {
    u32::from(packet.get_bool("ctrl").unwrap_or(false))
        | (u32::from(packet.get_bool("alt").unwrap_or(false)) << 1)
        | (u32::from(packet.get_bool("shift").unwrap_or(false)) << 2)
        | (u32::from(packet.get_bool("super").unwrap_or(false)) << 3)
}

fn modifier_keysyms(mask: u32) -> Vec<i32> {
    [(1, 0xffe3), (2, 0xffe9), (4, 0xffe1), (8, 0xffeb)]
        .into_iter()
        .filter_map(|(bit, keysym)| (mask & bit != 0).then_some(keysym))
        .collect()
}

fn special_key_to_keysym(key: i64) -> Option<i32> {
    Some(match key {
        1 => 0xff08,                           // Backspace
        2 => 0xff09,                           // Tab
        3 | 12 => 0xff0d,                      // Return
        4 => 0xff51,                           // Left
        5 => 0xff52,                           // Up
        6 => 0xff53,                           // Right
        7 => 0xff54,                           // Down
        8 => 0xff55,                           // PageUp
        9 => 0xff56,                           // PageDown
        10 => 0xff50,                          // Home
        11 => 0xff57,                          // End
        13 => 0xffff,                          // Delete
        14 => 0xff1b,                          // Escape
        15 => 0xff61,                          // Print Screen (SysRq)
        16 => 0xff14,                          // Scroll Lock
        17 => 0xff63,                          // Insert
        18 => 0xffe5,                          // Caps Lock
        19 => 0xff7f,                          // Num Lock
        21..=32 => 0xffbe + (key as i32 - 21), // F1..F12
        40 => 0xffeb,                          // Super (GNOME Activities)
        _ => return None,
    })
}

/// The bit of Shift in [`modifier_mask`].
const SHIFT_BIT: u32 = 4;

/// The keysym and modifiers to send for one typed character. Shift alone is
/// never held around a letter or a shifted symbol: the compositor presses
/// Shift itself for such a keysym, and a second press of ours on top of it
/// ("multiple virtual key presses", gnome-shell 2026-12-10) left the desk's
/// Shift held after remote typing. A letter is sent in its capital instead.
/// With Ctrl, Alt or Super, Shift is part of the shortcut and stays.
fn shifted(keysym: i32, mask: u32) -> (i32, u32) {
    if mask != SHIFT_BIT {
        return (keysym, mask);
    }
    let Some(character) = u8::try_from(keysym).ok().map(char::from) else {
        return (keysym, mask);
    };
    if character.is_ascii_alphabetic() {
        return (i32::from(character.to_ascii_uppercase() as u8), 0);
    }
    if "!@#$%^&*()_+{}|:\"<>?~".contains(character) {
        return (keysym, 0);
    }
    (keysym, mask)
}

/// The error a display's keyboard gives for a keysym no key types.
pub(crate) const NO_KEY_TYPES: &str = "No key types keysym";

/// What the peer is told when part of its text was left out.
const NOT_TYPED: &str = "Some characters were not typed: no key on this computer's keyboard layout types them. Add a layout that has them in the computer's keyboard settings.";

/// The peer of the share a thread runs, from its name (`share_worker` gives it).
fn share_device(thread: &str) -> Option<&str> {
    thread.strip_prefix("desklink-portal-")
}

/// Tells the person at the peer why their input did nothing, once a minute at most for each reason.
pub(crate) fn tell_peer(device_id: &str, why: &'static str) {
    type Told = (String, &'static str, std::time::Instant);
    static TOLD: std::sync::Mutex<Vec<Told>> = std::sync::Mutex::new(Vec::new());
    let Ok(mut told) = TOLD.lock() else {
        return;
    };
    told.retain(|(_, _, at)| at.elapsed() < std::time::Duration::from_secs(60));
    if told
        .iter()
        .any(|(device, said, _)| device == device_id && *said == why)
    {
        return;
    }
    told.push((device_id.to_string(), why, std::time::Instant::now()));
    drop(told);
    use crate::device_links::packet::{NetworkPacket, PACKET_TYPE_PING};
    let mut packet = NetworkPacket::new(PACKET_TYPE_PING);
    packet.set("message", why);
    crate::device_links::desk_features::send(device_id, &packet);
}

/// Types `text`; how many characters no key here types, and were left out.
fn type_text(
    portal: &(impl DesktopSession + ?Sized),
    text: &str,
    modifier_mask: u32,
) -> Result<usize, String> {
    let modifiers = modifier_keysyms(modifier_mask);
    let keysyms = text_keysyms(text);
    let mut skipped = 0usize;
    // I1: a few characters go out together (modifiers down, key down and up,
    // modifiers up for each), not one blocking call per key event.
    for chunk in keysyms.chunks(16) {
        let mut events = Vec::with_capacity(chunk.len() * (2 + 2 * modifiers.len()));
        for keysym in chunk {
            let (keysym, mask) = shifted(*keysym, modifier_mask);
            let keysym = &keysym;
            let modifiers = modifier_keysyms(mask);
            events.extend(modifiers.iter().map(|modifier| (*modifier, true)));
            events.push((*keysym, true));
            events.push((*keysym, false));
            events.extend(modifiers.iter().rev().map(|modifier| (*modifier, false)));
        }
        if let Err(error) = portal.keyboard_keysyms(&events) {
            // Whatever failed, never leave a modifier (or a key) held down.
            for (keysym, _) in events.iter().filter(|(_, pressed)| *pressed) {
                let _ = portal.keyboard_keysym(*keysym, false);
            }
            // No key of this layout types it (an accent on a US layout, an
            // Indic letter in an Extend display): every call of the batch was
            // made, so the rest of the text is typed; skip that character.
            if error.starts_with(NO_KEY_TYPES) {
                skipped += 1;
                continue;
            }
            return Err(error);
        }
    }
    if skipped > 0 {
        eprintln!("[DeskLink] {skipped} character(s) have no key on this keyboard layout and were skipped");
    }
    Ok(skipped)
}

/// The keysyms that type `text`.
///
/// Newline and tab are keys, not characters: sent as raw keysyms 0x0a / 0x09
/// they press nothing, so typed text silently stopped at the first line break.
/// Other control characters are dropped rather than sent as meaningless keys.
fn text_keysyms(text: &str) -> Vec<i32> {
    let mut previous = '\0';
    text.chars()
        .filter_map(|character| {
            // A pasted `\r\n` is one line break, one Return.
            let after_cr = std::mem::replace(&mut previous, character) == '\r';
            match character {
                '\n' if after_cr => None,
                '\n' | '\r' => Some(0xff0d), // Return
                '\t' => Some(0xff09),        // Tab
                control if control.is_control() => None,
                latin1 if (latin1 as u32) <= 0xff => Some(latin1 as i32),
                other => Some(0x0100_0000 | other as i32),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_links::packet::NetworkPacket;

    /// A keyboard that cannot type `?` and records every press and release.
    struct Keys(std::cell::RefCell<Vec<(i32, bool)>>);

    impl DesktopSession for Keys {
        fn active(&self) -> PortalStream {
            PortalStream {
                node_id: 1,
                width: 1,
                height: 1,
                pipewire_serial: None,
            }
        }
        fn stream_count(&self) -> usize {
            1
        }
        fn next_stream(&self) -> PortalStream {
            self.active()
        }
        fn knows_active_pixels(&self) -> bool {
            true
        }
        fn set_active_pixels(&self, _: (i32, i32)) {}
        fn is_session_closed(&self) -> bool {
            false
        }
        fn pointer_motion(&self, _: f64, _: f64) -> Result<(), String> {
            Ok(())
        }
        fn pointer_motion_absolute(&self, _: f64, _: f64) -> Result<(), String> {
            Ok(())
        }
        fn pointer_button(&self, _: i32, _: bool) -> Result<(), String> {
            Ok(())
        }
        fn pointer_axis(&self, _: f64, _: f64, _: bool) -> Result<(), String> {
            Ok(())
        }
        fn keyboard_keysym(&self, keysym: i32, pressed: bool) -> Result<(), String> {
            if keysym == '?' as i32 && pressed {
                return Err("no key".into());
            }
            if keysym == '!' as i32 && pressed {
                return Err(format!("{NO_KEY_TYPES} {keysym:#x} here"));
            }
            self.0.borrow_mut().push((keysym, pressed));
            Ok(())
        }
    }

    #[test]
    fn a_character_no_key_types_is_skipped_and_the_rest_typed() {
        let keys = Keys(Default::default());
        assert_eq!(type_text(&keys, "a!b", 1), Ok(1));
        let typed: Vec<i32> = keys
            .0
            .borrow()
            .iter()
            .filter(|(keysym, pressed)| *pressed && *keysym < 0xff00)
            .map(|(keysym, _)| *keysym)
            .collect();
        assert_eq!(typed, vec![0x61, 0x62]);
    }

    /// The peer is told about what was left out by the name of the share's thread.
    #[test]
    fn a_shares_thread_is_named_for_its_device() {
        assert_eq!(share_device("desklink-portal-abc"), Some("abc"));
        assert_eq!(share_device("main"), None);
        assert!(include_str!("coordinator/share_worker.rs")
            .contains(r#".name(format!("desklink-portal-{device_id}"))"#));
    }

    #[test]
    fn an_untypeable_character_leaves_no_modifier_held() {
        let keys = Keys(Default::default());
        assert!(type_text(&keys, "?", 1 | 2).is_err());
        let mut down = std::collections::HashSet::new();
        for (keysym, pressed) in keys.0.borrow().iter() {
            if *pressed {
                down.insert(*keysym);
            } else {
                down.remove(keysym);
            }
        }
        assert!(down.is_empty(), "still held: {down:?}");
    }

    /// F31: a refusal under the lock screen is not the person declining.
    #[test]
    fn a_refusal_on_a_locked_computer_says_it_is_locked() {
        let denied = "Desktop permission request CreateSession was denied";
        assert_eq!(plain_portal_error_when(denied, true), LOCKED_HERE);
        assert_eq!(plain_portal_error_when(denied, false), DECLINED_HERE);
        assert_eq!(
            plain_portal_error_when("Timed out waiting for desktop portal Start", true),
            "Nobody answered the screen-sharing prompt on this computer"
        );
    }

    #[test]
    fn portal_errors_reach_the_phone_as_plain_words() {
        let raw = "Desktop portal SelectSources failed: GDBus.Error:org.freedesktop.DBus.Error.InvalidArgument: Unavailable cursor mode 2";
        assert_eq!(plain_portal_error(raw), PORTAL_NOT_RESPONDING);
        assert_eq!(plain_portal_error(PORTAL_RESTARTING), PORTAL_RESTARTING);
        assert_eq!(
            plain_portal_error("Desktop permission request Start was cancelled"),
            "Screen sharing was declined on the computer"
        );
        assert_eq!(
            plain_portal_error("Desktop permission request Start was denied"),
            "Screen sharing was declined on the computer"
        );
        assert_eq!(
            plain_portal_error("Timed out waiting for desktop portal Start"),
            "Nobody answered the screen-sharing prompt on this computer"
        );
        assert_eq!(
            plain_portal_error("Desktop portal Start failed: GDBus.Error:org.freedesktop.portal.Error.Failed: boom"),
            "This computer could not start screen sharing"
        );
        assert_eq!(
            plain_portal_error("The desktop share was cancelled"),
            "The desktop share was cancelled",
            "already plain"
        );
        assert_eq!(
            plain_portal_error(
                "Could not start DeskLink screen capture: Failed to sync state with parent"
            ),
            CAPTURE_FAILED
        );
        assert_eq!(
            plain_portal_error("Could not attach video to the negotiated WebRTC screen track"),
            CAPTURE_FAILED
        );
        for message in [raw, "Could not keep the PipeWire connection: EBADF"] {
            let plain = plain_portal_error(message);
            assert!(
                !plain.contains("GDBus") && !plain.contains("org."),
                "{plain}"
            );
        }
    }

    /// Special keys from the phone reach the desktop as the keys apps
    /// expect: Page Down/Up, F5, Escape; a letter is typed.
    #[test]
    fn an_unknown_special_key_is_refused_with_its_reason() {
        let mut packet =
            crate::device_links::packet::NetworkPacket::new("desklink.mousepad.request");
        packet.set("specialKey", 99);
        let error = super::input_actions(&packet).unwrap_err();
        assert!(
            error.contains("code 99") && error.contains("Update"),
            "{error}"
        );
    }

    #[test]
    fn shift_is_never_held_around_a_letter_or_a_shifted_symbol() {
        use super::{shifted, SHIFT_BIT};
        assert_eq!(shifted('s' as i32, SHIFT_BIT), ('S' as i32, 0));
        assert_eq!(shifted('S' as i32, SHIFT_BIT), ('S' as i32, 0));
        assert_eq!(shifted('!' as i32, SHIFT_BIT), ('!' as i32, 0));
        // An unshifted key keeps Shift (Shift+Space, Shift+1), and so does a shortcut.
        assert_eq!(shifted(' ' as i32, SHIFT_BIT), (' ' as i32, SHIFT_BIT));
        assert_eq!(shifted('1' as i32, SHIFT_BIT), ('1' as i32, SHIFT_BIT));
        assert_eq!(
            shifted('c' as i32, SHIFT_BIT | 1),
            ('c' as i32, SHIFT_BIT | 1)
        );
        assert_eq!(shifted('s' as i32, 0), ('s' as i32, 0));
    }

    #[test]
    fn special_keys_reach_the_desktop_as_the_keys_apps_expect() {
        let pressed = |special: i64| {
            let mut packet = NetworkPacket::new("desklink.mousepad.request");
            packet.set("specialKey", special);
            input_actions(&packet)
                .unwrap()
                .into_iter()
                .find_map(|action| match action {
                    PortalInputAction::Key {
                        keysym,
                        pressed: true,
                    } => Some(keysym),
                    _ => None,
                })
        };
        assert_eq!(pressed(9), Some(0xff56), "next slide is Page Down");
        assert_eq!(pressed(8), Some(0xff55), "previous slide is Page Up");
        assert_eq!(pressed(25), Some(0xffc2), "start the show is F5");
        assert_eq!(pressed(14), Some(0xff1b), "leave it is Escape");
        assert_eq!(pressed(15), Some(0xff61), "a screenshot is Print");
        assert_eq!(pressed(17), Some(0xff63), "Insert");
        assert_eq!(pressed(18), Some(0xffe5), "Caps Lock");
        let mut blank = NetworkPacket::new("desklink.mousepad.request");
        blank.set("key", "b");
        assert!(input_actions(&blank).unwrap().iter().any(
            |action| matches!(action, PortalInputAction::TypeText { text, .. } if text == "b")
        ));
    }

    #[test]
    fn input_translation_preserves_absolute_position_and_click_order() {
        let mut packet = NetworkPacket::new("desklink.mousepad.request");
        packet.set("x", 400);
        packet.set("y", 250);
        packet.set("singleclick", true);

        assert_eq!(
            input_actions(&packet).unwrap(),
            vec![
                PortalInputAction::AbsoluteMotion(400.0, 250.0),
                PortalInputAction::Button {
                    evdev_code: 0x110,
                    pressed: true,
                },
                PortalInputAction::Button {
                    evdev_code: 0x110,
                    pressed: false,
                },
            ]
        );
    }

    #[test]
    fn input_translation_bounds_motion_and_maps_special_keys() {
        let mut packet = NetworkPacket::new("desklink.mousepad.request");
        packet.set("dx", 50_000.0);
        packet.set("dy", -50_000.0);
        assert_eq!(
            input_actions(&packet).unwrap(),
            vec![PortalInputAction::RelativeMotion(2000.0, -2000.0)]
        );

        packet.body.clear();
        packet.set("specialKey", 21);
        assert_eq!(
            input_actions(&packet).unwrap(),
            vec![
                PortalInputAction::Key {
                    keysym: 0xffbe,
                    pressed: true,
                },
                PortalInputAction::Key {
                    keysym: 0xffbe,
                    pressed: false,
                },
            ]
        );

        // The phone's Super button: a tap of Super alone opens Activities.
        packet.body.clear();
        packet.set("specialKey", 40);
        assert_eq!(
            input_actions(&packet).unwrap(),
            vec![
                PortalInputAction::Key {
                    keysym: 0xffeb,
                    pressed: true
                },
                PortalInputAction::Key {
                    keysym: 0xffeb,
                    pressed: false
                },
            ]
        );
    }

    /// Desktops wider than 2000 logical pixels are normal. A ±2000 clamp on
    /// *positions* pinned every tap on the right of a 2560-wide screen.
    #[test]
    fn absolute_positions_are_only_bounded_by_the_largest_supported_screen() {
        let mut packet = NetworkPacket::new("desklink.mousepad.request");
        packet.set("x", 2500);
        packet.set("y", 1400);
        assert_eq!(
            input_actions(&packet).unwrap(),
            vec![PortalInputAction::AbsoluteMotion(2500.0, 1400.0)]
        );

        packet.set("x", 1_000_000);
        packet.set("y", -50);
        assert_eq!(
            input_actions(&packet).unwrap(),
            vec![PortalInputAction::AbsoluteMotion(MAX_SCREEN_DIMENSION, 0.0)]
        );
    }

    /// A newline typed on the phone must press Return; sent as keysym 0x0a it
    /// is not a key at all and the text silently stops there.
    #[test]
    fn typed_text_maps_newline_and_tab_and_drops_other_control_characters() {
        assert_eq!(text_keysyms("a\nb\t"), vec![0x61, 0xff0d, 0x62, 0xff09]);
        assert_eq!(text_keysyms("x\u{7}y\r"), vec![0x78, 0x79, 0xff0d]);
        assert_eq!(
            text_keysyms("a\r\nb"),
            vec![0x61, 0xff0d, 0x62],
            "CRLF is one Return"
        );
        assert_eq!(text_keysyms("\n\n"), vec![0xff0d, 0xff0d]);
        assert_eq!(text_keysyms("é"), vec![0xe9]);
        assert_eq!(text_keysyms("€"), vec![0x0100_20ac]);
    }

    #[test]
    fn typed_text_is_bounded_but_long_enough_for_a_sentence() {
        let mut packet = NetworkPacket::new("desklink.mousepad.request");
        packet.set("key", "x".repeat(200));
        assert!(input_actions(&packet).is_ok());

        packet.set("key", "x".repeat(2000));
        assert!(input_actions(&packet).is_err());
    }
}
