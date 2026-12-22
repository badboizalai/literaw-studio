//! SPEC-M02 — Phác thảo hợp đồng AI runtime. Status: Approved (CHG-0029).
//! Trait cốt lõi ở `crates/literaw-ai/src/runtime/` (để mock), `literaw_core::ai` re-export (CHG-0037).
//! Chốt từ bản nháp SPEC-F03 `contracts/inference-backend.md` theo ADR-013 (Accepted có điều kiện 2026-12-17):
//! `ort =2.0.0-rc.15` (`load-dynamic`, `api-24`, `directml` ở Windows) + ONNX Runtime 1.24.4 + DirectML 1.15.4 (DEC-008).
//! Không phải mã biên dịch được — chỉ chữ ký và bất biến.

use std::{path::{Path, PathBuf}, sync::Arc, time::{Duration, Instant}};
use tokio_util::sync::CancellationToken;

// ─────────────────────────── Tensor ───────────────────────────
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum DType { F32, F16, U8, I64 }
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum Layout { Nhwc, Nchw, Flat }

#[derive(Debug, Clone)]
pub struct TensorSpec { pub name: String, pub shape: Vec<i64>, pub dtype: DType, pub layout: Layout }

/// View mượn (zero-copy) — dữ liệu luôn f32 phía Rust; backend tự chuyển f16 nếu session fp16 với keep_io_types=false.
pub struct TensorView<'a> { pub name: &'a str, pub shape: &'a [i64], pub data: &'a [f32] }
pub struct TensorOwned { pub name: String, pub shape: Vec<i64>, pub data: Vec<f32> }

// ─────────────────────────── Provider ───────────────────────────
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Provider {
    DirectMl { adapter_luid: u64 },  // chỉ khi entry `requirements.providers` có "directml" (gate parity GPU — DEC-052)
    OrtCpu { threads: u16 },         // mặc định; luôn fp32
    // WinML/tract: không ở 1.0 (ADR-013 §3–4) — thêm biến thể qua CHG.
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)] pub enum ProviderClass { Gpu, Cpu } // chỉ cache bộ nhớ + log; KHÔNG vào khóa cache đĩa (DEC-033, DEC-069)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)] pub enum Precision { Fp32, Fp16 }

#[derive(Debug, Clone)]
pub struct AdapterInfo {
    pub luid: u64, pub vendor_id: u32, pub device_id: u32, pub driver_version: String,
    pub name: String, pub dedicated_vram_mb: u32, pub is_integrated: bool, pub is_software: bool,
}

#[derive(Debug, Clone, Default)]
pub struct SessionStats {
    pub create_ms: f32, pub provider: Option<Provider>, pub precision: Option<Precision>,
    pub nodes_per_provider: Vec<(String, u32)>, pub vram_delta_mb: Option<f32>,
}

/// Định nghĩa ở literaw-ai::runtime (REQ-M02-18). Không panic; lỗi = AiError.
pub trait InferenceBackend: Send + Sync {
    fn name(&self) -> &'static str;
    fn probe(&self) -> Result<Vec<Provider>, AiError>;
    fn load(&self, model: &ResolvedModel, p: &Provider, prec: Precision) -> Result<Box<dyn Session>, AiError>;
}
pub trait Session: Send {
    /// IF output có NaN/Inf THEN Err(AiError::NonFinite) (REQ-M02-13).
    fn run(&mut self, inputs: &[TensorView<'_>], cancel: &CancellationToken) -> Result<Vec<TensorOwned>, AiError>;
    fn stats(&self) -> &SessionStats;
    fn input_specs(&self) -> &[TensorSpec];
    fn output_specs(&self) -> &[TensorSpec];
}

// ─────────────────────────── Registry & gate ───────────────────────────
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum BuildProfile { Dev, Release }
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum Verdict { Green, Yellow, Red }

/// Ảnh xạ 1-1 entry `models/models.lock.json` v2 (schema F00 + delta M02). serde từ JSON.
#[derive(Debug, Clone)]
pub struct LockEntry {
    pub id: String, pub version: String, pub task: String, pub verdict: Verdict,
    pub ship: bool, pub dev_only: bool, pub revoked: bool,
    pub approval_expires: Option<chrono_like::Date>, pub has_three_licenses: bool,
    pub files: Vec<LockFile>, pub io: ModelIo, pub requirements: Requirements,
}
#[derive(Debug, Clone)] pub struct LockFile { pub name: String, pub sha256: [u8; 32], pub size: u64, pub precision: Option<Precision>, pub url_path: Option<String>, pub bundled: bool }
#[derive(Debug, Clone)] pub struct ModelIo { pub inputs: Vec<TensorSpec>, pub outputs: Vec<TensorSpec>, pub norm: String, pub canary: Canary }
#[derive(Debug, Clone)] pub struct Canary { pub seed: u64, pub tol_max_abs: f32 }
#[derive(Debug, Clone)] pub struct Requirements { pub min_vram_mb: u32, pub opset: u32, pub providers: Vec<String> }
mod chrono_like { #[derive(Debug, Clone, Copy)] pub struct Date; }

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GateDecision { Allowed, Denied(GateReason) }
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GateReason { MissingLicense, Red, YellowUnapproved, ApprovalExpired, DevOnlyInRelease, NotShipped, Revoked }

/// Hàm thuần — test bảng quyết định bằng proptest (TC-UNIT-AIRT-001).
pub fn license_gate(e: &LockEntry, profile: BuildProfile, dev_models_feature: bool, today: chrono_like::Date) -> GateDecision { unimplemented!() }

pub struct ResolvedModel { pub entry: Arc<LockEntry>, pub file: LockFile, pub path: PathBuf }

pub trait ModelRegistry: Send + Sync {
    fn list(&self) -> Vec<ModelStatus>;
    /// Không mạng. Err(ModelRequired) nếu file chưa có; Err(Gate) nếu bị chặn; kiểm sha256 lần đầu/tiến trình.
    fn resolve(&self, id: &str, prefer: Precision) -> Result<ResolvedModel, AiError>;
    /// Áp dụng bản lock đã tải: kiểm chữ ký + lock_seq (REQ-M02-05).
    fn apply_signed_lock(&self, lock_bytes: &[u8], sig: &[u8]) -> Result<u64 /*new lock_seq*/, AiError>;
}
#[derive(Debug, Clone)]
pub struct ModelStatus { pub id: String, pub version: String, pub task: String, pub size_bytes: u64, pub state: ModelState, pub precision: Vec<Precision> }
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum ModelState { Absent, Downloading, Ready, Update, Revoked, Blocked }

// ─────────────────────────── Download (không mạng trong crate này) ───────────────────────────
pub trait ModelFetcher: Send + Sync {
    /// Hiện thực ở literaw-app::net: HTTPS, allowlist host, proxy, timeout. Trả stream byte từ `from`.
    fn get_range(&self, url: &str, from: u64, if_range: Option<&str>) -> Result<Box<dyn ByteStream>, FetchError>;
    fn is_offline(&self) -> bool; // Air-gapped hoặc không mạng
}
pub trait ByteStream: Send { fn next_chunk(&mut self) -> Result<Option<Vec<u8>>, FetchError>; fn etag(&self) -> Option<&str>; fn total_len(&self) -> Option<u64>; }
#[derive(Debug, thiserror::Error)]
pub enum FetchError { #[error("offline")] Offline, #[error("http {0}")] Http(u16), #[error("io")] Io, #[error("timeout")] Timeout, #[error("host not allowed")] HostNotAllowed }

pub struct DownloadProgress { pub model_id: String, pub done: u64, pub total: u64, pub bps: u64 }
pub trait ModelDownloader {
    fn download(&self, id: &str, on_progress: &dyn Fn(DownloadProgress), cancel: &CancellationToken) -> Result<(), AiError>;
    fn import_offline(&self, pack: &Path) -> Result<Vec<String>, AiError>;
    fn delete(&self, id: &str) -> Result<(), AiError>;
}

// ─────────────────────────── Provider selection & budget ───────────────────────────
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum UserProviderPref { Auto, Gpu, Cpu }
pub struct ProviderPrefs { pub pref: UserProviderPref, pub adapter_luid: Option<u64> /* None = ai.adapter follow_pipeline */, pub force_fp32: bool }

pub trait ProviderSelector: Send + Sync {
    fn adapters(&self) -> &[AdapterInfo];
    /// Danh sách (provider, precision) theo thứ tự thử, đã lọc blocklist + ai-health (REQ-M02-11/12).
    fn candidates(&self, model: &LockEntry, prefs: &ProviderPrefs) -> Vec<(Provider, Precision)>;
    fn mark_bad(&self, model: &LockEntry, p: &Provider, prec: Precision, reason: &str);
}

pub trait VramBudgeter: Send + Sync {
    /// min(0.4·DXGI Budget, 1.2 GB). None nếu CPU-only. Nạp tuần tự + LRU (DEC-035).
    fn ai_budget_mb(&self) -> Option<u32>;
    /// VRAM AI đang giữ — báo cho SPEC-P11 `MachineInfo.ai_resident_vram` (REQ-P11-10) (Q6).
    fn resident_mb(&self) -> u32;
    fn try_reserve(&self, model_id: &str, mb: u32) -> bool;
    fn release(&self, model_id: &str);
}

// ─────────────────────────── Service ───────────────────────────
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority { Interactive = 0, AutoRetouch = 1, Background = 2 }

pub struct InferRequest<'a> {
    pub model_id: &'a str, pub inputs: Vec<TensorView<'a>>, pub priority: Priority,
    pub coalesce_key: Option<(u64 /*session*/, &'static str /*task*/)>, // latest-wins
    pub cancel: CancellationToken,
}
pub struct InferResult { pub outputs: Vec<TensorOwned>, pub provider: Provider, pub precision: Precision, pub fell_back: bool, pub infer_ms: f32 }

pub trait InferenceService: Send + Sync {
    /// Chạy trên ai-pool; bắt panic (catch_unwind) → AiError::Panic; GPU lỗi/NaN → chạy lại CPU 1 lần (REQ-M02-13).
    fn infer(&self, req: InferRequest<'_>) -> Result<InferResult, AiError>;
    fn runtime_info(&self) -> RuntimeInfo;
    fn unload_idle(&self, older_than: Duration);
}
#[derive(Debug, Clone)]
pub struct RuntimeInfo { pub initialized: bool, pub provider: Option<Provider>, pub adapter_name: Option<String>, pub vram_budget_mb: Option<u32>, pub loaded: Vec<String>, pub degraded: bool }

// ─────────────────────────── Result cache ───────────────────────────
// Khóa do P02 tính (đã merge): literaw_core::graph::{CacheKey, analysis_key, mask_key, analysis_ctx_hash}
// — node id + impl_version, params_hash, analysis_ctx_hash, "id@version"; không provider/precision (DEC-069).
use literaw_core::graph::{AiCachePort, CacheKey};

/// Hiện thực `AiCachePort::{get, put}` (REQ-P02-28): zstd, temp+rename, LRU theo byte; entry hỏng → None.
pub struct AiResultCache { /* dir, index, max_bytes = cache.ai_max_mb */ }
impl AiCachePort for AiResultCache {
    fn get(&self, key: &CacheKey) -> Option<Vec<u8>> { unimplemented!() }
    fn put(&self, key: CacheKey, bytes: &[u8]) { unimplemented!() } // lỗi I/O → log warn, bỏ qua (cache mất → tính lại)
}
impl AiResultCache {
    pub fn purge_all(&self) -> Result<u64, AiError> { unimplemented!() } // "Xóa dữ liệu phân tích khuôn mặt"
}

// ─────────────────────────── Errors → IpcError (SPEC-F04, DEC-011) ───────────────────────────
#[derive(Debug, thiserror::Error)]
pub enum AiError {
    #[error("model required")] ModelRequired { model_id: String, size_bytes: u64 },   // E_MODEL_REQUIRED
    #[error("integrity")] Integrity { model_id: String },                             // E_MODEL_INTEGRITY
    #[error("download")] Download { reason: String },                                 // E_MODEL_DOWNLOAD
    #[error("offline")] Offline,                                                      // E_NETWORK_OFF
    #[error("gate {0:?}")] Gate(GateReason),                                          // E_AI_FAILED{reason:license_gate|revoked}
    #[error("provider unavailable: {0}")] ProviderUnavailable(String),                // E_AI_FAILED{reason:provider}
    #[error("vram")] Vram,                                                            // E_AI_FAILED{reason:vram}
    #[error("unsupported op {0}")] UnsupportedOp(String),                             // E_AI_FAILED
    #[error("non-finite output")] NonFinite,                                          // nội bộ → fallback
    #[error("cancelled")] Cancelled,                                                  // E_CANCELLED
    #[error("panic")] Panic,                                                          // E_AI_FAILED{reason:panic}
    #[error("runtime: {0}")] Runtime(String),                                         // E_AI_FAILED
}

// Bất biến test:
// 1. license_gate là hàm thuần; Release + dev_only ⇒ Denied(DevOnlyInRelease) luôn.
// 2. Khóa cache (P02 analysis_key) không nhận DevelopParams sáng tạo ⇒ slider không làm bẩn mask; đổi provider/precision ⇒ cùng khóa.
// 3. InferenceService không bao giờ panic ra ngoài; mọi Err map được sang ErrorCode có trong error-codes.json.
// 4. CPU EP: cùng input ⇒ output bit-identical giữa 2 lần chạy (ORT deterministic compute bật).
