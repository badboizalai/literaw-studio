//! XMP preset import types and mapping table (SPEC-L02).
//!
//! Types mirror `specs/features/SPEC-L02-xmp-import/contracts/xmp_types.rs`.

pub mod map;
pub mod parse;
mod report;
mod transform;
pub use map::*;
pub use parse::*;
pub use report::{XmpImport, XmpImportError, import_xmp, map_xmp};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub const XMP_MAX_BYTES: usize = 1 << 20; // 1 MiB
pub const XMP_MAX_DEPTH: usize = 64;
pub const XMP_MAX_NODES: usize = 10_000;
pub const XMP_UNKNOWN_VALUE_MAX: usize = 64;
pub const CRS_NS: &str = "http://ns.adobe.com/camera-raw-settings/1.0/";

/// Raw value of a `crs:*` property after unifying attributes and elements.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum XmpValue {
    Text(String),
    Seq(Vec<String>),
    Alt(Vec<(Option<String>, String)>),
    Struct(Vec<(String, XmpValue)>),
}

/// Parsed XMP document: local names in `crs` namespace -> values in order of appearance.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct XmpDoc {
    pub crs: Vec<(String, XmpValue)>,
    pub other_ns_count: u32,
}

#[derive(
    Debug, Clone, Copy, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq, specta::Type,
)]
#[serde(rename_all = "snake_case")]
pub enum Accuracy {
    #[default]
    Normal,
    Low,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum DuplicatePolicy {
    #[default]
    Ask,
    Replace,
    KeepBoth,
    Skip,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ReportField {
    pub crs: String,
    pub value: String,
    pub target: Option<String>,
    pub group_key: String,
    pub note_key: Option<String>,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub mapped: Vec<ReportField>,
    pub approximated: Vec<ReportField>,
    pub unsupported: Vec<ReportField>,
    pub unknown: Vec<ReportField>,
    pub clamped: Vec<ReportField>,
    pub invalid: Vec<ReportField>,
    pub info: Vec<ReportField>,
    pub process_version: Option<String>,
    pub coverage: f32,
    pub accuracy: Accuracy,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum XmpImportStatus {
    Imported,
    Duplicate,
    NoMappedSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PresetImportXmpResponse {
    pub status: XmpImportStatus,
    pub preset_id: Option<String>,
    pub existing_preset_id: Option<String>,
    pub report: ImportReport,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct BatchImportDoneSummary {
    pub ok: u32,
    pub duplicates: u32,
    pub failed: u32,
    pub mean_coverage: f32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum BatchItemStatus {
    Imported,
    Duplicate,
    NoMappedSettings,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct BatchImportItem {
    pub file_name: String,
    pub status: BatchItemStatus,
    pub preset_id: Option<String>,
    pub error_key: Option<String>,
    pub report: Option<ImportReport>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct BatchImportResult {
    pub summary: BatchImportDoneSummary,
    pub items: Vec<BatchImportItem>,
}

/// Reason codes reported through `E_PRESET_INVALID{reason, pointer}`.
pub const XMP_REASONS: &[&str] = &[
    "xmp_too_large",
    "xmp_too_deep",
    "xmp_too_many_nodes",
    "xmp_doctype",
    "xmp_encoding",
    "xmp_malformed",
    "xmp_no_settings",
    "xmp_lrtemplate",
    "xmp_dcp",
];
