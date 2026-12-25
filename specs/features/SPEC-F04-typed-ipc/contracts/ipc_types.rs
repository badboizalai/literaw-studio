//! PHÁC THẢO hợp đồng — SPEC-F04. Không phải mã biên dịch được nguyên trạng.
//! Vị trí hiện thực: crates/literaw-app/src/ipc/{error,guard,jobs,frames,version}.rs
//! Phụ thuộc: tauri = "2" (2.13.1, ghim, KHÔNG 3.0-alpha), tauri-specta = "=2.0.0-rc.30" (features: derive, typescript),
//! specta = "=2.0.0-rc.29", specta-typescript = "=0.0.16" (BOM #12, CHG-010), serde, serde_json, thiserror, tokio-util (CancellationToken), futures (catch_unwind cho future).

use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::BTreeMap;

// ───────────────────────────── Lỗi ─────────────────────────────

/// Mã lỗi đóng. Thêm biến thể = thêm key `common.error.<snake>` ở vi+en trong cùng PR (REQ-F04-05).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    #[serde(rename = "E_UNKNOWN")] Unknown,
    #[serde(rename = "E_CANCELLED")] Cancelled,
    #[serde(rename = "E_INVALID_ARG")] InvalidArg,
    #[serde(rename = "E_NOT_FOUND")] NotFound,
    #[serde(rename = "E_PERMISSION")] Permission,
    #[serde(rename = "E_DECODE_UNSUPPORTED_CAMERA")] DecodeUnsupportedCamera,
    #[serde(rename = "E_DECODE_CORRUPT")] DecodeCorrupt,
    #[serde(rename = "E_DECODE_LIMIT")] DecodeLimit,
    #[serde(rename = "E_GPU_UNAVAILABLE")] GpuUnavailable,
    #[serde(rename = "E_GPU_DEVICE_LOST")] GpuDeviceLost,
    #[serde(rename = "E_OOM")] Oom,
    #[serde(rename = "E_MODEL_REQUIRED")] ModelRequired,
    #[serde(rename = "E_MODEL_INTEGRITY")] ModelIntegrity,
    #[serde(rename = "E_MODEL_DOWNLOAD")] ModelDownload,
    #[serde(rename = "E_AI_FAILED")] AiFailed,
    #[serde(rename = "E_NO_FACE")] NoFace,
    #[serde(rename = "E_SIDECAR_NEWER")] SidecarNewer,
    #[serde(rename = "E_SIDECAR_CORRUPT")] SidecarCorrupt,
    #[serde(rename = "E_SIDECAR_LOCKED")] SidecarLocked,
    #[serde(rename = "E_SIDECAR_WRITE")] SidecarWrite,
    #[serde(rename = "E_PRESET_INVALID")] PresetInvalid,
    #[serde(rename = "E_EXPORT_DISK")] ExportDisk,
    #[serde(rename = "E_LICENSE_INVALID")] LicenseInvalid,
    #[serde(rename = "E_LICENSE_EXPIRED")] LicenseExpired,
    #[serde(rename = "E_UPDATE_SIGNATURE")] UpdateSignature,
    #[serde(rename = "E_NETWORK_OFF")] NetworkOff,
    #[serde(rename = "E_API_VERSION")] ApiVersion,
}

impl ErrorCode {
    /// "E_DECODE_CORRUPT" -> "common.error.decode_corrupt". Tính, không lưu tay.
    pub fn message_key(self) -> String { /* to_lower(strip "E_") */ unimplemented!() }
    pub fn default_severity(self) -> Severity { unimplemented!() }
    pub fn recoverable(self) -> bool { unimplemented!() }
    pub const ALL: &'static [ErrorCode] = &[/* mọi biến thể — test so với error-codes.json */];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum Severity { Info, Warning, Error, Fatal }

/// Giá trị param hiển thị được (không chứa đường dẫn đầy đủ).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(untagged)]
pub enum ParamValue { Str(String), Num(f64) }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type, thiserror::Error)]
#[serde(rename_all = "camelCase")]
#[error("{code:?}")]
pub struct IpcError {
    pub code: ErrorCode,
    pub message_key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<BTreeMap<String, ParamValue>>,
    pub severity: Severity,
    pub recoverable: bool,
    /// Chỉ cho log/diagnostics; đã scrub (SPEC-F06 `redact`). UI KHÔNG hiển thị.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl IpcError {
    pub fn new(code: ErrorCode) -> Self { unimplemented!() }
    pub fn with_param(self, k: &str, v: impl Into<ParamValue>) -> Self { unimplemented!() }
    pub fn invalid_arg(path: &str, min: Option<f64>, max: Option<f64>) -> Self { unimplemented!() }
}

/// Ánh xạ DUY NHẤT từ lỗi core. Mọi crate lỗi riêng -> CoreError -> IpcError.
impl From<literaw_core::error::CoreError> for IpcError {
    fn from(e: literaw_core::error::CoreError) -> Self {
        // Decode(RawError::Unsupported{make,model}) -> DecodeUnsupportedCamera + params
        // Decode(RawError::Corrupt{..})             -> DecodeCorrupt
        // Decode(RawError::Limit{..})               -> DecodeLimit
        // Gpu(DeviceLost)                           -> GpuDeviceLost
        // Io(PermissionDenied)                      -> Permission ; Io(NotFound) -> NotFound
        // Schema(..)                                -> InvalidArg | SidecarCorrupt (theo ngữ cảnh)
        // Cancelled                                 -> Cancelled
        // ...                                       -> Unknown (detail = redact(format!("{e}")))
        unimplemented!()
    }
}

pub type IpcResult<T> = Result<T, IpcError>;

// ───────────────────────────── Guard ─────────────────────────────

pub const MAX_COMMAND_PAYLOAD: usize = 64 * 1024;
pub const MAX_EVENT_PAYLOAD: usize = 16 * 1024;

/// Bọc mọi handler: span tracing, bắt panic, map lỗi, kiểm kích thước (REQ-F04-04/08/09/19).
pub async fn ipc_guard<T, F, Fut>(name: &'static str, f: F) -> IpcResult<T>
where
    T: Serialize,
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<T, literaw_core::error::CoreError>>,
{
    // let span = tracing::debug_span!("ipc.command", name, ms = tracing::field::Empty, ...);
    // match AssertUnwindSafe(f()).catch_unwind().await {
    //   Ok(Ok(v))  => { check_size(name, &v, MAX_COMMAND_PAYLOAD); Ok(v) }
    //   Ok(Err(e)) => Err(IpcError::from(e)),
    //   Err(panic) => { literaw_telemetry::record_panic(name, &panic); Err(IpcError::new(ErrorCode::Unknown)) }
    // }
    unimplemented!()
}

// Ví dụ command (thuộc SPEC-P02, minh họa quy ước — đặt trong module `ipc::commands`, KHÔNG đặt ở crate root;
// KHÔNG thêm `#[specta::specta]` vì tauri-specta 2.0.0-rc.30 đọc `#[tauri::command]` trực tiếp, CHG-010):
// #[tauri::command]
// pub async fn dev_set_params(state: State<'_, AppState>, session_id: String, patch: serde_json::Value,
//                             label: Option<String>, coalesce_key: Option<String>) -> IpcResult<ParamsVersion> {
//     ipc_guard("dev_set_params", || async move { ... }).await
// }

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ParamsVersion { pub params_version: u32 }

// ───────────────────────────── Version / App ─────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct GpuInfo { pub name: String, pub vendor: String, pub backend: String, pub vram_mb: u32, pub f16: bool }

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,      // semver ứng dụng
    pub api_version: String,  // semver hợp đồng IPC (REQ-F04-13/20)
    pub build: String,        // git sha ngắn
    pub os: String,
    pub gpu: Option<GpuInfo>,
    pub ai_providers: Vec<String>,
    pub cpu_cores: u32,
    pub ram_mb: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AppState { pub open_sessions: Vec<SessionBrief>, pub running_jobs: Vec<JobBrief>, pub safe_mode: bool }

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SessionBrief { pub session_id: String, pub image_id: String, pub params_version: u32 }

// ───────────────────────────── Job ─────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
#[serde(transparent)]
pub struct JobId(pub String); // "j_<base32>"

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Type)]
pub enum JobKind {
    #[serde(rename = "export.single")] ExportSingle, #[serde(rename = "export.batch")] ExportBatch,
    #[serde(rename = "batch.sync")] BatchSync, #[serde(rename = "batch.match")] BatchMatch,
    #[serde(rename = "batch.autosync")] BatchAutosync, #[serde(rename = "batch.face_group")] BatchFaceGroup,
    #[serde(rename = "scan")] Scan, #[serde(rename = "ai")] Ai, #[serde(rename = "download")] Download,
    #[serde(rename = "thumbnail")] Thumbnail,
    #[serde(rename = "gpu.switch")] GpuSwitch, #[serde(rename = "cache.scan")] CacheScan,
    #[serde(rename = "cache.clear")] CacheClear, #[serde(rename = "paths.move")] PathsMove,
}

/// Trạng thái job (REQ-F04-21). `Queued`/`Paused` không phải terminal.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum JobState { Queued, Running, Paused, Done, Failed, Cancelled }

#[derive(Debug, Clone, Serialize, Deserialize, Type, tauri_specta::Event)]
#[tauri_specta(event_name = "job://paused")]
#[serde(rename_all = "camelCase")]
pub struct JobPaused { pub job_id: JobId, pub reason: String /* user|disk|permission|conflict */ }
// job://queue-changed: payload JobQueueState do SPEC-U08 định nghĩa (contracts/batch_types.rs)

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct JobBrief { pub job_id: JobId, pub kind: JobKind, pub done: u32, pub total: u32 }

/// Sự kiện job (typed event, tauri-specta). Bắt buộc đặt `event_name` tường minh (Q-F04-04 đã đóng, CHG-010).
#[derive(Debug, Clone, Serialize, Deserialize, Type, tauri_specta::Event)]
#[tauri_specta(event_name = "job://progress")]
#[serde(rename_all = "camelCase")]
pub struct JobProgress { pub job_id: JobId, pub kind: JobKind, pub done: u32, pub total: u32,
                         pub eta_s: Option<f32>, pub current: Option<String> /* imageId, không phải path */ }

#[derive(Debug, Clone, Serialize, Deserialize, Type, tauri_specta::Event)]
#[tauri_specta(event_name = "job://done")]
#[serde(rename_all = "camelCase")]
pub struct JobDone { pub job_id: JobId, pub summary: serde_json::Value /* ≤ 16 KB */ }

#[derive(Debug, Clone, Serialize, Deserialize, Type, tauri_specta::Event)]
#[tauri_specta(event_name = "job://failed")]
#[serde(rename_all = "camelCase")]
pub struct JobFailed { pub job_id: JobId, pub error: IpcError, pub image_id: Option<String> }

#[derive(Debug, Clone, Serialize, Deserialize, Type, tauri_specta::Event)]
#[tauri_specta(event_name = "job://cancelled")]
#[serde(rename_all = "camelCase")]
pub struct JobCancelled { pub job_id: JobId }

/// Handle phát event; Drop không terminal -> JobFailed(E_UNKNOWN) (REQ-F04-10).
pub struct JobHandle { /* id, kind, token: tokio_util::sync::CancellationToken, app: AppHandle, terminal_sent: bool, last_progress: Instant */ }
impl JobHandle {
    pub fn token(&self) -> &tokio_util::sync::CancellationToken { unimplemented!() }
    pub fn progress(&mut self, done: u32, total: u32) { /* throttle 10/s */ }
    pub fn done(self, summary: serde_json::Value) {}
    pub fn fail(self, e: IpcError) {}
    pub fn cancelled(self) {}
}
impl Drop for JobHandle { fn drop(&mut self) { /* nếu !terminal_sent -> emit JobFailed(Unknown) */ } }

pub trait JobRegistry: Send + Sync {
    fn start(&self, kind: JobKind) -> JobHandle;   // trả nhanh ≤ 20 ms
    fn cancel(&self, id: &JobId) -> bool;          // token.cancel()
    fn list(&self) -> Vec<JobBrief>;
}

// #[tauri::command]
// pub async fn job_cancel(job_id: JobId) -> IpcResult<()>;

// ───────────────────────────── Event phiên (version) ─────────────────────────────

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum ChangeSource { Ui, Undo, Redo, Preset, Auto, Snapshot, Reset }

#[derive(Debug, Clone, Serialize, Deserialize, Type, tauri_specta::Event)]
#[tauri_specta(event_name = "dev://params-changed")]
#[serde(rename_all = "camelCase")]
pub struct DevParamsChanged { pub session_id: String, pub version: u32, pub source: ChangeSource }

#[derive(Debug, Clone, Serialize, Deserialize, Type, tauri_specta::Event)]
#[tauri_specta(event_name = "dev://degraded")]
#[serde(rename_all = "camelCase")]
pub struct DevDegraded {
    pub session_id: String,
    pub reason: DegradeReason,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum DegradeReason { GpuLost, CpuFallback, LowMemory, GpuSwitch, LutMissing, AiUnavailable }

// ───────────────────────────── Kênh nhị phân (Channel<Bin>) ─────────────────────────────

/// Newtype cho raw bytes qua `tauri::ipc::Channel<Bin>` (tham số top-level; CHG-010).
/// `InvokeResponseBody` không implement `specta::Type`; `Bin` implement `tauri::ipc::IpcResponse`
/// trả `InvokeResponseBody::Raw(Vec<u8>)` với `#[specta(transparent)]` + `#[specta(type = Any)]`.
#[derive(Debug, Clone, Type)]
#[specta(transparent)]
pub struct Bin(#[specta(type = specta::datatype::Any)] pub Vec<u8>);

// ───────────────────────────── Builder ─────────────────────────────

pub fn builder() -> tauri_specta::Builder<tauri::Wry> {
    // tauri_specta::Builder::<tauri::Wry>::new()
    //   .commands(tauri_specta::collect_commands![app_ping, app_get_info, app_get_state, job_cancel, /* … */])
    //   .events(tauri_specta::collect_events![JobProgress, JobDone, JobFailed, JobCancelled, JobPaused, DevParamsChanged, DevDegraded /* … */])
    //   .typ::<IpcError>()
    unimplemented!()
}
// tools/gen-contracts: builder().export(specta_typescript::Typescript::default(), "ui/src/lib/ipc/bindings.ts")
// Lưu ý (CHG-010): `BigIntExportBehavior` đã bị gỡ ở specta-typescript 0.0.16; BigInt (u64/i64/usize/...)
// mặc định Fail (REQ-F04-06). Cấm gọi `dangerously_cast_bigints_to_number()`.
