//! Thumbnail cache validity, transactional `cache_bytes` accounting, background LRU eviction,
//! cache info, and clearing (SPEC-U02 REQ-U02-07/-09, AC-U02-05/-07).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, params};

use super::index::{IndexError, LibraryIndex};

/// Default thumbnail cache limit: 2 GiB (SPEC-U02 REQ-U02-09).
pub const DEFAULT_CACHE_LIMIT_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// `kv` table key tracking total cached thumbnail bytes (`contracts/index.sql`).
pub const KV_CACHE_BYTES: &str = "cache_bytes";

/// Strictly increasing millisecond-anchored timestamp so LRU order is deterministic
/// even when many thumbnails are written or read within the same millisecond.
static LAST_ACCESS_TS: AtomicI64 = AtomicI64::new(0);

fn next_access_ts() -> i64 {
    let wall = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
    let mut prev = LAST_ACCESS_TS.load(Ordering::Relaxed);
    loop {
        let next = wall.max(prev.saturating_add(1));
        match LAST_ACCESS_TS.compare_exchange_weak(prev, next, Ordering::Relaxed, Ordering::Relaxed)
        {
            Ok(_) => return next,
            Err(actual) => prev = actual,
        }
    }
}

/// 90% of `limit_bytes` without overflow (REQ-U02-09).
const fn evict_target(limit_bytes: u64) -> u64 {
    (limit_bytes / 10) * 9 + ((limit_bytes % 10) * 9) / 10
}

/// Allowed thumbnail edge sizes (`CHECK (size_px IN (256, 1024))` in `schema.sql`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThumbSizePx {
    S256 = 256,
    S1024 = 1024,
}

impl ThumbSizePx {
    #[must_use]
    pub const fn as_i64(self) -> i64 {
        self as i64
    }
}

/// Origin of a cached thumbnail (`CHECK (source IN ('embedded','halfsize','edited'))`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThumbSourceKind {
    Embedded,
    HalfSize,
    Edited,
}

impl ThumbSourceKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Embedded => "embedded",
            Self::HalfSize => "halfsize",
            Self::Edited => "edited",
        }
    }

    #[must_use]
    pub fn from_db_str(s: &str) -> Option<Self> {
        match s {
            "embedded" => Some(Self::Embedded),
            "halfsize" => Some(Self::HalfSize),
            "edited" => Some(Self::Edited),
            _ => None,
        }
    }
}

/// Validity key for a cached thumbnail (REQ-U02-07, AC-U02-05).
///
/// - Embedded/half-size thumbnails use `sidecar_hash: None` so changing a sidecar
///   does not invalidate them; only source file size/mtime changes do.
/// - Edited thumbnails use `sidecar_hash: Some(hash)` so changing the sidecar
///   invalidates the edited render.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThumbKey {
    pub src_size: i64,
    pub src_mtime: i64,
    pub sidecar_hash: Option<Vec<u8>>,
}

impl ThumbKey {
    #[must_use]
    pub const fn embedded(src_size: i64, src_mtime: i64) -> Self {
        Self {
            src_size,
            src_mtime,
            sidecar_hash: None,
        }
    }

    #[must_use]
    pub fn edited(src_size: i64, src_mtime: i64, sidecar_hash: impl Into<Vec<u8>>) -> Self {
        Self {
            src_size,
            src_mtime,
            sidecar_hash: Some(sidecar_hash.into()),
        }
    }
}

/// One thumbnail payload to store in `thumbs`.
#[derive(Debug, Clone)]
pub struct ThumbWrite<'a> {
    pub image_id: &'a str,
    pub size: ThumbSizePx,
    pub key: &'a ThumbKey,
    pub source: ThumbSourceKind,
    pub width: u32,
    pub height: u32,
    pub jpeg: &'a [u8],
}

/// Owned copy of [`ThumbWrite`] for moving across the writer thread boundary.
struct OwnedThumbWrite {
    image_id: String,
    size_px: i64,
    src_size: i64,
    src_mtime: i64,
    sidecar_hash: Option<Vec<u8>>,
    source: &'static str,
    width: u32,
    height: u32,
    jpeg: Vec<u8>,
}

impl From<&ThumbWrite<'_>> for OwnedThumbWrite {
    fn from(w: &ThumbWrite<'_>) -> Self {
        Self {
            image_id: w.image_id.to_owned(),
            size_px: w.size.as_i64(),
            src_size: w.key.src_size,
            src_mtime: w.key.src_mtime,
            sidecar_hash: w.key.sidecar_hash.clone(),
            source: w.source.as_str(),
            width: w.width,
            height: w.height,
            jpeg: w.jpeg.to_vec(),
        }
    }
}

/// Valid cached thumbnail returned by [`get_thumb`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedThumbRow {
    pub data: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub src_size: i64,
    pub src_mtime: i64,
    pub sidecar_hash: Option<Vec<u8>>,
    pub source: ThumbSourceKind,
    pub last_access: i64,
}

/// Summary returned by [`cache_info`] and `lib_cache_info`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CacheInfo {
    pub bytes: u64,
    pub limit_bytes: u64,
    pub thumbs: u64,
}

/// Result of an LRU eviction or cache clear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EvictReport {
    pub evicted_thumbs: u64,
    pub freed_bytes: u64,
    pub remaining_bytes: u64,
}

// Install on the single writer connection, including after a database rebuild.
// The triggers cover scan cascades and keep the persistent v1 schema intact.
pub(super) fn init_accounting(conn: &mut Connection) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    tx.execute_batch(
        "INSERT INTO kv (k, v)
         SELECT 'cache_bytes', (SELECT COALESCE(SUM(bytes), 0) FROM thumbs)
         WHERE NOT EXISTS (SELECT 1 FROM kv WHERE k = 'cache_bytes')
           AND EXISTS (SELECT 1 FROM thumbs);
         CREATE TEMP TRIGGER thumbs_cache_insert AFTER INSERT ON main.thumbs BEGIN
             INSERT INTO kv (k, v) VALUES ('cache_bytes', NEW.bytes)
             ON CONFLICT(k) DO UPDATE SET v = v + NEW.bytes;
         END;
         CREATE TEMP TRIGGER thumbs_cache_update AFTER UPDATE OF bytes ON main.thumbs BEGIN
             UPDATE kv SET v = v + NEW.bytes - OLD.bytes WHERE k = 'cache_bytes';
         END;
         CREATE TEMP TRIGGER thumbs_cache_delete AFTER DELETE ON main.thumbs BEGIN
             UPDATE kv SET v = v - OLD.bytes WHERE k = 'cache_bytes';
         END;",
    )?;
    let last_access: i64 = tx.query_row(
        "SELECT COALESCE(MAX(last_access), 0) FROM thumbs",
        [],
        |r| r.get(0),
    )?;
    LAST_ACCESS_TS.fetch_max(last_access, Ordering::Relaxed);
    tx.commit()
}

fn read_cache_bytes(conn: &Connection) -> rusqlite::Result<u64> {
    conn.query_row(
        "SELECT COALESCE((SELECT CAST(v AS INTEGER) FROM kv WHERE k = ?1), 0)",
        [KV_CACHE_BYTES],
        |r| Ok(u64::try_from(r.get::<_, i64>(0)?).unwrap_or(0)),
    )
}

/// Looks up a valid cached thumbnail matching `(image_id, size, key)` and touches its
/// `last_access` timestamp for LRU ordering (REQ-U02-07/-09).
///
/// # Errors
/// [`IndexError`] if SQLite fails.
pub fn get_thumb(
    index: &LibraryIndex,
    image_id: &str,
    size: ThumbSizePx,
    key: &ThumbKey,
) -> Result<Option<CachedThumbRow>, IndexError> {
    let id = image_id.to_owned();
    let px = size.as_i64();
    let src_size = key.src_size;
    let src_mtime = key.src_mtime;
    let sidecar_hash = key.sidecar_hash.clone();
    let touch_hash = sidecar_hash.clone();

    let row = index.read(move |c| {
        c.query_row(
            "SELECT data, width, height, src_size, src_mtime, sidecar_hash, source, last_access
               FROM thumbs
              WHERE image_id = ?1
                AND size_px = ?2
                AND src_size = ?3
                AND src_mtime = ?4
                AND sidecar_hash IS ?5",
            params![id, px, src_size, src_mtime, sidecar_hash],
            |r| {
                let source_str: String = r.get(6)?;
                Ok(CachedThumbRow {
                    data: r.get(0)?,
                    width: r.get(1)?,
                    height: r.get(2)?,
                    src_size: r.get(3)?,
                    src_mtime: r.get(4)?,
                    sidecar_hash: r.get(5)?,
                    source: ThumbSourceKind::from_db_str(&source_str)
                        .unwrap_or(ThumbSourceKind::Embedded),
                    last_access: r.get(7)?,
                })
            },
        )
        .optional()
    })?;

    if let Some(mut hit) = row {
        let ts = next_access_ts();
        let touch_id = image_id.to_owned();
        if let Err(err) = index.write(move |c| {
            c.execute(
                "UPDATE thumbs SET last_access = MAX(last_access, ?6)
                   WHERE image_id = ?1 AND size_px = ?2
                     AND src_size = ?3 AND src_mtime = ?4 AND sidecar_hash IS ?5",
                params![touch_id, px, src_size, src_mtime, touch_hash, ts],
            )
        }) {
            tracing::debug!(error = %err, "failed to update thumb last_access");
        } else {
            hit.last_access = ts;
        }
        return Ok(Some(hit));
    }

    Ok(None)
}

/// Checks whether a valid cached thumbnail exists without reading the JPEG BLOB,
/// updating `last_access` on hit.
///
/// # Errors
/// [`IndexError`] if SQLite fails.
pub fn has_valid_thumb(
    index: &LibraryIndex,
    image_id: &str,
    size: ThumbSizePx,
    key: &ThumbKey,
) -> Result<Option<ThumbSourceKind>, IndexError> {
    let id = image_id.to_owned();
    let px = size.as_i64();
    let src_size = key.src_size;
    let src_mtime = key.src_mtime;
    let sidecar_hash = key.sidecar_hash.clone();
    let touch_hash = sidecar_hash.clone();

    let source = index.read(move |c| {
        c.query_row(
            "SELECT source FROM thumbs
              WHERE image_id = ?1
                AND size_px = ?2
                AND src_size = ?3
                AND src_mtime = ?4
                AND sidecar_hash IS ?5",
            params![id, px, src_size, src_mtime, sidecar_hash],
            |r| r.get::<_, String>(0),
        )
        .optional()
    })?;

    if let Some(source_str) = source {
        let ts = next_access_ts();
        let touch_id = image_id.to_owned();
        let _ = index.write(move |c| {
            c.execute(
                "UPDATE thumbs SET last_access = MAX(last_access, ?6)
                   WHERE image_id = ?1 AND size_px = ?2
                     AND src_size = ?3 AND src_mtime = ?4 AND sidecar_hash IS ?5",
                params![touch_id, px, src_size, src_mtime, touch_hash, ts],
            )
        });
        return Ok(Some(
            ThumbSourceKind::from_db_str(&source_str).unwrap_or(ThumbSourceKind::Embedded),
        ));
    }

    Ok(None)
}

/// Stores one thumbnail and updates `kv['cache_bytes']` atomically in the same transaction.
/// Returns the updated total cached bytes.
///
/// # Errors
/// [`IndexError`] if SQLite fails.
pub fn put_thumb(index: &LibraryIndex, entry: &ThumbWrite<'_>) -> Result<u64, IndexError> {
    put_thumbs_batch(index, std::slice::from_ref(entry))
}

/// Stores a batch of thumbnails and updates `kv['cache_bytes']` atomically in one transaction.
/// Returns the updated total cached bytes.
///
/// # Errors
/// [`IndexError`] if SQLite fails.
pub fn put_thumbs_batch(
    index: &LibraryIndex,
    entries: &[ThumbWrite<'_>],
) -> Result<u64, IndexError> {
    if entries.is_empty() {
        return index.read(read_cache_bytes);
    }

    put_thumbs_and_update(index, entries, |_| Ok(()))
}

fn put_thumbs_and_update(
    index: &LibraryIndex,
    entries: &[ThumbWrite<'_>],
    update: impl FnOnce(&Connection) -> rusqlite::Result<()> + Send + 'static,
) -> Result<u64, IndexError> {
    let owned: Vec<OwnedThumbWrite> = entries.iter().map(OwnedThumbWrite::from).collect();

    index.write(move |c| {
        let tx = c.transaction()?;

        {
            let mut upsert_stmt = tx.prepare_cached(
                "INSERT INTO thumbs
                   (image_id, size_px, src_size, src_mtime, sidecar_hash, source, format,
                    width, height, bytes, data, last_access)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'jpeg', ?7, ?8, ?9, ?10, ?11)
                 ON CONFLICT(image_id, size_px) DO UPDATE SET
                   src_size = excluded.src_size,
                   src_mtime = excluded.src_mtime,
                   sidecar_hash = excluded.sidecar_hash,
                   source = excluded.source,
                   format = excluded.format,
                   width = excluded.width,
                   height = excluded.height,
                   bytes = excluded.bytes,
                   data = excluded.data,
                   last_access = excluded.last_access",
            )?;

            for item in &owned {
                let stored_bytes = i64::try_from(item.jpeg.len()).unwrap_or(i64::MAX);
                let ts = next_access_ts();

                upsert_stmt.execute(params![
                    item.image_id,
                    item.size_px,
                    item.src_size,
                    item.src_mtime,
                    item.sidecar_hash,
                    item.source,
                    item.width,
                    item.height,
                    stored_bytes,
                    item.jpeg,
                    ts,
                ])?;
            }
        }

        update(&tx)?;
        let total_bytes = read_cache_bytes(&tx)?;
        tx.commit()?;
        Ok(total_bytes)
    })
}

/// Evicts least-recently-accessed thumbnails down to 90% of `limit_bytes` when current
/// usage exceeds `limit_bytes` (REQ-U02-09, AC-U02-07).
///
/// # Errors
/// [`IndexError`] if SQLite fails.
pub fn evict_lru(index: &LibraryIndex, limit_bytes: u64) -> Result<EvictReport, IndexError> {
    let target = evict_target(limit_bytes);

    index.write(move |c| {
        let tx = c.transaction()?;
        let current = read_cache_bytes(&tx)?;
        if current <= limit_bytes {
            return Ok(EvictReport {
                evicted_thumbs: 0,
                freed_bytes: 0,
                remaining_bytes: current,
            });
        }

        let mut victims: Vec<(String, i64)> = Vec::new();
        let mut remaining = current;
        {
            let mut stmt = tx.prepare(
                "SELECT image_id, size_px, bytes
                   FROM thumbs
                  ORDER BY last_access ASC, image_id ASC, size_px ASC",
            )?;
            let mut rows = stmt.query([])?;
            while remaining > target {
                let Some(row) = rows.next()? else {
                    break;
                };
                let image_id: String = row.get(0)?;
                let size_px: i64 = row.get(1)?;
                let bytes = u64::try_from(row.get::<_, i64>(2)?).unwrap_or(0);
                remaining = remaining.saturating_sub(bytes);
                victims.push((image_id, size_px));
            }
        }

        let evicted_thumbs = victims.len() as u64;
        {
            let mut del =
                tx.prepare_cached("DELETE FROM thumbs WHERE image_id = ?1 AND size_px = ?2")?;
            for (image_id, size_px) in &victims {
                del.execute(params![image_id, size_px])?;
            }
        }

        tx.commit()?;

        Ok(EvictReport {
            evicted_thumbs,
            freed_bytes: current - remaining,
            remaining_bytes: remaining,
        })
    })
}

/// Deletes all cached thumbnails from `index.db` and resets `kv['cache_bytes']` to `0`.
/// Never touches `images`, `folders`, or any sidecar files on disk (REQ-U02-09, AC-U02-07).
///
/// # Errors
/// [`IndexError`] if SQLite fails.
pub fn clear_thumbs(index: &LibraryIndex) -> Result<EvictReport, IndexError> {
    index.write(|c| {
        let tx = c.transaction()?;
        let (count, sum): (i64, i64) = tx.query_row(
            "SELECT COUNT(*), COALESCE(SUM(bytes), 0) FROM thumbs",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        tx.execute("DELETE FROM thumbs", [])?;
        tx.commit()?;
        Ok(EvictReport {
            evicted_thumbs: u64::try_from(count).unwrap_or(0),
            freed_bytes: u64::try_from(sum).unwrap_or(0),
            remaining_bytes: 0,
        })
    })
}

/// Returns current thumbnail cache size, configured limit, and row count (`lib_cache_info`).
///
/// # Errors
/// [`IndexError`] if SQLite fails.
pub fn cache_info(index: &LibraryIndex, limit_bytes: u64) -> Result<CacheInfo, IndexError> {
    index.read(move |c| {
        c.query_row(
            "SELECT COALESCE((SELECT CAST(v AS INTEGER) FROM kv WHERE k = ?1), 0),
                    (SELECT COUNT(*) FROM thumbs)",
            [KV_CACHE_BYTES],
            |r| {
                Ok(CacheInfo {
                    bytes: u64::try_from(r.get::<_, i64>(0)?).unwrap_or(0),
                    limit_bytes,
                    thumbs: u64::try_from(r.get::<_, i64>(1)?).unwrap_or(0),
                })
            },
        )
    })
}

/// Stateful handle over [`LibraryIndex`] that enforces `limit_bytes` with coalesced
/// background LRU eviction (REQ-U02-07/-09).
pub struct ThumbCache {
    index: Arc<LibraryIndex>,
    limit_bytes: Arc<AtomicU64>,
    evicting: Arc<AtomicBool>,
}

impl ThumbCache {
    #[must_use]
    pub fn new(index: Arc<LibraryIndex>, limit_bytes: u64) -> Self {
        Self {
            index,
            limit_bytes: Arc::new(AtomicU64::new(limit_bytes)),
            evicting: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Configured cache limit in bytes.
    #[must_use]
    pub fn limit_bytes(&self) -> u64 {
        self.limit_bytes.load(Ordering::Acquire)
    }

    /// Updates the cache limit in bytes and schedules background LRU eviction if over limit.
    pub fn set_limit_bytes(&self, limit_bytes: u64) {
        self.limit_bytes.store(limit_bytes, Ordering::Release);
        if self
            .index
            .read(read_cache_bytes)
            .is_ok_and(|bytes| bytes > limit_bytes)
        {
            let _ = self.trigger_evict_background();
        }
    }

    /// # Errors
    /// [`IndexError`] if SQLite fails.
    pub fn get(
        &self,
        image_id: &str,
        size: ThumbSizePx,
        key: &ThumbKey,
    ) -> Result<Option<CachedThumbRow>, IndexError> {
        get_thumb(&self.index, image_id, size, key)
    }

    /// # Errors
    /// [`IndexError`] if SQLite fails.
    pub fn has_valid(
        &self,
        image_id: &str,
        size: ThumbSizePx,
        key: &ThumbKey,
    ) -> Result<Option<ThumbSourceKind>, IndexError> {
        has_valid_thumb(&self.index, image_id, size, key)
    }

    /// Writes a thumbnail and schedules background LRU eviction if `cache_bytes > limit_bytes`.
    ///
    /// # Errors
    /// [`IndexError`] if SQLite fails.
    pub fn put(&self, entry: &ThumbWrite<'_>) -> Result<u64, IndexError> {
        self.put_batch(std::slice::from_ref(entry))
    }

    /// Writes a batch of thumbnails and schedules background LRU eviction if over limit.
    ///
    /// # Errors
    /// [`IndexError`] if SQLite fails.
    pub fn put_batch(&self, entries: &[ThumbWrite<'_>]) -> Result<u64, IndexError> {
        self.put_batch_with(entries, |_| Ok(()))
    }

    /// Stores thumbnails and updates their derived image metadata in the same transaction.
    ///
    /// # Errors
    /// Returns an index error if any part of the transaction fails.
    pub fn put_batch_with(
        &self,
        entries: &[ThumbWrite<'_>],
        update: impl FnOnce(&Connection) -> rusqlite::Result<()> + Send + 'static,
    ) -> Result<u64, IndexError> {
        let total = put_thumbs_and_update(&self.index, entries, update)?;
        if total > self.limit_bytes.load(Ordering::Acquire) {
            let _ = self.trigger_evict_background();
        }
        Ok(total)
    }

    /// Spawns at most one background LRU eviction thread at a time. Returns `None` if an
    /// eviction is already running or if thread spawning fails.
    pub fn trigger_evict_background(&self) -> Option<JoinHandle<Result<EvictReport, IndexError>>> {
        if self
            .evicting
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return None;
        }
        let index = Arc::clone(&self.index);
        let limit = Arc::clone(&self.limit_bytes);
        let flag = Arc::clone(&self.evicting);
        match thread::Builder::new()
            .name("library-cache-lru".into())
            .spawn(move || {
                let mut total = EvictReport::default();
                loop {
                    let current_limit = limit.load(Ordering::Acquire);
                    let result = evict_lru(&index, current_limit);
                    flag.store(false, Ordering::Release);
                    let report = result.inspect_err(|err| {
                        tracing::warn!(error = %err, "background thumbnail LRU eviction failed");
                    })?;
                    total.evicted_thumbs += report.evicted_thumbs;
                    total.freed_bytes += report.freed_bytes;
                    total.remaining_bytes = report.remaining_bytes;
                    // Puts that observed the flag set before it was cleared are
                    // visible in this read. Later puts can schedule their own pass.
                    let latest_limit = limit.load(Ordering::Acquire);
                    if index.read(read_cache_bytes)? <= latest_limit
                        || flag.swap(true, Ordering::AcqRel)
                    {
                        return Ok(total);
                    }
                }
            }) {
            Ok(handle) => Some(handle),
            Err(err) => {
                self.evicting.store(false, Ordering::Release);
                tracing::warn!(error = %err, "failed to spawn background LRU thread");
                None
            }
        }
    }

    /// # Errors
    /// [`IndexError`] if SQLite fails.
    pub fn evict_now(&self) -> Result<EvictReport, IndexError> {
        evict_lru(&self.index, self.limit_bytes.load(Ordering::Acquire))
    }

    /// # Errors
    /// [`IndexError`] if SQLite fails.
    pub fn clear(&self) -> Result<EvictReport, IndexError> {
        clear_thumbs(&self.index)
    }

    /// # Errors
    /// [`IndexError`] if SQLite fails.
    pub fn info(&self) -> Result<CacheInfo, IndexError> {
        cache_info(&self.index, self.limit_bytes.load(Ordering::Acquire))
    }
}
