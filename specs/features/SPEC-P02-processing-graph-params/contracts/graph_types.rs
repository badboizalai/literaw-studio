//! SPEC-P02 — Phác thảo đồ thị xử lý, node cache, scheduler. Status: Draft.
//! Vị trí: crates/literaw-core/src/graph/{registry,graph,cache,scheduler,exec_cpu}.rs
//! GPU executor (wgpu) hiện thực `NodeExec::run_gpu` ở literaw-gpu (F02/P11).

use std::{sync::Arc, time::{Duration, Instant}};
use tokio_util::sync::CancellationToken;

// ───────────────────────────── Node ─────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
/// Hợp lệ: ^(N\d{2}[DNR]?|A\d{2})$ — "N00".."N20" (trừ N03 bỏ trống), "N04N", "N04R", "N10D", "A01".."A05" (REQ-P02-23; A05 — DEC-156).
pub struct NodeId(pub &'static str);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheClass { None, Normal, High }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind { Cpu, Gpu, Ai, Mixed }

pub struct NodeDesc {
    pub id: NodeId,
    pub name: &'static str,
    pub kind: NodeKind,
    pub inputs: &'static [NodeId],          // thường 1 (chuỗi); N14/N15 có thêm cạnh dữ liệu phụ từ A04 (REQ-P02-24); A02←A01, A03←A01,A02
    pub sections: &'static [&'static str],  // section tham số đọc (để hash); hỗ trợ section con và loại trừ (`-path`): N02 = ["lens", "-lens.distortion", "-lens.ca"], N04 = ["demosaic", "exposure.hl_reconstruct"], N07 = ["exposure", "-exposure.hl_reconstruct"], N17 = ["geometry", "lens.distortion", "lens.ca"] (REQ-P02-34, CHG-005)
    pub impl_version: u32,                  // tăng khi đổi thuật toán → cache miss (path-to-node §2.6)
    pub cache: CacheClass,
    pub halo_px_at_l0: fn(&crate_params::DevelopParams) -> u32,
    pub raw_only: bool,                     // N00–N04: bỏ khi SourceKind::Rgb (REQ-P02-22); N04N, N04R, A01–A04 không raw_only
    pub export_only: bool,                  // N19, N20
}
mod crate_params { pub struct DevelopParams; }

/// Registry tĩnh (REQ-P02-09). Sinh 1 lần; test so với bảng path-to-node.md §1.
pub struct NodeRegistry { pub nodes: &'static [NodeDesc] }

/// Cổng cache AI bền trên đĩa — do SPEC-M02 (`AiResultCache`) hiện thực (REQ-P02-28).
/// key = (analysis_ctx_hash, model@version) (REQ-P02-26); entry không chứa ảnh/đường dẫn tuyệt đối; entry hỏng → None, không panic.
pub trait AiCachePort: Send + Sync {
    fn get(&self, key: &CacheKey) -> Option<Vec<u8>>;
    fn put(&self, key: CacheKey, bytes: &[u8]);
}

pub struct PipelineGraph { /* topo: Vec<NodeId>, idx: HashMap<NodeId, usize>, edges */ }
#[derive(Debug, thiserror::Error)]
pub enum GraphError { #[error("cycle at {0:?}")] Cycle(NodeId), #[error("unknown input {0:?}")] UnknownInput(NodeId) }
impl PipelineGraph {
    pub fn build(reg: &NodeRegistry, kind: SourceKindLite, purpose: Purpose) -> Result<Self, GraphError> { unimplemented!() }
    pub fn topo(&self) -> &[NodeId] { unimplemented!() }
    /// Node bẩn đầu tiên theo topo cho tập path đổi (dùng PathToNodeMap).
    pub fn first_dirty(&self, changed_paths: &[String], map: &PathToNodeMap) -> Option<NodeId> { unimplemented!() }
    /// A* + N14/N15 bị dirty theo sections của A* (path-to-node §2.3a), theo thứ tự topo.
    pub fn aux_dirty(&self, reg: &NodeRegistry, changed_paths: &[String]) -> Vec<NodeId> { unimplemented!() }
}
#[derive(Clone, Copy)] pub enum SourceKindLite { Raw, Rgb }
#[derive(Clone, Copy, PartialEq, Eq)] pub enum Purpose { Preview, Export }

/// Sinh từ x-literaw.node của schema (REQ-P02-10): trie tiền tố JSON Pointer → NodeId (khớp dài nhất).
pub struct PathToNodeMap { /* trie */ }
impl PathToNodeMap {
    pub fn from_schema(schema: &serde_json::Value) -> Self { unimplemented!() }
    pub fn node_of(&self, pointer: &str) -> Option<NodeId> { unimplemented!() }
    /// Mọi lá schema có node? (test REQ-P02-10)
    pub fn unmapped_leaves(&self, schema: &serde_json::Value) -> Vec<String> { unimplemented!() }
}

// ───────────────────────────── Cache ─────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CacheKey(pub [u8; 32]);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Roi { pub x: u32, pub y: u32, pub w: u32, pub h: u32 } // pixel tại level; full = (0,0,W,H)

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Quality { Interactive, Settled, Export }

/// Ngữ cảnh ảnh hưởng mọi node (REQ-P02-12).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RenderCtx {
    pub source_fast_hash: String,   // P01 "b3:…"
    pub decoder_version: String,    // "libraw-0.21.x@sha"
    pub working_space: &'static str,// "rec2020_linear" | "prophoto_linear" (Q-P02-03)
    pub display_profile: Option<[u8; 16]>, // hash ICC màn hình (N18 preview)
    pub adapter: AdapterClass,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)] pub enum AdapterClass { Gpu, Cpu }

/// key = blake3(node_id ‖ impl_version ‖ params_hash(sections, hỗ trợ section con) ‖ input_keys… ‖ roi ‖ level ‖ quality ‖ ctx)
/// N04: nối key ext `hl_mode` (u8) ‖ `HighlightStage.impl_version` (bỏ khi hl_mode=off) — REQ-P02-35.
/// N13: thêm look.skin_protect_scope (REQ-P02-43).
/// Node phụ A* dùng `analysis_key` / `mask_key` bên dưới, không dùng hàm này.
pub fn cache_key(node: &NodeDesc, params_hash: &[u8; 32], inputs: &[CacheKey], roi: Roi, level: u8, q: Quality, ctx: &RenderCtx) -> CacheKey { unimplemented!() }

// Biến thể key analysis (REQ-P02-26). `provider_class` không nằm trong key (DEC-033, DEC-069).
pub const ANALYSIS_LONG_EDGE: u32 = 2048;
/// blake3(source.fast_hash ‖ orientation ‖ lens_profile_hash ‖ L_A ‖ A01.impl_version).
pub fn analysis_ctx_hash(a01: &NodeDesc, source_fast_hash: &str, orientation: u8, lens_profile_hash: &[u8; 32]) -> [u8; 32] { unimplemented!() }
/// A01–A03, A05: blake3(node_id ‖ impl_version ‖ params_hash ‖ analysis_ctx_hash ‖ model@version[]).
pub fn analysis_key(node: &NodeDesc, params_hash: &[u8; 32], ctx_hash: &[u8; 32], models: &[&str]) -> CacheKey { unimplemented!() }
/// A04: blake3(node_id ‖ impl_version ‖ key A03/A05 ‖ class ‖ face_idx ‖ level ‖ roi).
pub fn mask_key(node: &NodeDesc, source: &CacheKey, class: &str, face_idx: u32, level: u8, roi: Roi) -> CacheKey { unimplemented!() }
/// Khung thực thi A*: hit → trả bản cache; miss → chạy `infer` (M03/M04 gắn thật) rồi `put`; Err không ghi cache.
pub fn run_cached<E>(port: &dyn AiCachePort, key: CacheKey, infer: impl FnOnce() -> Result<Vec<u8>, E>) -> Result<Vec<u8>, E> { unimplemented!() }

// N04R Heal per-op dirty & khóa nối chuỗi (REQ-P02-40, REQ-P02-41, CHG-006; đồng bộ SPEC-M06 `heal_types.rs::patch_key`).
pub const HEAL_IMPL_VERSION: u32 = 1;
pub struct HealOpKeyInput<'a> { pub roi: Roi, pub params_canonical: &'a [u8], pub model_ref: Option<&'a str> }
pub fn roi_intersects(a: Roi, b: Roi) -> bool { unimplemented!() }
/// Chỉ số các op bẩn (tăng dần) khi `changed_indices` đổi: gồm chính nó và các op sau chồng lấn ROI (trực tiếp/bắc cầu).
pub fn heal_dirty_ops(rois: &[Roi], changed_indices: &[usize]) -> Vec<usize> { unimplemented!() }
/// Khóa vá N04R khớp SPEC-M06 `heal_types.rs::patch_key`.
pub fn heal_patch_key(upstream: &[u8; 32], params_canonical: &[u8], prior: &[[u8; 32]], model_ref: Option<&str>) -> [u8; 32] { unimplemented!() }
/// Khóa nối chuỗi theo thứ tự op qua các op trước có ROI giao.
pub fn heal_op_keys(upstream: &[u8; 32], ops: &[HealOpKeyInput<'_>]) -> Vec<[u8; 32]> { unimplemented!() }

/// Payload cache: texture GPU (handle literaw-gpu) hoặc buffer CPU. bytes dùng cho ngân sách.
pub enum CachePayload { Gpu(Arc<dyn std::any::Any + Send + Sync>), Cpu(Arc<[f32]>), CpuU16(Arc<[u16]>) }
pub struct CacheEntry { pub payload: CachePayload, pub bytes: u64, pub node: NodeId, pub level: u8, pub priority: u8 }

pub struct CacheBudget { pub gpu_bytes: u64, pub cpu_bytes: u64 }
impl CacheBudget {
    /// GPU: min(0.45·VRAM, 1.5 GB); iGPU/UMA: min(0.25·RAM khả dụng, 1 GB) (Q-P02-06); CPU: 512 MB.
    pub fn detect(vram_bytes: Option<u64>, is_uma: bool, ram_avail: u64) -> Self { unimplemented!() }
}

/// LRU theo bytes có ưu tiên (REQ-P02-13). Không giữ khóa toàn cục khi tính node (chỉ khi get/insert).
pub trait NodeCache: Send + Sync {
    fn get(&self, key: &CacheKey) -> Option<Arc<CacheEntry>>;
    /// Có thể evict; Err nếu entry > ngân sách hoặc cấp phát thất bại (→ degrade, REQ-P02-17).
    fn insert(&self, key: CacheKey, entry: CacheEntry) -> Result<Arc<CacheEntry>, CacheError>;
    fn evict_to(&self, target_bytes: u64);
    fn stats(&self) -> CacheStats;
    fn clear_session(&self, session: &str);
}
pub struct CacheStats { pub gpu_bytes: u64, pub cpu_bytes: u64, pub hits: u64, pub misses: u64, pub evictions: u64 }
#[derive(Debug, thiserror::Error)] pub enum CacheError { #[error("over budget")] OverBudget, #[error("alloc failed")] Alloc }
// Chính sách evict: điểm = last_used_age_ms × (1 + level) / (1 + priority); priority: base N04–N06 = 3, N08 = 2, mask atlas (A04/N14) = 2, entry A02/A03 RAM-side = 1 (sau mask atlas, có bản đĩa), khác = 1.

// ───────────────────────────── Executor ─────────────────────────────

pub struct NodeInput<'a> { pub inputs: &'a [Arc<CacheEntry>], pub roi: Roi, pub level: u8, pub quality: Quality, pub cancel: &'a CancellationToken }
pub trait NodeExec: Send + Sync {
    fn id(&self) -> NodeId;
    /// Tham chiếu CPU (bắt buộc cho node xử lý ảnh — golden/parity, REQ-P02-18). Kiểm cancel ở biên tile/pass.
    fn run_cpu(&self, p: &crate_params::DevelopParams, input: NodeInput<'_>) -> Result<CacheEntry, ExecError>;
    /// GPU (F02/P11). None = node chỉ CPU.
    fn run_gpu(&self, _p: &crate_params::DevelopParams, _input: NodeInput<'_>) -> Option<Result<CacheEntry, ExecError>> { None }
}
#[derive(Debug, thiserror::Error)]
pub enum ExecError { #[error("cancelled")] Cancelled, #[error("oom")] Oom, #[error("device lost")] DeviceLost, #[error("{0}")] Other(String) }

// ───────────────────────────── Scheduler ─────────────────────────────

/// Phân biệt render ảnh và phân tích nền A01–A03 (REQ-P02-30): Analysis không bị hủy khi có generation render mới.
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum RequestKind { Render, Analysis }
pub struct RenderRequest {
    pub kind: RequestKind,
    pub session_id: String,
    pub rev: u32,                  // paramsVersion
    pub roi: Roi, pub level: u8,
    pub quality: Quality,
    pub first_dirty: Option<NodeId>,
}
pub struct RenderResult { pub gen: u64, pub rev: u32, pub level: u8, pub quality: Quality, pub ms: f32, pub output: Arc<CacheEntry>, pub degraded: Option<&'static str>, #[serde(default, rename = "outOfBounds", skip_serializing_if = "std::ops::Not::not")] pub out_of_bounds: bool }

/// Mỗi session 1 scheduler (actor). Latest-wins (REQ-P02-14): submit() hủy token generation đang chạy (nếu cũ hơn),
/// gộp yêu cầu chờ thành 1. Settle timer 120 ms (REQ-P02-16): sau patch cuối → yêu cầu Settled.
pub struct RenderScheduler { /* gen: AtomicU64, current: Option<(u64, CancellationToken)>, pending: Option<RenderRequest>, settle: Duration */ }
impl RenderScheduler {
    pub const SETTLE: Duration = Duration::from_millis(120);
    pub fn submit(&self, req: RenderRequest) -> u64 /* gen */ { unimplemented!() }
    pub fn on_patch(&self, rev: u32, first_dirty: Option<NodeId>, now: Instant) { unimplemented!() }
    pub fn cancel_all(&self) { unimplemented!() }
}
// Vòng render (phác thảo):
//   for node in graph.topo() từ gốc: key = cache_key(...);
//     if let Some(e) = cache.get(&key) { span(node, hit); continue }
//     if cancel.is_cancelled() { return Err(Cancelled) }
//     e = exec.run_gpu(...).unwrap_or_else(|| exec.run_cpu(...))
//       on Oom: cache.evict_to(budget/2); retry 1 lần; rồi level+1; rồi AdapterClass::Cpu + emit dev://degraded (REQ-P02-17)
//     if node.cache != None { cache.insert(key, e) }
//   emit dev://render-state + present frame (F02) mang {gen, version: rev, level, final: quality==Settled, outOfBounds?}
