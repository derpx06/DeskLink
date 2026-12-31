//! A note's attachments in its text: a reference is a line of its own, put in, taken out and renamed as one.

use super::md::Edit;
use crate::device_links::notes::{self, AttRef};

/// The char offset where line `index` of `text` starts.
pub(crate) fn line_start(lines: &[&str], index: usize) -> usize {
    lines[..index].iter().map(|l| l.chars().count() + 1).sum()
}

/// What Backspace or Delete (`forward`) does at char `caret` of `text` when a
/// reference line is involved: the whole line goes (with one newline), so a
/// card is removed as a unit and its text never half-deleted. `None` when no
/// reference line is touched.
pub(crate) fn delete_edit(text: &str, caret: usize, forward: bool) -> Option<Edit> {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut at = 0;
    let mut index = 0;
    for (i, line) in lines.iter().enumerate() {
        let len = line.chars().count();
        if caret <= at + len {
            index = i;
            break;
        }
        at += len + 1;
        index = i;
    }
    let column = caret - at;
    let is_ref = |i: usize| lines.get(i).is_some_and(|l| notes::parse_ref(l).is_some());
    let target = if is_ref(index) {
        index
    } else if !forward && column == 0 && index > 0 && is_ref(index - 1) {
        index - 1
    } else if forward && column == lines[index].chars().count() && is_ref(index + 1) {
        index + 1
    } else {
        return None;
    };
    let start = line_start(&lines, target);
    let len = lines[target].chars().count();
    // The newline after it; the last line takes the one before.
    let (from, to) = if target + 1 < lines.len() {
        (start, start + len + 1)
    } else if start > 0 {
        (start - 1, start + len)
    } else {
        (start, start + len)
    };
    Some(Edit {
        start: from,
        end: to,
        text: String::new(),
        select: (from, from),
    })
}

/// `lines` at the end of `body`, each on its own line.
pub(crate) fn add_lines(body: &mut String, lines: &[String]) {
    if !body.is_empty() && !body.ends_with('\n') {
        body.push('\n');
    }
    body.push_str(&lines.join("\n"));
}

/// Puts `lines` (reference lines) after the line the caret is on: on an empty
/// line they take its place. A blank line follows when they end the text, so
/// the person can keep typing.
pub(crate) fn insert_edit(text: &str, caret: usize, lines: &[String]) -> Edit {
    let all: Vec<&str> = text.split('\n').collect();
    let mut at = 0;
    let mut index = 0;
    for (i, line) in all.iter().enumerate() {
        let len = line.chars().count();
        index = i;
        if caret <= at + len {
            break;
        }
        at += len + 1;
    }
    let current = all[index];
    let end = at + current.chars().count();
    let joined = lines.join("\n");
    let last = index + 1 == all.len();
    let (start, mut text) = if current.is_empty() {
        (at, joined)
    } else {
        (end, format!("\n{joined}"))
    };
    if last {
        text.push('\n');
    }
    let caret_after = start + text.chars().count();
    Edit {
        start,
        end: start,
        text,
        select: (caret_after, caret_after),
    }
}

/// Renames the reference on a line: only its text changes (`name` is cleaned:
/// one line, at most 80 characters).
pub(crate) fn renamed_line(reference: &AttRef, name: &str) -> String {
    let name: String = name
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(80)
        .collect();
    notes::format_ref(&AttRef {
        image: reference.image,
        name: name.trim().to_string(),
        hash: reference.hash.clone(),
    })
}

/// `text` without its attachment lines (for the counts, Copy and the like:
/// the words a person wrote).
pub(crate) fn without_refs(text: &str) -> String {
    if !text.contains("desklink-attachment:") {
        return text.to_string();
    }
    text.split('\n')
        .filter(|line| notes::parse_ref(line).is_none())
        .collect::<Vec<_>>()
        .join("\n")
}

/// "3 files" / "1 file".
pub(crate) fn files_words(count: usize) -> String {
    format!("{count} {}", if count == 1 { "file" } else { "files" })
}

/// The status line of a note's attachments (`None`: nothing to say).
pub(crate) fn status_words(status: &notes::NoteStatus) -> Option<String> {
    if status.failed > 0 {
        Some(format!(
            "{} of {} could not be fetched",
            files_words(status.failed),
            status.total
        ))
    } else if status.syncing > 0 {
        Some(format!(
            "Syncing {} of {}",
            status.syncing,
            files_words(status.total)
        ))
    } else if status.waiting > 0 {
        Some(format!(
            "Waiting for the device to send {} of {}",
            status.waiting,
            files_words(status.total)
        ))
    } else {
        None
    }
}
