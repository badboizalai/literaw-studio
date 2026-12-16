//! SPEC-P02 — Phác thảo đồ thị xử lý, node cache, scheduler. Status: Draft.
//! Vị trí: crates/literaw-core/src/graph/{registry,graph,cache,scheduler,exec_cpu}.rs
//! GPU executor (wgpu) hiện thực `NodeExec::run_gpu` ở literaw-gpu (F02/P11).

use std::{sync::Arc, time::{Duration, Instant}};
use tokio_util::sync::CancellationToken;

// ───────────────────────────── Node ─────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(pub &'static str); // "N00".."N20", "N10D"

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheClass { None, Normal, High }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind { Cpu, Gpu, Ai, Mixed }

pub struct NodeDesc {
    pub id: NodeId,
    pub name: &'static str,
    pub kind: NodeKind,
    pub inputs: &'static [NodeId],          // thường 1 (chuỗi); N14/N15 có thêm input mask/AI
    pub sections: &'static [&'static str],  // section tham số đọc (để hash): ["tone"]
    pub impl_version: u32,                  // tăng khi đổi thuật toán → cache miss (path-to-node §2.6)
    pub cache: CacheClass,
    pub halo_px_at_l0: fn(&crate_params::DevelopParams) -> u32,
    pub raw_only: bool,                     // N00–N04: bỏ khi SourceKind::Rgb (REQ-P02-22)
    pub export_only: bool,                  // N19, N20
}
mod crate_params { pub struct DevelopParams; }

/// Registry tĩnh (REQ-P02-09). Sinh 1 lần; test so với bảng path-to-node.md §1.
pub struct NodeRegistry { pub nodes: &'static [NodeDesc] }

pub struct PipelineGraph { /* topo: Vec<NodeId>, idx: HashMap<NodeId, usize>, edges */ }
#[derive(Debug, thiserror::Error)]
pub enum GraphError { #[error("cycle at {0:?}")] Cycle(NodeId), #[error("unknown input {0:?}")] UnknownInput(NodeId) }
impl PipelineGraph {
    pub fn build(reg: &NodeRegistry, kind: SourceKindLite, purpose: Purpose) -> Result<Self, GraphError> { unimplemented!() }
    pub fn topo(&self) -> &[NodeId] { unimplemented!() }
    /// Node bẩn đầu tiên theo topo cho tập path đổi (dùng PathToNodeMap).
    pub fn first_dirty(&self, changed_paths: &[String], map: &PathToNodeMap) -> Option<NodeId> { unimplemented!() }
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

/// key = blake3(node_id ‖ impl_version ‖ params_hash(sections) ‖ input_keys… ‖ roi ‖ level ‖ quality ‖ ctx)
pub fn cache_key(node: &NodeDesc, params_hash: &[u8; 32], inputs: &[CacheKey], roi: Roi, level: u8, q: Quality, ctx: &RenderCtx) -> CacheKey { unimplemented!() }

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
// Chính sách evict: điểm = last_used_age_ms × (1 + level) / (1 + priority); priority: base N04–N06 = 3, N08 = 2, mask = 2, khác = 1.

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

pub struct RenderRequest {
    pub session_id: String,
    pub rev: u32,                  // paramsVersion
    pub roi: Roi, pub level: u8,
    pub quality: Quality,
    pub first_dirty: Option<NodeId>,
}
pub struct RenderResult { pub gen: u64, pub rev: u32, pub level: u8, pub quality: Quality, pub ms: f32, pub output: Arc<CacheEntry>, pub degraded: Option<&'static str> }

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
//   emit dev://render-state + present frame (F02) mang {gen, version: rev, level, final: quality==Settled}
