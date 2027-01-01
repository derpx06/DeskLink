//! Notes for a native window: the list, one note, what can be done with it, and how its Markdown is drawn and edited.
//!
//! A window counts text in UTF-16 units; the rules in `present::notes::md` count characters (edits) and bytes (spans).
//! They meet here and nowhere else.

use std::collections::BTreeMap;
use std::path::PathBuf;

use base64::Engine as _;
use gtk::glib::TimeZone;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::desktop_env::clock_12h;
use crate::device_links::daemon::DaemonHandle;
use crate::device_links::desk_features::ready_devices;
use crate::device_links::notes::{self as store, Note};
use crate::present::notes::md::{self, Block, Edit, LineKind, Style};
use crate::present::notes::{att, local, reminder};
use crate::present::notes::{
    grid_preview, modified_words, note_text, now_secs, saved_words, View, INDEX_LIMIT,
};

// ── The list ──────────────────────────────────────────────────────────────

#[derive(Default, Deserialize)]
#[serde(default)]
pub(crate) struct Wanted {
    view: String,
    query: String,
    tag: Option<String>,
    /// Of the to-dos: "open", "done" or "all".
    tasks: String,
    /// No more cards than this; all of them without it.
    limit: Option<usize>,
}

pub(crate) fn list(daemon: &DaemonHandle, wanted: &Wanted) -> Value {
    let view = View::from_key(&wanted.view).unwrap_or(View::All);
    let query = md::parse_query(&wanted.query);
    let now = now_secs();
    let all = store::notes();
    let kept = local::read(Clone::clone);
    let source = if view == View::Trash {
        store::trashed_notes()
    } else {
        all.clone()
    };
    let shown: Vec<&Note> = source
        .iter()
        .filter(|note| view.includes(note, now * 1000))
        .collect();
    let mut tags: BTreeMap<String, usize> = BTreeMap::new();
    if !view.is_items() {
        for tag in shown.iter().flat_map(|note| md::tags(&note.body)) {
            *tags.entry(tag).or_default() += 1;
        }
    }
    let mut tags: Vec<_> = tags.into_iter().collect();
    // Most used first; names in order among equals.
    tags.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    // A tag nobody has any more is let go.
    let tag = wanted
        .tag
        .as_ref()
        .filter(|tag| tags.iter().any(|(name, _)| name == *tag));
    let found = |note: &&&Note| {
        query.matches(&note.label(), &note.body)
            && tag.is_none_or(|tag| md::tags(&note.body).contains(tag))
    };
    let (none, words) = if query.is_empty() {
        view.empty()
    } else {
        ("Nothing matches", "Try other words, or clear the search.")
    };
    let books = store::notebooks(&paired(daemon));
    let (same, different) = store::duplicate_copies_preview();
    json!({
        "views": View::ALL.map(|view| json!({ "key": view.key(), "title": view.title() })),
        "view": view.key(),
        "any": !all.is_empty() || !store::trashed_notes().is_empty(),
        "elsewhere": all.is_empty() && !store::every_note().is_empty(),
        "books": books.iter().map(|book| json!({
            "id": book.id,
            "name": if book.paired { book.name.clone() } else { format!("{} (not paired)", book.name) },
            "paired": book.paired,
            "notes": book.notes,
        })).collect::<Vec<_>>(),
        "book": store::selected(),
        "tags": tags.iter().take(12).map(|(name, _)| name).collect::<Vec<_>>(),
        "tag": tag,
        "none": { "title": none, "words": words },
        "copies": { "same": same, "different": different },
        "cards": if view.is_items() { Vec::new() } else { shown.iter().filter(found).take(wanted.limit.unwrap_or(usize::MAX)).map(|note| card(note, &kept, now)).collect() },
        "tasks": if view == View::Tasks { tasks(&shown, &wanted.tasks, &query) } else { Vec::new() },
        "reminders": if view == View::Reminders { reminders(&all, &kept, &query, now) } else { Vec::new() },
    })
}

fn paired(daemon: &DaemonHandle) -> Vec<(String, String)> {
    let devices = daemon.devices();
    devices
        .into_iter()
        .filter(|device| device.trusted)
        .map(|device| (device.id, device.name))
        .collect()
}

fn card(note: &Note, kept: &local::Local, now: i64) -> Value {
    let (preview, more) = grid_preview(note);
    json!({
        "id": note.id,
        "title": note.label(),
        "icon": note.field_str("icon"),
        "cover": note.field_str("cover"),
        "preview": preview,
        "more": more,
        "pinned": note.pinned,
        "archived": note.is_archived(),
        "trashed": note.is_trashed(),
        "when": modified_words(note.modified),
        "reminder": kept.reminder(&note.id).map(|r| chip(&r, now)),
        // Has one a window can show as the card's picture.
        "picture": store::entries_of(note)
            .into_iter()
            .find(|file| file.live && store::is_image(&file.mime) && is_here(&file.hash))
            .map(|file| file.hash),
    })
}

fn is_here(hash: &str) -> bool {
    store::att_blobs().is_some_and(|blobs| blobs.has(hash))
}

fn chip(r: &reminder::Reminder, now: i64) -> Value {
    json!({
        "words": reminder::chip_words(r, now, &TimeZone::local(), clock_12h()),
        "late": reminder::overdue(r, now),
    })
}

fn tasks(shown: &[&Note], which: &str, query: &md::Query) -> Vec<Value> {
    shown
        .iter()
        .filter(|note| note.body.len() <= INDEX_LIMIT)
        .flat_map(|note| {
            md::tasks(&note.body)
                .into_iter()
                .map(move |task| (note, task))
        })
        .filter(|(_, task)| which == "all" || task.done == (which == "done"))
        .filter(|(note, task)| query.matches(&task.text, &note.label()))
        .map(|(note, task)| {
            json!({
                "note": note.id,
                "line": task.line,
                "done": task.done,
                "words": if task.text.is_empty() { "(empty task)" } else { &task.text },
                "from": note.label(),
            })
        })
        .collect()
}

fn reminders(all: &[Note], kept: &local::Local, query: &md::Query, now: i64) -> Vec<Value> {
    let tz = TimeZone::local();
    let mut last = None;
    kept.reminders_by_time(now)
        .into_iter()
        .filter_map(|(id, r)| Some((all.iter().find(|note| note.id == id)?, r)))
        .filter_map(|(note, r)| {
            let label = note.label();
            let what = if r.text.trim().is_empty() {
                label.clone()
            } else {
                r.text.trim().to_string()
            };
            query.matches(&what, &label).then(|| {
                let group = reminder::group_of(&r, now, &tz);
                let first = last.replace(group) != Some(group);
                json!({
                    "note": note.id,
                    "group": first.then(|| group.words()),
                    "words": what,
                    "from": if what == label { "" } else { &label },
                    "chip": chip(&r, now),
                })
            })
        })
        .collect()
}

// ── One note ──────────────────────────────────────────────────────────────

pub(crate) fn note(id: &str) -> Option<Value> {
    let note = store::note(id)?;
    let status = store::status_for(&note);
    Some(json!({
        "id": note.id,
        "title": note.title,
        "body": note.body,
        "modified": note.modified,
        "pinned": note.pinned,
        "archived": note.is_archived(),
        "trash": note.is_trashed().then(|| {
            let left = store::trash_days_left(&note, now_secs() * 1000);
            format!("In the trash. It is deleted for good in {left} {}.", if left == 1 { "day" } else { "days" })
        }),
        "icon": note.field_str("icon"),
        "cover": note.field_str("cover"),
        "font": note.field_str("font"),
        "wide": note.field_str("width") == "wide",
        "small": note.field_bool("small"),
        "reminder": local::read(|kept| kept.reminder(id)).map(|r| chip(&r, now_secs())),
        "saved": saved_words(ready_devices().len()),
        "files": store::entries_of(&note).iter().filter(|entry| entry.live).map(|entry| json!({
            "hash": entry.hash,
            "name": entry.name,
            "image": store::is_image(&entry.mime),
            "size": crate::present::files::size_words(entry.size),
            "here": is_here(&entry.hash),
        })).collect::<Vec<_>>(),
        "files_line": att::status_words(&status),
        "files_failed": status.failed > 0,
    }))
}

/// What the person did to a note or to the list.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Do {
    New {
        title: String,
        body: String,
    },
    /// The words typed, over the version of the note the editor holds.
    Save {
        id: String,
        held: i64,
        title: String,
        body: String,
    },
    Pin(String, bool),
    Archive(String, bool),
    Trash(String),
    Restore(String),
    DeleteForever(String),
    Duplicate(String),
    /// A page option: its icon, cover, font, width or size.
    Field(String, String, Value),
    Move(String, String),
    Tick(String, usize),
    EmptyTrash,
    RemoveCopies,
    Book(String),
    /// Puts the notebook with this note on show.
    Show(String),
    DeleteBook(String),
    Snooze(String, u32),
    Forget(String),
    Remind(String, reminder::Reminder),
    /// Puts a file with a note; its name there. The answer is the line that shows it.
    Attach(String, PathBuf, String),
    /// Writes a copy of an attachment to a path.
    Export(String, PathBuf),
    /// Writes a copy to open with another program: its path. Gone an hour after, at the next one.
    Open(String, String),
    RetryFiles,
}

/// Keeps `r`, still told and snoozed when its time did not change.
fn remind(kept: &mut local::Local, id: &str, mut r: reminder::Reminder, now: i64) {
    r.keep_told(kept.reminder(id).as_ref(), now);
    kept.set_reminder(id, Some(r));
}

/// The answer: the new note's id, the version saved, what was attached.
pub(crate) fn act(what: Do) -> Result<Value, String> {
    let now = now_secs();
    match what {
        Do::New { title, body } => {
            let id = store::new_note(&body).ok_or(
                "DeskLink could not make this note: it is too long, or there are 2000 already.",
            )?;
            if !title.trim().is_empty() {
                store::edit_note(&id, |note| note.title = title)?;
            }
            return Ok(json!(id));
        }
        Do::Save {
            id,
            held,
            title,
            body,
        } => {
            let modified = store::edit_note_from(&id, Some(held), |note| {
                let (gone, back) = store::body_changes(&note.body, &body);
                let at = store::now_for_edits();
                note.title = title;
                note.body = body;
                store::tombstone_in(note, &gone, at);
                store::revive_in(note, &back, at);
            })?;
            return Ok(
                json!({ "modified": modified.unwrap_or(held), "saved": saved_words(ready_devices().len()) }),
            );
        }
        Do::Pin(id, on) => store::edit_note(&id, |note| note.pinned = on)?,
        Do::Archive(id, on) => store::archive(&id, on)?,
        Do::Trash(id) => store::trash(&id)?,
        Do::Restore(id) => store::restore(&id)?,
        Do::DeleteForever(id) => {
            store::delete_forever(&id)?;
            local::change(|kept| kept.set_reminder(&id, None));
        }
        Do::Duplicate(id) => {
            return store::duplicate(&id)
                .map(|id| json!(id))
                .ok_or_else(|| "DeskLink could not copy that note".into());
        }
        Do::Field(id, name, value) => store::set_field(&id, &name, value)?,
        Do::Move(id, book) => store::move_note(&id, &book)?,
        Do::Tick(id, line) => {
            store::edit_note(&id, |note| {
                if let Some(body) = md::toggle_task_in(&note.body, line) {
                    note.body = body;
                }
            })?;
        }
        Do::EmptyTrash => return Ok(json!(store::empty_trash())),
        Do::RemoveCopies => return Ok(json!(store::remove_duplicate_copies())),
        Do::Book(id) => store::select(&id),
        Do::Show(id) => store::select_book_of(&id),
        Do::DeleteBook(id) => store::delete_notebook(&id),
        Do::Snooze(id, minutes) => {
            local::change(|kept| {
                kept.with_reminder(&id, |r| reminder::snooze(r, now, minutes));
            });
        }
        Do::Forget(id) => local::change(|kept| kept.set_reminder(&id, None)),
        Do::Remind(id, r) => {
            if let Some(problem) = reminder::problem(&r, now) {
                return Err(problem.into());
            }
            local::change(|kept| remind(kept, &id, r, now));
        }
        Do::Attach(id, path, name) => {
            let mut file =
                std::fs::File::open(&path).map_err(|_| store::Refusal::Unreadable.words())?;
            let size = file.metadata().map_or(0, |about| about.len());
            let added =
                store::add_attachment(&id, &name, store::guess_mime(&name), Some(size), &mut file)
                    .map_err(|refused| refused.words())?;
            return Ok(json!({
                "line": store::format_ref(&store::AttRef { image: added.image, name: added.name, hash: added.hash }),
                "filling_up": added.warn,
            }));
        }
        Do::Export(hash, path) => store::att_blobs()
            .ok_or("The notes are locked")?
            .export(&hash, &path)
            .map_err(|_| "That file could not be saved there".to_string())?,
        Do::Open(hash, name) => {
            return copy_to_open(&hash, &name)
                .map(|path| json!(path))
                .ok_or_else(|| "That file could not be opened.".into())
        }
        Do::RetryFiles => store::att_retry(),
    }
    Ok(Value::Null)
}

fn copy_to_open(hash: &str, name: &str) -> Option<PathBuf> {
    let copies = std::env::temp_dir().join("DeskLink-notes");
    for old in std::fs::read_dir(&copies).into_iter().flatten().flatten() {
        let age = old
            .metadata()
            .and_then(|about| about.modified())
            .ok()
            .and_then(|time| time.elapsed().ok());
        if age.is_some_and(|age| age.as_secs() > 3600) {
            let _ = std::fs::remove_dir_all(old.path());
        }
    }
    let folder = copies.join(hash.get(..16)?);
    std::fs::create_dir_all(&folder).ok()?;
    let name = store::clean_name(name);
    #[cfg(windows)]
    let name = crate::core::file_protocol::windows_name(&name);
    let file = folder.join(name);
    let _ = std::fs::remove_file(&file);
    store::att_blobs()?.export(hash, &file).ok()?;
    crate::sys::make_shared(&file);
    Some(file)
}

/// A picture in a note, in base64.
pub(crate) fn picture(hash: &str) -> Option<String> {
    let bytes = store::att_blobs()?.read_all(hash, 32 << 20)?;
    Some(base64::engine::general_purpose::STANDARD.encode(bytes))
}

/// What the reminder form starts from and offers.
pub(crate) fn reminder_form(id: &str) -> Value {
    let now = now_secs();
    let kept = local::read(|kept| kept.reminder(id));
    // The next quarter hour after an hour from now.
    let r = kept
        .clone()
        .unwrap_or_else(|| reminder::Reminder::new((now + 3600) / 900 * 900 + 900));
    let leads = reminder::LEADS.map(|m| {
        let words = reminder::lead_words(m);
        let mut letters = words.chars();
        let first = letters.next().map(|c| c.to_uppercase().to_string());
        json!({ "minutes": m, "words": first.unwrap_or_default() + letters.as_str() })
    });
    json!({
        "is_set": kept.is_some(),
        "reminder": r,
        "repeats": reminder::Repeat::ALL.map(|repeat| json!({ "key": repeat, "words": repeat.words() })),
        "leads": leads,
        "lengths": reminder::LENGTHS,
        "tomorrow": reminder::tomorrow_morning(now, &TimeZone::local()),
        "clock12": clock_12h(),
    })
}

/// The note as words to copy, without the lines that stand for files.
pub(crate) fn words(title: &str, body: &str) -> String {
    note_text(title, &att::without_refs(body))
}

// ── Drawing and editing its text ──────────────────────────────────────────

/// How each line of `text` is drawn. Offsets are UTF-16 units within the line.
pub(crate) fn look(text: &str) -> Value {
    let (words, letters) = md::counts(&att::without_refs(text));
    if text.len() > md::STYLE_LIMIT {
        return json!({ "lines": null, "count": count(words, letters) });
    }
    let lines: Vec<Value> = text
        .split('\n')
        .zip(md::line_kinds(text))
        .map(|(line, kind)| look_line(line, kind))
        .collect();
    let outline: Vec<Value> = md::outline(text)
        .iter()
        .map(|(line, level, words)| json!({ "line": line, "level": level, "words": words }))
        .collect();
    json!({ "lines": lines, "count": count(words, letters), "outline": outline })
}

fn count(words: usize, letters: usize) -> String {
    format!(
        "{words} {} \u{b7} {letters} {}",
        if words == 1 { "word" } else { "words" },
        if letters == 1 {
            "character"
        } else {
            "characters"
        }
    )
}

fn look_line(line: &str, kind: LineKind) -> Value {
    if let Some(file) = store::parse_ref(line) {
        return json!({ "kind": "file", "file": file.hash, "image": file.image, "name": file.name, "hidden": [[0, units(line)]], "spans": [] });
    }
    let at = |byte: usize| units(&line[..byte]);
    let (name, detail) = kind_words(kind);
    let spaces: usize = line
        .chars()
        .take_while(|c| c.is_whitespace())
        .map(|c| if c == '\t' { 2 } else { 1 })
        .sum();
    let prefix = md::prefix_len(line, kind);
    let spans: Vec<Value> = if matches!(kind, LineKind::Code | LineKind::Fence | LineKind::Rule) {
        Vec::new()
    } else {
        md::inline_spans(line, prefix)
            .iter()
            .filter(|span| span.style != Style::Mark)
            .map(|span| {
                json!([
                    at(span.start),
                    at(span.end),
                    style_words(span.style),
                    span.data
                ])
            })
            .collect()
    };
    json!({
        "kind": name,
        "detail": detail,
        "depth": (spaces / 2).min(3),
        // Of a numbered line: the number itself.
        "number": if kind == LineKind::Numbered { line.trim_start().split(['.', ')']).next() } else { None },
        "prefix": at(prefix),
        "hidden": md::hidden_ranges(line, kind).iter().map(|(a, b)| [at(*a), at(*b)]).collect::<Vec<_>>(),
        "spans": spans,
    })
}

fn kind_words(kind: LineKind) -> (&'static str, u8) {
    match kind {
        LineKind::Text => ("text", 0),
        LineKind::Heading(level) => ("heading", level),
        LineKind::Quote => ("quote", 0),
        LineKind::Bullet => ("bullet", 0),
        LineKind::Numbered => ("numbered", 0),
        LineKind::Task { done } => ("task", u8::from(done)),
        LineKind::Rule => ("rule", 0),
        LineKind::Fence | LineKind::DetailsEdge => ("edge", 0),
        LineKind::Code => ("code", 0),
        LineKind::Table => ("table", 0),
        LineKind::Callout(which) => ("callout", which),
        LineKind::Summary => ("summary", 0),
    }
}

fn style_words(style: Style) -> &'static str {
    match style {
        Style::Bold => "bold",
        Style::Italic => "italic",
        Style::Strike => "strike",
        Style::Code => "code",
        Style::Highlight => "highlight",
        Style::Underline => "underline",
        Style::Colour(which) => md::COLOURS[which as usize % md::COLOURS.len()],
        Style::Link | Style::Url => "link",
        Style::Wiki => "wiki",
        Style::Tag => "tag",
        Style::Mark => "mark",
    }
}

/// What a key or a button does to the text.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Change {
    Bold,
    Italic,
    Underline,
    Strike,
    Highlight,
    /// One of the colours by name; "" takes it off.
    Colour(String),
    Heading(u8),
    Bullet,
    Task,
    Quote,
    /// The address the chosen words lead to; "" takes the link off.
    Link(String),
    /// A block of the insert menu, by its id.
    Insert(String),
    /// The same, in place of the `/word` typed.
    Slash(String),
    /// The rest of a `[[title`.
    Wiki(String),
    /// Lines that stand for files.
    Files(Vec<String>),
    RenameFile(usize, String),
    Enter,
    Backspace,
    Delete,
    Space,
    Indent,
    Outdent,
    Up,
    Down,
    Tick(usize),
}

/// `[address, is one]`: what the question for a link starts with.
pub(crate) fn link(text: &str, from: usize, to: usize) -> Value {
    json!(md::link_address(
        text,
        (letters(text, from), letters(text, to))
    ))
}

/// The change as an edit in UTF-16 units; null when the text box does its own.
pub(crate) fn change(text: &str, from: usize, to: usize, what: Change) -> Value {
    let sel = (letters(text, from), letters(text, to));
    let at = sel.1;
    let wrap = |open, close| Some(md::toggle_wrap(text, sel, open, close));
    let edit = match what {
        Change::Bold => wrap("**", "**"),
        Change::Italic => wrap("*", "*"),
        Change::Underline => wrap("<u>", "</u>"),
        Change::Strike => wrap("~~", "~~"),
        Change::Highlight => wrap("==", "=="),
        Change::Colour(name) => Some(md::set_colour(text, sel, &name)),
        Change::Heading(level) => Some(md::set_heading(text, sel.0, level)),
        Change::Bullet => Some(md::toggle_block(text, sel, Block::Bullet)),
        Change::Task => Some(md::toggle_block(text, sel, Block::Task)),
        Change::Quote => Some(md::toggle_block(text, sel, Block::Quote)),
        Change::Link(address) => Some(md::set_link(text, sel, &address)),
        Change::Insert(id) => md::insert_block(text, at, &id),
        Change::Slash(id) => md::slash_query_at(text, at)
            .zip(md::slash_text(&id))
            .map(|((start, _), (block, caret))| put(start, at, block, caret)),
        Change::Wiki(title) => md::wiki_query_at(text, at).map(|(start, _)| {
            let link = format!("{title}]]");
            put(start, at, &link, link.chars().count())
        }),
        Change::Files(lines) => Some(att::insert_edit(text, at, &lines)),
        Change::RenameFile(line, name) => with_line(text, line, |old| {
            store::parse_ref(old).map(|file| att::renamed_line(&file, &name))
        }),
        Change::Enter if sel.0 == sel.1 => md::on_enter(text, at),
        Change::Backspace if sel.0 == sel.1 => {
            att::delete_edit(text, at, false).or_else(|| md::backspace(text, at))
        }
        Change::Delete if sel.0 == sel.1 => {
            att::delete_edit(text, at, true).or_else(|| md::delete_forward(text, at))
        }
        Change::Space if sel.0 == sel.1 => md::space_shortcut(text, at),
        Change::Enter | Change::Backspace | Change::Delete | Change::Space => None,
        Change::Indent => md::shift_indent(text, sel, false),
        Change::Outdent => md::shift_indent(text, sel, true),
        Change::Up => md::move_lines(text, sel, true),
        Change::Down => md::move_lines(text, sel, false),
        Change::Tick(line) => with_line(text, line, md::toggle_task_line).map(|mut edit| {
            // Ticking a box elsewhere leaves the caret where it was.
            edit.select = sel;
            edit
        }),
    };
    json!(edit.map(|edit| json!({
        "start": units_before(text, edit.start),
        "end": units_before(text, edit.end),
        "text": edit.text,
        "from": after(text, &edit, edit.select.0),
        "to": after(text, &edit, edit.select.1),
    })))
}

fn put(start: usize, end: usize, text: &str, caret: usize) -> Edit {
    Edit {
        start,
        end,
        text: text.into(),
        select: (start + caret, start + caret),
    }
}

/// Line `at` as `change` makes it.
fn with_line(text: &str, at: usize, change: impl Fn(&str) -> Option<String>) -> Option<Edit> {
    let lines: Vec<&str> = text.split('\n').collect();
    let line = lines.get(at)?;
    let new = change(line)?;
    let start = att::line_start(&lines, at);
    let caret = new.chars().count();
    Some(put(start, start + line.chars().count(), &new, caret))
}

/// What is being typed that the editor completes: a `/block` or a `[[title`.
pub(crate) fn complete(text: &str, caret: usize, note: &str) -> Value {
    let at = letters(text, caret);
    let items: Vec<Value> = if let Some((_, query)) = md::wiki_query_at(text, at) {
        let mut found: Vec<(u32, String)> = store::notes()
            .into_iter()
            .filter(|other| other.id != note)
            .filter_map(|other| {
                let label = other.label();
                md::fuzzy_score(&query, &label).map(|score| (score, label))
            })
            .filter(|(_, label)| !label.is_empty())
            .collect();
        found.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        found
            .into_iter()
            .take(6)
            .map(|(_, label)| json!({ "kind": "wiki", "id": label, "words": label }))
            .collect()
    } else if let Some((_, word)) = md::slash_query_at(text, at) {
        md::slash_items(&word)
            .into_iter()
            .map(|(id, words)| json!({ "kind": "slash", "id": id, "words": words }))
            .collect()
    } else {
        Vec::new()
    };
    json!(items)
}

/// The blocks of the insert menu.
pub(crate) fn blocks() -> Value {
    json!(md::slash_items("")
        .into_iter()
        .map(|(id, words)| json!({ "id": id, "words": words }))
        .collect::<Vec<_>>())
}

/// The part of `text` picked, as plain words to copy.
pub(crate) fn picked(text: &str, from: usize, to: usize) -> String {
    md::copy_text(text, (letters(text, from), letters(text, to)))
}

/// The note called `title`, which a `[[title]]` leads to.
pub(crate) fn called(title: &str) -> Option<String> {
    let wanted = title.trim().to_lowercase();
    store::notes()
        .into_iter()
        .find(|note| note.label().trim().to_lowercase() == wanted)
        .map(|note| note.id)
}

// ── Characters and UTF-16 units ───────────────────────────────────────────

fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

/// The units before character `letter`.
fn units_before(text: &str, letter: usize) -> usize {
    text.chars().take(letter).map(char::len_utf16).sum()
}

/// The characters before unit `unit`. Inside one that takes two units: before it.
fn letters(text: &str, unit: usize) -> usize {
    let mut seen = 0;
    text.chars()
        .take_while(|c| {
            seen += c.len_utf16();
            seen <= unit
        })
        .count()
}

/// Character `letter` of the text after `edit`, in units.
fn after(text: &str, edit: &Edit, letter: usize) -> usize {
    text.chars()
        .take(edit.start)
        .chain(edit.text.chars())
        .chain(text.chars().skip(edit.end))
        .take(letter)
        .map(char::len_utf16)
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "😀" is one character and two UTF-16 units: a window's caret after it must reach the rules as one.
    #[test]
    fn an_edit_after_an_emoji_lands_where_the_window_means() {
        let text = "😀 hi there";
        // "hi" is units 3..5.
        let edit = change(text, 3, 5, Change::Bold);
        assert_eq!(edit["start"], 3);
        assert_eq!(edit["end"], 5);
        assert_eq!(edit["text"], "**hi**");
        assert_eq!((letters(text, 1), letters(text, 2)), (0, 1));
    }

    #[test]
    fn a_line_is_told_in_the_windows_units() {
        let line = look("- [x] 😀 **big** news")["lines"][0].clone();
        assert_eq!(line["kind"], "task");
        assert_eq!(line["detail"], 1);
        assert_eq!(line["prefix"], 6);
        // The box, then the stars either side of "big".
        assert_eq!(line["hidden"], json!([[0, 6], [9, 11], [14, 16]]));
        assert_eq!(line["spans"][0][2], "bold");
    }

    #[test]
    fn ticking_a_box_leaves_the_caret() {
        let edit = change("one\n- [ ] two", 1, 1, Change::Tick(1));
        assert_eq!(edit["text"], "- [x] two");
        assert_eq!((&edit["from"], &edit["to"]), (&json!(1), &json!(1)));
    }

    #[test]
    fn a_window_asks_for_all_cards_or_a_few() {
        let read = |asked: &str| serde_json::from_str::<Wanted>(asked).unwrap().limit;
        assert_eq!(read(r#"{"view":"all"}"#), None);
        assert_eq!(read(r#"{"view":"all","limit":3}"#), Some(3));
    }

    /// A daily reminder whose words change does not ring again for today, and
    /// a snoozed one stays snoozed.
    #[test]
    fn saving_a_reminder_with_other_words_rings_nothing_again() {
        let (start, now) = (1_000_000, 1_000_000 + 3 * 86_400 + 60);
        let mut daily = reminder::Reminder::new(start);
        daily.repeat = reminder::Repeat::Daily;
        let mut kept = local::Local::default();
        remind(&mut kept, "n", daily.clone(), now);
        let tz = TimeZone::utc();
        assert_eq!(
            reminder::due(&kept.reminder("n").unwrap(), &tz, now),
            None,
            "times before it was set were never missed"
        );
        kept.with_reminder("n", |r| reminder::snooze(r, now, 10));
        let snoozed = kept.reminder("n").unwrap();
        daily.text = "Other words".into();
        remind(&mut kept, "n", daily, now + 5);
        let saved = kept.reminder("n").unwrap();
        assert_eq!(saved.text, "Other words");
        assert_eq!(
            (saved.notified, saved.snooze),
            (snoozed.notified, snoozed.snooze)
        );
    }

    #[test]
    fn a_plain_enter_is_the_text_boxes_own() {
        assert!(change("plain", 5, 5, Change::Enter).is_null());
        assert_eq!(change("- a", 3, 3, Change::Enter)["text"], "\n- ");
    }
}
