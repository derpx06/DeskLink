//! Notes meta v1 (`docs/protocol/notes-meta-v1.md`): the per-field
//! last-writer-wins `meta` object of a note, its canonical JSON and `mh`.
//!
//! Neither serde's output nor `Display` is canonical (keys sorted by UTF-8
//! bytes, no whitespace, integers only), so [`canonical`] is our own writer.
//!
//! Sibling edges: none.

use super::*;

/// The whole meta, canonical.
pub(super) const MAX_META_BYTES: usize = 4096;
/// Unknown top-level note keys, canonical, in total.
pub(super) const MAX_EXTRA_BYTES: usize = 256;
const MAX_FIELDS: usize = 32;
const MAX_ATT: usize = NOTE_MAX_ATTACHMENTS;
const MAX_SAFE: i64 = 1 << 53;

// ── Attachment limits (notes_att.json "limits", both apps enforce them) ────
const MIB: i64 = 1 << 20;
pub(crate) const IMAGE_MAX_BYTES: i64 = 10 * MIB;
pub(crate) const VIDEO_MAX_BYTES: i64 = 50 * MIB;
pub(crate) const AUDIO_MAX_BYTES: i64 = 25 * MIB;
pub(crate) const AUDIO_MAX_MS: i64 = 20 * 60 * 1000;
pub(crate) const FILE_MAX_BYTES: i64 = 50 * MIB;
pub(crate) const NOTE_MAX_ATTACHMENTS: usize = 20;
pub(crate) const NOTE_MAX_BYTES: i64 = 300 * MIB;
// ponytail: Phase 3 attachments use it; tests pin it now.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const STORE_CAP_BYTES: i64 = 2048 * MIB;
// UI-only on the wire: the pick limit and the drawing tool's own PNG limit.
pub(crate) const PHOTO_PICK_MAX_BYTES: i64 = 30 * MIB;
#[allow(dead_code)]
pub(crate) const DRAWING_MAX_BYTES: i64 = 6 * MIB;

/// Whether an entry of MIME `m`, size `s` and optional duration `d` is within
/// its kind's limits (exactly at the cap is accepted).
pub(crate) fn within_kind_limits(m: &str, s: i64, d: Option<i64>) -> bool {
    let (cap, ms) = if m.starts_with("image/") {
        (IMAGE_MAX_BYTES, None)
    } else if m.starts_with("video/") {
        (VIDEO_MAX_BYTES, None) // size only: no duration cap
    } else if m.starts_with("audio/") {
        (AUDIO_MAX_BYTES, Some(AUDIO_MAX_MS))
    } else {
        (FILE_MAX_BYTES, None)
    };
    (0..=cap).contains(&s) && ms.is_none_or(|max| d.is_none_or(|d| d <= max))
}

/// Whether attachments of these sizes fit one note.
// ponytail: Phase 3 attachments use it; tests pin it now.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn within_note_limits(sizes: &[i64]) -> bool {
    sizes.len() <= NOTE_MAX_ATTACHMENTS && sizes.iter().sum::<i64>() <= NOTE_MAX_BYTES
}

// ponytail: Phase 3 attachments use it; tests pin it now.
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum StoreVerdict {
    Ok,
    /// At or past 80 % (`(used + new) * 5 >= cap * 4`).
    Warn,
    Refuse,
}

/// What adding `add` bytes to a store holding `used` does.
// ponytail: Phase 3 attachments use it; tests pin it now.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn store_verdict(used: i64, add: i64) -> StoreVerdict {
    store_verdict_in(used, add, STORE_CAP_BYTES)
}

/// [`store_verdict`] for a store of `cap` bytes.
pub(crate) fn store_verdict_in(used: i64, add: i64, cap: i64) -> StoreVerdict {
    let total = used.saturating_add(add);
    if total > cap {
        StoreVerdict::Refuse
    } else if total.saturating_mul(5) >= cap.saturating_mul(4) {
        StoreVerdict::Warn
    } else {
        StoreVerdict::Ok
    }
}

/// The reasons of `attnone`; anything else is ignored.
// ponytail: Phase 3 attachments use it; tests pin it now.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn valid_attnone_reason(reason: &str) -> bool {
    matches!(reason, "gone" | "full" | "toolarge")
}

/// Capability marker: this build reads, merges and sends meta.
pub(super) const CAPABILITY: &str = crate::device_links::packet::PACKET_TYPE_NOTES_META_V1;

/// `meta`: `f` fields `[value, ts]`, `att` manifest (entry objects), `x`
/// unknown. Empty is not stored (a note holds `None`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Meta {
    pub(crate) f: BTreeMap<String, (Value, i64)>,
    pub(crate) att: BTreeMap<String, Value>,
    pub(crate) x: BTreeMap<String, Value>,
}

/// Appends the canonical JSON of `value`; `false` when it has a float or an
/// integer past 2^53 (then `out` is garbage).
fn write_canonical(value: &Value, out: &mut String) -> bool {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => match n.as_i64() {
            Some(i) if (-MAX_SAFE..=MAX_SAFE).contains(&i) => out.push_str(&i.to_string()),
            _ => return false,
        },
        Value::String(s) => {
            out.push('"');
            for c in s.chars() {
                match c {
                    '"' => out.push_str("\\\""),
                    '\\' => out.push_str("\\\\"),
                    '\u{8}' => out.push_str("\\b"),
                    '\t' => out.push_str("\\t"),
                    '\n' => out.push_str("\\n"),
                    '\u{c}' => out.push_str("\\f"),
                    '\r' => out.push_str("\\r"),
                    c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
                    c => out.push(c),
                }
            }
            out.push('"');
        }
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                if !write_canonical(item, out) {
                    return false;
                }
            }
            out.push(']');
        }
        Value::Object(map) => {
            // Rust string order is UTF-8 byte order.
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push('{');
            for (i, key) in keys.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                if !write_canonical(&Value::String(key.clone()), out) {
                    return false;
                }
                out.push(':');
                if !write_canonical(&map[key], out) {
                    return false;
                }
            }
            out.push('}');
        }
    }
    true
}

/// Canonical JSON of `value`, or `None` when it is not canonicalisable.
pub(crate) fn canonical(value: &Value) -> Option<String> {
    let mut out = String::new();
    write_canonical(value, &mut out).then_some(out)
}

fn canon_or_empty(value: &Value) -> String {
    canonical(value).unwrap_or_default()
}

fn token(value: &Value, max: usize) -> bool {
    value.as_str().is_some_and(|s| {
        (1..=max).contains(&s.len())
            && s.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
    })
}

fn int_ms(value: &Value) -> bool {
    value.as_i64().is_some_and(|i| (0..=MAX_SAFE).contains(&i))
}

/// Whether `value` is a good value of field `name` (unknown fields: any
/// canonical value).
fn valid_field(name: &str, value: &Value) -> bool {
    let ok = match name {
        "archived" | "small" | "template" | "locked" => value.is_boolean(),
        "trashed" | "remindDone" => int_ms(value),
        "icon" => value.as_str().is_some_and(|s| s.chars().count() <= 8),
        "cover" => token(value, 32),
        "font" | "width" => token(value, 16),
        // Other keys of a reminder are kept (a later version adds more).
        "remind" => value.as_object().is_some_and(|o| {
            o.get("at").is_some_and(int_ms)
                && o.get("rep").is_none_or(|rep| {
                    rep.as_str().is_some_and(|s| {
                        (1..=16).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase())
                    })
                })
        }),
        _ => true,
    };
    ok && canonical(value).is_some()
}

fn valid_att(hash: &str, entry: &Value) -> bool {
    let Some(o) = entry.as_object() else {
        return false;
    };
    let text = |key: &str, max: usize, min: usize| {
        o.get(key)
            .and_then(Value::as_str)
            .is_some_and(|s| (min..=max).contains(&s.chars().count()))
    };
    valid_hash(hash)
        && text("n", 80, 1)
        && text("m", 100, 0)
        && o.get("s").and_then(Value::as_i64).is_some_and(|s| {
            within_kind_limits(
                o.get("m").and_then(Value::as_str).unwrap_or_default(),
                s,
                o.get("d").and_then(Value::as_i64),
            )
        })
        && o.get("d").is_none_or(int_ms)
        && o.get("w")
            .is_none_or(|w| w.as_str().is_some_and(|w| w.chars().count() <= 64))
        && canonical(entry).is_some()
}

pub(crate) fn valid_hash(hash: &str) -> bool {
    hash.len() == 64
        && hash
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn valid_name(name: &str) -> bool {
    (1..=32).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// An object's entries by key, whatever order the JSON map keeps.
fn sorted(value: Option<&Value>) -> BTreeMap<&String, &Value> {
    value
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .collect()
}

impl Meta {
    pub(crate) fn is_empty(&self) -> bool {
        self.f.is_empty() && self.att.is_empty() && self.x.is_empty()
    }

    /// The wire object (`{"v":1,...}`, empty parts omitted).
    pub(crate) fn to_value(&self) -> Value {
        let mut o = serde_json::Map::new();
        o.insert("v".into(), json!(1));
        if !self.f.is_empty() {
            let f = self
                .f
                .iter()
                .map(|(k, (v, ts))| (k.clone(), json!([v, ts])))
                .collect();
            o.insert("f".into(), Value::Object(f));
        }
        if !self.att.is_empty() {
            o.insert(
                "att".into(),
                Value::Object(self.att.clone().into_iter().collect()),
            );
        }
        if !self.x.is_empty() {
            o.insert(
                "x".into(),
                Value::Object(self.x.clone().into_iter().collect()),
            );
        }
        Value::Object(o)
    }

    pub(crate) fn canonical(&self) -> String {
        canon_or_empty(&self.to_value())
    }

    /// `mh`: the first 8 bytes of SHA-256 of the canonical meta, 16 lowercase
    /// hex. `None` for an empty meta.
    pub(crate) fn mh(&self) -> Option<String> {
        (!self.is_empty()).then(|| {
            openssl::sha::sha256(self.canonical().as_bytes())[..8]
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect()
        })
    }

    /// Reads a received meta leniently (section 3): `v` must be 1, unknown
    /// top-level keys go, bad fields and attachments are dropped one by one,
    /// over 4096 bytes canonical is ignored whole. Empty comes back `None`.
    pub(crate) fn parse(value: &Value) -> Option<Meta> {
        let o = value.as_object()?;
        if o.get("v")?.as_i64() != Some(1) {
            return None;
        }
        let mut meta = Meta::default();
        for (name, entry) in sorted(o.get("f")) {
            // ponytail: past 32 fields the smallest names stay.
            if meta.f.len() >= MAX_FIELDS {
                break;
            }
            let Some([v, ts]) = entry.as_array().map(Vec::as_slice) else {
                continue;
            };
            let Some(ts) = ts.as_i64().filter(|t| (0..=MAX_SAFE).contains(t)) else {
                continue;
            };
            if valid_name(name) && valid_field(name, v) {
                meta.f.insert(name.clone(), (v.clone(), ts));
            }
        }
        for (hash, entry) in sorted(o.get("att")) {
            // Over the note's combined size the later hashes go (sorted, so
            // both sides drop the same ones).
            let size = entry.get("s").and_then(Value::as_i64).unwrap_or(0);
            if meta.att.len() < MAX_ATT && valid_att(hash, entry) && {
                let total: i64 = meta.att.values().filter_map(|e| e["s"].as_i64()).sum();
                total + size <= NOTE_MAX_BYTES
            } {
                meta.att.insert(hash.clone(), entry.clone());
            }
        }
        for (key, v) in sorted(o.get("x")) {
            if canonical(v).is_some() {
                meta.x.insert(key.clone(), v.clone());
            }
        }
        (meta.canonical().len() <= MAX_META_BYTES).then_some(meta)
    }

    /// `merge(self, other)`: commutative, idempotent (section 3).
    pub(crate) fn merge(&self, other: &Meta) -> Meta {
        let mut m = Meta::default();
        for name in self.f.keys().chain(other.f.keys()) {
            let pick = match (self.f.get(name), other.f.get(name)) {
                (Some(a), Some(b)) => match a.1.cmp(&b.1) {
                    std::cmp::Ordering::Greater => a,
                    std::cmp::Ordering::Less => b,
                    std::cmp::Ordering::Equal if canon_or_empty(&a.0) >= canon_or_empty(&b.0) => a,
                    std::cmp::Ordering::Equal => b,
                },
                (Some(a), None) | (None, Some(a)) => a,
                (None, None) => continue,
            };
            m.f.insert(name.clone(), pick.clone());
        }
        let larger = |a: &BTreeMap<String, Value>, b: &BTreeMap<String, Value>| {
            let mut out = BTreeMap::new();
            for key in a.keys().chain(b.keys()) {
                let pick = match (a.get(key), b.get(key)) {
                    (Some(x), Some(y)) if canon_or_empty(x) >= canon_or_empty(y) => x,
                    (Some(_), Some(y)) => y,
                    (Some(x), None) | (None, Some(x)) => x,
                    (None, None) => continue,
                };
                out.insert(key.clone(), pick.clone());
            }
            out
        };
        m.att = larger(&self.att, &other.att);
        m.att = std::mem::take(&mut m.att)
            .into_iter()
            .take(MAX_ATT)
            .collect();
        m.x = larger(&self.x, &other.x);
        if m.canonical().len() <= MAX_META_BYTES {
            return m;
        }
        let (ca, cb) = (self.canonical(), other.canonical());
        match (ca.len() <= MAX_META_BYTES, cb.len() <= MAX_META_BYTES) {
            (true, false) => self.clone(),
            (false, true) => other.clone(),
            _ if ca >= cb => self.clone(),
            _ => other.clone(),
        }
    }

    /// Writes field `name`; its `ts` is `max(now, previous + 1)`.
    // ponytail: for the editors (D1); only tests call it in Phase 0.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn set(&mut self, name: &str, value: Value, now: i64) {
        let ts = self.f.get(name).map_or(now, |(_, p)| now.max(p + 1));
        self.f.insert(name.to_string(), (value, ts));
    }
}

impl Serialize for Meta {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.to_value().serialize(s)
    }
}

/// `merge` over optional metas (`None` = nothing).
pub(super) fn merge_opt(a: &Option<Meta>, b: &Option<Meta>) -> Option<Meta> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.merge(b)),
        (Some(x), None) | (None, Some(x)) => Some(x.clone()),
        (None, None) => None,
    }
}

/// `mh` of an optional meta.
pub(super) fn mh_of(meta: &Option<Meta>) -> Option<String> {
    meta.as_ref().and_then(Meta::mh)
}

/// A well-formed `mh`: 16 lowercase hex.
pub(super) fn valid_mh(mh: &str) -> bool {
    mh.len() == 16
        && mh
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Size of the unknown top-level note keys (verbatim, floats allowed: spec
/// open point 5), measured against [`MAX_EXTRA_BYTES`].
pub(super) fn extra_size(extra: &BTreeMap<String, Value>) -> usize {
    serde_json::to_string(extra).map_or(usize::MAX, |s| s.len())
}

/// `extra` union, the incoming key wins; ours alone when the union is too big.
pub(super) fn merge_extra(
    ours: &BTreeMap<String, Value>,
    theirs: &BTreeMap<String, Value>,
) -> BTreeMap<String, Value> {
    let mut union = ours.clone();
    union.extend(theirs.iter().map(|(k, v)| (k.clone(), v.clone())));
    if extra_size(&union) <= MAX_EXTRA_BYTES {
        union
    } else {
        ours.clone()
    }
}

/// `deserialize_with` for `Note.meta`: lenient, never fails the note.
pub(super) fn lenient<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Meta>, D::Error> {
    let value = Value::deserialize(d)?;
    Ok(Meta::parse(&value).filter(|m| !m.is_empty()))
}
