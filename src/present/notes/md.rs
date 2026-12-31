//! The Markdown logic of the Notes editor, as pure functions over text: what a
//! line is, which ranges of it are styled, the edits the toolbar and the keys
//! make, and what is read out of the text (tags, tasks, highlights, links,
//! headings, counts). A note stays plain text; nothing here is stored or sent.
//!
//! Offsets in an [`Edit`] and in the `sel`/`caret` arguments are char offsets
//! (what GtkTextBuffer counts); the byte offsets of a [`Span`] are within one
//! line (what `iter_at_line_index` takes).
//!
//! Sibling edges: `marks` (a style on part of a line).

use super::marks;
use crate::device_links::notes::parse_ref;

/// A note larger than this is shown as plain text (no live styling).
pub(crate) const STYLE_LIMIT: usize = 200_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LineKind {
    Text,
    Heading(u8),
    Quote,
    Bullet,
    Numbered,
    Task {
        done: bool,
    },
    Rule,
    /// The line with the three backticks.
    Fence,
    /// A line inside a fenced block.
    Code,
    Table,
    /// `> [!kind] text`: an index into [`CALLOUTS`].
    Callout(u8),
    /// The `<summary>..</summary>` line of a toggle.
    Summary,
    /// The `<details>` and `</details>` lines of a toggle.
    DetailsEdge,
}

/// The inline colour names the phone writes (`<span data-c="red">`); the
/// editor maps each to a theme token.
pub(crate) const COLOURS: [&str; 6] = ["red", "orange", "yellow", "green", "blue", "purple"];

/// The callout kinds (`> [!note]`), as the phone writes them.
pub(crate) const CALLOUTS: [&str; 5] = ["note", "tip", "warning", "important", "danger"];

/// `> [!kind]` or `> [!kind] text` (strictly, at the line's start).
fn callout_kind(line: &str) -> Option<u8> {
    CALLOUTS
        .iter()
        .position(|kind| {
            let tag = format!("> [!{kind}]");
            line == tag || (line.starts_with(&format!("{tag} ")) && line.len() > tag.len() + 1)
        })
        .map(|i| i as u8)
}

fn is_summary(line: &str) -> bool {
    line.len() >= "<summary></summary>".len()
        && line.starts_with("<summary>")
        && line.ends_with("</summary>")
}

/// Marks the lines of every well-formed toggle (`<details>`, a summary line,
/// the body, `</details>`, each alone on its line, the phone's rule); any
/// other `<details>` stays text.
fn mark_toggles(lines: &[&str], kinds: &mut [LineKind]) {
    let mut open: Vec<usize> = Vec::new();
    for at in 0..lines.len() {
        if kinds[at] != LineKind::Text {
            continue;
        }
        match lines[at] {
            "<details>" => open.push(at),
            "</details>" => {
                if let Some(first) = open.pop() {
                    if first + 1 < at && is_summary(lines[first + 1]) {
                        kinds[first] = LineKind::DetailsEdge;
                        kinds[first + 1] = LineKind::Summary;
                        kinds[at] = LineKind::DetailsEdge;
                    }
                }
            }
            _ => {}
        }
    }
}

impl LineKind {
    fn is_list(self) -> bool {
        matches!(self, Self::Bullet | Self::Numbered | Self::Task { .. })
    }
}

/// The kind of every line (fences make the lines between them code).
pub(crate) fn line_kinds(text: &str) -> Vec<LineKind> {
    let mut inside = false;
    let lines: Vec<&str> = text.split('\n').collect();
    let mut kinds: Vec<LineKind> = lines
        .iter()
        .map(|line| {
            let trimmed = line.trim_start();
            if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
                inside = !inside;
                LineKind::Fence
            } else if inside {
                LineKind::Code
            } else {
                classify(line)
            }
        })
        .collect();
    mark_toggles(&lines, &mut kinds);
    kinds
}

fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start_matches([' ', '\t']).len()
}

/// The kind of one line outside any fence.
pub(crate) fn classify(line: &str) -> LineKind {
    let hashes = line.chars().take_while(|c| *c == '#').count();
    if (1..=6).contains(&hashes) && line[hashes..].starts_with(' ') {
        return LineKind::Heading(hashes as u8);
    }
    let indent = indent_of(line);
    let rest = &line[indent..];
    let compact: String = rest.chars().filter(|c| *c != ' ').collect();
    let first = compact.chars().next();
    if compact.len() >= 3
        && matches!(first, Some('-' | '*' | '_'))
        && compact.chars().all(|c| Some(c) == first)
    {
        return LineKind::Rule;
    }
    if let Some(kind) = callout_kind(line) {
        return LineKind::Callout(kind);
    }
    if rest.starts_with('>') {
        return LineKind::Quote;
    }
    for marker in ["- ", "* ", "+ "] {
        if let Some(after) = rest.strip_prefix(marker) {
            for (mark, done) in [("[ ]", false), ("[x]", true), ("[X]", true)] {
                if let Some(tail) = after.strip_prefix(mark) {
                    if tail.is_empty() || tail.starts_with(' ') {
                        return LineKind::Task { done };
                    }
                }
            }
            return LineKind::Bullet;
        }
    }
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    if (1..=9).contains(&digits)
        && (rest[digits..].starts_with(". ") || rest[digits..].starts_with(") "))
    {
        return LineKind::Numbered;
    }
    if rest.starts_with('|') {
        return LineKind::Table;
    }
    LineKind::Text
}

/// Bytes of a line taken by its marker (indent included).
pub(crate) fn prefix_len(line: &str, kind: LineKind) -> usize {
    let indent = indent_of(line);
    match kind {
        LineKind::Heading(level) => level as usize + 1,
        LineKind::Quote => indent + 1 + usize::from(line[indent + 1..].starts_with(' ')),
        LineKind::Callout(_) => 2,
        LineKind::Summary => "<summary>".len(),
        LineKind::Bullet => indent + 2,
        LineKind::Task { .. } => {
            let after = indent + 2 + 3;
            after + usize::from(line[after..].starts_with(' '))
        }
        LineKind::Numbered => {
            indent
                + line[indent..]
                    .chars()
                    .take_while(char::is_ascii_digit)
                    .count()
                + 2
        }
        _ => 0,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Style {
    Bold,
    Italic,
    Strike,
    Code,
    Highlight,
    Underline,
    /// An index into [`COLOURS`].
    Colour(u8),
    Link,
    Url,
    Wiki,
    Tag,
    /// Syntax: the stars, the backticks, the brackets.
    Mark,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Span {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) style: Style,
    /// The link target, the wiki title, the tag name.
    pub(crate) data: Option<String>,
}

impl Span {
    fn new(start: usize, end: usize, style: Style) -> Self {
        Self {
            start,
            end,
            style,
            data: None,
        }
    }
    fn with(mut self, data: &str) -> Self {
        self.data = Some(data.to_string());
        self
    }
}

/// The inline styles of `line` from byte `from`, outer ranges first.
pub(crate) fn inline_spans(line: &str, from: usize) -> Vec<Span> {
    let mut out = Vec::new();
    parse(line, from, line.len(), &mut out, 0);
    out.sort_by_key(|s| (s.start, std::cmp::Reverse(s.end)));
    out
}

fn char_at(line: &str, i: usize) -> Option<char> {
    line.get(i..).and_then(|rest| rest.chars().next())
}

fn char_before(line: &str, i: usize) -> Option<char> {
    line.get(..i).and_then(|head| head.chars().next_back())
}

const URL_END: &[char] = &[
    '.', ',', ';', ':', '!', '?', ')', ']', '}', '\'', '"', '*', '_', '~',
];

fn parse(line: &str, lo: usize, hi: usize, out: &mut Vec<Span>, depth: u8) {
    if depth > 4 {
        return;
    }
    let mut i = lo;
    while i < hi {
        let rest = &line[i..hi];
        let step = char_at(line, i).map_or(1, char::len_utf8);
        let first = rest.as_bytes()[0];
        match first {
            b'`' => {
                if let Some(len) = rest[1..].find('`').filter(|len| *len > 0) {
                    let end = i + len + 2;
                    out.push(Span::new(i, end, Style::Code));
                    out.push(Span::new(i, i + 1, Style::Mark));
                    out.push(Span::new(end - 1, end, Style::Mark));
                    i = end;
                    continue;
                }
            }
            b'[' => {
                if let Some(end) = wiki_or_link(line, i, hi, out, depth) {
                    i = end;
                    continue;
                }
            }
            b'h' | b'H' => {
                let boundary = i == lo
                    || char_before(line, i)
                        .is_some_and(|c| c.is_whitespace() || c == '(' || c == '<');
                let bytes = rest.as_bytes();
                let is = |p: &str| {
                    bytes.len() > p.len() && bytes[..p.len()].eq_ignore_ascii_case(p.as_bytes())
                };
                if boundary && (is("http://") || is("https://")) {
                    let raw = rest
                        .split(|c: char| c.is_whitespace() || c == '<' || c == '>')
                        .next();
                    let url = raw.unwrap_or("").trim_end_matches(URL_END);
                    let after = url.split_once("://").map_or("", |(_, tail)| tail);
                    if !after.is_empty() {
                        out.push(Span::new(i, i + url.len(), Style::Url).with(url));
                        i += url.len();
                        continue;
                    }
                }
            }
            b'#' => {
                let boundary =
                    i == lo || char_before(line, i).is_some_and(|c| c.is_whitespace() || c == '(');
                if boundary {
                    let name: String = rest[1..]
                        .chars()
                        .take_while(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '/'))
                        .collect();
                    let name = name.trim_end_matches(['-', '/']);
                    if !name.is_empty()
                        && name.chars().any(|c| !c.is_ascii_digit())
                        && name.chars().count() <= 50
                    {
                        let end = i + 1 + name.len();
                        out.push(Span::new(i, end, Style::Tag).with(&name.to_lowercase()));
                        i = end;
                        continue;
                    }
                }
            }
            b'<' => {
                if let Some(end) = html_mark(line, i, hi, out, depth) {
                    i = end;
                    continue;
                }
            }
            b'*' | b'_' | b'~' | b'=' => {
                if let Some(end) = emphasis(line, i, hi, out, depth) {
                    i = end;
                    continue;
                }
                // An unclosed run of marks is skipped whole.
                let run = rest.bytes().take_while(|b| *b == first).count();
                i += run;
                continue;
            }
            _ => {}
        }
        i += step;
    }
}

/// `<u>..</u>` and `<span data-c="name">..</span>` (how the phone writes an
/// underline and a colour); the tags are marks, the text between them styled.
fn html_mark(line: &str, i: usize, hi: usize, out: &mut Vec<Span>, depth: u8) -> Option<usize> {
    let rest = &line[i..hi];
    let (open_len, close, style, name) = if rest.starts_with("<u>") {
        (3, "</u>", Some(Style::Underline), None)
    } else {
        let after = rest.strip_prefix("<span data-c=\"")?;
        let name: String = after.chars().take_while(char::is_ascii_lowercase).collect();
        if name.is_empty() || !after[name.len()..].starts_with("\">") {
            return None;
        }
        let known = COLOURS.iter().position(|c| *c == name);
        (
            "<span data-c=\"".len() + name.len() + 2,
            "</span>",
            known.map(|n| Style::Colour(n as u8)),
            Some(name),
        )
    };
    let inner = i + open_len;
    let close_at = inner + line[inner..hi].find(close).filter(|n| *n > 0)?;
    let end = close_at + close.len();
    if let Some(style) = style {
        let mut span = Span::new(i, end, style);
        span.data = name;
        out.push(span);
    }
    out.push(Span::new(i, inner, Style::Mark));
    out.push(Span::new(close_at, end, Style::Mark));
    parse(line, inner, close_at, out, depth + 1);
    Some(end)
}

fn wiki_or_link(line: &str, i: usize, hi: usize, out: &mut Vec<Span>, depth: u8) -> Option<usize> {
    let rest = &line[i..hi];
    if let Some(after) = rest.strip_prefix("[[") {
        let len = after.find("]]")?;
        let inner = &after[..len];
        if inner.trim().is_empty() || inner.contains(['[', ']', '\n']) {
            return None;
        }
        let end = i + 2 + len + 2;
        out.push(Span::new(i, end, Style::Wiki).with(inner.trim()));
        out.push(Span::new(i, i + 2, Style::Mark));
        out.push(Span::new(end - 2, end, Style::Mark));
        return Some(end);
    }
    let close = rest.find(']')?;
    let text = &rest[1..close];
    if text.is_empty() || text.contains('[') || !rest[close + 1..].starts_with('(') {
        return None;
    }
    let mut nest = 1;
    let paren = rest[close + 2..].char_indices().find_map(|(i, c)| {
        match c {
            '(' => nest += 1,
            ')' => nest -= 1,
            _ => {}
        }
        (nest == 0).then_some(close + 2 + i)
    })?;
    let url = rest[close + 2..paren].trim();
    if url.is_empty() {
        return None;
    }
    out.push(Span::new(i + 1, i + close, Style::Link).with(url));
    out.push(Span::new(i, i + 1, Style::Mark));
    out.push(Span::new(i + close, i + paren + 1, Style::Mark));
    parse(line, i + 1, i + close, out, depth + 1);
    Some(i + paren + 1)
}

fn emphasis(line: &str, i: usize, hi: usize, out: &mut Vec<Span>, depth: u8) -> Option<usize> {
    let rest = &line[i..hi];
    let (delim, styles): (&str, &[Style]) = [
        ("***", &[Style::Bold, Style::Italic][..]),
        ("**", &[Style::Bold][..]),
        ("__", &[Style::Bold][..]),
        ("~~", &[Style::Strike][..]),
        ("==", &[Style::Highlight][..]),
        ("*", &[Style::Italic][..]),
        ("_", &[Style::Italic][..]),
    ]
    .into_iter()
    .find(|(d, _)| rest.starts_with(d))?;
    let inner = i + delim.len();
    if char_at(line, inner).is_none_or(char::is_whitespace) || inner >= hi {
        return None;
    }
    if delim == "_" && char_before(line, i).is_some_and(char::is_alphanumeric) {
        return None;
    }
    let mut from = inner;
    while let Some(found) = line[from..hi].find(delim) {
        let close = from + found;
        from = close + 1;
        let single = delim.len() == 1;
        let lonely =
            !single || (!line[close + 1..hi].starts_with(delim) && !line[..close].ends_with(delim));
        let prev_ok = close > inner && char_before(line, close).is_some_and(|c| !c.is_whitespace());
        let next_ok = delim != "_" || char_at(line, close + 1).is_none_or(|c| !c.is_alphanumeric());
        if lonely && prev_ok && next_ok {
            let end = close + delim.len();
            for style in styles {
                out.push(Span::new(i, end, *style));
            }
            out.push(Span::new(i, inner, Style::Mark));
            out.push(Span::new(close, end, Style::Mark));
            parse(line, inner, close, out, depth + 1);
            return Some(end);
        }
    }
    None
}

/// The link, wiki link or URL under byte `at` of a line.
pub(crate) fn link_at(line: &str, at: usize) -> Option<Span> {
    let kind = classify(line);
    if matches!(kind, LineKind::Code | LineKind::Fence) {
        return None;
    }
    inline_spans(line, prefix_len(line, kind))
        .into_iter()
        .find(|s| {
            matches!(s.style, Style::Link | Style::Url | Style::Wiki)
                && (s.start..s.end).contains(&at)
        })
}

/// A link target only these kinds of address are opened.
pub(crate) fn safe_url(url: &str) -> Option<String> {
    let lower = url.to_ascii_lowercase();
    let ok = ["http://", "https://", "mailto:"]
        .iter()
        .any(|p| lower.starts_with(p));
    (ok && url.len() <= 2048 && !url.chars().any(char::is_control)).then(|| url.to_string())
}

// ── Edits ──────────────────────────────────────────────────────────────────

/// Replace the chars `start..end` of the text with `text`, then select
/// `select` (char offsets in the new text).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Edit {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) text: String,
    pub(crate) select: (usize, usize),
}

/// The text after an edit (tests, and the preview of a replace).
#[cfg(test)]
pub(crate) fn apply(text: &str, edit: &Edit) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out: String = chars[..edit.start].iter().collect();
    out.push_str(&edit.text);
    out.extend(&chars[edit.end..]);
    out
}

struct Doc<'a> {
    lines: Vec<&'a str>,
    /// The char offset each line starts at.
    starts: Vec<usize>,
}

impl<'a> Doc<'a> {
    fn new(text: &'a str) -> Self {
        let lines: Vec<&str> = text.split('\n').collect();
        let mut starts = Vec::with_capacity(lines.len());
        let mut at = 0;
        for line in &lines {
            starts.push(at);
            at += line.chars().count() + 1;
        }
        Self { lines, starts }
    }
    fn line_of(&self, offset: usize) -> usize {
        self.starts
            .partition_point(|s| *s <= offset)
            .saturating_sub(1)
    }
    fn end_of(&self, line: usize) -> usize {
        self.starts[line] + self.lines[line].chars().count()
    }
    /// The lines a selection touches (a selection ending at a line's start
    /// does not touch that line).
    fn range(&self, sel: (usize, usize)) -> (usize, usize) {
        let first = self.line_of(sel.0);
        let mut last = self.line_of(sel.1.max(sel.0));
        if sel.1 > sel.0 && last > first && self.starts[last] == sel.1 {
            last -= 1;
        }
        (first, last)
    }
    fn replace(&self, first: usize, last: usize, new: &[String], sel: (usize, usize)) -> Edit {
        let text = new.join("\n");
        let start = self.starts[first];
        let old_len = self.end_of(last) - start;
        let new_len = text.chars().count();
        let delta = new_len as isize - old_len as isize;
        let select = if first == last {
            let shift =
                |p: usize| ((p as isize + delta).max(start as isize) as usize).min(start + new_len);
            (shift(sel.0), shift(sel.1))
        } else {
            (start, start + new_len)
        };
        Edit {
            start,
            end: self.end_of(last),
            text,
            select,
        }
    }
}

fn chars_of(text: &str, from: usize, to: usize) -> String {
    text.chars()
        .skip(from)
        .take(to.saturating_sub(from))
        .collect()
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Where a line's own words are (bytes), or `None` when it has none to style:
/// an attachment, code, a rule.
fn words_of(line: &str, kind: LineKind) -> Option<(usize, usize)> {
    let from = match kind {
        LineKind::Code | LineKind::Fence | LineKind::Rule | LineKind::DetailsEdge => return None,
        LineKind::Table if line.chars().all(|c| "|-: \t\r".contains(c)) => return None,
        LineKind::Callout(_) => line.find(']').map_or(line.len(), |at| at + 1),
        _ if parse_ref(line).is_some() => return None,
        _ => prefix_len(line, kind),
    };
    let end = if kind == LineKind::Summary {
        line.len() - "</summary>".len()
    } else {
        line.len()
    };
    Some((from, end))
}

/// Nothing changes.
fn as_it_is(sel: (usize, usize)) -> Edit {
    Edit {
        start: sel.0,
        end: sel.0,
        text: String::new(),
        select: sel,
    }
}

/// Puts a style on the chosen words of every line `sel` touches, or takes it
/// off when all of them have it (`on` says which when it is not to be found
/// out). A list's or a heading's marker, code and attachments stay as they are.
fn style(text: &str, sel: (usize, usize), mark: &marks::Mark, on: Option<bool>) -> Edit {
    let doc = Doc::new(text);
    let kinds = line_kinds(text);
    let (first, last) = doc.range(sel);
    let chosen: Vec<(usize, usize, (usize, usize), bool)> = (first..=last)
        .filter_map(|i| {
            let line = doc.lines[i];
            let (from, end) = words_of(line, kinds[i])?;
            let chars = |byte: usize| line[..byte].chars().count();
            let a = sel.0.saturating_sub(doc.starts[i]).max(chars(from));
            let b = sel.1.saturating_sub(doc.starts[i]).min(chars(end));
            let has = (a < b).then(|| marks::has(line, from, (a, b), mark))??;
            Some((i, from, (a, b), has))
        })
        .collect();
    let (Some((top, ..)), Some((bottom, ..))) = (chosen.first(), chosen.last()) else {
        return as_it_is(sel);
    };
    let on = on.unwrap_or_else(|| !chosen.iter().all(|(.., has)| *has));
    let start = doc.starts[*top];
    let (mut out, mut select) = (String::new(), None);
    let mut at = start;
    for (i, line) in doc.lines.iter().enumerate().take(*bottom + 1).skip(*top) {
        if i > *top {
            out.push('\n');
            at += 1;
        }
        let mut line = line.to_string();
        if let Some((_, from, sel, _)) = chosen.iter().find(|(line, ..)| *line == i) {
            let (new, (a, b)) = marks::set(&line, *from, *sel, mark, on);
            line = new;
            select = Some((select.map_or(at + a, |(a, _)| a), at + b));
        }
        at += line.chars().count();
        out.push_str(&line);
    }
    // Only what differs is replaced: the rest of the text is not touched.
    let old: Vec<char> = chars_of(text, start, doc.end_of(*bottom)).chars().collect();
    let new: Vec<char> = out.chars().collect();
    let same = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let tail = old[same..]
        .iter()
        .rev()
        .zip(new[same..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    Edit {
        start: start + same,
        end: start + old.len() - tail,
        text: new[same..new.len() - tail].iter().collect(),
        select: select.unwrap_or(sel),
    }
}

/// Makes the selection bold, italic… (`open`, `close`), or plain again when
/// all of it is already. With no selection the word at the caret, or an empty
/// pair with the caret inside.
pub(crate) fn toggle_wrap(text: &str, sel: (usize, usize), open: &str, close: &str) -> Edit {
    let chars: Vec<char> = text.chars().collect();
    let (mut a, mut b) = (
        sel.0.min(sel.1).min(chars.len()),
        sel.0.max(sel.1).min(chars.len()),
    );
    if a == b {
        let doc = Doc::new(text);
        let at = doc.line_of(a);
        let Some((from, _)) = words_of(doc.lines[at], line_kinds(text)[at]) else {
            return as_it_is(sel);
        };
        // Never in front of the line's marker.
        let from = doc.starts[at] + doc.lines[at][..from].chars().count();
        a = a.max(from);
        if let Some(edit) = leave_wrap(&chars, a, open, close) {
            return edit;
        }
        b = a;
        while a > from && is_word(chars[a - 1]) {
            a -= 1;
        }
        while b < chars.len() && is_word(chars[b]) {
            b += 1;
        }
        if a == b {
            let inside = a + open.chars().count();
            return Edit {
                start: a,
                end: a,
                text: format!("{open}{close}"),
                select: (inside, inside),
            };
        }
    }
    style(text, (a, b), &marks::mark(open, close), None)
}

/// The key that began a style, pressed again at the style's end: what is typed next is outside it. A pair with nothing
/// in it goes.
fn leave_wrap(chars: &[char], at: usize, open: &str, close: &str) -> Option<Edit> {
    let (open, close): (Vec<char>, Vec<char>) = (open.chars().collect(), close.chars().collect());
    let after = &chars[at..];
    // A star beside another is a mark of its own: "*" does not end "**".
    let run = |mark: char| after.iter().take_while(|c| **c == mark).count();
    if !after.starts_with(&close) || (close.len() == 1 && run(close[0]) % 2 == 0) {
        return None;
    }
    let line = chars[..at]
        .iter()
        .rposition(|c| *c == '\n')
        .map_or(0, |i| i + 1);
    let before = &chars[line..at];
    if before.ends_with(&open) {
        return Some(Edit {
            start: at - open.len(),
            end: at + close.len(),
            text: String::new(),
            select: (at - open.len(), at - open.len()),
        });
    }
    // Begun before here, with something in it: an odd number of marks.
    let begun = before
        .windows(open.len())
        .filter(|part| *part == open)
        .count();
    let ended = if open == close {
        begun / 2
    } else {
        before
            .windows(close.len())
            .filter(|part| *part == close)
            .count()
    };
    (begun > ended && (open != close || begun % 2 == 1)).then(|| Edit {
        start: at,
        end: at,
        text: String::new(),
        select: (at + close.len(), at + close.len()),
    })
}

/// Makes the caret's line a heading of `level`, or a plain line when it is
/// one of that level already (or `level` is 0).
pub(crate) fn set_heading(text: &str, caret: usize, level: u8) -> Edit {
    let doc = Doc::new(text);
    let at = doc.line_of(caret);
    let line = doc.lines[at];
    if parse_ref(line).is_some() {
        return as_it_is((caret, caret));
    }
    let kind = classify(line);
    let (current, rest) = match kind {
        LineKind::Heading(n) => (n, &line[prefix_len(line, kind)..]),
        _ => (0, line),
    };
    let new = if level == 0 || level == current {
        rest.to_string()
    } else {
        format!("{} {rest}", "#".repeat(level as usize))
    };
    doc.replace(at, at, &[new], (caret, caret))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Block {
    Quote,
    Bullet,
    Task,
}

/// Turns the lines of the selection into a quote or a list, or back to plain
/// lines when they all are one already.
pub(crate) fn toggle_block(text: &str, sel: (usize, usize), block: Block) -> Edit {
    let doc = Doc::new(text);
    let kinds = line_kinds(text);
    let (first, last) = doc.range(sel);
    let wanted = |kind: LineKind| match block {
        Block::Quote => kind == LineKind::Quote,
        Block::Bullet => kind == LineKind::Bullet,
        Block::Task => matches!(kind, LineKind::Task { .. }),
    };
    let blank = |i: usize| doc.lines[i].trim().is_empty();
    let targets: Vec<usize> = (first..=last)
        .filter(|i| !blank(*i) || first == last)
        // An attachment stays one.
        .filter(|i| parse_ref(doc.lines[*i]).is_none())
        .collect();
    let all = targets.iter().all(|i| wanted(kinds[*i]));
    let new: Vec<String> = (first..=last)
        .map(|i| {
            let line = doc.lines[i];
            if !targets.contains(&i) {
                return line.to_string();
            }
            let kind = kinds[i];
            let (indent, rest) = match kind {
                LineKind::Heading(_) => ("", &line[prefix_len(line, kind)..]),
                LineKind::Text
                | LineKind::Code
                | LineKind::Table
                | LineKind::Rule
                | LineKind::Fence => {
                    let n = indent_of(line);
                    (&line[..n], &line[n..])
                }
                _ => (&line[..indent_of(line)], &line[prefix_len(line, kind)..]),
            };
            if all {
                return format!("{indent}{rest}");
            }
            let marker = match block {
                Block::Quote => "> ".to_string(),
                Block::Bullet => "- ".to_string(),
                Block::Task => "- [ ] ".to_string(),
            };
            format!("{indent}{marker}{rest}")
        })
        .collect();
    doc.replace(first, last, &new, sel)
}

/// The link all of `sel` is in: where its words are, and its address.
fn link_around(text: &str, sel: (usize, usize)) -> Option<((usize, usize), String)> {
    let doc = Doc::new(text);
    let at = doc.line_of(sel.0);
    let line = doc.lines[at];
    let (from, _) = words_of(line, line_kinds(text)[at])?;
    let place = |byte: usize| doc.starts[at] + line[..byte].chars().count();
    inline_spans(line, from)
        .into_iter()
        .filter(|s| s.style == Style::Link)
        .map(|s| ((place(s.start), place(s.end)), s.data.unwrap_or_default()))
        .find(|((a, b), _)| *a <= sel.0 && sel.1 <= *b)
}

/// What the question for a link's address starts with: the address of the link
/// `sel` is in, or `sel` itself when it is one. And whether there is a link.
pub(crate) fn link_address(text: &str, sel: (usize, usize)) -> (String, bool) {
    let sel = (sel.0.min(sel.1), sel.0.max(sel.1));
    match link_around(text, sel) {
        Some((_, address)) => (address, true),
        None => {
            let picked = chars_of(text, sel.0, sel.1);
            (safe_url(picked.trim()).unwrap_or_default(), false)
        }
    }
}

/// Makes the chosen words a link to `address` as it was typed ("example.org"
/// is enough), or changes the link they are in; "" takes the link off. With
/// nothing chosen the address itself is put there.
pub(crate) fn set_link(text: &str, sel: (usize, usize), address: &str) -> Edit {
    let mut sel = (sel.0.min(sel.1), sel.0.max(sel.1));
    let old = link_around(text, sel);
    if let Some((words, _)) = &old {
        sel = *words;
    }
    let mut address: String = address.trim().replace(|c: char| c.is_control(), "");
    for (raw, safe) in [(" ", "%20"), ("(", "%28"), (")", "%29")] {
        address = address.replace(raw, safe);
    }
    if address.is_empty() {
        return style(text, sel, &marks::any_link(), Some(false));
    }
    let named = ["mailto:", "tel:"].iter().any(|n| address.starts_with(n));
    if !address.contains("://") && !named {
        let mail = address.contains('@') && !address.contains('/');
        address.insert_str(0, if mail { "mailto:" } else { "https://" });
    }
    if sel.0 == sel.1 {
        let doc = Doc::new(text);
        let at = doc.line_of(sel.0);
        let Some((from, _)) = words_of(doc.lines[at], line_kinds(text)[at]) else {
            return as_it_is(sel);
        };
        let start = sel
            .0
            .max(doc.starts[at] + doc.lines[at][..from].chars().count());
        let put = match address.strip_prefix("mailto:") {
            Some(who) => format!("[{who}]({address})"),
            None => address,
        };
        let end = start + put.chars().count();
        return Edit {
            start,
            end: start,
            text: put,
            select: (end, end),
        };
    }
    let mark = marks::mark("[", &format!("]({address})"));
    let mut edit = style(text, sel, &mark, Some(true));
    // What is typed next goes after the link, not over its words.
    let after: String = text
        .chars()
        .take(edit.start)
        .chain(edit.text.chars())
        .chain(text.chars().skip(edit.end))
        .skip(edit.select.1)
        .collect();
    if after.starts_with(&mark.1) {
        edit.select.1 += mark.1.chars().count();
    }
    edit.select.0 = edit.select.1;
    edit
}

/// The marks open at byte `at` of `line`, for a line break there: where the
/// break goes (a caret inside a marker, or touching the content's edge, moves
/// out of the mark), the markers that close them (inner first) and the ones
/// that open them again on the next line (outer first). Without it Enter
/// inside `**bold**` leaves `**bo` and `ld**`, both raw.
fn marks_at(line: &str, mut at: usize) -> (usize, String, String) {
    let spans = inline_spans(line, 0);
    let marks: Vec<&Span> = spans
        .iter()
        .filter(|s| {
            matches!(
                s.style,
                Style::Bold
                    | Style::Italic
                    | Style::Strike
                    | Style::Code
                    | Style::Highlight
                    | Style::Underline
                    | Style::Colour(_)
            )
        })
        .collect();
    // Where the content of a mark starts and ends (its markers are `Mark` spans at its two ends).
    let content = |s: &Span| -> Option<(usize, usize)> {
        let open = spans
            .iter()
            .find(|m| m.style == Style::Mark && m.start == s.start)?
            .end;
        let close = spans
            .iter()
            .find(|m| m.style == Style::Mark && m.end == s.end)?
            .start;
        Some((open, close))
    };
    for s in &marks {
        if let Some((open, close)) = content(s) {
            if at > s.start && at <= open {
                at = s.start;
            } else if at >= close && at < s.end {
                at = s.end;
            }
        }
    }
    let around: Vec<(&Span, usize, usize)> = marks
        .iter()
        .filter(|s| s.start < at && at < s.end)
        .filter_map(|s| content(s).map(|(open, close)| (*s, open, close)))
        .collect();
    let closes = around
        .iter()
        .rev()
        .map(|(s, _, close)| &line[*close..s.end])
        .collect();
    let opens = around
        .iter()
        .map(|(s, open, _)| &line[s.start..*open])
        .collect();
    (at, closes, opens)
}

/// What Enter does at `caret` in a list or quote: the next item (the next
/// number, an open checkbox), or, on an empty item, the end of the list.
/// `None`: Enter is a plain newline.
pub(crate) fn on_enter(text: &str, caret: usize) -> Option<Edit> {
    let doc = Doc::new(text);
    let kinds = line_kinds(text);
    let at = doc.line_of(caret);
    let (line, kind) = (doc.lines[at], kinds[at]);
    let column = caret - doc.starts[at];
    let column_byte = line
        .char_indices()
        .nth(column)
        .map_or(line.len(), |(byte, _)| byte);
    let (moved, closes, opens) = marks_at(line, column_byte);
    // Where the break goes, in characters of the whole text.
    let break_at = doc.starts[at] + line[..moved].chars().count();
    if !(kind.is_list() || kind == LineKind::Quote) {
        if closes.is_empty() && moved == column_byte {
            return None;
        }
        let to = break_at + closes.chars().count() + 1 + opens.chars().count();
        return Some(Edit {
            start: break_at,
            end: break_at,
            text: format!("{closes}\n{opens}"),
            select: (to, to),
        });
    }
    let prefix = prefix_len(line, kind);
    if column < line[..prefix].chars().count() {
        return None;
    }
    if line[prefix..].trim().is_empty() {
        // An empty item: one level out, or no list at all.
        let indent = indent_of(line);
        let new = if indent >= 2 && kind != LineKind::Quote {
            let cut = indent.min(2);
            let rest = &line[cut..];
            rest.to_string()
        } else {
            String::new()
        };
        let edit = doc.replace(at, at, &[new], (caret, caret));
        let end = edit.start + edit.text.chars().count();
        return Some(Edit {
            select: (end, end),
            ..edit
        });
    }
    let indent = &line[..indent_of(line)];
    let marker = match kind {
        LineKind::Bullet => line[indent.len()..indent.len() + 2].to_string(),
        LineKind::Task { .. } => format!("{}[ ] ", &line[indent.len()..indent.len() + 2]),
        LineKind::Numbered => {
            let n: usize = line[indent.len()..prefix - 2].parse().unwrap_or(0);
            format!("{}{}", n + 1, &line[prefix - 2..prefix])
        }
        _ => line[indent.len()..prefix].to_string(),
    };
    let insert = format!("{closes}\n{indent}{marker}{opens}");
    let to = break_at + insert.chars().count();
    Some(Edit {
        start: break_at,
        end: break_at,
        text: insert,
        select: (to, to),
    })
}

/// Tab and Shift+Tab on list items (and on any lines of a multi-line
/// selection): two spaces in or out. `None` on a plain line: Tab is a tab.
pub(crate) fn shift_indent(text: &str, sel: (usize, usize), outdent: bool) -> Option<Edit> {
    let doc = Doc::new(text);
    let kinds = line_kinds(text);
    let (first, last) = doc.range(sel);
    if first == last && !kinds[first].is_list() && kinds[first] != LineKind::Quote {
        return None;
    }
    let new: Vec<String> = (first..=last)
        .map(|i| {
            let line = doc.lines[i];
            if outdent {
                let cut = if line.starts_with('\t') {
                    1
                } else {
                    line.chars().take(2).take_while(|c| *c == ' ').count()
                };
                line[cut..].to_string()
            } else if line.trim().is_empty() || parse_ref(line).is_some() {
                line.to_string()
            } else {
                format!("  {line}")
            }
        })
        .collect();
    Some(doc.replace(first, last, &new, sel))
}

/// A task line with its box flipped (`None` for any other line).
pub(crate) fn toggle_task_line(line: &str) -> Option<String> {
    let kind = classify(line);
    let LineKind::Task { done } = kind else {
        return None;
    };
    let at = indent_of(line) + 3;
    let mark = if done { " " } else { "x" };
    Some(format!("{}{mark}{}", &line[..at], &line[at + 1..]))
}

/// A body with the task on line `index` flipped.
pub(crate) fn toggle_task_in(body: &str, index: usize) -> Option<String> {
    let kinds = line_kinds(body);
    if !matches!(kinds.get(index), Some(LineKind::Task { .. })) {
        return None;
    }
    let lines: Vec<&str> = body.split('\n').collect();
    let flipped = toggle_task_line(lines[index])?;
    let mut out = lines.iter().map(|l| (*l).to_string()).collect::<Vec<_>>();
    out[index] = flipped;
    Some(out.join("\n"))
}

/// Moves the lines of the selection one line up or down (Alt+Up/Down).
pub(crate) fn move_lines(text: &str, sel: (usize, usize), up: bool) -> Option<Edit> {
    let doc = Doc::new(text);
    let (first, last) = doc.range(sel);
    let (from, to) = if up {
        (first.checked_sub(1)?, last)
    } else if last + 1 < doc.lines.len() {
        (first, last + 1)
    } else {
        return None;
    };
    let mut lines: Vec<String> = doc.lines[from..=to]
        .iter()
        .map(|l| (*l).to_string())
        .collect();
    if up {
        lines.rotate_left(1);
    } else {
        lines.rotate_right(1);
    }
    let shift = if up {
        -(doc.lines[from].chars().count() as isize) - 1
    } else {
        doc.lines[to].chars().count() as isize + 1
    };
    let edit = doc.replace(from, to, &lines, sel);
    let moved_by = |p: usize| (p as isize + shift) as usize;
    Some(Edit {
        select: (moved_by(sel.0), moved_by(sel.1)),
        ..edit
    })
}

// ── Reading a note ─────────────────────────────────────────────────────────

/// Every line of the text with its kind, fences skipped for the readers below.
fn prose(text: &str) -> impl Iterator<Item = (usize, &str, LineKind)> {
    text.split('\n')
        .zip(line_kinds(text))
        .enumerate()
        .filter(|(_, (_, kind))| !matches!(kind, LineKind::Code | LineKind::Fence))
        .map(|(i, (line, kind))| (i, line, kind))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Task {
    pub(crate) line: usize,
    pub(crate) done: bool,
    pub(crate) text: String,
}

/// Every `- [ ]` and `- [x]` line.
pub(crate) fn tasks(text: &str) -> Vec<Task> {
    prose(text)
        .filter_map(|(line_no, line, kind)| match kind {
            LineKind::Task { done } => Some(Task {
                line: line_no,
                done,
                text: plain_inline(&line[prefix_len(line, kind)..]),
            }),
            _ => None,
        })
        .collect()
}

/// A line's words with the marks of its inline styles left out.
pub(crate) fn plain_inline(line: &str) -> String {
    let mut marks: Vec<(usize, usize)> = inline_spans(line, 0)
        .into_iter()
        .filter(|s| s.style == Style::Mark)
        .map(|s| (s.start, s.end))
        .collect();
    marks.sort_unstable();
    let mut out = String::new();
    let mut at = 0;
    for (start, end) in marks {
        if start >= at {
            out.push_str(&line[at..start]);
            // The "!" that makes the link a picture is a mark as well.
            if line[start..].starts_with('[') && out.ends_with('!') {
                out.pop();
            }
            at = end;
        }
    }
    out.push_str(&line[at..]);
    out
}

/// A note's first words other than its title as plain words, for a card.
pub(crate) fn plain_line(line: &str) -> String {
    let kind = classify(line);
    let rest = match kind {
        LineKind::Rule | LineKind::Fence => "",
        _ => &line[prefix_len(line, kind)..],
    };
    let words = plain_inline(rest.trim());
    // A lone marker or a stray quote ("-", "1.", "'") is not words.
    if words.chars().any(char::is_alphanumeric) && !is_bare_number(&words) {
        words
    } else {
        String::new()
    }
}

/// "1." or "12)": a numbered marker with nothing after it.
fn is_bare_number(words: &str) -> bool {
    let digits = words.chars().take_while(char::is_ascii_digit).count();
    digits > 0 && matches!(&words[digits..], "." | ")")
}

/// The lines a note card previews, one entry a line, read from the Markdown:
/// a bullet becomes "•  item", a numbered item "2. item", a checkbox "☐ item"
/// or "☑ item", a heading, quote or fenced line its words alone. Empty items,
/// rules, fences, lines that are only marks or stray quotes, and the line that
/// repeats `title` are dropped.
pub(crate) fn card_lines(body: &str, title: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (line, kind) in body.split('\n').zip(line_kinds(body)) {
        let line = line.trim_end();
        let words = match kind {
            LineKind::Fence | LineKind::Rule | LineKind::DetailsEdge => continue,
            LineKind::Code | LineKind::Table => line.trim().to_string(),
            LineKind::Summary => plain_inline(&line[prefix_len(line, kind)..line.len() - 10]),
            LineKind::Callout(_) => plain_inline(&line[2..]),
            _ => plain_line(line.trim_start()),
        };
        if !words.chars().any(char::is_alphanumeric) || is_bare_number(&words) {
            continue;
        }
        let shown = match kind {
            LineKind::Heading(_) if words == title => continue,
            LineKind::Bullet => format!("\u{2022}  {words}"),
            LineKind::Task { done } => {
                format!("{}  {words}", if done { '\u{2611}' } else { '\u{2610}' })
            }
            LineKind::Numbered => {
                let digits: String = line
                    .trim_start()
                    .chars()
                    .take_while(char::is_ascii_digit)
                    .collect();
                format!("{digits}. {words}")
            }
            _ if words == title => continue,
            _ => words,
        };
        out.push(shown);
    }
    out
}

/// While typing `[[` + words: where the words start (char offset) and the words.
pub(crate) fn wiki_query_at(text: &str, caret: usize) -> Option<(usize, String)> {
    let doc = Doc::new(text);
    let at = doc.line_of(caret);
    let column = caret - doc.starts[at];
    let head: String = doc.lines[at].chars().take(column).collect();
    let open = head.rfind("[[")?;
    let query = &head[open + 2..];
    if query.contains([']', '[']) || query.chars().count() > 60 {
        return None;
    }
    Some((
        doc.starts[at] + head[..open + 2].chars().count(),
        query.to_string(),
    ))
}

// ── Find ───────────────────────────────────────────────────────────────────

fn fold(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// The char ranges of `needle` in `text` (at most 5000, not overlapping).
pub(crate) fn find_all(text: &str, needle: &str, case_sensitive: bool) -> Vec<(usize, usize)> {
    let hay: Vec<char> = text.chars().collect();
    let pat: Vec<char> = needle.chars().collect();
    let mut out = Vec::new();
    if pat.is_empty() || pat.len() > hay.len() {
        return out;
    }
    let same = |a: char, b: char| {
        if case_sensitive {
            a == b
        } else {
            fold(a) == fold(b)
        }
    };
    let mut i = 0;
    while i + pat.len() <= hay.len() && out.len() < 5000 {
        if pat.iter().enumerate().all(|(k, p)| same(hay[i + k], *p)) {
            out.push((i, i + pat.len()));
            i += pat.len();
        } else {
            i += 1;
        }
    }
    out
}

// ── Editing the rendered note ──────────────────────────────────────────────
//
// The editor draws a note without its marks, but the marks stay in the text
// (stored and synced as Markdown). These pure functions are what keeps the
// caret off them and what the keys do around them.

/// The byte ranges of a line that are marks and so never drawn: its block
/// marker (`## `, `- `, `- [ ] `, `1. `, `> `), a fence line, and the inline
/// marks (`**`, `_`, `` ` ``, `[[`, `](url)`).
pub(crate) fn hidden_ranges(line: &str, kind: LineKind) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    match kind {
        LineKind::Fence | LineKind::DetailsEdge => return vec![(0, line.len())],
        LineKind::Code | LineKind::Table | LineKind::Rule => return out,
        _ => {}
    }
    let prefix = prefix_len(line, kind);
    if prefix > 0 {
        out.push((0, prefix));
    }
    if kind == LineKind::Summary {
        out.push((line.len() - "</summary>".len(), line.len()));
    }
    for span in inline_spans(line, prefix) {
        if span.style == Style::Mark {
            out.push((span.start, span.end));
        }
    }
    out.sort_unstable();
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (a, b) in out {
        match merged.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => merged.push((a, b)),
        }
    }
    merged
}

/// Where the caret of a line may be (byte `col`): never inside a mark. At or
/// before the block marker it goes just after it; inside an inline mark it
/// goes to the edge it was moving away from (`left`: the start, else the
/// end). Positions beside a mark are fine.
pub(crate) fn fix_caret(line: &str, kind: LineKind, col: usize, left: bool) -> usize {
    let prefix = prefix_len(line, kind);
    if col < prefix {
        return prefix;
    }
    for (a, b) in hidden_ranges(line, kind) {
        if a < col && col < b {
            return if left { a } else { b };
        }
    }
    col
}

/// Whether the caret (byte `col`) is at the very start of a line's words,
/// after a block marker there is.
pub(crate) fn at_block_start(line: &str, kind: LineKind, col: usize) -> bool {
    let prefix = prefix_len(line, kind);
    prefix > 0
        && col <= prefix
        && !matches!(
            kind,
            LineKind::Fence | LineKind::Code | LineKind::Summary | LineKind::DetailsEdge
        )
}

/// Whether the caret (byte `col`) is inside bold and inside italic text.
pub(crate) fn inline_state(line: &str, kind: LineKind, col: usize) -> (bool, bool) {
    let prefix = prefix_len(line, kind);
    let inside = |style| {
        inline_spans(line, prefix)
            .iter()
            .any(|s| s.style == style && s.start < col && col < s.end)
    };
    (inside(Style::Bold), inside(Style::Italic))
}

/// Backspace: at the start of a heading, list item, checkbox or quote it takes
/// the formatting off (the line becomes plain text, the marker deleted)
/// instead of joining the line above; elsewhere it deletes the character
/// before the caret that can be seen, past any marks beside it. `None` at the
/// start of a plain line (the editor's own join).
pub(crate) fn backspace(text: &str, caret: usize) -> Option<Edit> {
    let doc = Doc::new(text);
    let kinds = line_kinds(text);
    let at = doc.line_of(caret);
    let (line, kind) = (doc.lines[at], kinds[at]);
    let col = caret - doc.starts[at];
    let col_bytes = line.char_indices().nth(col).map_or(line.len(), |(i, _)| i);
    if at_block_start(line, kind, col_bytes) {
        let start = doc.starts[at];
        return Some(Edit {
            start,
            end: start + line[..prefix_len(line, kind)].chars().count(),
            text: String::new(),
            select: (start, start),
        });
    }
    if col == 0 {
        return None;
    }
    let hidden = hidden_ranges(line, kind);
    let mut p = col_bytes;
    while let Some((a, _)) = hidden.iter().find(|(_, b)| *b == p && *b > 0) {
        p = *a;
    }
    let back = line[..p].chars().next_back()?;
    let q = p - back.len_utf8();
    let (from, to) = (
        doc.starts[at] + line[..q].chars().count(),
        doc.starts[at] + line[..p].chars().count(),
    );
    // Deleting the last word of a bold or code run leaves its marks empty
    // (`****`): they would show as stars, so they go with it.
    if matches!(
        kind,
        LineKind::Text
            | LineKind::Bullet
            | LineKind::Numbered
            | LineKind::Task { .. }
            | LineKind::Quote
            | LineKind::Heading(_)
    ) {
        let mut chars: Vec<char> = line.chars().collect();
        let (qc, pc) = (from - doc.starts[at], to - doc.starts[at]);
        chars.drain(qc..pc);
        let mut caret = qc;
        for pat in ["****", "~~~~", "``"] {
            let pat: Vec<char> = pat.chars().collect();
            while let Some(i) = chars.windows(pat.len()).position(|w| w == pat.as_slice()) {
                chars.drain(i..i + pat.len());
                if caret >= i + pat.len() {
                    caret -= pat.len();
                } else if caret > i {
                    caret = i;
                }
            }
        }
        let cleaned: String = chars.iter().collect();
        if cleaned.chars().count() + 1 != line.chars().count() {
            let start = doc.starts[at];
            return Some(Edit {
                start,
                end: doc.end_of(at),
                text: cleaned,
                select: (start + caret, start + caret),
            });
        }
    }
    Some(Edit {
        start: from,
        end: to,
        text: String::new(),
        select: (from, from),
    })
}

/// Delete at the end of a line: the next line joins it without its marker
/// (a bullet's `- ` is not left in the middle of the words).
pub(crate) fn delete_forward(text: &str, caret: usize) -> Option<Edit> {
    let doc = Doc::new(text);
    let kinds = line_kinds(text);
    let at = doc.line_of(caret);
    if at + 1 >= doc.lines.len() || caret != doc.end_of(at) {
        return None;
    }
    let next = doc.lines[at + 1];
    let marker = prefix_len(next, kinds[at + 1]);
    Some(Edit {
        start: caret,
        end: caret + 1 + next[..marker].chars().count(),
        text: String::new(),
        select: (caret, caret),
    })
}

/// Space after `[]` at the start of a line makes it a checkbox line.
pub(crate) fn space_shortcut(text: &str, caret: usize) -> Option<Edit> {
    let doc = Doc::new(text);
    let at = doc.line_of(caret);
    let line = doc.lines[at];
    let col = caret - doc.starts[at];
    let indent = indent_of(line);
    if line.chars().count() != col || &line[indent..] != "[]" || col != indent + 2 {
        return None;
    }
    let new = format!("{}- [ ] ", &line[..indent]);
    let to = doc.starts[at] + new.chars().count();
    let mut edit = doc.replace(at, at, &[new], (caret, caret));
    edit.select = (to, to);
    Some(edit)
}

/// What a copy of the selection puts on the clipboard: the words as seen, no
/// marks; a bullet as "•", a checkbox as "☐"/"☑", a number as itself, when
/// the selection reaches the line's start.
pub(crate) fn copy_text(text: &str, sel: (usize, usize)) -> String {
    let doc = Doc::new(text);
    let kinds = line_kinds(text);
    let (lo, hi) = (sel.0.min(sel.1), sel.0.max(sel.1));
    let mut out = Vec::new();
    for (n, line) in doc.lines.iter().enumerate() {
        let (start, end) = (doc.starts[n], doc.end_of(n));
        if end < lo || start > hi || (start == hi && hi > lo) {
            continue;
        }
        let from = lo.max(start) - start;
        let to = hi.min(end) - start;
        let byte = |c: usize| line.char_indices().nth(c).map_or(line.len(), |(i, _)| i);
        let (fb, tb) = (byte(from), byte(to));
        let kind = kinds[n];
        let hidden = hidden_ranges(line, kind);
        let mut shown = String::new();
        if fb == 0 {
            let indent = &line[..indent_of(line)];
            let digits: String = line[indent.len()..]
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            match kind {
                LineKind::Bullet => shown.push_str(&format!("{indent}\u{2022} ")),
                LineKind::Task { done } => shown.push_str(&format!(
                    "{indent}{} ",
                    if done { '\u{2611}' } else { '\u{2610}' }
                )),
                LineKind::Numbered => shown.push_str(&format!("{indent}{digits}. ")),
                _ => {}
            }
        }
        for (i, c) in line.char_indices() {
            if i >= fb && i < tb && !hidden.iter().any(|(a, b)| *a <= i && i < *b) {
                shown.push(c);
            }
        }
        out.push(shown);
    }
    out.join("\n")
}

// ── Colour, quick insert ───────────────────────────────────────────────────

/// Colours the selection `name` (a word of [`COLOURS`]): wrapped in
/// `<span data-c="name">`, or recoloured when it is inside one already, or
/// uncoloured when that one has the same name.
pub(crate) fn set_colour(text: &str, sel: (usize, usize), name: &str) -> Edit {
    let doc = Doc::new(text);
    let (a, b) = (sel.0.min(sel.1), sel.0.max(sel.1));
    let at = doc.line_of(a);
    let line = doc.lines[at];
    let base = doc.starts[at];
    let byte = |chars: usize| {
        line.char_indices()
            .nth(chars)
            .map_or(line.len(), |(byte, _)| byte)
    };
    let (la, lb) = (byte(a - base), byte(b.min(doc.end_of(at)) - base));
    let open = format!("<span data-c=\"{name}\">");
    let enclosing = inline_spans(line, 0)
        .into_iter()
        .filter(|span| matches!(span.style, Style::Colour(_)) && span.data.is_some())
        .find(|span| {
            let tag_len = "<span data-c=\"\">".len() + span.data.as_ref().map_or(0, String::len);
            b <= doc.end_of(at) && span.start + tag_len <= la && lb <= span.end - "</span>".len()
        });
    if let Some(span) = enclosing {
        let old = span.data.as_deref().unwrap_or("");
        let tag_len = "<span data-c=\"\">".len() + old.len();
        let inner = &line[span.start + tag_len..span.end - "</span>".len()];
        let new = if old == name || name.is_empty() {
            inner.to_string()
        } else {
            format!("{open}{inner}</span>")
        };
        let start = base + line[..span.start].chars().count();
        let end = base + line[..span.end].chars().count();
        let len = new.chars().count();
        return Edit {
            start,
            end,
            text: new,
            select: (start, start + len),
        };
    }
    if name.is_empty() {
        return style(text, (a, b), &marks::any_colour(), Some(false));
    }
    toggle_wrap(text, sel, &open, "</span>")
}

/// Puts block `id` of the quick-insert menu at `caret`: in place of the
/// line when it is empty, else on a new line after it.
pub(crate) fn insert_block(text: &str, caret: usize, id: &str) -> Option<Edit> {
    let (snippet, at) = slash_text(id)?;
    let doc = Doc::new(text);
    let line = doc.line_of(caret);
    if doc.lines[line].trim().is_empty() {
        let start = doc.starts[line];
        return Some(Edit {
            start,
            end: doc.end_of(line),
            text: snippet.to_string(),
            select: (start + at, start + at),
        });
    }
    let end = doc.end_of(line);
    Some(Edit {
        start: end,
        end,
        text: format!("\n{snippet}"),
        select: (end + 1 + at, end + 1 + at),
    })
}

/// The headings of a note: (line, level, words), for the outline.
pub(crate) fn outline(text: &str) -> Vec<(usize, u8, String)> {
    line_kinds(text)
        .into_iter()
        .zip(text.split('\n'))
        .enumerate()
        .filter_map(|(at, (kind, line))| match kind {
            LineKind::Heading(level) => {
                let words = plain_inline(line[prefix_len(line, kind)..].trim());
                (!words.is_empty()).then_some((at, level, words))
            }
            _ => None,
        })
        .collect()
}

/// (words, characters) of what a note shows, without the marks behind its look: "- [ ] milk" is one word.
pub(crate) fn counts(text: &str) -> (usize, usize) {
    // Line breaks are not counted, as on the phone.
    let of = |text: &str| {
        let shown = text.chars().filter(|c| *c != '\n').count();
        (text.split_whitespace().count(), shown)
    };
    // Not styled, so its marks are what it shows.
    if text.len() > STYLE_LIMIT {
        return of(text);
    }
    let shown: Vec<String> = text
        .split('\n')
        .zip(line_kinds(text))
        .map(|(line, kind)| match kind {
            LineKind::Rule | LineKind::Fence | LineKind::DetailsEdge => String::new(),
            LineKind::Code => line.to_string(),
            LineKind::Table if line.chars().all(|c| "|-: \t\r".contains(c)) => String::new(),
            LineKind::Table => plain_inline(line).replace('|', " ").trim().to_string(),
            LineKind::Summary => {
                plain_inline(&line[prefix_len(line, kind)..]).replace("</summary>", "")
            }
            _ => plain_inline(&line[prefix_len(line, kind)..]),
        })
        .collect();
    of(&shown.join("\n"))
}

/// The blocks the quick-insert menu offers: (id, title, search words).
pub(crate) const SLASH_ITEMS: [(&str, &str, &str); 12] = [
    ("heading1", "Heading 1", "h1 title big"),
    ("heading2", "Heading 2", "h2 subtitle"),
    ("heading3", "Heading 3", "h3 small"),
    ("bullet", "Bulleted list", "list unordered ul"),
    ("numbered", "Numbered list", "ordered ol"),
    ("todo", "To-do", "task checkbox checklist"),
    ("quote", "Quote", "blockquote cite"),
    ("code", "Code block", "snippet fence"),
    ("divider", "Divider", "line rule hr separator"),
    ("callout", "Callout", "note tip warning info"),
    ("table", "Table", "grid"),
    ("toggle", "Toggle", "collapse details fold accordion"),
];

/// The quick-insert items matching `filter`, best first (the id, then a
/// word of it, then anywhere); all of them when it is empty.
pub(crate) fn slash_items(filter: &str) -> Vec<(&'static str, &'static str)> {
    let q = filter.trim().to_lowercase();
    let mut found: Vec<(u8, (&'static str, &'static str))> = SLASH_ITEMS
        .iter()
        .filter_map(|(id, title, words)| {
            let rank = if q.is_empty() || id.starts_with(&q) {
                0
            } else if words.split(' ').any(|w| w.starts_with(&q)) {
                1
            } else if id.contains(&q) || words.contains(&q) || title.to_lowercase().contains(&q) {
                2
            } else {
                return None;
            };
            Some((rank, (*id, *title)))
        })
        .collect();
    found.sort_by_key(|(rank, _)| *rank);
    found.into_iter().map(|(_, item)| item).collect()
}

/// What replaces `/word` for item `id`: the text and where the caret goes in
/// it (chars). The block syntax is the phone's.
pub(crate) fn slash_text(id: &str) -> Option<(&'static str, usize)> {
    Some(match id {
        "heading1" => ("# ", 2),
        "heading2" => ("## ", 3),
        "heading3" => ("### ", 4),
        "bullet" => ("- ", 2),
        "numbered" => ("1. ", 3),
        "todo" => ("- [ ] ", 6),
        "quote" => ("> ", 2),
        "code" => ("```\n\n```", 4),
        "divider" => ("---\n", 4),
        "callout" => ("> [!note] ", 10),
        "table" => ("| Column | Column |\n| --- | --- |\n|  |  |", 36),
        "toggle" => ("<details>\n<summary>Toggle</summary>\n\n</details>", 36),
        _ => return None,
    })
}

/// While typing `/word` alone on a line: where the `/` is (char offset) and
/// the word after it.
pub(crate) fn slash_query_at(text: &str, caret: usize) -> Option<(usize, String)> {
    let doc = Doc::new(text);
    let at = doc.line_of(caret);
    let column = caret - doc.starts[at];
    let head: String = doc.lines[at].chars().take(column).collect();
    let trimmed = head.trim_start();
    let word = trimmed.strip_prefix('/')?;
    if word.contains(char::is_whitespace) || word.chars().count() > 20 {
        return None;
    }
    // Only the slash's own line: nothing after the caret.
    if !doc.lines[at].chars().skip(column).all(char::is_whitespace) {
        return None;
    }
    let start = doc.starts[at] + head.chars().count() - trimmed.chars().count();
    Some((start, word.to_string()))
}

// ── Search, switcher ───────────────────────────────────────────────────────

/// The `#tags` of a note body, lower-cased, in order of first appearance
/// (the rule of [`inline_spans`], skipping fenced code; the phone's `Tags.kt`
/// follows the same rule).
pub(crate) fn tags(body: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut fenced = false;
    for line in body.split('\n') {
        if line.starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced || !line.contains('#') {
            continue;
        }
        for span in inline_spans(line, 0) {
            if let (Style::Tag, Some(name)) = (span.style, span.data) {
                if !out.contains(&name) {
                    out.push(name);
                }
            }
        }
    }
    out
}

/// `text` as Pango markup with every case-insensitive occurrence of a search
/// term bold and underlined (a search highlight). Escapes the rest.
pub(crate) fn highlight_markup(text: &str, terms: &[String]) -> String {
    let escape = |part: &str| {
        part.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let lower = text.to_lowercase();
    // Offsets in `lower` are offsets in `text` only when every character
    // lower-cases to one character of its own length (a total length match is
    // not enough: "\u{130}" grows while another character may shrink).
    let aligned = text.chars().all(|c| {
        let mut low = c.to_lowercase();
        low.next().is_some_and(|l| l.len_utf8() == c.len_utf8()) && low.next().is_none()
    });
    if !aligned || terms.iter().all(|t| t.is_empty()) {
        return escape(text);
    }
    let mut marks: Vec<(usize, usize)> = Vec::new();
    for term in terms.iter().filter(|t| !t.is_empty()) {
        let mut from = 0;
        while let Some(found) = lower[from..].find(term.as_str()) {
            let start = from + found;
            marks.push((start, start + term.len()));
            from = start + term.len();
        }
    }
    marks.sort();
    let mut out = String::new();
    let mut at = 0;
    for (start, end) in marks {
        if start < at {
            continue;
        }
        out.push_str(&escape(&text[at..start]));
        out.push_str("<span weight=\"bold\" underline=\"single\">");
        out.push_str(&escape(&text[start..end]));
        out.push_str("</span>");
        at = end;
    }
    out.push_str(&escape(&text[at..]));
    out
}

/// A search: words that must all appear.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Query {
    pub(crate) terms: Vec<String>,
}

pub(crate) fn parse_query(text: &str) -> Query {
    Query {
        terms: text.split_whitespace().map(str::to_lowercase).collect(),
    }
}

impl Query {
    pub(crate) fn is_empty(&self) -> bool {
        self.terms.is_empty()
    }

    pub(crate) fn matches(&self, title: &str, body: &str) -> bool {
        let hay = format!("{title}\n{body}").to_lowercase();
        self.terms.iter().all(|t| hay.contains(t))
    }
}

/// How well `query` matches `candidate` as letters in order (`None`: not at
/// all); a higher score is a better match: letters that start words and
/// letters in a row count more.
pub(crate) fn fuzzy_score(query: &str, candidate: &str) -> Option<u32> {
    let cand: Vec<char> = candidate.chars().map(fold).collect();
    let letters: Vec<char> = query
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(fold)
        .collect();
    let run = |prefer_starts: bool| -> Option<u32> {
        let (mut score, mut at, mut last) = (0u32, 0, None::<usize>);
        for q in &letters {
            let starts = |i: &usize| *i == 0 || !cand[*i - 1].is_alphanumeric();
            let found = if prefer_starts {
                (at..cand.len()).find(|i| cand[*i] == *q && starts(i))
            } else {
                None
            }
            .or_else(|| (at..cand.len()).find(|i| cand[*i] == *q))?;
            score += 10;
            if last.is_some_and(|l| l + 1 == found) {
                score += 15;
            }
            if starts(&found) {
                score += 20;
            }
            last = Some(found);
            at = found + 1;
        }
        Some(score)
    };
    let best = run(true).max(run(false))?;
    Some(best.saturating_sub((cand.len() / 8) as u32))
}

// ── Preview and export ─────────────────────────────────────────────────────

/// The lines of the rendered preview: the display text (list marks as bullets
/// and boxes, quote and heading marks and fences gone) and the kind each line
/// is styled by.
pub(crate) fn preview_doc(text: &str) -> Vec<(String, LineKind, usize)> {
    let mut out = Vec::new();
    for (source, (line, kind)) in text.split('\n').zip(line_kinds(text)).enumerate() {
        let indent = &line[..indent_of(line).min(line.len())];
        let display = match kind {
            LineKind::Fence | LineKind::DetailsEdge => continue,
            LineKind::Summary => line[prefix_len(line, kind)..line.len() - 10].to_string(),
            LineKind::Heading(_) | LineKind::Quote | LineKind::Callout(_) => {
                line[prefix_len(line, kind)..].to_string()
            }
            LineKind::Bullet => format!("{indent}•  {}", &line[prefix_len(line, kind)..]),
            LineKind::Task { done } => format!(
                "{indent}{}  {}",
                if done { "☑" } else { "☐" },
                &line[prefix_len(line, kind)..]
            ),
            LineKind::Rule => "────────────────────".to_string(),
            _ => line.to_string(),
        };
        out.push((display, kind, source));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The marker (as a mark) and the inline styles of a line.
    fn sp(line: &str) -> Vec<(usize, usize, Style)> {
        let kind = classify(line);
        let prefix = prefix_len(line, kind);
        let mark = (prefix > 0
            && !matches!(
                kind,
                LineKind::Fence | LineKind::Code | LineKind::Table | LineKind::Rule
            ))
        .then(|| Span::new(0, prefix, Style::Mark));
        mark.into_iter()
            .chain(inline_spans(line, prefix))
            .map(|s| (s.start, s.end, s.style))
            .collect()
    }

    #[test]
    fn lines_are_classified() {
        assert_eq!(classify("# One"), LineKind::Heading(1));
        assert_eq!(classify("###### Six"), LineKind::Heading(6));
        assert_eq!(classify("####### Seven"), LineKind::Text);
        assert_eq!(classify("#nospace"), LineKind::Text);
        assert_eq!(classify("> quote"), LineKind::Quote);
        assert_eq!(classify("  - item"), LineKind::Bullet);
        assert_eq!(classify("* item"), LineKind::Bullet);
        assert_eq!(classify("- [ ] todo"), LineKind::Task { done: false });
        assert_eq!(classify("- [X] done"), LineKind::Task { done: true });
        assert_eq!(classify("- [ ]x"), LineKind::Bullet);
        assert_eq!(classify("12. item"), LineKind::Numbered);
        assert_eq!(classify("---"), LineKind::Rule);
        assert_eq!(classify("***"), LineKind::Rule);
        assert_eq!(classify("| a | b |"), LineKind::Table);
        assert_eq!(classify("plain"), LineKind::Text);
    }

    #[test]
    fn fences_make_code() {
        assert_eq!(
            line_kinds("a\n```rust\n# not a heading\n```\n# real"),
            vec![
                LineKind::Text,
                LineKind::Fence,
                LineKind::Code,
                LineKind::Fence,
                LineKind::Heading(1)
            ]
        );
    }

    #[test]
    fn inline_styles_and_their_marks() {
        assert_eq!(
            sp("a **b** c"),
            vec![
                (2, 7, Style::Bold),
                (2, 4, Style::Mark),
                (5, 7, Style::Mark)
            ]
        );
        assert_eq!(
            sp("*i* and ~~s~~"),
            vec![
                (0, 3, Style::Italic),
                (0, 1, Style::Mark),
                (2, 3, Style::Mark),
                (8, 13, Style::Strike),
                (8, 10, Style::Mark),
                (11, 13, Style::Mark)
            ]
        );
        assert_eq!(sp("2 * 3 * 4"), vec![]);
        assert_eq!(sp("snake_case_name"), vec![]);
        assert_eq!(sp("a == b"), vec![]);
        assert_eq!(sp("**open"), vec![]);
        assert_eq!(
            sp("`a*b*`"),
            vec![
                (0, 6, Style::Code),
                (0, 1, Style::Mark),
                (5, 6, Style::Mark)
            ]
        );
        assert_eq!(
            sp("é ==ü=="),
            vec![
                (3, 9, Style::Highlight),
                (3, 5, Style::Mark),
                (7, 9, Style::Mark)
            ]
        );
    }

    #[test]
    fn block_marks_are_dim() {
        assert_eq!(sp("- [ ] todo"), vec![(0, 6, Style::Mark)]);
        assert_eq!(sp("## Plan"), vec![(0, 3, Style::Mark)]);
        assert_eq!(sp("  12. x"), vec![(0, 6, Style::Mark)]);
        assert_eq!(sp("> hi"), vec![(0, 2, Style::Mark)]);
    }

    #[test]
    fn links_tags_and_urls() {
        let line = "see [docs](https://a.io/x) or https://b.io/y. #todo [[Plan B]]";
        let spans = inline_spans(line, 0);
        let find = |style| spans.iter().find(|s| s.style == style).cloned();
        assert_eq!(
            find(Style::Link).and_then(|s| s.data),
            Some("https://a.io/x".into())
        );
        assert_eq!(
            find(Style::Url).and_then(|s| s.data),
            Some("https://b.io/y".into())
        );
        assert_eq!(find(Style::Tag).and_then(|s| s.data), Some("todo".into()));
        assert_eq!(
            find(Style::Wiki).and_then(|s| s.data),
            Some("Plan B".into())
        );
        assert_eq!(
            link_at(line, 6).and_then(|s| s.data),
            Some("https://a.io/x".into())
        );
        assert_eq!(link_at(line, 0), None);
        assert_eq!(safe_url("javascript:alert(1)"), None);
        assert_eq!(safe_url("file:///etc/passwd"), None);
        assert_eq!(safe_url("https://a.io"), Some("https://a.io".into()));
    }

    #[test]
    fn tasks_come_from_checkbox_lines() {
        let text = "## Plan #x\n- [ ] one **b**\n  - [x] two\n```\n- [ ] no\n```\nThe ==key== and ==two words==\nsee [[Other]] and [[other]]";
        assert_eq!(
            tasks(text),
            vec![
                Task {
                    line: 1,
                    done: false,
                    text: "one b".into()
                },
                Task {
                    line: 2,
                    done: true,
                    text: "two".into()
                }
            ]
        );
    }

    /// A card previews the Markdown as words: real bullets and numbers with
    /// their text, no empty items, no stray quote, no marks.
    #[test]
    fn a_card_preview_reads_the_markdown() {
        // The 'hi' note: a word and a lone quote character.
        assert_eq!(card_lines("hekki\n'", "hi"), ["hekki"]);
        // The meeting note: bare "-" and "1." lines are not items.
        assert_eq!(
            card_lines(
                "Attendees\n-\nAgenda\n1.\nNotes\nAction items",
                "Meeting 2026-11-20"
            ),
            ["Attendees", "Agenda", "Notes", "Action items"]
        );
        assert_eq!(
            card_lines("# Plan\n- one\n- \n2. two\n10) ten\n- [ ] open\n- [x] done\n- [ ]\n> said\n---\n```\ncode **x**\n```\n**bold** and `c`", "Other"),
            ["Plan", "\u{2022}  one", "2. two", "10. ten", "\u{2610}  open", "\u{2611}  done", "said", "code **x**", "bold and c"]
        );
        // The title is not said twice, as a line or as its heading.
        assert_eq!(card_lines("# Title\nTitle\nbody", "Title"), ["body"]);
        assert!(card_lines("", "T").is_empty());
    }

    /// The caret never rests inside a mark: after the block marker, outside
    /// an inline mark on the side it is leaving.
    #[test]
    fn the_caret_skips_hidden_marks() {
        let k = classify;
        assert_eq!(fix_caret("## abc", k("## abc"), 0, true), 3);
        assert_eq!(fix_caret("## abc", k("## abc"), 2, false), 3);
        assert_eq!(fix_caret("## abc", k("## abc"), 4, false), 4);
        assert_eq!(fix_caret("- [ ] x", k("- [ ] x"), 3, true), 6);
        // "a **b** c": the opening stars are bytes 2..4, the closing 5..7.
        let line = "a **b** c";
        assert_eq!(hidden_ranges(line, k(line)), [(2, 4), (5, 7)]);
        assert_eq!(fix_caret(line, k(line), 3, false), 4);
        assert_eq!(fix_caret(line, k(line), 3, true), 2);
        assert_eq!(fix_caret(line, k(line), 6, true), 5);
        assert_eq!(fix_caret(line, k(line), 4, false), 4);
        assert_eq!(fix_caret(line, k(line), 7, false), 7);
        // A link keeps its text only.
        let link = "see [a](https://b.io) now";
        assert_eq!(hidden_ranges(link, k(link)), [(4, 5), (6, 21)]);
    }

    /// Bold and italic are on where the caret is between their marks.
    #[test]
    fn the_caret_knows_bold_and_italic() {
        let line = "a **b** *c* d";
        let k = classify(line);
        assert_eq!(inline_state(line, k, 0), (false, false));
        assert_eq!(inline_state(line, k, 4), (true, false));
        assert_eq!(inline_state(line, k, 9), (false, true));
        assert_eq!(inline_state(line, k, 12), (false, false));
    }

    /// Backspace at the start of a block removes its formatting; the stored
    /// text is Markdown without the marker.
    #[test]
    fn backspace_at_the_start_removes_the_formatting() {
        let t = "intro\n## abc";
        let e = backspace(t, 9).unwrap();
        assert_eq!((apply(t, &e).as_str(), e.select), ("intro\nabc", (6, 6)));
        let t = "- [x] done";
        assert_eq!(apply(t, &backspace(t, 6).unwrap()), "done");
        let t = "> quoted";
        assert_eq!(apply(t, &backspace(t, 2).unwrap()), "quoted");
        let t = "1. one";
        assert_eq!(apply(t, &backspace(t, 3).unwrap()), "one");
        // On an empty item too.
        let t = "- ";
        assert_eq!(apply(t, &backspace(t, 2).unwrap()), "");
        // Plain text: the editor's own join.
        assert!(backspace("a\nb", 2).is_none());
        // Elsewhere it takes the character before, past hidden marks.
        let t = "a **b** c";
        assert_eq!(apply(t, &backspace(t, 9).unwrap()), "a **b** ");
        let e = backspace(t, 7).unwrap();
        assert_eq!((apply(t, &e).as_str(), e.select), ("a  c", (2, 2)));
        // Code too, and the caret stays put after the cleaned marks.
        let e = backspace("x `c` y", 5).unwrap();
        assert_eq!((apply("x `c` y", &e).as_str(), e.select), ("x  y", (2, 2)));
        let e = backspace("x ## y", 4).unwrap();
        assert_eq!(apply("x ## y", &e), "x # y");
    }

    /// Delete at a line's end joins the next line without its marker.
    #[test]
    fn delete_joins_without_the_next_marker() {
        let t = "one\n- two";
        assert_eq!(apply(t, &delete_forward(t, 3).unwrap()), "onetwo");
        assert!(delete_forward(t, 1).is_none());
        assert!(delete_forward("last", 4).is_none());
    }

    /// Typing space after `[]` makes a checkbox line, in one edit.
    #[test]
    fn space_after_brackets_makes_a_checkbox() {
        let e = space_shortcut("[]", 2).unwrap();
        assert_eq!((apply("[]", &e).as_str(), e.select), ("- [ ] ", (6, 6)));
        let e = space_shortcut("a\n  []", 6).unwrap();
        assert_eq!(apply("a\n  []", &e), "a\n  - [ ] ");
        assert!(space_shortcut("x[]", 3).is_none());
        assert!(space_shortcut("[] x", 2).is_none());
    }

    /// Enter continues a list or ends it on an empty item; after a heading it
    /// is a plain new line (the editor's own).
    #[test]
    fn enter_continues_and_ends_lists() {
        let go = |t: &str, c: usize| on_enter(t, c).map(|e| (apply(t, &e), e.select));
        assert_eq!(go("- a", 3), Some(("- a\n- ".into(), (6, 6))));
        assert_eq!(go("2. a", 4), Some(("2. a\n3. ".into(), (8, 8))));
        assert_eq!(go("- [x] a", 7), Some(("- [x] a\n- [ ] ".into(), (14, 14))));
        assert_eq!(go("- ", 2), Some((String::new(), (0, 0))));
        assert_eq!(go("> ", 2), Some((String::new(), (0, 0))));
        assert_eq!(go("## head", 7), None);
    }

    /// Enter inside a mark closes it on the first line and opens it on the
    /// next, so neither line keeps a stray marker.
    #[test]
    fn enter_inside_a_mark_keeps_both_lines_whole() {
        let go = |t: &str, c: usize| on_enter(t, c).map(|e| (apply(t, &e), e.select));
        assert_eq!(
            go("**jhello**", 5),
            Some(("**jhe**\n**llo**".into(), (10, 10)))
        );
        // In a list the next item is made too, with the mark open again.
        assert_eq!(
            go("- **ab**", 5),
            Some(("- **a**\n- **b**".into(), (12, 12)))
        );
        // Outside a mark: as before (a plain newline is the editor's own).
        assert_eq!(go("hi **bold**", 3), None);
        // In the marker, or at the content's edge: out of the mark, no stray stars.
        assert_eq!(go("**bold**", 1), Some(("\n**bold**".into(), (1, 1))));
        assert_eq!(
            go("**bold** after", 7),
            Some(("**bold**\n after".into(), (9, 9)))
        );
        // Nested marks of different kinds: inner closes first, opens last.
        assert_eq!(
            go("**a~~bc~~d**", 6),
            Some(("**a~~b~~**\n**~~c~~d**".into(), (15, 15)))
        );
        // Code spans too.
        assert_eq!(go("`abcd`", 3), Some(("`ab`\n`cd`".into(), (6, 6))));
    }

    /// A copy is the words as seen.
    #[test]
    fn a_copy_has_no_marks() {
        let t = "## abc\n- one\n1. two\n- [ ] box\n**b**x";
        assert_eq!(
            copy_text(t, (0, t.chars().count())),
            "abc\n\u{2022} one\n1. two\n\u{2610} box\nbx"
        );
        // Part of a line: no marker.
        assert_eq!(copy_text("**bold** text", (2, 6)), "bold");
        assert_eq!(copy_text("- item", (0, 6)), "\u{2022} item");
    }

    #[test]
    fn bold_toggles_on_a_selection() {
        let t = "make this loud";
        let e = toggle_wrap(t, (5, 9), "**", "**");
        assert_eq!(apply(t, &e), "make **this** loud");
        assert_eq!(e.select, (7, 11));
        let back = apply(t, &e);
        let e2 = toggle_wrap(&back, (7, 11), "**", "**");
        assert_eq!(apply(&back, &e2), t);
        // The marks inside the selection.
        let e3 = toggle_wrap(&back, (5, 13), "**", "**");
        assert_eq!(apply(&back, &e3), t);
    }

    #[test]
    fn wrap_without_selection_takes_the_word_or_makes_a_pair() {
        let e = toggle_wrap("one two", (5, 5), "*", "*");
        assert_eq!(apply("one two", &e), "one *two*");
        let e = toggle_wrap("one  two", (4, 4), "`", "`");
        assert_eq!(apply("one  two", &e), "one `` two");
        assert_eq!(e.select, (5, 5));
    }

    #[test]
    fn a_picture_reads_as_its_name() {
        assert_eq!(plain_inline("![sun.jpg](att:12)"), "sun.jpg");
        assert_eq!(
            plain_inline("Look! [the map](https://x.y)"),
            "Look! the map"
        );
        assert_eq!(plain_inline("Done!"), "Done!");
    }

    #[test]
    fn the_same_key_again_ends_the_style() {
        for (open, close) in [("**", "**"), ("*", "*"), ("<u>", "</u>"), ("~~", "~~")] {
            let (o, c) = (open.len(), close.len());
            let started = toggle_wrap("a ", (2, 2), open, close);
            assert_eq!(started.select, (2 + o, 2 + o));
            let empty = apply("a ", &started);
            // Nothing typed: the pair goes.
            assert_eq!(
                apply(&empty, &toggle_wrap(&empty, started.select, open, close)),
                "a "
            );
            let typed = format!("a {open}bold{close}");
            let end = 2 + o + 4;
            let e = toggle_wrap(&typed, (end, end), open, close);
            assert_eq!(apply(&typed, &e), typed);
            assert_eq!(e.select, (end + c, end + c));
        }
        // In the middle of the word it is still taken off.
        assert_eq!(
            apply("a **bold**", &toggle_wrap("a **bold**", (6, 6), "**", "**")),
            "a bold"
        );
        // Before a style that begins here, not at the end of one.
        let e = toggle_wrap("word**bold**", (4, 4), "**", "**");
        assert_eq!(apply("word**bold**", &e), "**wordbold**");
    }

    /// Everything chosen, then Bold: each line's words, never a marker, code or
    /// an attachment; again: as it was.
    #[test]
    fn a_style_over_several_lines_goes_on_each_and_attachments_stay() {
        let file = format!("[a.txt](desklink-attachment:{})", "a".repeat(64));
        let t = format!("# Plan\n- [ ] milk\n{file}\n\n1. two **b** c\n```\ncode\n```\nend");
        let all = (0, t.chars().count());
        let e = toggle_wrap(&t, all, "**", "**");
        let bold = apply(&t, &e);
        assert_eq!(
            bold,
            format!(
                "# **Plan**\n- [ ] **milk**\n{file}\n\n1. **two b c**\n```\ncode\n```\n**end**"
            )
        );
        let e = toggle_wrap(&bold, e.select, "**", "**");
        assert_eq!(apply(&bold, &e), t.replace("**", ""));
        let red = apply(&t, &set_colour(&t, all, "red"));
        assert!(red.contains(&format!("\n{file}\n")));
        assert_eq!(
            apply(&red, &set_colour(&red, (0, red.chars().count()), "")),
            t
        );
        // On the attachment itself nothing changes.
        for caret in [0, 5] {
            let at = (caret, caret + 3);
            for edit in [
                toggle_wrap(&file, at, "==", "=="),
                toggle_wrap(&file, (caret, caret), "==", "=="),
                toggle_block(&file, at, Block::Bullet),
                set_heading(&file, caret, 1),
                set_link(&file, at, "a.io"),
                set_colour(&file, at, "red"),
            ] {
                assert_eq!(apply(&file, &edit), file);
            }
        }
        let indented = shift_indent(&t, all, false).unwrap();
        assert!(apply(&t, &indented).contains(&format!("\n{file}\n")));
        // The whole of a list line: it stays a list.
        assert_eq!(
            apply("- a b", &toggle_wrap("- a b", (0, 5), "*", "*")),
            "- *a b*"
        );
        assert_eq!(
            apply("- a b", &set_link("- a b", (0, 5), "a.io")),
            "- [a b](https://a.io)"
        );
    }

    #[test]
    fn italic_is_not_taken_from_bold() {
        let t = "a **b** c";
        let e = toggle_wrap(t, (4, 5), "*", "*");
        assert_eq!(apply(t, &e), "a ***b*** c");
        let t = "a *b* c";
        let e = toggle_wrap(t, (3, 4), "*", "*");
        assert_eq!(apply(t, &e), "a b c");
    }

    #[test]
    fn headings_set_and_clear() {
        let t = "intro\ntitle\nmore";
        let e = set_heading(t, 8, 2);
        assert_eq!(apply(t, &e), "intro\n## title\nmore");
        let t2 = apply(t, &e);
        assert_eq!(apply(&t2, &set_heading(&t2, 9, 2)), t);
        assert_eq!(
            apply(&t2, &set_heading(&t2, 9, 3)),
            "intro\n### title\nmore"
        );
        assert_eq!(apply(&t2, &set_heading(&t2, 9, 0)), t);
    }

    #[test]
    fn blocks_toggle_over_selected_lines() {
        let t = "a\nb\nc";
        let e = toggle_block(t, (0, 5), Block::Bullet);
        assert_eq!(apply(t, &e), "- a\n- b\n- c");
        let on = apply(t, &e);
        assert_eq!(apply(&on, &toggle_block(&on, (0, 11), Block::Bullet)), t);
        assert_eq!(
            apply(&on, &toggle_block(&on, (0, 11), Block::Task)),
            "- [ ] a\n- [ ] b\n- [ ] c"
        );
        assert_eq!(apply("x", &toggle_block("x", (0, 0), Block::Quote)), "> x");
        assert_eq!(
            apply("# h", &toggle_block("# h", (1, 1), Block::Bullet)),
            "- h"
        );
        assert_eq!(
            apply("a\n\nb", &toggle_block("a\n\nb", (0, 4), Block::Bullet)),
            "- a\n\n- b"
        );
    }

    #[test]
    fn a_link_is_made_changed_and_taken_off() {
        let t = "see docs now";
        assert_eq!(link_address(t, (4, 8)), (String::new(), false));
        let e = set_link(t, (4, 8), " docs.rs/a b(1) ");
        let made = apply(t, &e);
        assert_eq!(made, "see [docs](https://docs.rs/a%20b%281%29) now");
        let after = made.find(" now").unwrap();
        assert_eq!(e.select, (after, after), "the next word is not in the link");
        // The caret in it, or part of it chosen: the whole link.
        for sel in [(6, 6), (5, 7), (9, 9)] {
            let at = "https://docs.rs/a%20b%281%29".to_string();
            assert_eq!(link_address(&made, sel), (at, true));
            let other = set_link(&made, sel, "http://b.io");
            assert_eq!(apply(&made, &other), "see [docs](http://b.io) now");
            assert_eq!(apply(&made, &set_link(&made, sel, "")), t);
        }
        // An address chosen is what the question starts with.
        assert_eq!(
            link_address("https://a.io", (0, 12)),
            ("https://a.io".to_string(), false)
        );
        // Nothing chosen: the address itself.
        assert_eq!(
            apply("- ", &set_link("- ", (0, 0), "a.io")),
            "- https://a.io"
        );
        let mail = "[me@a.io](mailto:me@a.io)";
        assert_eq!(apply("", &set_link("", (0, 0), "me@a.io")), mail);
        assert_eq!(apply("a b", &set_link("a b", (3, 3), "")), "a b");
        // Bold on part of the words goes on being bold; another link gives way.
        let t = "a **b** [c](https://x.io)";
        let e = set_link(t, (0, t.chars().count()), "y.io");
        assert_eq!(apply(t, &e), "[a **b** c](https://y.io)");
    }

    #[test]
    fn enter_continues_lists() {
        let apply_at = |t: &str, caret: usize| on_enter(t, caret).map(|e| (apply(t, &e), e.select));
        assert_eq!(apply_at("- a", 3), Some(("- a\n- ".to_string(), (6, 6))));
        assert_eq!(
            apply_at("  9. a", 6),
            Some(("  9. a\n  10. ".to_string(), (13, 13)))
        );
        assert_eq!(
            apply_at("- [x] a", 7),
            Some(("- [x] a\n- [ ] ".to_string(), (14, 14)))
        );
        assert_eq!(apply_at("> q", 3), Some(("> q\n> ".to_string(), (6, 6))));
        // An empty item ends the list.
        assert_eq!(apply_at("- a\n- ", 6), Some(("- a\n".to_string(), (4, 4))));
        assert_eq!(
            apply_at("- a\n  - ", 8),
            Some(("- a\n- ".to_string(), (6, 6)))
        );
        // Mid-item splits it; in the marker or plain text it is a newline.
        assert_eq!(apply_at("- ab", 3), Some(("- a\n- b".to_string(), (6, 6))));
        assert_eq!(apply_at("- ab", 1), None);
        assert_eq!(apply_at("plain", 5), None);
        assert_eq!(apply_at("```\n- a\n```", 7), None);
    }

    #[test]
    fn tab_indents_list_items_and_selections() {
        let t = "- a\n- b";
        let e = shift_indent(t, (5, 5), false).unwrap();
        assert_eq!(apply(t, &e), "- a\n  - b");
        assert_eq!(e.select, (7, 7));
        let out = apply(t, &e);
        let e = shift_indent(&out, (7, 7), true).unwrap();
        assert_eq!(apply(&out, &e), t);
        assert_eq!(shift_indent("plain", (2, 2), false), None);
        let e = shift_indent("a\nb", (0, 3), false).unwrap();
        assert_eq!(apply("a\nb", &e), "  a\n  b");
        // Nothing to take out: the key is still handled.
        let e = shift_indent("- a", (3, 3), true).unwrap();
        assert_eq!(apply("- a", &e), "- a");
    }

    #[test]
    fn checkboxes_toggle() {
        assert_eq!(toggle_task_line("- [ ] a"), Some("- [x] a".into()));
        assert_eq!(toggle_task_line("  * [x] a"), Some("  * [ ] a".into()));
        assert_eq!(toggle_task_line("- a"), None);
        assert_eq!(
            toggle_task_in("x\n- [ ] a\n- [ ] b", 2),
            Some("x\n- [ ] a\n- [x] b".into())
        );
        assert_eq!(toggle_task_in("x\n- [ ] a", 0), None);
        assert_eq!(toggle_task_in("```\n- [ ] a\n```", 1), None);
    }

    #[test]
    fn lines_move() {
        let t = "a\nb\nc";
        let e = move_lines(t, (2, 2), true).unwrap();
        assert_eq!(apply(t, &e), "b\na\nc");
        assert_eq!(e.select, (0, 0));
        let e = move_lines(t, (2, 2), false).unwrap();
        assert_eq!(apply(t, &e), "a\nc\nb");
        assert_eq!(e.select, (4, 4));
        assert_eq!(move_lines(t, (0, 0), true), None);
        assert_eq!(move_lines(t, (4, 4), false), None);
        let e = move_lines(t, (0, 3), false).unwrap();
        assert_eq!(apply(t, &e), "c\na\nb");
    }

    #[test]
    fn find_and_replace() {
        assert_eq!(find_all("Aa aA", "aa", false), vec![(0, 2), (3, 5)]);
        assert_eq!(find_all("Aa aA", "aa", true), vec![]);
        assert_eq!(find_all("aaaa", "aa", true), vec![(0, 2), (2, 4)]);
        assert_eq!(find_all("é x é", "é", true), vec![(0, 1), (4, 5)]);
        assert_eq!(find_all("x", "", true), vec![]);
    }

    #[test]
    fn queries_and_fuzzy() {
        let q = parse_query("Plan  budget");
        assert_eq!(q.terms, vec!["plan", "budget"]);
        assert!(q.matches("Q4 plan", "the budget"));
        assert!(!q.matches("Q4 plan", "nothing"));
        assert!(parse_query("").is_empty());
        assert!(
            fuzzy_score("mt", "Meeting today").unwrap() > fuzzy_score("mt", "A moment").unwrap()
        );
        assert_eq!(fuzzy_score("zz", "Meeting"), None);
        assert_eq!(fuzzy_score("", "x"), Some(0));
    }

    #[test]
    fn wiki_autocomplete_context() {
        assert_eq!(wiki_query_at("see [[Pl", 8), Some((6, "Pl".into())));
        assert_eq!(wiki_query_at("see [[Plan]] x", 14), None);
        assert_eq!(wiki_query_at("no links", 3), None);
    }

    #[test]
    fn the_preview_replaces_marks() {
        let doc = preview_doc("# H\n- a\n- [x] b\n> q\n```\ncode\n```\n---");
        let shown: Vec<&str> = doc.iter().map(|(s, _, _)| s.as_str()).collect();
        assert_eq!(
            shown,
            vec!["H", "•  a", "☑  b", "q", "code", "────────────────────"]
        );
        assert_eq!(doc[0].1, LineKind::Heading(1));
        assert_eq!(doc[4].2, 5);
    }

    #[test]
    fn tags_follow_the_rule_and_skip_code_and_headings() {
        let body = "# Title\nbuy #Milk and #todo, not #123 or `#code`\n```\n#fenced\n```\n## sub\n(#paren) a#b [[#wiki]] #a/b-";
        assert_eq!(tags(body), vec!["milk", "todo", "paren", "a/b"]);
    }

    #[test]
    fn a_search_highlight_marks_every_term_and_escapes() {
        let m = highlight_markup("Tom & <Jerry> tom", &["tom".into()]);
        assert_eq!(m.matches("<span").count(), 2);
        assert!(m.contains("&amp;") && m.contains("&lt;Jerry&gt;"));
        assert_eq!(highlight_markup("a<b", &[]), "a&lt;b");
        // Two growing and one shrinking character: same total length, shifted offsets.
        let odd = "\u{130}\u{130}\u{212a}x";
        assert_eq!(odd.to_lowercase().len(), odd.len());
        assert_eq!(highlight_markup(odd, &["x".into()]), odd);
    }

    #[test]
    fn underline_colour_and_callout_and_toggle_are_read_as_the_phone_writes_them() {
        let spans = inline_spans(
            "a <u>under</u> <span data-c=\"red\">r ==h==</span> <span data-c=\"x\">q</span>",
            0,
        );
        let has = |style: Style| spans.iter().any(|s| s.style == style);
        assert!(has(Style::Underline) && has(Style::Colour(0)) && has(Style::Highlight));
        assert!(
            !spans
                .iter()
                .any(|s| matches!(s.style, Style::Colour(n) if n > 0)),
            "x is no colour"
        );
        // The tags are marks, so they are hidden.
        let marks = spans.iter().filter(|s| s.style == Style::Mark).count();
        assert_eq!(marks, 8);
        assert_eq!(
            plain_inline("a <u>b</u> <span data-c=\"red\">c</span>"),
            "a b c"
        );

        assert_eq!(classify("> [!tip] text"), LineKind::Callout(1));
        assert_eq!(classify("> [!note]"), LineKind::Callout(0));
        assert_eq!(
            classify("> [!note] "),
            LineKind::Quote,
            "no text after the space"
        );
        assert_eq!(classify("> [!bogus] x"), LineKind::Quote);
        assert_eq!(
            classify("  > [!note] x"),
            LineKind::Quote,
            "only at the line's start"
        );
        assert_eq!(prefix_len("> [!tip] text", LineKind::Callout(1)), 2);

        let body = "<details>\n<summary>Why</summary>\nbecause\n</details>\n<details>\nno summary\n</details>\n<details>";
        assert_eq!(
            line_kinds(body),
            vec![
                LineKind::DetailsEdge,
                LineKind::Summary,
                LineKind::Text,
                LineKind::DetailsEdge,
                LineKind::Text,
                LineKind::Text,
                LineKind::Text,
                LineKind::Text
            ],
            "a toggle needs its summary; anything else stays text"
        );
        assert_eq!(card_lines(body, "")[0], "Why");
    }

    #[test]
    fn colouring_wraps_recolours_and_clears() {
        let text = "a word b";
        let e = set_colour(text, (2, 6), "red");
        assert_eq!(apply(text, &e), "a <span data-c=\"red\">word</span> b");
        let coloured = apply(text, &e);
        // Inside it: another colour replaces, the same one clears.
        let inside = (e.select.0 + 1, e.select.0 + 2);
        let blue = set_colour(&coloured, inside, "blue");
        assert_eq!(
            apply(&coloured, &blue),
            "a <span data-c=\"blue\">word</span> b"
        );
        let none = set_colour(&coloured, inside, "red");
        assert_eq!(apply(&coloured, &none), text);
    }

    #[test]
    fn the_quick_insert_filters_and_writes_the_phones_blocks() {
        assert_eq!(slash_items("").len(), 12);
        assert_eq!(slash_items("hea")[0].0, "heading1");
        assert_eq!(slash_items("fold")[0].0, "toggle");
        assert!(slash_items("zzz").is_empty());
        for (id, _, _) in SLASH_ITEMS {
            let (text, caret) = slash_text(id).unwrap();
            assert!(caret <= text.chars().count(), "{id}");
        }
        // Every inserted block is read back as what it is.
        assert_eq!(
            classify(slash_text("callout").unwrap().0.trim_end()),
            LineKind::Callout(0)
        );
        assert_eq!(
            line_kinds(slash_text("toggle").unwrap().0)[1],
            LineKind::Summary
        );
        assert_eq!(slash_query_at("a\n  /ta", 7), Some((4, "ta".into())));
        assert_eq!(slash_query_at("a /x", 4), None, "not alone on its line");
        assert_eq!(slash_query_at("/a b", 4), None);
    }

    #[test]
    fn insert_outline_and_counts() {
        let e = insert_block("a\n\nb", 2, "divider").unwrap();
        assert_eq!(apply("a\n\nb", &e), "a\n---\n\nb");
        let e = insert_block("a", 1, "callout").unwrap();
        assert_eq!(apply("a", &e), "a\n> [!note] ");
        assert_eq!(e.select, (12, 12));
        assert!(insert_block("a", 0, "bogus").is_none());
        let cleared = set_colour("<span data-c=\"red\">x</span>", (19, 20), "");
        assert_eq!(apply("<span data-c=\"red\">x</span>", &cleared), "x");
        let text = "# One\ntext\n```\n# not\n```\n## **Two** `x`";
        assert_eq!(
            outline(text),
            vec![(0, 1, "One".to_string()), (5, 2, "Two x".to_string())]
        );
        assert_eq!(counts("a bc  d\ne"), (4, 8));
        // Marks are not words; code is counted as it is written.
        assert_eq!(counts("- [ ] milk\n- [x] bread\n- [ ] "), (2, 9));
        assert_eq!(counts("## Plan\n1. **very** big\n> `so`\n---"), (4, 14));
        assert_eq!(counts("```\n- [ ] x\n```"), (4, 7));
        assert_eq!(counts("| a | b |\n|---|---|\n| c | d |"), (4, 10));
        assert_eq!(
            counts("<details>\n<summary>More</summary>\nin it\n</details>"),
            (3, 9)
        );
    }
}
