//! `retouch.layers[]` payloads of `skin_even`, `skin_redness` and `skin_tone`
//! (REQ-R03-21): types, decoding and the generated JSON schema.

use crate::skin::params_schema;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const fn default_keep_flush() -> u8 {
    40
}

/// Skin tone preset; `keep` is the default and renders as identity.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum TonePreset {
    #[default]
    Keep,
    CoolWhite,
    WarmWhite,
    Cream,
    Honey,
}

/// Skin covered by a tone layer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum ApplyTo {
    #[default]
    AllSkin,
    FaceOnly,
}

/// Params of a `skin_even` layer (REQ-R03-02..04).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SkinEvenParams {
    /// Evening strength.
    #[schemars(range(max = 100))]
    pub amount: u8,
    /// Natural flush kept on the cheeks.
    #[serde(default = "default_keep_flush")]
    #[schemars(range(max = 100))]
    pub keep_flush: u8,
    /// Neck and body matched to the face.
    #[serde(default)]
    #[schemars(range(max = 100))]
    pub body_match: u8,
}

/// Params of a `skin_redness` layer (REQ-R03-05).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SkinRednessParams {
    /// Redness reduction strength.
    #[schemars(range(max = 100))]
    pub amount: u8,
    /// Natural flush kept on the cheeks.
    #[serde(default = "default_keep_flush")]
    #[schemars(range(max = 100))]
    pub keep_flush: u8,
}

/// Params of a `skin_tone` layer (REQ-R03-06..09).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SkinToneParams {
    /// Preset id.
    pub preset: TonePreset,
    /// Requested strength; caps may lower the effective one.
    #[schemars(range(max = 100))]
    pub amount: u8,
    /// Face only, or face, neck and body.
    #[serde(default)]
    pub apply_to: ApplyTo,
}

/// A decoded, renderable R03 layer.
#[derive(Debug, Clone, PartialEq)]
pub enum ToneLayer {
    /// `skin_even`.
    Even(SkinEvenParams),
    /// `skin_redness`.
    Redness(SkinRednessParams),
    /// `skin_tone`.
    Tone(SkinToneParams),
}

/// Rejection of a layer payload.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ToneParamsError {
    /// Not an R03 layer.
    #[error("unsupported layer type")]
    LayerType,
    /// A percentage is above 100.
    #[error("{0} out of range")]
    OutOfRange(&'static str),
}

/// Reads one `retouch.layers[]` entry without changing it. `Ok(None)` is a legacy or
/// unreadable layer (no face binding, missing or unknown params): render it as identity
/// and keep the stored data.
///
/// # Errors
/// Not an R03 layer type, or a percentage above 100.
pub fn decode_layer(layer: &Value) -> Result<Option<ToneLayer>, ToneParamsError> {
    let params = &layer["params"];
    let decoded = match layer["type"].as_str() {
        Some("skin_even") => SkinEvenParams::deserialize(params).map(ToneLayer::Even),
        Some("skin_redness") => SkinRednessParams::deserialize(params).map(ToneLayer::Redness),
        Some("skin_tone") => SkinToneParams::deserialize(params).map(ToneLayer::Tone),
        _ => return Err(ToneParamsError::LayerType),
    };
    let Ok(decoded) = decoded else {
        return Ok(None);
    };
    let percents = match &decoded {
        ToneLayer::Even(p) => [
            ("amount", p.amount),
            ("keep_flush", p.keep_flush),
            ("body_match", p.body_match),
        ],
        ToneLayer::Redness(p) => [("amount", p.amount), ("keep_flush", p.keep_flush), ("", 0)],
        ToneLayer::Tone(p) => [("amount", p.amount), ("", 0), ("", 0)],
    };
    if let Some(&(name, _)) = percents.iter().find(|(_, v)| *v > 100) {
        return Err(ToneParamsError::OutOfRange(name));
    }
    let linked = layer.get("mask").is_none()
        && layer["ai"]["task"] == "face_parts"
        && layer["face_ref"]["faceId"].is_string();
    Ok(linked.then_some(decoded))
}

fn layer_def<T: JsonSchema>(kind: &str) -> Value {
    json!({
        "allOf": [{ "$ref": "#/$defs/envelope" }],
        "properties": {
            "type": { "const": kind },
            "params": params_schema::<T>()
        }
    })
}

/// `contracts/skin_tone.schema.json`: the generated params inside the P02/P13 envelopes.
#[must_use]
pub fn skin_tone_schema_json() -> String {
    let schema = json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$id": "https://literaw.app/schema/retouch/skin_tone.v1.json",
        "title": "SPEC-R03 retouch layers: skin_even, skin_redness, skin_tone",
        "description": "Lớp R03 chuẩn hóa theo phong bì P02/P13. Đăng ký schema tham chiếu từ repo khi kiểm thử cục bộ. Lớp legacy thiếu binding hoặc params được giữ và render identity.",
        "$defs": {
            "envelope": {
                "allOf": [
                    { "$ref": "https://literaw.app/schema/params/2.json#/$defs/retouch_layer_envelope" },
                    { "$ref": "https://literaw.app/schema/sidecar/3.json#/$defs/retouch_layer" }
                ],
                "type": "object",
                "required": ["id", "type", "params", "ai", "face_ref"],
                "properties": {
                    "auto": { "type": "boolean", "default": false },
                    "ai": { "properties": { "task": { "const": "face_parts" } } }
                },
                "not": { "required": ["mask"] }
            },
            "skin_even": layer_def::<SkinEvenParams>("skin_even"),
            "skin_redness": layer_def::<SkinRednessParams>("skin_redness"),
            "skin_tone": layer_def::<SkinToneParams>("skin_tone")
        },
        "oneOf": [
            { "$ref": "#/$defs/skin_even" },
            { "$ref": "#/$defs/skin_redness" },
            { "$ref": "#/$defs/skin_tone" }
        ]
    });
    let mut out = serde_json::to_string_pretty(&schema).unwrap_or_default();
    out.push('\n');
    out
}
