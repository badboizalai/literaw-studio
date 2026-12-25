//! What loading a preset reports back: `E_PRESET_INVALID` and the non-blocking [`LoadReport`].

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The file cannot be used (REQ-L01-15). Maps to IPC `E_PRESET_INVALID {reason, pointer}`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("E_PRESET_INVALID: {reason} at \"{pointer}\"")]
pub struct PresetError {
    /// Stable snake_case code, e.g. `missing_field`.
    pub reason: &'static str,
    /// JSON Pointer into the file; empty = the whole file.
    pub pointer: String,
}

/// Non-blocking findings (REQ-L01-14). Paths are JSON Pointers into `DevelopParams`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadReport {
    /// `params_schema_version` on disk, if `params` was migrated.
    pub migrated_from: Option<u32>,
    /// Written by a newer app: usable, but never written back.
    pub readonly_newer: bool,
    /// Dropped from `params`: unknown here, or of class `never`.
    pub ignored_paths: Vec<String>,
    pub clamped: Vec<ReportItem>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportItem {
    pub path: String,
    pub reason_key: String,
    /// The value in the file.
    pub value: Option<Value>,
}
