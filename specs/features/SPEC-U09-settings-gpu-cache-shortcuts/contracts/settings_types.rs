//! SPEC-U09 — kiểu cài đặt (bản phác thảo để review; nguồn sự thật Rust theo DEC-012;
//! settings.schema.json và TS sinh bằng schemars + tauri-specta). Không phải mã sản phẩm.
//! Khối thuộc spec khác (performance, ai, tooltip, export, privacy…) do spec đó định nghĩa kiểu,
//! U09 chỉ nhúng và chịu trách nhiệm load/validate/migrate/ghi.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const SETTINGS_SCHEMA_VERSION: u32 = 2;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum GpuBackend { #[default] Dx12, Vulkan, Warp }

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct PendingSwitch { pub at_unix: i64, pub prev_adapter: String, pub prev_backend: GpuBackend }

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct GpuSettings { pub adapter: String /* "auto" | AdapterId */, pub backend: GpuBackend, pub pending_switch: Option<PendingSwitch> }
impl Default for GpuSettings { fn default() -> Self { Self { adapter: "auto".into(), backend: GpuBackend::Dx12, pending_switch: None } } }

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct CacheSettings { pub thumbs_max_gb: f32 /* 1..=50, DEC-042 */, pub ai_max_mb: u32 /* 512..=20480 */ }
impl Default for CacheSettings { fn default() -> Self { Self { thumbs_max_gb: 2.0, ai_max_mb: 2048 } } }

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct PathSettings {
    pub export_default: String,
    pub cache_dir: Option<String>,
    pub models_dir: Option<String>,
    pub presets_dir: Option<String>,
    pub logs_dir: Option<String>,
    pub sidecar_fallback: bool,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum ShortcutPreset { #[default] Literaw, Lightroom }

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct ShortcutSettings { pub preset: ShortcutPreset, pub overrides: BTreeMap<String, Vec<String>> }

/// Kết quả validate từng trường (REQ-U09-03): path JSON Pointer của trường bị reset.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct LoadReport { pub migrated_from: Option<u32>, pub reset_fields: Vec<String>, pub corrupt_backup: bool }

// ───────── GPU ─────────
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct AdapterInfo {
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub vram_mb: u32,
    pub integrated: bool,
    pub backends: Vec<GpuBackend>,
    pub tier: Option<char>, // 'A' | 'B' | 'C' (NFR-025)
    pub driver_version: Option<String>,
    pub blocked_reason: Option<String>, // key i18n, vd. "common.settings.gpu.blocked.old_driver"
    pub in_use: bool,
}

// ───────── Cache ─────────
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum CacheKind { Thumbs, Ai, Temp }

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CacheStat { pub kind: CacheKind, pub bytes: u64, pub limit_bytes: Option<u64>, pub items: u64, pub estimated: bool }

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum MovableDir { Cache, Models, Presets, Logs }
