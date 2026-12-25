//! `Settings` v2, the source of truth for `settings.schema.json` (DEC-012).
//! Blocks owned by other specs keep their unknown fields; U09's strict blocks drop them.
// `specta_typescript::Unknown` is a ZST marker type used in `#[specta(type = BTreeMap<String, ...>)]`.
#![allow(clippy::zero_sized_map_values)]

use schemars::{JsonSchema, generate::SchemaSettings};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

pub const SETTINGS_SCHEMA_VERSION: u32 = 2;

/// Fields this build does not type; written back unchanged.
pub type Extra = Map<String, Value>;

macro_rules! choice {
    ($name:ident { $first:ident $(, $rest:ident)* }) => {
        #[derive(Serialize, Deserialize, JsonSchema, specta::Type, Clone, Copy, PartialEq, Eq, Debug, Default)]
        #[serde(rename_all = "snake_case")]
        pub enum $name { #[default] $first $(, $rest)* }
    };
}

choice!(Locale { Vi, En });
choice!(Theme { Dark, Light, Auto });
choice!(CanvasBg {
    Dark,
    Gray18,
    Light
});
choice!(TooltipMode { On, Shift, Off });
choice!(DetailLevel { Rich, Basic });
choice!(GpuBackend { Dx12, Vulkan, Warp });
choice!(PreviewQualitySetting {
    Auto,
    Low,
    Medium,
    High
});
choice!(AiProvider { Auto, Gpu, Cpu });
choice!(OutputSpace {
    Srgb,
    Adobergb,
    Displayp3
});
choice!(ShortcutPreset { Literaw, Lightroom });

#[derive(Serialize, Deserialize, JsonSchema, specta::Type, Clone, Debug, PartialEq)]
#[serde(default)]
#[schemars(extend(
    "$id" = "https://literaw.example/schemas/settings.schema.json",
    "required" = ["schema_version"]
))]
pub struct Settings {
    #[schemars(extend("const" = 2))]
    pub schema_version: u32,
    #[schemars(extend("x-owner" = "SPEC-F05"))]
    pub locale: Locale,
    #[schemars(extend("x-owner" = "SPEC-U01"))]
    pub theme: Theme,
    #[schemars(extend("x-owner" = "SPEC-U01"))]
    pub ui: UiSettings,
    #[schemars(extend("x-owner" = "SPEC-F05"))]
    pub tooltip: TooltipSettings,
    #[schemars(extend("x-owner" = "SPEC-U09"))]
    pub gpu: GpuSettings,
    #[schemars(extend("x-owner" = "SPEC-P11"))]
    pub performance: PerformanceSettings,
    #[schemars(extend("x-owner" = "SPEC-M02"))]
    pub ai: AiSettings,
    #[schemars(extend("x-owner" = "SPEC-U09"))]
    pub cache: CacheSettings,
    #[schemars(extend("x-owner" = "SPEC-U09"))]
    pub paths: PathSettings,
    #[schemars(extend("x-owner" = "SPEC-P13"))]
    pub sidecar: SidecarSettings,
    #[schemars(extend("x-owner" = "SPEC-P04"))]
    pub color: ColorSettings,
    #[schemars(extend("x-owner" = "SPEC-P12"))]
    #[specta(type = BTreeMap<String, specta_typescript::Unknown>)]
    pub export: Extra,
    #[schemars(extend("x-owner" = "SPEC-D06"))]
    pub privacy: PrivacySettings,
    #[schemars(extend("x-owner" = "SPEC-D03"))]
    #[specta(type = BTreeMap<String, specta_typescript::Unknown>)]
    pub updates: Extra,
    #[schemars(extend("x-owner" = "SPEC-F06"))]
    #[specta(type = BTreeMap<String, specta_typescript::Unknown>)]
    pub logging: Extra,
    #[schemars(extend("x-owner" = "SPEC-R06"))]
    #[specta(type = BTreeMap<String, specta_typescript::Unknown>)]
    pub retouch: Extra,
    #[schemars(extend("x-owner" = "SPEC-L04"))]
    #[specta(type = BTreeMap<String, specta_typescript::Unknown>)]
    pub context: Extra,
    #[schemars(extend("x-owner" = "SPEC-U08"))]
    #[specta(type = BTreeMap<String, specta_typescript::Unknown>)]
    pub batch: Extra,
    #[schemars(extend("x-owner" = "SPEC-U09"))]
    pub shortcuts: ShortcutSettings,
    #[serde(flatten)]
    #[specta(skip)]
    pub extra: Extra,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: SETTINGS_SCHEMA_VERSION,
            locale: Locale::default(),
            theme: Theme::default(),
            ui: UiSettings::default(),
            tooltip: TooltipSettings::default(),
            gpu: GpuSettings::default(),
            performance: PerformanceSettings::default(),
            ai: AiSettings::default(),
            cache: CacheSettings::default(),
            paths: PathSettings::default(),
            sidecar: SidecarSettings::default(),
            color: ColorSettings::default(),
            export: Extra::new(),
            privacy: PrivacySettings::default(),
            updates: Extra::new(),
            logging: Extra::new(),
            retouch: Extra::new(),
            context: Extra::new(),
            batch: Extra::new(),
            shortcuts: ShortcutSettings::default(),
            extra: Extra::new(),
        }
    }
}

/// T-U01-05 adds `UiSettings` fields; until then they round-trip through `extra`.
#[derive(Serialize, Deserialize, JsonSchema, specta::Type, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct UiSettings {
    #[schemars(extend("x-owner" = "SPEC-U09"))]
    pub canvas_bg: CanvasBg,
    #[serde(flatten)]
    #[specta(skip)]
    pub extra: Extra,
}

#[derive(Serialize, Deserialize, JsonSchema, specta::Type, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
#[schemars(extend("additionalProperties" = false))]
pub struct TooltipSettings {
    pub mode: TooltipMode,
    #[schemars(range(min = 0, max = 2000))]
    pub delay_ms: u32,
    pub detail_level: DetailLevel,
}

impl Default for TooltipSettings {
    fn default() -> Self {
        Self {
            mode: TooltipMode::On,
            delay_ms: 400,
            detail_level: DetailLevel::Rich,
        }
    }
}

#[derive(Serialize, Deserialize, JsonSchema, specta::Type, Clone, Debug, PartialEq, Eq)]
pub struct PendingSwitch {
    pub at_unix: u32,
    pub prev_adapter: String,
    pub prev_backend: GpuBackend,
    pub failed_starts: u32,
}

#[derive(Serialize, Deserialize, JsonSchema, specta::Type, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
#[schemars(extend("additionalProperties" = false))]
pub struct GpuSettings {
    /// `auto`, `warp` or `<vendor hex4>:<device hex4>:<n>`; only `gpu_select` changes it.
    pub adapter: String,
    pub backend: GpuBackend,
    pub pending_switch: Option<PendingSwitch>,
}

impl Default for GpuSettings {
    fn default() -> Self {
        Self {
            adapter: "auto".into(),
            backend: GpuBackend::Dx12,
            pending_switch: None,
        }
    }
}

#[derive(Serialize, Deserialize, JsonSchema, specta::Type, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct PerformanceSettings {
    pub preview_quality: PreviewQualitySetting,
    /// 0 = automatic.
    #[schemars(range(min = 0, max = 64))]
    pub threads: u32,
    #[schemars(range(min = 1, max = 3))]
    pub max_sessions: u32,
    #[serde(flatten)]
    #[specta(skip)]
    pub extra: Extra,
}

impl Default for PerformanceSettings {
    fn default() -> Self {
        Self {
            preview_quality: PreviewQualitySetting::Auto,
            threads: 0,
            max_sessions: 3,
            extra: Extra::new(),
        }
    }
}

#[derive(Serialize, Deserialize, JsonSchema, specta::Type, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct AiSettings {
    pub provider: AiProvider,
    /// `follow_pipeline` or a stable adapter id as in `gpu.adapter`.
    pub adapter: String,
    pub force_fp32: bool,
    #[serde(flatten)]
    #[specta(skip)]
    pub extra: Extra,
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            provider: AiProvider::Auto,
            adapter: "follow_pipeline".into(),
            force_fp32: true,
            extra: Extra::new(),
        }
    }
}

#[derive(Serialize, Deserialize, JsonSchema, specta::Type, Clone, Debug, PartialEq)]
#[serde(default)]
#[schemars(extend("additionalProperties" = false))]
pub struct CacheSettings {
    #[schemars(range(min = 1, max = 50))]
    pub thumbs_max_gb: f32,
    #[schemars(range(min = 512, max = 20480))]
    pub ai_max_mb: u32,
}

impl Default for CacheSettings {
    fn default() -> Self {
        Self {
            thumbs_max_gb: 2.0,
            ai_max_mb: 2048,
        }
    }
}

#[derive(
    Serialize, Deserialize, JsonSchema, specta::Type, Clone, Debug, Default, PartialEq, Eq,
)]
#[serde(default)]
#[schemars(extend("additionalProperties" = false))]
pub struct PathSettings {
    pub export_default: String,
    pub cache_dir: Option<String>,
    pub models_dir: Option<String>,
    /// Root holding `user/` and `packs/`.
    pub presets_dir: Option<String>,
    /// Read-only in 1.0 (Q-F06-08).
    pub logs_dir: Option<String>,
    pub sidecar_fallback: bool,
}

#[derive(Serialize, Deserialize, JsonSchema, specta::Type, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct SidecarSettings {
    #[schemars(range(min = 0, max = 200))]
    pub history_persist: u32,
    #[serde(flatten)]
    #[specta(skip)]
    pub extra: Extra,
}

impl Default for SidecarSettings {
    fn default() -> Self {
        Self {
            history_persist: 50,
            extra: Extra::new(),
        }
    }
}

#[derive(Serialize, Deserialize, JsonSchema, specta::Type, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct ColorSettings {
    pub monitor_profile: String,
    pub default_output: OutputSpace,
    #[serde(flatten)]
    #[specta(skip)]
    pub extra: Extra,
}

impl Default for ColorSettings {
    fn default() -> Self {
        Self {
            monitor_profile: "auto".into(),
            default_output: OutputSpace::Srgb,
            extra: Extra::new(),
        }
    }
}

#[derive(
    Serialize, Deserialize, JsonSchema, specta::Type, Clone, Debug, Default, PartialEq, Eq,
)]
#[serde(default)]
pub struct PrivacySettings {
    pub air_gapped: bool,
    #[serde(flatten)]
    #[specta(skip)]
    pub extra: Extra,
}

#[derive(
    Serialize, Deserialize, JsonSchema, specta::Type, Clone, Debug, Default, PartialEq, Eq,
)]
#[serde(default)]
#[schemars(extend("additionalProperties" = false))]
pub struct ShortcutSettings {
    pub preset: ShortcutPreset,
    /// actionId -> keys (`KeyboardEvent.code`); `[]` removes the binding.
    #[schemars(extend("additionalProperties" = {"type": "array", "items": {"type": "string"}, "maxItems": 4}))]
    pub overrides: BTreeMap<String, Vec<String>>,
}

/// Result of loading the file (REQ-U09-03); `reset_fields` are JSON Pointers.
#[derive(Serialize, Deserialize, specta::Type, Clone, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LoadReport {
    pub migrated_from: Option<u32>,
    pub reset_fields: Vec<String>,
    pub corrupt_backup: bool,
    pub newer_version: bool,
}

/// Deterministic JSON Schema (draft 2020-12) of [`Settings`], with trailing newline.
#[must_use]
pub fn settings_schema_json() -> String {
    let schema = SchemaSettings::draft2020_12()
        .into_generator()
        .into_root_schema_for::<Settings>();
    let mut out = serde_json::to_string_pretty(&schema).unwrap_or_default();
    out.push('\n');
    out
}
