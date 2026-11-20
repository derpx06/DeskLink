//! What the open Bucket shows and in which order: the live name filter,
//! sorting (folders always first), "Recently used", the tint of a kind, and
//! the remembered sort and view mode. Pure: no widgets.
//!
//! Sibling edges: none.

use super::Item;

/// The column the table is ordered by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum SortKey {
    Name,
    #[default]
    Modified,
    Size,
}

/// How the files are drawn: the table, or a grid of cards.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum ViewMode {
    List,
    /// The default: cards (a saved choice of the table is kept).
    #[default]
    Grid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Sort {
    pub(super) key: SortKey,
    /// Largest, newest or Z first.
    pub(super) descending: bool,
}

impl Default for Sort {
    /// Newest first, as a cloud file manager's "Last modified".
    fn default() -> Self {
        Self::first_for(SortKey::Modified)
    }
}

impl Sort {
    /// The direction a column starts in when chosen: names A to Z, dates and
    /// sizes biggest first.
    pub(super) fn first_for(key: SortKey) -> Self {
        Self {
            key,
            descending: key != SortKey::Name,
        }
    }

    /// A click on a column head: the same column flips, another one starts
    /// in its own first direction.
    pub(super) fn chosen(self, key: SortKey) -> Self {
        if self.key == key {
            Self {
                key,
                descending: !self.descending,
            }
        } else {
            Self::first_for(key)
        }
    }
}

/// What is remembered between runs: `name|modified|size`, `asc|desc`,
/// `list|grid`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Prefs {
    pub(super) sort: Sort,
    pub(super) mode: ViewMode,
}

impl Prefs {
    pub(super) fn render(self) -> String {
        format!(
            "{} {} {}",
            match self.sort.key {
                SortKey::Name => "name",
                SortKey::Modified => "modified",
                SortKey::Size => "size",
            },
            if self.sort.descending { "desc" } else { "asc" },
            match self.mode {
                ViewMode::List => "list",
                ViewMode::Grid => "grid",
            }
        )
    }

    /// Anything unreadable is the default, never an error.
    pub(super) fn parse(text: &str) -> Self {
        let words: Vec<&str> = text.split_whitespace().collect();
        let [key, direction, mode] = words[..] else {
            return Self::default();
        };
        let key = match key {
            "name" => SortKey::Name,
            "modified" => SortKey::Modified,
            "size" => SortKey::Size,
            _ => return Self::default(),
        };
        let descending = match direction {
            "asc" => false,
            "desc" => true,
            _ => return Self::default(),
        };
        let mode = match mode {
            "list" => ViewMode::List,
            "grid" => ViewMode::Grid,
            _ => return Self::default(),
        };
        Self {
            sort: Sort { key, descending },
            mode,
        }
    }
}

/// The last part of a path.
pub(super) fn leaf(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Whether an item's name has `query` in it (any case, edges trimmed); an
/// empty query has every name.
pub(super) fn matches(path: &str, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    query.is_empty() || leaf(path).to_lowercase().contains(&query)
}

/// `items` that match `query`, folders first, then by `sort`; equal items go
/// by name (A to Z) so the order never jumps between refreshes.
pub(super) fn arrange(items: &[Item], query: &str, sort: Sort) -> Vec<Item> {
    let mut shown: Vec<Item> = items
        .iter()
        .filter(|item| matches(&item.path, query))
        .cloned()
        .collect();
    shown.sort_by(|a, b| {
        let by_name = || {
            leaf(&a.path)
                .to_lowercase()
                .cmp(&leaf(&b.path).to_lowercase())
        };
        let by_key = match sort.key {
            SortKey::Name => by_name(),
            SortKey::Modified => a.mtime.cmp(&b.mtime),
            SortKey::Size => a.size.cmp(&b.size),
        };
        let by_key = if sort.descending {
            by_key.reverse()
        } else {
            by_key
        };
        b.dir
            .cmp(&a.dir)
            .then(by_key)
            .then_with(by_name)
            .then_with(|| a.path.cmp(&b.path))
    });
    shown
}

/// "Recently used": the newest `count` items of the whole Bucket, newest first.
pub(super) fn recent(items: &[Item], count: usize) -> Vec<Item> {
    let mut newest: Vec<Item> = items.to_vec();
    newest.sort_by(|a, b| b.mtime.cmp(&a.mtime).then_with(|| a.path.cmp(&b.path)));
    newest.truncate(count);
    newest
}

/// Which of the kit's tints a name wears: pictures pink, video and audio
/// purple, PDFs blue, text green, archives amber, folders blue, the rest grey.
pub(super) fn tint_for(path: &str, dir: bool) -> &'static str {
    if dir {
        return "blue";
    }
    let kind = gtk::gio::content_type_guess(Some(leaf(path)), &[]).0;
    match kind.split('/').next().unwrap_or_default() {
        "image" => "pink",
        "video" | "audio" => "purple",
        "text" => "green",
        _ if kind.contains("pdf") => "blue",
        _ if kind.contains("zip") || kind.contains("tar") || kind.contains("compressed") => "amber",
        _ => "grey",
    }
}

/// "PDF", "JPG": the upper-case extension, or "File".
pub(super) fn type_label(path: &str) -> String {
    leaf(path)
        .rsplit_once('.')
        .filter(|(stem, ext)| !stem.is_empty() && !ext.is_empty() && ext.len() <= 5)
        .map_or_else(|| "File".to_string(), |(_, ext)| ext.to_uppercase())
}

/// What a header checkbox shows for `chosen` of `total` rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Chosen {
    None,
    Some,
    All,
}

pub(super) fn chosen_of(chosen: usize, total: usize) -> Chosen {
    match chosen {
        0 => Chosen::None,
        n if n >= total => Chosen::All,
        _ => Chosen::Some,
    }
}

/// An item moved or deleted outside DeskLink: it says it is in sync but its
/// file is not on this computer.
pub(super) fn is_gone(item: &Item, exists: bool) -> bool {
    !exists && item.state == super::ItemState::Synced
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_links::folders::{ItemState, Side};

    fn item(path: &str, dir: bool, size: u64, mtime: i64) -> Item {
        Item {
            dir,
            path: path.into(),
            size,
            mtime,
            from: Side::Desk,
            state: ItemState::Synced,
        }
    }

    fn paths(items: &[Item]) -> Vec<&str> {
        items.iter().map(|item| item.path.as_str()).collect()
    }

    fn sample() -> Vec<Item> {
        vec![
            item("b.txt", false, 30, 200),
            item("Zed", true, 0, 100),
            item("a.pdf", false, 10, 300),
            item("Alpha", true, 0, 400),
            item("c.png", false, 20, 100),
        ]
    }

    #[test]
    fn folders_come_first_whatever_the_sort() {
        let by = |key, descending| paths_of(arrange(&sample(), "", Sort { key, descending }));
        assert_eq!(
            by(SortKey::Name, false),
            ["Alpha", "Zed", "a.pdf", "b.txt", "c.png"]
        );
        assert_eq!(
            by(SortKey::Name, true),
            ["Zed", "Alpha", "c.png", "b.txt", "a.pdf"]
        );
        assert_eq!(
            by(SortKey::Modified, true),
            ["Alpha", "Zed", "a.pdf", "b.txt", "c.png"]
        );
        assert_eq!(
            by(SortKey::Modified, false),
            ["Zed", "Alpha", "c.png", "b.txt", "a.pdf"]
        );
        assert_eq!(
            by(SortKey::Size, true),
            ["Alpha", "Zed", "b.txt", "c.png", "a.pdf"]
        );
        assert_eq!(
            by(SortKey::Size, false),
            ["Alpha", "Zed", "a.pdf", "c.png", "b.txt"]
        );
    }

    fn paths_of(items: Vec<Item>) -> Vec<String> {
        items.into_iter().map(|item| item.path).collect()
    }

    #[test]
    fn equal_items_keep_a_stable_order_by_name() {
        let items = vec![
            item("m.txt", false, 5, 1),
            item("B.txt", false, 5, 1),
            item("a.txt", false, 5, 1),
        ];
        let sorted = arrange(&items, "", Sort::first_for(SortKey::Size));
        assert_eq!(paths(&sorted), ["a.txt", "B.txt", "m.txt"]);
    }

    #[test]
    fn the_filter_is_a_case_blind_name_match_on_the_last_part() {
        assert!(matches("Trips/Rome/Ticket.PDF", "ticket"));
        assert!(matches("Trips/Rome/Ticket.PDF", "  .pdf "));
        assert!(
            !matches("Trips/Rome/Ticket.pdf", "rome"),
            "folders above do not count"
        );
        assert!(matches("anything", ""));
        assert!(matches("anything", "   "));
        let found = arrange(&sample(), "A", Sort::default());
        assert_eq!(paths(&found), ["Alpha", "a.pdf"]);
        assert!(arrange(&sample(), "nothing like it", Sort::default()).is_empty());
    }

    #[test]
    fn recently_used_is_the_newest_five_of_everything() {
        let mut items: Vec<Item> = (0..8)
            .map(|n| item(&format!("f{n}.txt"), false, 1, n * 10))
            .collect();
        items.push(item("Trips/Rome/new.pdf", false, 1, 1000));
        items.push(item("Folder", true, 0, 55));
        let newest = recent(&items, 5);
        assert_eq!(
            paths(&newest),
            ["Trips/Rome/new.pdf", "f7.txt", "f6.txt", "Folder", "f5.txt"]
        );
        assert_eq!(recent(&items[..2], 5).len(), 2);
        assert!(recent(&[], 5).is_empty());
    }

    #[test]
    fn a_column_click_flips_the_same_column_and_resets_another() {
        let sort = Sort::default();
        assert_eq!((sort.key, sort.descending), (SortKey::Modified, true));
        let flipped = sort.chosen(SortKey::Modified);
        assert_eq!(
            (flipped.key, flipped.descending),
            (SortKey::Modified, false)
        );
        let name = flipped.chosen(SortKey::Name);
        assert_eq!((name.key, name.descending), (SortKey::Name, false));
        let size = name.chosen(SortKey::Size);
        assert_eq!((size.key, size.descending), (SortKey::Size, true));
    }

    #[test]
    fn the_remembered_view_round_trips_and_bad_text_is_the_default() {
        let prefs = Prefs {
            sort: Sort {
                key: SortKey::Size,
                descending: false,
            },
            mode: ViewMode::List,
        };
        assert_eq!(prefs.render(), "size asc list");
        assert_eq!(Prefs::parse("size asc list"), prefs);
        assert_eq!(
            Prefs::parse("name asc list").mode,
            ViewMode::List,
            "a saved table stays"
        );
        assert_eq!(Prefs::parse(&Prefs::default().render()), Prefs::default());
        assert_eq!(Prefs::default().render(), "modified desc grid");
        for bad in [
            "",
            "size",
            "size up grid",
            "weight asc grid",
            "name asc cards",
            "a b c d",
        ] {
            assert_eq!(Prefs::parse(bad), Prefs::default(), "{bad:?}");
        }
    }

    #[test]
    fn kinds_wear_their_tint_and_label() {
        assert_eq!(tint_for("Trips", true), "blue");
        assert_eq!(tint_for("Sunset.jpg", false), "pink");
        assert_eq!(tint_for("Screencast.mp4", false), "purple");
        assert_eq!(tint_for("Report.pdf", false), "blue");
        assert_eq!(tint_for("notes.txt", false), "green");
        assert_eq!(tint_for("backup.zip", false), "amber");
        assert_eq!(tint_for("thing.keystore", false), "grey");
        assert_eq!(type_label("Trips/Sunset.jpg"), "JPG");
        assert_eq!(type_label("Makefile"), "File");
        assert_eq!(type_label(".hidden"), "File");
        assert_eq!(type_label("archive.tar.gz"), "GZ");
    }

    #[test]
    fn the_header_checkbox_is_none_some_or_all() {
        assert_eq!(chosen_of(0, 4), Chosen::None);
        assert_eq!(chosen_of(2, 4), Chosen::Some);
        assert_eq!(chosen_of(4, 4), Chosen::All);
        assert_eq!(chosen_of(0, 0), Chosen::None);
    }

    #[test]
    fn only_a_synced_item_without_its_file_is_gone() {
        let synced = item("a.txt", false, 1, 1);
        assert!(is_gone(&synced, false));
        assert!(!is_gone(&synced, true));
        let mut moving = synced.clone();
        moving.state = ItemState::Receiving;
        assert!(
            !is_gone(&moving, false),
            "a file still arriving is not gone"
        );
    }
}
