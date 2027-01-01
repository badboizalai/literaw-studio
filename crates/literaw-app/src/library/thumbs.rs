//! `ThumbnailService`: priority worker pool, cache lookup/storage in `index.db`,
//! half-size fallback, crash isolation (`crash_marked`), and `lib://thumb-ready` events
//! (SPEC-U02 REQ-U02-04/-05/-06/-07/-21).

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use literaw_core::settings::Settings;
use literaw_io::library::{
    CacheInfo, DEFAULT_CACHE_LIMIT_BYTES, EvictReport, IndexError, LibraryIndex, ThumbCache,
    ThumbKey, ThumbSizePx, ThumbSourceKind, ThumbWrite,
};
use rusqlite::{OptionalExtension, params};
use tokio_util::sync::CancellationToken;

use crate::ipc::error::ErrorCode;
use crate::library::queue::{
    EnqueueOutcome, QueuedJob, ThumbJobKey, ThumbPriority, ThumbQueue, ThumbRequest,
};
use crate::library::thumb_source::{
    EncodedThumb, GeneratedThumbs, HalfSizeFallback, ThumbOrigin, ThumbSource, ThumbSourceError,
    default_pool_size,
};
use crate::library::{ImageKind, LibThumbReady, LibrarySink, ThumbSize};

/// Minimum allowed `settings.cache.thumbs_max_gb` (REQ-U02-09, CHG-009).
pub const MIN_THUMBS_MAX_GB: f32 = 1.0;
/// Maximum allowed `settings.cache.thumbs_max_gb` (REQ-U02-09, CHG-009).
pub const MAX_THUMBS_MAX_GB: f32 = 50.0;

/// Converts `settings.cache.thumbs_max_gb` (1..=50 GiB, default 2 GiB) into a byte limit
/// for thumbnail LRU eviction (REQ-U02-09, CHG-009).
#[must_use]
pub fn thumb_cache_limit_bytes(thumbs_max_gb: f32) -> u64 {
    if !thumbs_max_gb.is_finite() {
        return DEFAULT_CACHE_LIMIT_BYTES;
    }
    let gb = f64::from(thumbs_max_gb.clamp(MIN_THUMBS_MAX_GB, MAX_THUMBS_MAX_GB));
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    let bytes = (gb * (1u64 << 30) as f64).round() as u64;
    bytes
}

/// Errors from direct [`ThumbnailService`] cache queries. Never carry file paths.
#[derive(Debug, thiserror::Error)]
pub enum ThumbServiceError {
    #[error(transparent)]
    Index(#[from] IndexError),
}

/// Configuration for [`ThumbnailService`].
#[derive(Debug, Clone, Copy)]
pub struct ThumbServiceConfig {
    /// Background worker threads driving thumbnail jobs.
    pub workers: usize,
    /// Approximate number of tiles per viewport screen (used for ±2 screen near band).
    pub screen_tiles: usize,
}

impl Default for ThumbServiceConfig {
    fn default() -> Self {
        Self {
            workers: default_pool_size(),
            screen_tiles: 40,
        }
    }
}

/// Valid cached thumbnail fetched from `index.db`.
#[derive(Debug, Clone)]
pub struct CachedThumb {
    pub jpeg: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub etag: String,
    pub origin: ThumbOrigin,
}

/// What the `literaw://` handler needs to know about a known image.
#[derive(Debug, Clone)]
pub struct ImageState {
    pub folder_id: String,
    pub kind: ImageKind,
    pub src_size: i64,
    pub src_mtime: i64,
    pub error_code: Option<String>,
}

/// Runtime counters for diagnostics and tests.
#[derive(Debug, Clone, Copy, Default)]
pub struct ThumbStats {
    pub cache_hits: u64,
    pub generated: u64,
    pub errors: u64,
    pub crashes: u64,
    pub restarts: u64,
    pub pending: usize,
    pub in_flight: usize,
}

#[derive(Default)]
struct Counters {
    cache_hits: AtomicU64,
    generated: AtomicU64,
    errors: AtomicU64,
    crashes: AtomicU64,
}

struct ImageRow {
    path: PathBuf,
    folder_id: String,
    error_code: Option<String>,
    kind: ImageKind,
    src_size: i64,
    src_mtime: i64,
    crash_marked: bool,
    edited_hash: Option<Vec<u8>>,
}

struct WorkerCtx {
    index: Arc<LibraryIndex>,
    cache: Arc<ThumbCache>,
    queue: Arc<ThumbQueue>,
    source: Arc<dyn ThumbSource>,
    fallback: Option<Arc<dyn HalfSizeFallback>>,
    sink: Arc<dyn LibrarySink>,
    counters: Arc<Counters>,
}

struct FinishGuard<'a> {
    queue: &'a ThumbQueue,
    key: &'a ThumbJobKey,
}

impl Drop for FinishGuard<'_> {
    fn drop(&mut self) {
        self.queue.finish(self.key);
    }
}

/// Computes the 16-hex ETag for a cached thumbnail (`contracts/thumb-protocol.md` §1):
/// `blake3(src_size || src_mtime || sidecar_hash? || source)[..16]`.
#[must_use]
pub fn compute_etag(
    src_size: i64,
    src_mtime: i64,
    sidecar_hash: Option<&[u8]>,
    origin: ThumbOrigin,
) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&src_size.to_le_bytes());
    hasher.update(&src_mtime.to_le_bytes());
    if let Some(sh) = sidecar_hash {
        hasher.update(&[1u8]);
        hasher.update(sh);
    } else {
        hasher.update(&[0u8]);
    }
    hasher.update(origin.as_str().as_bytes());
    let hex = hasher.finalize().to_hex();
    hex[..16].to_owned()
}

const fn to_size_px(size: ThumbSize) -> ThumbSizePx {
    match size {
        ThumbSize::S256 => ThumbSizePx::S256,
        ThumbSize::S1024 => ThumbSizePx::S1024,
    }
}

const fn to_source_kind(origin: ThumbOrigin) -> ThumbSourceKind {
    match origin {
        ThumbOrigin::Embedded => ThumbSourceKind::Embedded,
        ThumbOrigin::HalfSize => ThumbSourceKind::HalfSize,
        ThumbOrigin::Edited => ThumbSourceKind::Edited,
    }
}

const fn from_source_kind(kind: ThumbSourceKind) -> ThumbOrigin {
    match kind {
        ThumbSourceKind::Embedded => ThumbOrigin::Embedded,
        ThumbSourceKind::HalfSize => ThumbOrigin::HalfSize,
        ThumbSourceKind::Edited => ThumbOrigin::Edited,
    }
}

const fn sibling_size(size: ThumbSize) -> ThumbSize {
    match size {
        ThumbSize::S256 => ThumbSize::S1024,
        ThumbSize::S1024 => ThumbSize::S256,
    }
}

fn parse_kind(kind: &str) -> ImageKind {
    match kind {
        "jpeg" => ImageKind::Jpeg,
        "tiff" => ImageKind::Tiff,
        "png" => ImageKind::Png,
        _ => ImageKind::Raw,
    }
}

/// Background thumbnail scheduling and caching service.
pub struct ThumbnailService {
    index: Arc<LibraryIndex>,
    cache: Arc<ThumbCache>,
    queue: Arc<ThumbQueue>,
    source: Arc<dyn ThumbSource>,
    counters: Arc<Counters>,
    screen_tiles: usize,
    workers: Mutex<Vec<JoinHandle<()>>>,
}

impl ThumbnailService {
    /// Creates a new service without a half-size fallback.
    #[must_use]
    pub fn new(
        index: Arc<LibraryIndex>,
        source: Arc<dyn ThumbSource>,
        sink: Arc<dyn LibrarySink>,
        config: ThumbServiceConfig,
    ) -> Self {
        Self::with_fallback(index, source, None, sink, config)
    }

    /// Creates a new service with an optional half-size fallback for RAWs lacking embedded JPEGs.
    #[must_use]
    pub fn with_fallback(
        index: Arc<LibraryIndex>,
        source: Arc<dyn ThumbSource>,
        fallback: Option<Arc<dyn HalfSizeFallback>>,
        sink: Arc<dyn LibrarySink>,
        config: ThumbServiceConfig,
    ) -> Self {
        // REQ-U02-21 / index.sql: crash_marked is session-scoped and resets at startup.
        if let Err(err) = index.write(|c| {
            c.execute(
                "UPDATE images SET crash_marked = 0 WHERE crash_marked != 0",
                [],
            )
        }) {
            tracing::warn!(error = %err, "failed to reset crash_marked on startup");
        }

        let cache = Arc::new(ThumbCache::new(
            Arc::clone(&index),
            DEFAULT_CACHE_LIMIT_BYTES,
        ));
        let queue = Arc::new(ThumbQueue::new());
        let counters = Arc::new(Counters::default());
        let shared = Arc::new(WorkerCtx {
            index: Arc::clone(&index),
            cache: Arc::clone(&cache),
            queue: Arc::clone(&queue),
            source: Arc::clone(&source),
            fallback,
            sink,
            counters: Arc::clone(&counters),
        });
        let worker_count = config.workers.max(1);
        let mut handles = Vec::with_capacity(worker_count);

        for i in 0..worker_count {
            let ctx = Arc::clone(&shared);
            match thread::Builder::new()
                .name(format!("library-thumb-{i}"))
                .spawn(move || worker_loop(&ctx))
            {
                Ok(handle) => handles.push(handle),
                Err(err) => {
                    tracing::error!(error = %err, "failed to spawn thumbnail worker thread");
                }
            }
        }

        Self {
            index,
            cache,
            queue,
            source,
            counters,
            screen_tiles: config.screen_tiles.max(1),
            workers: Mutex::new(handles),
        }
    }

    /// Configured thumbnail cache limit in bytes (REQ-U02-09).
    #[must_use]
    pub fn cache_limit_bytes(&self) -> u64 {
        self.cache.limit_bytes()
    }

    /// Updates the thumbnail cache limit in bytes and triggers background LRU eviction if
    /// current usage exceeds the new limit (REQ-U02-09).
    pub fn set_cache_limit_bytes(&self, limit_bytes: u64) {
        self.cache.set_limit_bytes(limit_bytes);
    }

    /// Applies `settings.cache.thumbs_max_gb` without a restart (REQ-U02-09, CHG-009).
    pub fn apply_settings(&self, settings: &Settings) {
        self.set_cache_limit_bytes(thumb_cache_limit_bytes(settings.cache.thumbs_max_gb));
    }

    /// Runs LRU eviction immediately against the configured cache limit.
    ///
    /// # Errors
    /// [`ThumbServiceError::Index`] if SQLite fails.
    pub fn evict_now(&self) -> Result<EvictReport, ThumbServiceError> {
        Ok(self.cache.evict_now()?)
    }

    /// Current cached bytes, configured limit, and thumbnail count.
    ///
    /// # Errors
    /// [`ThumbServiceError::Index`] if SQLite fails.
    pub fn cache_info(&self) -> Result<CacheInfo, ThumbServiceError> {
        Ok(self.cache.info()?)
    }

    /// Enqueues a single thumbnail request.
    pub fn enqueue(&self, req: ThumbRequest) -> EnqueueOutcome {
        self.queue.enqueue(req)
    }

    /// Enqueues a folder's `(imageId, index)` items with priorities derived from the initial
    /// visible range `[first_visible, last_visible]`.
    pub fn enqueue_folder(
        &self,
        folder_id: &str,
        items: &[(String, usize)],
        size: ThumbSize,
        first_visible: usize,
        last_visible: usize,
    ) {
        let (lo, hi) = if first_visible <= last_visible {
            (first_visible, last_visible)
        } else {
            (last_visible, first_visible)
        };
        let near_margin = self.screen_tiles.saturating_mul(2);
        let near_lo = lo.saturating_sub(near_margin);
        let near_hi = hi.saturating_add(near_margin);

        for (image_id, idx) in items {
            let priority = if (lo..=hi).contains(idx) {
                ThumbPriority::Visible
            } else if (near_lo..=near_hi).contains(idx) {
                ThumbPriority::Near
            } else {
                ThumbPriority::Background
            };
            self.queue.enqueue(ThumbRequest {
                image_id: image_id.clone(),
                folder_id: folder_id.to_owned(),
                size,
                priority,
                index: Some(*idx),
            });
        }
    }

    /// Updates priorities in `folder_id` as the user scrolls (`lib_set_viewport`, REQ-U02-04).
    pub fn set_viewport(&self, folder_id: &str, first_index: usize, last_index: usize) {
        self.queue
            .update_viewport(folder_id, first_index, last_index, self.screen_tiles);
    }

    /// Cancels all pending and in-flight jobs for `folder_id`.
    pub fn cancel_folder(&self, folder_id: &str) -> usize {
        self.queue.cancel_folder(folder_id)
    }

    /// Cancels all folders other than `new_folder_id` (REQ-U02-04: ≤ 200 ms).
    pub fn switch_folder(&self, new_folder_id: &str) -> usize {
        self.queue.switch_folder(new_folder_id)
    }

    /// Fetches a valid cached thumbnail from `index.db` (returns `None` on cache miss or
    /// invalidated `src_size`/`src_mtime`, REQ-U02-07).
    ///
    /// # Errors
    /// [`ThumbServiceError::Index`] if SQLite fails.
    pub fn get_cached(
        &self,
        image_id: &str,
        size: ThumbSize,
    ) -> Result<Option<CachedThumb>, ThumbServiceError> {
        let id = image_id.to_owned();
        let stamp = self.index.read(move |c| {
            c.query_row(
                "SELECT src_size, src_mtime, CASE WHEN edited THEN sidecar_hash END
                   FROM images WHERE id = ?1",
                [id],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get(2)?)),
            )
            .optional()
        })?;
        let Some((src_size, src_mtime, edited_hash)) = stamp else {
            return Ok(None);
        };
        let mut row = None;
        for key in thumb_keys(src_size, src_mtime, edited_hash) {
            row = self.cache.get(image_id, to_size_px(size), &key)?;
            if row.is_some() {
                break;
            }
        }
        let Some(row) = row else {
            return Ok(None);
        };
        let origin = from_source_kind(row.source);
        let etag = compute_etag(
            row.src_size,
            row.src_mtime,
            row.sidecar_hash.as_deref(),
            origin,
        );
        Ok(Some(CachedThumb {
            jpeg: row.data,
            width: row.width,
            height: row.height,
            etag,
            origin,
        }))
    }

    /// `None` for an unknown `image_id` (or an unreadable index, which is logged).
    #[must_use]
    pub fn image_state(&self, image_id: &str) -> Option<ImageState> {
        load_image_row(&self.index, image_id).map(|row| ImageState {
            folder_id: row.folder_id,
            kind: row.kind,
            src_size: row.src_size,
            src_mtime: row.src_mtime,
            error_code: row.error_code,
        })
    }

    /// Loupe preview with long edge ≤ `edge`, decoded now by the isolated [`ThumbSource`].
    /// `None` for an unknown `image_id`. Blocks: call off the main thread.
    #[must_use]
    pub fn preview(&self, image_id: &str, edge: u32) -> Option<Result<EncodedThumb, ErrorCode>> {
        let row = load_image_row(&self.index, image_id)?;
        // REQ-U02-21: never retry a crash-marked image in the same session.
        if row.crash_marked {
            return Some(Err(ErrorCode::DecodeCorrupt));
        }
        let cancel = CancellationToken::new();
        Some(
            self.source
                .preview(&row.path, row.kind, edge, &cancel)
                .map_err(|err| {
                    if matches!(err, ThumbSourceError::DecoderCrashed) {
                        self.counters.crashes.fetch_add(1, Ordering::Relaxed);
                        mark_error(&self.index, image_id, ErrorCode::DecodeCorrupt, true);
                    }
                    err.error_code()
                }),
        )
    }

    /// Waits up to `timeout` until all queued and in-flight jobs finish.
    #[must_use]
    pub fn wait_idle(&self, timeout: Duration) -> bool {
        self.queue.wait_idle(timeout)
    }

    /// Returns a snapshot of service counters.
    #[must_use]
    pub fn stats(&self) -> ThumbStats {
        ThumbStats {
            cache_hits: self.counters.cache_hits.load(Ordering::Relaxed),
            generated: self.counters.generated.load(Ordering::Relaxed),
            errors: self.counters.errors.load(Ordering::Relaxed),
            crashes: self.counters.crashes.load(Ordering::Relaxed),
            restarts: self.source.restart_count(),
            pending: self.queue.pending_len(),
            in_flight: self.queue.in_flight_len(),
        }
    }

    /// Stops all worker threads cleanly.
    pub fn shutdown(&self) {
        self.queue.shutdown();
        let handles: Vec<JoinHandle<()>> = self
            .workers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .drain(..)
            .collect();
        for h in handles {
            let _ = h.join();
        }
    }
}

impl Drop for ThumbnailService {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn worker_loop(ctx: &WorkerCtx) {
    while let Some(job) = ctx.queue.pop_blocking() {
        let _guard = FinishGuard {
            queue: &ctx.queue,
            key: &job.key,
        };
        process_job(ctx, &job);
    }
}

fn process_job(ctx: &WorkerCtx, job: &QueuedJob) {
    if job.token.is_cancelled() {
        return;
    }

    let Some(row) = load_image_row(&ctx.index, &job.key.image_id) else {
        return;
    };
    // REQ-U02-21: never retry a crash-marked image in the same session.
    if row.crash_marked {
        return;
    }

    if let Some(etag) = check_cache_hit(&ctx.cache, &job.key.image_id, job.key.size, &row) {
        ctx.counters.cache_hits.fetch_add(1, Ordering::Relaxed);
        ctx.sink.thumb_ready(LibThumbReady {
            image_id: job.key.image_id.clone(),
            size: job.key.size,
            etag,
        });
        return;
    }

    if job.token.is_cancelled() {
        return;
    }

    let generated = match ctx.source.generate(&row.path, row.kind, &job.token) {
        Ok(thumbs) => Ok(thumbs),
        Err(ThumbSourceError::NoEmbeddedPreview) => {
            if let Some(fb) = &ctx.fallback {
                if job.token.is_cancelled() {
                    return;
                }
                fb.render_half_size(&row.path, &job.token)
            } else {
                Err(ThumbSourceError::NoEmbeddedPreview)
            }
        }
        Err(err) => Err(err),
    };

    match generated {
        Ok(thumbs) => {
            if job.token.is_cancelled() {
                return;
            }
            // An edited render stored while this job decoded must not be overwritten.
            if let Some(etag) = load_image_row(&ctx.index, &job.key.image_id)
                .and_then(|now| check_cache_hit(&ctx.cache, &job.key.image_id, job.key.size, &now))
            {
                ctx.sink.thumb_ready(LibThumbReady {
                    image_id: job.key.image_id.clone(),
                    size: job.key.size,
                    etag,
                });
                return;
            }
            if store_thumbs(&ctx.cache, &job.key.image_id, &row, &thumbs).is_err() {
                return;
            }
            // Both 256 and 1024 were produced in one pass, so drop any pending sibling request.
            let sibling = ThumbJobKey::new(job.key.image_id.clone(), sibling_size(job.key.size));
            ctx.queue.remove_pending(&sibling);

            let etag = compute_etag(row.src_size, row.src_mtime, None, thumbs.origin);
            ctx.counters.generated.fetch_add(1, Ordering::Relaxed);
            ctx.sink.thumb_ready(LibThumbReady {
                image_id: job.key.image_id.clone(),
                size: ThumbSize::S256,
                etag: etag.clone(),
            });
            ctx.sink.thumb_ready(LibThumbReady {
                image_id: job.key.image_id.clone(),
                size: ThumbSize::S1024,
                etag,
            });
        }
        Err(ThumbSourceError::Cancelled) => {}
        Err(ThumbSourceError::DecoderCrashed) => {
            ctx.counters.crashes.fetch_add(1, Ordering::Relaxed);
            mark_error(
                &ctx.index,
                &job.key.image_id,
                ErrorCode::DecodeCorrupt,
                true,
            );
            tracing::warn!(
                image_id = %job.key.image_id,
                "thumbnail decoder crashed; image marked crash_marked=1"
            );
        }
        Err(err) => {
            let code = err.error_code();
            ctx.counters.errors.fetch_add(1, Ordering::Relaxed);
            mark_error(&ctx.index, &job.key.image_id, code, false);
            tracing::debug!(
                image_id = %job.key.image_id,
                error_code = code.as_str(),
                "thumbnail generation failed"
            );
        }
    }
}

fn load_image_row(index: &LibraryIndex, image_id: &str) -> Option<ImageRow> {
    let id = image_id.to_owned();
    let res = index.read(move |c| {
        c.query_row(
            "SELECT f.path, i.filename, i.kind, i.src_size, i.src_mtime, i.crash_marked,
                    i.folder_id, i.error_code, CASE WHEN i.edited THEN i.sidecar_hash END
               FROM images i
               JOIN folders f ON f.id = i.folder_id
              WHERE i.id = ?1",
            [id],
            |r| {
                let folder_path: String = r.get(0)?;
                let filename: String = r.get(1)?;
                let kind: String = r.get(2)?;
                Ok(ImageRow {
                    path: PathBuf::from(folder_path).join(filename),
                    kind: parse_kind(&kind),
                    src_size: r.get(3)?,
                    src_mtime: r.get(4)?,
                    crash_marked: r.get::<_, i64>(5)? != 0,
                    folder_id: r.get(6)?,
                    error_code: r.get(7)?,
                    edited_hash: r.get(8)?,
                })
            },
        )
        .optional()
    });
    match res {
        Ok(row) => row,
        Err(err) => {
            tracing::warn!(image_id = %image_id, error = %err, "failed to load image row");
            None
        }
    }
}

fn check_cache_hit(
    cache: &ThumbCache,
    image_id: &str,
    size: ThumbSize,
    row: &ImageRow,
) -> Option<String> {
    thumb_keys(row.src_size, row.src_mtime, row.edited_hash.clone()).find_map(|key| {
        let kind = cache.has_valid(image_id, to_size_px(size), &key).ok()??;
        Some(compute_etag(
            row.src_size,
            row.src_mtime,
            key.sidecar_hash.as_deref(),
            from_source_kind(kind),
        ))
    })
}

/// The edited render of the current sidecar wins over the embedded picture (REQ-U02-25).
fn thumb_keys(
    src_size: i64,
    src_mtime: i64,
    edited_hash: Option<Vec<u8>>,
) -> impl Iterator<Item = ThumbKey> {
    edited_hash
        .map(|hash| ThumbKey::edited(src_size, src_mtime, hash))
        .into_iter()
        .chain([ThumbKey::embedded(src_size, src_mtime)])
}

fn store_thumbs(
    cache: &ThumbCache,
    image_id: &str,
    row: &ImageRow,
    thumbs: &GeneratedThumbs,
) -> Result<(), IndexError> {
    let key = ThumbKey::embedded(row.src_size, row.src_mtime);
    let source = to_source_kind(thumbs.origin);
    let id = image_id.to_owned();
    let src_w = thumbs.source_width;
    let src_h = thumbs.source_height;
    let orientation = i64::from(thumbs.orientation);
    let (src_size, src_mtime) = (row.src_size, row.src_mtime);
    cache.put_batch_with(
        &[
            ThumbWrite {
                image_id,
                size: ThumbSizePx::S256,
                key: &key,
                source,
                width: thumbs.small.width,
                height: thumbs.small.height,
                jpeg: &thumbs.small.jpeg,
            },
            ThumbWrite {
                image_id,
                size: ThumbSizePx::S1024,
                key: &key,
                source,
                width: thumbs.large.width,
                height: thumbs.large.height,
                jpeg: &thumbs.large.jpeg,
            },
        ],
        move |c| {
            c.execute(
                "UPDATE images
                SET width = ?2, height = ?3, orientation = ?4, error_code = NULL
              WHERE id = ?1 AND src_size = ?5 AND src_mtime = ?6",
                params![id, src_w, src_h, orientation, src_size, src_mtime],
            )?;
            Ok(())
        },
    )?;
    Ok(())
}

fn mark_error(index: &LibraryIndex, image_id: &str, code: ErrorCode, crash_marked: bool) {
    let id = image_id.to_owned();
    let code_str = code.as_str().to_owned();
    let crash = i64::from(crash_marked);
    let _ = index.write(move |c| {
        c.execute(
            "UPDATE images SET error_code = ?2, crash_marked = CASE WHEN ?3 != 0 THEN 1 ELSE crash_marked END WHERE id = ?1",
            params![id, code_str, crash],
        )
    });
}
