//! SPEC-P02 T-P02-20 — VRAM delegation to M02, empty mask when analysis is not ready,
//! intentional disk cache miss on `models.lock` change, and `node` spans for A01–A04
//! (REQ-P02-27, -28, -29, -30, -32; AC-P02-20, AC-P02-21).
#![allow(clippy::expect_used)]

use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use literaw_ai::cache::AiResultCache;
use literaw_ai::pool::{SessionPool, VideoMemory};
use literaw_ai::runtime::{
    AiError, InferenceBackend, ModelLock, Precision, Provider, ResolvedModel, Session,
    SessionStats, TensorOwned, TensorSpec, TensorView,
};
use literaw_core::graph::{
    AI_CPU_FALLBACK, AiCachePort, AnalysisStatus, CacheBudget, CacheEntry, CacheError, CacheKey,
    CachePayload, MemoryNodeCache, NodeCache, NodeId, Quality, RenderRequest, RenderScheduler,
    RequestKind, Roi, analysis_ctx_hash, analysis_key, default_registry, mask_key,
    render_degrading, resolve_mask, run_analysis_cached, run_analysis_delegated, sync_ai_vram,
};
use tokio_util::sync::CancellationToken;
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing_subscriber::layer::{Context, Layer, SubscriberExt};

// ───────────────────── Global span recorder (single-binary safe) ─────────────────────

type FieldMap = HashMap<&'static str, String>;

#[derive(Clone, Debug)]
struct RecordedSpan {
    fields: FieldMap,
}

#[derive(Clone, Default)]
struct SpanRecorder(Arc<Mutex<Vec<(Id, FieldMap)>>>);

struct FieldVisitor<'a>(&'a mut FieldMap);

impl Visit for FieldVisitor<'_> {
    fn record_str(&mut self, field: &Field, value: &str) {
        self.0.insert(field.name(), value.to_owned());
    }
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.0.insert(field.name(), format!("{value:?}"));
    }
}

impl<S: tracing::Subscriber> Layer<S> for SpanRecorder {
    fn on_new_span(&self, attrs: &Attributes<'_>, id: &Id, _: Context<'_, S>) {
        if attrs.metadata().name() == "node" {
            let mut fields = HashMap::new();
            attrs.record(&mut FieldVisitor(&mut fields));
            self.0.lock().expect("lock").push((id.clone(), fields));
        }
    }

    fn on_record(&self, id: &Id, values: &Record<'_>, _: Context<'_, S>) {
        let mut spans = self.0.lock().expect("lock");
        if let Some((_, fields)) = spans.iter_mut().rev().find(|(i, _)| i == id) {
            values.record(&mut FieldVisitor(fields));
        }
    }
}

fn recorder() -> &'static SpanRecorder {
    static RECORDER: OnceLock<SpanRecorder> = OnceLock::new();
    RECORDER.get_or_init(|| {
        let rec = SpanRecorder::default();
        let sub = tracing_subscriber::registry().with(rec.clone());
        let _ = tracing::subscriber::set_global_default(sub);
        rec
    })
}

fn span_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

fn capture_spans(f: impl FnOnce()) -> Vec<RecordedSpan> {
    let _guard = span_lock().lock().expect("span lock");
    let rec = recorder();
    let start_len = rec.0.lock().expect("lock").len();
    f();
    let spans = rec.0.lock().expect("lock");
    spans[start_len..]
        .iter()
        .map(|(_, fields)| RecordedSpan {
            fields: fields.clone(),
        })
        .collect()
}

// ───────────────────── Helpers ─────────────────────

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("literaw_p02_20_{tag}_{}_{n}", std::process::id()));
        fs::create_dir_all(&path).expect("create temp dir");
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn render_req(kind: RequestKind, rev: u32) -> RenderRequest {
    RenderRequest {
        kind,
        session_id: "s1".into(),
        rev,
        roi: Roi {
            x: 0,
            y: 0,
            w: 64,
            h: 32,
        },
        level: 1,
        quality: Quality::Settled,
        first_dirty: None,
    }
}

fn gpu_entry(node: &'static str, bytes: u64) -> CacheEntry {
    CacheEntry::new(
        CachePayload::Gpu(Arc::new(())),
        bytes,
        NodeId(node),
        0,
        "s1".into(),
    )
}

fn cache_key_n(n: u32) -> CacheKey {
    let mut k = [0u8; 32];
    k[..4].copy_from_slice(&n.to_le_bytes());
    CacheKey(k)
}

// ───────────────────── Mock M02 backend for SessionPool ─────────────────────

struct DummySession {
    stats: SessionStats,
}

impl Session for DummySession {
    fn run(
        &mut self,
        _inputs: &[TensorView<'_>],
        _cancel: &CancellationToken,
    ) -> Result<Vec<TensorOwned>, AiError> {
        Ok(Vec::new())
    }
    fn stats(&self) -> &SessionStats {
        &self.stats
    }
    fn input_specs(&self) -> &[TensorSpec] {
        &[]
    }
    fn output_specs(&self) -> &[TensorSpec] {
        &[]
    }
}

struct DummyBackend;

impl InferenceBackend for DummyBackend {
    fn name(&self) -> &'static str {
        "dummy"
    }
    fn probe(&self) -> Result<Vec<Provider>, AiError> {
        Ok(vec![
            Provider::DirectMl { adapter_luid: 1 },
            Provider::OrtCpu { threads: 4 },
        ])
    }
    fn load(
        &self,
        _model: &ResolvedModel,
        provider: &Provider,
        precision: Precision,
    ) -> Result<Box<dyn Session>, AiError> {
        Ok(Box::new(DummySession {
            stats: SessionStats {
                create_ms: 1.0,
                provider: Some(provider.clone()),
                precision: Some(precision),
                nodes_per_provider: Vec::new(),
                vram_delta_mb: None,
            },
        }))
    }
}

fn resolved_model(id: &str, version: &str, min_vram_mb: u32, sha_byte: u8) -> ResolvedModel {
    let sha = format!("{sha_byte:02x}").repeat(32);
    let json = serde_json::json!({
        "schema_version": 2,
        "lock_seq": 1,
        "generated_by": "test",
        "models": [{
            "id": id,
            "version": version,
            "task": "face_detection",
            "source": {
                "url": "https://example.invalid/model",
                "retrieved_on": "2026-01-01"
            },
            "licenses": {},
            "verdict": "GREEN",
            "commercial": "yes",
            "notice_files": [],
            "ship": true,
            "dev_only": false,
            "requirements": {
                "min_vram_mb": min_vram_mb,
                "providers": ["directml", "cpu"]
            },
            "files": [{
                "name": format!("{id}.onnx"),
                "sha256": sha,
                "size": 1024,
                "format": "onnx",
                "precision": "fp32"
            }]
        }]
    });
    let lock = ModelLock::parse(json.to_string().as_bytes()).expect("parse lock");
    let entry = Arc::new(lock.models.into_iter().next().expect("entry"));
    let file = entry.files[0].clone();
    ResolvedModel {
        entry,
        file,
        path: PathBuf::from(format!("{id}.onnx")),
    }
}

// ───────────────────── TC-UNIT-PIPE-021 (AC-P02-21, REQ-P02-27, -28) ─────────────────────

// TC-UNIT-PIPE-021: when models.lock changes model@version, the old disk entry is an intentional
// miss (not deleted) and the new entry is written; a corrupt disk entry misses without panicking.
#[test]
fn models_lock_version_change_is_intentional_miss_and_corrupt_entry_recovers() {
    let _guard = span_lock().lock().expect("span lock");
    let tmp = TempDir::new("lock_miss");
    let cache = AiResultCache::open(tmp.0.join("ai"), tmp.0.join("idx.sqlite"), 16 << 20)
        .expect("open AiResultCache");
    let a01 = default_registry().get(NodeId("A01")).expect("A01");
    let a02 = default_registry().get(NodeId("A02")).expect("A02");
    let ctx = analysis_ctx_hash(a01, "b3:img1", 1, &[0u8; 32]);
    let params_hash = [0u8; 32];

    let key_v1 = analysis_key(a02, &params_hash, &ctx, &["face_det@1.0.0"]);
    let key_v2 = analysis_key(a02, &params_hash, &ctx, &["face_det@1.1.0"]);
    assert_ne!(key_v1, key_v2);

    let mut runs = 0u32;
    let out1 = run_analysis_cached(
        NodeId("A02"),
        0,
        Some("face_det@1.0.0"),
        &cache,
        key_v1,
        || {
            runs += 1;
            Ok::<_, ()>(b"faces_v1".to_vec())
        },
    )
    .expect("v1");
    assert_eq!(out1, b"faces_v1");
    assert_eq!(runs, 1);

    // Same models.lock -> hit.
    let out1_hit = run_analysis_cached(
        NodeId("A02"),
        0,
        Some("face_det@1.0.0"),
        &cache,
        key_v1,
        || {
            runs += 1;
            Ok::<_, ()>(b"unexpected".to_vec())
        },
    )
    .expect("v1 hit");
    assert_eq!(out1_hit, b"faces_v1");
    assert_eq!(runs, 1);

    // models.lock bumped to 1.1.0 -> intentional miss, new entry written, old entry preserved.
    let out2 = run_analysis_cached(
        NodeId("A02"),
        0,
        Some("face_det@1.1.0"),
        &cache,
        key_v2,
        || {
            runs += 1;
            Ok::<_, ()>(b"faces_v2".to_vec())
        },
    )
    .expect("v2");
    assert_eq!(out2, b"faces_v2");
    assert_eq!(runs, 2);
    assert_eq!(
        cache.get(&key_v1),
        Some(b"faces_v1".to_vec()),
        "old entry must remain on disk (LRU/TTL managed by M02)"
    );
    assert_eq!(cache.get(&key_v2), Some(b"faces_v2".to_vec()));

    // Corrupt the v2 file on disk -> read returns miss without panic, recomputes cleanly.
    let hex = blake3::Hash::from(key_v2.0).to_hex();
    let v2_path = tmp.0.join("ai").join(&hex[..2]).join(format!("{hex}.lrai"));
    fs::write(&v2_path, b"CORRUPTED_BYTES").expect("corrupt file");

    let out2_rebuilt = run_analysis_cached(
        NodeId("A02"),
        0,
        Some("face_det@1.1.0"),
        &cache,
        key_v2,
        || {
            runs += 1;
            Ok::<_, ()>(b"faces_v2_rebuilt".to_vec())
        },
    )
    .expect("rebuilt");
    assert_eq!(out2_rebuilt, b"faces_v2_rebuilt");
    assert_eq!(runs, 3);
    assert_eq!(cache.get(&key_v2), Some(b"faces_v2_rebuilt".to_vec()));
}

// ───────────────────── TC-INT-PIPE-015 extended (AC-P02-21, REQ-P02-29) ─────────────────────

// TC-INT-PIPE-015: VRAM delegation to M02 shrinks NodeCache GPU budget (no stacking) and emits
// dev://degraded{reason:"ai_cpu_fallback"} when VRAM exceeds budget and AI falls back to CPU.
#[test]
fn vram_delegation_shrinks_gpu_cache_and_emits_ai_cpu_fallback() {
    const MB: u64 = 1_000_000;
    const BASE_GPU_BUDGET: u64 = 500 * MB;

    let cache = MemoryNodeCache::new(CacheBudget {
        gpu_bytes: BASE_GPU_BUDGET,
        cpu_bytes: 64 * MB,
    });
    // Fill GPU node cache with 400 MB.
    for i in 0..4u32 {
        cache
            .insert(cache_key_n(i), gpu_entry("N07", 100 * MB))
            .expect("fits");
    }
    assert_eq!(cache.stats().gpu_bytes, 400 * MB);

    // M02 SessionPool with OS VRAM budget = 800 MB -> ai_budget_mb = 0.4 * 800 = 320 MB.
    let pool = SessionPool::new(
        || Ok(Box::new(DummyBackend)),
        |_| {
            Some(VideoMemory {
                budget: 800 * MB,
                integrated: false,
            })
        },
        Instant::now,
    );
    let candidates = [
        (Provider::DirectMl { adapter_luid: 1 }, Precision::Fp32),
        (Provider::OrtCpu { threads: 4 }, Precision::Fp32),
    ];

    // Model 1 (200 MB) fits in M02 GPU budget (320 MB) -> runs on DirectML, no degraded reason.
    let model_small = resolved_model("face_det", "1.0.0", 200, 0xaa);
    let ((), degraded) = run_analysis_delegated(&cache, pool.vram(), true, || {
        let session = pool.acquire(&candidates, |_| Ok(model_small.clone()))?;
        let provider = session.stats().provider.clone().expect("provider recorded");
        Ok::<_, AiError>(((), provider))
    })
    .expect("small model runs");
    assert_eq!(degraded, None);
    assert_eq!(pool.vram().resident_mb(), 200);
    // NodeCache GPU pool shrank by 200 MB so total (NodeCache GPU + AI VRAM) <= BASE_GPU_BUDGET.
    assert!(
        cache.stats().gpu_bytes + u64::from(pool.vram().resident_mb()) * MB <= BASE_GPU_BUDGET,
        "GPU cache ({}) + AI VRAM ({}) must not exceed base budget ({})",
        cache.stats().gpu_bytes,
        u64::from(pool.vram().resident_mb()) * MB,
        BASE_GPU_BUDGET
    );
    // Inserting an entry larger than the reduced GPU budget fails with OverBudget.
    assert!(matches!(
        cache.insert(cache_key_n(99), gpu_entry("N08", 350 * MB)),
        Err(CacheError::OverBudget)
    ));

    // Model 2 (400 MB) exceeds M02 ai_budget_mb (320 MB) -> M02 falls back to CPU ->
    // run_analysis_delegated returns Some("ai_cpu_fallback").
    let model_large = resolved_model("person_parse", "1.0.0", 400, 0xbb);
    let ((), degraded) = run_analysis_delegated(&cache, pool.vram(), true, || {
        let session = pool.acquire(&candidates, |_| Ok(model_large.clone()))?;
        let provider = session.stats().provider.clone().expect("provider recorded");
        Ok::<_, AiError>(((), provider))
    })
    .expect("large model falls back to CPU");
    assert_eq!(degraded, Some(AI_CPU_FALLBACK));
    assert_eq!(AI_CPU_FALLBACK, "ai_cpu_fallback");
    assert!(cache.stats().gpu_bytes + u64::from(pool.vram().resident_mb()) * MB <= BASE_GPU_BUDGET);

    // Dropping GPU sessions restores the NodeCache GPU budget.
    pool.drop_gpu_sessions();
    sync_ai_vram(&cache, pool.vram());
    assert_eq!(pool.vram().resident_mb(), 0);
    assert_eq!(cache.effective_gpu_budget(), BASE_GPU_BUDGET);
    assert!(
        cache
            .insert(cache_key_n(100), gpu_entry("N08", 350 * MB))
            .is_ok()
    );
}

// ───────────────────── TC-INT-PIPE-020 (AC-P02-20, REQ-P02-30, -32) ─────────────────────

// TC-INT-PIPE-020: Analysis runs independently of Render generations (50 slider drags do not
// cancel it), N14/N15 get an empty mask while analyzing without blocking, orientation change
// cancels & restarts analysis, and cancel_all cancels both lanes.
#[test]
fn analysis_is_independent_of_render_and_unready_mask_is_empty() {
    let sched = RenderScheduler::new();
    let a01 = default_registry().get(NodeId("A01")).expect("A01");
    let a04 = default_registry().get(NodeId("A04")).expect("A04");
    let ctx_orient_1 = analysis_ctx_hash(a01, "b3:photo", 1, &[0u8; 32]);
    let ctx_orient_6 = analysis_ctx_hash(a01, "b3:photo", 6, &[0u8; 32]);

    assert_eq!(sched.analysis_status(), AnalysisStatus::Idle);

    // Start background analysis for orientation 1.
    let a_gen = sched
        .submit_analysis(render_req(RequestKind::Analysis, 1), ctx_orient_1)
        .expect("analysis queued");
    assert_eq!(sched.analysis_status(), AnalysisStatus::Analyzing);
    let analysis_job = sched.next_analysis(Duration::ZERO).expect("analysis job");
    assert_eq!(analysis_job.generation, a_gen);
    assert_eq!(analysis_job.req.kind, RequestKind::Analysis);

    // Drag slider 50 times (Render requests): must NOT cancel running analysis!
    let t0 = Instant::now();
    for rev in 1..=50u32 {
        sched.on_patch(
            render_req(RequestKind::Render, rev),
            t0 + Duration::from_millis(u64::from(rev) * 10),
        );
    }
    assert!(
        !analysis_job.cancel.is_cancelled(),
        "pixel slider patches must not cancel background analysis"
    );
    assert!(sched.is_latest_analysis(a_gen));

    // Re-submitting analysis with the SAME ctx_hash is a no-op (does not cancel).
    assert_eq!(
        sched.submit_analysis(render_req(RequestKind::Analysis, 50), ctx_orient_1),
        None
    );
    assert!(!analysis_job.cancel.is_cancelled());

    // While analysis is still running, N14/N15 resolve_mask returns an empty mask without blocking.
    let cache = MemoryNodeCache::new(CacheBudget {
        gpu_bytes: 0,
        cpu_bytes: 16 << 20,
    });
    let roi = Roi {
        x: 0,
        y: 0,
        w: 16,
        h: 8,
    };
    let mkey = mask_key(a04, &CacheKey([1u8; 32]), "skin", 0, 1, roi);
    let unresolved = resolve_mask(&cache, &mkey, roi, 1, "s1", sched.analysis_status());
    assert!(unresolved.analyzing);
    assert_eq!(unresolved.entry.node, NodeId("A04"));
    let CachePayload::Cpu(pixels) = &unresolved.entry.payload else {
        panic!("expected CPU empty mask payload");
    };
    assert_eq!(pixels.len(), 16 * 8);
    assert!(pixels.iter().all(|&v| v == 0.0));

    // Once analysis completes and populates A04 cache, resolve_mask returns the cached mask.
    let real_mask = CacheEntry::new(
        CachePayload::Cpu(vec![1.0f32; 16 * 8].into()),
        (16 * 8 * 4) as u64,
        NodeId("A04"),
        1,
        "s1".into(),
    );
    cache.insert(mkey, real_mask).expect("insert mask");
    assert!(sched.mark_analysis_ready(a_gen));
    assert_eq!(sched.analysis_status(), AnalysisStatus::Ready);
    let resolved = resolve_mask(&cache, &mkey, roi, 1, "s1", sched.analysis_status());
    assert!(!resolved.analyzing);
    let CachePayload::Cpu(pixels) = &resolved.entry.payload else {
        panic!("expected CPU mask payload");
    };
    assert!(pixels.iter().all(|&v| v.to_bits() == 1.0f32.to_bits()));

    // Changing orientation changes ctx_hash -> cancels & restarts analysis.
    let a_gen2 = sched
        .submit_analysis(render_req(RequestKind::Analysis, 51), ctx_orient_6)
        .expect("restarted analysis");
    assert!(a_gen2 > a_gen);
    let analysis_job2 = sched.next_analysis(Duration::ZERO).expect("analysis job 2");
    assert!(!analysis_job2.cancel.is_cancelled());

    // Closing the image (cancel_all) cancels both render and analysis lanes.
    let render_job = sched.next(Duration::ZERO).expect("render job");
    sched.cancel_all();
    assert!(render_job.cancel.is_cancelled());
    assert!(analysis_job2.cancel.is_cancelled());
    assert!(!sched.is_latest_analysis(a_gen2));
    assert_eq!(sched.analysis_status(), AnalysisStatus::Idle);
}

// TC-INT-PIPE-020 (REQ-P02-32): span `node{id, level, cache, ms}` applies to A01-A04, with
// `model` field recorded for A02/A03.
#[test]
fn analysis_nodes_emit_node_spans_with_model_for_a02_and_a03() {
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

    let port = MemPort::default();
    let spans = capture_spans(|| {
        run_analysis_cached(NodeId("A01"), 0, None, &port, cache_key_n(1), || {
            Ok::<_, ()>(vec![1])
        })
        .expect("A01");
        run_analysis_cached(
            NodeId("A02"),
            0,
            Some("face_det@1.0.0"),
            &port,
            cache_key_n(2),
            || Ok::<_, ()>(vec![2]),
        )
        .expect("A02");
        run_analysis_cached(
            NodeId("A03"),
            0,
            Some("selfie_seg@2.0.0"),
            &port,
            cache_key_n(3),
            || Ok::<_, ()>(vec![3]),
        )
        .expect("A03 miss");
        run_analysis_cached(
            NodeId("A03"),
            0,
            Some("selfie_seg@2.0.0"),
            &port,
            cache_key_n(3),
            || Ok::<_, ()>(vec![99]),
        )
        .expect("A03 hit");
        run_analysis_cached(NodeId("A04"), 2, None, &port, cache_key_n(4), || {
            Ok::<_, ()>(vec![4])
        })
        .expect("A04");
    });

    assert_eq!(spans.len(), 5);
    assert_eq!(spans[0].fields["id"], "A01");
    assert_eq!(spans[0].fields["level"], "0");
    assert_eq!(spans[0].fields["cache"], "miss");
    assert!(spans[0].fields.contains_key("ms"));
    assert!(!spans[0].fields.contains_key("model"));

    assert_eq!(spans[1].fields["id"], "A02");
    assert_eq!(spans[1].fields["cache"], "miss");
    assert_eq!(spans[1].fields["model"], "face_det@1.0.0");
    assert!(spans[1].fields.contains_key("ms"));

    assert_eq!(spans[2].fields["id"], "A03");
    assert_eq!(spans[2].fields["cache"], "miss");
    assert_eq!(spans[2].fields["model"], "selfie_seg@2.0.0");

    assert_eq!(spans[3].fields["id"], "A03");
    assert_eq!(spans[3].fields["cache"], "hit");
    assert_eq!(spans[3].fields["model"], "selfie_seg@2.0.0");

    assert_eq!(spans[4].fields["id"], "A04");
    assert_eq!(spans[4].fields["level"], "2");
    assert_eq!(spans[4].fields["cache"], "miss");
    assert!(!spans[4].fields.contains_key("model"));
}

// Keep unused import check happy when verifying render_degrading still works with RequestKind.
#[test]
fn render_degrading_accepts_render_kind() {
    let cache = MemoryNodeCache::new(CacheBudget {
        gpu_bytes: 0,
        cpu_bytes: 1024,
    });
    let req = render_req(RequestKind::Render, 1);
    let (v, degraded) = render_degrading(
        &cache,
        &req,
        literaw_core::graph::AdapterClass::Cpu,
        |_, _| Ok(42),
    )
    .expect("ok");
    assert_eq!((v, degraded), (42, None));
}
