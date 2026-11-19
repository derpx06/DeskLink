//! The Markdown logic of the Notes editor, as pure functions over text: what a
//! line is, which ranges of it are styled, the edits the toolbar and the keys
//! make, and what is read out of the text (tags, tasks, highlights, links,
//! headings, counts). A note stays plain text; nothing here is stored or sent.
//!
//! Offsets in an [`Edit`] and in the `sel`/`caret` arguments are char offsets
//! (what GtkTextBuffer counts); the byte offsets of a [`Span`] are within one
//! line (what `iter_at_line_index` takes).
//!
//! Sibling edges: none.

/// A note larger than this is shown as plain text (no live styling).
pub(super) const STYLE_LIMIT: usize = 200_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LineKind {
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
}

impl LineKind {
    fn is_list(self) -> bool {
        matches!(self, Self::Bullet | Self::Numbered | Self::Task { .. })
    }
}

/// The kind of every line (fences make the lines between them code).
pub(super) fn line_kinds(text: &str) -> Vec<LineKind> {
    let mut inside = false;
    text.split('\n')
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
        .collect()
}

fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start_matches([' ', '\t']).len()
}

/// The kind of one line outside any fence.
pub(super) fn classify(line: &str) -> LineKind {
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
pub(super) fn prefix_len(line: &str, kind: LineKind) -> usize {
    let indent = indent_of(line);
    match kind {
        LineKind::Heading(level) => level as usize + 1,
        LineKind::Quote => indent + 1 + usize::from(line[indent + 1..].starts_with(' ')),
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
pub(super) enum Style {
    Bold,
    Italic,
    Strike,
    Code,
    Highlight,
    Link,
    Url,
    Wiki,
    Tag,
    /// Syntax: the stars, the backticks, the brackets.
    Mark,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Span {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) style: Style,
    /// The link target, the wiki title, the tag name.
    pub(super) data: Option<String>,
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

/// The styled byte ranges of a line: its marker (dim), a checked task's
/// words, then the inline styles.
pub(super) fn line_spans(line: &str, kind: LineKind) -> Vec<Span> {
    let mut out = Vec::new();
    match kind {
        LineKind::Fence | LineKind::Code | LineKind::Table | LineKind::Rule => return out,
        _ => {}
    }
    let prefix = prefix_len(line, kind);
    if prefix > 0 {
        out.push(Span::new(0, prefix, Style::Mark));
    }
    out.extend(inline_spans(line, prefix));
    out
}

/// The inline styles of `line` from byte `from`, outer ranges first.
pub(super) fn inline_spans(line: &str, from: usize) -> Vec<Span> {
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
pub(super) fn link_at(line: &str, at: usize) -> Option<Span> {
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
pub(super) fn safe_url(url: &str) -> Option<String> {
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
pub(super) struct Edit {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) text: String,
    pub(super) select: (usize, usize),
}

/// The text after an edit (tests, and the preview of a replace).
#[cfg(test)]
pub(super) fn apply(text: &str, edit: &Edit) -> String {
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

/// Wraps the selection in `open`/`close` (bold, italic...), or unwraps it when
/// it is wrapped already. With no selection the word at the caret, or an empty
/// pair with the caret inside.
pub(super) fn toggle_wrap(text: &str, sel: (usize, usize), open: &str, close: &str) -> Edit {
    let chars: Vec<char> = text.chars().collect();
    let (mut a, mut b) = (
        sel.0.min(sel.1).min(chars.len()),
        sel.0.max(sel.1).min(chars.len()),
    );
    let (ol, cl) = (open.chars().count(), close.chars().count());
    if a == b {
        while a > 0 && is_word(chars[a - 1]) {
            a -= 1;
        }
        while b < chars.len() && is_word(chars[b]) {
            b += 1;
        }
        if a == b {
            return Edit {
                start: sel.0,
                end: sel.0,
                text: format!("{open}{close}"),
                select: (sel.0 + ol, sel.0 + ol),
            };
        }
    }
    let inner = chars_of(text, a, b);
    // The marks are inside the selection.
    if inner.chars().count() >= ol + cl && inner.starts_with(open) && inner.ends_with(close) {
        let bare = chars_of(&inner, ol, inner.chars().count() - cl);
        let len = bare.chars().count();
        return Edit {
            start: a,
            end: b,
            text: bare,
            select: (a, a + len),
        };
    }
    // The marks are just outside it. A single star beside another is a
    // different mark (bold), not this one.
    let star = open
        .chars()
        .next()
        .filter(|c| ol == 1 && "*_~=".contains(*c));
    let run =
        |it: &mut dyn Iterator<Item = char>| star.map_or(1, |s| it.take_while(|c| *c == s).count());
    let before_run = run(&mut chars[..a].iter().rev().copied());
    let after_run = run(&mut chars[b..].iter().copied());
    let outside = a >= ol
        && b + cl <= chars.len()
        && chars[a - ol..a].iter().collect::<String>() == open
        && chars[b..b + cl].iter().collect::<String>() == close
        && (star.is_none() || (before_run % 2 == 1 && after_run % 2 == 1));
    if outside {
        let len = b - a;
        return Edit {
            start: a - ol,
            end: b + cl,
            text: inner,
            select: (a - ol, a - ol + len),
        };
    }
    let len = b - a;
    Edit {
        start: a,
        end: b,
        text: format!("{open}{inner}{close}"),
        select: (a + ol, a + ol + len),
    }
}

/// Makes the caret's line a heading of `level`, or a plain line when it is
/// one of that level already (or `level` is 0).
pub(super) fn set_heading(text: &str, caret: usize, level: u8) -> Edit {
    let doc = Doc::new(text);
    let at = doc.line_of(caret);
    let line = doc.lines[at];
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
pub(super) enum Block {
    Quote,
    Bullet,
    Numbered,
    Task,
}

/// Turns the lines of the selection into a quote or a list, or back to plain
/// lines when they all are one already.
pub(super) fn toggle_block(text: &str, sel: (usize, usize), block: Block) -> Edit {
    let doc = Doc::new(text);
    let kinds = line_kinds(text);
    let (first, last) = doc.range(sel);
    let wanted = |kind: LineKind| match block {
        Block::Quote => kind == LineKind::Quote,
        Block::Bullet => kind == LineKind::Bullet,
        Block::Numbered => kind == LineKind::Numbered,
        Block::Task => matches!(kind, LineKind::Task { .. }),
    };
    let blank = |i: usize| doc.lines[i].trim().is_empty();
    let targets: Vec<usize> = (first..=last)
        .filter(|i| !blank(*i) || first == last)
        .collect();
    let all = targets.iter().all(|i| wanted(kinds[*i]));
    let mut number = 0;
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
            number += 1;
            let marker = match block {
                Block::Quote => "> ".to_string(),
                Block::Bullet => "- ".to_string(),
                Block::Numbered => format!("{number}. "),
                Block::Task => "- [ ] ".to_string(),
            };
            format!("{indent}{marker}{rest}")
        })
        .collect();
    doc.replace(first, last, &new, sel)
}

/// A link around the selection: `[words](https://)` with the address selected,
/// or, when the selection is an address, `[link](address)`.
pub(super) fn insert_link(text: &str, sel: (usize, usize)) -> Edit {
    let (a, b) = (sel.0.min(sel.1), sel.0.max(sel.1));
    let picked = chars_of(text, a, b);
    if safe_url(picked.trim()).is_some() {
        return Edit {
            start: a,
            end: b,
            text: format!("[link]({})", picked.trim()),
            select: (a + 1, a + 5),
        };
    }
    let words = if picked.is_empty() {
        "link".to_string()
    } else {
        picked
    };
    let w = words.chars().count();
    Edit {
        start: a,
        end: b,
        text: format!("[{words}](https://)"),
        select: (a + w + 3, a + w + 11),
    }
}

/// A divider under the caret's line (on the line itself when it is empty). A
/// blank line goes before it: a line of dashes straight under words would make
/// them a heading.
pub(super) fn insert_rule(text: &str, caret: usize) -> Edit {
    let doc = Doc::new(text);
    let at = doc.line_of(caret);
    let end = doc.end_of(at);
    let insert = if doc.lines[at].trim().is_empty() {
        "---"
    } else {
        "\n\n---"
    };
    let caret = end + insert.chars().count();
    Edit {
        start: end,
        end,
        text: insert.to_string(),
        select: (caret, caret),
    }
}

/// What Enter does at `caret` in a list or quote: the next item (the next
/// number, an open checkbox), or, on an empty item, the end of the list.
/// `None`: Enter is a plain newline.
pub(super) fn on_enter(text: &str, caret: usize) -> Option<Edit> {
    let doc = Doc::new(text);
    let kinds = line_kinds(text);
    let at = doc.line_of(caret);
    let (line, kind) = (doc.lines[at], kinds[at]);
    if !(kind.is_list() || kind == LineKind::Quote) {
        return None;
    }
    let prefix = prefix_len(line, kind);
    let column = caret - doc.starts[at];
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
    let insert = format!("\n{indent}{marker}");
    let to = caret + insert.chars().count();
    Some(Edit {
        start: caret,
        end: caret,
        text: insert,
        select: (to, to),
    })
}

/// Tab and Shift+Tab on list items (and on any lines of a multi-line
/// selection): two spaces in or out. `None` on a plain line: Tab is a tab.
pub(super) fn shift_indent(text: &str, sel: (usize, usize), outdent: bool) -> Option<Edit> {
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
            } else if line.trim().is_empty() {
                line.to_string()
            } else {
                format!("  {line}")
            }
        })
        .collect();
    Some(doc.replace(first, last, &new, sel))
}

/// A task line with its box flipped (`None` for any other line).
pub(super) fn toggle_task_line(line: &str) -> Option<String> {
    let kind = classify(line);
    let LineKind::Task { done } = kind else {
        return None;
    };
    let at = indent_of(line) + 3;
    let mark = if done { " " } else { "x" };
    Some(format!("{}{mark}{}", &line[..at], &line[at + 1..]))
}

/// A body with the task on line `index` flipped.
pub(super) fn toggle_task_in(body: &str, index: usize) -> Option<String> {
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
pub(super) fn move_lines(text: &str, sel: (usize, usize), up: bool) -> Option<Edit> {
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

/// Words: runs of text with a letter or digit in them.
pub(super) fn word_count(text: &str) -> usize {
    text.split_whitespace()
        .filter(|w| w.chars().any(char::is_alphanumeric))
        .count()
}

/// Minutes to read `words` at 230 a minute, 0 for no words.
pub(super) fn reading_minutes(words: usize) -> usize {
    words.div_ceil(230)
}

/// "412 words · 2,380 characters · 2 min read".
pub(super) fn counts_words(text: &str) -> String {
    let words = word_count(text);
    let chars = text.chars().count();
    let plural = |n: usize, one: &str| {
        if n == 1 {
            format!("{n} {one}")
        } else {
            format!("{n} {one}s")
        }
    };
    let mut out = format!("{} · {}", plural(words, "word"), plural(chars, "character"));
    if words > 0 {
        out.push_str(&format!(" · {} min read", reading_minutes(words)));
    }
    out
}

/// Every line of the text with its kind, fences skipped for the readers below.
fn prose(text: &str) -> impl Iterator<Item = (usize, &str, LineKind)> {
    text.split('\n')
        .zip(line_kinds(text))
        .enumerate()
        .filter(|(_, (_, kind))| !matches!(kind, LineKind::Code | LineKind::Fence))
        .map(|(i, (line, kind))| (i, line, kind))
}

fn spans_of(line: &str, kind: LineKind, style: Style) -> impl Iterator<Item = Span> {
    inline_spans(line, prefix_len(line, kind))
        .into_iter()
        .filter(move |s| s.style == style)
}

/// The #tags of a text, lowercase, each once, in order of appearance.
pub(super) fn hashtags(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (_, line, kind) in prose(text) {
        if matches!(kind, LineKind::Table) {
            continue;
        }
        for span in spans_of(line, kind, Style::Tag) {
            let tag = span.data.unwrap_or_default();
            if !out.contains(&tag) {
                out.push(tag);
            }
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Task {
    pub(super) line: usize,
    pub(super) done: bool,
    pub(super) text: String,
}

/// Every `- [ ]` and `- [x]` line.
pub(super) fn tasks(text: &str) -> Vec<Task> {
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Highlight {
    pub(super) line: usize,
    pub(super) text: String,
}

/// Every `==highlighted==` run.
pub(super) fn highlights(text: &str) -> Vec<Highlight> {
    let mut out = Vec::new();
    for (line_no, line, kind) in prose(text) {
        if kind == LineKind::Table {
            continue;
        }
        for span in spans_of(line, kind, Style::Highlight) {
            out.push(Highlight {
                line: line_no,
                text: plain_inline(&line[span.start + 2..span.end - 2]),
            });
        }
    }
    out
}

/// The titles of the `[[wiki links]]` of a text.
pub(super) fn wikilinks(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (_, line, kind) in prose(text) {
        for span in spans_of(line, kind, Style::Wiki) {
            let title = span.data.unwrap_or_default();
            if !out.iter().any(|t| t.eq_ignore_ascii_case(&title)) {
                out.push(title);
            }
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Heading {
    pub(super) level: u8,
    pub(super) text: String,
    pub(super) line: usize,
}

/// The headings, for the outline.
pub(super) fn headings(text: &str) -> Vec<Heading> {
    prose(text)
        .filter_map(|(line_no, line, kind)| match kind {
            LineKind::Heading(level) => Some(Heading {
                level,
                text: plain_inline(line[prefix_len(line, kind)..].trim_end_matches([' ', '#'])),
                line: line_no,
            }),
            _ => None,
        })
        .collect()
}

/// A line's words with the marks of its inline styles left out.
pub(super) fn plain_inline(line: &str) -> String {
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
            at = end;
        }
    }
    out.push_str(&line[at..]);
    out
}

/// A note's first words other than its title as plain words, for a card.
pub(super) fn plain_line(line: &str) -> String {
    let kind = classify(line);
    let rest = match kind {
        LineKind::Rule | LineKind::Fence => "",
        _ => &line[prefix_len(line, kind)..],
    };
    plain_inline(rest.trim())
}

/// Whether `body` links to the note called `title` with `[[title]]`.
pub(super) fn links_to(body: &str, title: &str) -> bool {
    !title.trim().is_empty()
        && body.contains("[[")
        && wikilinks(body)
            .iter()
            .any(|t| t.eq_ignore_ascii_case(title.trim()))
}

/// While typing `[[` + words: where the words start (char offset) and the words.
pub(super) fn wiki_query_at(text: &str, caret: usize) -> Option<(usize, String)> {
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
pub(super) fn find_all(text: &str, needle: &str, case_sensitive: bool) -> Vec<(usize, usize)> {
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

/// The text with every range replaced.
pub(super) fn replace_ranges(text: &str, ranges: &[(usize, usize)], with: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut at = 0;
    for (a, b) in ranges {
        out.extend(&chars[at..*a]);
        out.push_str(with);
        at = *b;
    }
    out.extend(&chars[at..]);
    out
}

// ── Search, switcher ───────────────────────────────────────────────────────

/// A search: words that must all appear, and #tags that must all be there.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct Query {
    pub(super) terms: Vec<String>,
    pub(super) tags: Vec<String>,
}

pub(super) fn parse_query(text: &str) -> Query {
    let mut query = Query::default();
    for word in text.split_whitespace() {
        match word.strip_prefix('#').filter(|tag| !tag.is_empty()) {
            Some(tag) => query.tags.push(tag.to_lowercase()),
            None => query.terms.push(word.to_lowercase()),
        }
    }
    query
}

impl Query {
    pub(super) fn is_empty(&self) -> bool {
        self.terms.is_empty() && self.tags.is_empty()
    }

    pub(super) fn matches(&self, title: &str, body: &str, tags: &[String]) -> bool {
        let tagged = |wanted: &String| {
            tags.iter()
                .any(|t| t == wanted || t.starts_with(&format!("{wanted}/")))
        };
        if !self.tags.iter().all(tagged) {
            return false;
        }
        if self.terms.is_empty() {
            return true;
        }
        let hay = format!("{title}\n{body}").to_lowercase();
        self.terms.iter().all(|t| hay.contains(t))
    }
}

/// How well `query` matches `candidate` as letters in order (`None`: not at
/// all); a higher score is a better match: letters that start words and
/// letters in a row count more.
pub(super) fn fuzzy_score(query: &str, candidate: &str) -> Option<u32> {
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
pub(super) fn preview_doc(text: &str) -> Vec<(String, LineKind, usize)> {
    let mut out = Vec::new();
    for (source, (line, kind)) in text.split('\n').zip(line_kinds(text)).enumerate() {
        let indent = &line[..indent_of(line).min(line.len())];
        let display = match kind {
            LineKind::Fence => continue,
            LineKind::Heading(_) | LineKind::Quote => line[prefix_len(line, kind)..].to_string(),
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

/// The note as plain words: no marks, `[text](url)` as `text (url)`.
pub(super) fn plain_text(text: &str) -> String {
    let mut out = Vec::new();
    for (line, kind) in text.split('\n').zip(line_kinds(text)) {
        match kind {
            LineKind::Fence => continue,
            LineKind::Code | LineKind::Table => out.push(line.to_string()),
            LineKind::Rule => out.push("----".to_string()),
            _ => {
                let prefix = prefix_len(line, kind);
                let lead = match kind {
                    LineKind::Bullet => format!("{}- ", &line[..indent_of(line)]),
                    LineKind::Task { done } => {
                        format!(
                            "{}{} ",
                            &line[..indent_of(line)],
                            if done { "[x]" } else { "[ ]" }
                        )
                    }
                    LineKind::Numbered => line[..prefix].to_string(),
                    _ => String::new(),
                };
                out.push(format!("{lead}{}", inline_plain_with_urls(&line[prefix..])));
            }
        }
    }
    out.join("\n")
}

fn inline_plain_with_urls(line: &str) -> String {
    let spans = inline_spans(line, 0);
    let mut out = String::new();
    let mut at = 0;
    let mut pending: Vec<(usize, String)> = Vec::new();
    let mut marks: Vec<(usize, usize)> = Vec::new();
    for span in &spans {
        match span.style {
            Style::Mark => marks.push((span.start, span.end)),
            Style::Link => pending.push((span.end, span.data.clone().unwrap_or_default())),
            _ => {}
        }
    }
    marks.sort_unstable();
    let mut cuts: Vec<(usize, usize, Option<String>)> =
        marks.into_iter().map(|(a, b)| (a, b, None)).collect();
    // The `](url)` mark of a link is where its address goes.
    for (end, url) in pending {
        if let Some(cut) = cuts.iter_mut().find(|(a, _, _)| *a == end) {
            cut.2 = Some(url);
        }
    }
    for (start, end, url) in cuts {
        if start >= at {
            out.push_str(&line[at..start]);
            if let Some(url) = url {
                out.push_str(&format!(" ({url})"));
            }
            at = end;
        }
    }
    out.push_str(&line[at..]);
    out
}

pub(super) fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn inline_html(line: &str) -> String {
    let spans = inline_spans(line, 0);
    // (position, closing?, span length, markup)
    let mut events: Vec<(usize, bool, usize, String)> = Vec::new();
    let mut skip: Vec<(usize, usize)> = Vec::new();
    for s in &spans {
        let len = s.end - s.start;
        let tag = match s.style {
            Style::Bold => Some(("<strong>".to_string(), "</strong>".to_string())),
            Style::Italic => Some(("<em>".to_string(), "</em>".to_string())),
            Style::Strike => Some(("<s>".to_string(), "</s>".to_string())),
            Style::Code => Some(("<code>".to_string(), "</code>".to_string())),
            Style::Highlight => Some(("<mark>".to_string(), "</mark>".to_string())),
            Style::Link | Style::Url => s.data.as_deref().and_then(safe_url).map(|u| {
                (
                    format!("<a href=\"{}\">", escape_html(&u)),
                    "</a>".to_string(),
                )
            }),
            Style::Mark => {
                skip.push((s.start, s.end));
                None
            }
            _ => None,
        };
        if let Some((open, close)) = tag {
            events.push((s.start, false, usize::MAX - len, open));
            events.push((s.end, true, len, close));
        }
    }
    events.sort_by_key(|(pos, closing, len, _)| (*pos, !*closing, *len));
    let mut out = String::new();
    let mut at = 0;
    let mut events = events.into_iter().peekable();
    let emit = |from: usize, to: usize, out: &mut String| {
        let mut piece = from;
        for (a, b) in skip.iter().copied().filter(|(a, b)| *a >= from && *b <= to) {
            out.push_str(&escape_html(&line[piece..a]));
            piece = b;
        }
        out.push_str(&escape_html(&line[piece..to]));
    };
    while let Some((pos, _, _, markup)) = events.next() {
        if pos > at {
            emit(at, pos, &mut out);
            at = pos;
        }
        out.push_str(&markup);
    }
    emit(at, line.len(), &mut out);
    out
}

/// The note as an HTML fragment (the text escaped; links only http, https and
/// mail), for "Copy as rich text".
pub(super) fn to_html(text: &str) -> String {
    let mut out = String::new();
    let mut open_list: Option<&str> = None;
    let mut paragraph: Vec<String> = Vec::new();
    let mut code = false;
    let flush = |out: &mut String, paragraph: &mut Vec<String>| {
        if !paragraph.is_empty() {
            out.push_str(&format!("<p>{}</p>\n", paragraph.join("<br>")));
            paragraph.clear();
        }
    };
    for (line, kind) in text.split('\n').zip(line_kinds(text)) {
        let list_tag = match kind {
            LineKind::Bullet | LineKind::Task { .. } => Some("ul"),
            LineKind::Numbered => Some("ol"),
            _ => None,
        };
        if open_list.is_some() && open_list != list_tag {
            out.push_str(&format!("</{}>\n", open_list.take().unwrap_or("ul")));
        }
        match kind {
            LineKind::Fence => {
                flush(&mut out, &mut paragraph);
                out.push_str(if code { "</pre>\n" } else { "<pre>" });
                code = !code;
            }
            LineKind::Code | LineKind::Table => {
                out.push_str(&escape_html(line));
                out.push('\n');
            }
            LineKind::Heading(n) => {
                flush(&mut out, &mut paragraph);
                out.push_str(&format!(
                    "<h{n}>{}</h{n}>\n",
                    inline_html(&line[prefix_len(line, kind)..])
                ));
            }
            LineKind::Rule => {
                flush(&mut out, &mut paragraph);
                out.push_str("<hr>\n");
            }
            LineKind::Quote => {
                flush(&mut out, &mut paragraph);
                out.push_str(&format!(
                    "<blockquote>{}</blockquote>\n",
                    inline_html(&line[prefix_len(line, kind)..])
                ));
            }
            LineKind::Bullet | LineKind::Numbered | LineKind::Task { .. } => {
                flush(&mut out, &mut paragraph);
                if open_list.is_none() {
                    let tag = list_tag.unwrap_or("ul");
                    out.push_str(&format!("<{tag}>\n"));
                    open_list = Some(tag);
                }
                let box_ = match kind {
                    LineKind::Task { done: true } => "&#9745; ",
                    LineKind::Task { done: false } => "&#9744; ",
                    _ => "",
                };
                out.push_str(&format!(
                    "<li>{box_}{}</li>\n",
                    inline_html(&line[prefix_len(line, kind)..])
                ));
            }
            LineKind::Text if line.trim().is_empty() => flush(&mut out, &mut paragraph),
            LineKind::Text => paragraph.push(inline_html(line)),
        }
    }
    flush(&mut out, &mut paragraph);
    if let Some(tag) = open_list {
        out.push_str(&format!("</{tag}>\n"));
    }
    if code {
        out.push_str("</pre>\n");
    }
    out
}

// ── Templates ──────────────────────────────────────────────────────────────

/// (name, title, body) of the "New from template" choices; `today` is the date
/// the templates carry.
pub(super) fn templates(today: &str) -> [(&'static str, String, String); 4] {
    [
        ("Blank", String::new(), String::new()),
        (
            "Meeting",
            format!("Meeting {today}"),
            "## Attendees\n- \n\n## Agenda\n1. \n\n## Notes\n\n## Action items\n- [ ] \n"
                .to_string(),
        ),
        (
            "Checklist",
            "Checklist".to_string(),
            "- [ ] \n- [ ] \n- [ ] \n".to_string(),
        ),
        (
            "Journal",
            format!("Journal {today}"),
            "## Today\n\n## Grateful for\n- \n\n## Tomorrow\n- [ ] \n".to_string(),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sp(line: &str) -> Vec<(usize, usize, Style)> {
        line_spans(line, classify(line))
            .into_iter()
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
    fn hashtags_skip_headings_numbers_and_code() {
        let text =
            "# Title\n#Work and #home_1 #2024 #a/b-\n`#code`\n```\n#fenced\n```\nC# and issue#5";
        assert_eq!(hashtags(text), vec!["work", "home_1", "a/b"]);
    }

    #[test]
    fn tasks_highlights_wikilinks_headings() {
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
        assert_eq!(
            highlights(text),
            vec![
                Highlight {
                    line: 6,
                    text: "key".into()
                },
                Highlight {
                    line: 6,
                    text: "two words".into()
                }
            ]
        );
        assert_eq!(wikilinks(text), vec!["Other"]);
        assert_eq!(
            headings(text),
            vec![Heading {
                level: 2,
                text: "Plan #x".into(),
                line: 0
            }]
        );
        assert!(links_to(text, "OTHER"));
        assert!(!links_to(text, "Plan"));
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
            apply(t, &toggle_block(t, (0, 5), Block::Numbered)),
            "1. a\n2. b\n3. c"
        );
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
            apply("a\n\nb", &toggle_block("a\n\nb", (0, 4), Block::Numbered)),
            "1. a\n\n2. b"
        );
    }

    #[test]
    fn links_and_rules_are_inserted() {
        let e = insert_link("see docs now", (4, 8));
        assert_eq!(apply("see docs now", &e), "see [docs](https://) now");
        assert_eq!(e.select, (11, 19));
        let e = insert_link("https://a.io", (0, 12));
        assert_eq!(apply("https://a.io", &e), "[link](https://a.io)");
        let e = insert_link("", (0, 0));
        assert_eq!(apply("", &e), "[link](https://)");
        assert_eq!(
            apply("one\ntwo", &insert_rule("one\ntwo", 1)),
            "one\n\n---\ntwo"
        );
        assert_eq!(
            apply("one\n\ntwo", &insert_rule("one\n\ntwo", 4)),
            "one\n---\ntwo"
        );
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
    fn counts_and_reading_time() {
        assert_eq!(word_count("Hello, world - # 12"), 3);
        assert_eq!(word_count("  \n "), 0);
        assert_eq!(reading_minutes(0), 0);
        assert_eq!(reading_minutes(1), 1);
        assert_eq!(reading_minutes(230), 1);
        assert_eq!(reading_minutes(231), 2);
        assert_eq!(counts_words("one"), "1 word · 3 characters · 1 min read");
        assert_eq!(counts_words(""), "0 words · 0 characters");
    }

    #[test]
    fn find_and_replace() {
        assert_eq!(find_all("Aa aA", "aa", false), vec![(0, 2), (3, 5)]);
        assert_eq!(find_all("Aa aA", "aa", true), vec![]);
        assert_eq!(find_all("aaaa", "aa", true), vec![(0, 2), (2, 4)]);
        assert_eq!(find_all("é x é", "é", true), vec![(0, 1), (4, 5)]);
        assert_eq!(replace_ranges("é x é", &[(0, 1), (4, 5)], "e"), "e x e");
        assert_eq!(find_all("x", "", true), vec![]);
    }

    #[test]
    fn queries_and_fuzzy() {
        let q = parse_query("Plan #Work budget");
        assert_eq!(q.terms, vec!["plan", "budget"]);
        assert_eq!(q.tags, vec!["work"]);
        let tags = vec!["work/q4".to_string()];
        assert!(q.matches("Q4 plan", "the budget", &tags));
        assert!(!q.matches("Q4 plan", "nothing", &tags));
        assert!(!q.matches("Q4 plan", "the budget", &[]));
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
    fn plain_text_drops_marks_and_keeps_addresses() {
        assert_eq!(
            plain_text(
                "# Title\n**bold** and [site](https://a.io)\n- [x] done\n> quoted\n```\n*raw*\n```"
            ),
            "Title\nbold and site (https://a.io)\n[x] done\nquoted\n*raw*"
        );
    }

    #[test]
    fn rich_text_is_escaped_html() {
        assert_eq!(
            to_html("# A <b>\nx **y** [z](https://a.io)\n- one\n- [x] two\n\n1. n"),
            "<h1>A &lt;b&gt;</h1>\n<p>x <strong>y</strong> <a href=\"https://a.io\">z</a></p>\n<ul>\n<li>one</li>\n<li>&#9745; two</li>\n</ul>\n<ol>\n<li>n</li>\n</ol>\n"
        );
        assert_eq!(to_html("[x](javascript:alert(1))"), "<p>x</p>\n");
        assert_eq!(
            to_html("```\n<a>\n```"),
            "<pre><a>\n</pre>\n".replace("<a>", "&lt;a&gt;")
        );
    }

    #[test]
    fn templates_carry_the_date() {
        let all = templates("2026-11-19");
        assert_eq!(all[1].1, "Meeting 2026-11-19");
        assert!(all[1].2.contains("- [ ] "));
        assert_eq!(all[0].2, "");
    }
}
