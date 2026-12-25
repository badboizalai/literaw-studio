//! SPEC-P02 T-P02-15 — degrade ladder under a simulated failing cache allocator
//! (REQ-P02-17, AC-P02-14).
#![allow(clippy::expect_used)]

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use literaw_core::graph::{
    AdapterClass, CacheBudget, CacheEntry, CacheError, CacheKey, CacheStats, CpuExecutor,
    ExecError, ExecRequest, LOW_MEMORY, MemoryNodeCache, NodeCache, PipelineGraph, Purpose,
    Quality, RenderCtx, RenderRequest, RequestKind, Roi, default_registry, mock_executors,
    render_degrading,
};
use literaw_core::params::{DevelopParams, SourceKind};
use tokio_util::sync::CancellationToken;

/// Real cache whose first `failures` inserts fail to allocate.
struct FailingCache {
    inner: MemoryNodeCache,
    failures: AtomicU32,
    relieved: AtomicU32,
}

impl NodeCache for FailingCache {
    fn get(&self, key: &CacheKey) -> Option<Arc<CacheEntry>> {
        self.inner.get(key)
    }
    fn insert(&self, key: CacheKey, entry: CacheEntry) -> Result<Arc<CacheEntry>, CacheError> {
        let fail = self
            .failures
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1));
        if fail.is_ok() {
            return Err(CacheError::Alloc);
        }
        self.inner.insert(key, entry)
    }
    fn evict_to(&self, target_bytes: u64) {
        self.inner.evict_to(target_bytes);
    }
    fn relieve(&self) {
        self.relieved.fetch_add(1, Ordering::Relaxed);
        self.inner.relieve();
    }
    fn stats(&self) -> CacheStats {
        self.inner.stats()
    }
    fn clear_session(&self, session: &str) {
        self.inner.clear_session(session);
    }
}

type Tried = Vec<(u8, u32, AdapterClass)>;

/// Renders with mock nodes; returns the outcome, the attempts made and the relieve count.
fn render(failures: u32, level: u8) -> (Result<Option<&'static str>, ExecError>, Tried, u32) {
    let cache = FailingCache {
        inner: MemoryNodeCache::new(CacheBudget {
            gpu_bytes: 0,
            cpu_bytes: 64 << 20,
        }),
        failures: AtomicU32::new(failures),
        relieved: AtomicU32::new(0),
    };
    let registry = default_registry();
    let graph = PipelineGraph::build(registry, SourceKind::Raw, Purpose::Preview).expect("graph");
    let nodes = mock_executors(&graph);
    let executor = CpuExecutor::new(registry, &graph, &nodes, &cache);
    let params = DevelopParams::default();
    let cancel = CancellationToken::new();
    let req = RenderRequest {
        kind: RequestKind::Render,
        session_id: "s".into(),
        rev: 1,
        roi: Roi {
            x: 0,
            y: 0,
            w: 64,
            h: 32,
        },
        level,
        quality: Quality::Settled,
        first_dirty: None,
    };
    let mut tried = Tried::new();
    let out = render_degrading(&cache, &req, AdapterClass::Gpu, |req, adapter| {
        tried.push((req.level, req.roi.w, adapter));
        let ctx = RenderCtx {
            source_fast_hash: "b3:aa".into(),
            decoder_version: "libraw-0.21@x".into(),
            working_space: "rec2020_linear",
            display_profile: None,
            adapter,
        };
        executor.run(&ExecRequest {
            params: &params,
            ctx: &ctx,
            session: &req.session_id,
            roi: req.roi,
            level: req.level,
            quality: req.quality,
            cancel: &cancel,
        })
    });
    let out = out.map(|(frame, degraded)| {
        assert_eq!(frame.level, tried.last().expect("attempt").0);
        degraded
    });
    (out, tried, cache.relieved.into_inner())
}

// TC-INT-PIPE-015
#[test]
fn failing_allocator_degrades_step_by_step_and_still_yields_a_frame() {
    use AdapterClass::{Cpu, Gpu};

    let (out, tried, relieved) = render(0, 1);
    assert_eq!(out.expect("frame"), None);
    assert_eq!((tried, relieved), (vec![(1, 64, Gpu)], 0));

    // Evicting and retrying once is enough: nothing to report.
    let (out, tried, relieved) = render(1, 1);
    assert_eq!(out.expect("frame"), None);
    assert_eq!((tried, relieved), (vec![(1, 64, Gpu); 2], 1));

    let (out, tried, _) = render(2, 1);
    assert_eq!(out.expect("frame"), Some(LOW_MEMORY));
    assert_eq!(tried[2..], [(2, 32, Gpu)]);

    let (out, tried, _) = render(3, 1);
    assert_eq!(out.expect("frame"), Some(LOW_MEMORY));
    assert_eq!(tried[3..], [(2, 32, Cpu)]);

    // Every step fails: a typed error, no panic; the caller keeps the previous frame.
    let (out, tried, _) = render(u32::MAX, 1);
    assert!(matches!(out, Err(ExecError::Oom)));
    assert_eq!(tried.len(), 4);
}

// TC-INT-PIPE-015: there is no coarser level than L4, so the ladder goes straight to the CPU.
#[test]
fn coarsest_level_skips_the_level_step() {
    let (out, tried, _) = render(2, 4);
    assert_eq!(out.expect("frame"), Some(LOW_MEMORY));
    assert_eq!(tried[2..], [(4, 64, AdapterClass::Cpu)]);
}

// TC-INT-PIPE-015: only allocation failures are retried.
#[test]
fn other_errors_are_returned_at_once() {
    let cache = MemoryNodeCache::new(CacheBudget {
        gpu_bytes: 0,
        cpu_bytes: 0,
    });
    let req = RenderRequest {
        kind: RequestKind::Render,
        session_id: "s".into(),
        rev: 1,
        roi: Roi {
            x: 0,
            y: 0,
            w: 1,
            h: 1,
        },
        level: 0,
        quality: Quality::Settled,
        first_dirty: None,
    };
    let mut attempts = 0;
    let out = render_degrading::<()>(&cache, &req, AdapterClass::Gpu, |_, _| {
        attempts += 1;
        Err(ExecError::Cancelled)
    });
    assert!(matches!(out, Err(ExecError::Cancelled)));
    assert_eq!(attempts, 1);
}

mod ladder {
    use std::time::Duration;

    use literaw_core::memory::{
        DegradeEvent, DegradeLadder, DegradeStep as S, LedgerSnapshot, MemoryBudget, next_step,
    };

    const MB: u64 = 1 << 20;

    fn budget() -> MemoryBudget {
        MemoryBudget {
            vram_preview: 256 * MB,
            vram_export_peak: 0,
            ram_working: 1000 * MB,
            node_cache_cpu: 0,
            l0_tile_cache_tiles: 64,
            max_sessions: 3,
        }
    }

    fn snap(vram_mb: u64) -> LedgerSnapshot {
        LedgerSnapshot {
            ram_used: 0,
            vram_used: vram_mb * MB,
            by_cat: vec![],
            degrade: S::None,
        }
    }

    // TC-INT-PIPE-015: next_step table.
    #[test]
    fn next_step_table() {
        let b = budget();
        assert_eq!(next_step(S::None, &snap(300), &b), S::EvictOffscreen);
        assert_eq!(next_step(S::LowerLevel, &snap(300), &b), S::CpuExecutor);
        assert_eq!(next_step(S::CpuExecutor, &snap(300), &b), S::CpuExecutor);
        // between 70 % and 100 %: hold
        assert_eq!(next_step(S::LowerLevel, &snap(200), &b), S::LowerLevel);
        assert_eq!(next_step(S::LowerLevel, &snap(100), &b), S::ShrinkInactive);
        assert_eq!(next_step(S::None, &snap(100), &b), S::None);
    }

    // TC-INT-PYR-005: ordered ladder, one event per episode, hysteresis recovery.
    #[test]
    fn ladder_order_events_and_recovery() {
        let b = budget();
        let mut l = DegradeLadder::default();
        let t = Duration::from_secs;
        let mut evs = vec![];
        let mut steps = vec![];
        for i in 0..6 {
            evs.extend(l.observe(&snap(300), &b, t(i)));
            steps.push(l.step());
        }
        assert_eq!(
            steps,
            [
                S::EvictOffscreen,
                S::ShrinkInactive,
                S::LowerLevel,
                S::CpuExecutor,
                S::CpuExecutor,
                S::CpuExecutor
            ]
        );
        // low_memory once (step 2; not again at 3), cpu_fallback once.
        assert_eq!(evs, [DegradeEvent::LowMemory, DegradeEvent::CpuFallback]);

        // Calm for < 10 s: no change; a 70–100 % reading resets the hold.
        l.observe(&snap(100), &b, t(10));
        l.observe(&snap(100), &b, t(19));
        assert_eq!(l.step(), S::CpuExecutor);
        l.observe(&snap(200), &b, t(20));
        l.observe(&snap(100), &b, t(21));
        l.observe(&snap(100), &b, t(30));
        assert_eq!(l.step(), S::CpuExecutor);
        l.observe(&snap(100), &b, t(31));
        assert_eq!(l.step(), S::LowerLevel);

        // Recover fully, then a new episode re-arms the events.
        let mut now = 40;
        while l.step() != S::None {
            l.observe(&snap(100), &b, t(now));
            now += 11;
        }
        let mut evs = vec![];
        for i in 0..3 {
            evs.extend(l.observe(&snap(300), &b, t(now + i)));
        }
        assert_eq!(evs, [DegradeEvent::LowMemory]);
    }
}
