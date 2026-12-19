//! `tracing` span recorder for render/readback/send stage timings and JSON export.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde::{Deserialize, Serialize};
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id};
use tracing::{Subscriber, span};
use tracing_subscriber::Layer;
use tracing_subscriber::layer::Context;
use tracing_subscriber::registry::LookupSpan;

/// Single recorded `tracing` span timing entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpanRecord {
    /// Span name (`render`, `gpu_load`, `readback`, `encode_or_copy`, `send`).
    pub name: String,
    /// Optional frame generation (`gen` field on span).
    #[serde(rename = "gen", skip_serializing_if = "Option::is_none")]
    pub frame_gen: Option<u32>,
    /// Optional readback ring slot index.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slot: Option<u8>,
    /// Optional frame width.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    /// Optional frame height.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    /// Elapsed wall time in microseconds.
    pub duration_us: f64,
    /// Elapsed wall time in milliseconds.
    pub duration_ms: f64,
}

/// Distribution statistics matching `contracts/bench-result.schema.json#/$defs/dist`.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct StageDist {
    /// Number of samples.
    pub n: usize,
    /// 50th percentile (median) in milliseconds.
    pub p50: f64,
    /// 95th percentile in milliseconds.
    pub p95: f64,
    /// 99th percentile in milliseconds.
    pub p99: f64,
    /// Maximum observed value in milliseconds.
    pub max: f64,
}

/// Aggregated Rust-side stage timing distributions.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StageSummary {
    /// Total render stage distribution (`render` spans).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub render_ms: Option<StageDist>,
    /// Synthetic GPU load stage distribution (`gpu_load` spans).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gpu_load_ms: Option<StageDist>,
    /// GPU->CPU readback distribution (`readback` spans: submit -> mapped).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub readback_ms: Option<StageDist>,
    /// Encode/copy stage distribution (`encode_or_copy` spans).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub encode_or_copy_ms: Option<StageDist>,
    /// Sink send stage distribution (`send` spans).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub send_ms: Option<StageDist>,
}

/// JSON export envelope containing raw span records and aggregated stage distributions.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpanExport {
    /// Aggregated distributions per stage.
    pub summary: StageSummary,
    /// Individual span records in close order.
    pub spans: Vec<SpanRecord>,
}

/// Computes `p50`, `p95`, `p99`, and `max` over a slice of millisecond values.
#[must_use]
pub fn compute_dist(samples_ms: &[f64]) -> Option<StageDist> {
    if samples_ms.is_empty() {
        return None;
    }
    let mut sorted = samples_ms.to_vec();
    sorted.sort_by(f64::total_cmp);
    let n = sorted.len();
    Some(StageDist {
        n,
        p50: percentile_sorted(&sorted, 0.50),
        p95: percentile_sorted(&sorted, 0.95),
        p99: percentile_sorted(&sorted, 0.99),
        max: sorted[n - 1],
    })
}

#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn percentile_sorted(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let last = sorted.len() - 1;
    let idx = ((last as f64) * p).ceil() as usize;
    sorted[idx.min(last)]
}

#[derive(Debug, Default)]
struct ActiveSpan {
    name: String,
    frame_gen: Option<u32>,
    slot: Option<u8>,
    width: Option<u32>,
    height: Option<u32>,
    created_at: Option<Instant>,
}

#[derive(Debug, Default)]
struct RecorderInner {
    active: HashMap<u64, ActiveSpan>,
    records: Vec<SpanRecord>,
}

/// Thread-safe collector for `tracing` spans emitted by the render/readback pipeline.
#[derive(Debug, Clone, Default)]
pub struct SpanRecorder {
    inner: Arc<Mutex<RecorderInner>>,
}

impl SpanRecorder {
    /// Creates an empty recorder.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns a snapshot of all recorded spans.
    #[must_use]
    pub fn records(&self) -> Vec<SpanRecord> {
        self.inner
            .lock()
            .map(|guard| guard.records.clone())
            .unwrap_or_default()
    }

    /// Computes summary distributions across recorded spans.
    #[must_use]
    pub fn summary(&self) -> StageSummary {
        let records = self.records();
        let collect = |target: &str| -> Vec<f64> {
            records
                .iter()
                .filter(|r| r.name == target)
                .map(|r| r.duration_ms)
                .collect()
        };
        StageSummary {
            render_ms: compute_dist(&collect("render")),
            gpu_load_ms: compute_dist(&collect("gpu_load")),
            readback_ms: compute_dist(&collect("readback")),
            encode_or_copy_ms: compute_dist(&collect("encode_or_copy")),
            send_ms: compute_dist(&collect("send")),
        }
    }

    /// Builds a [`SpanExport`] combining summary distributions and raw span entries.
    #[must_use]
    pub fn export(&self) -> SpanExport {
        SpanExport {
            summary: self.summary(),
            spans: self.records(),
        }
    }

    /// Serializes the captured spans and summary distributions to pretty JSON.
    ///
    /// # Errors
    /// Returns [`serde_json::Error`] if serialization fails.
    pub fn to_json_pretty(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(&self.export())
    }
}

/// `tracing_subscriber::Layer` that records `render`, `gpu_load`, `readback`, `encode_or_copy`,
/// and `send` spans into a [`SpanRecorder`].
#[derive(Debug, Clone)]
pub struct SpanRecorderLayer {
    recorder: SpanRecorder,
}

impl SpanRecorderLayer {
    /// Creates a layer backed by `recorder`.
    #[must_use]
    pub const fn new(recorder: SpanRecorder) -> Self {
        Self { recorder }
    }
}

struct FieldExtractor {
    frame_gen: Option<u32>,
    slot: Option<u8>,
    width: Option<u32>,
    height: Option<u32>,
}

impl FieldExtractor {
    const fn new() -> Self {
        Self {
            frame_gen: None,
            slot: None,
            width: None,
            height: None,
        }
    }
}

impl Visit for FieldExtractor {
    fn record_u64(&mut self, field: &Field, value: u64) {
        match field.name() {
            "gen" => self.frame_gen = u32::try_from(value).ok(),
            "slot" => self.slot = u8::try_from(value).ok(),
            "width" => self.width = u32::try_from(value).ok(),
            "height" => self.height = u32::try_from(value).ok(),
            _ => {}
        }
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        if let Ok(u) = u64::try_from(value) {
            self.record_u64(field, u);
        }
    }

    fn record_debug(&mut self, _field: &Field, _value: &dyn std::fmt::Debug) {}
}

fn is_tracked_span(name: &str) -> bool {
    matches!(
        name,
        "render" | "gpu_load" | "readback" | "encode_or_copy" | "send"
    )
}

impl<S> Layer<S> for SpanRecorderLayer
where
    S: Subscriber + for<'a> LookupSpan<'a>,
{
    fn on_new_span(&self, attrs: &Attributes<'_>, id: &Id, _ctx: Context<'_, S>) {
        let name = attrs.metadata().name();
        if !is_tracked_span(name) {
            return;
        }
        let mut fields = FieldExtractor::new();
        attrs.record(&mut fields);
        if let Ok(mut guard) = self.recorder.inner.lock() {
            guard.active.insert(
                id.into_u64(),
                ActiveSpan {
                    name: name.to_owned(),
                    frame_gen: fields.frame_gen,
                    slot: fields.slot,
                    width: fields.width,
                    height: fields.height,
                    created_at: Some(Instant::now()),
                },
            );
        }
    }

    fn on_record(&self, id: &Id, values: &span::Record<'_>, _ctx: Context<'_, S>) {
        let mut fields = FieldExtractor::new();
        values.record(&mut fields);
        if let Ok(mut guard) = self.recorder.inner.lock()
            && let Some(active) = guard.active.get_mut(&id.into_u64())
        {
            if fields.frame_gen.is_some() {
                active.frame_gen = fields.frame_gen;
            }
            if fields.slot.is_some() {
                active.slot = fields.slot;
            }
            if fields.width.is_some() {
                active.width = fields.width;
            }
            if fields.height.is_some() {
                active.height = fields.height;
            }
        }
    }

    fn on_close(&self, id: Id, _ctx: Context<'_, S>) {
        if let Ok(mut guard) = self.recorder.inner.lock()
            && let Some(active) = guard.active.remove(&id.into_u64())
        {
            let elapsed = active
                .created_at
                .map_or(0.0, |t0| t0.elapsed().as_secs_f64());
            let micros = elapsed * 1_000_000.0;
            let millis = elapsed * 1_000.0;
            guard.records.push(SpanRecord {
                name: active.name,
                frame_gen: active.frame_gen,
                slot: active.slot,
                width: active.width,
                height: active.height,
                duration_us: micros,
                duration_ms: millis,
            });
        }
    }
}
