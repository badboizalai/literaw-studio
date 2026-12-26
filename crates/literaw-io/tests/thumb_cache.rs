//! Thumbnail cache validity, transactional `cache_bytes` accounting, LRU eviction,
//! and cache clearing tests (SPEC-U02 REQ-U02-07/-09, AC-U02-05/-07).

#![allow(clippy::expect_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, UNIX_EPOCH};

use literaw_io::library::{
    DEFAULT_CACHE_LIMIT_BYTES, LibraryIndex, SCHEMA_VERSION, ThumbCache, ThumbKey, ThumbSizePx,
    ThumbSourceKind, ThumbWrite, cache_info, clear_thumbs, evict_lru, get_thumb, put_thumb,
    put_thumbs_batch, scan_folder,
};
use rusqlite::params;

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let n = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "literaw-thumb-cache-{tag}-{}-{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn open_index(dir: &Path) -> Arc<LibraryIndex> {
    Arc::new(LibraryIndex::open(dir.join("index.db")).expect("open index.db"))
}

fn seed_folder_and_images(index: &LibraryIndex, count: usize) -> Vec<String> {
    let ids: Vec<String> = (0..count).map(|i| format!("i{i:032x}")).collect();
    let ids_clone = ids.clone();
    index
        .write(move |c| {
            let tx = c.transaction()?;
            tx.execute(
                "INSERT INTO folders (id, path, image_count) VALUES (?1, ?2, ?3)",
                params![
                    "f00000000000000000000000000000001",
                    "/photos",
                    i64::try_from(count).expect("count fits i64")
                ],
            )?;
            {
                let mut stmt = tx.prepare(
                    "INSERT INTO images
                       (id, folder_id, filename, filename_nfc, ext, kind, src_size, src_mtime)
                     VALUES (?1, ?2, ?3, ?3, 'arw', 'raw', 24000000, 1700000000000)",
                )?;
                for (i, id) in ids_clone.iter().enumerate() {
                    let name = format!("IMG_{i:05}.ARW");
                    stmt.execute(params![id, "f00000000000000000000000000000001", name])?;
                }
            }
            tx.commit()
        })
        .expect("seed images");
    ids
}

fn kv_cache_bytes(index: &LibraryIndex) -> Option<u64> {
    index
        .read(|c| {
            let mut stmt = c.prepare("SELECT v FROM kv WHERE k = 'cache_bytes'")?;
            let mut rows = stmt.query([])?;
            if let Some(row) = rows.next()? {
                let s: String = row.get(0)?;
                Ok(s.parse::<u64>().ok())
            } else {
                Ok(None)
            }
        })
        .expect("read kv cache_bytes")
}

fn sum_thumb_bytes(index: &LibraryIndex) -> u64 {
    let sum = index
        .read(|c| {
            c.query_row("SELECT COALESCE(SUM(bytes), 0) FROM thumbs", [], |r| {
                r.get::<_, i64>(0)
            })
        })
        .expect("sum thumbs bytes");
    u64::try_from(sum).expect("non-negative sum")
}

// TC-UNIT-IO-001: SQLite thumbnail cache insert/get/overwrite/evict/cascade and schema v1.
#[test]
fn tc_unit_io_001_insert_get_evict_and_kv_accounting() {
    let dir = TempDir::new("io001");
    let index = open_index(dir.path());

    // Schema version is v1.
    let version: u32 = index
        .read(|c| c.pragma_query_value(None, "user_version", |r| r.get(0)))
        .expect("user_version");
    assert_eq!(version as usize, SCHEMA_VERSION);

    let ids = seed_folder_and_images(&index, 3);
    let key = ThumbKey::embedded(24_000_000, 1_700_000_000_000);

    // Insert 256 and 1024 for image 0 in one batch.
    let jpeg_256 = vec![0xAAu8; 2_000];
    let jpeg_1024 = vec![0xBBu8; 8_000];
    let total_after = put_thumbs_batch(
        &index,
        &[
            ThumbWrite {
                image_id: &ids[0],
                size: ThumbSizePx::S256,
                key: &key,
                source: ThumbSourceKind::Embedded,
                width: 256,
                height: 171,
                jpeg: &jpeg_256,
            },
            ThumbWrite {
                image_id: &ids[0],
                size: ThumbSizePx::S1024,
                key: &key,
                source: ThumbSourceKind::Embedded,
                width: 1024,
                height: 683,
                jpeg: &jpeg_1024,
            },
        ],
    )
    .expect("put batch");
    assert_eq!(total_after, 10_000);
    assert_eq!(kv_cache_bytes(&index), Some(10_000));
    assert_eq!(sum_thumb_bytes(&index), 10_000);

    // Get hit returns exact bytes and metadata.
    let hit = get_thumb(&index, &ids[0], ThumbSizePx::S256, &key)
        .expect("get")
        .expect("cache hit");
    assert_eq!(hit.data, jpeg_256);
    assert_eq!(hit.width, 256);
    assert_eq!(hit.height, 171);
    assert_eq!(hit.source, ThumbSourceKind::Embedded);

    // Overwrite same (image_id, size_px) with smaller payload updates kv['cache_bytes'] delta.
    let smaller = vec![0xCCu8; 1_500];
    let total_after = put_thumb(
        &index,
        &ThumbWrite {
            image_id: &ids[0],
            size: ThumbSizePx::S256,
            key: &key,
            source: ThumbSourceKind::HalfSize,
            width: 256,
            height: 171,
            jpeg: &smaller,
        },
    )
    .expect("overwrite");
    assert_eq!(total_after, 9_500);
    assert_eq!(kv_cache_bytes(&index), Some(9_500));
    assert_eq!(sum_thumb_bytes(&index), 9_500);

    // cache_info matches kv and row count.
    let info = cache_info(&index, DEFAULT_CACHE_LIMIT_BYTES).expect("cache_info");
    assert_eq!(info.bytes, 9_500);
    assert_eq!(info.limit_bytes, DEFAULT_CACHE_LIMIT_BYTES);
    assert_eq!(info.thumbs, 2);

    // Evict down to 90% of a 5_000-byte limit (= 4_500) removes oldest rows and updates kv.
    let report = evict_lru(&index, 5_000).expect("evict");
    assert!(report.evicted_thumbs >= 1);
    assert!(report.remaining_bytes <= 4_500);
    assert_eq!(kv_cache_bytes(&index), Some(report.remaining_bytes));
    assert_eq!(sum_thumb_bytes(&index), report.remaining_bytes);

    // The byte count follows deletions through ON DELETE CASCADE.
    let id0 = ids[0].clone();
    index
        .write(move |c| c.execute("DELETE FROM images WHERE id = ?1", [id0]))
        .expect("cascade delete");
    assert_eq!(sum_thumb_bytes(&index), 0);
    assert_eq!(kv_cache_bytes(&index), Some(0));
}

// TC-UNIT-LIB-004 (AC-U02-05): Overwriting source file invalidates cached thumb;
// changing only sidecar_hash preserves embedded thumb and invalidates only edited thumb.
#[test]
fn tc_unit_lib_004_source_overwrite_invalidates_thumbnail() {
    let dir = TempDir::new("lib004");
    let index = open_index(dir.path());
    let source = dir.path().join("original.ARW");
    fs::write(&source, b"first image").expect("initial source");
    let scan = scan_folder(&index, dir.path(), false).expect("initial scan");
    assert_eq!(scan.diff.added.len(), 1);
    let original_id = literaw_io::library::image_id(&source);
    let source_key = |id: &str| {
        let id = id.to_owned();
        index
            .read(move |c| {
                c.query_row(
                    "SELECT src_size, src_mtime FROM images WHERE id = ?1",
                    [id],
                    |r| Ok(ThumbKey::embedded(r.get(0)?, r.get(1)?)),
                )
            })
            .expect("read indexed source key")
    };
    let orig_key = source_key(&original_id);
    let embedded_jpeg = vec![0x11u8; 4_096];
    put_thumb(
        &index,
        &ThumbWrite {
            image_id: &original_id,
            size: ThumbSizePx::S256,
            key: &orig_key,
            source: ThumbSourceKind::Embedded,
            width: 256,
            height: 171,
            jpeg: &embedded_jpeg,
        },
    )
    .expect("put embedded");

    // Same size + mtime → hit.
    assert!(
        get_thumb(&index, &original_id, ThumbSizePx::S256, &orig_key)
            .expect("get")
            .is_some()
    );

    // Overwrite source file with another image (different size + mtime) → miss!
    fs::write(&source, b"replacement image").expect("overwrite source");
    let new_mtime = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    fs::File::options()
        .write(true)
        .open(&source)
        .expect("open overwritten source")
        .set_modified(new_mtime)
        .expect("set source mtime");
    let scan = scan_folder(&index, dir.path(), false).expect("scan after overwrite");
    assert_eq!(scan.diff.changed, std::slice::from_ref(&original_id));
    let overwritten_key = source_key(&original_id);
    assert_ne!(overwritten_key.src_size, orig_key.src_size);
    assert_ne!(overwritten_key.src_mtime, orig_key.src_mtime);
    assert!(
        get_thumb(&index, &original_id, ThumbSizePx::S256, &overwritten_key)
            .expect("get after overwrite")
            .is_none(),
        "overwriting source file must invalidate cached thumbnail"
    );

    // Size-only change → miss; mtime-only change → miss.
    let size_changed = ThumbKey::embedded(orig_key.src_size + 1, orig_key.src_mtime);
    let mtime_changed = ThumbKey::embedded(orig_key.src_size, orig_key.src_mtime + 1);
    assert!(
        get_thumb(&index, &original_id, ThumbSizePx::S256, &size_changed)
            .expect("size change")
            .is_none()
    );
    assert!(
        get_thumb(&index, &original_id, ThumbSizePx::S256, &mtime_changed)
            .expect("mtime change")
            .is_none()
    );

    // Rebuild the embedded thumbnail using the new source stamp.
    put_thumb(
        &index,
        &ThumbWrite {
            image_id: &original_id,
            size: ThumbSizePx::S256,
            key: &overwritten_key,
            source: ThumbSourceKind::Embedded,
            width: 256,
            height: 171,
            jpeg: b"new thumbnail",
        },
    )
    .expect("rebuild embedded thumbnail");
    let hit = get_thumb(&index, &original_id, ThumbSizePx::S256, &overwritten_key)
        .expect("get rebuilt thumbnail")
        .expect("rebuilt cache hit");
    assert_eq!(hit.data, b"new thumbnail");
}

// TC-UNIT-LIB-004: A sidecar edit invalidates only the edited thumbnail.
#[test]
fn tc_unit_lib_004_sidecar_hash_invalidates_only_edited_thumbnail() {
    let dir = TempDir::new("lib004-sidecar");
    let index = open_index(dir.path());
    let ids = seed_folder_and_images(&index, 1);
    let image_id = &ids[0];
    let src_key = ThumbKey::embedded(24_000_000, 1_700_000_000_000);
    put_thumb(
        &index,
        &ThumbWrite {
            image_id,
            size: ThumbSizePx::S256,
            key: &src_key,
            source: ThumbSourceKind::Embedded,
            width: 256,
            height: 171,
            jpeg: b"embedded thumbnail",
        },
    )
    .expect("store embedded thumbnail");

    let hash_v1 = *blake3::hash(b"exposure=+1.0").as_bytes();
    let hash_v2 = *blake3::hash(b"exposure=+2.0").as_bytes();
    let edited_key_v1 = ThumbKey::edited(src_key.src_size, src_key.src_mtime, hash_v1);
    let edited_key_v2 = ThumbKey::edited(src_key.src_size, src_key.src_mtime, hash_v2);
    let edited_jpeg = vec![0x22u8; 6_000];
    put_thumb(
        &index,
        &ThumbWrite {
            image_id,
            size: ThumbSizePx::S1024,
            key: &edited_key_v1,
            source: ThumbSourceKind::Edited,
            width: 1024,
            height: 683,
            jpeg: &edited_jpeg,
        },
    )
    .expect("put edited");

    // Edited thumb hits with matching sidecar_hash v1.
    let edited_hit = get_thumb(&index, image_id, ThumbSizePx::S1024, &edited_key_v1)
        .expect("get edited v1")
        .expect("edited v1 hit");
    assert_eq!(edited_hit.source, ThumbSourceKind::Edited);

    // Changing only sidecar_hash (v1 → v2):
    // 1. Embedded thumb is STILL valid (queried with ThumbKey::embedded).
    assert!(
        get_thumb(&index, image_id, ThumbSizePx::S256, &src_key)
            .expect("embedded still valid")
            .is_some(),
        "sidecar_hash change must not invalidate embedded thumbnail"
    );
    // 2. Edited thumb is invalidated under hash_v2.
    assert!(
        get_thumb(&index, image_id, ThumbSizePx::S1024, &edited_key_v2)
            .expect("edited v2 miss")
            .is_none(),
        "sidecar_hash change must invalidate edited thumbnail"
    );
}

// TC-UNIT-LIB-005 (AC-U02-07): 100 MB limit with 3,000 × 1024 px thumbs → LRU evicts
// to ≤ 90 MB, most recently accessed survive; clear_thumbs frees bytes and never touches sidecars.
#[test]
fn tc_unit_lib_005_lru_100mb_eviction_and_clear_preserves_sidecars() {
    const LIMIT_100_MB: u64 = 100 * 1024 * 1024;
    const TARGET_90_MB: u64 = 90 * 1024 * 1024;
    const COUNT: usize = 3_000;
    // 40 KB per 1024 px thumb × 3,000 = ~117.2 MB > 100 MB limit.
    const THUMB_SIZE: usize = 40 * 1024;

    let dir = TempDir::new("lib005");
    let index = open_index(dir.path());

    let ids = seed_folder_and_images(&index, COUNT);
    let key = ThumbKey::embedded(24_000_000, 1_700_000_000_000);
    let payload = vec![0xD8u8; THUMB_SIZE];

    // Insert 3,000 thumbnails in batches of 250 (without evicting yet so we can touch
    // the earliest ones and prove LRU respects last_access, not insertion order).
    for chunk in ids.chunks(250) {
        let writes: Vec<ThumbWrite<'_>> = chunk
            .iter()
            .map(|id| ThumbWrite {
                image_id: id,
                size: ThumbSizePx::S1024,
                key: &key,
                source: ThumbSourceKind::Embedded,
                width: 1024,
                height: 683,
                jpeg: &payload,
            })
            .collect();
        put_thumbs_batch(&index, &writes).expect("batch insert");
    }

    let before = cache_info(&index, LIMIT_100_MB).expect("info before");
    assert_eq!(before.thumbs, COUNT as u64);
    assert_eq!(before.bytes, (COUNT * THUMB_SIZE) as u64);
    assert!(before.bytes > LIMIT_100_MB);

    // Touch the first 10 (oldest inserted) images so they become the MOST recently accessed.
    for id in &ids[..10] {
        let hit = get_thumb(&index, id, ThumbSizePx::S1024, &key)
            .expect("touch oldest")
            .expect("present before evict");
        assert_eq!(hit.data.len(), THUMB_SIZE);
    }

    // Run background LRU via ThumbCache and wait for completion.
    let cache = ThumbCache::new(Arc::clone(&index), LIMIT_100_MB);
    let handle = cache
        .trigger_evict_background()
        .expect("spawn background lru");
    let report = handle.join().expect("join lru thread").expect("lru ok");

    assert!(report.evicted_thumbs > 0);
    assert!(report.freed_bytes > 0);
    assert!(
        report.remaining_bytes <= TARGET_90_MB,
        "remaining {} bytes must be <= 90 MB ({})",
        report.remaining_bytes,
        TARGET_90_MB
    );
    assert_eq!(kv_cache_bytes(&index), Some(report.remaining_bytes));
    assert_eq!(sum_thumb_bytes(&index), report.remaining_bytes);

    // The 10 recently accessed thumbs (ids[0..10]) and newest thumbs (ids[COUNT-10..]) must survive.
    for id in ids[..10].iter().chain(&ids[COUNT - 10..]) {
        assert!(
            get_thumb(&index, id, ThumbSizePx::S1024, &key)
                .expect("check survivor")
                .is_some(),
            "recently accessed thumbnail {id} must survive LRU eviction"
        );
    }
    // Untouched old thumbs (e.g. ids[10..20]) must have been evicted first.
    for id in &ids[10..20] {
        assert!(
            get_thumb(&index, id, ThumbSizePx::S1024, &key)
                .expect("check evicted")
                .is_none(),
            "stale untouched thumbnail {id} should have been evicted"
        );
    }

    // Create a sidecar file in the temp dir and verify clear_thumbs never touches it (AC-U02-07).
    let sidecar_path = dir.path().join("IMG_00000.ARW.literaw.json");
    let sidecar_bytes = br#"{"version":1,"meta":{"rating":5,"flag":"pick"}}"#;
    fs::write(&sidecar_path, sidecar_bytes).expect("write sidecar");
    let hash_before = blake3::hash(&fs::read(&sidecar_path).expect("read sidecar before"));

    let cleared = clear_thumbs(&index).expect("clear thumbs");
    assert!(cleared.freed_bytes > 0);
    assert_eq!(cleared.remaining_bytes, 0);

    let after = cache.info().expect("info after clear");
    assert_eq!(after.bytes, 0);
    assert_eq!(after.thumbs, 0);
    assert_eq!(kv_cache_bytes(&index), Some(0));
    assert_eq!(sum_thumb_bytes(&index), 0);

    let hash_after = blake3::hash(&fs::read(&sidecar_path).expect("read sidecar after"));
    assert_eq!(
        hash_before, hash_after,
        "clearing thumbnail cache must never touch sidecar files"
    );
}

// TC-UNIT-LIB-005 (auto background trigger): ThumbCache::put automatically evicts in background
// once cache_bytes exceeds limit_bytes.
#[test]
fn tc_unit_lib_005_put_triggers_background_lru_when_over_limit() {
    let dir = TempDir::new("lib005-bg");
    let index = open_index(dir.path());
    let ids = seed_folder_and_images(&index, 25);
    let key = ThumbKey::embedded(24_000_000, 1_700_000_000_000);
    let payload = vec![0xEEu8; 10_000];

    // 100 KB limit → target 90 KB (9 thumbs of 10 KB).
    let cache = ThumbCache::new(Arc::clone(&index), 100_000);
    for id in &ids {
        cache
            .put(&ThumbWrite {
                image_id: id,
                size: ThumbSizePx::S256,
                key: &key,
                source: ThumbSourceKind::Embedded,
                width: 256,
                height: 171,
                jpeg: &payload,
            })
            .expect("put");
    }

    // Wait briefly for any in-flight background LRU thread to finish.
    // Total inserted was 250 KB against a 100 KB limit, so automatic background LRU
    // must bring cache_bytes back <= 100 KB (evicting down to 90 KB on each overshoot).
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let info = cache.info().expect("info");
        if info.bytes <= 100_000 {
            assert!(info.thumbs < 25);
            assert_eq!(kv_cache_bytes(&index), Some(info.bytes));
            assert_eq!(sum_thumb_bytes(&index), info.bytes);
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "background LRU did not reduce cache_bytes ({}) to <= 100_000",
            info.bytes
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}
