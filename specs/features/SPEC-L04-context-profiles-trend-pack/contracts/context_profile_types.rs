//! Hợp đồng SPEC-L04. Kiểu lưu tệp thuộc `literaw-io::context`; phần phân giải thuộc R06.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const CONTEXT_IDS: [&str; 15] = [
    "wedding", "prewedding", "graduation", "corporate", "beauty_ad", "fashion", "street", "travel",
    "food", "product", "newborn", "elderly", "mens", "aodai", "night_neon",
];
pub const DEFAULT_ALIASES: [(&str, &str); 3] = [
    ("male", "mens"),
    ("studio", "prewedding"),
    ("co_phuc", "aodai"),
];
pub const WARMTH_TO_MIRED: f32 = -6.0; // Hệ số ước lượng cho profile, spec §9 Q4.

/// Id chuẩn dạng chuỗi. Kiểm tập CONTEXT_IDS khi đọc; IPC dùng Option cho "none".
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema, specta::Type)]
pub struct ContextId(pub String);

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ContextProfilesFile {
    pub schema_version: u32,
    pub data_version: String,
    pub profiles: Vec<ContextProfile>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ContextProfile {
    pub id: ContextId,
    pub name_key: String,
    pub goal_key: String,
    pub avoid: Vec<String>,
    pub retouch: ContextRetouchData,
    pub tone_defaults: ToneDefaults,
    pub presets: PresetRecs,
    pub ui: ProfileUi,
    pub provenance: ProfileProvenance,
}

/// Hình dạng tệp theo R06 `context-defaults.md` §1. Chuyển cho R06 để phân giải và kẹp.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ContextRetouchData {
    pub retouch_level_default: u8,
    pub default_smoothing_pct: f32,
    pub liquify_max_pct: LiquifyCaps,
    pub grain_level: u8,
    #[serde(rename = "max_delta_L")]
    pub max_delta_l: f32,
    #[serde(default)]
    pub guard_rules: BTreeMap<String, bool>,
    #[serde(default)]
    pub guard_overrides: BTreeMap<String, f32>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LiquifyCaps {
    pub face: f32,
    pub eye: f32,
    pub body: f32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ToneDefaults {
    pub contrast_delta: i16,
    pub saturation_delta: i16,
    pub warmth_delta: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PresetRecs {
    pub recommended: Vec<String>,
    #[serde(default)]
    pub avoid_tags: Vec<String>,
    pub skin_protect_min: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProfileUi {
    pub icon: String,
    pub order: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProfileProvenance {
    pub source: String,
    pub confidence: String,
    #[serde(default)]
    pub refs: Vec<String>,
    #[serde(default)]
    pub overrides: Vec<ProfileOverride>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProfileOverride {
    pub field: String,
    pub from: serde_json::Value,
    pub to: serde_json::Value,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ContextSummary {
    pub id: ContextId,
    pub name_key: String,
    pub goal_key: String,
    pub avoid_keys: Vec<String>,
    pub level: u8,
    pub icon: String,
    pub recommended_preset_ids: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, specta::Type)]
#[serde(default, rename_all = "camelCase")]
pub struct ApplyContextOpts {
    pub with_preset: bool,
    pub with_retouch: bool,
}
