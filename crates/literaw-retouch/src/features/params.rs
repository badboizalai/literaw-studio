//! `retouch.layers[]` payloads of `eye_enhance`, `teeth_whiten` and `lip_color`
//! (REQ-R04-09, -12, -19), `FeatureMetrics`, `FeatureUniforms` and the generated JSON schema.

use crate::skin::params_schema;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// `type: "eye_enhance"` — REQ-R04-03..06. Neutral (all zeros) when created manually.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EyeEnhanceParams {
    /// Sclera + iris brightening (`0..=100`).
    #[schemars(range(min = 0, max = 100), extend("default" = 0))]
    pub brighten: u8,
    /// Sclera red-vessel reduction (`0..=100`).
    #[schemars(range(min = 0, max = 100), extend("default" = 0))]
    pub vessel: u8,
    /// Eyelash / iris detail sharpening (`0..=100`).
    #[schemars(range(min = 0, max = 100), extend("default" = 0))]
    pub detail: u8,
}

/// `type: "teeth_whiten"` — REQ-R04-07..08. Neutral (0) when created manually.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TeethWhitenParams {
    /// Teeth whitening strength (`0..=100`).
    #[schemars(range(min = 0, max = 100), extend("default" = 0))]
    pub amount: u8,
}

/// `type: "lip_color"` — REQ-R04-10. Never created by `ret_apply_auto`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LipColorParams {
    /// Saturation adjustment (`-100..=100` → `C × (1 + 0.4·s)`).
    #[schemars(range(min = -100, max = 100), extend("default" = 0))]
    pub saturation: i8,
    /// Hue shift (`-100..=100` → `Δh = 20°·s`).
    #[schemars(range(min = -100, max = 100), extend("default" = 0))]
    pub hue: i8,
    /// Local highlight gloss (`0..=100`).
    #[schemars(range(min = 0, max = 100), extend("default" = 0))]
    pub gloss: u8,
}

/// A decoded R04 layer payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodedFeatureLayer {
    /// `eye_enhance`.
    EyeEnhance(EyeEnhanceParams),
    /// `teeth_whiten`.
    TeethWhiten(TeethWhitenParams),
    /// `lip_color`.
    LipColor(LipColorParams),
}

/// Rejection of an R04 layer payload.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FeatureParamsError {
    /// Not an R04 layer type.
    #[error("unsupported layer type")]
    LayerType,
    /// A parameter is outside its allowed range.
    #[error("{0} out of range")]
    OutOfRange(&'static str),
    /// A required field is missing.
    #[error("missing required field: {0}")]
    Missing(&'static str),
    /// `params` does not match the layer schema (wrong type or unknown field).
    #[error("invalid params payload")]
    InvalidParams,
    /// `face_ref` is malformed or has `bboxNorm: null` for a non-legacy face.
    #[error("invalid face_ref")]
    InvalidFaceRef,
    /// `lip_color` cannot have `auto: true`.
    #[error("lip_color cannot be auto")]
    AutoNotAllowed,
}

impl EyeEnhanceParams {
    /// Validates parameter bounds (`0..=100`).
    ///
    /// # Errors
    /// [`FeatureParamsError::OutOfRange`] for the first field above 100.
    pub fn validate(&self) -> Result<(), FeatureParamsError> {
        for (name, val) in [
            ("brighten", self.brighten),
            ("vessel", self.vessel),
            ("detail", self.detail),
        ] {
            if val > 100 {
                return Err(FeatureParamsError::OutOfRange(name));
            }
        }
        Ok(())
    }
}

impl TeethWhitenParams {
    /// Validates parameter bounds (`0..=100`).
    ///
    /// # Errors
    /// [`FeatureParamsError::OutOfRange`] when `amount > 100`.
    pub fn validate(&self) -> Result<(), FeatureParamsError> {
        if self.amount > 100 {
            return Err(FeatureParamsError::OutOfRange("amount"));
        }
        Ok(())
    }
}

impl LipColorParams {
    /// Validates parameter bounds (`saturation`, `hue` in `-100..=100`; `gloss` in `0..=100`).
    ///
    /// # Errors
    /// [`FeatureParamsError::OutOfRange`] for the first out-of-range field.
    pub fn validate(&self) -> Result<(), FeatureParamsError> {
        if !(-100..=100).contains(&self.saturation) {
            return Err(FeatureParamsError::OutOfRange("saturation"));
        }
        if !(-100..=100).contains(&self.hue) {
            return Err(FeatureParamsError::OutOfRange("hue"));
        }
        if self.gloss > 100 {
            return Err(FeatureParamsError::OutOfRange("gloss"));
        }
        Ok(())
    }
}

/// Hard-cap activation marker reported in [`FeatureMetrics::cap_hits`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum CapHit {
    ScleraLMax,
    ScleraCFloor,
    IrisContrast,
    TeethLMax,
    TeethBFloor,
    Gamut,
}

/// Reason an R04 layer was skipped or flagged with an info notice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum FeatureSkip {
    TeethNotVisible,
    AiLowConfidence,
    FaceProfile,
    FaceTooSmall,
}

/// R04 layer kind on the IPC wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum FeatureLayer {
    EyeEnhance,
    TeethWhiten,
    LipColor,
}

/// Per-face, per-layer info notice returned by `ret_apply_auto` / `ret_layer_upsert`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FeatureNotice {
    /// M03 face id.
    pub face_id: String,
    /// Affected R04 layer kind.
    #[serde(rename = "type")]
    pub layer: FeatureLayer,
    /// Skip / info reason.
    pub reason: FeatureSkip,
}

/// Per-face measurements for R06 G-12 and reporting (`feature-color-math.md` §6).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[allow(missing_docs)]
pub struct FeatureMetrics {
    pub face_id: String,
    pub sclera_l_star: Option<[f32; 2]>,
    pub sclera_dl_star: Option<f32>,
    pub sclera_c_ratio: Option<f32>,
    pub redness_reduction: Option<f32>,
    pub iris_dl_star: Option<f32>,
    pub iris_contrast_ratio: Option<f32>,
    pub teeth_l_star: Option<[f32; 2]>,
    pub teeth_l95: Option<f32>,
    pub teeth_b_star: Option<[f32; 2]>,
    pub yellow_reduction: Option<f32>,
    pub teeth_vs_sclera_dl: Option<f32>,
    pub lip_dh: Option<f32>,
    pub lip_c_ratio: Option<f32>,
    pub cap_hits: Vec<CapHit>,
}

/// Cached per-region statistics for one face (`feature-color-math.md` §2).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
#[allow(missing_docs)]
pub struct RegionStats {
    pub l_med: f32,
    pub a_med: f32,
    pub b_med: f32,
    pub c_med: f32,
    pub sigma_a: f32,
    pub sigma_d: f32,
    pub p97_l: f32,
    pub area_px: f32,
}

/// Cached statistics for one face; independent of slider values (DEC-045).
#[derive(Debug, Clone)]
#[allow(missing_docs)]
pub struct FeatureStats {
    pub face_id: String,
    pub iod_px: f32,
    pub sclera: Option<RegionStats>,
    pub iris: Option<RegionStats>,
    pub teeth: Option<RegionStats>,
    pub lips: Option<RegionStats>,
    /// Candidate iris λ for `brighten` 0..=100 (REQ-R04-04).
    pub iris_lambda_lut: [f32; 101],
    /// Frangi vesselness plane `V` stored as IEEE f16 bits on the eye ROI.
    pub vesselness: Vec<u16>,
}

/// Borrowed mask slices for one ROI or tile.
#[derive(Debug, Clone, Copy)]
#[allow(missing_docs)]
pub struct FeatureMasks<'a> {
    pub sclera: &'a [f32],
    pub iris: &'a [f32],
    pub eye: &'a [f32],
    pub teeth: &'a [f32],
    pub mouth_inner: &'a [f32],
    pub lips: &'a [f32],
}

/// Runtime errors from [`FeatureRetoucher`].
#[derive(Debug, thiserror::Error)]
pub enum FeatureError {
    /// Cooperative cancellation requested.
    #[error("cancelled")]
    Cancelled,
    /// GPU execution failure.
    #[error("gpu: {0}")]
    Gpu(String),
}

/// Core CPU/GPU retoucher interface for SPEC-R04.
pub trait FeatureRetoucher: Send + Sync {
    /// Computes cached per-face region statistics on a downsampled ROI (≤ 512 px).
    ///
    /// # Errors
    /// Returns [`FeatureError`] on cancellation or GPU failure.
    fn prepare(
        &self,
        oklab_roi: &[[f32; 3]],
        w: u32,
        h: u32,
        masks: &FeatureMasks<'_>,
        iod_px: f32,
    ) -> Result<FeatureStats, FeatureError>;

    /// Applies enabled R04 layers on an Oklab ROI or haloed tile.
    /// `opacity` is normalized to `0.0..=1.0` for `[eye, teeth, lip]`.
    /// Returns per-[`CapHit`] pixel counts.
    ///
    /// # Errors
    /// Returns [`FeatureError`] on cancellation or GPU failure.
    #[allow(clippy::too_many_arguments)]
    fn apply(
        &self,
        stats: &FeatureStats,
        tile: &mut [[f32; 3]],
        masks: &FeatureMasks<'_>,
        eye: Option<&EyeEnhanceParams>,
        teeth: Option<&TeethWhitenParams>,
        lip: Option<&LipColorParams>,
        opacity: [f32; 3],
    ) -> Result<Vec<(CapHit, u32)>, FeatureError>;
}

/// GPU uniform buffer layout for `features.wgsl` (64 bytes, 16-byte aligned).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
#[allow(missing_docs)]
pub struct FeatureUniforms {
    pub s_brighten: f32,
    pub s_vessel: f32,
    pub s_detail: f32,
    pub s_teeth: f32,
    pub lip_sat: f32,
    pub lip_hue_rad: f32,
    pub lip_gloss: f32,
    pub iris_lambda: f32,
    pub sclera_c_floor: f32,
    pub teeth_b_floor: f32,
    pub iod_px: f32,
    pub p97_l: f32,
    pub opacity_eye: f32,
    pub opacity_teeth: f32,
    pub opacity_lip: f32,
    pub flags: u32,
}

const _: () = assert!(std::mem::size_of::<FeatureUniforms>() == 64);

fn validate_face_ref(face_ref: &Value) -> Result<(), FeatureParamsError> {
    let Some(obj) = face_ref.as_object() else {
        return Err(FeatureParamsError::InvalidFaceRef);
    };
    let Some(face_id) = obj.get("faceId").and_then(Value::as_str) else {
        return Err(FeatureParamsError::InvalidFaceRef);
    };
    let Some(bbox) = obj.get("bboxNorm") else {
        return Err(FeatureParamsError::InvalidFaceRef);
    };
    if let Some(rest) = face_id.strip_prefix("legacy:") {
        let digits = !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit());
        return if digits && bbox.is_null() {
            Ok(())
        } else {
            Err(FeatureParamsError::InvalidFaceRef)
        };
    }
    let hex_ok = (16..=32).contains(&face_id.len())
        && face_id
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    let Some(arr) = bbox.as_array() else {
        return Err(FeatureParamsError::InvalidFaceRef);
    };
    let bbox_ok = arr.len() == 4
        && arr
            .iter()
            .all(|v| v.as_f64().is_some_and(|n| (0.0..=1.0).contains(&n)));
    if hex_ok && bbox_ok {
        Ok(())
    } else {
        Err(FeatureParamsError::InvalidFaceRef)
    }
}

fn parse_params(kind: &str, params: &Value) -> Result<DecodedFeatureLayer, FeatureParamsError> {
    let Some(obj) = params.as_object() else {
        return Err(FeatureParamsError::InvalidParams);
    };
    // Check integer bounds before typed deserialization so negative u8 values
    // report OutOfRange consistently.
    let checks: &[(&str, i64, i64)] = match kind {
        "eye_enhance" => &[("brighten", 0, 100), ("vessel", 0, 100), ("detail", 0, 100)],
        "teeth_whiten" => &[("amount", 0, 100)],
        "lip_color" => &[
            ("saturation", -100, 100),
            ("hue", -100, 100),
            ("gloss", 0, 100),
        ],
        _ => return Err(FeatureParamsError::LayerType),
    };
    for &(field, min, max) in checks {
        if let Some(v) = obj.get(field)
            && let Some(n) = v.as_i64()
            && !(min..=max).contains(&n)
        {
            return Err(FeatureParamsError::OutOfRange(field));
        }
    }
    let decoded = match kind {
        "eye_enhance" => EyeEnhanceParams::deserialize(params)
            .map(DecodedFeatureLayer::EyeEnhance)
            .map_err(|_| FeatureParamsError::InvalidParams)?,
        "teeth_whiten" => TeethWhitenParams::deserialize(params)
            .map(DecodedFeatureLayer::TeethWhiten)
            .map_err(|_| FeatureParamsError::InvalidParams)?,
        "lip_color" => LipColorParams::deserialize(params)
            .map(DecodedFeatureLayer::LipColor)
            .map_err(|_| FeatureParamsError::InvalidParams)?,
        _ => return Err(FeatureParamsError::LayerType),
    };
    match decoded {
        DecodedFeatureLayer::EyeEnhance(p) => p.validate()?,
        DecodedFeatureLayer::TeethWhiten(p) => p.validate()?,
        DecodedFeatureLayer::LipColor(p) => p.validate()?,
    }
    Ok(decoded)
}

/// Strictly validates one R04 `retouch.layers[]` entry against the v1 contract:
/// requires `type`, `face_ref` (accepting `legacy:<n>` with `bboxNorm: null`, rejecting
/// new hex faces with `bboxNorm: null`), `params` with in-range integer sliders, and
/// forbids `auto: true` on `lip_color`.
///
/// # Errors
/// Returns [`FeatureParamsError`] on any schema or range violation.
pub fn validate_layer(layer: &Value) -> Result<DecodedFeatureLayer, FeatureParamsError> {
    let kind = layer["type"]
        .as_str()
        .ok_or(FeatureParamsError::LayerType)?;
    if !matches!(kind, "eye_enhance" | "teeth_whiten" | "lip_color") {
        return Err(FeatureParamsError::LayerType);
    }
    if kind == "lip_color" && layer.get("auto") == Some(&Value::Bool(true)) {
        return Err(FeatureParamsError::AutoNotAllowed);
    }
    let face_ref = layer
        .get("face_ref")
        .ok_or(FeatureParamsError::Missing("face_ref"))?;
    validate_face_ref(face_ref)?;
    let params = layer
        .get("params")
        .ok_or(FeatureParamsError::Missing("params"))?;
    parse_params(kind, params)
}

/// Reads one stored `retouch.layers[]` entry for rendering without mutating it.
/// `Ok(None)` marks a legacy/unbound layer (missing `face_ref`/`params` or unknown fields)
/// that must be preserved in the sidecar and rendered as identity (REQ-R04-13, plan §5).
///
/// # Errors
/// Returns [`FeatureParamsError::LayerType`] for non-R04 layers,
/// [`FeatureParamsError::AutoNotAllowed`] for auto `lip_color`, or
/// [`FeatureParamsError::OutOfRange`] for out-of-range slider values.
pub fn decode_layer(layer: &Value) -> Result<Option<DecodedFeatureLayer>, FeatureParamsError> {
    let kind = layer["type"]
        .as_str()
        .ok_or(FeatureParamsError::LayerType)?;
    if !matches!(kind, "eye_enhance" | "teeth_whiten" | "lip_color") {
        return Err(FeatureParamsError::LayerType);
    }
    if kind == "lip_color" && layer.get("auto") == Some(&Value::Bool(true)) {
        return Err(FeatureParamsError::AutoNotAllowed);
    }
    let (Some(face_ref), Some(params)) = (layer.get("face_ref"), layer.get("params")) else {
        return Ok(None);
    };
    if validate_face_ref(face_ref).is_err() {
        return Ok(None);
    }
    match parse_params(kind, params) {
        Ok(decoded) => Ok(Some(decoded)),
        Err(FeatureParamsError::InvalidParams) => Ok(None),
        Err(e) => Err(e),
    }
}

fn layer_def<T: JsonSchema>(kind: &str, extra_auto_false: bool) -> Value {
    let mut props = json!({
        "type": { "const": kind },
        "params": params_schema::<T>()
    });
    if extra_auto_false && let Some(map) = props.as_object_mut() {
        map.insert("auto".into(), json!({ "const": false, "default": false }));
    }
    json!({
        "allOf": [{ "$ref": "#/$defs/envelope" }],
        "properties": props
    })
}

/// `contracts/eye_mouth.schema.json`: generated R04 params inside the P02/P13 envelopes.
#[must_use]
pub fn eye_mouth_schema_json() -> String {
    let schema = json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$id": "https://literaw.app/schema/retouch/eye_mouth.v1.json",
        "title": "SPEC-R04 retouch layers: eye_enhance, teeth_whiten, lip_color",
        "description": "Lớp R04 trong retouch.layers của SPEC-P02 (params/2) và sidecar v3 của SPEC-P13. Số nguyên theo DEC-078; face_ref cùng cấp params theo DEC-151.",
        "$defs": {
            "envelope": {
                "type": "object",
                "allOf": [
                    { "$ref": "https://literaw.app/schema/params/2.json#/$defs/retouch_layer_envelope" },
                    { "$ref": "https://literaw.app/schema/sidecar/3.json#/$defs/retouch_layer" }
                ],
                "required": ["id", "type", "face_ref", "params"],
                "properties": {
                    "auto": { "type": "boolean", "default": false, "description": "do ret_apply_auto tạo" },
                    "face_ref": { "$ref": "https://literaw.app/schema/sidecar/3.json#/$defs/face_ref" }
                }
            },
            "eye_enhance": layer_def::<EyeEnhanceParams>("eye_enhance", false),
            "teeth_whiten": layer_def::<TeethWhitenParams>("teeth_whiten", false),
            "lip_color": layer_def::<LipColorParams>("lip_color", true)
        },
        "oneOf": [
            { "$ref": "#/$defs/eye_enhance" },
            { "$ref": "#/$defs/teeth_whiten" },
            { "$ref": "#/$defs/lip_color" }
        ]
    });
    let mut out = serde_json::to_string_pretty(&schema).unwrap_or_default();
    out.push('\n');
    out
}
