use crate::skin::params_schema;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const SLIDER_MAX: i8 = 100;
const SLIDER_MIN: i8 = -SLIDER_MAX;
const MAX_GRID_SIDE: u16 = 2048;
const MANUAL_CODEC: &str = "f16q64+zstd+base64url";
// Unpadded base64url length for at most 1 MiB of compressed grid data.
const MAX_ENCODED_GRID_LEN: usize = (1024 * 1024 * 4_usize).div_ceil(3);

const fn default_true() -> bool {
    true
}

/// Per-face slider payload with a sibling `face_ref` in the layer envelope.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LiquifyFaceParams {
    #[serde(default)]
    #[schemars(range(min = SLIDER_MIN, max = SLIDER_MAX))]
    pub eye_size: i8,
    #[serde(default)]
    #[schemars(range(min = SLIDER_MIN, max = SLIDER_MAX))]
    pub eye_distance: i8,
    #[serde(default)]
    #[schemars(range(min = SLIDER_MIN, max = SLIDER_MAX))]
    pub face_width: i8,
    #[serde(default)]
    #[schemars(range(min = SLIDER_MIN, max = SLIDER_MAX))]
    pub jaw_vline: i8,
    #[serde(default)]
    #[schemars(range(min = SLIDER_MIN, max = SLIDER_MAX))]
    pub chin: i8,
    #[serde(default)]
    #[schemars(range(min = SLIDER_MIN, max = SLIDER_MAX))]
    pub nose_width: i8,
    #[serde(default)]
    #[schemars(range(min = SLIDER_MIN, max = SLIDER_MAX))]
    pub nose_length: i8,
    #[serde(default)]
    #[schemars(range(min = SLIDER_MIN, max = SLIDER_MAX))]
    pub mouth_size: i8,
    #[serde(default)]
    #[schemars(range(min = 0, max = SLIDER_MAX))]
    pub smile: i8,
    #[serde(default = "default_true")]
    pub protect_lines: bool,
}

impl Default for LiquifyFaceParams {
    fn default() -> Self {
        Self {
            eye_size: 0,
            eye_distance: 0,
            face_width: 0,
            jaw_vline: 0,
            chin: 0,
            nose_width: 0,
            nose_length: 0,
            mouth_size: 0,
            smile: 0,
            protect_lines: true,
        }
    }
}

/// Compressed inverse-displacement grid for the whole image.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LiquifyManualParams {
    #[schemars(range(min = 1, max = MAX_GRID_SIDE))]
    pub grid_w: u16,
    #[schemars(range(min = 1, max = MAX_GRID_SIDE))]
    pub grid_h: u16,
    #[schemars(extend("const" = MANUAL_CODEC))]
    pub codec: String,
    #[schemars(length(max = MAX_ENCODED_GRID_LEN), regex(pattern = "^[A-Za-z0-9_-]*$"))]
    pub data: String,
}

/// Guard that reduced the effective displacement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Limited {
    Fold,
    Identity,
}

/// Per-face measurements consumed by R06.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LiquifyMetrics {
    pub face_id: String, // M03, 16 ký tự hex thường
    pub active: bool,
    pub eye_pct: [f32; 3], // trái, phải, max abs
    pub eye_distance_pct: f32,
    pub face_width_pct: f32,
    pub jaw_pct: f32,
    pub chin_pct: f32,
    pub nose_width_pct: f32,
    pub nose_length_pct: f32,
    pub mouth_pct: f32,
    pub smile_pct: f32,
    pub disp_max_pct: f32, // 100·max ‖q_i − p_i‖ / IOD (DEC-080)
    pub id_drift: f32,
    pub asym_pct: f32,
    pub embed_sim: Option<f32>, // None ở v1 (Q2)
    pub line_bend_max_px: f32,
    pub line_bend_count: u32,
    pub lambda_eff: f32,
    pub limited: Vec<Limited>,
}

/// Số đo đường thẳng nền cấp ảnh (cho liquify tay ngoài mặt; cấp vào R06 `GuardInputs.image_line_bend_count`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ImageLiquifyMetrics {
    pub image_line_bend_max_px: f32,
    pub image_line_bend_count: u32,
}

/// Uniform buffer shared with the GPU warp pass.
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct WarpUniforms {
    pub origin: [f32; 2],
    pub x_hat: [f32; 2],
    pub scale: [f32; 2], // hệ mặt → nút lưới
    pub n: u32,
    /// 0 for bilinear and 1 for Lanczos2.
    pub filter: u32,
    pub manual_scale: [f32; 2],
    /// Padding up to 48 bytes; the field name is fixed by the contract.
    #[allow(clippy::pub_underscore_fields)]
    pub _pad: [f32; 2],
}

const _: () = assert!(std::mem::size_of::<WarpUniforms>() == 48);

/// Validated payload from a liquify layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodedLiquifyLayer {
    Face(LiquifyFaceParams),
    Manual(LiquifyManualParams),
}

/// Rejection of a liquify payload.
#[derive(Debug, thiserror::Error)]
pub enum LiquifyParamsError {
    #[error("unsupported liquify layer type")]
    LayerType,
    #[error("invalid face_ref")]
    InvalidFaceRef,
    #[error("invalid liquify params")]
    InvalidParams,
    #[error("slider value out of range")]
    SliderOutOfRange,
    #[error("manual grid dimensions out of range")]
    GridDimensions,
    #[error("invalid manual grid codec or encoding")]
    GridEncoding,
    #[error("compressed manual grid exceeds 1 MiB")]
    GridTooLarge,
}

impl LiquifyFaceParams {
    /// Checks the signed sliders and the nonnegative smile slider.
    ///
    /// # Errors
    /// Returns an error if any slider exceeds its bounds.
    pub fn validate(&self) -> Result<(), LiquifyParamsError> {
        let signed = [
            self.eye_size,
            self.eye_distance,
            self.face_width,
            self.jaw_vline,
            self.chin,
            self.nose_width,
            self.nose_length,
            self.mouth_size,
        ];
        if signed
            .iter()
            .any(|value| !(SLIDER_MIN..=SLIDER_MAX).contains(value))
            || !(0..=SLIDER_MAX).contains(&self.smile)
        {
            return Err(LiquifyParamsError::SliderOutOfRange);
        }
        Ok(())
    }
}

impl LiquifyManualParams {
    /// Checks the grid dimensions, codec and encoded data.
    ///
    /// # Errors
    /// Returns an error if a field violates the manual grid format or limits.
    pub fn validate(&self) -> Result<(), LiquifyParamsError> {
        if !(1..=MAX_GRID_SIDE).contains(&self.grid_w)
            || !(1..=MAX_GRID_SIDE).contains(&self.grid_h)
        {
            return Err(LiquifyParamsError::GridDimensions);
        }
        if self.data.len() > MAX_ENCODED_GRID_LEN {
            return Err(LiquifyParamsError::GridTooLarge);
        }
        if self.codec != MANUAL_CODEC
            || !self
                .data
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
        {
            return Err(LiquifyParamsError::GridEncoding);
        }
        Ok(())
    }
}

/// Validates an R05 payload in a P02/P13 layer envelope.
///
/// # Errors
/// Rejects unsupported types, invalid params or an invalid face reference.
pub fn validate_layer(layer: &Value) -> Result<DecodedLiquifyLayer, LiquifyParamsError> {
    let params = &layer["params"];
    match layer["type"].as_str() {
        Some("liquify_face") => {
            if !valid_face_ref(&layer["face_ref"]) {
                return Err(LiquifyParamsError::InvalidFaceRef);
            }
            let params = LiquifyFaceParams::deserialize(params)
                .map_err(|_| LiquifyParamsError::InvalidParams)?;
            params.validate()?;
            Ok(DecodedLiquifyLayer::Face(params))
        }
        Some("liquify_manual") => {
            let params = LiquifyManualParams::deserialize(params)
                .map_err(|_| LiquifyParamsError::InvalidParams)?;
            params.validate()?;
            Ok(DecodedLiquifyLayer::Manual(params))
        }
        _ => Err(LiquifyParamsError::LayerType),
    }
}

// Sidecar v3 permits null bounds only for face IDs produced by legacy migration.
fn valid_face_ref(face_ref: &Value) -> bool {
    let (Some(id), Some(bbox)) = (face_ref["faceId"].as_str(), face_ref.get("bboxNorm")) else {
        return false;
    };
    if let Some(index) = id.strip_prefix("legacy:") {
        return !index.is_empty()
            && index.bytes().all(|byte| byte.is_ascii_digit())
            && bbox.is_null();
    }
    (16..=32).contains(&id.len())
        && id
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
        && bbox.as_array().is_some_and(|coords| {
            coords.len() == 4
                && coords
                    .iter()
                    .all(|coord| coord.as_f64().is_some_and(|v| (0.0..=1.0).contains(&v)))
        })
}

/// Generates the liquify layer contract from Rust payloads and the P02/P13 envelope references.
#[must_use]
pub fn liquify_schema_json() -> String {
    let face_ref = "https://literaw.app/schema/sidecar/3.json#/$defs/face_ref";
    let schema = json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$id": "https://literaw.app/schema/retouch/liquify.v1.json",
        "title": "SPEC-R05 retouch layers: liquify_face, liquify_manual",
        "description": "Lớp R05 trong retouch.layers của SPEC-P02 (params/2) và sidecar v3 của SPEC-P13. liquify_face: một lớp/mặt, face_ref cùng cấp params (DEC-151), tham số số nguyên (DEC-078), không landmark/trường. liquify_manual: lưới dịch nén, toàn ảnh. Luôn là lớp cuối của N15 (DEC-074/117). Sinh bằng gen-contracts.",
        "$defs": {
            "envelope": {
                "type": "object",
                "allOf": [
                    { "$ref": "https://literaw.app/schema/params/2.json#/$defs/retouch_layer_envelope" },
                    { "$ref": "https://literaw.app/schema/sidecar/3.json#/$defs/retouch_layer" }
                ],
                "required": ["params"]
            },
            "liquify_face": {
                "allOf": [{ "$ref": "#/$defs/envelope" }],
                "required": ["face_ref"],
                "properties": {
                    "type": { "const": "liquify_face" },
                    "face_ref": { "$ref": face_ref },
                    "params": params_schema::<LiquifyFaceParams>()
                }
            },
            "liquify_manual": {
                "allOf": [{ "$ref": "#/$defs/envelope" }],
                "properties": {
                    "type": { "const": "liquify_manual" },
                    "params": params_schema::<LiquifyManualParams>()
                }
            }
        },
        "oneOf": [
            { "$ref": "#/$defs/liquify_face" },
            { "$ref": "#/$defs/liquify_manual" }
        ]
    });
    format!("{schema:#}\n")
}
