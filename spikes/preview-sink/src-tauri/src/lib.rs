//! SPEC-F02 preview sink spike harness (Rust core).
//!
//! Provides:
//! - Deterministic `gen` barcode encoding/decoding and CPU reference pattern (`barcode`)
//! - Benchmark scenario loader (`scenarios`)
//! - Draft `PreviewSink` trait and 32-byte `LRPF` binary frame header (`sink`)
//! - Synthetic wgpu renderer with calibrated `rgba16float` GPU load, 3-slot `map_async` readback
//!   ring, and `SPIKE_DEVICE_LOST_AT` simulation + recovery (`renderer`)
//! - Dedicated render thread and coalescing scheduler (`scheduler`)
//! - `tracing` render/readback span capture and JSON export (`telemetry`)

pub mod barcode;
pub mod renderer;
pub mod scenarios;
pub mod scheduler;
pub mod sink;
pub mod telemetry;
