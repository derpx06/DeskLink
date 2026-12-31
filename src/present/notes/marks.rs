//! A style put on, or taken off, part of a line. The line is read as letters
//! with their styles and written again, so marks always nest and close: a
//! selection may begin inside a bold word, end inside a link, or hold a mark
//! already, and no raw star is left behind.
//!
//! Offsets are chars of the line; `from` is the byte its content starts at.

use super::md::{inline_spans, Style};

/// What opens a style and what closes it: `("**", "**")`, `("[", "](url)")`.
pub(super) type Mark = (String, String);

const COLOUR: &str = "<span data-c=\"";

pub(super) fn mark(open: &str, close: &str) -> Mark {
    (open.to_string(), close.to_string())
}

/// Any colour (to take off).
pub(super) fn any_colour() -> Mark {
    mark(COLOUR, "</span>")
}

/// Any link (to take off).
pub(super) fn any_link() -> Mark {
    mark("[", "")
}

fn is(have: &Mark, asked: &Mark) -> bool {
    have == asked
        || (asked.0 == COLOUR && have.0.starts_with(COLOUR))
        || (*asked == any_link() && have.0 == "[")
}

/// Only one of them can be on a letter: a colour, a link.
fn instead(have: &Mark, asked: &Mark) -> bool {
    (asked.0.starts_with(COLOUR) && have.0.starts_with(COLOUR)) || (asked.0 == "[" && have.0 == "[")
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Letter {
    /// Where it was in the line.
    at: usize,
    c: char,
    marks: Vec<Mark>,
}

/// One mark of the line: `***` is two styles, `__` and `_` are stars written
/// another way.
fn styles(open: &str, close: &str) -> Vec<Mark> {
    match open {
        "***" => vec![mark("**", "**"), mark("*", "*")],
        "__" => vec![mark("**", "**")],
        "_" => vec![mark("*", "*")],
        _ => vec![mark(open, close)],
    }
}

fn read(line: &str, from: usize) -> Vec<Letter> {
    let mut marks: Vec<(usize, usize)> = inline_spans(line, from)
        .iter()
        .filter(|s| s.style == Style::Mark)
        .map(|s| (s.start, s.end))
        // A wiki link stays letters: its brackets are never parted.
        .filter(|(start, end)| !matches!(&line[*start..*end], "[[" | "]]"))
        .collect();
    marks.sort_unstable();
    let mut open: Vec<(usize, usize)> = Vec::new();
    let mut pairs = Vec::new();
    for (start, end) in &marks {
        let word = &line[*start..*end];
        let closes = open.last().is_some_and(|(a, b)| match &line[*a..*b] {
            "[" => word.starts_with(']'),
            "<u>" => word == "</u>",
            tag if tag.starts_with(COLOUR) => word == "</span>",
            same => same == word,
        });
        if closes {
            let (a, b) = open.pop().expect("one is open");
            pairs.push((a, b, *start, styles(&line[a..b], word)));
        } else {
            open.push((*start, *end));
        }
    }
    pairs.sort_unstable_by_key(|pair| pair.0);
    let hidden = |byte: usize| marks.iter().any(|(a, b)| (*a..*b).contains(&byte));
    line.char_indices()
        .enumerate()
        .filter(|(_, (byte, _))| !hidden(*byte))
        .map(|(at, (byte, c))| {
            let mut own: Vec<Mark> = Vec::new();
            for (_, inner, close, styles) in &pairs {
                if (*inner..*close).contains(&byte) {
                    own.extend(
                        styles
                            .iter()
                            .filter(|s| !own.contains(s))
                            .cloned()
                            .collect::<Vec<_>>(),
                    );
                }
            }
            Letter { at, c, marks: own }
        })
        .collect()
}

/// The letters as a line again, and where each one is in it. A space at the
/// edge of stars loses them ("**a **" is not bold).
fn write(letters: &mut [Letter], italic: &str) -> (String, Vec<usize>) {
    loop {
        let (out, places, edge) = write_once(letters, italic);
        let Some((at, mark)) = edge else {
            return (out, places);
        };
        letters[at].marks.retain(|m| *m != mark);
    }
}

/// [`write`], and the first space found at the edge of stars.
fn write_once(letters: &[Letter], italic: &str) -> (String, Vec<usize>, Option<(usize, Mark)>) {
    let (mut out, mut places, mut edge) = (String::new(), Vec::new(), None);
    let space = |i: Option<usize>, m: &Mark| {
        i.filter(|i| letters[*i].c.is_whitespace() && matches!(&*m.0, "**" | "*" | "~~" | "=="))
            .map(|i| (i, m.clone()))
    };
    let mut stack: Vec<Mark> = Vec::new();
    let put = |out: &mut String, word: &str| {
        out.push_str(if word == "*" { italic } else { word });
    };
    let code = |mark: &Mark| mark.0 == "`";
    for i in 0..=letters.len() {
        let want = letters.get(i).map_or(&[][..], |l| &l.marks);
        let mut keep = stack
            .iter()
            .position(|m| !want.contains(m))
            .unwrap_or(stack.len());
        // Nothing is read inside code: it is always the innermost.
        if stack.last().is_some_and(code) && want.iter().any(|m| !stack.contains(m)) {
            keep = keep.min(stack.len() - 1);
        }
        // A link is never parted by a style that ends within it.
        let run = |m: &Mark| {
            letters[i..]
                .iter()
                .take_while(|l| l.marks.contains(m))
                .count()
        };
        if let Some(link) = want.iter().find(|m| m.0 == "[" && !stack.contains(m)) {
            let ends = stack.iter().position(|m| run(m) < run(link));
            keep = keep.min(ends.unwrap_or(keep));
        }
        for m in stack.drain(keep..).rev() {
            put(&mut out, &m.1);
            edge = edge.or_else(|| space(i.checked_sub(1), &m));
        }
        let mut new: Vec<&Mark> = want.iter().filter(|m| !stack.contains(m)).collect();
        // The one that goes on longest is the outer one.
        new.sort_by_key(|m| (code(m), std::cmp::Reverse(run(m))));
        for m in new {
            put(&mut out, &m.0);
            edge = edge.or_else(|| space(Some(i), m));
            stack.push(m.clone());
        }
        places.push(out.chars().count());
        out.extend(letters.get(i).map(|l| l.c));
    }
    (out, places, edge)
}

/// The chosen letters: a web address, a tag or a wiki link is taken whole.
fn chosen(line: &str, from: usize, sel: (usize, usize)) -> (usize, usize) {
    let chars = |byte: usize| line[..byte].chars().count();
    inline_spans(line, from)
        .iter()
        .filter(|s| matches!(s.style, Style::Url | Style::Tag | Style::Wiki))
        .map(|s| (chars(s.start), chars(s.end)))
        .filter(|(a, b)| *a < sel.1 && sel.0 < *b)
        .fold(sel, |sel, (a, b)| (sel.0.min(a), sel.1.max(b)))
}

/// Whether all of `sel` has the style; `None` when there is nothing in it.
pub(super) fn has(line: &str, from: usize, sel: (usize, usize), asked: &Mark) -> Option<bool> {
    let sel = chosen(line, from, sel);
    let mut any = None;
    for letter in read(line, from) {
        if (sel.0..sel.1).contains(&letter.at) && !letter.c.is_whitespace() {
            any = Some(any.unwrap_or(true) && letter.marks.iter().any(|m| is(m, asked)));
        }
    }
    any
}

/// The line with the style on `sel`, or off it, and where `sel` is now.
pub(super) fn set(
    line: &str,
    from: usize,
    sel: (usize, usize),
    asked: &Mark,
    on: bool,
) -> (String, (usize, usize)) {
    let sel = chosen(line, from, sel);
    let table = line.trim_start().starts_with('|');
    let mut letters = read(line, from);
    let within = |l: &Letter| (sel.0..sel.1).contains(&l.at);
    for letter in letters.iter_mut().filter(|l| within(l)) {
        letter
            .marks
            .retain(|m| !(is(m, asked) || on && instead(m, asked)));
        // A cell's edge is the table's.
        if on && !(table && letter.c == '|') {
            letter.marks.push(asked.clone());
        }
    }
    let count = letters.len();
    let shown = |letters: &[Letter]| -> Vec<(char, Vec<Mark>)> {
        let of = |l: &Letter| {
            let mut marks = l.marks.clone();
            marks.retain(|_| !l.c.is_whitespace());
            marks.sort();
            (l.c, marks)
        };
        letters.iter().map(of).collect()
    };
    let wanted = shown(&letters);
    // "**a *b***" is not read as it was meant; "**a _b_**" is.
    // ponytail: italic ending inside a word right beside bold has no form that
    // is read back on both sides; it would need the phone's parser changed too.
    let (out, places) = ["*", "_"]
        .map(|italic| write(&mut letters.clone(), italic))
        .into_iter()
        .find(|(out, _)| shown(&read(out, from)) == wanted)
        .unwrap_or_else(|| write(&mut letters.clone(), "*"));
    let first = letters.iter().position(within).unwrap_or(0);
    let last = letters.iter().rposition(within).unwrap_or(first);
    let select = (places[first], places[last] + usize::from(count > 0));
    (out, select)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bold(line: &str, sel: (usize, usize)) -> String {
        let bold = mark("**", "**");
        let on = has(line, 0, sel, &bold) == Some(false);
        set(line, 0, sel, &bold, on).0
    }

    #[test]
    fn part_of_a_style_comes_off_and_a_style_grows_over_another() {
        assert_eq!(bold("a **bold** b", (4, 6)), "a bo**ld** b");
        assert_eq!(bold("a **bold** b", (0, 12)), "**a bold b**");
        assert_eq!(bold("**a** and **b**", (0, 15)), "**a and b**");
        assert_eq!(bold("a *b c* d", (4, 9)), "a _b **c**_ **d**");
        assert_eq!(bold("a [the map](x) b", (0, 6)), "**a** [**the** map](x) b");
        assert_eq!(
            bold("see https://a.io/b now", (8, 10)),
            "see **https://a.io/b** now"
        );
        assert_eq!(bold("***x***", (3, 4)), "*x*");
        assert_eq!(bold("use `a b` it", (0, 12)), "**use `a b` it**");
        assert_eq!(bold("| a | b |", (0, 9)), "| **a** | **b** |");
    }

    /// Any part of any of these lines, any style, on and off: the words stay,
    /// and the chosen letters, and no others, change.
    #[test]
    fn no_choice_leaves_raw_marks() {
        let lines = [
            "plain words here",
            "a **bold** b",
            "**a *b* c** d",
            "~~x~~ ==y z== <u>u v</u>",
            "a <span data-c=\"red\">red one</span> b",
            "go [the **big** map](https://a.io) now",
            "use `a b` and [[Other note]] #tag",
        ];
        let all = [
            mark("**", "**"),
            mark("~~", "~~"),
            mark("==", "=="),
            mark("<u>", "</u>"),
            mark("<span data-c=\"blue\">", "</span>"),
            mark("`", "`"),
        ];
        let words = |line: &str| read(line, 0).iter().map(|l| l.c).collect::<String>();
        for line in lines {
            let len = line.chars().count();
            for asked in &all {
                for a in 0..len {
                    for b in a + 1..=len {
                        let Some(had) = has(line, 0, (a, b), asked) else {
                            continue;
                        };
                        let (out, sel) = set(line, 0, (a, b), asked, !had);
                        let what = format!("{line:?} {a}..{b} {asked:?} -> {out:?}");
                        assert_eq!(words(&out), words(line), "{what}");
                        assert_eq!(has(&out, 0, sel, asked), Some(!had), "{what}");
                        let others = |line: &str| {
                            read(line, 0)
                                .iter()
                                .filter(|l| l.marks.iter().any(|m| is(m, asked)))
                                .filter(|l| !l.c.is_whitespace())
                                .count()
                        };
                        let taken = chosen(line, 0, (a, b));
                        let picked = read(line, 0)
                            .iter()
                            .filter(|l| (taken.0..taken.1).contains(&l.at))
                            .filter(|l| !l.c.is_whitespace())
                            .filter(|l| l.marks.iter().any(|m| is(m, asked)) == had)
                            .count();
                        let want = if had {
                            others(line) - picked
                        } else {
                            others(line) + picked
                        };
                        assert_eq!(others(&out), want, "only the chosen ones: {what}");
                    }
                }
            }
        }
    }
}
