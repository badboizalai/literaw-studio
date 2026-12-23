//! `fast_hash`: cheap, platform-independent file identity (SPEC-P01 REQ-P01-16).

use std::fmt::Write as _;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use crate::source::prepare_open_path;

/// Head/tail window size.
const WINDOW: usize = 64 * 1024;

/// `blake3(first 64 KiB || last 64 KiB || len u64 LE)` -> `"b3:<32 lowercase hex>"`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FastHash(pub String);

/// Hash of an in-memory file.
#[must_use]
pub fn fast_hash(bytes: &[u8]) -> FastHash {
    let window = bytes.len().min(WINDOW);
    digest(
        &bytes[..window],
        &bytes[bytes.len() - window..],
        bytes.len() as u64,
    )
}

/// [`fast_hash`] of a file on disk, reading only its head and tail.
///
/// # Errors
/// Any I/O error from opening, seeking or reading `path`.
pub fn fast_hash_file(path: &Path) -> io::Result<FastHash> {
    let mut file = File::open(prepare_open_path(path))?;
    let len = file.metadata()?.len();
    let window = usize::try_from(len).map_or(WINDOW, |n| n.min(WINDOW));
    let mut head = vec![0; window];
    let mut tail = vec![0; window];
    file.read_exact(&mut head)?;
    file.seek(SeekFrom::Start(len - window as u64))?;
    file.read_exact(&mut tail)?;
    Ok(digest(&head, &tail, len))
}

fn digest(head: &[u8], tail: &[u8], len: u64) -> FastHash {
    let mut hasher = blake3::Hasher::new();
    hasher.update(head);
    hasher.update(tail);
    hasher.update(&len.to_le_bytes());

    let mut out = String::from("b3:");
    for byte in &hasher.finalize().as_bytes()[..16] {
        let _ = write!(out, "{byte:02x}");
    }
    FastHash(out)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use proptest::prelude::*;

    use super::*;

    fn pattern(len: usize) -> Vec<u8> {
        (0..=250u8).cycle().take(len).collect()
    }

    // TC-UNIT-RAW-008: the exact definition, on files shorter and longer than the windows.
    #[test]
    fn matches_the_spec_definition() {
        for len in [0, 1, WINDOW - 1, WINDOW, WINDOW + 1, 3 * WINDOW] {
            let data = pattern(len);
            let n = len.min(WINDOW);
            let mut input = data[..n].to_vec();
            input.extend_from_slice(&data[len - n..]);
            input.extend_from_slice(&(len as u64).to_le_bytes());
            let want = format!("b3:{}", &blake3::hash(&input).to_hex()[..32]);
            assert_eq!(fast_hash(&data).0, want, "len {len}");
        }
    }

    // TC-UNIT-RAW-008: same value from disk, whatever the name or directory.
    #[test]
    fn file_hash_equals_memory_hash_after_rename_and_move() {
        let dir = tempfile::tempdir().unwrap();
        for len in [0, 100, WINDOW + 1, 3 * WINDOW] {
            let data = pattern(len);
            let first = dir.path().join("a.dng");
            std::fs::write(&first, &data).unwrap();
            assert_eq!(fast_hash_file(&first).unwrap(), fast_hash(&data));

            let sub = dir.path().join(format!("sub{len}"));
            std::fs::create_dir(&sub).unwrap();
            let moved = sub.join("ảnh đổi tên.ARW");
            std::fs::rename(&first, &moved).unwrap();
            assert_eq!(fast_hash_file(&moved).unwrap(), fast_hash(&data));
        }
        assert!(fast_hash_file(&dir.path().join("missing")).is_err());
    }

    proptest! {
        // TC-UNIT-RAW-008: a changed byte in either window, or a changed length, changes the hash.
        #[test]
        fn sensitive_to_head_tail_and_length(at in 0..WINDOW, flip in 1u8..) {
            let data = pattern(3 * WINDOW);
            let base = fast_hash(&data);
            for i in [at, data.len() - 1 - at] {
                let mut changed = data.clone();
                changed[i] ^= flip;
                prop_assert_ne!(&fast_hash(&changed), &base);
            }
            prop_assert_ne!(&fast_hash(&data[..data.len() - 1 - at]), &base);
        }
    }
}
