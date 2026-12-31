//! SPEC-P02 — Processing graph: static `NodeRegistry` (N00–N20, N04N, N04R, N10D, A01–A05)
//! and `PipelineGraph` (DAG, topological sort, cycle detection, RAW/RGB & Preview/Export filter).

pub mod cache;
pub mod develop;
pub mod exec_cpu;
#[allow(clippy::module_inception)]
pub mod graph;
pub mod mock_nodes;
pub mod path_map;
pub mod registry;
pub mod scheduler;

pub use cache::{
    ANALYSIS_LONG_EDGE, AdapterClass, AiCachePort, CacheBudget, CacheEntry, CacheError, CacheKey,
    CachePayload, CacheStats, MaskResolution, MemoryNodeCache, NodeCache, Quality, RenderCtx, Roi,
    analysis_ctx_hash, analysis_key, cache_key, empty_mask_entry, mask_key, run_analysis_cached,
    run_cached,
};
pub use develop::{
    DevelopConfig, DevelopExecutor, DevelopTileSource, ExportSource, FeatureAnalysis, FeatureFace,
    LutLoader, PreviewFrame, PreviewRequest, SourceColor,
};
pub use exec_cpu::{CpuExecutor, ExecError, ExecRequest, NodeExec, NodeInput};
pub use graph::{GraphError, PipelineGraph, Purpose};
pub use mock_nodes::{MockNode, mock_executors};
pub use path_map::PathToNodeMap;
pub use registry::{
    CacheClass, NODE_REGISTRY, NodeDesc, NodeId, NodeKind, NodeRegistry, default_registry,
};
pub use scheduler::{
    AI_CPU_FALLBACK, AnalysisStatus, Job, LOW_MEMORY, RenderRequest, RenderScheduler, RequestKind,
    render_degrading, resolve_mask, run_analysis_delegated, sync_ai_vram,
};
