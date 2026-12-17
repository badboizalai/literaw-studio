//! Contract (Draft) — SPEC-L02 importer `.xmp`. Nguồn thật: `crates/literaw-io/src/preset/xmp/`.
//! Sinh TS qua tauri-specta (DEC-012). Không phải mã biên dịch trong repo spec.

use serde::{Deserialize, Serialize};
use schemars::JsonSchema;

pub const XMP_MAX_BYTES: usize = 1 << 20;   // 1 MiB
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
pub enum MapKind { Exact, Approx, Unsupported, Metadata }

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Transform {
    Id,
    Const { when: Option<String>, value: f64 },
    Scale { k: f64 },
    Affine { a: f64, b: f64 },
    Div100,
    Points255,
    Enum { map: std::collections::BTreeMap<String, String> },
    Bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct MapEntry {
    pub crs: Option<String>,
    pub crs_prefix: Option<String>,
    pub kind: MapKind,
    pub target: Option<String>,       // path P02 dạng chấm, hoặc "@name"/"@group"/…
    pub transform: Option<Transform>,
    #[serde(default)] pub invertible: bool,
    #[serde(default)] pub requires_target: bool,
    pub group: Option<String>,        // ghi đè nhóm L01 (vd. "wb", "optics")
    pub note_key: Option<String>,
    #[serde(default)] pub source: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct XmpMap { pub version: u32, pub namespace: String, pub common_set: Vec<String>, pub entry: Vec<MapEntry> }

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum Accuracy { Normal, Low }

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, specta::Type)]
pub struct ReportField {
    pub crs: String,                  // tên gốc, hiển thị nguyên văn
    pub value: String,                // rút gọn ≤ 64 ký tự
    pub target: Option<String>,
    pub group_key: String,            // preset.import.field.<group>
    pub note_key: Option<String>,
    pub detail: Option<String>,       // vd. tên Look; giá trị sau kẹp
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, specta::Type)]
pub struct ImportReport {
    pub mapped: Vec<ReportField>,
    pub approximated: Vec<ReportField>,
    pub unsupported: Vec<ReportField>,
    pub unknown: Vec<ReportField>,
    pub clamped: Vec<ReportField>,
    pub invalid: Vec<ReportField>,
    pub info: Vec<ReportField>,
    pub process_version: Option<String>,
    pub coverage: f32,                // 0..1, theo COMMON_SET
    pub accuracy: Accuracy,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct BatchImportSummary { pub ok: u32, pub failed: u32, pub mean_coverage: f32, pub items: Vec<(String /*file_name*/, Result<String /*preset_id*/, String /*reason key*/>)> }

/// Lỗi đi qua `E_PRESET_INVALID{reason, pointer}` (DEC-011). Giá trị `reason`:
pub const XMP_REASONS: &[&str] = &[
    "xmp_too_large", "xmp_too_deep", "xmp_too_many_nodes", "xmp_doctype", "xmp_encoding",
    "xmp_malformed", "xmp_no_settings", "xmp_lrtemplate", "xmp_dcp",
];
