//! The sync model and its planner: version vectors, manifest entries, path and
//! name rules, conflict names, [`plan`] and [`apply_scan`]. No I/O and no
//! threads (a plain seam formats the date in a conflict name), so it is tested
//! directly and by `property_tests`.
//!
//! Part of `desklink-core`: it uses `file_protocol` (`validate_relpath`,
//! `is_bidi`) and owns the limits it plans with. The app's `device_links::folders`
//! imports it as its `model` part.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::file_protocol::validate_relpath;

// Limits that bound the model.
/// Manifest entries per pair (live and tombstones).
pub const MAX_FILES: usize = 20_000;
/// F8c: folder levels in a Bucket: folders `A` and `A/B`, with files in any.
pub const MAX_BUCKET_DEPTH: usize = 2;
/// F8c: a name (one path segment) is at most this many bytes.
pub const MAX_NAME_BYTES: usize = 255;
pub const TOMBSTONE_DAYS: i64 = 30;

// ── The model ──────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Side {
    Desk,
    Phone,
}

/// P6: one counter per device id (absent = 0, zeros are never stored), so
/// any number of devices converge: each bumps its own on a local change.
/// The Bucket is hub-and-spoke (a pair is this desk and one other device),
/// so the desk relays what one device did to the next.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Vv(BTreeMap<String, u64>);

/// The two ends of a pair: this desk's id and the other device's, and which
/// one is acting. The desk's version keeps the name in a conflict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ctx {
    pub side: Side,
    pub desk: String,
    pub phone: String,
}

impl Ctx {
    /// This computer acting in its pair with `phone`.
    pub fn desk(desk: &str, phone: &str) -> Ctx {
        Ctx {
            side: Side::Desk,
            desk: desk.to_string(),
            phone: phone.to_string(),
        }
    }

    pub fn id_of(&self, side: Side) -> &str {
        match side {
            Side::Desk => &self.desk,
            Side::Phone => &self.phone,
        }
    }

    /// The counter id this side bumps.
    pub fn me(&self) -> &str {
        self.id_of(self.side)
    }
}

impl Vv {
    pub fn get(&self, id: &str) -> u64 {
        self.0.get(id).copied().unwrap_or(0)
    }

    pub fn dominates(&self, other: &Vv) -> bool {
        self != other && other.0.iter().all(|(id, n)| self.get(id) >= *n)
    }

    pub fn max(&self, other: &Vv) -> Vv {
        let mut merged = self.clone();
        for (id, n) in &other.0 {
            let slot = merged.0.entry(id.clone()).or_default();
            *slot = (*slot).max(*n);
        }
        merged
    }

    pub fn bumped(mut self, id: &str) -> Vv {
        let slot = self.0.entry(id.to_string()).or_default();
        *slot = slot.saturating_add(1);
        self
    }

    /// What a peer without `bucket.vv2` reads: `phone` is its own counter,
    /// `desk` is everything the others did added up (so a third device's
    /// edit still reads as newer to it).
    pub fn legacy(&self, phone: &str) -> (u64, u64) {
        let desk = self
            .0
            .iter()
            .filter(|(id, _)| id.as_str() != phone)
            .fold(0u64, |sum, (_, n)| sum.saturating_add(*n));
        (desk, self.get(phone))
    }

    /// Reads a legacy `{desk, phone}` pair of `phone`'s, given what we held
    /// for the entry: the phone's counter is its own, and what its `desk` slot
    /// says beyond what we already counted from the others goes to the desk.
    pub fn from_legacy(desk: u64, phone_n: u64, ours: &Vv, ctx: &Ctx) -> Vv {
        let (held, _) = ours.legacy(&ctx.phone);
        let mut map: BTreeMap<String, u64> = ours
            .0
            .iter()
            .filter(|(id, _)| *id != &ctx.phone)
            .map(|(id, n)| (id.clone(), *n))
            .collect();
        if desk >= held {
            let slot = map.entry(ctx.desk.clone()).or_default();
            *slot = slot.saturating_add(desk - held);
        } else {
            map = BTreeMap::from([(ctx.desk.clone(), desk)]);
        }
        map.insert(ctx.phone.clone(), phone_n);
        map.retain(|_, n| *n > 0);
        Vv(map)
    }

    /// The pre-P6 stored form `{desk, phone}` (the keys are not ids), keyed by
    /// the ids of the pair it was stored for. Anything else is left as it is.
    pub fn migrated(&self, ctx: &Ctx) -> Vv {
        let legacy = |k| self.0.get(k).copied().unwrap_or(0);
        let only_legacy = !self.0.is_empty() && self.0.keys().all(|k| k == "desk" || k == "phone");
        if !only_legacy {
            return self.clone();
        }
        Vv::from_legacy(legacy("desk"), legacy("phone"), &Vv::default(), ctx)
    }

    /// A peer's vector is bounded: a few devices, ids of pair-id size.
    pub fn sane(&self) -> bool {
        self.0.len() <= 16 && self.0.keys().all(|id| !id.is_empty() && id.len() <= 64)
    }

    pub fn retain_nonzero(&mut self) {
        self.0.retain(|_, n| *n > 0);
    }

    /// For tests and fixtures: `[("id", n), ..]`.
    #[cfg(any(test, feature = "test-support"))]
    pub fn of(pairs: &[(&str, u64)]) -> Vv {
        Vv(pairs
            .iter()
            .filter(|(_, n)| *n > 0)
            .map(|(id, n)| (id.to_string(), *n))
            .collect())
    }
}

fn is_false(value: &bool) -> bool {
    !value
}

/// A name another system (Windows, SAF) can hold too: bounded, with no
/// `\` or `:`, no control characters, no trailing dot or space; and no bidi
/// override (`invoice<U+202E>fdp.exe` shows as `invoiceexe.pdf`), which
/// Downloads strips too (`sanitize_filename`).
pub fn name_ok(segment: &str) -> bool {
    !segment.is_empty()
        && segment.len() <= MAX_NAME_BYTES
        && !matches!(segment, "." | "..")
        && !segment.ends_with(['.', ' '])
        && !segment.chars().any(|c| {
            c.is_control() || super::file_protocol::is_bidi(c) || matches!(c, '/' | '\\' | ':')
        })
}

/// A path the Bucket holds: valid names, at most [`MAX_BUCKET_DEPTH`] folder
/// levels (a folder `A/B`, a file `A/B/c`).
pub fn bucket_path_ok(path: &str, dir: bool) -> bool {
    let segments = path.split('/').count();
    validate_relpath(path).is_ok()
        && segments <= MAX_BUCKET_DEPTH + usize::from(!dir)
        && path.split('/').all(name_ok)
}

/// The folder `path` is in ("" for the top).
pub fn parent_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(parent, _)| parent)
}

/// Folder levels a path has above it (`a` 0, `A/a` 1).
pub fn levels(path: &str) -> usize {
    path.matches('/').count()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub mtime: i64,
    #[serde(default)]
    pub sha256: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub deleted: bool,
    /// F8c: a folder (`dir: true` on the wire): no size or hash; only that
    /// it exists.
    #[serde(default, skip_serializing_if = "is_false")]
    pub dir: bool,
    /// Wire and disk name `vv2` (`vv` is the legacy `{desk, phone}`); a stored
    /// `vv` still reads (as keys `desk`/`phone`, which `Book::migrate` re-keys).
    #[serde(rename = "vv2", alias = "vv")]
    pub vv: Vv,
}

pub type Manifest = BTreeMap<String, Entry>;

/// A local file's size and mtime (ms), from a scan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stat {
    pub size: u64,
    pub mtime: i64,
    /// A folder.
    pub dir: bool,
}

/// One step of a plan, for the side that made it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Record the other side's entry (a tombstone, or the same content).
    Take { path: String, entry: Entry },
    /// Remove the local file; record `entry` (a tombstone).
    Delete { path: String, entry: Entry },
    /// Fetch the other side's file at `path`.
    Download { path: String, entry: Entry },
    /// A local file that `Delete` would remove has the content to fetch.
    Move {
        from: String,
        to: String,
        entry: Entry,
        tombstone: Entry,
    },
    /// Another local file has the content to fetch.
    Copy {
        from: String,
        to: String,
        entry: Entry,
    },
    /// Ours wins a concurrent change: our entry gets `vv`, so the other
    /// side takes it.
    Bump { path: String, vv: Vv },
    /// The phone's own version moves aside under the conflict name.
    Rename { from: String, to: String },
    /// A conflict to list (the desk's version kept, the phone's copy named).
    Conflict { path: String, copy: String },
}

/// `YYYY-MM-DD` (UTC) of a unix time in seconds; years 1 to 9999 like GLib's
/// `DateTime`, `1970-01-01` outside that. Pure, so the planner needs no GLib.
fn utc_date(secs: i64) -> String {
    // Howard Hinnant's civil-from-days.
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    if (1..=9999).contains(&year) {
        format!("{year:04}-{month:02}-{day:02}")
    } else {
        "1970-01-01".into()
    }
}

/// `<stem> (conflict from <phone> <YYYY-MM-DD>)<.ext>`, beside `path`; the
/// date is `mtime`'s, UTC.
pub fn conflict_name(path: &str, phone: &str, mtime: i64) -> String {
    let (dir, name) = match path.rsplit_once('/') {
        Some((dir, name)) => (format!("{dir}/"), name),
        None => (String::new(), path),
    };
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() && extension.len() <= 16 => {
            (stem, format!(".{extension}"))
        }
        _ => (name, String::new()),
    };
    let date = utc_date(mtime.div_euclid(1000));
    let phone: String = phone
        .chars()
        .filter(|c| !matches!(c, '/' | '\\' | '\0' | ':') && !c.is_control())
        .take(40)
        .collect();
    let suffix = format!(" (conflict from {phone} {date}){extension}");
    // The name stays a valid filename (≤ 255 bytes).
    let mut stem = stem.to_string();
    while stem.len() + suffix.len() > 255 && stem.pop().is_some() {}
    format!("{dir}{stem}{suffix}")
}

/// P3: what `local_side` does with the other side's complete manifest.
pub fn plan(ctx: &Ctx, local: &Manifest, remote: &Manifest, phone_name: &str) -> Vec<Step> {
    let local_side = ctx.side;
    let mut steps = Vec::new();
    for (path, theirs) in remote {
        match local.get(path) {
            None if theirs.deleted => steps.push(Step::Take {
                path: path.clone(),
                entry: theirs.clone(),
            }),
            None => steps.push(Step::Download {
                path: path.clone(),
                entry: theirs.clone(),
            }),
            Some(ours) if ours.vv == theirs.vv => {}
            Some(ours) if theirs.vv.dominates(&ours.vv) => {
                let same = ours.sha256 == theirs.sha256 && ours.deleted == theirs.deleted;
                steps.push(if same || (ours.deleted && theirs.deleted) {
                    Step::Take {
                        path: path.clone(),
                        entry: theirs.clone(),
                    }
                } else if theirs.deleted {
                    Step::Delete {
                        path: path.clone(),
                        entry: theirs.clone(),
                    }
                } else {
                    Step::Download {
                        path: path.clone(),
                        entry: theirs.clone(),
                    }
                });
            }
            Some(ours) if ours.vv.dominates(&theirs.vv) => {}
            Some(ours) => {
                // Concurrent.
                let merged = ours.vv.max(&theirs.vv);
                if (ours.deleted && theirs.deleted)
                    || (!ours.deleted && !theirs.deleted && ours.sha256 == theirs.sha256)
                {
                    steps.push(Step::Take {
                        path: path.clone(),
                        entry: Entry {
                            vv: merged.clone(),
                            ..theirs.clone()
                        },
                    });
                } else if ours.deleted {
                    // Their edit beats our deletion.
                    steps.push(Step::Download {
                        path: path.clone(),
                        entry: Entry {
                            vv: merged.clone(),
                            ..theirs.clone()
                        },
                    });
                } else if theirs.deleted {
                    steps.push(Step::Bump {
                        path: path.clone(),
                        vv: merged.bumped(ctx.me()),
                    });
                } else {
                    // Both edited: the desk's keeps the name, the phone's
                    // is kept under the conflict name. Only the phone acts
                    // (renames its own, takes the desk's under a version
                    // that dominates both); the desk just lists it — had it
                    // bumped its counter, the phone would see the desk's as
                    // newer and drop its own.
                    let phone_mtime = match local_side {
                        Side::Desk => theirs.mtime,
                        Side::Phone => ours.mtime,
                    };
                    let copy = conflict_name(path, phone_name, phone_mtime);
                    let winner = merged.bumped(&ctx.desk);
                    match local_side {
                        Side::Desk => steps.push(Step::Conflict {
                            path: path.clone(),
                            copy,
                        }),
                        Side::Phone => {
                            steps.push(Step::Rename {
                                from: path.clone(),
                                to: copy,
                            });
                            steps.push(Step::Download {
                                path: path.clone(),
                                entry: Entry {
                                    vv: winner,
                                    ..theirs.clone()
                                },
                            });
                        }
                    }
                }
            }
        }
    }
    renames_by_hash(local, steps)
}

/// A download whose content a deleted (or kept) local file already has
/// becomes a move (or a copy): no transfer.
fn renames_by_hash(local: &Manifest, steps: Vec<Step>) -> Vec<Step> {
    let mut deletes: HashMap<String, (String, Entry)> = HashMap::new();
    for step in &steps {
        if let Step::Delete { path, entry } = step {
            if let Some(ours) = local.get(path).filter(|ours| !ours.deleted && !ours.dir) {
                deletes
                    .entry(ours.sha256.clone())
                    .or_insert((path.clone(), entry.clone()));
            }
        }
    }
    let changing: HashSet<&str> = steps
        .iter()
        .filter_map(|step| match step {
            Step::Delete { path, .. }
            | Step::Download { path, .. }
            | Step::Rename { from: path, .. } => Some(path.as_str()),
            _ => None,
        })
        .collect();
    let kept: HashMap<&str, &str> = local
        .iter()
        .filter(|(path, entry)| !entry.deleted && !entry.dir && !changing.contains(path.as_str()))
        .map(|(path, entry)| (entry.sha256.as_str(), path.as_str()))
        .collect();
    let mut moved: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for step in steps {
        match step {
            Step::Download { path, entry } if entry.dir => out.push(Step::Download { path, entry }),
            Step::Download { path, entry } => {
                if let Some((from, tombstone)) = deletes.remove(&entry.sha256) {
                    moved.insert(from.clone());
                    out.push(Step::Move {
                        from,
                        to: path,
                        entry,
                        tombstone,
                    });
                } else if let Some(from) = kept.get(entry.sha256.as_str()) {
                    out.push(Step::Copy {
                        from: from.to_string(),
                        to: path,
                        entry,
                    });
                } else {
                    out.push(Step::Download { path, entry });
                }
            }
            other => out.push(other),
        }
    }
    out.retain(|step| !matches!(step, Step::Delete { path, .. } if moved.contains(path)));
    out
}

/// Folds a scan into the manifest for `side`: new or changed files bump
/// its counter (hashing only what changed), vanished ones become
/// tombstones. Whether anything changed.
pub fn apply_scan(
    ctx: &Ctx,
    manifest: &mut Manifest,
    found: &BTreeMap<String, Stat>,
    hash: &mut dyn FnMut(&str) -> Option<String>,
    now: i64,
) -> bool {
    let me = ctx.me();
    let mut changed = false;
    for (path, stat) in found {
        if stat.dir {
            let fresh = |vv: Vv| Entry {
                size: 0,
                mtime: 0,
                sha256: String::new(),
                deleted: false,
                dir: true,
                vv,
            };
            match manifest.get_mut(path) {
                Some(entry) if entry.dir && !entry.deleted => {}
                Some(entry) => {
                    *entry = fresh(entry.vv.clone().bumped(me));
                    changed = true;
                }
                None => {
                    if manifest.len() < MAX_FILES {
                        manifest.insert(path.clone(), fresh(Vv::default().bumped(me)));
                        changed = true;
                    }
                }
            }
            continue;
        }
        match manifest.get_mut(path) {
            Some(entry)
                if !entry.deleted
                    && !entry.dir
                    && entry.size == stat.size
                    && entry.mtime == stat.mtime => {}
            existing => {
                let Some(sha256) = hash(path) else {
                    continue;
                };
                match existing {
                    Some(entry) if !entry.deleted && !entry.dir && entry.sha256 == sha256 => {
                        // Touched, not changed.
                        entry.size = stat.size;
                        entry.mtime = stat.mtime;
                    }
                    Some(entry) => {
                        *entry = Entry {
                            size: stat.size,
                            mtime: stat.mtime,
                            sha256,
                            deleted: false,
                            dir: false,
                            vv: entry.vv.clone().bumped(me),
                        };
                    }
                    None => {
                        if manifest.len() >= MAX_FILES {
                            continue;
                        }
                        manifest.insert(
                            path.clone(),
                            Entry {
                                size: stat.size,
                                mtime: stat.mtime,
                                sha256,
                                deleted: false,
                                dir: false,
                                vv: Vv::default().bumped(me),
                            },
                        );
                    }
                }
                changed = true;
            }
        }
    }
    for (path, entry) in manifest.iter_mut() {
        if !entry.deleted && !found.contains_key(path) {
            entry.deleted = true;
            entry.size = 0;
            entry.sha256.clear();
            entry.mtime = now;
            entry.vv = entry.vv.clone().bumped(me);
            changed = true;
        }
    }
    let cutoff = now - TOMBSTONE_DAYS * 24 * 3600 * 1000;
    manifest.retain(|_, entry| !entry.deleted || entry.mtime > cutoff);
    changed
}

/// P5, for one path relative to the root.
pub fn ignored(path: &str, include_hidden: bool, patterns: &[String]) -> bool {
    path.split('/').any(|segment| {
        segment == ".git"
            || segment == "node_modules"
            || segment.starts_with(".desklink")
            || segment.ends_with(".tmp")
            || segment.ends_with(".part")
            || segment.ends_with('~')
            || (!include_hidden && segment.starts_with('.'))
            || patterns
                .iter()
                .any(|pattern| match pattern.strip_prefix('*') {
                    Some(suffix) => !suffix.is_empty() && segment.ends_with(suffix),
                    None => segment == pattern,
                })
    })
}
