//! Contract (Approved — CHG-0107) — SPEC-L02 importer `.xmp`.
//! Nguồn thật: `crates/literaw-preset/src/xmp/` và `crates/literaw-app/src/preset/xmp_commands.rs`.
//! Sinh TS qua `tauri-specta` (DEC-012, SPEC-F04); mọi kiểu IPC dùng `camelCase` và không chứa `u64`/`i64`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const XMP_MAX_BYTES: usize = 1 << 20; // 1 MiB
pub const XMP_MAX_DEPTH: usize = 64;
pub const XMP_MAX_NODES: usize = 10_000;
pub const XMP_UNKNOWN_VALUE_MAX: usize = 64;
pub const CRS_NS: &str = "http://ns.adobe.com/camera-raw-settings/1.0/";

/// Giá trị thô một thuộc tính `crs:*` sau khi chuẩn hóa thuộc tính/phần tử.
#[derive(Debug, Clone, PartialEq)]
pub enum XmpValue {
    Text(String),
    Seq(Vec<String>),
    Alt(Vec<(Option<String>, String)>), // (xml:lang, text)
    Struct(Vec<(String, XmpValue)>),    // vd. crs:Look — chỉ để đọc tên
}

/// Tài liệu đã parse: tên local trong namespace `crs` → giá trị (thứ tự xuất hiện; trùng tên = lấy cuối + info).
pub struct XmpDoc {
    pub crs: Vec<(String, XmpValue)>,
    pub other_ns_count: u32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MapKind {
    Exact,
    Approx,
    Unsupported,
    Metadata,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Transform {
    Id,
    Const { when: Option<String>, value: f64 },
    Scale { k: f64 },
    Affine { a: f64, b: f64 },
    /// Nội suy tuyến tính từng đoạn đối xứng lẻ qua 0 (vd. `tint_table`, điểm neo không âm `[in, out]`).
    PiecewiseLinear { points: Vec<[f64; 2]> },
    Div100,
    Points255,
    Enum { map: BTreeMap<String, String> },
    Bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct MapEntry {
    pub crs: Option<String>,
    pub crs_prefix: Option<String>,
    pub kind: MapKind,
    /// Path P02 dạng chấm (chuyển sang JSON Pointer khi kiểm với `params_schema()`/`rule_of()`),
    /// hoặc `wb.relative.{temp_mired_delta,tint_delta}` (L01), hoặc `@name`/`@group`/…; `None` cho `unsupported`
    /// hoặc trường `approx` không ghi path đích (vd. `PostCropVignetteStyle`).
    pub target: Option<String>,
    pub transform: Option<Transform>,
    #[serde(default)]
    pub invertible: bool,
    pub group: Option<String>, // ghi đè nhóm L01 (vd. "wb", "optics")
    pub note_key: Option<String>, // common.xmp_import.note.<key>
    #[serde(default)]
    pub source: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct XmpMap {
    pub version: u32,
    pub namespace: String,
    pub common_set: Vec<String>,
    pub entry: Vec<MapEntry>,
}

// ───────────── Kiểu IPC (tauri-specta, camelCase) ─────────────

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum Accuracy {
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
    pub crs: String,                // tên gốc, hiển thị nguyên văn
    pub value: String,              // rút gọn ≤ 64 ký tự
    pub target: Option<String>,
    pub group_key: String,          // common.xmp_import.field.<group>
    pub note_key: Option<String>,   // common.xmp_import.note.<key>
    pub detail: Option<String>,     // vd. tên Look; giá trị sau kẹp
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, specta::Type)]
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
    pub coverage: f32, // 0..1, theo COMMON_SET
    pub accuracy: Accuracy,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum XmpImportStatus {
    Imported,
    Duplicate,
    NoMappedSettings,
}

/// Phản hồi lệnh `preset_import_xmp({path, onDuplicate?})`.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PresetImportXmpResponse {
    pub status: XmpImportStatus,
    pub preset_id: Option<String>,
    pub existing_preset_id: Option<String>,
    pub report: ImportReport,
}

/// Tóm tắt gọn gửi trong `job://done.summary` (luôn ≤ 16 KB theo REQ-F04-08).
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
    pub file_name: String, // chỉ tên tệp, không đường dẫn tuyệt đối
    pub status: BatchItemStatus,
    pub preset_id: Option<String>,
    pub error_key: Option<String>, // common.xmp_import.error.<reason> hoặc common.error.<code>
    pub report: Option<ImportReport>,
}

/// Kết quả chi tiết lấy qua `preset_import_xmp_batch_result({jobId})`.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct BatchImportResult {
    pub summary: BatchImportDoneSummary,
    pub items: Vec<BatchImportItem>,
}

/// Lỗi đi qua `E_PRESET_INVALID{reason, pointer}` (DEC-011, DEC-154). Giá trị `reason`:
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
