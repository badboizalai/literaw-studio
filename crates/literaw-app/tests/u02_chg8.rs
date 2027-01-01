//! Tests for T-U02-CHG8-01 (SPEC-U02 CHG-008/009):
//! - TC-UNIT-LIB-005: `settings.cache.thumbs_max_gb` drives `ThumbnailService` LRU limit and
//!   `Library::cache_info()`, including hot updates without restart.
//! - TC-INT-LIB-010: removing a folder from the library calls `face_data_delete{folderId}`
//!   when `batch-face-group` is enabled, skips it (without creating `faces.db`) when disabled,
//!   and leaves cached thumbnails, sidecars, and originals untouched.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::cast_precision_loss,
    clippy::float_cmp,
    clippy::too_many_lines
)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use literaw_app::ipc::error::{ErrorCode, IpcError};
use literaw_app::library::fsops::{FaceDataDeleter, RemoveFolderResult};
use literaw_app::library::thumb_source::{
    EncodedThumb, GeneratedThumbs, ThumbSource, ThumbSourceError,
};
use literaw_app::library::thumbs::{ThumbServiceConfig, ThumbnailService, thumb_cache_limit_bytes};
use literaw_app::library::{ImageKind, LibChanged, LibScanProgress, Library, LibrarySink};
use literaw_core::settings::Settings;
use literaw_io::library::{
    DEFAULT_CACHE_LIMIT_BYTES, ThumbCache, ThumbKey, ThumbSizePx, ThumbSourceKind, ThumbWrite,
    image_id, scan_folder,
};
use rusqlite::{Connection, params};
use tokio_util::sync::CancellationToken;

#[derive(Default)]
struct QuietSink;

impl LibrarySink for QuietSink {
    fn scan_progress(&self, _event: LibScanProgress) {}
    fn changed(&self, _event: LibChanged) {}
}

struct NoopSource;

impl ThumbSource for NoopSource {
    fn generate(
        &self,
        _path: &Path,
        _kind: ImageKind,
        _cancel: &CancellationToken,
    ) -> Result<GeneratedThumbs, ThumbSourceError> {
        Err(ThumbSourceError::NoEmbeddedPreview)
    }

    fn preview(
        &self,
        _path: &Path,
        _kind: ImageKind,
        _max_edge: u32,
        _cancel: &CancellationToken,
    ) -> Result<EncodedThumb, ThumbSourceError> {
        Err(ThumbSourceError::NoEmbeddedPreview)
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn blake3_file(path: &Path) -> blake3::Hash {
    blake3::hash(&fs::read(path).expect("read file"))
}

// TC-UNIT-LIB-005: `settings.cache.thumbs_max_gb` (1..=50 GB, default 2 GB) configures
// `ThumbnailService` and `Library::cache_info()`, and lowering the limit triggers LRU eviction
// down to <= 90 % while keeping recently accessed thumbnails and leaving sidecars untouched.
#[test]
fn tc_unit_lib_005_cache_limit_from_settings_and_hot_lru_eviction() {
    // 1. Conversion + clamping rules (1..=50 GiB, default 2 GiB).
    assert_eq!(thumb_cache_limit_bytes(2.0), DEFAULT_CACHE_LIMIT_BYTES);
    assert_eq!(thumb_cache_limit_bytes(1.0), 1u64 << 30);
    assert_eq!(thumb_cache_limit_bytes(50.0), 50u64 << 30);
    assert_eq!(thumb_cache_limit_bytes(1.5), 1_610_612_736);
    assert_eq!(thumb_cache_limit_bytes(0.25), 1u64 << 30);
    assert_eq!(thumb_cache_limit_bytes(-5.0), 1u64 << 30);
    assert_eq!(thumb_cache_limit_bytes(99.0), 50u64 << 30);
    assert_eq!(thumb_cache_limit_bytes(f32::NAN), DEFAULT_CACHE_LIMIT_BYTES);
    assert_eq!(
        thumb_cache_limit_bytes(f32::INFINITY),
        DEFAULT_CACHE_LIMIT_BYTES
    );

    // 2. Library::cache_info() and ThumbnailService reflect settings.cache.thumbs_max_gb hot.
    let tmp = tempfile::tempdir().expect("tmp");
    let sink = Arc::new(QuietSink);
    let library = Library::open(tmp.path().join("index.db"), sink.clone()).expect("open");
    let service = ThumbnailService::new(
        library.index(),
        Arc::new(NoopSource),
        sink,
        ThumbServiceConfig {
            workers: 1,
            screen_tiles: 10,
        },
    );

    assert_eq!(service.cache_limit_bytes(), DEFAULT_CACHE_LIMIT_BYTES);
    assert_eq!(
        library.cache_info().expect("info").limit_bytes,
        DEFAULT_CACHE_LIMIT_BYTES as f64
    );

    let mut settings = Settings::default();
    settings.cache.thumbs_max_gb = 8.0;
    library.apply_settings(&settings);
    service.apply_settings(&settings);

    let eight_gib = 8u64 << 30;
    assert_eq!(service.cache_limit_bytes(), eight_gib);
    assert_eq!(
        library.cache_info().expect("info").limit_bytes,
        eight_gib as f64
    );

    // 3. Seed 20 thumbnails of 10 KiB each (= 200 KiB) + a sidecar file on disk.
    let folder = tmp.path().join("shoot");
    fs::create_dir_all(&folder).expect("dir");
    let mut ids = Vec::new();
    for i in 0..20usize {
        let path = folder.join(format!("img_{i:02}.jpg"));
        fs::write(&path, b"raw-bytes").expect("img");
        ids.push(image_id(&path));
    }
    let sidecar = folder.join("img_00.jpg.literaw.json");
    fs::write(&sidecar, br#"{"schema_version":1,"meta":{"rating":5}}"#).expect("sidecar");
    let sidecar_hash_before = blake3_file(&sidecar);

    let _ = library.open_path(&folder).expect("open");
    scan_folder(&library.index(), &folder, false).expect("scan");

    let payload = vec![0xABu8; 10 * 1024];
    let seeder = ThumbCache::new(library.index(), 10 * 1024 * 1024);
    for id in &ids {
        let key = ThumbKey::embedded(9, 1);
        seeder
            .put(&ThumbWrite {
                image_id: id,
                size: ThumbSizePx::S1024,
                key: &key,
                source: ThumbSourceKind::Embedded,
                width: 1024,
                height: 683,
                jpeg: &payload,
            })
            .expect("put thumb");
    }
    // Touch the oldest item (`ids[0]`) so it becomes the most recently used.
    let hot_key = ThumbKey::embedded(9, 1);
    assert!(
        seeder
            .get(&ids[0], ThumbSizePx::S1024, &hot_key)
            .expect("get")
            .is_some()
    );

    // 4. Lower limit to 100 KiB on ThumbnailService -> background LRU reduces to <= 90 KiB.
    let limit_bytes = 100 * 1024;
    service.set_cache_limit_bytes(limit_bytes);
    library.set_thumb_limit_bytes(limit_bytes);

    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let info = library.cache_info().expect("info");
        if info.bytes <= (limit_bytes * 9 / 10) as f64 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "background LRU did not evict below 90 KiB: got {} bytes",
            info.bytes
        );
        std::thread::sleep(Duration::from_millis(10));
    }

    let info = library.cache_info().expect("info");
    assert_eq!(info.limit_bytes, limit_bytes as f64);
    assert!(info.bytes <= f64::from(90 * 1024));
    assert!(
        seeder
            .has_valid(&ids[0], ThumbSizePx::S1024, &hot_key)
            .expect("has_valid")
            .is_some(),
        "most recently accessed thumbnail must survive LRU eviction"
    );

    // 5. Clearing thumbnail cache frees remaining bytes and never touches sidecars.
    let freed = library.clear_thumb_cache().expect("clear");
    assert!(freed > 0);
    assert_eq!(library.cache_info().expect("info").bytes, 0.0);
    assert_eq!(blake3_file(&sidecar), sidecar_hash_before);

    service.shutdown();
}

/// Test double backed by a real SQLite `faces.db` that is created lazily on write/delete.
struct SqliteFaceDeleter {
    db_path: PathBuf,
    calls: Mutex<Vec<String>>,
    call_count: AtomicUsize,
}

impl SqliteFaceDeleter {
    fn new(db_path: PathBuf) -> Self {
        Self {
            db_path,
            calls: Mutex::new(Vec::new()),
            call_count: AtomicUsize::new(0),
        }
    }

    fn seed_folder(&self, folder_id: &str, rows: u32) {
        let conn = Connection::open(&self.db_path).expect("open faces.db");
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS face_embeddings (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                folder_id TEXT NOT NULL,
                embedding BLOB NOT NULL
             );",
        )
        .expect("schema");
        for i in 0..rows {
            conn.execute(
                "INSERT INTO face_embeddings (folder_id, embedding) VALUES (?1, ?2)",
                params![folder_id, &i.to_le_bytes()[..]],
            )
            .expect("insert");
        }
    }

    fn count_folder(&self, folder_id: &str) -> u32 {
        let conn = Connection::open(&self.db_path).expect("open faces.db");
        conn.query_row(
            "SELECT COUNT(*) FROM face_embeddings WHERE folder_id = ?1",
            [folder_id],
            |r| r.get(0),
        )
        .expect("count")
    }
}

impl FaceDataDeleter for SqliteFaceDeleter {
    fn face_data_delete(&self, folder_id: &str) -> Result<u32, IpcError> {
        self.call_count.fetch_add(1, Ordering::SeqCst);
        lock(&self.calls).push(folder_id.to_owned());
        let conn =
            Connection::open(&self.db_path).map_err(|_| IpcError::new(ErrorCode::Unknown))?;
        let deleted = conn
            .execute(
                "DELETE FROM face_embeddings WHERE folder_id = ?1",
                [folder_id],
            )
            .map_err(|_| IpcError::new(ErrorCode::Unknown))?;
        Ok(u32::try_from(deleted).unwrap_or(u32::MAX))
    }
}

// TC-INT-LIB-010: removing a folder from the library calls `face_data_delete{folderId}`
// when `batch-face-group` is enabled, clears only that folder's records in `faces.db`,
// leaves cached thumbnails/sidecars/originals untouched, and does NOT call `face_data_delete`
// (nor create `faces.db`) when the flag is off.
#[test]
fn tc_int_lib_010_remove_folder_face_data_delete_flag_on_and_off() {
    let tmp = tempfile::tempdir().expect("tmp");
    let folder_a = tmp.path().join("wedding_a");
    let folder_b = tmp.path().join("wedding_b");
    fs::create_dir_all(&folder_a).expect("dir a");
    fs::create_dir_all(&folder_b).expect("dir b");

    let img_a = folder_a.join("bride.jpg");
    let sidecar_a = folder_a.join("bride.jpg.literaw.json");
    let img_b = folder_b.join("groom.jpg");
    fs::write(&img_a, b"original-photo-a").expect("img a");
    fs::write(&sidecar_a, br#"{"schema_version":1,"meta":{"rating":4}}"#).expect("sc a");
    fs::write(&img_b, b"original-photo-b").expect("img b");

    let img_a_hash = blake3_file(&img_a);
    let sidecar_a_hash = blake3_file(&sidecar_a);

    // --- Case 1: batch-face-group flag ON ---
    let faces_db_on = tmp.path().join("faces_on.db");
    let deleter_on = Arc::new(SqliteFaceDeleter::new(faces_db_on.clone()));
    let library_on = Library::open(tmp.path().join("index_on.db"), Arc::new(QuietSink))
        .expect("open")
        .with_face_data_deleter(true, deleter_on.clone());

    let id_a = library_on.open_path(&folder_a).expect("open a").folder_id;
    let id_b = library_on.open_path(&folder_b).expect("open b").folder_id;
    scan_folder(&library_on.index(), &folder_a, false).expect("scan a");
    scan_folder(&library_on.index(), &folder_b, false).expect("scan b");

    // Seed a cached thumbnail for img_a.
    let img_a_id = image_id(&img_a);
    let thumb_cache = ThumbCache::new(library_on.index(), DEFAULT_CACHE_LIMIT_BYTES);
    let thumb_key = ThumbKey::embedded(16, 1);
    thumb_cache
        .put(&ThumbWrite {
            image_id: &img_a_id,
            size: ThumbSizePx::S256,
            key: &thumb_key,
            source: ThumbSourceKind::Embedded,
            width: 256,
            height: 170,
            jpeg: &[0xFF, 0xD8, 0xFF, 0xD9],
        })
        .expect("put thumb");
    let cache_before = library_on.cache_info().expect("cache before");
    assert_eq!(cache_before.thumbs, 1);

    deleter_on.seed_folder(&id_a, 3);
    deleter_on.seed_folder(&id_b, 2);

    let res: RemoveFolderResult = library_on.remove_folder(&id_a).expect("remove a");
    assert_eq!(res.folder_id, id_a);
    assert_eq!(res.face_records_deleted, 3);
    assert_eq!(deleter_on.call_count.load(Ordering::SeqCst), 1);
    assert_eq!(*lock(&deleter_on.calls), vec![id_a.clone()]);
    assert_eq!(deleter_on.count_folder(&id_a), 0);
    assert_eq!(deleter_on.count_folder(&id_b), 2);

    // Folder A is removed from list_folders(), Folder B remains.
    let listed: Vec<String> = library_on
        .list_folders()
        .expect("list")
        .into_iter()
        .map(|f| f.folder_id)
        .collect();
    assert!(!listed.contains(&id_a));
    assert!(listed.contains(&id_b));

    // Cached thumbnail, sidecar, and original image are completely untouched.
    assert_eq!(library_on.cache_info().expect("cache after"), cache_before);
    assert_eq!(blake3_file(&img_a), img_a_hash);
    assert_eq!(blake3_file(&sidecar_a), sidecar_a_hash);

    // Unknown folder returns E_NOT_FOUND and does not invoke face_data_delete.
    let err = library_on
        .remove_folder("f00000000000000000000000000000000")
        .expect_err("unknown");
    assert_eq!(err.code, ErrorCode::NotFound);
    assert_eq!(deleter_on.call_count.load(Ordering::SeqCst), 1);

    // --- Case 2: batch-face-group flag OFF (v1 default, CHG-0065) ---
    let faces_db_off = tmp.path().join("faces_off.db");
    let deleter_off = Arc::new(SqliteFaceDeleter::new(faces_db_off.clone()));
    let library_off = Library::open(tmp.path().join("index_off.db"), Arc::new(QuietSink))
        .expect("open")
        .with_face_data_deleter(false, deleter_off.clone());

    let id_a_off = library_off.open_path(&folder_a).expect("open a").folder_id;
    let res_off = library_off.remove_folder(&id_a_off).expect("remove a off");
    assert_eq!(res_off.face_records_deleted, 0);
    assert_eq!(deleter_off.call_count.load(Ordering::SeqCst), 0);
    assert!(
        !faces_db_off.exists(),
        "faces.db must not be created when batch-face-group is disabled"
    );
    assert!(library_off.list_folders().expect("list").is_empty());
    assert_eq!(blake3_file(&img_a), img_a_hash);
    assert_eq!(blake3_file(&sidecar_a), sidecar_a_hash);
}
