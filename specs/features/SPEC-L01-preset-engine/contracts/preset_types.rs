//! SPEC-L01 — Phác thảo kiểu preset (Rust là nguồn — DEC-012; schemars sinh contracts/preset.schema.json). Status: Approved (CHG-0051).
//! Vị trí: crates/literaw-preset/src/{file,rules,resolve,skin,library,assets,pack,report}.rs
//! Loại Amount: `literaw_core::params::AmountRule` (CHG-007) — không định nghĩa lại ở đây.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::BTreeMap;

pub const PRESET_SCHEMA_VERSION: u32 = 1;
pub const MAX_PRESET_BYTES: usize = 1 << 20; // 1 MiB (REQ-L01-14)
pub const MAX_DEPTH: usize = 32;
pub const MAX_LEAVES: usize = 4096;
pub const MIN_PARAMS_SCHEMA_VERSION: u32 = 2; // = PARAMS_SCHEMA_VERSION của bản 1.0 (REQ-L01-14)

/// Tệp `.literaw-preset.json` (REQ-L01-01).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PresetFile {
    #[serde(rename = "$schema", default, skip_serializing_if = "Option::is_none")]
    pub schema_url: Option<String>,               // "https://literaw.app/schema/preset/1.json"
    pub schema_version: u32,                      // = 1
    pub id: String,                               // ^[a-z0-9_]{1,64}$ ; system: "vn_kem_01"; user: "u_" + 16 hex; xmp: "x_" + 16 hex
    pub version: String,                          // semver "1.0.0"
    pub name: PresetName,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub description: Option<PresetName>,
    #[serde(default)] pub category: Category,
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub tags: Vec<String>,      // snake_case → key common.preset.tag.<tag>
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub context: Vec<String>,   // id Context Profile (L04)
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub avoid_context: Vec<String>,
    #[serde(default)] pub provenance: Provenance,
    pub amount_default: u8,                       // 0..=100 (pack: bắt buộc ≤ 100 — REQ-L01-12)
    pub groups: Vec<PresetGroup>,                 // nhóm có trong preset (khớp các path của params)
    pub params_schema_version: u32,               // PARAMS_SCHEMA_VERSION (P02) lúc lưu
    pub params: serde_json::Value,                // overlay thưa (REQ-L01-02), validate theo P02 + lớp preset
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skin_protect: Option<u8>,                 // 0..=100; None = không chạm (DEC-091, REQ-L01-10)
    #[serde(default, skip_serializing_if = "Option::is_none")] pub retouch_recipe: Option<RetouchRecipe>,
    #[serde(default, skip_serializing_if = "PresetAssets::is_empty")] pub assets: PresetAssets,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub thumbnail: Option<String>, // đường dẫn tương đối trong pack
    #[serde(flatten)] pub extra: BTreeMap<String, serde_json::Value>, // trường lạ giữ nguyên (TC-UNIT-PRESET-006)
}

/// Preset hệ thống: `Key` (preset.builtin.<id>); user/pack: `Text` (nội dung người dùng — REQ-L01-23).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, Type)]
#[serde(untagged)]
pub enum PresetName {
    Key { key: String },
    Text { vi: String, #[serde(default)] en: Option<String> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema, Type)]
#[serde(rename_all = "snake_case")]
pub enum Category { #[default] General, Portrait, Wedding, Graduation, Travel, Street, Film, Bw, Food, Product, Night, Traditional }

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, Type)]
#[serde(rename_all = "snake_case")]
pub enum PresetGroup { Tone, Color, Look, Detail, Effects, Wb, Retouch, Optics, CropAspect }

impl PresetGroup {
    /// Nhóm opt-in mặc định không chọn khi áp (REQ-L01-09).
    pub fn opt_in(self) -> bool { matches!(self, Self::Wb | Self::Retouch | Self::Optics | Self::CropAspect) }
}

/// Lớp preset của một lá — bảng `rules.rs` theo contracts/amount-rules.md (REQ-L01-03).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PresetClass { Yes, OptIn, Never }

/// Lớp và nhóm của một lá (JSON Pointer); `None` = lá chưa phân lớp (test TC-UNIT-PRESET-021 cấm).
/// Lá `Never` có nhóm `None`.
pub fn rule_of(path: &str) -> Option<(PresetClass, Option<PresetGroup>)> { unimplemented!() }

/// WB trong overlay: tuyệt đối hoặc tương đối (REQ-L01-13). `Relative` đứng trước: `untagged` thử theo thứ tự
/// và mọi trường của `Absolute` đều tùy chọn.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum WbOverlay {
    Relative { relative: WbRelative },
    Absolute { #[serde(default)] mode: Option<String>, #[serde(default)] temp_k: Option<u16>, #[serde(default)] tint: Option<i16> },
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct WbRelative { pub temp_mired_delta: f32 /* −200..=200 */, pub tint_delta: i16 /* −150..=150 */ }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RetouchRecipe {
    pub level: u8,                                   // 0..=3
    #[serde(default)] pub skin_tone: Option<String>, // keep|cool_white|warm_white|cream|honey (SPEC-R03)
    #[serde(default)] pub skin_tone_amount: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
pub struct PresetAssets {
    #[serde(default)] pub lut: Option<AssetRef>,           // chỉ `.cube` ở v1 (P08)
}
impl PresetAssets { pub fn is_empty(&self) -> bool { self.lut.is_none() } }
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AssetRef { pub file: String, pub sha256: String, #[serde(default)] pub input_space: Option<String>, pub license: String }

/// Nguồn gốc (Concept §4.4 (1), BR-036; L04 dùng cho trend pack).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema, Type)]
pub struct Provenance {
    #[serde(default)] pub source: ProvenanceSource,
    #[serde(default)] pub urls: Vec<String>,
    #[serde(default)] pub collected: Option<String>,        // ISO date
    #[serde(default)] pub derived_from: Option<String>,     // id trong presets_vn.json / presets_cn.json
    #[serde(default)] pub verified_from_source: bool,
    #[serde(default)] pub unsourced_fields: Vec<String>,
    #[serde(default)] pub dropped_fields: Vec<String>,
    #[serde(default)] pub confidence: Option<String>,       // high|medium|low
    #[serde(default)] pub curator: Option<String>,
    #[serde(default)] pub bap_report: Option<String>,       // id báo cáo BAP rút gọn (L04)
    #[serde(default)] pub experimental: bool,               // nhãn "Thử nghiệm" (BR-036)
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema, Type)]
#[serde(rename_all = "snake_case")]
pub enum ProvenanceSource { #[default] User, Internal, Research, ImportXmp, Pack }

// ───────────── Áp preset ─────────────

/// Kế hoạch áp: A (trước), B (sau overlay), nhóm chọn — giữ trong session cho chỉnh Amount (REQ-L01-07/08).
pub struct ApplyPlan {
    pub preset_id: String,
    pub preset_hash: [u8; 32],                     // blake3(canonical preset)
    pub groups: Vec<PresetGroup>,
    pub a: BTreeMap<String /* JSON Pointer */, serde_json::Value>,
    pub b: BTreeMap<String, serde_json::Value>,    // WB tương đối đã giải, LUT asset đã đổi sang lut_id
}

/// P(t) cho mọi path của plan (REQ-L01-05/06). t ∈ [0, 2]. Tất định; loại Amount/min/max/step từ `params_schema()`.
pub fn resolve(plan: &ApplyPlan, t: f32) -> Result<serde_json::Value /* merge patch */, ResolveError> { unimplemented!() }

#[derive(Debug, Clone, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ApplyReport { pub skipped: Vec<ReportItem>, pub clamped: Vec<ReportItem> }
#[derive(Debug, Clone, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LoadReport { pub migrated_from: Option<u32>, pub readonly_newer: bool, pub ignored_paths: Vec<String>, pub clamped: Vec<ReportItem> }
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ReportItem { pub path: String, pub reason_key: String, pub value: Option<serde_json::Value> }

// ───────────── Pack (REQ-L01-21) ─────────────
pub const PACK_MAX_ENTRIES: usize = 2000;
pub const PACK_MAX_UNCOMPRESSED: u64 = 256 << 20;
pub const PACK_MAX_RATIO: u64 = 100;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct PackManifest {
    pub pack_schema_version: u32,                 // 1
    pub id: String,                               // ^[a-z0-9_]{1,64}$
    pub version: String,
    pub name: PresetName,
    pub files: Vec<PackFile>,                     // mọi tệp trừ pack.json và pack.sig
    #[serde(default)] pub min_app_version: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct PackFile { pub path: String, pub sha256: String, pub bytes: u64 }
/// `Verified` chỉ khi `pack.sig` khớp khóa công khai của nhà phát hành nhúng trong ứng dụng (REQ-L01-21).
pub enum PackTrust { Verified, Unverified }

#[derive(Debug, thiserror::Error)]
pub enum ResolveError { #[error("path {0} không có trong schema")] UnknownPath(String), #[error("kiểu sai tại {0}")] Type(String) }
// Lỗi nạp/pack → IpcError E_PRESET_INVALID {reason, pointer} (key common.error.preset_invalid — DEC-011).
