//! SPEC-P02 — Phác thảo mô hình tham số (Rust là nguồn; schemars sinh params.schema.json). Status: Draft.
//! Vị trí: crates/literaw-core/src/params/{mod,sections,meta,store,canonical}.rs

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use specta::Type;

pub const PARAMS_SCHEMA_VERSION: u32 = 2; // REQ-P02-03 (v2: section `ai`/`heal`, đồng bộ `$id` — CHG-001/-002) — khác `paramsVersion` (revision runtime), xem Q-P02-07

// ───────────────────────────── Metadata x-literaw ─────────────────────────────
// Thuộc tính `#[param(...)]` là derive macro nội bộ (crate `literaw-params-derive`) sinh:
//  (1) `#[schemars(extend("x-literaw" = {...}))]`, (2) mục `ParamMeta` trong catalog, (3) PathToNodeMap.
// Nếu không viết proc-macro: dùng `#[schemars(extend(...))]` trực tiếp + test đồng bộ.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Type)]
#[serde(rename_all = "lowercase")]
pub enum Tier { Oneclick, Basic, Advanced }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Type)]
#[serde(rename_all = "snake_case")]
pub enum AmountRule { Lerp, LerpMired, LerpPoints, LerpPolar, Scale, Discrete } // REQ-P02-42: schema cũ `none` đọc như Discrete (#[serde(alias = "none")] trên Discrete), ghi ra `discrete`

/// Mục danh mục slider gửi UI (REQ-P02-21) — `dev_param_catalog`.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ParamMeta {
    pub path: String,               // JSON Pointer "/tone/shadows"
    pub node: String,               // "N08"
    pub kind: ParamKind,
    pub default: serde_json::Value,
    pub default_rgb: Option<serde_json::Value>,
    pub neutral: serde_json::Value,
    pub min: Option<f64>, pub max: Option<f64>, pub step: Option<f64>,
    pub unit: Option<String>,       // "K" | "EV" | "%" | "°" | "px"
    pub options: Option<Vec<serde_json::Value>>, // enum
    pub i18n: Option<String>,       // tool-leaf "edit.basic.shadows"
    pub tier: Tier,
    pub amount: AmountRule,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ParamKind { Int, Float, Bool, Enum, String, Points, Array }

// ───────────────────────────── DevelopParams ─────────────────────────────
// `#[serde(default, skip_serializing_if = "is_default")]` trên mọi trường → sparse (REQ-P02-04).
// Kiểu số dùng i16/f32; validate() kiểm range (serde không kiểm).

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]           // trường lạ ở params → E_INVALID_ARG; sidecar giữ trường lạ ở tầng Value (P13)
#[schemars(extend("x-literaw-schema-version" = 2))]
pub struct DevelopParams {
    #[serde(default, skip_serializing_if = "is_default")] pub wb: Wb,
    #[serde(default, skip_serializing_if = "is_default")] pub profile: Profile,
    #[serde(default, skip_serializing_if = "is_default")] pub exposure: Exposure,
    #[serde(default, skip_serializing_if = "is_default")] pub tone: Tone,
    #[serde(default, skip_serializing_if = "is_default")] pub curve: Curve,
    #[serde(default, skip_serializing_if = "is_default")] pub presence: Presence,
    #[serde(default, skip_serializing_if = "is_default")] pub hsl: Hsl,
    #[serde(default, skip_serializing_if = "is_default")] pub vibrance: i16,
    #[serde(default, skip_serializing_if = "is_default")] pub saturation: i16,
    #[serde(default, skip_serializing_if = "is_default")] pub grading: Grading,
    #[serde(default, skip_serializing_if = "is_default")] pub look: Look,
    #[serde(default, skip_serializing_if = "is_default")] pub denoise: Denoise,
    #[serde(default, skip_serializing_if = "is_default")] pub sharpen: Sharpen,
    #[serde(default, skip_serializing_if = "is_default")] pub lens: Lens,
    #[serde(default, skip_serializing_if = "is_default")] pub geometry: Geometry,
    #[serde(default, skip_serializing_if = "is_default")] pub effects: Effects,
    #[serde(default, skip_serializing_if = "is_default")] pub demosaic: Demosaic,
    #[serde(default, skip_serializing_if = "is_default")] pub ai: Ai,                              // A02/A03 (REQ-P02-31): face{group_mode, max_landmark_faces}, parsing{max_parse_faces, capability}
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub masks: Vec<serde_json::Value>,   // M01 thay bằng enum Mask
    #[serde(default, skip_serializing_if = "is_default")] pub retouch: RetouchEnvelope,             // R0x
    #[serde(default, skip_serializing_if = "is_default")] pub heal: HealEnvelope,                  // M06 → N04R (REQ-P02-40), ops ≤ 1000
}
fn is_default<T: Default + PartialEq>(v: &T) -> bool { *v == T::default() }

// Ví dụ một section (các section khác theo params.schema.json):
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Tone {
    // #[param(node="N08", range=-100..=100, step=1, i18n="edit.basic.highlights", tier=basic, amount=lerp)]
    #[serde(skip_serializing_if = "is_zero_i16")] pub highlights: i16,
    #[serde(skip_serializing_if = "is_zero_i16")] pub shadows: i16,
    #[serde(skip_serializing_if = "is_zero_i16")] pub whites: i16,
    #[serde(skip_serializing_if = "is_zero_i16")] pub blacks: i16,
    #[serde(skip_serializing_if = "is_zero_i16")] pub contrast: i16,
    // #[param(node="N08", i18n=null, tier=advanced)]
    pub method: ToneMethod,
}
impl Default for Tone { fn default() -> Self { Self { highlights: 0, shadows: 0, whites: 0, blacks: 0, contrast: 0, method: ToneMethod::Auto } } }
fn is_zero_i16(v: &i16) -> bool { *v == 0 }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ToneMethod { #[default] Auto, Llf, Guided }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Wb { pub mode: WbMode, pub temp_k: u16 /* 2000..=50000 */, pub tint: i16 /* -150..=150 */ }
impl Default for Wb { fn default() -> Self { Self { mode: WbMode::AsShot, temp_k: 5500, tint: 0 } } }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WbMode { #[default] AsShot, Auto, Custom, Picker }

/// Điểm curve: [x, y] ∈ [0,1]²; ≤ 16; x tăng nghiêm ngặt (validate).
pub type CurvePoints = Vec<[f32; 2]>;

// … Profile, Exposure, Curve, Presence, Hsl{red..magenta: HslBand{h,s,l}}, Grading{shadows,mids,highlights,global: Wheel{h,s,l}, blending, balance},
// Look{lut_id, amount, skin_protect, skin_protect_scope: SkinProtectScope{Lut(default), ColorStack} (REQ-P02-43), film_sim}, Denoise, Sharpen, Lens, Geometry{crop, rotate, flip_h, perspective}, Effects{grain, vignette, glow, halation},
// Demosaic{method}, RetouchEnvelope{layers: Vec<Value>} — đúng theo contracts/params.schema.json.
pub struct Profile; pub struct Exposure; pub struct Curve; pub struct Presence; pub struct Hsl; pub struct Grading;
pub struct Look; pub struct Denoise; pub struct Sharpen; pub struct Lens; pub struct Geometry; pub struct Effects;
pub struct Demosaic; pub struct RetouchEnvelope; pub struct Ai; pub struct HealEnvelope;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum SourceKind { Raw, Rgb }

impl DevelopParams {
    /// Default theo loại nguồn (REQ-P02-22, Q-P02-09).
    pub fn defaults_for(kind: SourceKind) -> Self { unimplemented!() }
    /// Range, NaN/Inf, curve x tăng, crop x+w ≤ 1, giới hạn mảng. Err chứa path JSON Pointer đầu tiên lỗi.
    pub fn validate(&self) -> Result<(), ParamError> { unimplemented!() }
    /// Sparse JSON so với defaults_for(kind) (REQ-P02-04).
    pub fn to_sparse_json(&self, kind: SourceKind) -> serde_json::Value { unimplemented!() }
    pub fn from_sparse_json(v: &serde_json::Value, kind: SourceKind) -> Result<Self, ParamError> { unimplemented!() }
}

#[derive(Debug, Clone, thiserror::Error)]
pub enum ParamError {
    #[error("unknown path {path}")]                 UnknownPath { path: String },
    #[error("type mismatch at {path}")]             Type { path: String, expected: &'static str },
    #[error("out of range at {path}")]              Range { path: String, min: f64, max: f64 },
    #[error("non-finite at {path}")]                NonFinite { path: String },
    #[error("constraint {rule} at {path}")]         Constraint { path: String, rule: &'static str }, // strictly_increasing, crop_bounds, max_items
}
// ParamError -> IpcError E_INVALID_ARG {path, expected?, min?, max?} (SPEC-F04 error-codes.json).

// ───────────────────────────── Canonical & hash (REQ-P02-05) ─────────────────────────────

/// Canonical JSON: key sắp xếp (BTreeMap), không khoảng trắng, float: lượng tử hóa q = round(v / (step/1000)) rồi in i64;
/// -0.0 → 0; NaN/Inf đã bị validate() chặn. Hash = blake3(canonical bytes).
pub fn canonical_bytes(section: &serde_json::Value, steps: &StepTable) -> Vec<u8> { unimplemented!() }
pub fn params_hash(p: &DevelopParams, sections: &[&str]) -> [u8; 32] { unimplemented!() }
pub struct StepTable; // path -> step, sinh từ schema

// ───────────────────────────── ParamStore & EditSession ─────────────────────────────

/// Kết quả một patch hợp lệ — gửi tới History (P13) và scheduler.
#[derive(Debug, Clone)]
pub struct ParamChange {
    pub rev: u32,                       // paramsVersion sau patch
    pub changed_paths: Vec<String>,     // JSON Pointer lá
    pub before: serde_json::Value,      // sparse, chỉ các path đổi (để P13 sinh RFC 6902 có "old")
    pub after: serde_json::Value,
    pub label: Option<String>,          // label_key do UI gửi, vd. "common.history.tone.shadows"
    pub coalesce_key: Option<String>,
    pub source: ChangeSource,           // SPEC-F04: ui|undo|redo|preset|auto|snapshot|reset
    pub at: std::time::SystemTime,
}
pub use literaw_app_ipc_sketch::ChangeSource; // định nghĩa tại SPEC-F04 ipc_types.rs
mod literaw_app_ipc_sketch { pub enum ChangeSource { Ui, Undo, Redo, Preset, Auto, Snapshot, Reset } }

pub struct ParamStore { /* params: DevelopParams, kind: SourceKind, rev: u32, steps: &'static StepTable */ }
impl ParamStore {
    pub fn new(initial: DevelopParams, kind: SourceKind) -> Self { unimplemented!() }
    pub fn get(&self) -> &DevelopParams { unimplemented!() }
    pub fn rev(&self) -> u32 { unimplemented!() }
    /// RFC 7396 trên sparse JSON; null = xóa (về default). Nguyên tử: lỗi → không đổi gì (REQ-P02-07).
    /// Patch không đổi giá trị nào → Ok(None), không tăng rev.
    pub fn apply_merge_patch(&mut self, patch: &serde_json::Value, label: Option<String>, coalesce: Option<String>, source: ChangeSource)
        -> Result<Option<ParamChange>, ParamError> { unimplemented!() }
    /// Dùng bởi P13 undo/redo/snapshot: đặt toàn bộ params (đã validate) — vẫn sinh ParamChange (source tương ứng).
    pub fn replace_all(&mut self, next: DevelopParams, source: ChangeSource) -> Result<Option<ParamChange>, ParamError> { unimplemented!() }
    pub fn reset(&mut self, scope: ResetScope) -> Result<Option<ParamChange>, ParamError> { unimplemented!() }
}
pub enum ResetScope { All, Section(String /* "tone" */), Path(String /* "/tone/shadows" */) }

/// Actor theo session (tokio task); command IPC gửi message; giữ ParamStore + RawImage Arc + scheduler handle.
pub struct EditSession { /* id, store, source: Arc<RawImage>, scheduler: RenderSchedulerHandle, history_tx: mpsc::Sender<ParamChange> */ }

// ───────────────────────────── IPC (SPEC-F04 quy ước) ─────────────────────────────
// #[tauri::command] #[specta::specta]
// async fn dev_get_params(session_id: String) -> IpcResult<GetParamsResp /* {params: Value(sparse), paramsVersion: u32, sourceKind} */>;
// async fn dev_set_params(session_id: String, patch: serde_json::Value, label: Option<String>, coalesce_key: Option<String>) -> IpcResult<ParamsVersion>;
// async fn dev_reset_params(session_id: String, scope: ResetScopeDto /* 'all'|'section' */, path: Option<String>) -> IpcResult<ParamsVersion>;
// async fn dev_param_catalog(source_kind: SourceKind) -> IpcResult<Vec<ParamMeta>>; // cache phía UI theo apiVersion
