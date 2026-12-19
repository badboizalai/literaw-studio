//! Loader for `spikes/preview-sink/scenarios.json` (`contracts/bench-scenarios.json`).

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::barcode::BarcodeConfig;

/// Top-level benchmark scenarios specification.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchScenarios {
    /// Contract schema version.
    pub version: u32,
    /// Warmup runs discarded per matrix cell.
    pub warmup_runs: u32,
    /// Measured runs per matrix cell.
    pub runs_per_cell: u32,
    /// Synthetic slider input rate in Hz.
    pub input_rate_hz: u32,
    /// Named resolutions (`R1`, `R2`, `R3`).
    pub resolutions: BTreeMap<String, ResolutionSpec>,
    /// Synthetic GPU load configuration.
    pub gpu_load: GpuLoadSpec,
    /// Sink modes under evaluation.
    pub modes: Vec<String>,
    /// Scenarios (`S1`..`S6`).
    pub scenarios: BTreeMap<String, ScenarioSpec>,
    /// Validation mode configuration.
    pub validation: ValidationSpec,
}

/// Resolution entry (`w x h`).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ResolutionSpec {
    /// Width in pixels.
    pub w: u32,
    /// Height in pixels.
    pub h: u32,
    /// Whether this resolution is a decision gate.
    #[serde(default)]
    pub gate: bool,
}

/// Synthetic GPU load parameters.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuLoadSpec {
    /// Whether to calibrate compute loop iterations at run start.
    pub calibrate: bool,
    /// Target GPU load levels in milliseconds.
    pub levels_ms: Vec<f64>,
    /// Alternative megapixel buffer sizes.
    pub alt_buffer_mp: Vec<u32>,
}

/// Individual scenario parameters (`S1`..`S6`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScenarioSpec {
    /// Human-readable scenario name.
    pub name: String,
    /// Number of synthetic inputs (for input-driven scenarios).
    #[serde(default)]
    pub inputs: Option<u32>,
    /// Render scale multiplier (`1.0` or `0.5`).
    #[serde(default)]
    pub render_scale: Option<f64>,
    /// Duration in seconds (for timed scenarios).
    #[serde(default)]
    pub duration_s: Option<u32>,
    /// Optional dirty-rect dimensions.
    #[serde(default)]
    pub dirty: Option<DimensionsSpec>,
}

/// Width/height pair.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct DimensionsSpec {
    /// Width in pixels.
    pub w: u32,
    /// Height in pixels.
    pub h: u32,
}

/// Validation parameters (frame count, checksum region, barcode geometry).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ValidationSpec {
    /// Number of validation frames.
    pub frames: u32,
    /// Checksum region dimensions.
    pub checksum_region: DimensionsSpec,
    /// Barcode geometry.
    pub barcode: BarcodeConfig,
}

/// Errors loading `scenarios.json`.
#[derive(Debug, Error)]
pub enum ScenariosError {
    /// File read failed.
    #[error("failed to read scenarios file: {0}")]
    Io(#[from] std::io::Error),
    /// JSON parsing failed.
    #[error("failed to parse scenarios JSON: {0}")]
    Json(#[from] serde_json::Error),
}

impl BenchScenarios {
    /// Loads and parses a scenarios JSON file.
    ///
    /// # Errors
    /// Returns [`ScenariosError`] if reading or parsing fails.
    pub fn from_file(path: &Path) -> Result<Self, ScenariosError> {
        let raw = std::fs::read_to_string(path)?;
        Ok(serde_json::from_str(&raw)?)
    }
}
