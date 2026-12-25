//! `settings.ui` (SPEC-U01, `contracts/ui-state.schema.json`), next to `Settings` v2.

use super::types::{CanvasBg, Extra};
use schemars::{JsonSchema, generate::SchemaSettings};
use serde::{Deserialize, Serialize};

pub(super) const PANEL_WIDTH_MIN: u32 = 240;
pub(super) const PANEL_WIDTH_MAX: u32 = 480;
pub(super) const MAX_SESSION_IMAGES: usize = 3;
pub(super) const FONT_SCALES: [f32; 3] = [1.0, 1.25, 1.5];

#[derive(
    Serialize, Deserialize, JsonSchema, specta::Type, Clone, Copy, PartialEq, Eq, Debug, Default,
)]
#[serde(rename_all = "snake_case")]
#[schemars(inline)]
pub enum UiLevel {
    Oneclick,
    #[default]
    Basic,
    Advanced,
}

#[derive(
    Serialize, Deserialize, JsonSchema, specta::Type, Clone, Copy, PartialEq, Eq, Debug, Default,
)]
#[serde(rename_all = "snake_case")]
#[schemars(inline)]
pub enum UiModule {
    #[default]
    Library,
    Edit,
    Retouch,
    Effects,
    Export,
}

#[derive(Serialize, Deserialize, JsonSchema, specta::Type, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
#[schemars(inline, extend("additionalProperties" = false))]
pub struct PanelsSettings {
    pub left_collapsed: bool,
    pub right_collapsed: bool,
    pub filmstrip_collapsed: bool,
    #[schemars(range(min = 240, max = 480))]
    pub left_width: u32,
    #[schemars(range(min = 240, max = 480))]
    pub right_width: u32,
}

impl Default for PanelsSettings {
    fn default() -> Self {
        Self {
            left_collapsed: false,
            right_collapsed: false,
            filmstrip_collapsed: false,
            left_width: 280,
            right_width: 320,
        }
    }
}

/// Crash-recovery flag (REQ-U01-24); image ids only, never names or paths.
#[derive(Serialize, Deserialize, JsonSchema, specta::Type, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
#[schemars(inline, extend("additionalProperties" = false))]
pub struct UiSession {
    pub clean_exit: bool,
    #[schemars(extend("maxItems" = 3))]
    pub open_images: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub module: Option<UiModule>,
}

impl Default for UiSession {
    fn default() -> Self {
        Self {
            clean_exit: true,
            open_images: Vec::new(),
            module: None,
        }
    }
}

#[derive(Serialize, Deserialize, JsonSchema, specta::Type, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct UiSettings {
    #[schemars(extend("x-owner" = "SPEC-U09"))]
    pub canvas_bg: CanvasBg,
    pub level: UiLevel,
    pub module: UiModule,
    pub panels: PanelsSettings,
    #[schemars(extend("enum" = [1.0, 1.25, 1.5]))]
    pub font_scale: f32,
    /// U02 folder id, not a path.
    pub last_folder_id: Option<String>,
    pub session: UiSession,
    #[serde(flatten)]
    #[specta(skip)]
    pub extra: Extra,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            canvas_bg: CanvasBg::default(),
            level: UiLevel::default(),
            module: UiModule::default(),
            panels: PanelsSettings::default(),
            font_scale: 1.0,
            last_folder_id: None,
            session: UiSession::default(),
            extra: Extra::new(),
        }
    }
}

/// JSON Schema (draft 2020-12) of [`UiSettings`].
#[must_use]
pub fn ui_settings_schema_json() -> String {
    let schema = SchemaSettings::draft2020_12()
        .into_generator()
        .into_root_schema_for::<UiSettings>();
    serde_json::to_string_pretty(&schema).unwrap_or_default()
}
