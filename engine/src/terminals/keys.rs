//! What a key or the mouse sends to the program in a terminal: xterm's own sequences.

use serde::Deserialize;
use serde_json::{json, Value};
use vt100::{MouseProtocolEncoding, MouseProtocolMode, Screen};

/// A key that is not plain typing: a named one, or a character held with Ctrl or Alt.
#[derive(Deserialize)]
pub(crate) struct Key {
    /// "Up", "F5", or the character itself.
    key: String,
    #[serde(default)]
    shift: bool,
    #[serde(default)]
    alt: bool,
    #[serde(default)]
    ctrl: bool,
}

impl Key {
    /// The bytes for it; none for a key that means nothing here.
    pub(crate) fn bytes(&self, screen: &Screen) -> Option<Vec<u8>> {
        let modifiers = 1 + u8::from(self.shift) + 2 * u8::from(self.alt) + 4 * u8::from(self.ctrl);
        // The cursor keys, whose modified form is `CSI 1 ; m X`.
        let letter = |end: char, application: bool| {
            Some(match (modifiers, application) {
                (1, true) => format!("\x1bO{end}"),
                (1, false) => format!("\x1b[{end}"),
                _ => format!("\x1b[1;{modifiers}{end}"),
            })
        };
        let number = |n: u8| {
            Some(match modifiers {
                1 => format!("\x1b[{n}~"),
                _ => format!("\x1b[{n};{modifiers}~"),
            })
        };
        let cursor = screen.application_cursor();
        let named = match self.key.as_str() {
            "Up" => letter('A', cursor),
            "Down" => letter('B', cursor),
            "Right" => letter('C', cursor),
            "Left" => letter('D', cursor),
            "Home" => letter('H', cursor),
            "End" => letter('F', cursor),
            "F1" => letter('P', true),
            "F2" => letter('Q', true),
            "F3" => letter('R', true),
            "F4" => letter('S', true),
            "Insert" => number(2),
            "Delete" => number(3),
            "PageUp" => number(5),
            "PageDown" => number(6),
            "F5" => number(15),
            "F6" => number(17),
            "F7" => number(18),
            "F8" => number(19),
            "F9" => number(20),
            "F10" => number(21),
            "F11" => number(23),
            "F12" => number(24),
            "Tab" if self.shift => Some("\x1b[Z".into()),
            _ => None,
        };
        if let Some(named) = named {
            return Some(named.into_bytes());
        }
        let mut plain = match self.key.as_str() {
            "Enter" => vec![b'\r'],
            "Tab" => vec![b'\t'],
            "Escape" => vec![0x1b],
            "Backspace" => vec![if self.ctrl { 0x08 } else { 0x7f }],
            text => {
                let mut chars = text.chars();
                let (one, None) = (chars.next()?, chars.next()) else {
                    return None;
                };
                if self.ctrl {
                    vec![control(one)?]
                } else {
                    text.as_bytes().to_vec()
                }
            }
        };
        if self.alt {
            plain.insert(0, 0x1b);
        }
        Some(plain)
    }
}

/// What Ctrl makes of a character: Ctrl+C is 3.
fn control(key: char) -> Option<u8> {
    Some(match key {
        'a'..='z' | 'A'..='Z' => key as u8 & 0x1f,
        ' ' | '2' | '@' => 0,
        '[' | '3' => 0x1b,
        '\\' | '4' => 0x1c,
        ']' | '5' => 0x1d,
        '^' | '6' => 0x1e,
        '_' | '7' | '/' | '-' => 0x1f,
        '?' | '8' => 0x7f,
        _ => return None,
    })
}

/// What to ask before a paste that runs as it arrives: each line of it ends as Enter does.
pub(crate) fn before_paste(text: &str, screen: &Screen) -> Option<Value> {
    if screen.bracketed_paste() || !text.contains(['\n', '\r']) {
        return None;
    }
    let lines = text.lines().count();
    Some(json!({
        "title": if lines == 1 { "Paste and run it?".into() } else { format!("Paste {lines} lines?") },
        "words": "Each line runs as soon as it is pasted.",
        "yes": "Paste",
    }))
}

/// Pasted words: their lines end as Enter does, and a program that asked is told that this is pasted, not typed.
pub(crate) fn paste(text: &str, screen: &Screen) -> Vec<u8> {
    // Escape is how the end of a paste is told: words that carry one could type as a person after it.
    let text = text
        .replace("\r\n", "\r")
        .replace('\n', "\r")
        .replace('\x1b', "");
    if screen.bracketed_paste() {
        format!("\x1b[200~{text}\x1b[201~").into_bytes()
    } else {
        text.into_bytes()
    }
}

#[derive(Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Doing {
    Press,
    Release,
    /// `button` is held, or is none.
    Move,
    Up,
    Down,
}

/// The mouse over a cell.
#[derive(Deserialize)]
pub(crate) struct Mouse {
    what: Doing,
    row: u16,
    col: u16,
    /// 0 left, 1 middle, 2 right.
    #[serde(default)]
    button: Option<u8>,
    #[serde(default)]
    alt: bool,
    #[serde(default)]
    ctrl: bool,
}

impl Mouse {
    /// Empty: the program wants the mouse, but not this. None: it does not want the mouse at all.
    pub(crate) fn bytes(&self, screen: &Screen) -> Option<Vec<u8>> {
        let mode = screen.mouse_protocol_mode();
        let wheel = matches!(self.what, Doing::Up | Doing::Down);
        if mode == MouseProtocolMode::None {
            // A full-screen program without the mouse scrolls by its arrow keys.
            let end = match self.what {
                Doing::Up => 'A',
                Doing::Down => 'B',
                _ => return None,
            };
            let lead = if screen.application_cursor() {
                'O'
            } else {
                '['
            };
            return screen
                .alternate_screen()
                .then(|| format!("\x1b{lead}{end}").repeat(3).into_bytes());
        }
        let told = match self.what {
            Doing::Press => true,
            Doing::Up | Doing::Down | Doing::Release => mode != MouseProtocolMode::Press,
            Doing::Move if self.button.is_some() => matches!(
                mode,
                MouseProtocolMode::ButtonMotion | MouseProtocolMode::AnyMotion
            ),
            Doing::Move => mode == MouseProtocolMode::AnyMotion,
        };
        if !told {
            return Some(Vec::new());
        }
        let sgr = screen.mouse_protocol_encoding() == MouseProtocolEncoding::Sgr;
        let mut code = match self.what {
            Doing::Up => 64,
            Doing::Down => 65,
            // The old form does not say which button came up.
            Doing::Release if !sgr => 3,
            Doing::Move => 32 + self.button.unwrap_or(3),
            _ => self.button.unwrap_or(0),
        };
        code += 8 * u8::from(self.alt) + 16 * u8::from(self.ctrl);
        let (col, row) = (self.col + 1, self.row + 1);
        if sgr {
            let end = if self.what == Doing::Release && !wheel {
                'm'
            } else {
                'M'
            };
            return Some(format!("\x1b[<{code};{col};{row}{end}").into_bytes());
        }
        let mut out = vec![0x1b, b'[', b'M', 32 + code];
        for at in [col, row] {
            match screen.mouse_protocol_encoding() {
                MouseProtocolEncoding::Utf8 => {
                    let mut room = [0; 4];
                    let at = char::from_u32(u32::from(at) + 32).unwrap_or(' ');
                    out.extend_from_slice(at.encode_utf8(&mut room).as_bytes());
                }
                // One byte has no room for a cell past 223: nothing is sent, not a wrong place.
                _ => match u8::try_from(at + 32) {
                    Ok(at) => out.push(at),
                    Err(_) => return Some(Vec::new()),
                },
            }
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(modes: &str) -> vt100::Parser {
        let mut parser = vt100::Parser::new(24, 80, 0);
        parser.process(modes.as_bytes());
        parser
    }

    fn key(json: &str, modes: &str) -> Option<String> {
        let key: Key = serde_json::from_str(json).unwrap();
        key.bytes(screen(modes).screen())
            .map(|bytes| String::from_utf8(bytes).unwrap())
    }

    #[test]
    fn keys_send_what_xterm_sends() {
        for (json, modes, want) in [
            (r#"{"key":"Up"}"#, "", "\x1b[A"),
            (r#"{"key":"Up"}"#, "\x1b[?1h", "\x1bOA"),
            (r#"{"key":"Right","ctrl":true}"#, "\x1b[?1h", "\x1b[1;5C"),
            (r#"{"key":"Home","shift":true}"#, "", "\x1b[1;2H"),
            (r#"{"key":"Delete"}"#, "", "\x1b[3~"),
            (r#"{"key":"PageUp","alt":true}"#, "", "\x1b[5;3~"),
            (r#"{"key":"F1"}"#, "", "\x1bOP"),
            (r#"{"key":"F5","shift":true}"#, "", "\x1b[15;2~"),
            (r#"{"key":"Tab","shift":true}"#, "", "\x1b[Z"),
            (r#"{"key":"Backspace"}"#, "", "\x7f"),
            (r#"{"key":"Enter","alt":true}"#, "", "\x1b\r"),
            (r#"{"key":"c","ctrl":true}"#, "", "\x03"),
            (r#"{"key":"d","ctrl":true,"alt":true}"#, "", "\x1b\x04"),
            (r#"{"key":" ","ctrl":true}"#, "", "\0"),
            (r#"{"key":".","alt":true}"#, "", "\x1b."),
            (r#"{"key":"é","alt":true}"#, "", "\x1bé"),
        ] {
            assert_eq!(key(json, modes).as_deref(), Some(want), "{json}");
        }
        assert_eq!(key(r#"{"key":"VolumeUp"}"#, ""), None);
        assert_eq!(key(r#"{"key":"é","ctrl":true}"#, ""), None);
    }

    #[test]
    fn a_paste_cannot_end_itself_and_type() {
        assert_eq!(paste("a\r\nb\nc", screen("").screen()), b"a\rb\rc");
        assert_eq!(
            paste("a\x1b[201~rm -rf ~\n", screen("\x1b[?2004h").screen()),
            b"\x1b[200~a[201~rm -rf ~\r\x1b[201~"
        );
    }

    #[test]
    fn a_paste_that_would_run_is_asked_about() {
        let asked = |text: &str, modes: &str| before_paste(text, screen(modes).screen());
        assert_eq!(asked("one", ""), None);
        assert_eq!(asked("a\r\nb", "").unwrap()["title"], "Paste 2 lines?");
        assert_eq!(asked("a\n", "").unwrap()["title"], "Paste and run it?");
        // An editor takes it as a paste: nothing runs.
        assert_eq!(asked("a\nb", "\x1b[?2004h"), None);
    }

    #[test]
    fn the_mouse_is_the_programs_only_when_it_asked() {
        let mouse = |json: &str, modes: &str| {
            let mouse: Mouse = serde_json::from_str(json).unwrap();
            mouse
                .bytes(screen(modes).screen())
                .map(|bytes| String::from_utf8(bytes).unwrap())
        };
        let press = r#"{"what":"press","row":4,"col":9,"button":0}"#;
        assert_eq!(mouse(press, ""), None);
        assert_eq!(mouse(press, "\x1b[?1000h").unwrap(), "\x1b[M *%");
        let sgr = "\x1b[?1002h\x1b[?1006h";
        assert_eq!(mouse(press, sgr).unwrap(), "\x1b[<0;10;5M");
        let at = |what: &str| format!(r#"{{"what":"{what}","row":4,"col":9,"button":0}}"#);
        assert_eq!(mouse(&at("release"), sgr).unwrap(), "\x1b[<0;10;5m");
        assert_eq!(mouse(&at("move"), sgr).unwrap(), "\x1b[<32;10;5M");
        assert_eq!(
            mouse(r#"{"what":"move","row":4,"col":9}"#, sgr).unwrap(),
            "",
            "it asked for drags only"
        );
        let wheel = r#"{"what":"up","row":0,"col":0}"#;
        assert_eq!(mouse(wheel, sgr).unwrap(), "\x1b[<64;1;1M");
        assert_eq!(mouse(wheel, ""), None, "the terminal's own history");
        assert_eq!(
            mouse(wheel, "\x1b[?1049h").unwrap(),
            "\x1b[A\x1b[A\x1b[A",
            "a pager scrolls"
        );
        let far = r#"{"what":"press","row":0,"col":300,"button":0}"#;
        assert_eq!(mouse(far, "\x1b[?1000h").unwrap(), "");
    }
}
