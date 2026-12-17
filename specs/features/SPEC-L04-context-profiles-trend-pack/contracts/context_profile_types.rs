//! Contract (Draft) — SPEC-L04 Context Profiles. Nguồn thật: `crates/literaw-io/src/context/`.
//! Phần `RetouchDefaults` do SPEC-R06 sở hữu (re-export từ crate retouch); L04 không định nghĩa lại logic `resolve`.

use serde::{Deserialize, Serialize};
use schemars::JsonSchema;

pub const CONTEXT_IDS: [&str; 15] = [
    "wedding", "prewedding", "graduation", "corporate", "beauty_ad", "fashion", "street", "travel",
    "food", "product", "newborn", "elderly", "mens", "aodai", "night_neon",
];
pub const DEFAULT_ALIASES: [(&str, &str); 3] = [("male", "mens"), ("studio", "prewedding"), ("co_phuc", "aodai")];
pub const WARMTH_TO_MIRED: f32 = -6.0;          // [ƯỚC LƯỢNG] spec §9 Q4
pub const CUSTOM_PROFILE_MAX_BYTES: usize = 64 << 10;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema, specta::Type)]
pub struct ContextId(pub String);               // 15 id hệ thống | "u_<12hex>" | "none"

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ContextProfilesFile {
    pub schema_version: u32,
    pub data_version: String,
    #[serde(default)] pub aliases: std::collections::BTreeMap<String, ContextId>,
    pub profiles: Vec<ContextProfile>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ContextProfile {
    pub id: ContextId,
    pub based_on: Option<ContextId>,
    pub name_key: String,
    pub name_text: Option<NameText>,            // chỉ profile tùy chỉnh
    pub goal_key: String,
    pub avoid: Vec<String>,
    pub retouch: RetouchDefaults,               // = literaw_retouch::guard::ContextRetouch (SPEC-R06)
    pub tone_defaults: ToneDefaults,
    pub presets: PresetRecs,
    pub ui: ProfileUi,
    pub provenance: ProfileProvenance,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, specta::Type)]
pub struct NameText { pub vi: Option<String>, pub en: Option<String> }

/// Bản sao hình dạng để đọc tệp; kiểu thật nằm ở R06.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct RetouchDefaults {
    pub retouch_level_default: u8,
    pub default_smoothing_pct: f32,
    pub liquify_max_pct: LiquifyCaps,
    pub grain_level: u8,
    pub max_delta_L: f32,
    #[serde(default)] pub guard_rules: std::collections::BTreeMap<String, bool>,
    #[serde(default)] pub guard_overrides: std::collections::BTreeMap<String, f32>,
    #[serde(default = "yes")] pub auto_skin_tone: bool,
}
fn yes() -> bool { true }

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema)]
pub struct LiquifyCaps { pub face: f32, pub eye: f32, pub body: f32 }

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, specta::Type)]
pub struct ToneDefaults { pub contrast_delta: f32, pub saturation_delta: f32, pub warmth_delta: f32 }

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, specta::Type)]
pub struct PresetRecs { pub recommended: Vec<String>, #[serde(default)] pub avoid_tags: Vec<String>, pub skin_protect_min: f32 }

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, specta::Type)]
pub struct ProfileUi { pub icon: String, pub order: u16 }

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ProfileProvenance { pub source: String, pub confidence: String, #[serde(default)] pub refs: Vec<String>, #[serde(default)] pub overrides: Vec<serde_json::Value> }

/// Tóm tắt cho UI (IPC `ctx_list`).
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct ContextSummary {
    pub id: ContextId,
    pub name_key: Option<String>,
    pub name_text: Option<NameText>,
    pub goal_key: String,
    pub avoid_keys: Vec<String>,
    pub level: u8,                // hiển thị chữ context.level.*
    pub custom: bool,
    pub icon: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct ApplyContextOpts { pub with_preset: bool, pub with_retouch: bool }

/// Đặc trưng ảnh cho gợi ý (chỉ trong bộ nhớ, không lưu — REQ-L04-15).
#[derive(Debug, Clone, Copy)]
pub struct SuggestFeatures { pub cct_as_shot_k: Option<f32>, pub median_y: f32, pub faces: u32, pub skin_l_median: Option<f32> }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum SuggestReason { IndoorWarm, Night, Portrait, NoPeople, OutdoorSun, ContextMatch, SkinLightAvoid, SkinDeepAvoid }

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct Suggestion { pub preset_id: String, pub reasons: Vec<SuggestReason>, pub score: f32 }

/// Ngưỡng luật gợi ý (REQ-L04-14) — [ƯỚC LƯỢNG].
pub const SUGGEST_INDOOR_CCT_K: f32 = 4500.0;
pub const SUGGEST_NIGHT_MEDIAN_Y: f32 = 0.05;
pub const SUGGEST_MIN: usize = 3;
pub const SUGGEST_MAX: usize = 5;
