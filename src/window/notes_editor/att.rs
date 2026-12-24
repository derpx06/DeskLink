//! Attachments in the note editor (`docs/protocol/notes-att-v1.md`): a line
//! that is exactly one reference (`![name](desklink-attachment:<sha256>)`) is
//! drawn as a card in the text column, the line itself staying in the text
//! (hidden and read-only), so the body stays the lossless Markdown the phone
//! writes. A picture is a rounded card scaled to the column; anything else is
//! a chip with a name and a size; a reference with no live entry is a muted
//! "Attachment unavailable" row. The cards are widgets laid over the text view
//! at the line's place (the text reserves their height), the way the task
//! boxes are.
//!
//! What the person can do: attach (button, drop, paste), open, save as,
//! rename (the reference's own text only, so it merges as a body edit),
//! remove (the line goes; the entry is tombstoned when the body is saved, and
//! the blob stays for its 7-day grace). Nothing here writes a file name or a
//! note's text to a log.
//!
//! Sibling edges: `notes_editor` (the editor and its text), the notes store.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use super::super::notes_md::Edit;
use super::super::ui_kit;
use super::{popover_item, Editor, TEXT_WIDTH};
use crate::device_links::notes::{self, AttRef};

/// The space between a card and the next line.
const GAP: i32 = 12;
/// What a file chip's line reserves (chip height plus the gap).
const CHIP_SLOT: i32 = 40 + GAP;
/// A picture is never taller than this on screen.
const IMAGE_MAX_HEIGHT: i32 = 420;
/// A picture whose size is not known yet reserves this.
const PLACEHOLDER_SLOT: i32 = 140 + GAP;
/// The most pixels a picture is decoded at (a 30,000 px scan, or a bomb, is
/// decoded scaled down).
const MAX_VIEW_PIXELS: i64 = 64_000_000;
const MAX_VIEW_SIDE: i32 = 8192;
/// Pictures are re-encoded to at most this long edge (EXIF and location are
/// dropped by the re-encode), as the phone does.
const PHOTO_MAX_EDGE: i32 = 2560;

// ── What the cards know: the manifest, sizes, decoded pictures ─────────────

thread_local! {
    /// The open note's manifest, by hash.
    static ENTRIES: RefCell<HashMap<String, Entry>> = RefCell::new(HashMap::new());
    /// Picture sizes read from the first bytes of a blob (or from the decode).
    static DIMS: RefCell<HashMap<String, (i32, i32)>> = RefCell::new(HashMap::new());
    /// The pictures decoded lately (a few: they are big).
    static TEXTURES: RefCell<Vec<(String, gdk::Texture)>> = const { RefCell::new(Vec::new()) };
}

#[derive(Debug, Clone)]
struct Entry {
    name: String,
    mime: String,
    size: u64,
    live: bool,
    present: bool,
    failed: bool,
}

/// Reads the manifest of `note` (and what is held) for the cards.
pub(super) fn set_entries(note: Option<&notes::Note>) {
    let blobs = notes::att_blobs();
    let map: HashMap<String, Entry> = note
        .map(notes::entries_of)
        .unwrap_or_default()
        .into_iter()
        .map(|entry| {
            let present = blobs.as_ref().is_some_and(|store| store.has(&entry.hash));
            let failed =
                !present && notes::att_status_of(&entry.hash) == Some(notes::AttProgress::Failed);
            (
                entry.hash,
                Entry {
                    name: entry.name,
                    mime: entry.mime,
                    size: entry.size,
                    live: entry.live,
                    present,
                    failed,
                },
            )
        })
        .collect();
    ENTRIES.with(|entries| *entries.borrow_mut() = map);
}

fn entry(hash: &str) -> Option<Entry> {
    ENTRIES.with(|entries| entries.borrow().get(hash).cloned())
}

/// The picture's size, from the first bytes of its blob (cheap: one chunk).
fn dims_of(hash: &str) -> Option<(i32, i32)> {
    if let Some(known) = DIMS.with(|dims| dims.borrow().get(hash).copied()) {
        return Some(known);
    }
    let bytes = notes::att_blobs()?.read_prefix(hash, 256 * 1024)?;
    let size = Rc::new(Cell::new(None));
    let loader = gtk::gdk_pixbuf::PixbufLoader::new();
    let seen = size.clone();
    loader.connect_size_prepared(move |_, width, height| seen.set(Some((width, height))));
    // A header is enough: the rest of the picture is not here, and that is not an error.
    let _ = loader.write(&bytes);
    let _ = loader.close();
    let found = size.get().filter(|(w, h)| *w > 0 && *h > 0)?;
    DIMS.with(|dims| dims.borrow_mut().insert(hash.to_string(), found));
    Some(found)
}

/// How a `width` x `height` picture is drawn in a column of `column` px: no
/// larger than itself, no wider than the column, no taller than
/// [`IMAGE_MAX_HEIGHT`], aspect kept.
pub(super) fn fit(width: i32, height: i32, column: i32) -> (i32, i32) {
    let (w, h) = (f64::from(width.max(1)), f64::from(height.max(1)));
    let scale = (f64::from(column) / w)
        .min(f64::from(IMAGE_MAX_HEIGHT) / h)
        .min(1.0);
    (
        ((w * scale).round() as i32).max(1),
        ((h * scale).round() as i32).max(1),
    )
}

/// The height the line of `reference` reserves under the text.
fn slot_for(reference: &AttRef) -> i32 {
    let held = entry(&reference.hash).filter(|e| e.live);
    match held {
        Some(e) if reference.image || notes::is_image(&e.mime) => {
            if !e.present {
                return PLACEHOLDER_SLOT;
            }
            dims_of(&reference.hash)
                .map_or(PLACEHOLDER_SLOT, |(w, h)| fit(w, h, TEXT_WIDTH).1 + GAP)
        }
        _ => CHIP_SLOT,
    }
}

/// What a line's look depends on besides its text (the styling signature):
/// whether the blob is here and how tall the card is.
pub(super) fn state_key(line: &str) -> u64 {
    notes::parse_ref(line).map_or(0, |reference| {
        let here = entry(&reference.hash).is_some_and(|e| e.present);
        (slot_for(&reference) as u64) << 2 | u64::from(here) << 1 | 1
    })
}

/// Hides the reference line and reserves the card's height under it (Live
/// mode, called by the styling). `false` when `line` is not a reference.
pub(super) fn style(buffer: &gtk::TextBuffer, number: i32, line: &str) -> bool {
    let Some(reference) = notes::parse_ref(line) else {
        return false;
    };
    let (Some(start), Some(end)) = (
        buffer.iter_at_line_index(number, 0),
        buffer.iter_at_line_index(number, line.len() as i32),
    ) else {
        return true;
    };
    let table = buffer.tag_table();
    let name = format!("att-{}", slot_for(&reference));
    let tag = table.lookup(&name).unwrap_or_else(|| {
        let tag = gtk::TextTag::new(Some(&name));
        tag.set_pixels_below_lines(slot_for(&reference));
        tag.set_editable(false);
        table.add(&tag);
        tag
    });
    if let Some(hidden) = table.lookup("invisible") {
        buffer.apply_tag(&hidden, &start, &end);
    }
    buffer.apply_tag(&tag, &start, &end);
    true
}

// ── Pure edits ─────────────────────────────────────────────────────────────

/// The char offset where line `index` of `text` starts.
fn line_start(lines: &[&str], index: usize) -> usize {
    lines[..index].iter().map(|l| l.chars().count() + 1).sum()
}

/// What Backspace or Delete (`forward`) does at char `caret` of `text` when a
/// reference line is involved: the whole line goes (with one newline), so a
/// card is removed as a unit and its text never half-deleted. `None` when no
/// reference line is touched.
pub(super) fn delete_edit(text: &str, caret: usize, forward: bool) -> Option<Edit> {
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
fn add_lines(body: &mut String, lines: &[String]) {
    if !body.is_empty() && !body.ends_with('\n') {
        body.push('\n');
    }
    body.push_str(&lines.join("\n"));
}

/// Puts `lines` (reference lines) after the line the caret is on: on an empty
/// line they take its place. A blank line follows when they end the text, so
/// the person can keep typing.
pub(super) fn insert_edit(text: &str, caret: usize, lines: &[String]) -> Edit {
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
pub(super) fn renamed_line(reference: &AttRef, name: &str) -> String {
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
pub(super) fn without_refs(text: &str) -> String {
    if !text.contains("desklink-attachment:") {
        return text.to_string();
    }
    text.split('\n')
        .filter(|line| notes::parse_ref(line).is_none())
        .collect::<Vec<_>>()
        .join("\n")
}

/// "3 files" / "1 file".
fn files_words(count: usize) -> String {
    format!("{count} {}", if count == 1 { "file" } else { "files" })
}

/// The status line of a note's attachments (`None`: nothing to say).
pub(super) fn status_words(status: &notes::NoteStatus) -> Option<String> {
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

/// A short size: "1.4 MB".
pub(super) fn size_words(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1000.0 && unit + 1 < UNITS.len() {
        value /= 1000.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

fn icon_for(mime: &str) -> &'static str {
    if mime.starts_with("image/") {
        "desklink-image-symbolic"
    } else if mime.starts_with("video/") {
        "desklink-movie-symbolic"
    } else if mime.starts_with("audio/") {
        "desklink-music-note-symbolic"
    } else if mime == "application/pdf" {
        "desklink-picture-as-pdf-symbolic"
    } else if mime.contains("zip") || mime.contains("compressed") || mime.contains("tar") {
        "desklink-folder-zip-symbolic"
    } else {
        "desklink-description-symbolic"
    }
}

// ── Decoding a picture ─────────────────────────────────────────────────────

/// A note's pictures are decoded at most this long on their long side (the
/// text column on a 2x screen); the viewer decodes at [`MAX_VIEW_SIDE`].
const NOTE_PICTURE_SIDE: i32 = 2 * TEXT_WIDTH;

/// The picture of `hash` as a texture, its long side at most `side` (and
/// never more than [`MAX_VIEW_PIXELS`]), handed to `done` on the main thread.
/// Reading and decrypting the blob and decoding it run off the main thread:
/// a camera photo held the editor for a second at every layout (C4).
/// Remembered for a while.
fn load_texture(hash: &str, side: i32, done: impl FnOnce(Option<gdk::Texture>) + 'static) {
    let key = format!("{hash}@{side}");
    if let Some(known) = TEXTURES.with(|t| {
        t.borrow()
            .iter()
            .find(|(known, _)| *known == key)
            .map(|(_, texture)| texture.clone())
    }) {
        return done(Some(known));
    }
    let hash = hash.to_string();
    glib::spawn_future_local(async move {
        let decoded = gio::spawn_blocking(move || decode_picture(&hash, side))
            .await
            .ok()
            .flatten();
        let texture = decoded.map(|(width, height, stride, pixels)| {
            gdk::MemoryTexture::new(width, height, gdk::MemoryFormat::R8g8b8a8, &pixels, stride)
                .upcast::<gdk::Texture>()
        });
        if let Some(texture) = &texture {
            TEXTURES.with(|t| {
                let mut list = t.borrow_mut();
                list.retain(|(known, _)| *known != key);
                list.push((key, texture.clone()));
                if list.len() > 12 {
                    list.remove(0);
                }
            });
        }
        done(texture);
    });
}

/// RGBA pixels of the picture of `hash`, upright, its long side at most
/// `side`. Safe off the main thread: the pixbuf stays inside.
fn decode_picture(hash: &str, side: i32) -> Option<(i32, i32, usize, glib::Bytes)> {
    let bytes = notes::att_blobs()?.read_all(hash, 12 << 20)?;
    let loader = gtk::gdk_pixbuf::PixbufLoader::new();
    loader.connect_size_prepared(move |loader, width, height| {
        let long = width.max(height);
        if long > side || i64::from(width) * i64::from(height) > MAX_VIEW_PIXELS {
            let scale = f64::from(side.min(MAX_VIEW_SIDE)) / f64::from(long);
            loader.set_size(
                ((f64::from(width) * scale) as i32).max(1),
                ((f64::from(height) * scale) as i32).max(1),
            );
        }
    });
    loader.write(&bytes).ok()?;
    loader.close().ok()?;
    let pixbuf = loader.pixbuf()?;
    let pixbuf = pixbuf.apply_embedded_orientation().unwrap_or(pixbuf);
    let pixbuf = pixbuf.add_alpha(false, 0, 0, 0).ok()?;
    Some((
        pixbuf.width(),
        pixbuf.height(),
        usize::try_from(pixbuf.rowstride()).ok()?,
        pixbuf.read_pixel_bytes(),
    ))
}

/// A photo for the note: upright, at most [`PHOTO_MAX_EDGE`] on its long
/// edge, JPEG q85 (PNG kept when it has transparency); EXIF and location do
/// not survive the re-encode. `None` when it is not a picture this reads (it
/// is then kept as it is). Safe off the main thread: the pixbuf stays inside.
fn reencode(path: &std::path::Path) -> Option<(Vec<u8>, &'static str)> {
    use gtk::gdk_pixbuf::Pixbuf;
    let (_, width, height) = Pixbuf::file_info(path)?;
    let long = width.max(height);
    let pixbuf = if long > PHOTO_MAX_EDGE {
        Pixbuf::from_file_at_scale(path, PHOTO_MAX_EDGE, PHOTO_MAX_EDGE, true).ok()?
    } else {
        Pixbuf::from_file(path).ok()?
    };
    let pixbuf = pixbuf.apply_embedded_orientation().unwrap_or(pixbuf);
    if pixbuf.has_alpha() {
        let bytes = pixbuf.save_to_bufferv("png", &[]).ok()?;
        return Some((bytes, "image/png"));
    }
    let bytes = pixbuf.save_to_bufferv("jpeg", &[("quality", "85")]).ok()?;
    Some((bytes, "image/jpeg"))
}

/// What re-encodes: the formats photos come in.
fn is_photo(mime: &str) -> bool {
    matches!(
        mime,
        "image/jpeg" | "image/png" | "image/webp" | "image/bmp"
    )
}

/// Stores the files at `paths` on note `id`: one result each, in order. Blocking
/// (hashing, sealing, re-encoding): never on the main thread.
fn add_all(id: &str, paths: &[PathBuf]) -> Vec<Result<notes::Added, notes::Refusal>> {
    paths
        .iter()
        .map(|path| {
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("file")
                .to_string();
            let mime = notes::guess_mime(&name);
            let size = std::fs::metadata(path).map_err(|_| notes::Refusal::Unreadable)?;
            if !size.is_file() {
                return Err(notes::Refusal::Unreadable);
            }
            if is_photo(mime) {
                if i64::try_from(size.len()).unwrap_or(i64::MAX) > notes::PHOTO_PICK_MAX_BYTES {
                    return Err(notes::Refusal::TooLarge {
                        image: true,
                        video: false,
                    });
                }
                if let Some((bytes, mime)) = reencode(path) {
                    let name = if mime == "image/jpeg" && !name.to_lowercase().ends_with(".jpg") {
                        format!(
                            "{}.jpg",
                            name.rsplit_once('.').map_or(name.as_str(), |(s, _)| s)
                        )
                    } else {
                        name
                    };
                    return notes::add_attachment(
                        id,
                        &name,
                        mime,
                        Some(bytes.len() as u64),
                        &mut &bytes[..],
                    );
                }
            }
            let mut file = std::fs::File::open(path).map_err(|_| notes::Refusal::Unreadable)?;
            notes::add_attachment(id, &name, mime, Some(size.len()), &mut file)
        })
        .collect()
}

// ── The cards ──────────────────────────────────────────────────────────────

/// What a menu item does to the card's attachment.
type Act = fn(&Rc<Shared>);

/// One card over the text: a widget kept and moved, rebuilt only when what it
/// shows changed.
pub(super) struct Card {
    widget: gtk::Box,
    key: RefCell<String>,
    /// What the card shows now (replaced whole when it changes).
    content: RefCell<Option<gtk::Box>>,
    /// The context menu (also opened from the text with the Menu key).
    menu: gtk::Popover,
    shared: Rc<Shared>,
    placed: Cell<bool>,
}

/// What the card's handlers read (updated on every placement).
struct Shared {
    hash: RefCell<String>,
    line: Cell<i32>,
    image: Cell<bool>,
    present: Cell<bool>,
    editor: std::rc::Weak<Editor>,
}

/// The editor's attachment widgets and state.
pub(super) struct State {
    pub(super) row: gtk::Box,
    label: gtk::Label,
    retry: gtk::Button,
    cards: RefCell<Vec<Card>>,
    pub(super) timer: RefCell<Option<glib::SourceId>>,
    /// The status last drawn, to redraw only on a change.
    last: Cell<(notes::NoteStatus, u64)>,
}

impl State {
    pub(super) fn new() -> Self {
        let label = gtk::Label::builder()
            .xalign(0.0)
            .hexpand(false)
            .css_classes(["dl-secondary"])
            .accessible_role(gtk::AccessibleRole::Status)
            .build();
        let retry = ui_kit::button(ui_kit::ButtonKind::Text, "Try again", None);
        let row = gtk::Box::builder()
            .spacing(8)
            .visible(false)
            .margin_start(2)
            .build();
        row.append(&label);
        row.append(&retry);
        Self {
            row,
            label,
            retry,
            cards: RefCell::new(Vec::new()),
            timer: RefCell::new(None),
            last: Cell::new((notes::NoteStatus::default(), 0)),
        }
    }
}

impl Editor {
    /// Wires the attachment parts once the editor exists: the Retry button, the
    /// drop, the poll that notices a blob arriving.
    pub(super) fn connect_atts(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.att.retry.connect_clicked(move |_| {
            notes::att_retry();
            if let Some(editor) = weak.upgrade() {
                editor.refresh_atts();
            }
        });
        // Files dropped on the text. Handled here (true), whatever came of it:
        // false would hand the same drop to the window, which sends it to the phone.
        let drop = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
        drop.set_propagation_phase(gtk::PropagationPhase::Capture);
        let body = self.body.clone();
        drop.connect_enter(move |_, _, _| {
            body.add_css_class("dl-att-drop");
            gdk::DragAction::COPY
        });
        let body = self.body.clone();
        drop.connect_leave(move |_| body.remove_css_class("dl-att-drop"));
        let (weak, body) = (Rc::downgrade(self), self.body.clone());
        drop.connect_drop(move |_, value, _, _| {
            body.remove_css_class("dl-att-drop");
            let Ok(list) = value.get::<gdk::FileList>() else {
                return false;
            };
            let paths: Vec<PathBuf> = list.files().iter().filter_map(|file| file.path()).collect();
            if let Some(editor) = weak.upgrade() {
                editor.attach_paths(paths);
            }
            true
        });
        self.body.add_controller(drop);
        // A blob arriving (or failing) changes the cards and the status line.
        let weak = Rc::downgrade(self);
        let source = glib::timeout_add_local(std::time::Duration::from_millis(1500), move || {
            match weak.upgrade() {
                Some(editor) => {
                    if editor.root.is_mapped() && editor.open.borrow().is_some() {
                        editor.refresh_atts();
                    }
                    glib::ControlFlow::Continue
                }
                None => glib::ControlFlow::Break,
            }
        });
        self.att.timer.replace(Some(source));
    }

    /// The manifest, the cards and the status line again, when something about
    /// them moved (a blob arrived, an entry was added or removed).
    pub(super) fn refresh_atts(self: &Rc<Self>) {
        let note = self
            .open
            .borrow()
            .as_ref()
            .and_then(|(id, _)| notes::note(id));
        set_entries(note.as_ref());
        let status = note.as_ref().map(notes::status_for).unwrap_or_default();
        let key = ENTRIES.with(|e| {
            let mut keys: Vec<String> = e
                .borrow()
                .iter()
                .map(|(h, v)| format!("{h}{}{}{}", v.live, v.present, v.failed))
                .collect();
            keys.sort();
            let joined = keys.join(",");
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            std::hash::Hash::hash(&joined, &mut hasher);
            std::hash::Hasher::finish(&hasher)
        });
        if self.att.last.replace((status, key)) == (status, key) {
            return;
        }
        match status_words(&status) {
            Some(words) => {
                self.att.label.set_label(&words);
                self.att.retry.set_visible(status.failed > 0);
                self.att.row.set_visible(true);
            }
            None => self.att.row.set_visible(false),
        }
        // Lines whose card changed are styled again.
        self.sigs.borrow_mut().clear();
        self.restyle();
    }

    /// Puts a card over each reference line (kept widgets, moved).
    pub(super) fn sync_atts(self: &Rc<Self>) {
        let snapshot = self.snapshot.borrow();
        let Some((text, _)) = snapshot.as_ref() else {
            return;
        };
        let buffer = self.body.buffer();
        let column = (self.body.width() - 2 * self.side.get()).clamp(160, TEXT_WIDTH);
        let mut used = 0;
        for (number, line) in text.split('\n').enumerate() {
            let Some(reference) = notes::parse_ref(line) else {
                continue;
            };
            let Some(at) = buffer.iter_at_line(number as i32) else {
                continue;
            };
            let rect = self.body.iter_location(&at);
            if used == self.att.cards.borrow().len() {
                let card = self.new_card();
                self.body
                    .add_overlay(&card.widget, self.side.get(), rect.y());
                self.att.cards.borrow_mut().push(card);
            }
            let cards = self.att.cards.borrow();
            let card = &cards[used];
            card.shared.line.set(number as i32);
            card.show(self, &reference, column);
            self.body
                .move_overlay(&card.widget, self.side.get(), rect.y() + 2);
            card.widget.set_visible(true);
            used += 1;
        }
        for card in self.att.cards.borrow().iter().skip(used) {
            card.widget.set_visible(false);
        }
    }

    /// "Free attachment space": every blob no note refers to goes now, not
    /// after its 7 days.
    pub(super) fn free_attachment_space(self: &Rc<Self>) {
        let bytes = notes::att_freeable();
        let words = if bytes == 0 {
            "No unused attachments to free.".to_string()
        } else {
            let gone = notes::att_sweep(notes::now_for_edits(), true);
            format!(
                "Freed {} ({} {}).",
                size_words(bytes),
                gone,
                if gone == 1 {
                    "attachment"
                } else {
                    "attachments"
                }
            )
        };
        super::toast_from(&self.body, &words);
    }

    /// Keys in the text when the caret is on an attachment's line: Ctrl+Enter
    /// opens it, the Menu key or Shift+F10 its menu (the card is also reached
    /// by pointer). `true` when handled.
    pub(super) fn att_key(self: &Rc<Self>, key: gdk::Key, state: gdk::ModifierType) -> bool {
        let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
        let shift = state.contains(gdk::ModifierType::SHIFT_MASK);
        let wants = (ctrl && matches!(key, gdk::Key::Return | gdk::Key::KP_Enter))
            || key == gdk::Key::Menu
            || (shift && key == gdk::Key::F10);
        if !wants {
            return false;
        }
        let buffer = self.body.buffer();
        let line = buffer.iter_at_mark(&buffer.get_insert()).line();
        let cards = self.att.cards.borrow();
        let Some(card) = cards
            .iter()
            .find(|card| card.widget.is_visible() && card.shared.line.get() == line)
        else {
            return false;
        };
        if ctrl {
            card.shared.open();
        } else {
            card.menu.popup();
        }
        true
    }

    pub(super) fn hide_atts(&self) {
        for card in self.att.cards.borrow().iter() {
            card.widget.set_visible(false);
        }
    }

    fn new_card(self: &Rc<Self>) -> Card {
        let widget = gtk::Box::builder()
            .halign(gtk::Align::Start)
            .valign(gtk::Align::Start)
            .focusable(true)
            .overflow(gtk::Overflow::Hidden)
            .css_classes(["dl-att-card"])
            .build();
        widget.set_accessible_role(gtk::AccessibleRole::Button);
        let shared = Rc::new(Shared {
            hash: RefCell::new(String::new()),
            line: Cell::new(0),
            image: Cell::new(false),
            present: Cell::new(false),
            editor: Rc::downgrade(self),
        });
        // Click opens; right click, the Menu key or Shift+F10 the menu.
        let click = gtk::GestureClick::builder().button(1).build();
        let state = shared.clone();
        click.connect_released(move |_, presses, _, _| {
            if presses == 1 {
                state.open();
            }
        });
        widget.add_controller(click);
        let menu = gtk::Popover::new();
        menu.set_parent(&widget);
        menu.set_has_arrow(false);
        let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
        let actions: [(&str, Act); 4] = [
            ("Open", |s| s.open()),
            ("Save as\u{2026}", |s| s.save_as()),
            ("Rename\u{2026}", |s| s.rename()),
            ("Remove", |s| s.remove()),
        ];
        for (label, act) in actions {
            let item = popover_item(label);
            if label == "Remove" {
                item.add_css_class("destructive-action");
            }
            let (state, popover) = (shared.clone(), menu.clone());
            item.connect_clicked(move |_| {
                popover.popdown();
                act(&state);
            });
            list.append(&item);
        }
        menu.set_child(Some(&list));
        let right = gtk::GestureClick::builder().button(3).build();
        let popover = menu.clone();
        right.connect_pressed(move |_, _, _, _| popover.popup());
        widget.add_controller(right);
        let keys = gtk::EventControllerKey::new();
        let (state, popover) = (shared.clone(), menu.clone());
        keys.connect_key_pressed(move |_, key, _, modifiers| {
            let shift = modifiers.contains(gdk::ModifierType::SHIFT_MASK);
            match key {
                gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::space => state.open(),
                gdk::Key::Menu => popover.popup(),
                gdk::Key::F10 if shift => popover.popup(),
                gdk::Key::Delete | gdk::Key::BackSpace => state.remove(),
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        });
        widget.add_controller(keys);
        let popover = menu.clone();
        widget.connect_destroy(move |_| popover.unparent());
        Card {
            widget,
            key: RefCell::new(String::new()),
            content: RefCell::new(None),
            menu,
            shared,
            placed: Cell::new(false),
        }
    }

    // ── Attaching ──────────────────────────────────────────────────────────

    /// The Attach button: pictures and files, several at once.
    pub(super) fn choose_attachments(self: &Rc<Self>) {
        let Some(window) = self.root.root().and_downcast::<gtk::Window>() else {
            return;
        };
        let dialog = gtk::FileDialog::builder()
            .title("Attach pictures or files")
            .modal(true)
            .build();
        let weak = Rc::downgrade(self);
        dialog.open_multiple(Some(&window), gio::Cancellable::NONE, move |result| {
            let (Ok(files), Some(editor)) = (result, weak.upgrade()) else {
                return;
            };
            let paths: Vec<PathBuf> = files
                .iter::<gio::File>()
                .flatten()
                .filter_map(|file| file.path())
                .collect();
            editor.attach_paths(paths);
        });
    }

    /// Stores `paths` on the open note and puts their lines after the caret's.
    pub(super) fn attach_paths(self: &Rc<Self>, paths: Vec<PathBuf>) {
        let Some((id, _)) = self.open.borrow().clone() else {
            return;
        };
        if paths.is_empty() || !self.body.is_editable() {
            return;
        }
        // What is typed is saved first: the entry joins the note as it is.
        self.save();
        let weak = Rc::downgrade(self);
        self.att.label.set_label("Adding\u{2026}");
        self.att.retry.set_visible(false);
        self.att.row.set_visible(true);
        glib::spawn_future_local(async move {
            let note = id.clone();
            let results = gio::spawn_blocking(move || add_all(&id, &paths)).await;
            let Some(editor) = weak.upgrade() else {
                return;
            };
            editor.attached(&note, results.unwrap_or_default());
        });
    }

    /// Bytes of a picture (pasted): a photo like any other.
    fn attach_bytes(self: &Rc<Self>, name: &'static str, bytes: Vec<u8>) {
        let Some((id, _)) = self.open.borrow().clone() else {
            return;
        };
        self.save();
        let weak = Rc::downgrade(self);
        let note = id.clone();
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || {
                // Re-encoded through the same path as a picked photo, from a
                // private file of its own (never a guessable /tmp name).
                let done = dirs::runtime_dir()
                    .or_else(dirs::cache_dir)
                    .map(|d| d.join("desklink"))
                    .and_then(|dir| {
                        crate::device_links::private_fs::create_dir_all(&dir).ok()?;
                        let file = dir.join(format!("paste-{}", uuid::Uuid::new_v4().simple()));
                        let written = crate::device_links::private_fs::options()
                            .write(true)
                            .create_new(true)
                            .open(&file)
                            .and_then(|mut out| std::io::Write::write_all(&mut out, &bytes));
                        let done = written.ok().and_then(|()| reencode(&file));
                        let _ = std::fs::remove_file(&file);
                        done
                    });
                let (bytes, mime) = done.unwrap_or((bytes, "image/png"));
                let name = if mime == "image/jpeg" {
                    name.replace(".png", ".jpg")
                } else {
                    name.to_string()
                };
                vec![notes::add_attachment(
                    &id,
                    &name,
                    mime,
                    Some(bytes.len() as u64),
                    &mut &bytes[..],
                )]
            })
            .await;
            if let Some(editor) = weak.upgrade() {
                editor.attached(&note, result.unwrap_or_default());
            }
        });
    }

    /// The results of an attach to note `id`: lines in its text, refusals said
    /// out loud. Another note may be open by now (a big file takes a while):
    /// then the lines go to the end of the one the files were added to.
    fn attached(self: &Rc<Self>, id: &str, results: Vec<Result<notes::Added, notes::Refusal>>) {
        let mut lines = Vec::new();
        let mut warn = false;
        for result in results {
            match result {
                Ok(added) => {
                    warn |= added.warn;
                    lines.push(notes::format_ref(&AttRef {
                        image: added.image,
                        name: added.name,
                        hash: added.hash,
                    }));
                }
                Err(refusal) => super::toast_from(&self.body, refusal.words()),
            }
        }
        if warn {
            super::toast_from(&self.body, "Note attachments are using most of their 2 GB.");
        }
        let still_open = (self.open.borrow().as_ref()).is_some_and(|(open, _)| open == id);
        if !still_open {
            if !lines.is_empty() {
                let there = notes::every_note().iter().any(|(_, note)| note.id == id);
                let added = if there {
                    notes::edit_note(id, |note| add_lines(&mut note.body, &lines))
                } else {
                    Err("The note was deleted, so the file was not added.".to_string())
                };
                if let Err(error) = added {
                    super::toast_from(&self.body, &error);
                }
            }
            return;
        }
        if !lines.is_empty() {
            let edit = insert_edit(&self.text(), self.selection().1, &lines);
            self.apply(&edit);
        }
        self.att.last.set((notes::NoteStatus::default(), 1));
        self.refresh_atts();
        self.body.grab_focus();
    }

    /// Ctrl+V: files copied in a file manager, or a picture with no text.
    /// `true` when it was ours (the default paste is then not wanted).
    pub(super) fn paste_attachment(self: &Rc<Self>) -> bool {
        let clipboard = self.body.clipboard();
        let formats = clipboard.formats();
        if formats.contains_type(gdk::FileList::static_type()) {
            let weak = Rc::downgrade(self);
            clipboard.read_value_async(
                gdk::FileList::static_type(),
                glib::Priority::DEFAULT,
                gio::Cancellable::NONE,
                move |result| {
                    let (Ok(value), Some(editor)) = (result, weak.upgrade()) else {
                        return;
                    };
                    if let Ok(list) = value.get::<gdk::FileList>() {
                        let paths: Vec<PathBuf> =
                            list.files().iter().filter_map(|file| file.path()).collect();
                        editor.attach_paths(paths);
                    }
                },
            );
            return true;
        }
        if formats.contains_type(gdk::Texture::static_type())
            && !formats.contains_type(String::static_type())
        {
            let weak = Rc::downgrade(self);
            clipboard.read_texture_async(gio::Cancellable::NONE, move |result| {
                let (Ok(Some(texture)), Some(editor)) = (result, weak.upgrade()) else {
                    return;
                };
                editor.attach_bytes("Pasted image.png", texture.save_to_png_bytes().to_vec());
            });
            return true;
        }
        false
    }

    /// Removes the reference line at `line` from the text (the entry is
    /// tombstoned when the body is saved).
    fn remove_ref_line(self: &Rc<Self>, line: i32) {
        let text = self.text();
        let lines: Vec<&str> = text.split('\n').collect();
        let index = line as usize;
        if lines
            .get(index)
            .is_none_or(|l| notes::parse_ref(l).is_none())
        {
            return;
        }
        let start = line_start(&lines, index);
        if let Some(edit) = delete_edit(&text, start, true) {
            self.apply(&edit);
        }
    }

    fn rename_ref_line(self: &Rc<Self>, line: i32, name: &str) {
        let text = self.text();
        let Some(old) = text.split('\n').nth(line as usize) else {
            return;
        };
        let Some(reference) = notes::parse_ref(old) else {
            return;
        };
        let new = renamed_line(&reference, name);
        self.replace_line(line, old, &new);
    }
}

impl Card {
    /// Draws what `reference` is now; rebuilds the card only when that changed.
    fn show(&self, editor: &Rc<Editor>, reference: &AttRef, column: i32) {
        let held = entry(&reference.hash);
        let live = held.as_ref().is_some_and(|e| e.live);
        let present = held.as_ref().is_some_and(|e| e.present);
        let mime = held.as_ref().map(|e| e.mime.clone()).unwrap_or_default();
        let image = live && (reference.image || notes::is_image(&mime));
        self.shared.hash.replace(reference.hash.clone());
        self.shared.image.set(image);
        self.shared.present.set(present && live);
        let name = if reference.name.is_empty() {
            held.as_ref().map(|e| e.name.clone()).unwrap_or_default()
        } else {
            reference.name.clone()
        };
        let slot = slot_for(reference);
        let key = format!(
            "{}|{name}|{live}|{present}|{}|{column}|{slot}",
            reference.hash,
            held.as_ref().is_some_and(|e| e.failed)
        );
        if self.key.replace(key.clone()) == key && self.placed.get() {
            return;
        }
        self.placed.set(true);
        // A fresh content widget each time (its size request changes with the
        // column and the picture; a new widget is measured anew).
        if let Some(old) = self.content.take() {
            self.widget.remove(&old);
        }
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        self.widget.append(&content);
        self.content.replace(Some(content.clone()));
        self.widget.remove_css_class("dl-att-image");
        self.widget.remove_css_class("dl-att-chip");
        self.widget.remove_css_class("dl-att-muted");
        let label_text = if name.is_empty() {
            "Attachment"
        } else {
            name.as_str()
        };
        if !live {
            self.widget.add_css_class("dl-att-chip");
            self.widget.add_css_class("dl-att-muted");
            content.set_size_request(column.min(360), slot - GAP);
            fill_chip(
                &content,
                "desklink-broken-image-symbolic",
                "Attachment unavailable",
                None,
            );
            self.widget.set_tooltip_text(None);
            self.widget
                .update_property(&[gtk::accessible::Property::Label("Attachment unavailable")]);
            return;
        }
        if image && present {
            self.widget.add_css_class("dl-att-image");
            let (w, h) = dims_of(&reference.hash)
                .map_or((column.min(280), PLACEHOLDER_SLOT - GAP), |(w, h)| {
                    fit(w, h, column.min(TEXT_WIDTH))
                });
            content.set_size_request(w, h);
            // Shown when decoded; the sized, empty content holds its place.
            let widget = self.widget.clone();
            let shown = content.clone();
            load_texture(&reference.hash, NOTE_PICTURE_SIDE, move |texture| {
                // Redrawn meanwhile: this content is gone.
                if shown.parent().is_none() {
                    return;
                }
                match texture {
                    Some(texture) => {
                        let picture = gtk::Picture::for_paintable(&texture);
                        picture.set_content_fit(gtk::ContentFit::Cover);
                        picture.set_can_shrink(true);
                        picture.set_accessible_role(gtk::AccessibleRole::Presentation);
                        shown.append(&picture);
                    }
                    None => {
                        widget.add_css_class("dl-att-chip");
                        fill_chip(
                            &shown,
                            "desklink-broken-image-symbolic",
                            "This picture can't be shown",
                            None,
                        );
                    }
                }
            });
        } else {
            self.widget.add_css_class("dl-att-chip");
            let size = held.as_ref().map(|e| e.size).unwrap_or(0);
            let words = if present {
                size_words(size)
            } else if held.as_ref().is_some_and(|e| e.failed) {
                "Could not be fetched".to_string()
            } else if notes::att_connected() {
                "Syncing\u{2026}".to_string()
            } else {
                "Waiting for the device".to_string()
            };
            content.set_size_request(column.min(420), slot - GAP);
            fill_chip(&content, icon_for(&mime), label_text, Some(&words));
        }
        self.widget.set_tooltip_text(Some(label_text));
        let state = if present { "" } else { ", not here yet" };
        let kind = if image { "Picture" } else { "File" };
        self.widget
            .update_property(&[gtk::accessible::Property::Label(&format!(
                "{kind}: {label_text}{state}"
            ))]);
        // The decode may have found the true size (a rotated JPEG): the line
        // reserves its room again, once.
        if slot_for(reference) != slot {
            let weak = Rc::downgrade(editor);
            glib::idle_add_local_once(move || {
                if let Some(editor) = weak.upgrade() {
                    editor.sigs.borrow_mut().clear();
                    editor.restyle();
                }
            });
        }
    }
}

fn fill_chip(content: &gtk::Box, icon: &str, name: &str, detail: Option<&str>) {
    let row = gtk::Box::builder()
        .spacing(10)
        .valign(gtk::Align::Center)
        .hexpand(true)
        .build();
    row.append(&gtk::Image::from_icon_name(icon));
    let title = gtk::Label::builder()
        .label(name)
        .xalign(0.0)
        .hexpand(true)
        .ellipsize(gtk::pango::EllipsizeMode::Middle)
        .build();
    row.append(&title);
    if let Some(detail) = detail {
        row.append(
            &gtk::Label::builder()
                .label(detail)
                .css_classes(["dl-secondary"])
                .build(),
        );
    }
    content.append(&row);
}

impl Shared {
    /// Click, Enter: a picture in the viewer, anything else in its own app.
    fn open(self: &Rc<Self>) {
        let (Some(editor), hash) = (self.editor.upgrade(), self.hash.borrow().clone()) else {
            return;
        };
        if !self.present.get() {
            super::toast_from(&editor.body, "This file has not arrived yet.");
            return;
        }
        let name = display_name(&hash);
        if self.image.get() {
            show_picture(&editor, &hash, &name);
        } else {
            open_in_app(&editor.body, &hash, &name);
        }
    }

    fn save_as(self: &Rc<Self>) {
        let (Some(editor), hash) = (self.editor.upgrade(), self.hash.borrow().clone()) else {
            return;
        };
        if !self.present.get() {
            super::toast_from(&editor.body, "This file has not arrived yet.");
            return;
        }
        save_as(&editor.body, &hash, &display_name(&hash));
    }

    fn rename(self: &Rc<Self>) {
        let (Some(editor), hash) = (self.editor.upgrade(), self.hash.borrow().clone()) else {
            return;
        };
        let line = self.line.get();
        let current = display_name(&hash);
        let entry = gtk::Entry::builder()
            .text(&current)
            .activates_default(true)
            .width_request(320)
            .build();
        entry.update_property(&[gtk::accessible::Property::Label("New name")]);
        let dialog = ui_kit::alert(Some("Rename"), None);
        dialog.set_extra_child(Some(&entry));
        dialog.add_responses(&[("cancel", "_Cancel"), ("rename", "_Rename")]);
        dialog.set_response_appearance("rename", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("rename"));
        dialog.set_close_response("cancel");
        let field = entry.clone();
        let weak = Rc::downgrade(&editor);
        dialog.choose(&editor.body, gio::Cancellable::NONE, move |response| {
            if response == "rename" {
                if let Some(editor) = weak.upgrade() {
                    editor.rename_ref_line(line, field.text().as_str());
                }
            }
        });
        entry.grab_focus();
    }

    fn remove(self: &Rc<Self>) {
        if let Some(editor) = self.editor.upgrade() {
            editor.remove_ref_line(self.line.get());
            editor.body.grab_focus();
        }
    }
}

/// The name shown for `hash`: the manifest's (what a rename edits is the line).
fn display_name(hash: &str) -> String {
    entry(hash)
        .map(|e| e.name)
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "attachment".to_string())
}

// ── Open, save, view ───────────────────────────────────────────────────────

/// A copy in the user's runtime directory (tmpfs, 0700), opened by the system's
/// app for it. Copies older than an hour are removed at the next open; all
/// of them go with the session.
fn open_in_app(widget: &impl IsA<gtk::Widget>, hash: &str, name: &str) {
    let Some(store) = notes::att_blobs() else {
        return;
    };
    let Some(dir) = dirs::runtime_dir()
        .or_else(dirs::cache_dir)
        .map(|d| d.join("desklink").join("notes-open"))
    else {
        return;
    };
    use std::os::unix::fs::DirBuilderExt;
    let _ = std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir);
    let target = dir.join(&hash[..16]);
    let hash = hash.to_string();
    let file = target.join(notes::clean_name(name));
    let window = widget.root().and_downcast::<gtk::Window>();
    let anchor = widget.as_ref().clone();
    // The decrypting export and its fsync run off the UI thread: a large
    // attachment must not freeze the window.
    glib::spawn_future_local(async move {
        let exported = gio::spawn_blocking({
            let (file, target) = (file.clone(), target.clone());
            let dir = dir.clone();
            move || {
                for old in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                    let stale = old
                        .metadata()
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|t| t.elapsed().ok())
                        .is_none_or(|age| age.as_secs() > 3600);
                    if stale {
                        let _ = std::fs::remove_dir_all(old.path());
                    }
                }
                let _ = std::fs::DirBuilder::new()
                    .recursive(true)
                    .mode(0o700)
                    .create(&target);
                let _ = std::fs::remove_file(&file);
                store.export(&hash, &file).is_ok()
            }
        })
        .await
        .unwrap_or(false);
        if !exported {
            super::toast_from(&anchor, "That file could not be opened.");
            return;
        }
        let launcher = gtk::FileLauncher::new(Some(&gio::File::for_path(&file)));
        launcher.launch(window.as_ref(), gio::Cancellable::NONE, move |result| {
            if result.is_err() {
                super::toast_from(&anchor, "No app could open that file.");
            }
        });
    });
}

/// "Save as…": a copy to a place the person picks.
fn save_as(widget: &impl IsA<gtk::Widget>, hash: &str, name: &str) {
    let Some(window) = widget.root().and_downcast::<gtk::Window>() else {
        return;
    };
    let dialog = gtk::FileDialog::builder()
        .title("Save a copy")
        .initial_name(notes::clean_name(name))
        .modal(true)
        .build();
    let (hash, anchor) = (hash.to_string(), widget.as_ref().clone());
    dialog.save(Some(&window), gio::Cancellable::NONE, move |result| {
        let Some(path) = result.ok().and_then(|file| file.path()) else {
            return;
        };
        // Written beside the target and renamed over it only when whole: a blob that cannot be read must not cost the person the file they chose.
        let mut part = path.clone().into_os_string();
        part.push(".desklink-part");
        let part = std::path::PathBuf::from(part);
        let saved = notes::att_blobs().is_some_and(|store| {
            std::fs::File::create(&part)
                .map_err(|_| ())
                .and_then(|mut file| store.read_to(&hash, 0, &mut file).map_err(|_| ()))
                .and_then(|()| std::fs::rename(&part, &path).map_err(|_| ()))
                .is_ok()
        });
        if !saved {
            let _ = std::fs::remove_file(&part);
            super::toast_from(&anchor, "That file could not be saved.");
        }
    });
}

/// The picture at full size in a window of its own: Save as, Escape closes.
fn show_picture(editor: &Rc<Editor>, hash: &str, name: &str) {
    let (shown, hash_owned, name_owned) = (Rc::clone(editor), hash.to_string(), name.to_string());
    load_texture(hash, MAX_VIEW_SIDE, move |texture| match texture {
        Some(texture) => show_texture(&shown, &hash_owned, &name_owned, &texture),
        None => super::toast_from(&shown.body, "This picture can't be shown."),
    });
}

/// [`show_picture`] once its picture is decoded.
fn show_texture(editor: &Rc<Editor>, hash: &str, name: &str, texture: &gdk::Texture) {
    let Some(window) = editor.root.root().and_downcast::<gtk::Window>() else {
        return;
    };
    let picture = gtk::Picture::for_paintable(texture);
    picture.set_content_fit(gtk::ContentFit::Contain);
    picture.set_can_shrink(true);
    picture.update_property(&[gtk::accessible::Property::Label(name)]);
    let save = ui_kit::button(ui_kit::ButtonKind::Text, "Save as\u{2026}", None);
    let open = ui_kit::button(ui_kit::ButtonKind::Text, "Open with\u{2026}", None);
    let bar = gtk::Box::builder()
        .spacing(8)
        .margin_top(8)
        .margin_bottom(8)
        .margin_start(12)
        .margin_end(12)
        .build();
    bar.append(
        &gtk::Label::builder()
            .label(name)
            .xalign(0.0)
            .hexpand(true)
            .ellipsize(gtk::pango::EllipsizeMode::Middle)
            .build(),
    );
    bar.append(&open);
    bar.append(&save);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.append(&bar);
    picture.set_vexpand(true);
    picture.set_hexpand(true);
    content.append(&picture);
    let dialog = adw::Dialog::builder()
        .title(name)
        .content_width((f64::from(window.width()) * 0.86) as i32)
        .content_height((f64::from(window.height()) * 0.86) as i32)
        .child(&content)
        .build();
    let (anchor, hash_s, name_s) = (editor.body.clone(), hash.to_string(), name.to_string());
    save.connect_clicked({
        let (anchor, hash, name) = (anchor.clone(), hash_s.clone(), name_s.clone());
        move |_| save_as(&anchor, &hash, &name)
    });
    open.connect_clicked(move |_| open_in_app(&anchor, &hash_s, &name_s));
    dialog.present(Some(&window));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// C4: no picture is read or decoded on the main thread: the only decode
    /// runs inside `gio::spawn_blocking`, at the size it is shown.
    /// A file that finished after another note was opened: its line goes to
    /// the end of the note it was added to.
    #[test]
    fn late_attachment_lines_go_to_the_end_of_their_own_note() {
        let mut body = String::from("text");
        add_lines(&mut body, &["![a](x)".into(), "![b](y)".into()]);
        assert_eq!(body, "text\n![a](x)\n![b](y)");
        let mut empty = String::new();
        add_lines(&mut empty, &["![a](x)".into()]);
        assert_eq!(empty, "![a](x)");
    }

    #[test]
    fn pictures_are_decoded_off_the_main_thread() {
        let production = crate::source_scan::production(include_str!("att.rs"));
        assert!(!production.contains("fn texture_of"));
        assert!(production.contains("gio::spawn_blocking(move || decode_picture(&hash, side))"));
        assert_eq!(
            production.matches("decode_picture(").count(),
            2,
            "defined and spawned"
        );
        assert_eq!(
            production.matches(".read_all(").count(),
            1,
            "only in decode_picture"
        );
        assert!(production.contains("load_texture(&reference.hash, NOTE_PICTURE_SIDE"));
    }

    fn line(hash_char: char) -> String {
        format!(
            "![p](desklink-attachment:{})",
            hash_char.to_string().repeat(64)
        )
    }

    fn apply(text: &str, edit: &Edit) -> String {
        crate::window::notes_md::apply(text, edit)
    }

    #[test]
    fn a_picture_is_fitted_to_the_column_and_never_enlarged() {
        assert_eq!(fit(4000, 3000, 720), (560, 420), "the height cap decides");
        assert_eq!(fit(1000, 400, 720), (720, 288), "the column decides");
        assert_eq!(fit(100, 50, 720), (100, 50), "small stays small");
        assert_eq!(fit(0, 0, 720), (1, 1));
    }

    #[test]
    fn backspace_and_delete_take_a_card_as_one_unit() {
        let a = line('a');
        let text = format!("before\n{a}\nafter");
        // On the card's line, either key removes the line.
        let on = "before\n".chars().count() + 3;
        for forward in [false, true] {
            let edit = delete_edit(&text, on, forward).unwrap();
            assert_eq!(apply(&text, &edit), "before\nafter");
        }
        // Backspace at the start of the line below it.
        let below = "before\n".chars().count() + a.chars().count() + 1;
        let edit = delete_edit(&text, below, false).unwrap();
        assert_eq!(apply(&text, &edit), "before\nafter");
        // Delete at the end of the line above it.
        let edit = delete_edit(&text, "before".len(), true).unwrap();
        assert_eq!(apply(&text, &edit), "before\nafter");
        // Elsewhere is the ordinary key's business.
        assert_eq!(delete_edit(&text, 2, false), None);
        assert_eq!(delete_edit(&text, below + 2, false), None);
        // A card that ends the text takes the newline before it.
        let last = format!("before\n{a}");
        let edit = delete_edit(&last, last.chars().count(), false).unwrap();
        assert_eq!(apply(&last, &edit), "before");
        // The only line.
        let edit = delete_edit(&a, 0, true).unwrap();
        assert_eq!(apply(&a, &edit), "");
        // A near miss is text, not a card.
        let near = format!("x{a}");
        assert_eq!(delete_edit(&near, 3, false), None);
    }

    #[test]
    fn lines_go_after_the_caret_line_or_in_an_empty_one() {
        let a = vec![line('a'), line('b')];
        let text = "one\ntwo\nthree";
        // After the first line.
        let edit = insert_edit(text, 1, &a);
        assert_eq!(
            apply(text, &edit),
            format!("one\n{}\n{}\ntwo\nthree", a[0], a[1])
        );
        // At the end of the text a blank line follows, for typing on.
        let edit = insert_edit(text, text.chars().count(), &a);
        assert_eq!(
            apply(text, &edit),
            format!("one\ntwo\nthree\n{}\n{}\n", a[0], a[1])
        );
        // An empty line is replaced.
        let text = "one\n\ntwo";
        let edit = insert_edit(text, 4, &a);
        assert_eq!(apply(text, &edit), format!("one\n{}\n{}\ntwo", a[0], a[1]));
        // An empty note.
        let edit = insert_edit("", 0, &a[..1]);
        assert_eq!(apply("", &edit), format!("{}\n", a[0]));
        // The caret ends after what went in.
        let text = "one\ntwo";
        let edit = insert_edit(text, 0, &a[..1]);
        assert_eq!(edit.select.0, apply(text, &edit).find("\ntwo").unwrap());
    }

    #[test]
    fn the_words_a_person_wrote_leave_out_the_reference_lines() {
        let a = line('a');
        assert_eq!(without_refs(&format!("one\n{a}\ntwo")), "one\ntwo");
        assert_eq!(without_refs("plain"), "plain");
        assert_eq!(crate::window::notes::plain_words(&a), "p");
    }

    #[test]
    fn a_rename_changes_only_the_reference_text() {
        let reference = notes::parse_ref(&line('c')).unwrap();
        let renamed = renamed_line(&reference, " new [name]\n ");
        let again = notes::parse_ref(&renamed).unwrap();
        assert_eq!(again.name, "new [name]");
        assert_eq!(again.hash, reference.hash);
        assert!(again.image);
        let long = renamed_line(&reference, &"x".repeat(200));
        assert_eq!(notes::parse_ref(&long).unwrap().name.chars().count(), 80);
    }

    #[test]
    fn the_status_line_says_what_is_going_on() {
        let status = |total, syncing, waiting, failed| notes::NoteStatus {
            total,
            here: total - syncing - waiting - failed,
            syncing,
            waiting,
            failed,
        };
        assert_eq!(status_words(&status(3, 0, 0, 0)), None);
        assert_eq!(
            status_words(&status(3, 2, 0, 0)).unwrap(),
            "Syncing 2 of 3 files"
        );
        assert_eq!(
            status_words(&status(1, 1, 0, 0)).unwrap(),
            "Syncing 1 of 1 file"
        );
        assert_eq!(
            status_words(&status(3, 0, 1, 0)).unwrap(),
            "Waiting for the device to send 1 of 3 files"
        );
        assert_eq!(
            status_words(&status(2, 0, 0, 1)).unwrap(),
            "1 file of 2 could not be fetched"
        );
        assert_eq!(size_words(999), "999 B");
        assert_eq!(size_words(1_500_000), "1.5 MB");
    }

    #[test]
    fn icons_follow_the_kind() {
        assert_eq!(icon_for("image/png"), "desklink-image-symbolic");
        assert_eq!(
            icon_for("application/pdf"),
            "desklink-picture-as-pdf-symbolic"
        );
        assert_eq!(icon_for("application/zip"), "desklink-folder-zip-symbolic");
        assert_eq!(
            icon_for("application/octet-stream"),
            "desklink-description-symbolic"
        );
    }

    // ── The widgets (on the headless display) ──────────────────────────────

    fn editor() -> Rc<Editor> {
        let resources = crate::load_resources().expect("the bundled resources");
        gtk::gio::resources_register(&resources);
        let editor = Editor::new();
        editor.stack.add_named(&editor.root, Some("editor"));
        editor
    }

    fn png(width: i32, height: i32) -> Vec<u8> {
        let pixbuf =
            gtk::gdk_pixbuf::Pixbuf::new(gtk::gdk_pixbuf::Colorspace::Rgb, false, 8, width, height)
                .unwrap();
        pixbuf.fill(0x3366_ccff);
        pixbuf.save_to_bufferv("png", &[]).unwrap()
    }

    fn pump(what: &str, mut done: impl FnMut() -> bool) {
        let context = glib::MainContext::default();
        let started = std::time::Instant::now();
        while !done() {
            assert!(started.elapsed().as_secs() < 20, "{what}");
            context.iteration(false);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    fn labels(widget: &gtk::Widget, out: &mut Vec<String>) {
        if let Some(label) = widget.downcast_ref::<gtk::Label>() {
            out.push(label.label().to_string());
        }
        let mut child = widget.first_child();
        while let Some(c) = child {
            labels(&c, out);
            child = c.next_sibling();
        }
    }

    fn shown(editor: &Rc<Editor>) -> Vec<(bool, Vec<String>, bool, bool)> {
        editor.restyle();
        editor.sync_checks();
        editor
            .att
            .cards
            .borrow()
            .iter()
            .filter(|card| card.widget.is_visible())
            .map(|card| {
                let mut text = Vec::new();
                labels(card.widget.upcast_ref(), &mut text);
                (
                    card.widget.has_css_class("dl-att-image"),
                    text,
                    card.widget.has_css_class("dl-att-muted"),
                    card.widget.has_css_class("dl-att-chip"),
                )
            })
            .collect()
    }

    fn fresh_note() -> (std::path::PathBuf, String) {
        let dir = std::env::temp_dir().join(format!("desklink-attui-{}", uuid::Uuid::new_v4()));
        notes::install(dir.clone());
        notes::att_reset_for_test();
        let id = notes::new_note("Trip").unwrap();
        (dir, id)
    }

    #[test]
    fn an_attached_picture_is_a_card_a_file_a_chip_and_removing_the_line_removes_the_entry() {
        let _shelf = notes::tests::ONE_SHELF
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let (dir, id) = fresh_note();
        crate::test_display::run({
            let (dir, id) = (dir.clone(), id.clone());
            move || {
                // A window another test opened meanwhile selects its phone's notebook.
                notes::select(notes::THIS_COMPUTER);
                let editor = editor();
                editor.load(notes::note(&id).as_ref());
                let picture = dir.join("holiday.png");
                let report = dir.join("report.pdf");
                std::fs::write(&picture, png(64, 48)).unwrap();
                std::fs::write(&report, b"%PDF-1.4 not really").unwrap();
                editor.attach_paths(vec![picture, report]);
                pump("the lines", || {
                    editor.text().matches("desklink-attachment:").count() == 2
                });
                // The picture was re-encoded to a JPEG (no transparency), the file kept.
                let text = editor.text();
                let refs: Vec<AttRef> = text.lines().filter_map(notes::parse_ref).collect();
                assert_eq!(refs.len(), 2);
                assert!(refs[0].image && refs[0].name == "holiday.jpg", "{refs:?}");
                assert!(!refs[1].image && refs[1].name == "report.pdf");
                editor.save();
                let stored = notes::note(&id).unwrap();
                assert_eq!(
                    notes::entries_of(&stored).iter().filter(|e| e.live).count(),
                    2,
                    "both are live in the manifest"
                );
                // Cards: a rounded picture sized to its aspect, a chip with name and size.
                let cards = shown(&editor);
                assert_eq!(cards.len(), 2, "{cards:?}");
                assert!(cards[0].0 && !cards[0].3, "a picture card");
                assert!(
                    cards[1].3 && cards[1].1.iter().any(|l| l == "report.pdf"),
                    "{cards:?}"
                );
                let picture_card = editor.att.cards.borrow()[0].widget.clone();
                let drawn = editor.att.cards.borrow()[0]
                    .content
                    .borrow()
                    .clone()
                    .unwrap();
                assert_eq!(drawn.size_request(), (64, 48), "never enlarged");
                assert!(picture_card.is_focusable(), "keyboard reachable");
                // The reference lines are hidden, read-only and reserve the card's room.
                let buffer = editor.body.buffer();
                let at = text.find("![holiday.jpg]").unwrap() as i32;
                let on = |name: &str| {
                    buffer
                        .tag_table()
                        .lookup(name)
                        .is_some_and(|tag| buffer.iter_at_offset(at + 3).has_tag(&tag))
                };
                assert!(on("invisible") && on(&format!("att-{}", 48 + GAP)));
                // The Menu key off a card's line is the text's own.
                buffer.place_cursor(&buffer.iter_at_offset(1));
                assert!(!editor.key(gdk::Key::Menu, gdk::ModifierType::empty()));
                // Backspace on the picture's line takes the card, and the save
                // removes its manifest entry (the blob stays for its grace).
                let hash = refs[0].hash.clone();
                buffer.place_cursor(&buffer.iter_at_offset(at + 2));
                assert!(editor.key(gdk::Key::BackSpace, gdk::ModifierType::empty()));
                assert_eq!(editor.text().matches("desklink-attachment:").count(), 1);
                editor.save();
                let stored = notes::note(&id).unwrap();
                assert!(!notes::entries_of(&stored)
                    .iter()
                    .any(|e| e.hash == hash && e.live));
                assert!(
                    notes::att_blobs().unwrap().has(&hash),
                    "kept for the 7 days"
                );
                assert_eq!(shown(&editor).len(), 1);
                // Undo brings the line back, and the save brings the entry back.
                editor.body.buffer().undo();
                assert_eq!(editor.text().matches("desklink-attachment:").count(), 2);
                editor.save();
                let stored = notes::note(&id).unwrap();
                assert!(notes::entries_of(&stored)
                    .iter()
                    .any(|e| e.hash == hash && e.live));
            }
        });
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_file_not_here_yet_says_so_and_a_removed_entry_is_unavailable() {
        let _shelf = notes::tests::ONE_SHELF
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let (dir, id) = fresh_note();
        let bytes = png(40, 40);
        let added =
            notes::add_attachment(&id, "p.png", "image/png", None, &mut &bytes[..]).unwrap();
        let line = notes::format_ref(&AttRef {
            image: true,
            name: "p.png".into(),
            hash: added.hash.clone(),
        });
        notes::edit_note(&id, |note| note.body = format!("hello\n{line}\nbye")).unwrap();
        crate::test_display::run({
            let (id, hash) = (id.clone(), added.hash.clone());
            move || {
                // A window another test opened meanwhile selects its phone's notebook.
                notes::select(notes::THIS_COMPUTER);
                let editor = editor();
                // The blob is gone (never synced): the card waits, the status line says so.
                notes::att_blobs().unwrap().delete(&hash);
                editor.load(notes::note(&id).as_ref());
                let cards = shown(&editor);
                assert_eq!(cards.len(), 1);
                assert!(
                    cards[0].1.iter().any(|l| l == "Waiting for the device"),
                    "{cards:?}"
                );
                assert!(editor.att.row.is_visible());
                assert_eq!(
                    editor.att.label.label(),
                    "Waiting for the device to send 1 of 1 file"
                );
                // Removed from the manifest while the line stays: unavailable, never dropped.
                notes::edit_note(&id, |note| {
                    notes::tombstone_in(note, std::slice::from_ref(&hash), notes::now_for_edits());
                })
                .unwrap();
                editor.load(notes::note(&id).as_ref());
                let cards = shown(&editor);
                assert_eq!(cards.len(), 1);
                assert!(cards[0].2, "muted");
                assert!(
                    cards[0].1.iter().any(|l| l == "Attachment unavailable"),
                    "{cards:?}"
                );
                assert!(editor.text().contains(&hash), "the line is kept");
                assert!(!editor.att.row.is_visible());
            }
        });
        let _ = std::fs::remove_dir_all(dir);
    }
}
