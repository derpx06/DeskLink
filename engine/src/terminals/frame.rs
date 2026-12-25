//! A terminal's screen as a window draws it: rows of runs, only those that changed.

use serde_json::{json, Value};
use vt100::{Cell, Color, Screen};

use crate::present::terminals::{BACKGROUND, FOREGROUND, PALETTE};
use crate::terminal_spans::xterm;

/// Cells side by side that look the same.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Run {
    at: u16,
    /// How many cells it covers.
    cells: u16,
    text: String,
    /// Each character is one cell; else the whole text is drawn as one shape over `cells`.
    even: bool,
    look: Look,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Look {
    fg: Option<String>,
    bg: Option<String>,
    bold: bool,
    italic: bool,
    underline: bool,
}

/// What was drawn last, so only what is new is sent.
#[derive(Default)]
pub(super) struct Drawn(Vec<Vec<Run>>);

impl Drawn {
    /// The rows of `screen` that are not as they were: `[row, [[at, cells, text, even, fg, bg, bold, italic, underline]…]]`.
    pub(super) fn changed(&mut self, screen: &Screen) -> Vec<Value> {
        let (rows, _) = screen.size();
        let now: Vec<Vec<Run>> = (0..rows).map(|row| runs(screen, row)).collect();
        let changed = now
            .iter()
            .enumerate()
            .filter(|(row, runs)| self.0.get(*row) != Some(runs))
            .map(|(row, runs)| {
                let runs: Vec<Value> = runs
                    .iter()
                    .map(|run| {
                        let look = &run.look;
                        json!([
                            run.at,
                            run.cells,
                            run.text,
                            run.even,
                            look.fg,
                            look.bg,
                            look.bold,
                            look.italic,
                            look.underline
                        ])
                    })
                    .collect();
                json!([row, runs])
            })
            .collect();
        self.0 = now;
        changed
    }
}

fn runs(screen: &Screen, row: u16) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    for col in 0..screen.size().1 {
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
        let look = look(cell);
        // Nothing to draw: an empty cell on the ground.
        if text == " " && look.bg.is_none() && !look.underline {
            continue;
        }
        let even = !cell.is_wide() && text.chars().count() == 1;
        match runs.last_mut() {
            Some(last) if last.even && even && last.look == look && last.at + last.cells == col => {
                last.text.push_str(text);
                last.cells += 1;
            }
            _ => runs.push(Run {
                at: col,
                cells: 1 + u16::from(cell.is_wide()),
                text: text.into(),
                even,
                look,
            }),
        }
    }
    runs
}

fn look(cell: &Cell) -> Look {
    let (mut fg, mut bg) = (colour(cell.fgcolor()), colour(cell.bgcolor()));
    if cell.inverse() {
        (fg, bg) = (
            Some(bg.unwrap_or_else(|| BACKGROUND.into())),
            Some(fg.unwrap_or_else(|| FOREGROUND.into())),
        );
    }
    if cell.dim() {
        fg = Some(halfway(
            fg.as_deref().unwrap_or(FOREGROUND),
            bg.as_deref().unwrap_or(BACKGROUND),
        ));
    }
    Look {
        fg,
        bg,
        bold: cell.bold(),
        italic: cell.italic(),
        underline: cell.underline(),
    }
}

/// None: the terminal's own.
fn colour(color: Color) -> Option<String> {
    let (r, g, b) = match color {
        Color::Default => return None,
        Color::Idx(i) if i < 16 => return Some(PALETTE[usize::from(i)].into()),
        Color::Idx(i) => xterm(i),
        Color::Rgb(r, g, b) => (r, g, b),
    };
    Some(format!("#{r:02x}{g:02x}{b:02x}"))
}

fn halfway(a: &str, b: &str) -> String {
    let part = |hex: &str, at: usize| {
        hex.get(at..at + 2)
            .and_then(|two| u8::from_str_radix(two, 16).ok())
            .unwrap_or(0)
    };
    let mix = |at| part(a, at).midpoint(part(b, at));
    format!("#{:02x}{:02x}{:02x}", mix(1), mix(3), mix(5))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(drawn: &mut Drawn, parser: &vt100::Parser) -> String {
        json!(drawn.changed(parser.screen())).to_string()
    }

    #[test]
    fn a_row_is_runs_of_one_look_and_is_told_once() {
        let mut parser = vt100::Parser::new(2, 20, 0);
        parser.process("ab \x1b[1;31mred\x1b[0m\r\n\x1b[7mx\x1b[0m 漢e\u{301}".as_bytes());
        let mut drawn = Drawn::default();
        assert_eq!(
            told(&mut drawn, &parser),
            r##"[[0,[[0,2,"ab",true,null,null,false,false,false],[3,3,"red",true,"#ff6b6b",null,true,false,false]]],[1,[[0,1,"x",true,"#0e0f11","#d9dbe0",false,false,false],[2,2,"漢",false,null,null,false,false,false],[4,1,"é",false,null,null,false,false,false]]]]"##
        );
        assert_eq!(told(&mut drawn, &parser), "[]", "nothing new");
        parser.process(b"\x1b[2;1Hy");
        assert!(told(&mut drawn, &parser).starts_with(r#"[[1,"#));
    }

    #[test]
    fn a_dim_word_is_between_its_colour_and_the_ground() {
        assert_eq!(halfway("#ffffff", "#000000"), "#7f7f7f");
        assert_eq!(colour(Color::Idx(196)).as_deref(), Some("#ff0000"));
    }
}
