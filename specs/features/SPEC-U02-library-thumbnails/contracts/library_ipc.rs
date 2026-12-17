// PHÁC THẢO hợp đồng IPC — SPEC-U02. Vị trí: crates/literaw-app/src/commands/lib.rs (+ literaw-io::library).
// Kiểu TS sinh bởi tauri-specta (F04, DEC-012) — không viết tay. Payload camelCase. Mọi command trả Result<T, IpcError>.
// Không trường nào chứa đường dẫn ngoài `FolderNode.path` / `lib_pick_folder` (chỉ cho UI, không log — REQ-U02-26).

use serde::{Deserialize, Serialize};
use specta::Type;

pub type ImageId = String;   // "i" + 32 hex (REQ-U02-03)
pub type FolderId = String;  // "f" + 32 hex
pub type JobId = String;

#[derive(Serialize, Deserialize, Type, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ImageKind { Raw, Jpeg, Tiff, Png }

#[derive(Serialize, Deserialize, Type, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Flag { Pick, Reject }

#[derive(Serialize, Deserialize, Type, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ColorLabel { Red, Yellow, Green, Blue, Purple }

#[derive(Serialize, Deserialize, Type, Clone, Copy, PartialEq, Eq)]
pub enum ThumbSize { #[serde(rename = "256")] S256, #[serde(rename = "1024")] S1024 }

#[derive(Serialize, Type, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ImageSummary {
    pub image_id: ImageId,
    pub filename: String,            // basename (hiển thị) — không phải đường dẫn
    pub kind: ImageKind,
    pub w: Option<u32>, pub h: Option<u32>,
    pub rating: u8,                  // 0..=5 (CHG-004, DEC-155)
    pub flag: Option<Flag>,
    pub label: Option<ColorLabel>,
    pub has_sidecar: bool,
    pub edited: bool,
    pub capture_time: Option<f64>,   // unix ms (f64 < 2^53, REQ-F04-06)
    pub capture_time_estimated: bool,
    pub camera: Option<String>,
    pub iso: Option<u32>,
    pub thumb_etag: Option<String>,  // dùng làm ?v= (thumb-protocol.md)
    pub error_code: Option<String>,  // ErrorCode F04
}

#[derive(Serialize, Type, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FolderNode { pub folder_id: FolderId, pub path: String, pub name: String, pub image_count: u32, pub offline: bool, pub children: Vec<FolderNode> }

#[derive(Deserialize, Type, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct LibFilter {
    pub min_rating: Option<u8>, pub exact_rating: Option<u8>,
    pub flag: Option<Option<Flag>>,          // Some(None) = "không cờ"
    pub labels: Option<Vec<ColorLabel>>,
    pub edited: Option<bool>,
    pub kinds: Option<Vec<ImageKind>>,
    pub iso_min: Option<u32>, pub iso_max: Option<u32>,
    pub camera: Option<String>,
}
#[derive(Deserialize, Type, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub enum SortBy { Name, CaptureTime, ModifiedTime }
#[derive(Deserialize, Type, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub struct LibSort { pub by: SortBy, pub desc: bool }

// ───────── Commands (05_API_CONTRACTS §4; "mới" = cần bổ sung vào 05_API) ─────────
// lib_pick_folder() -> Option<{folderId, path}>
// lib_open_path {path} -> {folderId, imageId: Option<ImageId>}                          // mới (U01 drag-drop/argv)
// lib_list_folders() -> Vec<FolderNode>                                                  // gồm "Gần đây"
// lib_scan_folder {folderId, recursive} -> {jobId}                                       // job://progress kind "library.scan"
// lib_list_images {folderId, filter: LibFilter, sort: LibSort, offset, limit<=500} -> {items: Vec<ImageSummary>, total}
// lib_get_summary {imageIds} -> Vec<ImageSummary>                                         // mới (U01 restore dialog, filmstrip)
// lib_set_viewport {folderId, firstIndex, lastIndex}                                     // mới — ưu tiên thumbnail (REQ-U02-04)
// lib_prefetch {imageIds (<=3)}                                                          // mới — loupe (REQ-U02-16)
// lib_get_thumbnail {imageId, size: ThumbSize} -> {url}                                  // literaw://thumb/{id}/{size}?v=
// lib_get_metadata {imageId, includeLocation: bool} -> ImageMetaView                     // GPS/serial chỉ khi includeLocation
// lib_set_rating {imageIds, rating: 0..=5} -> {updated}
// lib_set_flag {imageIds, flag: Option<Flag>} -> {updated}
// lib_set_label {imageIds, label: Option<ColorLabel>} -> {updated}
// lib_delete_images {imageIds} -> {deleted, undoToken}                                   // luôn qua Thùng rác (không có toTrash:false)
// lib_restore_deleted {undoToken} -> {restored}                                          // mới
// lib_rename_image {imageId, newName} -> {imageId}                                       // mới; E_INVALID_ARG{reason:'exists'|'invalid_name'}
// lib_move_images {imageIds, destFolderId} -> {moved}                                    // mới
// lib_refresh {folderId} -> {added, removed, changed}                                    // mới (F5/focus)
// lib_undo / lib_redo -> {op: Option<String>}                                            // mới (U01 định tuyến Ctrl+Z ở Thư viện)
// lib_cache_info -> {bytes, limitBytes, thumbs}                                          // mới; app_clear_cache{kind:'thumbs'} có sẵn

// ───────── Events ─────────
#[derive(Serialize, Type, Clone)] #[serde(rename_all = "camelCase")]
pub struct LibScanProgress { pub job_id: JobId, pub folder_id: FolderId, pub scanned: u32, pub total: u32 }   // "lib://scan-progress"
#[derive(Serialize, Type, Clone)] #[serde(rename_all = "camelCase")]
pub struct LibChanged { pub folder_id: FolderId, pub reason: LibChangeReason, pub image_ids: Vec<ImageId> }   // "lib://changed" (≤ 16 KB: cắt danh sách, reason 'bulk')
#[derive(Serialize, Type, Clone, Copy)] #[serde(rename_all = "camelCase")]
pub enum LibChangeReason { Added, Removed, Renamed, Meta, Metadata, Edited, Offline, Online, Bulk }
#[derive(Serialize, Type, Clone)] #[serde(rename_all = "camelCase")]
pub struct LibThumbReady { pub image_id: ImageId, pub size: ThumbSize, pub etag: String }                      // "lib://thumb-ready"

// ───────── Lõi (literaw-io / literaw-app) ─────────
pub trait LibraryIndex: Send + Sync {
    fn upsert_scan(&self, folder: &FolderId, entries: &[ScanEntry]) -> Result<ScanDiff, LibError>;
    fn list(&self, folder: &FolderId, f: &LibFilter, s: LibSort, offset: u32, limit: u32) -> Result<(Vec<ImageSummary>, u32), LibError>;
    fn set_meta(&self, ids: &[ImageId], m: MetaPatch) -> Result<u32, LibError>;
    fn thumb_get(&self, id: &ImageId, size: ThumbSize, key: &ThumbKey) -> Result<Option<Vec<u8>>, LibError>;
    fn thumb_put(&self, id: &ImageId, size: ThumbSize, key: &ThumbKey, source: ThumbSource, jpeg: &[u8], w: u32, h: u32) -> Result<(), LibError>;
    fn evict_lru(&self, target_bytes: u64) -> Result<u64, LibError>;
}
pub struct ScanEntry { pub filename: std::ffi::OsString, pub size: u64, pub mtime_ms: i64, pub has_sidecar: bool }
pub struct ScanDiff { pub added: Vec<ImageId>, pub removed: Vec<ImageId>, pub changed: Vec<ImageId> }
pub struct ThumbKey { pub src_size: u64, pub src_mtime_ms: i64, pub sidecar_hash: Option<[u8; 32]> }
pub enum ThumbSource { Embedded, HalfSize, Edited }
pub enum MetaPatch { Rating(u8), Flag(Option<Flag>), Label(Option<ColorLabel>) }

/// Hoàn tác thao tác thư viện (REQ-U02-13), theo phiên, ≥ 50 bước.
pub trait LibraryUndo { fn push(&mut self, e: UndoEntry); fn undo(&mut self) -> Option<UndoEntry>; fn redo(&mut self) -> Option<UndoEntry>; }
pub enum UndoEntry {
    Meta { ids: Vec<ImageId>, before: Vec<MetaPatch>, after: MetaPatch },
    Delete { token: String, ids: Vec<ImageId> },
    Rename { from: ImageId, to: ImageId },
    Move { ids: Vec<(ImageId, ImageId)> },
}

#[derive(Debug, thiserror::Error)]
pub enum LibError {
    #[error("db: {0}")] Db(String),            // → tự tạo lại DB (REQ-U02-08), không lên UI trừ khi lặp lại
    #[error("io")] Io(#[from] std::io::Error), // → E_PERMISSION / E_NOT_FOUND
    #[error("exists")] Exists,                 // → E_INVALID_ARG{reason:'exists'}
    #[error("offline")] Offline,               // → E_NOT_FOUND{what:'folder'} + lib://changed{reason:'offline'}
    #[error("cancelled")] Cancelled,           // → E_CANCELLED
}
