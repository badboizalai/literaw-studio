//! SPEC-P02 T-P02-11 — `RenderScheduler` cancellation latency with the CPU reference executor
//! (REQ-P02-14, -15; AC-P02-11, AC-P02-12).
#![allow(clippy::expect_used)]

use std::thread;
use std::time::{Duration, Instant};

use literaw_core::graph::{
    AdapterClass, CacheBudget, CacheEntry, CpuExecutor, ExecError, ExecRequest, MemoryNodeCache,
    MockNode, NodeCache, NodeExec, NodeId, NodeInput, PipelineGraph, Purpose, Quality, RenderCtx,
    RenderRequest, RenderScheduler, RequestKind, Roi, default_registry, mock_executors,
};
use literaw_core::params::{DevelopParams, SourceKind};
use std::sync::Arc;

fn req(rev: u32, roi: Roi, level: u8, quality: Quality) -> RenderRequest {
    RenderRequest {
        kind: RequestKind::Render,
        session_id: "s".into(),
        rev,
        roi,
        level,
        quality,
        first_dirty: None,
    }
}

/// Polls until `cond` holds, so a cancel lands mid-render.
fn wait_until(cond: impl Fn() -> bool) {
    let t0 = Instant::now();
    while !cond() {
        assert!(
            t0.elapsed() < Duration::from_secs(30),
            "render never started"
        );
        thread::sleep(Duration::from_micros(200));
    }
}

// TC-UNIT-PIPE-011: a settled render of 24MP at L3 (750×500) on the CPU executor stops within one
// pass (≤ 16 ms) after a newer submit cancels it, and the newer generation is the one presented.
#[test]
fn newer_submit_stops_running_render_within_one_pass() {
    let registry = default_registry();
    let graph = PipelineGraph::build(registry, SourceKind::Raw, Purpose::Preview).expect("graph");
    let nodes = mock_executors(&graph);
    let cache = MemoryNodeCache::new(CacheBudget {
        gpu_bytes: 0,
        cpu_bytes: 1 << 30,
    });
    let ctx = RenderCtx {
        source_fast_hash: "b3:aa".into(),
        decoder_version: "libraw-0.21@x".into(),
        working_space: "rec2020_linear",
        display_profile: None,
        adapter: AdapterClass::Cpu,
    };
    let params = DevelopParams::defaults_for(SourceKind::Raw);
    let l3 = Roi {
        x: 0,
        y: 0,
        w: 750,
        h: 500,
    };
    let sched = RenderScheduler::new();
    sched.submit(req(1, l3, 3, Quality::Settled));

    let (first, second) = thread::scope(|scope| {
        let worker = scope.spawn(|| {
            let executor = CpuExecutor::new(registry, &graph, &nodes, &cache);
            let mut runs = Vec::new();
            while let Some(job) = sched.next(Duration::from_millis(500)) {
                let out = executor.run(&ExecRequest {
                    params: &params,
                    ctx: &ctx,
                    session: &job.req.session_id,
                    roi: job.req.roi,
                    level: job.req.level,
                    quality: job.req.quality,
                    cancel: &job.cancel,
                });
                runs.push((
                    job.req.rev,
                    out.map(|_| sched.is_latest(job.generation)),
                    Instant::now(),
                ));
            }
            runs
        });
        wait_until(|| cache.stats().misses >= 3);
        let cancelled_at = Instant::now();
        // Same params, other ROI: a new generation that misses the cache.
        sched.submit(req(2, Roi { x: 8, ..l3 }, 3, Quality::Settled));
        let runs = worker.join().expect("worker");
        assert_eq!(runs.len(), 2);
        let (rev, ref out, stopped_at) = runs[0];
        assert_eq!(rev, 1);
        assert!(matches!(out, Err(ExecError::Cancelled)), "{out:?}");
        (
            stopped_at - cancelled_at,
            (runs[1].0, runs[1].1.as_ref().ok().copied()),
        )
    });
    // The 16 ms budget is for release; unoptimised builds on shared CI only guard regressions.
    let budget = Duration::from_millis(if cfg!(debug_assertions) { 160 } else { 16 });
    assert!(first <= budget, "cancel latency {first:?}");
    assert_eq!(second, (2, Some(true)), "newer generation is presented");
}

/// Simulated export: `passes` full-resolution passes of one mock node, token checked per tile.
fn export(
    node: &MockNode,
    roi: Roi,
    passes: u32,
    cancel: &tokio_util::sync::CancellationToken,
) -> Result<CacheEntry, ExecError> {
    let p = DevelopParams::defaults_for(SourceKind::Raw);
    let mut prev: Vec<Arc<CacheEntry>> = Vec::new();
    for _ in 0..passes {
        let out = node.run_cpu(
            &p,
            NodeInput {
                inputs: &prev,
                roi,
                level: 0,
                quality: Quality::Export,
                cancel,
            },
        )?;
        prev = vec![Arc::new(out)];
    }
    let last = prev
        .pop()
        .ok_or_else(|| ExecError::Other("no pass".into()))?;
    Arc::try_unwrap(last).map_err(|_| ExecError::Other("shared".into()))
}

// TC-INT-IPC-007: cancelling a 24MP export job stops it within 200 ms.
#[test]
fn cancel_all_stops_export_job_within_200ms() {
    let full = Roi {
        x: 0,
        y: 0,
        w: 6000,
        h: 4000,
    };
    let sched = RenderScheduler::new();
    sched.submit(req(1, full, 0, Quality::Export));
    let job = sched.next(Duration::ZERO).expect("job");
    let started = std::sync::atomic::AtomicBool::new(false);
    let (out, latency) = thread::scope(|scope| {
        let worker = scope.spawn(|| {
            started.store(true, std::sync::atomic::Ordering::Relaxed);
            let out = export(&MockNode(NodeId("N18")), job.req.roi, 1000, &job.cancel);
            (out, Instant::now())
        });
        wait_until(|| started.load(std::sync::atomic::Ordering::Relaxed));
        thread::sleep(Duration::from_millis(50));
        let cancelled_at = Instant::now();
        sched.cancel_all();
        let (out, stopped_at) = worker.join().expect("worker");
        (out, stopped_at - cancelled_at)
    });
    assert!(matches!(out, Err(ExecError::Cancelled)), "{out:?}");
    assert!(
        latency <= Duration::from_millis(if cfg!(debug_assertions) { 2_000 } else { 200 }),
        "cancel latency {latency:?}"
    );
    assert!(!sched.is_latest(job.generation));
}
