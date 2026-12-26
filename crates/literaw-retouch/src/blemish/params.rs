//! `retouch.layers[]` payloads of `blemish` and `dark_circle` (REQ-R02-22), the
//! session-only IPC proposal (REQ-R02-07), spot ids and the generated JSON schema.
//! `Debug` never prints coordinates (REQ-R02-25).

use crate::skin::params_schema;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::fmt;

const MAX_SPOTS: usize = 1000;

const fn default_amount() -> u8 {
    100
}
const fn default_sensitivity() -> u8 {
    50
}
const fn default_true() -> bool {
    true
}

/// Heuristic class of a candidate (REQ-R02-04, -05).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum BlemishKind {
    Acne,
    DarkSpot,
    Mole,
    Scar,
    FreckleField,
}

impl BlemishKind {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Acne => "acne",
            Self::DarkSpot => "dark_spot",
            Self::Mole => "mole",
            Self::Scar => "scar",
            Self::FreckleField => "freckle_field",
        }
    }
}

/// Detection proposal sent over IPC; kept in session memory only.
#[derive(Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BlemishProposal {
    /// See [`spot_id`].
    pub id: String,
    /// M03 face id, 16 lowercase hex.
    pub face_id: String,
    /// Centre in frame O, normalised.
    pub x: f32,
    /// Centre in frame O, normalised.
    pub y: f32,
    /// Radius in units of `W_f`.
    pub r: f32,
    /// Heuristic class.
    pub kind: BlemishKind,
    /// Confidence 0–1.
    pub score: f32,
    /// Keep unless the user selects it.
    pub keep_default: bool,
    /// Current selection.
    pub selected: bool,
}

impl fmt::Debug for BlemishProposal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BlemishProposal")
            .field("id", &self.id)
            .field("kind", &self.kind)
            .field("selected", &self.selected)
            .finish_non_exhaustive()
    }
}

/// Heal source centre in frame O, normalised.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(extend("additionalProperties" = false))]
pub struct SpotSource {
    /// Horizontal position.
    #[schemars(range(min = 0, max = 1))]
    pub x: f32,
    /// Vertical position.
    #[schemars(range(min = 0, max = 1))]
    pub y: f32,
}

impl fmt::Debug for SpotSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SpotSource(..)")
    }
}

/// A saved spot: applied (`selected`, has `src`) or explicitly deselected by the user.
#[derive(Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(extend(
    "additionalProperties" = false,
    "if" = { "properties": { "selected": { "const": true } } },
    "then" = { "required": ["src"] }
))]
pub struct BlemishSpot {
    /// See [`spot_id`].
    #[schemars(regex(pattern = r"^[0-9a-f]{12}$"))]
    pub id: String,
    /// Centre in frame O, normalised.
    #[schemars(range(min = 0, max = 1))]
    pub x: f32,
    /// Centre in frame O, normalised.
    #[schemars(range(min = 0, max = 1))]
    pub y: f32,
    /// Radius in units of `W_f`.
    #[schemars(range(min = 0.004, max = 0.03))]
    pub r: f32,
    /// Heuristic class.
    pub kind: BlemishKind,
    /// Applied.
    pub selected: bool,
    /// Patch source fixed when applied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "SpotSource")]
    pub src: Option<SpotSource>,
}

impl fmt::Debug for BlemishSpot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BlemishSpot")
            .field("id", &self.id)
            .field("kind", &self.kind)
            .field("selected", &self.selected)
            .finish_non_exhaustive()
    }
}

/// Params of a `blemish` layer, one layer per face.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BlemishLayerParams {
    /// Blend strength.
    #[serde(default = "default_amount")]
    #[schemars(range(max = 100))]
    pub amount: u8,
    /// Detector sensitivity.
    #[serde(default = "default_sensitivity")]
    #[schemars(range(max = 100))]
    pub sensitivity: u8,
    /// Keep moles.
    #[serde(default = "default_true")]
    pub keep_moles: bool,
    /// Keep freckle fields.
    #[serde(default = "default_true")]
    pub keep_freckles: bool,
    /// Applied and explicitly deselected spots.
    #[schemars(length(max = 1000))]
    pub spots: Vec<BlemishSpot>,
}

/// Params of a `dark_circle` layer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DarkCircleParams {
    /// Reduction strength.
    #[schemars(range(max = 100), extend("default" = 30))]
    pub amount: u8,
}

/// Rejection of R02 params.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BlemishParamsError {
    /// A field is outside its range or format.
    #[error("{0} out of range")]
    OutOfRange(&'static str),
    /// An applied spot has no patch source.
    #[error("applied spot without source")]
    MissingSource,
}

fn check(ok: bool, field: &'static str) -> Result<(), BlemishParamsError> {
    ok.then_some(())
        .ok_or(BlemishParamsError::OutOfRange(field))
}

impl BlemishLayerParams {
    /// Checks what deserializing alone does not: ranges, ids and applied sources.
    ///
    /// # Errors
    /// The first bad field, or [`BlemishParamsError::MissingSource`].
    pub fn validate(&self) -> Result<(), BlemishParamsError> {
        let unit = 0.0..=1.0;
        check(self.amount <= 100, "amount")?;
        check(self.sensitivity <= 100, "sensitivity")?;
        check(self.spots.len() <= MAX_SPOTS, "spots")?;
        for s in &self.spots {
            let id_ok = s.id.len() == 12 && s.id.bytes().all(|b| b"0123456789abcdef".contains(&b));
            check(id_ok, "id")?;
            check(unit.contains(&s.x), "x")?;
            check(unit.contains(&s.y), "y")?;
            check((0.004..=0.03).contains(&s.r), "r")?;
            match s.src {
                Some(src) => check(unit.contains(&src.x) && unit.contains(&src.y), "src")?,
                None if s.selected => return Err(BlemishParamsError::MissingSource),
                None => {}
            }
        }
        Ok(())
    }
}

impl DarkCircleParams {
    /// Checks the amount.
    ///
    /// # Errors
    /// [`BlemishParamsError::OutOfRange`].
    pub fn validate(&self) -> Result<(), BlemishParamsError> {
        check(self.amount <= 100, "amount")
    }
}

/// First 12 hex of blake3(faceId ‖ round(x·1e6) ‖ round(y·1e6) ‖ kind), blemish-rules §2.
/// Rounded coordinates are hashed as little-endian `f64`; `face_id` has a fixed length.
#[must_use]
pub fn spot_id(face_id: &str, x: f32, y: f32, kind: BlemishKind) -> String {
    let micro = |v: f32| ((f64::from(v) * 1e6).round() + 0.0).to_le_bytes();
    let mut hash = blake3::Hasher::new();
    hash.update(face_id.as_bytes())
        .update(&micro(x))
        .update(&micro(y))
        .update(kind.as_str().as_bytes());
    hash.finalize().to_hex()[..12].to_owned()
}

fn layer_def<T: JsonSchema>(kind: &str, classes: [&str; 2]) -> Value {
    json!({
        "allOf": [{ "$ref": "#/$defs/envelope" }],
        "required": ["type", "params"],
        "properties": {
            "type": { "const": kind },
            "ai": { "properties": {
                "task": { "const": "face_parts" },
                "classes": { "const": classes }
            } },
            "params": params_schema::<T>()
        }
    })
}

/// `contracts/blemish.schema.json`: the generated params inside the P02/P13 envelopes.
#[must_use]
pub fn blemish_schema_json() -> String {
    let schema = json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$id": "https://literaw.app/schema/retouch/blemish.v1.json",
        "title": "SPEC-R02 retouch layers v1: blemish, dark_circle",
        "description": "Chi tiết lớp theo phong bì P02 và P13. Không lưu danh sách đề xuất thô. Lớp wrinkle (hoãn sau v1) không có schema chi tiết; P13 vẫn đọc và giữ nguyên.",
        "$defs": {
            "envelope": {
                "type": "object",
                "allOf": [
                    { "$ref": "https://literaw.app/schema/params/2.json#/$defs/retouch_layer_envelope" },
                    { "$ref": "https://literaw.app/schema/sidecar/3.json#/$defs/retouch_layer" }
                ],
                "required": ["face_ref", "ai"],
                "properties": {
                    "auto": { "type": "boolean", "default": false },
                    "mask": false
                }
            },
            "blemish": layer_def::<BlemishLayerParams>("blemish", ["face_skin", "protect"]),
            "dark_circle": layer_def::<DarkCircleParams>("dark_circle", ["under_eye_l", "under_eye_r"])
        },
        "oneOf": [{ "$ref": "#/$defs/blemish" }, { "$ref": "#/$defs/dark_circle" }]
    });
    let mut out = serde_json::to_string_pretty(&schema).unwrap_or_default();
    out.push('\n');
    out
}
