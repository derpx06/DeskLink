//! The attachment blob store (`docs/protocol/notes-att-v1.md` section 4):
//! `<dir>/<sha256>.blob`, AES-256-GCM in 1 MiB chunks, laid out exactly like
//! the phone's (`DLAB` header, per-chunk nonce and AAD, the last chunk binding
//! the size and the content hash), under the same key the sealed notes file
//! uses (`vault`), so attachments are never less protected than the notes
//! that name them. Plaintext exists only in memory, in a temp file the caller
//! asks for (`export`), or in the transfer store's partial file.
//!
//! A blob is stored only once its SHA-256 equals its name and, when a size
//! is known, its size equals it. Tampering is found by the chunk tags.
//!
//! Sibling edges: none (the quota and limits are `meta`'s).

use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use openssl::hash::{Hasher, MessageDigest};
use openssl::symm::{decrypt_aead, encrypt_aead, Cipher};

pub(crate) const CHUNK: usize = 1 << 20;
const TAG: usize = 16;
const HEADER: usize = 33;
const MAGIC: &[u8; 4] = b"DLAB";

/// Why a blob was refused; the codes of notes-att-v1 section 6.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AttError {
    TooLarge,
    Full,
    Mismatch,
    Unreadable,
    Gone,
}

impl From<std::io::Error> for AttError {
    fn from(_: std::io::Error) -> Self {
        AttError::Unreadable
    }
}

pub(crate) struct BlobStore {
    dir: PathBuf,
    key: [u8; 32],
}

fn chunks(size: u64) -> u64 {
    size.div_ceil(CHUNK as u64)
}

fn blob_length(size: u64) -> u64 {
    HEADER as u64 + size + TAG as u64 * chunks(size)
}

fn nonce(prefix: &[u8; 8], index: u32) -> [u8; 12] {
    let mut nonce = [0u8; 12];
    nonce[..8].copy_from_slice(prefix);
    nonce[8..].copy_from_slice(&index.to_be_bytes());
    nonce
}

fn mid_aad(index: u32) -> Vec<u8> {
    let mut aad = index.to_be_bytes().to_vec();
    aad.push(0);
    aad
}

fn last_aad(index: u32, size: u64, sha: &[u8]) -> Vec<u8> {
    let mut aad = index.to_be_bytes().to_vec();
    aad.push(1);
    aad.extend_from_slice(&size.to_be_bytes());
    aad.extend_from_slice(sha);
    aad
}

fn header(size: u64, prefix: &[u8; 8]) -> [u8; HEADER] {
    let mut header = [0u8; HEADER];
    header[..4].copy_from_slice(MAGIC);
    header[4] = 1;
    header[5..13].copy_from_slice(&size.to_be_bytes());
    header[13..21].copy_from_slice(prefix);
    header
}

/// Reads up to `buffer.len()` bytes; fewer only at the end of `input`.
fn fill(input: &mut dyn Read, buffer: &mut [u8]) -> std::io::Result<usize> {
    let mut filled = 0;
    while filled < buffer.len() {
        match input.read(&mut buffer[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(filled)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    (text.len() == 64 && text.is_ascii())
        .then(|| {
            (0..32)
                .filter_map(|i| u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).ok())
                .collect::<Vec<u8>>()
        })
        .filter(|bytes| bytes.len() == 32)
}

impl BlobStore {
    /// The store in `dir` (made, 0700). Leftovers of interrupted writes go.
    pub(crate) fn open(dir: PathBuf, key: [u8; 32]) -> Self {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
        let store = Self { dir, key };
        store.clear_temp();
        store
    }

    pub(crate) fn dir(&self) -> &Path {
        &self.dir
    }

    fn path(&self, hash: &str) -> PathBuf {
        self.dir.join(format!("{hash}.blob"))
    }

    fn clear_temp(&self) {
        for entry in std::fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            if entry.file_name().to_string_lossy().ends_with(".tmp") {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }

    fn read_header(file: &mut std::fs::File) -> Option<(u64, [u8; 8])> {
        let mut bytes = [0u8; HEADER];
        file.seek(SeekFrom::Start(0)).ok()?;
        file.read_exact(&mut bytes).ok()?;
        if &bytes[..4] != MAGIC || bytes[4] != 1 {
            return None;
        }
        let size = u64::from_be_bytes(bytes[5..13].try_into().ok()?);
        Some((size, bytes[13..21].try_into().ok()?))
    }

    /// The plaintext size, from the header and the file's own length; `None`
    /// when absent or not a whole blob (nothing is decrypted).
    pub(crate) fn size(&self, hash: &str) -> Option<u64> {
        if !super::meta::valid_hash(hash) {
            return None;
        }
        let mut file = std::fs::File::open(self.path(hash)).ok()?;
        let (size, _) = Self::read_header(&mut file)?;
        (file.metadata().ok()?.len() == blob_length(size)).then_some(size)
    }

    pub(crate) fn has(&self, hash: &str) -> bool {
        self.size(hash).is_some()
    }

    /// Hashes of every whole blob.
    pub(crate) fn list(&self) -> Vec<String> {
        let mut hashes: Vec<String> = std::fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                let hash = name.strip_suffix(".blob")?;
                self.has(hash).then(|| hash.to_string())
            })
            .collect();
        hashes.sort();
        hashes
    }

    /// The sum of the plaintext sizes (what the 2 GiB quota counts).
    pub(crate) fn used(&self) -> u64 {
        self.list().iter().filter_map(|h| self.size(h)).sum()
    }

    pub(crate) fn delete(&self, hash: &str) -> bool {
        super::meta::valid_hash(hash) && std::fs::remove_file(self.path(hash)).is_ok()
    }

    /// Streams `input` into a new blob and returns its SHA-256. `TooLarge`
    /// over `max` bytes (never truncated), `Mismatch` when `expect` (hash,
    /// size) differs, `Full` when the store would pass `cap`. Nothing is left
    /// behind on a failure.
    pub(crate) fn put(
        &self,
        input: &mut dyn Read,
        max: u64,
        expect: Option<(&str, u64)>,
        cap: u64,
    ) -> Result<String, AttError> {
        let temp = self
            .dir
            .join(format!("{}.tmp", uuid::Uuid::new_v4().simple()));
        let result = self.put_into(&temp, input, max, expect, cap);
        if result.is_err() {
            let _ = std::fs::remove_file(&temp);
        }
        result
    }

    fn put_into(
        &self,
        temp: &Path,
        input: &mut dyn Read,
        max: u64,
        expect: Option<(&str, u64)>,
        cap: u64,
    ) -> Result<String, AttError> {
        use std::os::unix::fs::OpenOptionsExt;
        if let Some((_, size)) = expect {
            if size > max {
                return Err(AttError::TooLarge);
            }
            if self.used().saturating_add(size) > cap {
                return Err(AttError::Full);
            }
        }
        let mut prefix = [0u8; 8];
        openssl::rand::rand_bytes(&mut prefix).map_err(|_| AttError::Unreadable)?;
        let mut file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(temp)?;
        file.write_all(&header(0, &prefix))?;
        let mut hasher = Hasher::new(MessageDigest::sha256()).map_err(|_| AttError::Unreadable)?;
        let mut total = 0u64;
        let mut current = vec![0u8; CHUNK];
        let mut current_len = fill(input, &mut current)?;
        let mut next = vec![0u8; CHUNK];
        let mut index = 0u32;
        loop {
            // One chunk of look-ahead: the last chunk's AAD needs to know it is last.
            let next_len = if current_len == CHUNK {
                fill(input, &mut next)?
            } else {
                0
            };
            let last = next_len == 0;
            total += current_len as u64;
            if total > max {
                return Err(AttError::TooLarge);
            }
            if expect.is_some_and(|(_, size)| total > size) {
                return Err(AttError::Mismatch);
            }
            hasher
                .update(&current[..current_len])
                .map_err(|_| AttError::Unreadable)?;
            if current_len > 0 {
                let aad = if last {
                    let sha = hasher.clone().finish().map_err(|_| AttError::Unreadable)?;
                    last_aad(index, total, &sha)
                } else {
                    mid_aad(index)
                };
                let mut tag = [0u8; TAG];
                let sealed = encrypt_aead(
                    Cipher::aes_256_gcm(),
                    &self.key,
                    Some(&nonce(&prefix, index)),
                    &aad,
                    &current[..current_len],
                    &mut tag,
                )
                .map_err(|_| AttError::Unreadable)?;
                file.write_all(&sealed)?;
                file.write_all(&tag)?;
            }
            if last {
                break;
            }
            std::mem::swap(&mut current, &mut next);
            current_len = next_len;
            index += 1;
        }
        file.seek(SeekFrom::Start(0))?;
        file.write_all(&header(total, &prefix))?;
        file.sync_all()?;
        let digest = hasher.finish().map_err(|_| AttError::Unreadable)?;
        let hash = hex(&digest);
        if let Some((expected, size)) = expect {
            if !expected.eq_ignore_ascii_case(&hash) || size != total {
                return Err(AttError::Mismatch);
            }
        }
        if file.metadata()?.len() != blob_length(total) {
            return Err(AttError::Unreadable);
        }
        drop(file);
        if self.has(&hash) {
            let _ = std::fs::remove_file(temp);
            return Ok(hash);
        }
        if self.used().saturating_add(total) > cap {
            return Err(AttError::Full);
        }
        std::fs::rename(temp, self.path(&hash))?;
        Ok(hash)
    }

    /// Opens `hash`: its file, size and nonce prefix (`Gone`, `Unreadable`).
    fn open_blob(&self, hash: &str) -> Result<(std::fs::File, u64, [u8; 8], Vec<u8>), AttError> {
        let sha = unhex(hash).ok_or(AttError::Gone)?;
        let mut file = std::fs::File::open(self.path(hash)).map_err(|_| AttError::Gone)?;
        let (size, prefix) = Self::read_header(&mut file).ok_or(AttError::Unreadable)?;
        if file.metadata()?.len() != blob_length(size) {
            return Err(AttError::Unreadable);
        }
        Ok((file, size, prefix, sha))
    }

    /// Chunk `index` decrypted, its tag checked.
    fn chunk(
        &self,
        file: &mut std::fs::File,
        (size, prefix, sha): (u64, &[u8; 8], &[u8]),
        index: u64,
    ) -> Result<Vec<u8>, AttError> {
        let total = chunks(size);
        let plain_len = if index == total - 1 {
            (size - index * CHUNK as u64) as usize
        } else {
            CHUNK
        };
        let mut sealed = vec![0u8; plain_len + TAG];
        file.seek(SeekFrom::Start(
            HEADER as u64 + index * (CHUNK + TAG) as u64,
        ))?;
        file.read_exact(&mut sealed)?;
        let (body, tag) = sealed.split_at(plain_len);
        let aad = if index == total - 1 {
            last_aad(index as u32, size, sha)
        } else {
            mid_aad(index as u32)
        };
        decrypt_aead(
            Cipher::aes_256_gcm(),
            &self.key,
            Some(&nonce(prefix, index as u32)),
            &aad,
            body,
            tag,
        )
        .map_err(|_| AttError::Unreadable)
    }

    /// Decrypts the content from `offset` into `out`, a chunk at a time and
    /// every tag checked. `Unreadable` when damaged (a tampered chunk), `Gone`
    /// when absent.
    pub(crate) fn read_to(
        &self,
        hash: &str,
        offset: u64,
        out: &mut dyn Write,
    ) -> Result<(), AttError> {
        let (mut file, size, prefix, sha) = self.open_blob(hash)?;
        let first = offset.min(size) / CHUNK as u64;
        let mut skip = (offset.min(size) - first * CHUNK as u64) as usize;
        for index in first..chunks(size) {
            let plain = self.chunk(&mut file, (size, &prefix, &sha), index)?;
            out.write_all(&plain[skip..])?;
            skip = 0;
        }
        Ok(())
    }

    /// The first bytes (at most one chunk, 1 MiB) of the content: enough to
    /// read a picture's size from its header.
    pub(crate) fn read_prefix(&self, hash: &str, max: usize) -> Option<Vec<u8>> {
        let (mut file, size, prefix, sha) = self.open_blob(hash).ok()?;
        if size == 0 {
            return Some(Vec::new());
        }
        let mut first = self.chunk(&mut file, (size, &prefix, &sha), 0).ok()?;
        first.truncate(max);
        Some(first)
    }

    /// The whole content when it is at most `max` bytes (a picture to draw).
    pub(crate) fn read_all(&self, hash: &str, max: u64) -> Option<Vec<u8>> {
        (self.size(hash)? <= max).then_some(())?;
        let mut bytes = Vec::new();
        self.read_to(hash, 0, &mut bytes).ok()?;
        Some(bytes)
    }

    /// Writes the content to a new private file `dest` (a send's source, an
    /// export): removed again if it cannot be written whole.
    pub(crate) fn export(&self, hash: &str, dest: &Path) -> Result<(), AttError> {
        use std::os::unix::fs::OpenOptionsExt;
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(dest)?;
        let result = self
            .read_to(hash, 0, &mut file)
            .and_then(|()| file.sync_all().map_err(AttError::from));
        if result.is_err() {
            let _ = std::fs::remove_file(dest);
        }
        result
    }

    /// Whether the blob is whole and every chunk passes its tag.
    #[cfg(test)]
    pub(crate) fn verify(&self, hash: &str) -> bool {
        self.read_to(hash, 0, &mut std::io::sink()).is_ok()
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// A scratch directory, removed when dropped.
    pub(in crate::device_links::notes) struct Scratch(PathBuf);

    impl Scratch {
        pub(in crate::device_links::notes) fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("desklink-att-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        pub(in crate::device_links::notes) fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn store() -> (BlobStore, Scratch) {
        let dir = Scratch::new();
        (BlobStore::open(dir.path().join("att"), [7u8; 32]), dir)
    }

    fn sha(bytes: &[u8]) -> String {
        hex(&openssl::sha::sha256(bytes))
    }

    fn sample(len: usize) -> Vec<u8> {
        (0..len).map(|i| (i * 31 % 251) as u8).collect()
    }

    #[test]
    fn a_blob_round_trips_at_chunk_edges() {
        let (store, _dir) = store();
        for len in [0, 1, CHUNK - 1, CHUNK, CHUNK + 1, 2 * CHUNK + 17] {
            let bytes = sample(len);
            let hash = store
                .put(&mut &bytes[..], u64::MAX, None, u64::MAX)
                .unwrap();
            assert_eq!(hash, sha(&bytes), "{len}");
            assert_eq!(store.size(&hash), Some(len as u64), "{len}");
            let mut out = Vec::new();
            store.read_to(&hash, 0, &mut out).unwrap();
            assert_eq!(out, bytes, "{len}");
            assert!(store.verify(&hash));
        }
    }

    #[test]
    fn the_layout_is_the_specs() {
        let (store, _dir) = store();
        let bytes = sample(CHUNK + 5);
        let hash = store
            .put(&mut &bytes[..], u64::MAX, None, u64::MAX)
            .unwrap();
        let raw = std::fs::read(store.path(&hash)).unwrap();
        assert_eq!(&raw[..5], b"DLAB\x01");
        assert_eq!(
            u64::from_be_bytes(raw[5..13].try_into().unwrap()),
            bytes.len() as u64
        );
        assert_eq!(&raw[21..33], &[0u8; 12]);
        // 33 + size + 16 per chunk (two chunks).
        assert_eq!(raw.len(), 33 + bytes.len() + 32);
        // The blob is not the plaintext.
        assert!(!raw.windows(64).any(|w| w == &bytes[..64]));
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(store.path(&hash))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o077, 0, "private");
    }

    #[test]
    fn a_read_can_start_inside_a_chunk() {
        let (store, _dir) = store();
        let bytes = sample(2 * CHUNK + 100);
        let hash = store
            .put(&mut &bytes[..], u64::MAX, None, u64::MAX)
            .unwrap();
        for offset in [
            0u64,
            5,
            CHUNK as u64,
            CHUNK as u64 + 9,
            2 * CHUNK as u64 + 100,
        ] {
            let mut out = Vec::new();
            store.read_to(&hash, offset, &mut out).unwrap();
            assert_eq!(out, bytes[offset as usize..], "{offset}");
        }
    }

    #[test]
    fn tampering_is_found_in_any_chunk_and_in_the_binding() {
        let (store, _dir) = store();
        let bytes = sample(CHUNK + 10);
        let hash = store
            .put(&mut &bytes[..], u64::MAX, None, u64::MAX)
            .unwrap();
        let path = store.path(&hash);
        let good = std::fs::read(&path).unwrap();
        for at in [40, HEADER + CHUNK + TAG + 3] {
            let mut bad = good.clone();
            bad[at] ^= 1;
            std::fs::write(&path, &bad).unwrap();
            assert!(!store.verify(&hash), "flip at {at}");
        }
        // A blob renamed to another name does not open: the last chunk binds the hash.
        std::fs::write(&path, &good).unwrap();
        let other = "1".repeat(64);
        std::fs::copy(&path, store.path(&other)).unwrap();
        assert!(!store.verify(&other));
        // A cut file is not a whole blob.
        std::fs::write(&path, &good[..good.len() - 1]).unwrap();
        assert_eq!(store.size(&hash), None);
        assert_eq!(
            store.read_to(&hash, 0, &mut Vec::new()),
            Err(AttError::Unreadable)
        );
    }

    #[test]
    fn expectations_limits_and_the_quota_are_enforced() {
        let (store, _dir) = store();
        let bytes = sample(100);
        let hash = sha(&bytes);
        assert_eq!(
            store.put(
                &mut &bytes[..],
                u64::MAX,
                Some((&"0".repeat(64), 100)),
                u64::MAX
            ),
            Err(AttError::Mismatch)
        );
        assert_eq!(
            store.put(&mut &bytes[..], u64::MAX, Some((&hash, 99)), u64::MAX),
            Err(AttError::Mismatch)
        );
        assert_eq!(
            store.put(&mut &bytes[..], 99, None, u64::MAX),
            Err(AttError::TooLarge)
        );
        assert_eq!(
            store.put(&mut &bytes[..], u64::MAX, None, 99),
            Err(AttError::Full)
        );
        assert!(store.list().is_empty(), "failures leave nothing");
        assert_eq!(
            std::fs::read_dir(store.dir()).unwrap().count(),
            0,
            "and no temp file"
        );
        assert_eq!(
            store.put(&mut &bytes[..], u64::MAX, Some((&hash, 100)), 100),
            Ok(hash.clone())
        );
        assert_eq!(store.used(), 100);
        // The same content again is held already: not counted twice.
        assert_eq!(
            store.put(&mut &bytes[..], u64::MAX, None, 100),
            Ok(hash.clone())
        );
        assert_eq!(store.used(), 100);
        assert!(store.delete(&hash));
        assert_eq!(store.used(), 0);
    }

    #[test]
    fn a_prefix_is_the_first_bytes() {
        let (store, _dir) = store();
        let bytes = sample(CHUNK + 50);
        let hash = store
            .put(&mut &bytes[..], u64::MAX, None, u64::MAX)
            .unwrap();
        assert_eq!(store.read_prefix(&hash, 10), Some(bytes[..10].to_vec()));
        assert_eq!(
            store.read_prefix(&hash, usize::MAX).map(|p| p.len()),
            Some(CHUNK)
        );
        assert_eq!(store.read_prefix(&"3".repeat(64), 10), None);
    }

    #[test]
    fn export_writes_a_private_copy_and_read_all_is_bounded() {
        let (store, dir) = store();
        let bytes = sample(300);
        let hash = store
            .put(&mut &bytes[..], u64::MAX, None, u64::MAX)
            .unwrap();
        let out = dir.path().join("out");
        store.export(&hash, &out).unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), bytes);
        assert_eq!(store.read_all(&hash, 299), None);
        assert_eq!(store.read_all(&hash, 300), Some(bytes));
        assert_eq!(
            store.export(&hash, &out),
            Err(AttError::Unreadable),
            "no overwrite"
        );
        assert_eq!(
            store.export(&"2".repeat(64), &dir.path().join("none")),
            Err(AttError::Gone)
        );
        assert!(!dir.path().join("none").exists());
    }
}
