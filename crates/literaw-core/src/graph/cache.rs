//! Cache keys, the byte-bounded [`NodeCache`] for pixel nodes (REQ-P02-12, REQ-P02-13) and the
//! persistent AI cache port for the analysis nodes A01–A05 (REQ-P02-26, REQ-P02-28).

use std::any::Any;
use std::cmp::Reverse;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use tracing::{debug_span, field};

use crate::graph::registry::{NodeDesc, NodeId};
pub use crate::nodes::demosaic::Quality;

/// Long edge of the A01 analysis image in pixels.
pub const ANALYSIS_LONG_EDGE: u32 = 2048;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CacheKey(pub [u8; 32]);

/// Region in pixels at a pyramid level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Roi {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

/// Persistent AI result cache, implemented by SPEC-M02 `AiResultCache` (REQ-P02-28).
///
/// Entries hold no source image, absolute path or identifying data; a corrupt entry reads as
/// `None`.
pub trait AiCachePort: Send + Sync {
    fn get(&self, key: &CacheKey) -> Option<Vec<u8>>;
    fn put(&self, key: CacheKey, bytes: &[u8]);
}

/// Here and not in `literaw-ai`, which cannot depend on this crate (CHG-0037).
impl AiCachePort for literaw_ai::cache::AiResultCache {
    fn get(&self, key: &CacheKey) -> Option<Vec<u8>> {
        self.load(&key.0)
    }

    fn put(&self, key: CacheKey, bytes: &[u8]) {
        self.store(&key.0, bytes);
    }
}

/// Context shared by all analysis nodes; independent of creative params and working space.
#[must_use]
pub fn analysis_ctx_hash(
    a01: &NodeDesc,
    source_fast_hash: &str,
    orientation: u8,
    lens_profile_hash: &[u8; 32],
) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    h.update(b"analysis_ctx");
    update_str(&mut h, source_fast_hash);
    h.update(&[orientation]);
    h.update(lens_profile_hash);
    h.update(&ANALYSIS_LONG_EDGE.to_le_bytes());
    h.update(&a01.impl_version.to_le_bytes());
    *h.finalize().as_bytes()
}

/// Length-prefixed so that adjacent strings cannot be confused.
fn update_str(h: &mut blake3::Hasher, s: &str) {
    h.update(&(s.len() as u64).to_le_bytes());
    h.update(s.as_bytes());
}

fn node_hasher(node: &NodeDesc) -> blake3::Hasher {
    let mut h = blake3::Hasher::new();
    update_str(&mut h, node.id.0);
    h.update(&node.impl_version.to_le_bytes());
    h
}

/// Key of A01–A03 and A05. `models` are `id@version` strings from `models.lock`.
/// `provider_class` is deliberately not an input (DEC-033, DEC-069).
#[must_use]
pub fn analysis_key(
    node: &NodeDesc,
    params_hash: &[u8; 32],
    ctx_hash: &[u8; 32],
    models: &[&str],
) -> CacheKey {
    let mut h = node_hasher(node);
    h.update(params_hash);
    h.update(ctx_hash);
    for model in models {
        update_str(&mut h, model);
    }
    CacheKey(*h.finalize().as_bytes())
}

/// Key of an A04 mask tile: the A03 (or A05) key plus `(class, face_idx, level, roi)`.
#[must_use]
pub fn mask_key(
    node: &NodeDesc,
    source: &CacheKey,
    class: &str,
    face_idx: u32,
    level: u8,
    roi: Roi,
) -> CacheKey {
    let mut h = node_hasher(node);
    h.update(&source.0);
    update_str(&mut h, class);
    h.update(&face_idx.to_le_bytes());
    h.update(&[level]);
    for v in [roi.x, roi.y, roi.w, roi.h] {
        h.update(&v.to_le_bytes());
    }
    CacheKey(*h.finalize().as_bytes())
}

/// Returns the cached result for `key`, running `infer` and storing its output only on a miss.
///
/// # Errors
/// Propagates the error of `infer`; nothing is stored in that case.
pub fn run_cached<E>(
    port: &dyn AiCachePort,
    key: CacheKey,
    infer: impl FnOnce() -> Result<Vec<u8>, E>,
) -> Result<Vec<u8>, E> {
    if let Some(bytes) = port.get(&key) {
        return Ok(bytes);
    }
    let bytes = infer()?;
    port.put(key, &bytes);
    Ok(bytes)
}

/// Runs an analysis node (`A01`–`A05`) against `port`, emitting a `node` span with
/// `{id, level, cache = hit|miss, ms}` and optional `model` for A02/A03 (REQ-P02-32).
///
/// # Errors
/// Propagates the error of `infer`; nothing is stored in that case.
pub fn run_analysis_cached<E>(
    node: NodeId,
    level: u8,
    model: Option<&str>,
    port: &dyn AiCachePort,
    key: CacheKey,
    infer: impl FnOnce() -> Result<Vec<u8>, E>,
) -> Result<Vec<u8>, E> {
    let cached = port.get(&key);
    let span = debug_span!(
        "node",
        id = node.0,
        level,
        cache = if cached.is_some() { "hit" } else { "miss" },
        ms = field::Empty,
        model = field::Empty
    );
    if let Some(m) = model {
        span.record("model", m);
    }
    let _entered = span.enter();
    let start = Instant::now();
    let result = if let Some(bytes) = cached {
        Ok(bytes)
    } else {
        let bytes = infer()?;
        port.put(key, &bytes);
        Ok(bytes)
    };
    span.record("ms", start.elapsed().as_secs_f64() * 1e3);
    result
}

/// Result of resolving an `A04` mask input for `N14`/`N15` without blocking the frame
/// (REQ-P02-30).
#[derive(Debug, Clone)]
pub struct MaskResolution {
    pub entry: Arc<CacheEntry>,
    /// `true` when background analysis is still running and an all-zero mask was substituted.
    pub analyzing: bool,
}

/// All-zero mask entry for `A04` covering `roi` at `level` (REQ-P02-30).
#[must_use]
pub fn empty_mask_entry(roi: Roi, level: u8, session: impl Into<String>) -> CacheEntry {
    let pixels = roi.w as usize * roi.h as usize;
    let data: Arc<[f32]> = vec![0.0f32; pixels].into();
    let bytes = size_of_val(&*data) as u64;
    CacheEntry::new(
        CachePayload::Cpu(data),
        bytes,
        NodeId("A04"),
        level,
        session.into(),
    )
}

/// Context that affects every pixel node (REQ-P02-12).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RenderCtx {
    pub source_fast_hash: String,
    pub decoder_version: String,
    pub working_space: &'static str,
    /// Hash of the monitor ICC profile (N18 preview).
    pub display_profile: Option<[u8; 16]>,
    pub adapter: AdapterClass,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AdapterClass {
    Gpu,
    Cpu,
}

/// Key of a pixel node (REQ-P02-12). `params_hash` covers `node.sections`; `key_ext` carries
/// node-specific inputs (N04: `nodes::demosaic::key_ext`, REQ-P02-35) and is empty otherwise.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn cache_key(
    node: &NodeDesc,
    params_hash: &[u8; 32],
    inputs: &[CacheKey],
    key_ext: &[u8],
    roi: Roi,
    level: u8,
    q: Quality,
    ctx: &RenderCtx,
) -> CacheKey {
    let mut h = node_hasher(node);
    h.update(params_hash);
    h.update(&(inputs.len() as u64).to_le_bytes());
    for input in inputs {
        h.update(&input.0);
    }
    h.update(&(key_ext.len() as u64).to_le_bytes());
    h.update(key_ext);
    for v in [roi.x, roi.y, roi.w, roi.h] {
        h.update(&v.to_le_bytes());
    }
    h.update(&[level, q as u8, ctx.adapter as u8]);
    update_str(&mut h, &ctx.source_fast_hash);
    update_str(&mut h, &ctx.decoder_version);
    update_str(&mut h, ctx.working_space);
    h.update(&[u8::from(ctx.display_profile.is_some())]);
    h.update(&ctx.display_profile.unwrap_or_default());
    CacheKey(*h.finalize().as_bytes())
}

/// Cached data. `Gpu` holds an opaque `literaw-gpu` handle and counts against the GPU budget.
#[derive(Debug, Clone)]
pub enum CachePayload {
    Gpu(Arc<dyn Any + Send + Sync>),
    Cpu(Arc<[f32]>),
    CpuU16(Arc<[u16]>),
}

#[derive(Debug)]
pub struct CacheEntry {
    pub payload: CachePayload,
    pub bytes: u64,
    pub node: NodeId,
    pub level: u8,
    pub priority: u8,
    /// Session that inserted the entry, for `clear_session`.
    pub session: String,
}

impl CacheEntry {
    #[must_use]
    pub fn new(
        payload: CachePayload,
        bytes: u64,
        node: NodeId,
        level: u8,
        session: String,
    ) -> Self {
        let priority = match node.0 {
            "N04" | "N05" | "N06" => 3,
            "N08" | "N14" | "A04" => 2,
            _ => 1,
        };
        Self {
            payload,
            bytes,
            node,
            level,
            priority,
            session,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CacheBudget {
    pub gpu_bytes: u64,
    pub cpu_bytes: u64,
}

impl CacheBudget {
    /// GPU: `min(0.45·VRAM, 1.5 GB)`; shared memory or unknown VRAM: `min(0.25·free RAM, 1 GB)`;
    /// CPU: 512 MB (REQ-P02-13).
    #[must_use]
    pub fn detect(vram_bytes: Option<u64>, is_uma: bool, ram_avail: u64) -> Self {
        const GB: u64 = 1 << 30;
        let gpu_bytes = match vram_bytes {
            Some(vram) if !is_uma => (vram / 20 * 9).min(3 * GB / 2),
            _ => (ram_avail / 4).min(GB),
        };
        Self {
            gpu_bytes,
            cpu_bytes: GB / 2,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CacheStats {
    pub gpu_bytes: u64,
    pub cpu_bytes: u64,
    pub hits: u64,
    pub misses: u64,
    pub evictions: u64,
}

#[derive(Debug, thiserror::Error)]
pub enum CacheError {
    #[error("over budget")]
    OverBudget,
    /// Raised by executors when allocating a payload fails (REQ-P02-17).
    #[error("alloc failed")]
    Alloc,
}

/// Byte-bounded content-addressed cache (REQ-P02-13). Lock only inside `get`/`insert`, never
/// while computing a node.
pub trait NodeCache: Send + Sync {
    fn get(&self, key: &CacheKey) -> Option<Arc<CacheEntry>>;
    /// May evict other entries.
    ///
    /// # Errors
    /// `CacheError::OverBudget` if the entry alone exceeds its pool budget.
    fn insert(&self, key: CacheKey, entry: CacheEntry) -> Result<Arc<CacheEntry>, CacheError>;
    /// Evicts until each pool (GPU, CPU) holds at most `target_bytes`.
    fn evict_to(&self, target_bytes: u64);
    /// Evicts until each pool holds at most half of its own budget, after a failed allocation
    /// (REQ-P02-17).
    fn relieve(&self);
    /// Reduces the GPU cache budget by `ai_bytes` currently held by M02 AI models and evicts
    /// excess GPU entries so node cache + AI VRAM never stack (REQ-P02-29).
    fn set_ai_vram_reserved(&self, _ai_bytes: u64) {}
    fn stats(&self) -> CacheStats;
    fn clear_session(&self, session: &str);
}

struct Slot {
    entry: Arc<CacheEntry>,
    used: u64,
}

impl Slot {
    /// The smallest rank is evicted first: lowest priority, then largest level, then least
    /// recently used.
    // shortcut: strict tiers, so stale high-priority entries stay until same-priority inserts or
    // `clear_session` push them out; add age weighting if hit-rate measurements ask for it.
    fn rank(&self) -> (u8, Reverse<u8>, u64) {
        (self.entry.priority, Reverse(self.entry.level), self.used)
    }
}

fn is_gpu(entry: &CacheEntry) -> bool {
    matches!(entry.payload, CachePayload::Gpu(_))
}

#[derive(Default)]
struct State {
    slots: HashMap<CacheKey, Slot>,
    tick: u64,
    stats: CacheStats,
    ai_reserved_gpu_bytes: u64,
}

impl State {
    fn used_mut(&mut self, gpu: bool) -> &mut u64 {
        if gpu {
            &mut self.stats.gpu_bytes
        } else {
            &mut self.stats.cpu_bytes
        }
    }

    fn remove(&mut self, key: &CacheKey) {
        if let Some(slot) = self.slots.remove(key) {
            *self.used_mut(is_gpu(&slot.entry)) -= slot.entry.bytes;
        }
    }

    // shortcut: O(n) victim scan per eviction; index by rank if entries reach tens of thousands.
    fn evict(&mut self, gpu: bool, target: u64) {
        while *self.used_mut(gpu) > target {
            let victim = self
                .slots
                .iter()
                .filter(|(_, s)| is_gpu(&s.entry) == gpu)
                .min_by_key(|(_, s)| s.rank())
                .map(|(k, _)| *k);
            let Some(key) = victim else { break };
            self.remove(&key);
            self.stats.evictions += 1;
        }
    }
}

/// In-memory [`NodeCache`].
pub struct MemoryNodeCache {
    budget: CacheBudget,
    state: Mutex<State>,
}

impl MemoryNodeCache {
    #[must_use]
    pub fn new(budget: CacheBudget) -> Self {
        Self {
            budget,
            state: Mutex::default(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Effective GPU cache budget after subtracting VRAM reserved by M02 AI models (REQ-P02-29).
    #[must_use]
    pub fn effective_gpu_budget(&self) -> u64 {
        let state = self.state();
        self.budget
            .gpu_bytes
            .saturating_sub(state.ai_reserved_gpu_bytes)
    }
}

impl NodeCache for MemoryNodeCache {
    fn get(&self, key: &CacheKey) -> Option<Arc<CacheEntry>> {
        let mut state = self.state();
        state.tick += 1;
        let tick = state.tick;
        let found = state.slots.get_mut(key).map(|slot| {
            slot.used = tick;
            Arc::clone(&slot.entry)
        });
        if found.is_some() {
            state.stats.hits += 1;
        } else {
            state.stats.misses += 1;
        }
        found
    }

    fn insert(&self, key: CacheKey, entry: CacheEntry) -> Result<Arc<CacheEntry>, CacheError> {
        let gpu = is_gpu(&entry);
        let entry = Arc::new(entry);
        let mut state = self.state();
        let budget = if gpu {
            self.budget
                .gpu_bytes
                .saturating_sub(state.ai_reserved_gpu_bytes)
        } else {
            self.budget.cpu_bytes
        };
        if entry.bytes > budget {
            return Err(CacheError::OverBudget);
        }
        state.remove(&key);
        // Make room first so the new entry is never its own victim.
        state.evict(gpu, budget - entry.bytes);
        state.tick += 1;
        let slot = Slot {
            entry: Arc::clone(&entry),
            used: state.tick,
        };
        *state.used_mut(gpu) += entry.bytes;
        state.slots.insert(key, slot);
        Ok(entry)
    }

    fn evict_to(&self, target_bytes: u64) {
        let mut state = self.state();
        state.evict(true, target_bytes);
        state.evict(false, target_bytes);
    }

    fn relieve(&self) {
        let mut state = self.state();
        let gpu_budget = self
            .budget
            .gpu_bytes
            .saturating_sub(state.ai_reserved_gpu_bytes);
        state.evict(true, gpu_budget / 2);
        state.evict(false, self.budget.cpu_bytes / 2);
    }

    fn set_ai_vram_reserved(&self, ai_bytes: u64) {
        let mut state = self.state();
        state.ai_reserved_gpu_bytes = ai_bytes;
        let gpu_budget = self.budget.gpu_bytes.saturating_sub(ai_bytes);
        state.evict(true, gpu_budget);
    }

    fn stats(&self) -> CacheStats {
        self.state().stats
    }

    fn clear_session(&self, session: &str) {
        let mut state = self.state();
        let keys: Vec<CacheKey> = state
            .slots
            .iter()
            .filter(|(_, s)| s.entry.session == session)
            .map(|(k, _)| *k)
            .collect();
        for key in keys {
            state.remove(&key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::graph::{PipelineGraph, Purpose};
    use crate::graph::registry::default_registry;
    use crate::params::SourceKind;
    use proptest::prelude::*;

    #[derive(Default)]
    struct MemPort(Mutex<HashMap<CacheKey, Vec<u8>>>);

    impl AiCachePort for MemPort {
        fn get(&self, key: &CacheKey) -> Option<Vec<u8>> {
            self.0.lock().expect("lock").get(key).cloned()
        }
        fn put(&self, key: CacheKey, bytes: &[u8]) {
            self.0.lock().expect("lock").insert(key, bytes.to_vec());
        }
    }

    fn node(id: &'static str) -> &'static NodeDesc {
        default_registry().get(NodeId(id)).expect("node")
    }

    type KeyInput = (usize, u32, u8, u8, Vec<String>);

    fn key_of((id, impl_version, params, ctx, models): &KeyInput) -> CacheKey {
        let mut desc = *node(["A01", "A02", "A03", "A05"][*id]);
        desc.impl_version = *impl_version;
        let models: Vec<&str> = models.iter().map(String::as_str).collect();
        analysis_key(&desc, &[*params; 32], &[*ctx; 32], &models)
    }

    fn key_input() -> impl Strategy<Value = KeyInput> {
        (
            0usize..4,
            1u32..3,
            0u8..2,
            0u8..2,
            prop::collection::vec("[ab@;]{0,3}", 0..3),
        )
    }

    proptest! {
        // TC-UNIT-PIPE-021, TC-UNIT-PIPE-009
        #[test]
        fn analysis_keys_are_equal_iff_inputs_are_equal(a in key_input(), b in key_input()) {
            prop_assert_eq!(key_of(&a), key_of(&a));
            prop_assert_eq!(key_of(&a) == key_of(&b), a == b);
        }
    }

    // TC-UNIT-PIPE-021
    #[test]
    fn analysis_ctx_hash_changes_with_each_input() {
        let a01 = node("A01");
        let base = analysis_ctx_hash(a01, "b3:aa", 1, &[0; 32]);
        assert_eq!(base, analysis_ctx_hash(a01, "b3:aa", 1, &[0; 32]));
        assert_ne!(base, analysis_ctx_hash(a01, "b3:ab", 1, &[0; 32]));
        assert_ne!(base, analysis_ctx_hash(a01, "b3:aa", 6, &[0; 32]));
        assert_ne!(base, analysis_ctx_hash(a01, "b3:aa", 1, &[1; 32]));
        let mut bumped = *a01;
        bumped.impl_version += 1;
        assert_ne!(base, analysis_ctx_hash(&bumped, "b3:aa", 1, &[0; 32]));
    }

    // TC-UNIT-PIPE-021
    #[test]
    fn mask_key_changes_with_each_input() {
        let a04 = node("A04");
        let roi = Roi {
            x: 0,
            y: 0,
            w: 8,
            h: 8,
        };
        let src = CacheKey([1; 32]);
        let base = mask_key(a04, &src, "skin", 0, 0, roi);
        assert_eq!(base, mask_key(a04, &src, "skin", 0, 0, roi));
        for other in [
            mask_key(a04, &CacheKey([2; 32]), "skin", 0, 0, roi),
            mask_key(a04, &src, "hair", 0, 0, roi),
            mask_key(a04, &src, "skin", 1, 0, roi),
            mask_key(a04, &src, "skin", 0, 1, roi),
            mask_key(a04, &src, "skin", 0, 0, Roi { x: 1, ..roi }),
        ] {
            assert_ne!(base, other);
        }
    }

    #[test]
    fn failed_inference_is_not_cached() {
        let port = MemPort::default();
        let key = CacheKey([7; 32]);
        assert_eq!(run_cached(&port, key, || Err("boom")), Err("boom"));
        assert_eq!(port.get(&key), None);
    }

    // TC-INT-PIPE-020 (mock executor; background cancellation needs the T-P02-11 scheduler)
    #[test]
    fn repeated_renders_reuse_analysis_and_orientation_reruns_it() {
        let port = MemPort::default();
        let graph = PipelineGraph::build(default_registry(), SourceKind::Raw, Purpose::Preview)
            .expect("graph");
        let mut runs: Vec<NodeId> = Vec::new();
        let mut run = |orientation: u8| {
            let ctx = analysis_ctx_hash(node("A01"), "b3:aa", orientation, &[0; 32]);
            for &id in graph
                .topo()
                .iter()
                .filter(|id| ["A01", "A02", "A03"].contains(&id.0))
            {
                let key = analysis_key(node(id.0), &[0; 32], &ctx, &["m@1"]);
                run_cached(&port, key, || {
                    runs.push(id);
                    Ok::<_, ()>(vec![1])
                })
                .expect("mock inference");
            }
        };
        // Tone params are not an input of any analysis key, so 50 drags hit the cache.
        for _ in 0..50 {
            run(1);
        }
        run(6);
        let expected = ["A01", "A02", "A03", "A01", "A02", "A03"].map(NodeId);
        assert_eq!(runs, expected);
    }

    const MB: u64 = 1 << 20;
    const ROI: Roi = Roi {
        x: 0,
        y: 0,
        w: 1,
        h: 1,
    };

    fn ctx() -> RenderCtx {
        RenderCtx {
            source_fast_hash: "b3:aa".into(),
            decoder_version: "libraw-0.21@x".into(),
            working_space: "rec2020_linear",
            display_profile: None,
            adapter: AdapterClass::Gpu,
        }
    }

    fn entry(node: &'static str, level: u8, bytes: u64) -> CacheEntry {
        let payload = CachePayload::Gpu(Arc::new(()));
        CacheEntry::new(payload, bytes, NodeId(node), level, "s".into())
    }

    fn key(i: u32) -> CacheKey {
        let mut k = [0; 32];
        k[..4].copy_from_slice(&i.to_le_bytes());
        CacheKey(k)
    }

    fn cache_of(gpu_bytes: u64, cpu_bytes: u64) -> MemoryNodeCache {
        MemoryNodeCache::new(CacheBudget {
            gpu_bytes,
            cpu_bytes,
        })
    }

    type PixelInput = ([u8; 5], Vec<u8>, Vec<u8>, [u32; 4], bool, Option<u8>);

    #[allow(clippy::many_single_char_names)]
    fn pixel_key((v, inputs, ext, roi, cpu, icc): &PixelInput) -> CacheKey {
        let [id, impl_version, params, level, quality] = *v;
        let mut desc = *node(["N04", "N07"][usize::from(id)]);
        desc.impl_version = u32::from(impl_version);
        let inputs: Vec<CacheKey> = inputs.iter().map(|&i| key(i.into())).collect();
        let [x, y, w, h] = *roi;
        let mut c = ctx();
        if *cpu {
            c.adapter = AdapterClass::Cpu;
        }
        c.display_profile = icc.map(|b| [b; 16]);
        let q = [Quality::Interactive, Quality::Settled, Quality::Export][usize::from(quality)];
        let roi = Roi { x, y, w, h };
        cache_key(&desc, &[params; 32], &inputs, ext, roi, level, q, &c)
    }

    fn pixel_input() -> impl Strategy<Value = PixelInput> {
        (
            [0u8..2, 0u8..2, 0u8..2, 0u8..2, 0u8..3],
            prop::collection::vec(0u8..2, 0..3),
            prop::collection::vec(0u8..2, 0..3),
            [0u32..2, 0u32..2, 0u32..2, 0u32..2],
            any::<bool>(),
            prop::option::of(0u8..2),
        )
    }

    proptest! {
        // TC-UNIT-PIPE-009
        #[test]
        fn pixel_keys_are_equal_iff_inputs_are_equal(a in pixel_input(), b in pixel_input()) {
            prop_assert_eq!(pixel_key(&a), pixel_key(&a));
            prop_assert_eq!(pixel_key(&a) == pixel_key(&b), a == b);
        }
    }

    // TC-UNIT-PIPE-009
    #[test]
    fn pixel_key_depends_on_every_ctx_string() {
        let k = |c: RenderCtx| {
            cache_key(
                node("N07"),
                &[0; 32],
                &[],
                &[],
                ROI,
                0,
                Quality::Settled,
                &c,
            )
        };
        let mut source = ctx();
        source.source_fast_hash = "b3:ab".into();
        let mut decoder = ctx();
        decoder.decoder_version = "libraw-0.22@x".into();
        let mut space = ctx();
        space.working_space = "prophoto_linear";
        for other in [source, decoder, space] {
            assert_ne!(k(ctx()), k(other));
        }
    }

    // TC-UNIT-PIPE-009: A -> B -> A renders A the second time without any dispatch.
    #[test]
    fn returning_to_earlier_params_hits_the_cache() {
        let cache = cache_of(MB, 0);
        let graph = PipelineGraph::build(default_registry(), SourceKind::Raw, Purpose::Preview)
            .expect("graph");
        let render = |params: u8| {
            let mut upstream: Vec<CacheKey> = Vec::new();
            let mut misses = 0;
            for id in graph.topo().iter().filter(|id| id.0.starts_with('N')) {
                let k = cache_key(
                    node(id.0),
                    &[params; 32],
                    &upstream,
                    &[],
                    ROI,
                    0,
                    Quality::Settled,
                    &ctx(),
                );
                if cache.get(&k).is_none() {
                    misses += 1;
                    cache.insert(k, entry(id.0, 0, 16)).expect("fits");
                }
                upstream = vec![k];
            }
            misses
        };
        assert!(render(1) > 0);
        assert!(render(2) > 0);
        assert_eq!(render(1), 0);
    }

    // TC-UNIT-PIPE-003
    #[test]
    fn budget_holds_and_low_priority_is_evicted_first() {
        let cache = cache_of(256 * MB, 0);
        let base = [(0, "N04"), (1, "N05"), (2, "N06")];
        for (i, id) in base {
            cache.insert(key(i), entry(id, 2, 8 * MB)).expect("fits");
        }
        let (mut seed, mut total, mut i) = (7u32, 0, 100);
        while total < 1024 * MB {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let id = ["N07", "N08", "A04", "A02", "N15"][(seed >> 8) as usize % 5];
            let bytes = (1 + u64::from(seed >> 16) % 16) * MB;
            let level = u8::try_from((seed >> 4) % 3).expect("small");
            cache.insert(key(i), entry(id, level, bytes)).expect("fits");
            assert!(cache.stats().gpu_bytes <= 256 * MB);
            total += bytes;
            i += 1;
        }
        for (i, _) in base {
            assert!(cache.get(&key(i)).is_some(), "base entry {i} evicted");
        }
        assert!(cache.stats().evictions > 0);
    }

    // TC-UNIT-PIPE-003
    #[test]
    fn within_one_priority_larger_level_then_older_entry_goes_first() {
        let cache = cache_of(30, 0);
        cache.insert(key(1), entry("N07", 2, 10)).expect("fits");
        cache.insert(key(2), entry("N07", 0, 10)).expect("fits");
        cache.insert(key(3), entry("N07", 0, 10)).expect("fits");
        cache.insert(key(4), entry("N07", 0, 10)).expect("fits");
        assert!(cache.get(&key(1)).is_none());
        assert!(cache.get(&key(2)).is_some());
        cache.insert(key(5), entry("N07", 0, 10)).expect("fits");
        assert!(
            cache.get(&key(3)).is_none(),
            "2 was touched, so 3 is oldest"
        );
    }

    // TC-UNIT-PIPE-003
    #[test]
    fn oversized_replace_clear_session_and_evict_to() {
        let cache = cache_of(100, 50);
        let used = || (cache.stats().gpu_bytes, cache.stats().cpu_bytes);
        assert!(matches!(
            cache.insert(key(1), entry("N07", 0, 101)),
            Err(CacheError::OverBudget)
        ));
        cache.insert(key(1), entry("N07", 0, 60)).expect("fits");
        cache.insert(key(1), entry("N07", 0, 40)).expect("fits");
        assert_eq!(used(), (40, 0));
        let payload = CachePayload::Cpu(Arc::from([0.0f32]));
        let cpu = CacheEntry::new(payload, 30, NodeId("N00"), 0, "t".into());
        cache.insert(key(2), cpu).expect("fits");
        assert_eq!(used(), (40, 30));
        cache.clear_session("t");
        assert_eq!(used(), (40, 0));
        cache.evict_to(10);
        assert_eq!(used(), (0, 0));
    }

    #[test]
    fn relieve_halves_each_pool_against_its_own_budget() {
        let cache = cache_of(40, 0);
        for i in 0..4 {
            cache.insert(key(i), entry("N07", 0, 10)).expect("fits");
        }
        cache.relieve();
        assert_eq!(cache.stats().gpu_bytes, 20);
    }

    #[test]
    fn budget_detection() {
        const GB: u64 = 1 << 30;
        let gpu = |vram, uma, ram| CacheBudget::detect(vram, uma, ram).gpu_bytes;
        assert_eq!(gpu(Some(2 * GB), false, 0), 2 * GB / 20 * 9);
        assert_eq!(gpu(Some(8 * GB), false, 0), 3 * GB / 2);
        assert_eq!(gpu(Some(8 * GB), true, 2 * GB), GB / 2);
        assert_eq!(gpu(None, false, 16 * GB), GB);
        assert_eq!(CacheBudget::detect(None, true, 0).cpu_bytes, GB / 2);
    }
}
