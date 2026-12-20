//! SPEC-P02 T-P02-10 — CPU reference executor over mock nodes, `node` spans
//! (REQ-P02-11, -18, -19; AC-P02-08, AC-P02-15).
#![allow(clippy::expect_used)]

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex};

use literaw_core::graph::{
    AdapterClass, CacheBudget, CachePayload, CpuExecutor, ExecError, ExecRequest, MemoryNodeCache,
    NodeCache, PipelineGraph, Purpose, Quality, RenderCtx, Roi, default_registry, mock_executors,
};
use literaw_core::params::{DevelopParams, SourceKind};
use tokio_util::sync::CancellationToken;
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing_subscriber::layer::{Context, Layer, SubscriberExt};

/// Fields of every `node` span, in creation order.
#[derive(Clone, Default)]
struct Spans(Arc<Mutex<Vec<(Id, Fields)>>>);

struct Fields(HashMap<&'static str, String>);

impl Visit for Fields {
    fn record_str(&mut self, field: &Field, value: &str) {
        self.0.insert(field.name(), value.to_owned());
    }
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.0.insert(field.name(), format!("{value:?}"));
    }
}

impl<S: tracing::Subscriber> Layer<S> for Spans {
    fn on_new_span(&self, attrs: &Attributes<'_>, id: &Id, _: Context<'_, S>) {
        if attrs.metadata().name() == "node" {
            let mut fields = Fields(HashMap::new());
            attrs.record(&mut fields);
            self.0.lock().expect("lock").push((id.clone(), fields));
        }
    }

    fn on_record(&self, id: &Id, values: &Record<'_>, _: Context<'_, S>) {
        // Newest first: the registry reuses the ids of closed spans.
        let mut spans = self.0.lock().expect("lock");
        if let Some((_, fields)) = spans.iter_mut().rev().find(|(i, _)| i == id) {
            values.record(fields);
        }
    }
}

fn cache() -> MemoryNodeCache {
    MemoryNodeCache::new(CacheBudget {
        gpu_bytes: 0,
        cpu_bytes: 64 << 20,
    })
}

fn render(
    cache: &MemoryNodeCache,
    params: &DevelopParams,
    cancel: &CancellationToken,
) -> Result<Vec<u32>, ExecError> {
    let registry = default_registry();
    let graph = PipelineGraph::build(registry, SourceKind::Raw, Purpose::Preview).expect("graph");
    let nodes = mock_executors(&graph);
    let executor = CpuExecutor::new(registry, &graph, &nodes, cache);
    let ctx = RenderCtx {
        source_fast_hash: "b3:aa".into(),
        decoder_version: "libraw-0.21@x".into(),
        working_space: "rec2020_linear",
        display_profile: None,
        adapter: AdapterClass::Cpu,
    };
    let out = executor.run(&ExecRequest {
        params,
        ctx: &ctx,
        session: "s",
        roi: Roi {
            x: 0,
            y: 0,
            w: 600,
            h: 400,
        },
        level: 2,
        quality: Quality::Settled,
        cancel,
    })?;
    let CachePayload::Cpu(data) = &out.payload else {
        panic!("CPU payload")
    };
    Ok(data.iter().map(|v| v.to_bits()).collect())
}

/// Renders and returns `(id, cache)` of every `node` span.
fn spans_of(cache: &MemoryNodeCache, params: &DevelopParams) -> Vec<(String, String)> {
    let spans = Spans::default();
    let subscriber = tracing_subscriber::registry().with(spans.clone());
    tracing::subscriber::with_default(subscriber, || {
        render(cache, params, &CancellationToken::new()).expect("render");
    });
    let spans = spans.0.lock().expect("lock");
    spans
        .iter()
        .map(|(_, Fields(f))| {
            assert_eq!(f["level"], "2");
            assert!(f.contains_key("ms"));
            (f["id"].clone(), f["cache"].clone())
        })
        .collect()
}

fn misses(spans: &[(String, String)]) -> Vec<&str> {
    spans
        .iter()
        .filter(|(_, c)| c == "miss")
        .map(|(id, _)| id.as_str())
        .collect()
}

const PIXEL: [&str; 21] = [
    "N00", "N01", "N02", "N04", "N04N", "N04R", "N05", "N06", "N07", "N08", "N09", "N10", "N10D",
    "N11", "N12", "N13", "N14", "N15", "N16", "N17", "N18",
];

fn from(id: &str) -> &'static [&'static str] {
    &PIXEL[PIXEL.iter().position(|&n| n == id).expect("node")..]
}

fn defaults() -> DevelopParams {
    DevelopParams::defaults_for(SourceKind::Raw)
}

// TC-INT-PIPE-013, TC-UNIT-PIPE-001: a change at node N re-runs N..end only, counted by spans.
#[test]
fn a_param_change_reruns_only_its_node_and_downstream() {
    let cache = cache();
    let mut p = defaults();
    let first = spans_of(&cache, &p);
    // One span per pixel node; analysis nodes A* are not part of the pixel chain.
    assert_eq!(misses(&first), PIXEL);
    assert_eq!(first.len(), PIXEL.len());

    let again = spans_of(&cache, &p);
    assert_eq!(again.len(), PIXEL.len());
    assert!(misses(&again).is_empty());

    p.tone.shadows = 35;
    assert_eq!(misses(&spans_of(&cache, &p)), from("N08"));
    p.exposure.ev = 1.25;
    assert_eq!(misses(&spans_of(&cache, &p)), from("N07"));
}

// TC-UNIT-PIPE-002: crop leaves demosaic cached.
#[test]
fn crop_does_not_invalidate_demosaic() {
    let cache = cache();
    let mut p = defaults();
    spans_of(&cache, &p);
    p.geometry.crop.w = 0.8;
    assert_eq!(misses(&spans_of(&cache, &p)), from("N17"));
}

// TC-INT-PIPE-012: bit-identical output with 1 and 8 rayon threads, each on a cold cache.
#[test]
fn output_is_bit_identical_across_thread_counts() {
    let run = |threads| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .expect("pool")
            .install(|| render(&cache(), &defaults(), &CancellationToken::new()).expect("render"))
    };
    let one = run(1);
    assert_eq!(one.len(), 600 * 400);
    assert_eq!(one, run(8));
}

#[test]
fn cancelled_render_stops_and_caches_nothing() {
    let cache = cache();
    let cancel = CancellationToken::new();
    cancel.cancel();
    assert!(matches!(
        render(&cache, &defaults(), &cancel),
        Err(ExecError::Cancelled)
    ));
    assert_eq!(cache.stats().cpu_bytes, 0);
}
