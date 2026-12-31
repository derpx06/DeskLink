//! A terminal screen row as coloured spans, for the Terminals page's preview
//! cards. The bytes a program wrote have already been through the session's
//! screen model (`vt100`), which acts on every escape sequence and keeps only
//! what a cell can hold; so what reaches here is text plus the colour, bold,
//! italic, underline and dim of each cell, never a control sequence, a link
//! or an image, and nothing in it can be run or fetched. No GTK in here.

use crate::window::ui_kit::{accent, tokens};

/// Longest line a preview keeps (characters; more is cut with an ellipsis).
pub(crate) const MAX_LINE_CHARS: usize = 120;

/// A colour a cell asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tint {
    /// One of the 16 palette colours (`dl_ansi_N`).
    Ansi(u8),
    Rgb(u8, u8, u8),
    /// A shell prompt the program did not colour: accented by the page.
    Prompt,
}

/// A run of cells that look the same.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Span {
    pub(crate) text: String,
    pub(crate) fg: Option<Tint>,
    pub(crate) bold: bool,
    pub(crate) italic: bool,
    pub(crate) underline: bool,
    pub(crate) dim: bool,
}

impl Span {
    fn same_look(&self, other: &Span) -> bool {
        (self.fg, self.bold, self.italic, self.underline, self.dim)
            == (
                other.fg,
                other.bold,
                other.italic,
                other.underline,
                other.dim,
            )
    }
}

/// The xterm 256-colour cube and grey ramp, for indexes 16 to 255.
pub(crate) fn xterm(index: u8) -> (u8, u8, u8) {
    const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
    match index {
        16..=231 => {
            let i = index - 16;
            (
                LEVELS[usize::from(i / 36)],
                LEVELS[usize::from(i / 6 % 6)],
                LEVELS[usize::from(i % 6)],
            )
        }
        232..=255 => {
            let grey = 8 + 10 * (index - 232);
            (grey, grey, grey)
        }
        _ => (0, 0, 0),
    }
}

fn tint_of(color: vt100::Color) -> Option<Tint> {
    match color {
        vt100::Color::Default => None,
        vt100::Color::Idx(i) if i < 16 => Some(Tint::Ansi(i)),
        vt100::Color::Idx(i) => {
            let (r, g, b) = xterm(i);
            Some(Tint::Rgb(r, g, b))
        }
        vt100::Color::Rgb(r, g, b) => Some(Tint::Rgb(r, g, b)),
    }
}

/// Row `row` of `screen` as spans: trailing blanks dropped, at most
/// `max_chars` characters (then an ellipsis). A cell with nothing in it is a
/// space, the second half of a wide character is skipped.
pub(crate) fn row_spans(screen: &vt100::Screen, row: u16, max_chars: usize) -> Vec<Span> {
    let (_, cols) = screen.size();
    let mut spans: Vec<Span> = Vec::new();
    let mut count = 0;
    for col in 0..cols {
        let Some(cell) = screen.cell(row, col) else {
            break;
        };
        if cell.is_wide_continuation() {
            continue;
        }
        let text = if cell.has_contents() {
            cell.contents()
        } else {
            " "
        };
        let look = Span {
            text: String::new(),
            fg: tint_of(cell.fgcolor()),
            bold: cell.bold(),
            italic: cell.italic(),
            underline: cell.underline(),
            dim: cell.dim(),
        };
        match spans.last_mut() {
            Some(last) if last.same_look(&look) => last.text.push_str(text),
            _ => spans.push(Span {
                text: text.to_string(),
                ..look
            }),
        }
        count += text.chars().count();
    }
    trim_end(&mut spans);
    cap(&mut spans, max_chars, count);
    spans
}

/// Drops trailing whitespace, and spans left empty by it.
fn trim_end(spans: &mut Vec<Span>) {
    while let Some(last) = spans.last_mut() {
        let kept = last.text.trim_end().len();
        last.text.truncate(kept);
        if last.text.is_empty() {
            spans.pop();
        } else {
            break;
        }
    }
}

/// Cuts the spans to `max` characters in all, the last one ending in "…".
fn cap(spans: &mut Vec<Span>, max: usize, _count: usize) {
    let mut left = max;
    let mut cut_at = None;
    for (at, span) in spans.iter_mut().enumerate() {
        let chars = span.text.chars().count();
        if chars <= left {
            left -= chars;
            continue;
        }
        span.text = span.text.chars().take(left.saturating_sub(1)).collect();
        span.text.push('\u{2026}');
        cut_at = Some(at);
        break;
    }
    if let Some(at) = cut_at {
        spans.truncate(at + 1);
    }
}

/// The spans' words, without any look.
pub(crate) fn plain(spans: &[Span]) -> String {
    spans.iter().map(|span| span.text.as_str()).collect()
}

/// Whether a line is a shell prompt waiting (ends in `$ # % >`, or the
/// fancy prompts' arrows).
pub(crate) fn is_prompt(line: &str) -> bool {
    line.trim_end()
        .ends_with(['$', '#', '%', '>', '\u{276f}', '\u{279c}'])
}

/// A prompt line the program drew in no colour gets the prompt's accent.
pub(crate) fn accent_prompt(spans: &mut [Span]) {
    if is_prompt(&plain(spans)) && spans.iter().all(|span| span.fg.is_none()) {
        for span in spans {
            span.fg = Some(Tint::Prompt);
        }
    }
}

/// The last `count` lines that have something in them, skipping the blank
/// rows under the cursor (a blank line between two others is kept).
pub(crate) fn tail(mut rows: Vec<Vec<Span>>, count: usize) -> Vec<Vec<Span>> {
    while rows.last().is_some_and(|row| row.is_empty()) {
        rows.pop();
    }
    let skip = rows.len().saturating_sub(count);
    rows.drain(..skip);
    rows
}

/// `#rrggbb` of `tint` on the terminal's dark ground: palette colours from
/// the tokens; an exact colour the program chose is lightened until it reads
/// (4.5:1), so a "black" on the preview's dark panel is never lost.
pub(crate) fn hex(tint: Tint) -> String {
    let ground = accent::parse_hex(token("dl_terminal_bg"));
    match tint {
        Tint::Ansi(i) => token(&format!("dl_ansi_{}", i.min(15))).to_string(),
        Tint::Prompt => token("dl_terminal_prompt").to_string(),
        Tint::Rgb(r, g, b) => {
            let own = [r, g, b].map(|c| f64::from(c) / 255.0);
            let mut t = 0.0;
            while t < 1.0 && accent::contrast(mix(own, t), ground) < 4.5 {
                t += 0.05;
            }
            accent::to_hex(mix(own, t.min(1.0)))
        }
    }
}

fn mix(from: [f64; 3], t: f64) -> [f64; 3] {
    from.map(|c| c + (1.0 - c) * t)
}

fn token(name: &str) -> &'static str {
    tokens::value(name, true, false).unwrap_or("#d9dbe0")
}

/// Pango markup for one line: each span a `<span>` with its colour (not in
/// high contrast, `colour: false`: plain text) and its bold, italic,
/// underline and dim. The words are escaped.
pub(crate) fn markup(spans: &[Span], colour: bool) -> String {
    let mut out = String::new();
    for span in spans {
        let mut attrs = String::new();
        if colour {
            if let Some(tint) = span.fg {
                attrs.push_str(&format!(" foreground=\"{}\"", hex(tint)));
            }
        }
        if span.bold {
            attrs.push_str(" weight=\"bold\"");
        }
        if span.italic {
            attrs.push_str(" style=\"italic\"");
        }
        if span.underline {
            attrs.push_str(" underline=\"single\"");
        }
        if span.dim {
            attrs.push_str(" alpha=\"65%\"");
        }
        let text = escape(&span.text);
        if attrs.is_empty() {
            out.push_str(&text);
        } else {
            out.push_str(&format!("<span{attrs}>{text}</span>"));
        }
    }
    out
}

fn escape(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '&' => "&amp;".to_string(),
            '<' => "&lt;".to_string(),
            '>' => "&gt;".to_string(),
            c if c.is_control() => " ".to_string(),
            c => c.to_string(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(bytes: &[u8]) -> vt100::Parser {
        let mut parser = vt100::Parser::new(6, 40, 0);
        parser.process(bytes);
        parser
    }

    fn span(text: &str, fg: Option<Tint>) -> Span {
        Span {
            text: text.into(),
            fg,
            ..Span::default()
        }
    }

    /// SGR colours become spans, literally; the reset ends a colour.
    #[test]
    fn sgr_colours_become_spans() {
        let p = screen(b"\x1b[31mred\x1b[0m plain \x1b[1;92mbold green\x1b[0m");
        let spans = row_spans(p.screen(), 0, 120);
        assert_eq!(
            spans,
            vec![
                span("red", Some(Tint::Ansi(1))),
                span(" plain ", None),
                Span {
                    bold: true,
                    ..span("bold green", Some(Tint::Ansi(10)))
                },
            ]
        );
    }

    /// 256-colour and true-colour map to exact colours; the cube and grey ramp.
    #[test]
    fn extended_colours_are_exact() {
        let p = screen(b"\x1b[38;5;196ma\x1b[38;5;244mb\x1b[38;5;9mc\x1b[38;2;1;2;3md");
        let spans = row_spans(p.screen(), 0, 120);
        let fgs: Vec<_> = spans.iter().map(|s| s.fg).collect();
        assert_eq!(
            fgs,
            vec![
                Some(Tint::Rgb(255, 0, 0)),
                Some(Tint::Rgb(128, 128, 128)),
                Some(Tint::Ansi(9)),
                Some(Tint::Rgb(1, 2, 3)),
            ]
        );
    }

    /// Everything that is not a colour is acted on by the screen model and
    /// leaves no trace: a title, a link, a cursor move, a clear.
    #[test]
    fn other_control_sequences_leave_only_words() {
        let p = screen(
            b"\x1b]0;evil title\x07\x1b]8;;http://evil.example\x07link\x1b]8;;\x07 \x1b[2Jok\x1b[?25l\x1b[6n\x1b_apc\x1b\\!",
        );
        let all: Vec<String> = (0..6)
            .map(|r| plain(&row_spans(p.screen(), r, 120)))
            .collect();
        let text = all.join("|");
        assert!(!text.contains('\x1b') && !text.contains("evil") && !text.contains("http"));
        assert!(text.contains("ok"), "{text:?}");
    }

    #[test]
    fn trailing_blanks_go_and_a_long_line_is_cut() {
        let p = screen(b"hi     ");
        assert_eq!(row_spans(p.screen(), 0, 120), vec![span("hi", None)]);
        assert_eq!(row_spans(p.screen(), 3, 120), Vec::<Span>::new());
        let p = screen(b"\x1b[32mabcdefghij\x1b[0mklmnop");
        let spans = row_spans(p.screen(), 0, 12);
        assert_eq!(plain(&spans), "abcdefghijk\u{2026}");
        assert_eq!(spans.len(), 2);
        let spans = row_spans(p.screen(), 0, 5);
        assert_eq!(spans, vec![span("abcd\u{2026}", Some(Tint::Ansi(2)))]);
    }

    /// Only the last lines with something in them are kept; blank rows under
    /// the cursor are not lines.
    #[test]
    fn the_tail_is_the_last_lines_with_words() {
        let row = |t: &str| vec![span(t, None)];
        let rows = vec![row("a"), row("b"), vec![], row("c"), vec![], vec![]];
        let kept: Vec<String> = tail(rows.clone(), 3).iter().map(|r| plain(r)).collect();
        assert_eq!(kept, ["b", "", "c"]);
        assert_eq!(tail(rows, 10).len(), 4);
        assert!(tail(vec![vec![], vec![]], 5).is_empty());
    }

    #[test]
    fn an_uncoloured_prompt_is_accented_and_a_coloured_one_is_left() {
        let mut plain_prompt = vec![span("me@host ~ $", None)];
        accent_prompt(&mut plain_prompt);
        assert_eq!(plain_prompt[0].fg, Some(Tint::Prompt));
        let mut coloured = vec![span("me@host", Some(Tint::Ansi(2))), span(" $", None)];
        accent_prompt(&mut coloured);
        assert_eq!(coloured[1].fg, None);
        let mut output = vec![span("test result: ok", None)];
        accent_prompt(&mut output);
        assert_eq!(output[0].fg, None);
    }

    /// Markup: colours from the palette tokens, escaped words, no colour at
    /// all in high contrast.
    #[test]
    fn markup_is_escaped_and_high_contrast_is_plain() {
        let spans = vec![
            Span {
                bold: true,
                ..span("a<b & c", Some(Tint::Ansi(1)))
            },
            span(" ok", None),
        ];
        assert_eq!(
            markup(&spans, true),
            "<span foreground=\"#ff7b72\" weight=\"bold\">a&lt;b &amp; c</span> ok"
        );
        assert_eq!(
            markup(&spans, false),
            "<span weight=\"bold\">a&lt;b &amp; c</span> ok"
        );
        assert_eq!(markup(&[span("\x1b[31m", None)], true), " [31m");
    }

    /// Every palette colour, the prompt, and any colour a program picks reads
    /// at 4.5:1 on the preview's dark panel; a black becomes a lighter one.
    #[test]
    fn every_colour_reads_on_the_dark_panel() {
        let ground = accent::parse_hex(token("dl_terminal_bg"));
        let mut tints: Vec<Tint> = (0..16).map(Tint::Ansi).collect();
        tints.push(Tint::Prompt);
        tints.extend(
            [
                (0, 0, 0),
                (0, 0, 128),
                (40, 40, 40),
                (255, 0, 0),
                (255, 255, 255),
            ]
            .map(|(r, g, b)| Tint::Rgb(r, g, b)),
        );
        for tint in tints {
            let ratio = accent::contrast(accent::parse_hex(&hex(tint)), ground);
            assert!(ratio >= 4.5, "{tint:?} is {ratio:.2}:1");
        }
        assert_eq!(hex(Tint::Rgb(255, 255, 255)), "#ffffff");
        assert_ne!(hex(Tint::Rgb(0, 0, 0)), "#000000");
    }

    #[test]
    fn xterm_ramp_ends() {
        assert_eq!(xterm(16), (0, 0, 0));
        assert_eq!(xterm(231), (255, 255, 255));
        assert_eq!(xterm(232), (8, 8, 8));
        assert_eq!(xterm(255), (238, 238, 238));
    }
}
