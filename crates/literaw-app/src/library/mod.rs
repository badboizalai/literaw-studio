//! Library host logic behind the `lib_*` commands (SPEC-U02 §2). Paths go to the UI
//! only through `FolderNode.path`; never into logs, events or errors (REQ-U02-26).

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use literaw_io::library::{
    DEFAULT_CACHE_LIMIT_BYTES, IndexError, LibraryIndex, ScanError, cache_info, clear_thumbs,
    folder_id, image_id, kind_of, normalize, scan_folder,
};
use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Runtime};
use tauri_specta::Event;

use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::events::emit_checked;
use crate::ipc::jobs::{JobHandle, JobId};

pub mod meta_ops;
pub mod queue;
pub mod thumb_source;
pub mod thumbs;
pub mod undo;

/// Contract maximum of `lib_list_images.limit`.
pub const MAX_PAGE: u32 = 500;
const MAX_SUMMARY_IDS: usize = 200;
/// Longer id lists are cut and reported as `bulk` (16 KB event limit).
const MAX_CHANGED_IDS: usize = 200;
/// Room left under the 64 KB command limit for the envelope.
const RESPONSE_BUDGET: usize = 60_000;
const MAX_RECENT: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum ImageKind {
    Raw,
    Jpeg,
    Tiff,
    Png,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Flag {
    Pick,
    Reject,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum ColorLabel {
    Red,
    Yellow,
    Green,
    Blue,
    Purple,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
pub enum ThumbSize {
    #[serde(rename = "256")]
    S256,
    #[serde(rename = "1024")]
    S1024,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ImageSummary {
    pub image_id: String,
    pub filename: String,
    pub kind: ImageKind,
    pub w: Option<u32>,
    pub h: Option<u32>,
    pub rating: u8,
    pub flag: Option<Flag>,
    pub label: Option<ColorLabel>,
    pub has_sidecar: bool,
    pub edited: bool,
    /// Unix milliseconds.
    pub capture_time: Option<f64>,
    pub capture_time_estimated: bool,
    pub camera: Option<String>,
    pub iso: Option<u32>,
    pub thumb_etag: Option<String>,
    pub error_code: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ImagePage {
    pub items: Vec<ImageSummary>,
    pub total: u32,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct FolderNode {
    pub folder_id: String,
    pub path: String,
    pub name: String,
    pub image_count: u32,
    pub offline: bool,
    pub children: Vec<FolderNode>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LibFilter {
    pub min_rating: Option<u8>,
    pub exact_rating: Option<u8>,
    /// `Some(None)` = no flag.
    pub flag: Option<Option<Flag>>,
    pub labels: Option<Vec<ColorLabel>>,
    pub edited: Option<bool>,
    pub kinds: Option<Vec<ImageKind>>,
    pub iso_min: Option<u32>,
    pub iso_max: Option<u32>,
    pub camera: Option<String>,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum SortBy {
    Name,
    CaptureTime,
    ModifiedTime,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LibSort {
    pub by: SortBy,
    pub desc: bool,
}

/// Result of `lib_pick_folder`; the only other place a path reaches the UI.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PickedFolder {
    pub folder_id: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct OpenedPath {
    pub folder_id: String,
    pub image_id: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RefreshCounts {
    pub added: u32,
    pub removed: u32,
    pub changed: u32,
}

/// Result of `lib_cache_info` (`contracts/library_ipc.rs`, REQ-U02-09).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LibCacheInfo {
    /// Cached thumbnail bytes (`f64` exact up to 2^53, REQ-F04-06).
    pub bytes: f64,
    /// Configured cache limit in bytes (default 2 GiB).
    pub limit_bytes: f64,
    /// Number of cached thumbnail rows.
    pub thumbs: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type, Event)]
#[tauri_specta(event_name = "lib://scan-progress")]
#[serde(rename_all = "camelCase")]
pub struct LibScanProgress {
    pub job_id: JobId,
    pub folder_id: String,
    pub scanned: u32,
    pub total: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum LibChangeReason {
    Added,
    Removed,
    Renamed,
    Meta,
    Metadata,
    Edited,
    Offline,
    Online,
    Bulk,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type, Event)]
#[tauri_specta(event_name = "lib://changed")]
#[serde(rename_all = "camelCase")]
pub struct LibChanged {
    pub folder_id: String,
    pub reason: LibChangeReason,
    pub image_ids: Vec<String>,
}

/// Emitted by the thumbnail service (T-U02-05); declared here so the UI type exists.
#[derive(Debug, Clone, Serialize, Deserialize, Type, Event)]
#[tauri_specta(event_name = "lib://thumb-ready")]
#[serde(rename_all = "camelCase")]
pub struct LibThumbReady {
    pub image_id: String,
    pub size: ThumbSize,
    pub etag: String,
}

/// Where library events go (the app handle; a recorder in tests).
pub trait LibrarySink: Send + Sync + 'static {
    fn scan_progress(&self, event: LibScanProgress);
    fn changed(&self, event: LibChanged);
    fn thumb_ready(&self, _event: LibThumbReady) {}
    fn sidecar_error(&self, _event: meta_ops::LibSidecarError) {}
}

impl<R: Runtime> LibrarySink for AppHandle<R> {
    fn scan_progress(&self, event: LibScanProgress) {
        let _ = emit_checked(self, &event);
    }
    fn changed(&self, event: LibChanged) {
        let _ = emit_checked(self, &event);
    }
    fn thumb_ready(&self, event: LibThumbReady) {
        let _ = emit_checked(self, &event);
    }
    fn sidecar_error(&self, event: meta_ops::LibSidecarError) {
        let _ = emit_checked(self, &event);
    }
}

#[derive(Clone)]
pub struct Library {
    index: Arc<LibraryIndex>,
    sink: Arc<dyn LibrarySink>,
    /// Session-only (REQ-U02-13).
    undo: Arc<Mutex<undo::UndoStack<Box<dyn undo::LibraryOp>>>>,
    meta: Arc<meta_ops::MetaSync>,
}

pub(crate) struct BatchImage {
    pub path: PathBuf,
    pub filename: String,
    pub raw: bool,
    pub dimensions: Option<(u32, u32)>,
    pub orientation: Option<u8>,
}

fn not_found(what: &str) -> IpcError {
    IpcError::new(ErrorCode::NotFound).with_param("what", what)
}

fn invalid(reason: &str) -> IpcError {
    IpcError::new(ErrorCode::InvalidArg).with_param("reason", reason)
}

fn io_error(e: &io::Error) -> IpcError {
    match e.kind() {
        io::ErrorKind::PermissionDenied => IpcError::new(ErrorCode::Permission),
        io::ErrorKind::NotFound => not_found("folder"),
        _ => IpcError::new(ErrorCode::Unknown),
    }
}

/// Index errors carry no path, so their text is safe to log.
fn db_error(e: &IndexError) -> IpcError {
    tracing::error!(error = %e, "library index failed");
    IpcError::new(ErrorCode::Unknown)
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// Drops the tail of a list that would not fit one response.
fn fit(items: &mut Vec<ImageSummary>) {
    let mut used = 0;
    let keep = items
        .iter()
        .take_while(|item| {
            used += serde_json::to_vec(item).map_or(RESPONSE_BUDGET, |v| v.len() + 1);
            used <= RESPONSE_BUDGET
        })
        .count();
    items.truncate(keep);
}

const COLUMNS: &str = "id, filename, kind, width, height, rating, flag, color_label, has_sidecar, \
     edited, capture_time, capture_time_estimated, model, iso, error_code";

fn summary(r: &Row<'_>) -> rusqlite::Result<ImageSummary> {
    let kind: String = r.get(2)?;
    let flag: Option<String> = r.get(6)?;
    let label: Option<String> = r.get(7)?;
    #[allow(clippy::cast_precision_loss)] // unix ms is far below 2^53.
    let capture_time = r.get::<_, Option<i64>>(10)?.map(|ms| ms as f64);
    Ok(ImageSummary {
        image_id: r.get(0)?,
        filename: r.get(1)?,
        // The schema CHECKs restrict these three columns.
        kind: match kind.as_str() {
            "jpeg" => ImageKind::Jpeg,
            "tiff" => ImageKind::Tiff,
            "png" => ImageKind::Png,
            _ => ImageKind::Raw,
        },
        w: r.get(3)?,
        h: r.get(4)?,
        rating: r.get(5)?,
        flag: flag.map(|f| {
            if f == "pick" {
                Flag::Pick
            } else {
                Flag::Reject
            }
        }),
        label: label.map(|l| match l.as_str() {
            "red" => ColorLabel::Red,
            "yellow" => ColorLabel::Yellow,
            "green" => ColorLabel::Green,
            "blue" => ColorLabel::Blue,
            _ => ColorLabel::Purple,
        }),
        has_sidecar: r.get(8)?,
        edited: r.get(9)?,
        capture_time,
        capture_time_estimated: r.get(11)?,
        camera: r.get(12)?,
        iso: r.get(13)?,
        // Set once thumbnails exist (T-U02-05/07).
        thumb_etag: None,
        error_code: r.get(14)?,
    })
}

struct FolderRow {
    id: String,
    path: String,
    image_count: u32,
    last_opened: Option<i64>,
}

fn node(
    row: &FolderRow,
    children: &HashMap<String, Vec<&FolderRow>>,
    budget: &mut usize,
) -> Option<FolderNode> {
    // Twice the path for JSON escaping of `\`, plus the other fields.
    *budget = budget.checked_sub(row.path.len() * 3 + 150)?;
    let path = Path::new(&row.path);
    Some(FolderNode {
        folder_id: row.id.clone(),
        path: row.path.clone(),
        name: path
            .file_name()
            .map_or_else(|| row.path.clone(), |n| n.to_string_lossy().into_owned()),
        image_count: row.image_count,
        offline: !path.is_dir(),
        children: children
            .get(&row.path)
            .into_iter()
            .flatten()
            .filter_map(|child| node(child, children, budget))
            .collect(),
    })
}

impl Library {
    /// Opens (or rebuilds) the index at `db`.
    ///
    /// # Errors
    /// As for [`LibraryIndex::open`].
    pub fn open(db: PathBuf, sink: Arc<dyn LibrarySink>) -> Result<Self, IndexError> {
        Ok(Self {
            index: Arc::new(LibraryIndex::open(db)?),
            sink,
            undo: Arc::default(),
            meta: Arc::default(),
        })
    }

    /// Current thumbnail cache size, limit, and row count (`lib_cache_info`, REQ-U02-09).
    ///
    /// # Errors
    /// `E_UNKNOWN` if the index fails.
    pub fn cache_info(&self) -> Result<LibCacheInfo, IpcError> {
        let info = cache_info(&self.index, DEFAULT_CACHE_LIMIT_BYTES).map_err(|e| db_error(&e))?;
        #[allow(clippy::cast_precision_loss)] // byte counts up to 50 GiB are exact in f64 (< 2^53).
        Ok(LibCacheInfo {
            bytes: info.bytes as f64,
            limit_bytes: info.limit_bytes as f64,
            thumbs: u32::try_from(info.thumbs).unwrap_or(u32::MAX),
        })
    }

    /// Clears all cached thumbnails without touching sidecars or originals; returns freed bytes
    /// (backing primitive for `app_clear_cache{kind:'thumbs'}` in T-U09-08, REQ-U02-09).
    ///
    /// # Errors
    /// `E_UNKNOWN` if the index fails.
    pub fn clear_thumb_cache(&self) -> Result<u64, IpcError> {
        let report = clear_thumbs(&self.index).map_err(|e| db_error(&e))?;
        Ok(report.freed_bytes)
    }

    /// Records `dir` as recently opened.
    ///
    /// # Errors
    /// `E_NOT_FOUND` / `E_PERMISSION` if it cannot be listed.
    pub fn remember(&self, dir: &Path) -> Result<PickedFolder, IpcError> {
        let dir = std::path::absolute(dir).map_err(|e| io_error(&e))?;
        std::fs::read_dir(&dir).map_err(|e| io_error(&e))?;
        let picked = PickedFolder {
            folder_id: folder_id(&dir),
            path: normalize(&dir),
        };
        let (id, path) = (picked.folder_id.clone(), picked.path.clone());
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
        self.index
            .write(move |c| {
                c.execute(
                    "INSERT INTO folders (id, path, last_opened) VALUES (?1, ?2, ?3)
                     ON CONFLICT(id) DO UPDATE SET last_opened = ?3",
                    params![id, path, now],
                )
            })
            .map_err(|e| db_error(&e))?;
        Ok(picked)
    }

    /// A folder, or a supported image together with its folder (drag-drop, argv).
    ///
    /// # Errors
    /// `E_NOT_FOUND`, `E_PERMISSION`, or `E_INVALID_ARG` for another kind of file.
    pub fn open_path(&self, path: &Path) -> Result<OpenedPath, IpcError> {
        let path = std::path::absolute(path).map_err(|_| invalid("path"))?;
        if std::fs::metadata(&path).map_err(|e| io_error(&e))?.is_dir() {
            return Ok(OpenedPath {
                folder_id: self.remember(&path)?.folder_id,
                image_id: None,
            });
        }
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if kind_of(&ext.to_ascii_lowercase()).is_none() {
            return Err(invalid("unsupported_file"));
        }
        let dir = path.parent().ok_or_else(|| invalid("path"))?;
        Ok(OpenedPath {
            folder_id: self.remember(dir)?.folder_id,
            image_id: Some(image_id(&path)),
        })
    }

    /// Recently opened folders, newest first, with their scanned subfolders.
    ///
    /// # Errors
    /// `E_UNKNOWN` if the index fails.
    pub fn list_folders(&self) -> Result<Vec<FolderNode>, IpcError> {
        let rows = self
            .index
            .read(|c| {
                c.prepare("SELECT id, path, image_count, last_opened FROM folders ORDER BY path")?
                    .query_map([], |r| {
                        Ok(FolderRow {
                            id: r.get(0)?,
                            path: r.get(1)?,
                            image_count: r.get(2)?,
                            last_opened: r.get(3)?,
                        })
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(|e| db_error(&e))?;
        let mut children: HashMap<String, Vec<&FolderRow>> = HashMap::new();
        for row in &rows {
            if let Some(parent) = Path::new(&row.path).parent() {
                children.entry(normalize(parent)).or_default().push(row);
            }
        }
        let mut recent: Vec<&FolderRow> = rows.iter().filter(|r| r.last_opened.is_some()).collect();
        recent.sort_by_key(|r| std::cmp::Reverse(r.last_opened));
        // shortcut: a huge tree is cut at the response limit; load children lazily if
        // users hit it.
        let mut budget = RESPONSE_BUDGET;
        Ok(recent
            .into_iter()
            .take(MAX_RECENT)
            .filter_map(|r| node(r, &children, &mut budget))
            .collect())
    }

    /// The path and recursive flag stored for `id`.
    fn folder(&self, id: &str) -> Result<(PathBuf, bool), IpcError> {
        let id = id.to_owned();
        let found: Option<(String, bool)> = self
            .index
            .read(move |c| {
                c.query_row(
                    "SELECT path, recursive FROM folders WHERE id = ?1",
                    [id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
            })
            .map_err(|e| db_error(&e))?;
        found
            .map(|(path, recursive)| (PathBuf::from(path), recursive))
            .ok_or_else(|| not_found("folder"))
    }

    fn emit_changed(&self, folder: &str, reason: LibChangeReason, mut ids: Vec<String>) {
        if ids.is_empty() && reason != LibChangeReason::Offline {
            return;
        }
        let reason = if ids.len() > MAX_CHANGED_IDS {
            ids.truncate(MAX_CHANGED_IDS);
            LibChangeReason::Bulk
        } else {
            reason
        };
        self.sink.changed(LibChanged {
            folder_id: folder.to_owned(),
            reason,
            image_ids: ids,
        });
    }

    fn scan(&self, id: &str, recursive: Option<bool>) -> Result<RefreshCounts, IpcError> {
        let (dir, stored) = self.folder(id)?;
        let scan =
            scan_folder(&self.index, &dir, recursive.unwrap_or(stored)).map_err(|e| match e {
                ScanError::Io(e) => {
                    if !dir.is_dir() {
                        self.emit_changed(id, LibChangeReason::Offline, Vec::new());
                    }
                    io_error(&e)
                }
                ScanError::Index(e) => db_error(&e),
            })?;
        let diff = scan.diff;
        let counts = RefreshCounts {
            added: count(diff.added.len()),
            removed: count(diff.removed.len()),
            changed: count(diff.changed.len()),
        };
        self.emit_changed(id, LibChangeReason::Added, diff.added);
        self.emit_changed(id, LibChangeReason::Removed, diff.removed);
        self.emit_changed(id, LibChangeReason::Metadata, diff.changed);
        Ok(counts)
    }

    /// Body of the `library.scan` job (DEC-030). Blocks; run it on a worker thread.
    pub fn run_scan(&self, mut job: JobHandle, folder: &str, recursive: bool) {
        // shortcut: `scan_folder` has no progress or cancel hook, so progress is only
        // start/end and a cancel takes effect after the scan; add hooks if folders are slow.
        if job.token().is_cancelled() {
            return job.cancelled();
        }
        let progress = |job_id: &JobId, scanned: u32| {
            self.sink.scan_progress(LibScanProgress {
                job_id: job_id.clone(),
                folder_id: folder.to_owned(),
                scanned,
                total: scanned,
            });
        };
        progress(job.id(), 0);
        match self.scan(folder, Some(recursive)) {
            Err(e) => job.fail(e),
            Ok(_) if job.token().is_cancelled() => job.cancelled(),
            Ok(counts) => {
                match self.total(folder) {
                    Ok(total) => {
                        progress(job.id(), total);
                        job.progress(total, total);
                    }
                    Err(e) => return job.fail(e),
                }
                job.done(serde_json::json!({ "folderId": folder, "diff": counts }));
            }
        }
    }

    /// Rescans with the stored recursive flag (F5/focus).
    ///
    /// # Errors
    /// `E_NOT_FOUND` for an unknown or offline folder, `E_PERMISSION`, `E_UNKNOWN`.
    pub fn refresh(&self, folder: &str) -> Result<RefreshCounts, IpcError> {
        // A folder that was read-only or offline may be writable again.
        self.sync_later();
        self.scan(folder, None)
    }

    fn total(&self, folder: &str) -> Result<u32, IpcError> {
        let folder = folder.to_owned();
        self.index
            .read(move |c| {
                c.query_row(
                    "SELECT count(*) FROM images WHERE folder_id = ?1",
                    [folder],
                    |r| r.get(0),
                )
            })
            .map_err(|e| db_error(&e))
    }

    /// One page of a folder. May return fewer than `limit` items (64 KB limit);
    /// page on with `offset + items.len()`.
    ///
    /// # Errors
    /// `E_INVALID_ARG` for `limit > 500` or any filter (T-U02-13), `E_UNKNOWN`.
    pub fn list_images(
        &self,
        folder: &str,
        filter: &LibFilter,
        sort: LibSort,
        offset: u32,
        limit: u32,
    ) -> Result<ImagePage, IpcError> {
        if limit > MAX_PAGE {
            return Err(invalid("limit"));
        }
        // Filtering is T-U02-13; returning unfiltered rows would look like a result.
        if *filter != LibFilter::default() {
            return Err(invalid("filter_unsupported"));
        }
        let total = self.total(folder)?;
        let column = match sort.by {
            SortBy::Name => "filename_nfc",
            SortBy::CaptureTime => "capture_time",
            SortBy::ModifiedTime => "src_mtime",
        };
        let order = if sort.desc { "DESC" } else { "ASC" };
        let sql = format!(
            "SELECT {COLUMNS} FROM images WHERE folder_id = ?1
             ORDER BY {column} {order}, id {order} LIMIT ?2 OFFSET ?3"
        );
        let folder = folder.to_owned();
        let mut items = self
            .index
            .read(move |c| {
                c.prepare(&sql)?
                    .query_map(params![folder, limit, offset], summary)?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(|e| db_error(&e))?;
        fit(&mut items);
        Ok(ImagePage { items, total })
    }

    /// Resolves only previously indexed images for commands that write sidecars.
    pub(crate) fn batch_image(&self, id: &str) -> Result<BatchImage, IpcError> {
        let id = id.to_owned();
        self.index
            .read(move |conn| {
                conn.query_row(
                    "SELECT folders.path, filename, kind, width, height, orientation
                     FROM images JOIN folders ON images.folder_id = folders.id
                     WHERE images.id = ?1",
                    [id],
                    |row| {
                        let folder: String = row.get(0)?;
                        let filename: String = row.get(1)?;
                        let width: Option<u32> = row.get(3)?;
                        let height: Option<u32> = row.get(4)?;
                        Ok(BatchImage {
                            path: Path::new(&folder).join(&filename),
                            filename,
                            raw: row.get::<_, String>(2)? == "raw",
                            dimensions: width.zip(height),
                            orientation: row.get(5)?,
                        })
                    },
                )
                .optional()
            })
            .map_err(|_| IpcError::new(ErrorCode::Unknown))?
            .ok_or_else(|| IpcError::new(ErrorCode::NotFound))
    }

    /// Summaries in the order asked; unknown ids are left out.
    ///
    /// # Errors
    /// `E_INVALID_ARG` for more than 200 ids, `E_UNKNOWN`.
    pub fn summaries(&self, ids: &[String]) -> Result<Vec<ImageSummary>, IpcError> {
        if ids.len() > MAX_SUMMARY_IDS {
            return Err(invalid("too_many_ids"));
        }
        let ids = ids.to_vec();
        let mut items = self
            .index
            .read(move |c| {
                let mut query =
                    c.prepare(&format!("SELECT {COLUMNS} FROM images WHERE id = ?1"))?;
                ids.iter()
                    .filter_map(|id| query.query_row([id], summary).optional().transpose())
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(|e| db_error(&e))?;
        fit(&mut items);
        Ok(items)
    }
}
