//! `retouch.layers[]` payloads of `skin_smooth` and `dnb_manual` (REQ-R01-07, -18, -23):
//! types, validation, legacy-alias reading (plan §5) and the generated JSON schema.

use schemars::{JsonSchema, generate::SchemaSettings};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// Smoothing mode. `Ai` is read-only: v1 has no backend and renders it as `Freqsep`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum SkinMode {
    Highpass,
    Freqsep,
    NeutralGray,
    Ai,
}

/// Dodge & burn scale: σ_R = 0.015 / 0.03 / 0.06 · W_f.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum DnbScale {
    Fine,
    #[default]
    Medium,
    Coarse,
}

fn d_dnb() -> u8 {
    SkinSmoothParams::default().dnb
}
fn d_fs_low() -> u8 {
    SkinSmoothParams::default().fs_low
}
fn d_fs_high() -> u8 {
    SkinSmoothParams::default().fs_high
}
fn d_fs_radius() -> f32 {
    SkinSmoothParams::default().fs_radius
}
fn d_dnb_burn() -> u8 {
    SkinSmoothParams::default().dnb_burn
}
fn d_dnb_contour() -> u8 {
    SkinSmoothParams::default().dnb_contour
}
const fn d_true() -> bool {
    true
}

/// Params of a `skin_smooth` layer; percentages are 0–100. `mode`, `amount` and
/// `texture` are required, the rest default to level 2.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(extend("additionalProperties" = false))]
pub struct SkinSmoothParams {
    /// `ai` is for reading saved layers; IPC only creates the three v1 modes.
    pub mode: SkinMode,
    /// Smoothing strength.
    #[schemars(range(min = 0, max = 100), extend("default" = 35))]
    pub amount: u8,
    /// Kept texture.
    #[schemars(range(min = 0, max = 100), extend("default" = 70))]
    pub texture: u8,
    /// Neutral-gray dodge & burn strength.
    #[serde(default = "d_dnb")]
    #[schemars(range(min = 0, max = 100))]
    pub dnb: u8,
    /// Frequency separation, low band.
    #[serde(default = "d_fs_low")]
    #[schemars(range(min = 0, max = 100))]
    pub fs_low: u8,
    /// Frequency separation, high band.
    #[serde(default = "d_fs_high")]
    #[schemars(range(min = 0, max = 100))]
    pub fs_high: u8,
    /// Step 0.05, checked after deserializing with a float tolerance.
    #[serde(default = "d_fs_radius")]
    #[schemars(range(min = 0.5, max = 2.0))]
    pub fs_radius: f32,
    /// Dodge & burn scale.
    #[serde(default)]
    pub dnb_scale: DnbScale,
    /// Burn weight.
    #[serde(default = "d_dnb_burn")]
    #[schemars(range(min = 0, max = 100))]
    pub dnb_burn: u8,
    /// Contour strength.
    #[serde(default = "d_dnb_contour")]
    #[schemars(range(min = 0, max = 100))]
    pub dnb_contour: u8,
}

/// Manual stroke direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum DnbSign {
    Dodge,
    Burn,
}

/// One manual dodge/burn stroke.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(extend("additionalProperties" = false))]
pub struct DnbStroke {
    /// Dodge or burn.
    pub sign: DnbSign,
    /// Flow in percent.
    #[schemars(range(min = 0.5, max = 10), extend("default" = 2))]
    pub flow_pct: f32,
    /// Radius relative to the long edge of frame O (M01).
    #[schemars(extend("exclusiveMinimum" = 0, "maximum" = 0.25))]
    pub radius: f32,
    /// Edge feather.
    #[schemars(range(min = 0, max = 100), extend("default" = 80))]
    pub feather: u8,
    /// M01 stroke codec, decoded within the limits of stroke-encoding.md.
    #[schemars(regex(pattern = r"^lrs1:[A-Za-z0-9_-]+$"))]
    pub pts: String,
}

/// Params of a `dnb_manual` layer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(extend("additionalProperties" = false))]
pub struct DnbManualParams {
    /// Limit strokes to face skin.
    #[serde(default = "d_true")]
    pub skin_only: bool,
    /// Strokes in paint order.
    #[schemars(length(max = 2000))]
    pub strokes: Vec<DnbStroke>,
}

/// A decoded R01 layer.
#[derive(Debug, Clone, PartialEq)]
pub enum SkinLayer {
    /// `None` = unreadable mode or value: render as identity and keep the stored data.
    SkinSmooth(Option<SkinSmoothParams>),
    /// Manual dodge & burn.
    DnbManual(DnbManualParams),
}

/// Rejection of a layer payload.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SkinParamsError {
    /// Not a `skin_smooth` or `dnb_manual` layer.
    #[error("unsupported layer type")]
    LayerType,
    /// A required field is absent.
    #[error("missing field {0}")]
    Missing(&'static str),
    /// A field is outside its range or step.
    #[error("{0} out of range")]
    OutOfRange(&'static str),
    /// `ai`, `face_ref` or `mask` do not fit a face-skin layer.
    #[error("invalid mask source: {0}")]
    Source(&'static str),
    /// Payload does not match the type.
    #[error("malformed params")]
    Malformed,
}

impl SkinSmoothParams {
    /// Checks ranges and the radius step.
    ///
    /// # Errors
    /// [`SkinParamsError::OutOfRange`] naming the first bad field.
    pub fn validate(&self) -> Result<(), SkinParamsError> {
        for (name, v) in [
            ("amount", self.amount),
            ("texture", self.texture),
            ("dnb", self.dnb),
            ("fs_low", self.fs_low),
            ("fs_high", self.fs_high),
            ("dnb_burn", self.dnb_burn),
            ("dnb_contour", self.dnb_contour),
        ] {
            if v > 100 {
                return Err(SkinParamsError::OutOfRange(name));
            }
        }
        let steps = (self.fs_radius - 0.5) / 0.05;
        if !(0.5..=2.0).contains(&self.fs_radius) || (steps - steps.round()).abs() > 1e-3 {
            return Err(SkinParamsError::OutOfRange("fs_radius"));
        }
        Ok(())
    }
}

impl DnbManualParams {
    /// Checks stroke count, ranges and the `lrs1:` envelope (points are decoded by M01).
    ///
    /// # Errors
    /// [`SkinParamsError::OutOfRange`] naming the first bad field.
    pub fn validate(&self) -> Result<(), SkinParamsError> {
        let bad = |name| Err(SkinParamsError::OutOfRange(name));
        if self.strokes.len() > 2000 {
            return bad("strokes");
        }
        for s in &self.strokes {
            if !(0.5..=10.0).contains(&s.flow_pct) {
                return bad("flow_pct");
            }
            if !(s.radius > 0.0 && s.radius <= 0.25) {
                return bad("radius");
            }
            if s.feather > 100 {
                return bad("feather");
            }
            let pts_ok = s.pts.strip_prefix("lrs1:").is_some_and(|data| {
                !data.is_empty()
                    && data
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            });
            if !pts_ok {
                return bad("pts");
            }
        }
        Ok(())
    }
}

/// Reads one `retouch.layers[]` entry (after the P13 migration) without changing it.
///
/// # Errors
/// Wrong layer type, missing required field, value out of range, or a bad mask source.
pub fn decode_layer(layer: &Value) -> Result<SkinLayer, SkinParamsError> {
    let params = layer["params"]
        .as_object()
        .ok_or(SkinParamsError::Missing("params"))?;
    match layer["type"].as_str() {
        Some("skin_smooth") => {
            check_source(layer, true)?;
            decode_smooth(layer, params).map(SkinLayer::SkinSmooth)
        }
        Some("dnb_manual") => {
            check_source(layer, false)?;
            let p = DnbManualParams::deserialize(&layer["params"])
                .map_err(|_| SkinParamsError::Malformed)?;
            p.validate()?;
            Ok(SkinLayer::DnbManual(p))
        }
        _ => Err(SkinParamsError::LayerType),
    }
}

/// AI face-skin layers need `face_ref`; `ai` and `mask` exclude each other.
fn check_source(layer: &Value, required: bool) -> Result<(), SkinParamsError> {
    let (ai, mask) = (layer.get("ai"), layer.get("mask"));
    match (ai, mask) {
        (Some(_), Some(_)) => Err(SkinParamsError::Source("both ai and mask")),
        (Some(ai), None) => {
            if ai["task"] != "face_parts" || ai["classes"] != json!(["face_skin"]) {
                return Err(SkinParamsError::Source("ai is not face skin"));
            }
            if !layer["face_ref"]["faceId"].is_string() {
                return Err(SkinParamsError::Source("face_ref required"));
            }
            Ok(())
        }
        (None, Some(mask)) if mask["ref"].is_string() => Ok(()),
        (None, None) if !required => Ok(()),
        _ => Err(SkinParamsError::Source("ai or mask.ref required")),
    }
}

/// Canonical names win; legacy layers (`algo`, `smooth`, `tex_keep`) fill the gaps,
/// and whatever they lack adds no effect.
fn decode_smooth(
    layer: &Value,
    params: &Map<String, Value>,
) -> Result<Option<SkinSmoothParams>, SkinParamsError> {
    let mut p = params.clone();
    let algo = layer.get("algo");
    if algo.is_some() || p.contains_key("smooth") || p.contains_key("tex_keep") {
        if !p.contains_key("mode") {
            let mode = match algo.map(Value::as_str) {
                None | Some(Some("light" | "natural")) => "highpass",
                Some(Some("studio")) => "freqsep",
                _ => return Ok(None),
            };
            p.insert("mode".into(), mode.into());
        }
        for (name, alias, neutral) in [("amount", "smooth", 0), ("texture", "tex_keep", 100)] {
            if !p.contains_key(name) {
                let v = p.get(alias).cloned().unwrap_or_else(|| neutral.into());
                p.insert(name.into(), v);
            }
        }
        p.entry("dnb").or_insert_with(|| 0.into());
    }
    for name in ["mode", "amount", "texture"] {
        if !p.contains_key(name) {
            return Err(SkinParamsError::Missing(name));
        }
    }
    let Ok(parsed) = SkinSmoothParams::deserialize(Value::Object(p)) else {
        return Ok(None);
    };
    parsed.validate()?;
    Ok(Some(parsed))
}

pub(crate) fn params_schema<T: JsonSchema>() -> Value {
    let mut settings = SchemaSettings::draft2020_12();
    settings.inline_subschemas = true;
    let mut schema = settings
        .into_generator()
        .into_root_schema_for::<T>()
        .to_value();
    if let Some(o) = schema.as_object_mut() {
        o.remove("$schema");
        o.remove("title");
    }
    schema
}

/// `contracts/skin_smooth.schema.json`: the generated params inside the P02/P13 envelopes.
#[must_use]
pub fn skin_smooth_schema_json() -> String {
    let schema = json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$id": "https://literaw.app/schema/retouch/skin_smooth.v1.json",
        "title": "SPEC-R01 retouch layers: skin_smooth, dnb_manual",
        "description": "Chi tiết từng lớp đã chuẩn hóa theo phong bì P02 và P13. Đăng ký hai schema tham chiếu từ repo khi kiểm thử cục bộ. Dạng legacy được đọc theo plan §5.",
        "$defs": {
            "envelope": {
                "type": "object",
                "allOf": [
                    { "$ref": "https://literaw.app/schema/params/2.json#/$defs/retouch_layer_envelope" },
                    { "$ref": "https://literaw.app/schema/sidecar/3.json#/$defs/retouch_layer" }
                ],
                "properties": {
                    "auto": { "type": "boolean", "default": false },
                    "mask": {
                        "type": "object",
                        "required": ["ref"],
                        "properties": { "ref": { "type": "string", "pattern": "^m[0-9a-z]{1,15}$" } },
                        "additionalProperties": false
                    },
                    "ai": { "properties": {
                        "task": { "const": "face_parts" },
                        "classes": { "const": ["face_skin"] }
                    } }
                },
                "not": { "required": ["mask", "ai"] }
            },
            "skin_smooth": {
                "allOf": [
                    { "$ref": "#/$defs/envelope" },
                    { "anyOf": [{ "required": ["ai"] }, { "required": ["mask"] }] }
                ],
                "required": ["type", "params"],
                "properties": {
                    "type": { "const": "skin_smooth" },
                    "params": params_schema::<SkinSmoothParams>()
                }
            },
            "dnb_manual": {
                "allOf": [{ "$ref": "#/$defs/envelope" }],
                "required": ["type", "params"],
                "properties": {
                    "type": { "const": "dnb_manual" },
                    "params": params_schema::<DnbManualParams>()
                }
            }
        },
        "oneOf": [{ "$ref": "#/$defs/skin_smooth" }, { "$ref": "#/$defs/dnb_manual" }]
    });
    let mut out = serde_json::to_string_pretty(&schema).unwrap_or_default();
    out.push('\n');
    out
}
