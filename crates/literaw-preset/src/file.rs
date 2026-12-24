//! `.literaw-preset.json` types (REQ-L01-01) and the generated JSON Schema (DEC-012).

use crate::PresetGroup;
use schemars::{JsonSchema, generate::SchemaSettings};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub const PRESET_SCHEMA_VERSION: u32 = 1;
pub const PRESET_SCHEMA_URL: &str = "https://literaw.app/schema/preset/1.json";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PresetFile {
    #[serde(rename = "$schema", default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "String", extend("const" = PRESET_SCHEMA_URL))]
    pub schema_url: Option<String>,
    #[schemars(extend("const" = PRESET_SCHEMA_VERSION))]
    pub schema_version: u32,
    /// system: `vn_kem_01`; user: `u_` + 16 hex; xmp: `x_` + 16 hex.
    #[schemars(regex(pattern = r"^[a-z0-9_]{1,64}$"))]
    pub id: String,
    /// semver
    #[schemars(regex(pattern = r"^\d+\.\d+\.\d+$"))]
    pub version: String,
    pub name: PresetName,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "PresetName")]
    pub description: Option<PresetName>,
    #[serde(default)]
    pub category: Category,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 16), inner(regex(pattern = r"^[a-z][a-z0-9_]{0,31}$")))]
    pub tags: Vec<String>,
    /// Context Profile ids (SPEC-L04).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 15), inner(regex(pattern = r"^[a-z][a-z0-9_]{0,31}$")))]
    pub context: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 15), inner(regex(pattern = r"^[a-z][a-z0-9_]{0,31}$")))]
    pub avoid_context: Vec<String>,
    #[serde(default)]
    pub provenance: Provenance,
    #[schemars(range(min = 0, max = 100))]
    pub amount_default: u8,
    #[schemars(length(min = 1), extend("uniqueItems" = true))]
    pub groups: Vec<PresetGroup>,
    /// `PARAMS_SCHEMA_VERSION` (SPEC-P02) at save time.
    #[schemars(range(min = 2))]
    pub params_schema_version: u32,
    /// Sparse overlay of `DevelopParams`: an absent path is not touched (REQ-L01-02).
    #[schemars(extend("type" = "object"))]
    pub params: Value,
    /// Absent = not touched (DEC-091, REQ-L01-10).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "u8", range(min = 0, max = 100))]
    pub skin_protect: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "RetouchRecipe")]
    pub retouch_recipe: Option<RetouchRecipe>,
    #[serde(default, skip_serializing_if = "PresetAssets::is_empty")]
    pub assets: PresetAssets,
    /// Path relative to the pack.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "String", regex(pattern = r"^[A-Za-z0-9_./-]{1,128}$"))]
    pub thumbnail: Option<String>,
    /// Unknown root fields, written back unchanged.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// System presets use `Key` (`preset.builtin.<id>`); user/pack presets use `Text` (REQ-L01-23).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, specta::Type)]
#[serde(untagged, deny_unknown_fields)]
pub enum PresetName {
    Key {
        #[schemars(regex(pattern = r"^[a-z][a-z0-9_]*(\.[a-z0-9_]+)+$"))]
        key: String,
    },
    Text {
        #[schemars(length(min = 1, max = 80))]
        vi: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(with = "String", length(max = 80))]
        en: Option<String>,
    },
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema, specta::Type,
)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    #[default]
    General,
    Portrait,
    Wedding,
    Graduation,
    Travel,
    Street,
    Film,
    Bw,
    Food,
    Product,
    Night,
    Traditional,
}

/// WB inside the overlay (REQ-L01-13). `Relative` comes first: `untagged` tries variants in order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged, deny_unknown_fields)]
pub enum WbOverlay {
    Relative {
        relative: WbRelative,
    },
    Absolute {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mode: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        temp_k: Option<u16>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tint: Option<i16>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WbRelative {
    /// −200..=200
    pub temp_mired_delta: f32,
    /// −150..=150
    pub tint_delta: i16,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RetouchRecipe {
    #[schemars(range(min = 0, max = 3))]
    pub level: u8,
    /// SPEC-R03
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "String", extend("enum" = ["keep", "cool_white", "warm_white", "cream", "honey"]))]
    pub skin_tone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "u8", range(min = 0, max = 100))]
    pub skin_tone_amount: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PresetAssets {
    /// `.cube` only in v1 (SPEC-P08).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "AssetRef")]
    pub lut: Option<AssetRef>,
}

impl PresetAssets {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lut.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AssetRef {
    #[schemars(regex(pattern = r"^[A-Za-z0-9_./-]{1,128}$"))]
    pub file: String,
    #[schemars(regex(pattern = r"^[0-9a-f]{64}$"))]
    pub sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "String", extend("enum" = ["display_srgb", "display_rec709_g24", "scene_log_literaw"]))]
    pub input_space: Option<String>,
    #[schemars(length(min = 2, max = 64))]
    pub license: String,
}

/// Where a preset comes from (Concept §4.4 (1), BR-036).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema, specta::Type)]
#[serde(deny_unknown_fields)]
pub struct Provenance {
    #[serde(default)]
    pub source: ProvenanceSource,
    #[serde(default)]
    #[schemars(length(max = 16), inner(url))]
    pub urls: Vec<String>,
    /// ISO date
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "String", extend("format" = "date"))]
    pub collected: Option<String>,
    /// Id in `presets_vn.json` / `presets_cn.json`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "String", length(max = 64))]
    pub derived_from: Option<String>,
    #[serde(default)]
    pub verified_from_source: bool,
    #[serde(default)]
    pub unsourced_fields: Vec<String>,
    #[serde(default)]
    pub dropped_fields: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "String", extend("enum" = ["high", "medium", "low"]))]
    pub confidence: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "String", length(max = 64))]
    pub curator: Option<String>,
    /// Short BAP report id (SPEC-L04).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "String", length(max = 64))]
    pub bap_report: Option<String>,
    /// Shows the "Experimental" label (BR-036).
    #[serde(default)]
    pub experimental: bool,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema, specta::Type,
)]
#[serde(rename_all = "snake_case")]
pub enum ProvenanceSource {
    #[default]
    User,
    Internal,
    Research,
    ImportXmp,
    Pack,
}

const SCHEMA_EXAMPLE: &str = r#"{
  "$schema": "https://literaw.app/schema/preset/1.json",
  "schema_version": 1, "id": "vn_kem_01", "version": "1.0.0",
  "name": { "key": "preset.builtin.vn_kem_01" },
  "category": "portrait", "tags": ["warm", "cream"],
  "context": ["wedding", "prewedding", "graduation"], "avoid_context": ["food"],
  "provenance": { "source": "research", "derived_from": "vn-kem-01", "verified_from_source": false, "confidence": "medium", "experimental": true },
  "amount_default": 80, "groups": ["tone", "color", "effects", "wb"], "params_schema_version": 2,
  "params": {
    "wb": { "relative": { "temp_mired_delta": -24, "tint_delta": 5 } },
    "exposure": { "ev": 0.2 },
    "tone": { "contrast": -20, "highlights": -40, "shadows": 25, "whites": -10, "blacks": 20 },
    "curve": { "rgb": [[0, 0.0588], [0.251, 0.2745], [0.7529, 0.7843], [1, 0.9804]] },
    "hsl": { "orange": { "h": 0, "s": -15, "l": 15 }, "yellow": { "s": -20 } },
    "grading": { "shadows": { "h": 30, "s": 10 }, "highlights": { "h": 50, "s": 12 }, "balance": 0 },
    "presence": { "clarity": -10 },
    "effects": { "grain": { "amount": 10 } }
  },
  "skin_protect": 60
}"#;

/// Pretty-printed, deterministic JSON Schema 2020-12 of [`PresetFile`], with trailing newline.
#[must_use]
pub fn preset_schema_json() -> String {
    let generator = SchemaSettings::draft2020_12().into_generator();
    let mut schema = serde_json::to_value(generator.into_root_schema_for::<PresetFile>())
        .unwrap_or_else(|_| json!({}));
    if let Some(obj) = schema.as_object_mut() {
        obj.insert("$id".into(), json!(PRESET_SCHEMA_URL));
        obj.insert("title".into(), json!("LiteRAW preset v1 (SPEC-L01)"));
        obj.insert(
            "examples".into(),
            json!([serde_json::from_str::<Value>(SCHEMA_EXAMPLE).unwrap_or_default()]),
        );
    }
    let mut out = serde_json::to_string_pretty(&schema).unwrap_or_default();
    out.push('\n');
    out
}
