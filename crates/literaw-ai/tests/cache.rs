//! `AiResultCache` (SPEC-M02 T-M02-10): keys, LRU, damaged entries, purge.

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};

use literaw_ai::cache::{AiResultCache, decode_record};
use literaw_core::graph::{
    AiCachePort, CacheKey, NodeId, analysis_ctx_hash, analysis_key, default_registry,
};
use tempfile::TempDir;

const MB: u64 = 1 << 20;

fn open(tmp: &TempDir, max: u64) -> AiResultCache {
    AiResultCache::open(tmp.path().join("ai"), tmp.path().join("index.db"), max).unwrap()
}

/// Incompressible, so the size on disk follows the payload.
fn noise(seed: u8, len: usize) -> Vec<u8> {
    let mut out = vec![0; len];
    blake3::Hasher::new()
        .update(&[seed])
        .finalize_xof()
        .fill(&mut out);
    out
}

fn key(n: u8) -> CacheKey {
    CacheKey([n; 32])
}

fn entry(tmp: &TempDir, k: CacheKey) -> PathBuf {
    let hex = blake3::Hash::from(k.0).to_hex();
    tmp.path()
        .join("ai")
        .join(&hex[..2])
        .join(format!("{hex}.lrai"))
}

fn files(dir: &Path) -> usize {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    entries
        .map(|e| e.unwrap().path())
        .map(|p| if p.is_dir() { files(&p) } else { 1 })
        .sum()
}

// TC-UNIT-AIRT-003
#[test]
fn p02_key_follows_model_version_only() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = open(&tmp, MB);
    let reg = default_registry();
    let a01 = reg.get(NodeId("A01")).unwrap();
    let a03 = reg.get(NodeId("A03")).unwrap();
    // Neither function takes `DevelopParams`, provider or precision (DEC-033, DEC-069).
    let key_for = |model: &str| {
        let ctx = analysis_ctx_hash(a01, "b3:00", 1, &[0; 32]);
        analysis_key(a03, &[0; 32], &ctx, &[model])
    };
    cache.put(key_for("face_parse@1"), b"mask");
    // A second request, as after a slider move or a GPU -> CPU switch.
    assert_eq!(
        cache.get(&key_for("face_parse@1")).as_deref(),
        Some(&b"mask"[..])
    );
    assert_eq!(cache.get(&key_for("face_parse@2")), None);
}

// TC-UNIT-AIRT-003
#[test]
fn entries_survive_reopen_and_have_a_64_byte_header() {
    let tmp = tempfile::tempdir().unwrap();
    let data = vec![7; 100_000];
    open(&tmp, MB).put(key(1), &data);
    let raw = fs::read(entry(&tmp, key(1))).unwrap();
    assert_eq!(&raw[..4], b"LRAI");
    assert!(raw.len() < 1_000, "zstd payload");
    assert_eq!(&raw[8..40], &key(1).0);
    assert_eq!(decode_record(&key(1).0, &raw), Some(data.clone()));
    assert_eq!(decode_record(&key(2).0, &raw), None);
    assert_eq!(open(&tmp, MB).get(&key(1)), Some(data));
}

// TC-UNIT-AIRT-003
#[test]
fn evicts_least_recently_used_over_the_byte_limit() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = open(&tmp, 3_500);
    for n in 1..=3 {
        cache.put(key(n), &noise(n, 1_000));
    }
    assert!(cache.get(&key(1)).is_some(), "touch 1, so 2 is the oldest");
    cache.put(key(4), &noise(4, 1_000));
    assert_eq!(cache.get(&key(2)), None);
    for n in [1, 3, 4] {
        assert!(cache.get(&key(n)).is_some(), "key {n}");
    }
    cache.put(key(5), &noise(5, 10_000));
    assert_eq!(cache.get(&key(5)), None, "larger than the whole cache");
    assert!(cache.get(&key(4)).is_some());
}

// TC-UNIT-AIRT-003
#[test]
fn damaged_entry_is_a_miss() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = open(&tmp, MB);
    let data = noise(1, 500);
    cache.put(key(1), &data);
    let path = entry(&tmp, key(1));
    let good = fs::read(&path).unwrap();
    for i in 0..good.len() {
        let mut bad = good.clone();
        bad[i] ^= 0xFF;
        // Bytes 48..56 are the creation time, which nothing depends on.
        if !(48..56).contains(&i) {
            assert_eq!(decode_record(&key(1).0, &bad), None, "byte {i}");
        }
        assert_eq!(decode_record(&key(1).0, &good[..i]), None, "length {i}");
    }
    let mut huge = good.clone();
    huge[40..48].copy_from_slice(&u64::MAX.to_le_bytes());
    fs::write(&path, huge).unwrap();
    assert_eq!(cache.get(&key(1)), None);
    assert!(!path.exists(), "removed so it is computed again");
}

// TC-UNIT-AIRT-003
#[test]
fn unusable_index_does_not_lose_hits_or_panic() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = open(&tmp, MB);
    fs::write(tmp.path().join("index.db"), [0x5A; 4096]).unwrap();
    cache.put(key(1), b"mask");
    assert_eq!(cache.get(&key(1)).as_deref(), Some(&b"mask"[..]));
    assert!(cache.purge_all().unwrap() > 0);
    assert_eq!(cache.get(&key(1)), None);
}

// TC-UNIT-AIRT-003
#[test]
fn reopen_reindexes_files_of_a_lost_index() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = open(&tmp, MB);
    cache.put(key(1), &noise(1, 1_000));
    cache.put(key(2), &noise(2, 1_000));
    fs::remove_file(tmp.path().join("index.db")).unwrap();
    open(&tmp, 1_500);
    assert_eq!(files(&tmp.path().join("ai")), 1);
}

// TC-UNIT-AIRT-003
#[test]
fn purge_all_removes_every_entry_and_reports_the_bytes() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = open(&tmp, MB);
    cache.put(key(1), &noise(1, 1_000));
    cache.put(key(2), &noise(2, 1_000));
    let on_disk: u64 = [key(1), key(2)]
        .map(|k| fs::metadata(entry(&tmp, k)).unwrap().len())
        .iter()
        .sum();
    assert_eq!(cache.purge_all().unwrap(), on_disk);
    assert_eq!(files(&tmp.path().join("ai")), 0);
    assert_eq!(cache.get(&key(1)), None);
    assert_eq!(cache.purge_all().unwrap(), 0);
}
