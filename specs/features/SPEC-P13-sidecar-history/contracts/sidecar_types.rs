//! SPEC-P13 — Phác thảo kiểu Rust. Status: Draft.
//! Vị trí: crates/literaw-io/src/sidecar/{doc,load,migrate,write,lock,history,snapshot}.rs
//! Schema JSON sinh bằng schemars từ các kiểu typed + post-process (giữ "trường lạ" bằng overlay Value).

use std::{path::{Path, PathBuf}, sync::Arc, time::{Duration, SystemTime}};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const SIDECAR_SCHEMA_VERSION: u32 = 3;   // v2: CHG-002/004 (face_ref, rating 0..5); v3: CHG-006 (heal, context_id)
pub const SIDECAR_SUFFIX: &str = ".literaw.json";          // "<file.ext>.literaw.json"
pub const MAX_SIDECAR_BYTES: u64 = 8 * 1024 * 1024;         // REQ-P13-26
pub const AUTOSAVE_DEBOUNCE: Duration = Duration::from_millis(1000);
pub const AUTOSAVE_MAX_WAIT: Duration = Duration::from_millis(2000);
pub const COALESCE_WINDOW: Duration = Duration::from_millis(800);
pub const HISTORY_RAM_BYTES: usize = 16 * 1024 * 1024;
pub const HISTORY_MIN_ENTRIES: usize = 1000;
pub const HISTORY_PERSIST_DEFAULT: usize = 50;               // settings: sidecar.history_persist 0..=200
pub const MAX_SNAPSHOTS: usize = 20;
pub const LOCK_HEARTBEAT: Duration = Duration::from_secs(30);
pub const LOCK_STALE: Duration = Duration::from_secs(120);
pub const RETRY_BACKOFF_MS: [u64; 5] = [500, 1000, 2000, 4000, 8000];

/// Đường dẫn sidecar từ đường dẫn ảnh: thêm hậu tố vào **tên gốc nguyên văn** (không chuẩn hóa NFC/NFD).
pub fn sidecar_path(image: &Path) -> PathBuf { unimplemented!() }

// ───────────────────────────── Tài liệu ─────────────────────────────

/// Tài liệu sidecar: `raw` là Value gốc (giữ trường lạ); typed là view đã validate.
/// Khi ghi: merge typed → raw tại các path biết; path lạ giữ nguyên (REQ-P13-04).
pub struct SidecarDoc {
    pub raw: Value,
    pub schema_version_on_disk: u32,
    /// Bộ hằng DRT/tone (REQ-P13-43, Q-P05-13); thiếu trên đĩa = 1.
    pub process_version: u32,
    pub source: SourceInfo,
    pub meta: Meta,
    pub params: literaw_core_params::DevelopParams,   // gồm masks/retouch/heal in-memory (DEC-160)
    pub history: History,
    pub snapshots: Vec<Snapshot>,
    /// Các path params lạ đã tách ra trước khi deserialize typed (P02 deny_unknown_fields).
    pub unknown_param_paths: Vec<String>,
}
mod literaw_core_params { #[derive(Clone, Default, PartialEq)] pub struct DevelopParams; }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceInfo { pub filename: String, pub size: u64, pub fast_hash: String, pub kind: SourceKind,
                        #[serde(skip_serializing_if = "Option::is_none")] pub camera: Option<Camera>,
                        #[serde(skip_serializing_if = "Option::is_none")] pub orientation: Option<u8> }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)] #[serde(rename_all = "lowercase")] pub enum SourceKind { Raw, Rgb }
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)] pub struct Camera { pub make: String, pub model: String }

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Meta { pub rating: Option<u8> /* 0..=5; loại = flag Reject (CHG-004) */, pub flag: Option<Flag>, pub color_label: Option<ColorLabel>,
                  #[serde(default, skip_serializing_if = "Vec::is_empty")] pub keywords: Vec<String>,
                  #[serde(default, skip_serializing_if = "String::is_empty")] pub caption: String,
                  #[serde(default, skip_serializing_if = "Option::is_none")] pub context_id: Option<String>,    // REQ-P13-39
                  #[serde(default, skip_serializing_if = "Option::is_none")] pub last_batch_id: Option<String> } // REQ-P13-41
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)] #[serde(rename_all = "lowercase")] pub enum Flag { Pick, Reject }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)] #[serde(rename_all = "lowercase")] pub enum ColorLabel { Red, Yellow, Green, Blue, Purple }

/// Tham chiếu mặt (REQ-P13-27): không face_index/landmark/pixel. `legacy:k` + bbox None chỉ do migrate v1→v2.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FaceRef { pub face_id: String, pub bbox_norm: Option<[f32; 4]> }
/// Phong bì mask AI (REQ-P13-28). Không chứa `face_ref`: `face_ref` nằm ở cấp mask/layer sở hữu `ai` (DEC-151),
/// bắt buộc khi task = FaceParts, cấm với Person/Subject/Sky.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AiMaskRef { pub task: AiTask, pub classes: Vec<String>, pub model: String, pub capability: AiCapability,
                       #[serde(skip_serializing_if = "Option::is_none")] pub maskset_hash: Option<String> }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)] #[serde(rename_all = "snake_case")] pub enum AiTask { FaceParts, Person, Subject, Sky }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)] #[serde(rename_all = "lowercase")] pub enum AiCapability { Full, Lite, Cpu }

// ───────────────────────────── Nạp ─────────────────────────────

pub enum LoadOutcome {
    /// Không có sidecar → default theo kind.
    Fresh(SidecarDoc),
    Loaded { doc: SidecarDoc, migrated_from: Option<u32>, warnings: Vec<LoadWarning> },
    /// schema_version > CURRENT (REQ-P13-06).
    ReadOnlyNewer { doc: SidecarDoc, version: u32 },
    /// Hỏng → đã đổi tên `.corrupt-<ts>`; dùng `.bak` hoặc default (REQ-P13-07).
    Recovered { doc: SidecarDoc, from_bak: bool },
    /// Khóa bởi instance khác (REQ-P13-15).
    Locked { doc: SidecarDoc, holder: LockInfo },
}
pub enum LoadWarning { Clamped { path: String }, DroppedInvalid { path: String }, SourceChanged, UnknownFieldsKept { count: usize } }

pub trait SidecarStore: Send + Sync {
    fn load(&self, image: &Path, image_fast_hash: &str, kind: SourceKind) -> Result<LoadOutcome, SidecarError>;
    /// Cập nhật meta không cần session (U02) — vẫn qua writer (REQ-P13-23).
    fn update_meta(&self, image: &Path, f: Box<dyn FnOnce(&mut Meta) + Send>) -> Result<(), SidecarError>;
    /// Đổi tên/di chuyển/xóa cùng ảnh (FR-018).
    fn on_image_renamed(&self, from: &Path, to: &Path) -> Result<(), SidecarError>;
    fn on_image_trashed(&self, image: &Path) -> Result<(), SidecarError>;
    /// Dọn tệp tạm mồ côi > 24 h trong thư mục (REQ-P13-09).
    fn sweep_temp(&self, dir: &Path) -> usize;
    /// Lô (U08): ghi params + `meta.last_batch_id` + 1 entry History trong MỘT lần ghi nguyên tử (REQ-P13-41); không qua `update_meta`.
    fn apply_batch_patch(&self, image: &Path, patch: Vec<PatchOp>, batch_id: &str) -> Result<(), SidecarError>;
    /// Hoàn tác lô (REQ-P13-42): chỉ ảnh có `last_batch_id == batch_id`; ảnh khác → báo edited_after_batch.
    fn undo_batch(&self, image: &Path, batch_id: &str) -> Result<UndoBatchOutcome, SidecarError>;
}

pub enum UndoBatchOutcome { Restored, EditedAfterBatch, NotInBatch }

// ───────────────────────────── Migration ─────────────────────────────

/// Hàm thuần; không I/O; không phụ thuộc kiểu typed hiện tại (chỉ Value) — xem migrations.md.
pub type MigrateFn = fn(Value) -> Result<Value, MigrateError>;
pub static MIGRATIONS: &[(u32 /* from */, MigrateFn)] = &[ /* (1, migrate_v1_to_v2) REQ-P13-34/35, (2, migrate_v2_to_v3) REQ-P13-38 */ ];
pub fn migrate_to_current(v: Value) -> Result<(Value, Option<u32>), MigrateError> { unimplemented!() }
#[derive(Debug, thiserror::Error)] #[error("migration v{from} failed at {path}: {reason}")]
pub struct MigrateError { pub from: u32, pub path: String, pub reason: String }

// ───────────────────────────── Ghi ─────────────────────────────

/// Một actor cho toàn process (REQ-P13-13): hàng đợi theo path, latest-wins, ≤ 4 luồng I/O song song giữa path.
pub trait SidecarWriter: Send + Sync {
    /// Đăng ký bản mới nhất; autosave quyết định thời điểm (debounce/max-wait).
    fn submit(&self, image: &Path, doc: Arc<SidecarSnapshotBytes>, policy: WritePolicy);
    /// Ghi ngay, chờ xong (close/exit/dev_save_sidecar). Timeout → Err(Timeout).
    fn flush(&self, image: &Path, timeout: Duration) -> Result<WriteReport, SidecarError>;
    fn flush_all(&self, timeout: Duration) -> Vec<(PathBuf, Result<WriteReport, SidecarError>)>;
    fn state(&self, image: &Path) -> SidecarState;
}
/// Bytes JSON đã serialize (pretty, \n cuối) + hash để bỏ qua ghi trùng.
pub struct SidecarSnapshotBytes { pub bytes: Vec<u8>, pub blake3: [u8; 32] }
pub enum WritePolicy { Autosave, Immediate }
pub struct WriteReport { pub wrote: bool /* false nếu nội dung không đổi */, pub made_bak: bool, pub ms: f32, pub fallback: bool }

/// Thuật toán ghi nguyên tử (REQ-P13-09/10):
/// 1. nếu lần ghi đầu của phiên & sidecar tồn tại: copy → `<sidecar>.bak` (ghi tmp + rename).
/// 2. tmp = `<dir>/.~<sidecar>.<pid>.<rand>.tmp` (FILE_ATTRIBUTE_HIDDEN trên Windows), create_new.
/// 3. write_all → sync_all (FlushFileBuffers).
/// 4. Windows: MoveFileExW(tmp, sidecar, MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH); POSIX: rename + fsync(dir).
/// 5. lỗi chia sẻ (ERROR_SHARING_VIOLATION/ACCESS_DENIED do AV/OneDrive): retry 5× 50 ms trong lần ghi, rồi backoff cấp trên.
pub fn write_atomic(target: &Path, bytes: &[u8], make_bak: bool) -> Result<WriteReport, SidecarError> { unimplemented!() }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum SidecarState { Saved, Saving, Unsaved, Readonly }
// event dev://sidecar-state {sessionId, state, reason?: 'newer'|'locked'|'io'|'disk_full'|'permission', savedAt?} (SPEC-F04 events.md)

// ───────────────────────────── Khóa mềm ─────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LockInfo { pub instance_id: String /* uuid v4 mỗi lần chạy */, pub host_hash: String /* blake3(hostname)[..8], không lưu tên máy */,
                      pub pid: u32, pub heartbeat_utc: String }
pub trait SoftLock { fn acquire(&self, sidecar: &Path) -> Result<LockGuard, LockInfo>; fn take_over(&self, sidecar: &Path) -> LockGuard; }
pub struct LockGuard; // Drop → xóa `.lock`; heartbeat 30 s bởi writer actor

// ───────────────────────────── History ─────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum PatchOp {
    Add { path: String, value: Value },
    Remove { path: String, old: Value },
    Replace { path: String, value: Value, old: Value },
}
impl PatchOp { pub fn inverse(&self) -> PatchOp { unimplemented!() } }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EntrySource { Ui, Preset, Auto, Reset, Snapshot }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub i: u64,
    pub t: String,                                   // RFC 3339 UTC
    pub label_key: String,                           // tool-leaf hoặc common.history.*
    #[serde(default, skip_serializing_if = "Option::is_none")] pub label_params: Option<serde_json::Map<String, Value>>,
    pub source: EntrySource,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub coalesce_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub batch_id: Option<String>,  // REQ-P13-41
    pub patch: Vec<PatchOp>,                         // path tương đối tài liệu: /params/…, /masks/…, /retouch/…, /heal/…
    #[serde(skip)] pub last_update: Option<std::time::Instant>,  // cho coalesce
    #[serde(skip)] pub approx_bytes: usize,
}

pub struct History { /* entries: VecDeque<HistoryEntry>, head: usize, bytes: usize, next_i: u64 */ }
impl History {
    /// Từ ParamChange của P02 (bỏ qua source undo/redo) — REQ-P13-17/18.
    pub fn record(&mut self, change: &ParamChangeLite, now: std::time::Instant) -> RecordResult { unimplemented!() }
    pub fn undo(&mut self) -> Option<Vec<PatchOp>> /* ops nghịch cần áp */ { unimplemented!() }
    pub fn redo(&mut self) -> Option<Vec<PatchOp>> { unimplemented!() }
    pub fn goto(&mut self, index: usize) -> Option<Vec<PatchOp>> { unimplemented!() }
    pub fn can_undo(&self) -> bool { unimplemented!() }
    pub fn can_redo(&self) -> bool { unimplemented!() }
    /// N entry cuối để lưu (REQ-P13-20); head được điều chỉnh tương đối.
    pub fn persisted(&self, n: usize) -> (usize /* head */, Vec<HistoryEntry>, usize /* truncated_before */) { unimplemented!() }
}
pub enum RecordResult { Appended, Coalesced, DroppedNoop, Ignored }
pub struct ParamChangeLite { pub changed_paths: Vec<String>, pub before: Value, pub after: Value, pub label: Option<String>,
                             pub coalesce_key: Option<String>, pub source: &'static str }

/// Áp ops lên Value tài liệu (RFC 6902 subset add/remove/replace) — kiểm `old` khớp (phát hiện lệch → Err, không áp một phần).
pub fn apply_ops(doc: &mut Value, ops: &[PatchOp], verify_old: bool) -> Result<(), PatchError> { unimplemented!() }
#[derive(Debug, thiserror::Error)] pub enum PatchError { #[error("path {0}")] Path(String), #[error("old mismatch at {0}")] OldMismatch(String) }

// ───────────────────────────── Snapshot ─────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot { pub id: String, pub name: String, pub created: String, pub state: SnapshotState }
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnapshotState { #[serde(default)] pub params: Value, #[serde(default)] pub masks: Value, #[serde(default)] pub retouch: Value, #[serde(default)] pub heal: Value }

// ───────────────────────────── Lỗi → IPC ─────────────────────────────

#[derive(Debug, thiserror::Error)]
pub enum SidecarError {
    #[error("newer schema v{0}")] Newer(u32),          // E_SIDECAR_NEWER
    #[error("corrupt: {0}")] Corrupt(&'static str),     // E_SIDECAR_CORRUPT {reason, recovered}
    #[error("locked")] Locked(LockInfo),                // E_SIDECAR_LOCKED
    #[error("write: {0:?}")] Write(std::io::ErrorKind), // E_SIDECAR_WRITE {reason: io|disk_full|permission}
    #[error("too many snapshots")] SnapshotLimit,       // E_INVALID_ARG {max: 20}
    #[error("timeout")] Timeout,                        // E_SIDECAR_WRITE {reason: timeout}
}

// ───────────────────────────── IPC (SPEC-F04) ─────────────────────────────
// dev_undo(session_id) -> {paramsVersion, labelKey}         dev_redo(session_id) -> {paramsVersion, labelKey}
// dev_history_list(session_id) -> {entries: [{i, labelKey, labelParams?, t, source}], head}
// dev_history_goto(session_id, index) -> {paramsVersion}
// dev_snapshot_create(session_id, name) -> {snapshotId}     dev_snapshot_list(session_id) -> [{id, name, created}]
// dev_snapshot_restore(session_id, id) -> {paramsVersion}   dev_snapshot_rename(session_id, id, name) / dev_snapshot_delete(session_id, id)
// dev_save_sidecar(session_id) -> {path}
// events: dev://sidecar-state, dev://history-changed {sessionId, head, count, canUndo, canRedo}
