//! Attachments, the part that needs no storage or transfer: how a body
//! references one (`![name](desklink-attachment:<sha256>)`), the removal field
//! (`rm_` + 29 hex), and whether an entry is live (`docs/protocol/notes-att-v1.md`
//! sections 2 and 3, pinned by `notes_att.json` "refs" and "tombstone").
//!
//! Not here yet (see the Phase 3 notes in the branch report): the blob store,
//! the `attneed`/`attack`/`attnone` ops, the `notes-att` file offer and the
//! UI. The capability `desklink.notes.att.v1` is therefore NOT advertised.
//!
//! Sibling edges: `meta` (the manifest and its limits).

use super::meta::{valid_hash, Meta};

/// A body line that is exactly one attachment reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AttRef {
    /// An image block (`![..](..)`) as opposed to a file chip (`[..](..)`).
    pub(crate) image: bool,
    /// The display text, unescaped.
    pub(crate) name: String,
    pub(crate) hash: String,
}

const SCHEME: &str = "desklink-attachment:";

/// The reference `line` is, or `None` (a near miss stays an ordinary line).
pub(crate) fn parse_ref(line: &str) -> Option<AttRef> {
    let (image, rest) = match line.strip_prefix('!') {
        Some(rest) => (true, rest),
        None => (false, line),
    };
    let rest = rest.strip_prefix('[')?;
    // The name ends at the first `]` that is not escaped.
    let mut name = String::new();
    let mut chars = rest.char_indices();
    let close = loop {
        let (at, c) = chars.next()?;
        match c {
            '\\' => name.push(chars.next()?.1),
            ']' => break at,
            c => name.push(c),
        }
    };
    let target = rest[close + 1..].strip_prefix('(')?.strip_suffix(')')?;
    let hash = target.strip_prefix(SCHEME)?;
    valid_hash(hash).then(|| AttRef {
        image,
        name,
        hash: hash.to_string(),
    })
}

/// The line for an attachment: `\`, `[` and `]` escaped, newlines spaces.
pub(crate) fn format_ref(reference: &AttRef) -> String {
    let mut name = String::new();
    for c in reference.name.chars() {
        match c {
            '\\' | '[' | ']' => {
                name.push('\\');
                name.push(c);
            }
            '\n' | '\r' => name.push(' '),
            c => name.push(c),
        }
    }
    format!(
        "{}[{name}]({SCHEME}{})",
        if reference.image { "!" } else { "" },
        reference.hash
    )
}

/// `rm_` + the first 29 hex of the hash (a field name is at most 32).
pub(crate) fn removal_field(hash: &str) -> String {
    format!("rm_{}", &hash[..29.min(hash.len())])
}

/// Whether the manifest entry `hash` of `meta` is live: it exists and its
/// removal field is absent or 0.
pub(crate) fn is_live(meta: &Meta, hash: &str) -> bool {
    meta.att.contains_key(hash)
        && meta
            .f
            .get(&removal_field(hash))
            .and_then(|(v, _)| v.as_i64())
            .is_none_or(|v| v == 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn fixture() -> Value {
        serde_json::from_str(include_str!("../../../testdata/notes_att.json")).unwrap()
    }

    #[test]
    fn references_parse_and_format_as_the_fixture_says() {
        for case in fixture()["refs"].as_array().unwrap() {
            let line = case["line"].as_str().unwrap();
            let parsed = parse_ref(line);
            match case["parse"].as_object() {
                None => assert_eq!(parsed, None, "{}", case["name"]),
                Some(want) => {
                    let got = parsed.unwrap_or_else(|| panic!("{}", case["name"]));
                    assert_eq!(got.image, want["image"].as_bool().unwrap());
                    assert_eq!(got.name, want["name"].as_str().unwrap());
                    assert_eq!(got.hash, want["hash"].as_str().unwrap());
                    assert_eq!(format_ref(&got), line, "{}: lossless", case["name"]);
                }
            }
        }
    }

    #[test]
    fn removal_follows_the_tombstone_cases() {
        let f = fixture();
        assert_eq!(f["tombstone"]["fieldPrefix"], "rm_");
        for case in f["tombstone"]["cases"].as_array().unwrap() {
            let hash = case["hash"].as_str().unwrap();
            let meta = serde_json::json!({
                "v": 1,
                "f": case["f"],
                "att": {hash: {"m": "image/png", "n": "a.png", "s": 1}}
            });
            let meta = Meta::parse(&meta).unwrap();
            for name in case["f"].as_object().unwrap().keys() {
                assert_eq!(*name, removal_field(hash));
            }
            assert_eq!(
                is_live(&meta, hash),
                case["live"].as_bool().unwrap(),
                "{}",
                case["name"]
            );
        }
        assert!(
            !is_live(&Meta::default(), &"a".repeat(64)),
            "no entry is not live"
        );
    }
}
