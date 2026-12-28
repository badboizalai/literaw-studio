//! `cache_stats` and `app_clear_cache` (SPEC-U09 REQ-U09-15..17, DEC-114).
//!
//! The caches are the thumbnails (U02), the AI results (M02) and `temp/`. Models, presets,
//! sidecars and settings are not caches and are never touched.

use std::fs;
use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use literaw_core::settings::{Settings, SettingsStore};
use serde::{Deserialize, Serialize};
use serde_json::json;
use specta::Type;

use super::ai::AiState;
use super::error::{ErrorCode, IpcError};
use super::guard::ipc_guard;
use super::jobs::{JobHandle, JobId, JobKind, JobRegistry};
use crate::library::Library;

/// How long a scan answers `cache_stats`, so that the call after `job://done` starts no new one.
const SCAN_FRESH: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum CacheKind {
    Thumbs,
    Ai,
    Temp,
}

/// `app_clear_cache.kind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum ClearKind {
    Thumbs,
    Ai,
    Temp,
    All,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CacheStat {
    pub kind: CacheKind,
    /// MiB, rounded up (DEC-162).
    pub used_mb: u32,
    /// `None` for the temp files.
    pub limit_mb: Option<u32>,
    pub items: u32,
    pub dir: String,
}

#[derive(Debug, Clone, Copy, Default)]
struct Usage {
    bytes: u64,
    items: u64,
}

#[derive(Default)]
struct Scan {
    ai: Usage,
    temp: Usage,
    at: Option<Instant>,
    running: bool,
    /// Bumped by every clear, so that a scan overlapping it is thrown away.
    generation: u64,
}

/// Result of the last background scan.
#[derive(Default)]
pub struct StorageState(Mutex<Scan>);

impl StorageState {
    fn lock(&self) -> MutexGuard<'_, Scan> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn invalidate(&self) {
        let mut scan = self.lock();
        scan.generation += 1;
        scan.at = None;
        scan.temp = Usage::default();
    }
}

fn mib(bytes: u64) -> u32 {
    u32::try_from(bytes.div_ceil(1 << 20)).unwrap_or(u32::MAX)
}

/// Returns the estimate at once and, unless a recent scan exists, starts a `cache.scan` job.
///
/// # Errors
/// `E_UNKNOWN` if the library index fails.
pub fn stats(
    state: &Arc<StorageState>,
    library: &Library,
    ai: &AiState,
    settings: &Settings,
    jobs: &JobRegistry,
) -> Result<Vec<CacheStat>, IpcError> {
    let thumbs = library.cache_info()?;
    let cache = ai.data_dir().join("cache");
    let temp_dir = ai.data_dir().join("temp");

    let (ai_used, temp_used, start) = {
        let mut scan = state.lock();
        let fresh = scan.at.is_some_and(|at| at.elapsed() < SCAN_FRESH);
        let ai_used = if fresh { scan.ai } else { ai_counter(library) };
        let start = (!fresh && !scan.running).then_some(scan.generation);
        scan.running |= start.is_some();
        (ai_used, scan.temp, start)
    };
    if let Some(generation) = start {
        spawn_scan(
            Arc::clone(state),
            jobs.start(JobKind::CacheScan),
            ai.data_dir(),
            generation,
        );
    }

    let entry = |kind, usage: Usage, limit_mb, dir: &Path| CacheStat {
        kind,
        used_mb: mib(usage.bytes),
        limit_mb,
        items: u32::try_from(usage.items).unwrap_or(u32::MAX),
        dir: dir.to_string_lossy().into_owned(),
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    // byte count and 1..=50 GB
    let (thumb_bytes, thumb_limit) = (
        thumbs.bytes as u64,
        (settings.cache.thumbs_max_gb * 1024.0).round() as u32,
    );
    Ok(vec![
        entry(
            CacheKind::Thumbs,
            Usage {
                bytes: thumb_bytes,
                items: thumbs.thumbs.into(),
            },
            Some(thumb_limit),
            &cache,
        ),
        entry(
            CacheKind::Ai,
            ai_used,
            Some(settings.cache.ai_max_mb),
            &cache.join("ai"),
        ),
        entry(CacheKind::Temp, temp_used, None, &temp_dir),
    ])
}

/// The `ai_cache` table of the shared index; empty until the first result is stored.
fn ai_counter(library: &Library) -> Usage {
    library
        .index()
        .read(|c| {
            c.query_row(
                "SELECT COALESCE(SUM(bytes), 0), COUNT(*) FROM ai_cache",
                [],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
            )
        })
        .map_or_else(
            |_| Usage::default(),
            |(bytes, items)| Usage {
                bytes: u64::try_from(bytes).unwrap_or(0),
                items: u64::try_from(items).unwrap_or(0),
            },
        )
}

fn spawn_scan(state: Arc<StorageState>, job: JobHandle, data_dir: &Path, generation: u64) {
    let data_dir = data_dir.to_owned();
    tauri::async_runtime::spawn_blocking(move || {
        let ai = measure(&data_dir.join("cache").join("ai"));
        let temp = measure(&data_dir.join("temp"));
        {
            let mut scan = state.lock();
            scan.running = false;
            if scan.generation == generation {
                (scan.ai, scan.temp) = (ai, temp);
                scan.at = Some(Instant::now());
            }
        }
        job.done(json!({ "kind": "cache.scan" }));
    });
}

/// Files under `dir`; links are not followed, unreadable entries are skipped.
fn measure(dir: &Path) -> Usage {
    let mut total = Usage::default();
    let Ok(entries) = fs::read_dir(dir) else {
        return total;
    };
    for entry in entries.flatten() {
        match entry.file_type() {
            Ok(t) if t.is_dir() => {
                let sub = measure(&entry.path());
                total.bytes += sub.bytes;
                total.items += sub.items;
            }
            Ok(t) if t.is_file() => {
                total.bytes += entry.metadata().map_or(0, |m| m.len());
                total.items += 1;
            }
            _ => {}
        }
    }
    total
}

/// Empties `dir` but keeps it; returns the bytes freed. A link is removed, never followed, and a
/// file still in use stays.
fn empty_dir(dir: &Path) -> u64 {
    // `dir` itself being a link would delete someone else's files.
    if !fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir()) {
        return 0;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut freed = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        let removed = match entry.file_type() {
            Ok(t) if t.is_dir() => {
                freed += empty_dir(&path);
                fs::remove_dir(&path)
            }
            Ok(t) => {
                let len = if t.is_file() {
                    entry.metadata().map_or(0, |m| m.len())
                } else {
                    0
                };
                // A Windows directory link needs `remove_dir`.
                fs::remove_file(&path)
                    .or_else(|_| fs::remove_dir(&path))
                    .map(|()| freed += len)
            }
            Err(e) => Err(e),
        };
        if let Err(e) = removed
            && e.kind() != io::ErrorKind::NotFound
        {
            tracing::warn!(kind = ?e.kind(), "temp file not removed");
        }
    }
    freed
}

/// Starts the `cache.clear` job; `job://done` carries `{freedBytes}`.
#[must_use]
pub fn clear(
    state: &Arc<StorageState>,
    library: &Library,
    ai: &Arc<AiState>,
    jobs: &JobRegistry,
    kind: ClearKind,
) -> JobId {
    let job = jobs.start(JobKind::CacheClear);
    let id = job.id().clone();
    let (state, library, ai) = (Arc::clone(state), library.clone(), Arc::clone(ai));
    tauri::async_runtime::spawn_blocking(move || {
        let result = clear_now(&library, &ai, kind);
        state.invalidate();
        match result {
            Ok(freed) => job.done(json!({ "freedBytes": freed })),
            Err(e) => job.fail(e),
        }
    });
    id
}

fn clear_now(library: &Library, ai: &AiState, kind: ClearKind) -> Result<u64, IpcError> {
    let wanted = |k| kind == k || kind == ClearKind::All;
    let mut freed = 0;
    if wanted(ClearKind::Thumbs) {
        freed += library.clear_thumb_cache()?;
    }
    if wanted(ClearKind::Ai) {
        freed += ai.purge_cache_bytes()?;
    }
    if wanted(ClearKind::Temp) {
        freed += empty_dir(&ai.data_dir().join("temp"));
    }
    Ok(freed)
}

/// Size, limit and item count of each cache (REQ-U09-15).
///
/// # Errors
/// `E_UNKNOWN` if the library index fails.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri deserializes the arguments by value.
pub async fn cache_stats(
    state: tauri::State<'_, Arc<StorageState>>,
    library: tauri::State<'_, Library>,
    ai: tauri::State<'_, Arc<AiState>>,
    settings: tauri::State<'_, Arc<SettingsStore>>,
    jobs: tauri::State<'_, JobRegistry>,
) -> Result<Vec<CacheStat>, IpcError> {
    let state = Arc::clone(state.inner());
    let library = library.inner().clone();
    let ai = Arc::clone(ai.inner());
    let settings = settings.get();
    let jobs = jobs.inner().clone();
    ipc_guard("cache_stats", || async move {
        tauri::async_runtime::spawn_blocking(move || stats(&state, &library, &ai, &settings, &jobs))
            .await
            .map_err(|_| IpcError::new(ErrorCode::Unknown))?
    })
    .await
}

/// Clears one cache, or all of them, as a background job (REQ-U09-17).
///
/// # Errors
/// Failures arrive as `job://failed`.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri deserializes the arguments by value.
pub async fn app_clear_cache(
    state: tauri::State<'_, Arc<StorageState>>,
    library: tauri::State<'_, Library>,
    ai: tauri::State<'_, Arc<AiState>>,
    jobs: tauri::State<'_, JobRegistry>,
    kind: ClearKind,
) -> Result<JobId, IpcError> {
    ipc_guard("app_clear_cache", || async {
        Ok::<JobId, IpcError>(clear(&state, &library, &ai, &jobs, kind))
    })
    .await
}
