//! SPEC-P02 T-P02-01/-02/-04 — `DevelopParams` (params/2): typed sections, `defaults_for`,
//! `validate`, `schemars` 2020-12 schema generation, sparse JSON, canonical bytes and `params_hash`.
mod canonical;
pub mod heal;
pub mod mask;
mod merge_patch;
mod meta;
mod sparse;
mod store;
mod validate;

use schemars::{JsonSchema, Schema, SchemaGenerator, generate::SchemaSettings, json_schema};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::borrow::Cow;

pub use canonical::{StepTable, canonical_bytes, canonical_bytes_at, params_hash, params_hash_all};
pub use meta::{ParamMeta, param_catalog};
pub use store::{ChangeSource, ParamChange, ParamStore, ResetScope};
pub use validate::{ParamError, validate_curve};

/// Schema revision (REQ-P02-03); distinct from the runtime `paramsVersion`.
pub const PARAMS_SCHEMA_VERSION: u32 = 2;

/// Source kind decides which defaults apply (REQ-P02-22, Q-P02-09).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum SourceKind {
    Raw,
    Rgb,
}

/// Preset Amount interpolation rule (`x-literaw.amount`, REQ-P02-42, CHG-007).
/// Legacy `"none"` deserializes as [`AmountRule::Discrete`] and serializes back as `"discrete"`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema, specta::Type,
)]
#[serde(rename_all = "snake_case")]
pub enum AmountRule {
    Lerp,
    LerpMired,
    LerpPoints,
    LerpPolar,
    Scale,
    #[serde(alias = "none")]
    Discrete,
}

macro_rules! str_enum {
    ($(#[$m:meta])* $name:ident { $($(#[$vm:meta])* $v:ident),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
        #[serde(rename_all = "snake_case")]
        #[schemars(inline)]
        $(#[$m])*
        pub enum $name { $($(#[$vm])* $v),+ }
    };
}

str_enum!(WbMode {
    AsShot,
    Auto,
    Custom,
    Picker
});
str_enum!(HlReconstruct { Off, Clip, Opposed });
str_enum!(ToneMethod { Auto, Llf, Guided });
str_enum!(SkinProtectScope { Lut, ColorStack });
str_enum!(DenoiseMode { Classic, Ai });
str_enum!(
    #[derive(Default)]
    GlowMode {
        #[default]
        Bloom,
        Orton,
    }
);
str_enum!(DemosaicMethod {
    Auto,
    Rcd,
    Hq,
    Markesteijn1,
    Markesteijn3
});
str_enum!(Capability { Auto, Full, Lite });
str_enum!(Aspect {
    Free,
    Original,
    #[serde(rename = "1:1")]
    R1x1,
    #[serde(rename = "4:5")]
    R4x5,
    #[serde(rename = "5:4")]
    R5x4,
    #[serde(rename = "3:2")]
    R3x2,
    #[serde(rename = "2:3")]
    R2x3,
    #[serde(rename = "4:3")]
    R4x3,
    #[serde(rename = "3:4")]
    R3x4,
    #[serde(rename = "16:9")]
    R16x9,
    #[serde(rename = "9:16")]
    R9x16,
    Custom,
});

/// Curve points `[x, y]` in `[0,1]^2`; at most 16, x strictly increasing (checked by `validate`).
pub type CurvePoints = Vec<[f32; 2]>;

/// Phantom schema definition emitted under `$defs/curve_points`.
struct CurvePointsDef;
impl JsonSchema for CurvePointsDef {
    fn schema_name() -> Cow<'static, str> {
        Cow::Borrowed("curve_points")
    }
    fn json_schema(_gen: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "array",
            "maxItems": 16,
            "default": [],
            "items": {
                "type": "array",
                "prefixItems": [
                    { "type": "number", "minimum": 0, "maximum": 1 },
                    { "type": "number", "minimum": 0, "maximum": 1 }
                ],
                "items": false,
                "minItems": 2
            },
            "description": "Điểm điều khiển [x,y]; rỗng = identity; nếu khác rỗng: ≥ 2 điểm, x tăng nghiêm ngặt (kiểm trong validate(), P06 PCHIP)."
        })
    }
}

/// Phantom schema definition emitted under `$defs/mask_envelope`.
struct MaskEnvelopeDef;
impl JsonSchema for MaskEnvelopeDef {
    fn schema_name() -> Cow<'static, str> {
        Cow::Borrowed("mask_envelope")
    }
    fn json_schema(_gen: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "object",
            "required": ["id", "type"],
            "properties": {
                "id": { "type": "string", "pattern": "^m[0-9a-z]{1,15}$" },
                "type": { "enum": ["brush", "linear", "radial", "luminance", "color", "ai"] },
                "name": { "type": "string", "maxLength": 64 },
                "invert": { "type": "boolean", "default": false },
                "opacity": { "type": "integer", "minimum": 0, "maximum": 100, "default": 100 },
                "adjust": { "type": "object" }
            },
            "additionalProperties": true,
            "description": "Phong bì tối thiểu; SPEC-M01 thay bằng oneOf theo type."
        })
    }
}

/// Phantom schema definition emitted under `$defs/retouch_layer_envelope`.
struct RetouchLayerEnvelopeDef;
impl JsonSchema for RetouchLayerEnvelopeDef {
    fn schema_name() -> Cow<'static, str> {
        Cow::Borrowed("retouch_layer_envelope")
    }
    fn json_schema(_gen: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "object",
            "required": ["id", "type"],
            "properties": {
                "id": { "type": "string", "pattern": "^r[0-9a-z]{1,15}$" },
                "type": { "type": "string", "pattern": "^[a-z_]{2,32}$" },
                "enabled": { "type": "boolean", "default": true },
                "opacity": { "type": "integer", "minimum": 0, "maximum": 100, "default": 100 }
            },
            "additionalProperties": true,
            "description": "Phong bì tối thiểu; SPEC-R0x thay bằng oneOf theo type."
        })
    }
}

fn splits_schema(_gen: &mut SchemaGenerator) -> Schema {
    json_schema!({
        "type": "array",
        "prefixItems": [
            { "type": "number", "minimum": 0.05, "maximum": 0.45 },
            { "type": "number", "minimum": 0.3, "maximum": 0.7 },
            { "type": "number", "minimum": 0.55, "maximum": 0.95 }
        ],
        "items": false,
        "minItems": 3,
        "default": [0.25, 0.5, 0.75]
    })
}

fn rotate_schema(_gen: &mut SchemaGenerator) -> Schema {
    json_schema!({
        "enum": [0, 90, 180, 270],
        "default": 0
    })
}

fn heal_ops_schema(_gen: &mut SchemaGenerator) -> Schema {
    json_schema!({
        "type": "array",
        "maxItems": 1000,
        "default": [],
        "items": {
            "type": "object",
            "additionalProperties": true
        }
    })
}

/// Declares an inlined section struct (`#[serde(default, deny_unknown_fields)]`, `#[schemars(inline)]`).
macro_rules! section {
    ($(#[$m:meta])* $name:ident { $($(#[$fm:meta])* $f:ident : $t:ty = $d:expr),* $(,)? }) => {
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
        #[serde(default, deny_unknown_fields)]
        #[schemars(inline)]
        $(#[$m])*
        pub struct $name { $($(#[$fm])* pub $f: $t),* }
        impl Default for $name { fn default() -> Self { Self { $($f: $d),* } } }
    };
}

/// Declares a reusable `$defs` section struct (referenced via `$ref` from multiple fields).
macro_rules! def_section {
    ($(#[$m:meta])* $name:ident { $($(#[$fm:meta])* $f:ident : $t:ty = $d:expr),* $(,)? }) => {
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
        #[serde(default, deny_unknown_fields)]
        $(#[$m])*
        pub struct $name { $($(#[$fm])* pub $f: $t),* }
        impl Default for $name { fn default() -> Self { Self { $($f: $d),* } } }
    };
}

section!(
    /// Cân bằng trắng (P05)
    #[schemars(extend("x-literaw" = {"node": "N05"}))]
    Wb {
        /// as_shot: dùng WB máy; custom/picker: dùng temp_k/tint
        #[schemars(extend("x-literaw" = {"node": "N05", "neutral": "as_shot", "i18n": null, "tier": "basic", "amount": "discrete", "default_rgb": "as_shot"}))]
        mode: WbMode = WbMode::AsShot,
        /// Chỉ có hiệu lực khi mode ∈ {custom, picker}; default là giá trị hiển thị, as-shot tính từ metadata
        #[schemars(range(min = 2000, max = 50000), extend("x-literaw" = {"node": "N05", "neutral": 5500, "step": 50, "unit": "K", "i18n": "edit.basic.temperature", "tier": "oneclick", "amount": "lerp_mired"}))]
        temp_k: u16 = 5500,
        #[schemars(range(min = -150, max = 150), extend("x-literaw" = {"node": "N05", "neutral": 0, "step": 1, "unit": "", "i18n": "edit.basic.tint", "tier": "basic", "amount": "lerp"}))]
        tint: i16 = 0
    }
);

section!(
    /// Camera profile → working space (P04)
    #[schemars(extend("x-literaw" = {"node": "N06"}))]
    Profile {
        #[schemars(regex(pattern = r"^(camera_matrix|vn_neutral|camera_[a-z0-9_]+|dcp:[0-9a-f]{16,64})$"), extend("x-literaw" = {"node": "N06", "neutral": "vn_neutral", "i18n": "edit.profile.camera", "tier": "basic", "amount": "discrete"}))]
        id: String = "vn_neutral".into(),
        #[schemars(range(min = 0, max = 200), extend("x-literaw" = {"node": "N06", "neutral": 100, "step": 1, "unit": "%", "i18n": null, "tier": "advanced", "amount": "lerp"}))]
        intensity: i16 = 100
    }
);

section!(
    /// Phơi sáng + phục hồi vùng cháy (P05)
    #[schemars(extend("x-literaw" = {"node": "N07"}))]
    Exposure {
        #[schemars(range(min = -5.0, max = 5.0), extend("x-literaw" = {"node": "N07", "neutral": 0, "step": 0.01, "unit": "EV", "i18n": "edit.basic.exposure", "tier": "oneclick", "amount": "lerp"}))]
        ev: f32 = 0.0,
        #[schemars(extend("x-literaw" = {"node": "N04", "neutral": "opposed", "i18n": null, "tier": "advanced", "amount": "discrete", "default_rgb": "off"}))]
        hl_reconstruct: HlReconstruct = HlReconstruct::Opposed
    }
);

section!(
    /// Tone vùng (P05)
    #[schemars(extend("x-literaw" = {"node": "N08"}))]
    Tone {
        #[schemars(range(min = -100, max = 100), extend("x-literaw" = {"node": "N08", "neutral": 0, "step": 1, "unit": "", "i18n": "edit.basic.highlights", "tier": "basic", "amount": "lerp"}))]
        highlights: i16 = 0,
        #[schemars(range(min = -100, max = 100), extend("x-literaw" = {"node": "N08", "neutral": 0, "step": 1, "unit": "", "i18n": "edit.basic.shadows", "tier": "basic", "amount": "lerp"}))]
        shadows: i16 = 0,
        #[schemars(range(min = -100, max = 100), extend("x-literaw" = {"node": "N08", "neutral": 0, "step": 1, "unit": "", "i18n": "edit.basic.whites", "tier": "basic", "amount": "lerp"}))]
        whites: i16 = 0,
        #[schemars(range(min = -100, max = 100), extend("x-literaw" = {"node": "N08", "neutral": 0, "step": 1, "unit": "", "i18n": "edit.basic.blacks", "tier": "basic", "amount": "lerp"}))]
        blacks: i16 = 0,
        #[schemars(range(min = -100, max = 100), extend("x-literaw" = {"node": "N08", "neutral": 0, "step": 1, "unit": "", "i18n": "edit.basic.contrast", "tier": "oneclick", "amount": "lerp"}))]
        contrast: i16 = 0,
        #[schemars(extend("x-literaw" = {"node": "N08", "neutral": "auto", "i18n": null, "tier": "advanced", "amount": "discrete"}))]
        method: ToneMethod = ToneMethod::Auto
    }
);

section!(
    #[derive(specta::Type)] // curve_sample IPC argument (REQ-P06-12)
    #[schemars(extend("x-literaw" = {"node": "N09"}))]
    Parametric {
        #[schemars(range(min = -100, max = 100), extend("x-literaw" = {"node": "N09", "neutral": 0, "step": 1, "unit": "", "i18n": "edit.curve.param_highlights", "tier": "advanced", "amount": "lerp"}))]
        highlights: i16 = 0,
        #[schemars(range(min = -100, max = 100), extend("x-literaw" = {"node": "N09", "neutral": 0, "step": 1, "unit": "", "i18n": "edit.curve.param_lights", "tier": "advanced", "amount": "lerp"}))]
        lights: i16 = 0,
        #[schemars(range(min = -100, max = 100), extend("x-literaw" = {"node": "N09", "neutral": 0, "step": 1, "unit": "", "i18n": "edit.curve.param_darks", "tier": "advanced", "amount": "lerp"}))]
        darks: i16 = 0,
        #[schemars(range(min = -100, max = 100), extend("x-literaw" = {"node": "N09", "neutral": 0, "step": 1, "unit": "", "i18n": "edit.curve.param_shadows", "tier": "advanced", "amount": "lerp"}))]
        shadows: i16 = 0,
        #[schemars(schema_with = "splits_schema", extend("x-literaw" = {"node": "N09", "neutral": [0.25, 0.5, 0.75], "i18n": "edit.curve.param_splits", "tier": "advanced", "amount": "discrete", "constraint": "strictly_increasing"}))]
        splits: [f32; 3] = [0.25, 0.5, 0.75]
    }
);

section!(
    /// Tone curve (P06). Mảng rỗng = identity.
    #[derive(specta::Type)] // curve_sample IPC argument (REQ-P06-12)
    #[schemars(extend("x-literaw" = {"node": "N09"}))]
    Curve {
        #[schemars(with = "CurvePointsDef", extend("x-literaw" = {"node": "N09", "i18n": "edit.curve.point", "tier": "advanced", "amount": "lerp_points"}))]
        rgb: CurvePoints = vec![],
        #[schemars(with = "CurvePointsDef", extend("x-literaw" = {"node": "N09", "i18n": "edit.curve.channel", "tier": "advanced", "amount": "lerp_points"}))]
        r: CurvePoints = vec![],
        #[schemars(with = "CurvePointsDef", extend("x-literaw" = {"node": "N09", "i18n": "edit.curve.channel", "tier": "advanced", "amount": "lerp_points"}))]
        g: CurvePoints = vec![],
        #[schemars(with = "CurvePointsDef", extend("x-literaw" = {"node": "N09", "i18n": "edit.curve.channel", "tier": "advanced", "amount": "lerp_points"}))]
        b: CurvePoints = vec![],
        parametric: Parametric = Parametric::default(),
        #[schemars(range(min = 0, max = 100), extend("x-literaw" = {"node": "N09", "neutral": 0, "step": 1, "unit": "", "i18n": "edit.curve.lift_blacks", "tier": "basic", "amount": "lerp"}))]
        lift_blacks: i16 = 0
    }
);

section!(
    /// Presence (P05)
    #[schemars(extend("x-literaw" = {"node": "N10"}))]
    Presence {
        #[schemars(range(min = -100, max = 100), extend("x-literaw" = {"node": "N10", "neutral": 0, "step": 1, "unit": "", "i18n": "edit.basic.texture", "tier": "basic", "amount": "lerp"}))]
        texture: i16 = 0,
        #[schemars(range(min = -100, max = 100), extend("x-literaw" = {"node": "N10", "neutral": 0, "step": 1, "unit": "", "i18n": "edit.basic.clarity", "tier": "basic", "amount": "lerp"}))]
        clarity: i16 = 0,
        #[schemars(range(min = -100, max = 100), extend("x-literaw" = {"node": "N10", "neutral": 0, "step": 1, "unit": "", "i18n": "edit.basic.dehaze", "tier": "basic", "amount": "lerp"}))]
        dehaze: i16 = 0,
        /// Giảm 50% texture/clarity trên mask da
        #[schemars(extend("x-literaw" = {"node": "N10", "neutral": true, "i18n": null, "tier": "advanced", "amount": "discrete"}))]
        skin_protect: bool = true
    }
);

def_section!(
    #[schemars(rename = "hsl_band")]
    HslBand {
        #[schemars(range(min = -100, max = 100), extend("x-literaw" = {"node": "N11", "neutral": 0, "step": 1, "unit": "", "i18n": "edit.hsl.hue", "tier": "advanced", "amount": "lerp"}))]
        h: i16 = 0,
        #[schemars(range(min = -100, max = 100), extend("x-literaw" = {"node": "N11", "neutral": 0, "step": 1, "unit": "", "i18n": "edit.hsl.saturation", "tier": "advanced", "amount": "lerp"}))]
        s: i16 = 0,
        #[schemars(range(min = -100, max = 100), extend("x-literaw" = {"node": "N11", "neutral": 0, "step": 1, "unit": "", "i18n": "edit.hsl.luminance", "tier": "advanced", "amount": "lerp"}))]
        l: i16 = 0
    }
);

section!(
    /// HSL 8 dải (P07)
    #[schemars(extend("x-literaw" = {"node": "N11"}))]
    Hsl {
        #[schemars(extend("x-literaw" = {"node": "N11", "i18n": "edit.hsl.red"}))]
        red: HslBand = HslBand::default(),
        #[schemars(extend("x-literaw" = {"node": "N11", "i18n": "edit.hsl.orange"}))]
        orange: HslBand = HslBand::default(),
        #[schemars(extend("x-literaw" = {"node": "N11", "i18n": "edit.hsl.yellow"}))]
        yellow: HslBand = HslBand::default(),
        #[schemars(extend("x-literaw" = {"node": "N11", "i18n": "edit.hsl.green"}))]
        green: HslBand = HslBand::default(),
        #[schemars(extend("x-literaw" = {"node": "N11", "i18n": "edit.hsl.aqua"}))]
        aqua: HslBand = HslBand::default(),
        #[schemars(extend("x-literaw" = {"node": "N11", "i18n": "edit.hsl.blue"}))]
        blue: HslBand = HslBand::default(),
        #[schemars(extend("x-literaw" = {"node": "N11", "i18n": "edit.hsl.purple"}))]
        purple: HslBand = HslBand::default(),
        #[schemars(extend("x-literaw" = {"node": "N11", "i18n": "edit.hsl.magenta"}))]
        magenta: HslBand = HslBand::default()
    }
);

def_section!(
    #[schemars(rename = "grading_wheel")]
    Wheel {
        #[schemars(range(min = 0, max = 360), extend("x-literaw" = {"node": "N12", "neutral": 0, "step": 1, "unit": "°", "i18n": null, "tier": "advanced", "amount": "lerp_polar"}))]
        h: i16 = 0,
        #[schemars(range(min = 0, max = 100), extend("x-literaw" = {"node": "N12", "neutral": 0, "step": 1, "unit": "", "i18n": null, "tier": "advanced", "amount": "lerp_polar"}))]
        s: i16 = 0,
        #[schemars(range(min = -100, max = 100), extend("x-literaw" = {"node": "N12", "neutral": 0, "step": 1, "unit": "", "i18n": null, "tier": "advanced", "amount": "lerp"}))]
        l: i16 = 0
    }
);

section!(
    /// Color grading 3-way (P07)
    #[schemars(extend("x-literaw" = {"node": "N12"}))]
    Grading {
        #[schemars(extend("x-literaw" = {"node": "N12", "i18n": "edit.grading.shadows"}))]
        shadows: Wheel = Wheel::default(),
        #[schemars(extend("x-literaw" = {"node": "N12", "i18n": "edit.grading.midtones"}))]
        mids: Wheel = Wheel::default(),
        #[schemars(extend("x-literaw" = {"node": "N12", "i18n": "edit.grading.highlights"}))]
        highlights: Wheel = Wheel::default(),
        #[schemars(extend("x-literaw" = {"node": "N12", "i18n": "edit.grading.global"}))]
        global: Wheel = Wheel::default(),
        #[schemars(range(min = 0, max = 100), extend("x-literaw" = {"node": "N12", "neutral": 50, "step": 1, "unit": "", "i18n": "edit.grading.blending", "tier": "advanced", "amount": "lerp"}))]
        blending: i16 = 50,
        #[schemars(range(min = -100, max = 100), extend("x-literaw" = {"node": "N12", "neutral": 0, "step": 1, "unit": "", "i18n": "edit.grading.balance", "tier": "advanced", "amount": "lerp"}))]
        balance: i16 = 0
    }
);

section!(
    /// Look/LUT/film sim (P08). Grain/halation thuộc effects (Q-P02-11).
    #[schemars(extend("x-literaw" = {"node": "N13"}))]
    Look {
        #[schemars(regex(pattern = r"^[a-z0-9_]{1,64}(@[0-9]+\.[0-9]+\.[0-9]+)?$"), extend("x-literaw" = {"node": "N13", "neutral": null, "i18n": "edit.profile.lut", "tier": "basic", "amount": "discrete"}))]
        lut_id: Option<String> = None,
        #[schemars(range(min = 0, max = 200), extend("x-literaw" = {"node": "N13", "neutral": 0, "step": 1, "unit": "%", "i18n": "edit.profile.lut_amount", "tier": "basic", "amount": "scale"}))]
        amount: i16 = 100,
        #[schemars(range(min = 0, max = 100), extend("x-literaw" = {"node": "N13", "neutral": 0, "step": 1, "unit": "%", "i18n": "edit.hsl.skin_protect", "tier": "basic", "amount": "lerp"}))]
        skin_protect: i16 = 0,
        #[schemars(regex(pattern = r"^[a-z0-9_]{1,64}$"), extend("x-literaw" = {"node": "N13", "neutral": null, "i18n": null, "tier": "basic", "amount": "discrete"}))]
        film_sim: Option<String> = None,
        /// Phạm vi skin_protect: lut = chỉ giảm look/LUT tại N13 (REQ-P08-10); color_stack = trộn về đầu vào N11 (REQ-P08-30). Chỉ preset đặt; chỉnh tay không tự đổi.
        #[schemars(extend("x-literaw" = {"node": "N13", "neutral": "lut", "i18n": null, "tier": "advanced", "amount": "discrete"}))]
        skin_protect_scope: SkinProtectScope = SkinProtectScope::Lut
    }
);

section!(
    /// Khử nhiễu (P09; AI: M0x)
    #[schemars(extend("x-literaw" = {"node": "N04N"}))]
    Denoise {
        #[schemars(range(min = 0, max = 100), extend("x-literaw" = {"node": "N04N", "neutral": 0, "step": 1, "unit": "", "i18n": "edit.detail.denoise_luma", "tier": "basic", "amount": "lerp"}))]
        luma: i16 = 0,
        #[schemars(range(min = 0, max = 100), extend("x-literaw" = {"node": "N04N", "neutral": 50, "step": 1, "unit": "", "i18n": null, "tier": "advanced", "amount": "lerp"}))]
        luma_detail: i16 = 50,
        #[schemars(range(min = 0, max = 100), extend("x-literaw" = {"node": "N04N", "neutral": 0, "step": 1, "unit": "", "i18n": "edit.detail.denoise_color", "tier": "basic", "amount": "lerp", "default_rgb": 0}))]
        chroma: i16 = 25,
        #[schemars(extend("x-literaw" = {"node": "N04N", "neutral": "classic", "i18n": "edit.detail.ai_denoise", "tier": "basic", "amount": "discrete"}))]
        mode: DenoiseMode = DenoiseMode::Classic,
        #[schemars(range(min = 0, max = 100), extend("x-literaw" = {"node": "N04N", "neutral": 50, "step": 1, "unit": "", "i18n": null, "tier": "advanced", "amount": "lerp"}))]
        ai_strength: i16 = 50
    }
);

section!(
    /// Creative sharpening (P09; node tạm — Q-P02-04)
    #[schemars(extend("x-literaw" = {"node": "N10D"}))]
    Sharpen {
        #[schemars(range(min = 0, max = 150), extend("x-literaw" = {"node": "N10D", "neutral": 0, "step": 1, "unit": "", "i18n": "edit.detail.sharp_amount", "tier": "basic", "amount": "lerp", "default_rgb": 0}))]
        amount: i16 = 40,
        #[schemars(range(min = 0.5, max = 3.0), extend("x-literaw" = {"node": "N10D", "neutral": 1.0, "step": 0.1, "unit": "px", "i18n": "edit.detail.sharp_radius", "tier": "advanced", "amount": "lerp"}))]
        radius: f32 = 1.0,
        #[schemars(range(min = 0, max = 100), extend("x-literaw" = {"node": "N10D", "neutral": 25, "step": 1, "unit": "", "i18n": "edit.detail.sharp_detail", "tier": "advanced", "amount": "lerp"}))]
        detail: i16 = 25,
        #[schemars(range(min = 0, max = 100), extend("x-literaw" = {"node": "N10D", "neutral": 0, "step": 1, "unit": "", "i18n": "edit.detail.sharp_masking", "tier": "advanced", "amount": "lerp"}))]
        mask: i16 = 0
    }
);

section!(
    /// Hiệu chỉnh ống kính lensfun (P10)
    #[schemars(extend("x-literaw" = {"node": "N02"}))]
    Lens {
        #[schemars(extend("x-literaw" = {"node": "N02", "neutral": true, "i18n": "edit.optics.lens_profile", "tier": "basic", "amount": "discrete"}))]
        enable: bool = true,
        #[schemars(regex(pattern = r"^(auto|none|lf:[A-Za-z0-9 ._()+/-]{1,128})$"), extend("x-literaw" = {"node": "N02", "neutral": "auto", "i18n": "edit.optics.lens_profile", "tier": "advanced", "amount": "discrete"}))]
        profile_id: String = "auto".into(),
        #[schemars(range(min = 0, max = 200), extend("x-literaw" = {"node": "N17", "neutral": 100, "step": 1, "unit": "%", "i18n": "edit.optics.distortion", "tier": "advanced", "amount": "lerp"}))]
        distortion: i16 = 100,
        #[schemars(range(min = 0, max = 200), extend("x-literaw" = {"node": "N02", "neutral": 100, "step": 1, "unit": "%", "i18n": "edit.optics.vignette_fix", "tier": "advanced", "amount": "lerp"}))]
        vignette: i16 = 100,
        #[schemars(extend("x-literaw" = {"node": "N17", "neutral": true, "i18n": "edit.optics.chromatic", "tier": "basic", "amount": "discrete"}))]
        ca: bool = true
    }
);

section!(
    /// Tọa độ chuẩn hóa 0..1 theo ảnh sau lens, trước crop (06 §1.2). Ràng buộc x+w ≤ 1, y+h ≤ 1 kiểm ở validate().
    #[schemars(extend("x-literaw" = {"node": "N17"}))]
    Crop {
        #[schemars(range(min = 0.0, max = 1.0), extend("x-literaw" = {"node": "N17", "neutral": 0, "step": 0.0001, "unit": "", "i18n": null, "tier": "basic", "amount": "discrete"}))]
        x: f32 = 0.0,
        #[schemars(range(min = 0.0, max = 1.0), extend("x-literaw" = {"node": "N17", "neutral": 0, "step": 0.0001, "unit": "", "i18n": null, "tier": "basic", "amount": "discrete"}))]
        y: f32 = 0.0,
        #[schemars(range(min = 0.001, max = 1.0), extend("x-literaw" = {"node": "N17", "neutral": 1, "step": 0.0001, "unit": "", "i18n": null, "tier": "basic", "amount": "discrete"}))]
        w: f32 = 1.0,
        #[schemars(range(min = 0.001, max = 1.0), extend("x-literaw" = {"node": "N17", "neutral": 1, "step": 0.0001, "unit": "", "i18n": null, "tier": "basic", "amount": "discrete"}))]
        h: f32 = 1.0,
        #[schemars(range(min = -45.0, max = 45.0), extend("x-literaw" = {"node": "N17", "neutral": 0, "step": 0.01, "unit": "°", "i18n": "edit.crop.straighten", "tier": "basic", "amount": "discrete"}))]
        angle: f32 = 0.0,
        #[schemars(extend("x-literaw" = {"node": "N17", "neutral": "original", "i18n": "edit.crop.aspect", "tier": "basic", "amount": "discrete"}))]
        aspect: Aspect = Aspect::Original
    }
);

section!(
    #[schemars(extend("x-literaw" = {"node": "N17"}))]
    Perspective {
        #[schemars(range(min = -100, max = 100), extend("x-literaw" = {"node": "N17", "neutral": 0, "step": 1, "unit": "", "i18n": null, "tier": "advanced", "amount": "discrete"}))]
        v: i16 = 0,
        #[schemars(range(min = -100, max = 100), extend("x-literaw" = {"node": "N17", "neutral": 0, "step": 1, "unit": "", "i18n": null, "tier": "advanced", "amount": "discrete"}))]
        h: i16 = 0,
        #[schemars(range(min = -10.0, max = 10.0), extend("x-literaw" = {"node": "N17", "neutral": 0, "step": 0.1, "unit": "°", "i18n": null, "tier": "advanced", "amount": "discrete"}))]
        rotate: f32 = 0.0,
        #[schemars(range(min = 50, max = 150), extend("x-literaw" = {"node": "N17", "neutral": 100, "step": 1, "unit": "%", "i18n": null, "tier": "advanced", "amount": "discrete"}))]
        scale: i16 = 100
    }
);

section!(
    /// Hình học (P10). Không scale theo Amount của preset.
    #[schemars(extend("x-literaw" = {"node": "N17"}))]
    Geometry {
        crop: Crop = Crop::default(),
        #[schemars(schema_with = "rotate_schema", extend("x-literaw" = {"node": "N17", "neutral": 0, "i18n": "edit.crop.rotate_flip", "tier": "basic", "amount": "discrete"}))]
        rotate: u16 = 0,
        #[schemars(extend("x-literaw" = {"node": "N17", "neutral": false, "i18n": "edit.crop.rotate_flip", "tier": "basic", "amount": "discrete"}))]
        flip_h: bool = false,
        perspective: Perspective = Perspective::default()
    }
);

section!(
    #[schemars(extend("x-literaw" = {"node": "N16"}))]
    Grain {
        #[schemars(range(min = 0, max = 100), extend("x-literaw" = {"node": "N16", "neutral": 0, "step": 1, "unit": "", "i18n": "effects.grain.amount", "tier": "basic", "amount": "lerp"}))]
        amount: i16 = 0,
        #[schemars(range(min = 0, max = 100), extend("x-literaw" = {"node": "N16", "neutral": 25, "step": 1, "unit": "", "i18n": "effects.grain.size", "tier": "advanced", "amount": "lerp"}))]
        size: i16 = 25,
        #[schemars(range(min = 0, max = 100), extend("x-literaw" = {"node": "N16", "neutral": 50, "step": 1, "unit": "", "i18n": "effects.grain.roughness", "tier": "advanced", "amount": "lerp"}))]
        roughness: i16 = 50,
        #[schemars(range(min = 0, max = 4_294_967_295_u32), extend("x-literaw" = {"node": "N16", "neutral": 0, "step": 1, "unit": "", "i18n": null, "tier": "advanced", "amount": "discrete"}))]
        seed: u32 = 0
    }
);

section!(
    #[schemars(extend("x-literaw" = {"node": "N16"}))]
    EffVignette {
        #[schemars(range(min = -100, max = 100), extend("x-literaw" = {"node": "N16", "neutral": 0, "step": 1, "unit": "", "i18n": "effects.vignette.amount", "tier": "basic", "amount": "lerp"}))]
        amount: i16 = 0,
        #[schemars(range(min = 0, max = 100), extend("x-literaw" = {"node": "N16", "neutral": 50, "step": 1, "unit": "", "i18n": "effects.vignette.midpoint", "tier": "advanced", "amount": "lerp"}))]
        midpoint: i16 = 50,
        #[schemars(range(min = 0, max = 100), extend("x-literaw" = {"node": "N16", "neutral": 50, "step": 1, "unit": "", "i18n": "effects.vignette.feather", "tier": "advanced", "amount": "lerp"}))]
        feather: i16 = 50,
        #[schemars(range(min = -100, max = 100), extend("x-literaw" = {"node": "N16", "neutral": 0, "step": 1, "unit": "", "i18n": "effects.vignette.roundness", "tier": "advanced", "amount": "lerp"}))]
        roundness: i16 = 0,
        #[schemars(range(min = 0, max = 100), extend("x-literaw" = {"node": "N16", "neutral": 0, "step": 1, "unit": "", "i18n": "effects.vignette.highlights", "tier": "advanced", "amount": "lerp"}))]
        highlights: i16 = 0
    }
);

section!(
    #[schemars(extend("x-literaw" = {"node": "N16"}))]
    Glow {
        #[schemars(range(min = 0, max = 100), extend("x-literaw" = {"node": "N16", "neutral": 0, "step": 1, "unit": "", "i18n": "effects.glow.main", "tier": "basic", "amount": "lerp"}))]
        amount: i16 = 0,
        #[schemars(range(min = 0, max = 100), extend("x-literaw" = {"node": "N16", "neutral": 30, "step": 1, "unit": "", "i18n": "effects.glow.radius", "tier": "advanced", "amount": "lerp"}))]
        radius: i16 = 30,
        #[schemars(range(min = 0, max = 100), extend("x-literaw" = {"node": "N16", "neutral": 70, "step": 1, "unit": "", "i18n": "effects.glow.threshold", "tier": "advanced", "amount": "lerp"}))]
        threshold: i16 = 70,
        #[schemars(extend("x-literaw" = {"node": "N16", "neutral": "bloom", "i18n": "effects.glow.mode", "tier": "advanced", "amount": "discrete"}))]
        mode: GlowMode = GlowMode::default()
    }
);

section!(
    #[schemars(extend("x-literaw" = {"node": "N16"}))]
    Halation {
        #[schemars(range(min = 0, max = 100), extend("x-literaw" = {"node": "N16", "neutral": 0, "step": 1, "unit": "", "i18n": "effects.halation.main", "tier": "basic", "amount": "lerp"}))]
        amount: i16 = 0,
        #[schemars(range(min = 0, max = 100), extend("x-literaw" = {"node": "N16", "neutral": 40, "step": 1, "unit": "", "i18n": "effects.halation.radius", "tier": "advanced", "amount": "lerp"}))]
        radius: i16 = 40
    }
);

section!(
    /// Hiệu ứng (L0x)
    #[schemars(extend("x-literaw" = {"node": "N16"}))]
    Effects {
        grain: Grain = Grain::default(),
        vignette: EffVignette = EffVignette::default(),
        glow: Glow = Glow::default(),
        halation: Halation = Halation::default()
    }
);

section!(
    /// Chỉ áp cho RAW (REQ-P02-22)
    #[schemars(extend("x-literaw" = {"node": "N04"}))]
    Demosaic {
        /// auto: RCD/Markesteijn-1 khi interactive, HQ (Menon 2007)/Markesteijn-3 khi settled zoom ≥100% & export (P03)
        #[schemars(extend("x-literaw" = {"node": "N04", "neutral": "auto", "i18n": null, "tier": "advanced", "amount": "discrete"}))]
        method: DemosaicMethod = DemosaicMethod::Auto
    }
);

section!(
    #[schemars(extend("x-literaw" = {"node": "N15", "note": "Chi tiết thuộc SPEC-R01..R06; patch qua ret_* commands"}))]
    RetouchEnvelope {
        #[schemars(with = "Vec<RetouchLayerEnvelopeDef>", length(max = 64))]
        layers: Vec<Value> = vec![]
    }
);

section!(
    #[schemars(extend("x-literaw" = {"node": "A02"}))]
    AiFace {
        #[schemars(extend("x-literaw" = {"node": "A02", "neutral": false, "i18n": null, "tier": "advanced", "amount": "discrete"}))]
        group_mode: bool = false,
        #[schemars(range(min = 1, max = 32), extend("x-literaw" = {"node": "A02", "neutral": 16, "step": 1, "i18n": null, "tier": "advanced", "amount": "discrete"}))]
        max_landmark_faces: i16 = 16
    }
);

section!(
    #[schemars(extend("x-literaw" = {"node": "A03"}))]
    AiParsing {
        #[schemars(range(min = 1, max = 16), extend("x-literaw" = {"node": "A03", "neutral": 8, "step": 1, "i18n": null, "tier": "advanced", "amount": "discrete"}))]
        max_parse_faces: i16 = 8,
        #[schemars(extend("x-literaw" = {"node": "A03", "neutral": "auto", "i18n": null, "tier": "advanced", "amount": "discrete"}))]
        capability: Capability = Capability::Auto
    }
);

section!(
    /// Phân tích AI (SPEC-M03/M04) — nút phụ A02/A03, ngoài chuỗi pixel; không dirty khi kéo slider develop (REQ-P02-25).
    #[schemars(extend("x-literaw" = {"node": "A02", "note": "ai.face → A02, ai.parsing → A03"}))]
    Ai {
        face: AiFace = AiFace::default(),
        parsing: AiParsing = AiParsing::default()
    }
);

section!(
    #[schemars(extend("x-literaw" = {"node": "N04R", "per_item_cache": true, "note": "Chi tiết schema op thuộc SPEC-M06 (heal.schema.json); patch qua heal_* commands (không qua dev_set_params); tối đa 1000 op/ảnh. Sidecar v3 (P13) $ref phong bì này và lưu ở gốc tài liệu, không trong params (DEC-160)"}))]
    HealEnvelope {
        #[schemars(schema_with = "heal_ops_schema")]
        ops: Vec<Value> = vec![]
    }
);

/// Mô hình tham số Develop (params/2) — sinh từ Rust (`literaw-core::params`) qua `schemars` Draft 2020-12.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
#[schemars(extend("x-literaw-schema-version" = 2))]
pub struct DevelopParams {
    pub wb: Wb,
    pub profile: Profile,
    pub exposure: Exposure,
    pub tone: Tone,
    pub curve: Curve,
    pub presence: Presence,
    pub hsl: Hsl,
    #[schemars(range(min = -100, max = 100), extend("x-literaw" = {"node": "N11", "neutral": 0, "step": 1, "unit": "", "i18n": "edit.basic.vibrance", "tier": "oneclick", "amount": "lerp"}))]
    pub vibrance: i16,
    #[schemars(range(min = -100, max = 100), extend("x-literaw" = {"node": "N11", "neutral": 0, "step": 1, "unit": "", "i18n": "edit.basic.saturation", "tier": "basic", "amount": "lerp"}))]
    pub saturation: i16,
    pub grading: Grading,
    pub look: Look,
    pub denoise: Denoise,
    pub sharpen: Sharpen,
    pub lens: Lens,
    pub geometry: Geometry,
    pub effects: Effects,
    pub demosaic: Demosaic,
    pub ai: Ai,
    #[schemars(with = "Vec<MaskEnvelopeDef>", length(max = 32), extend("x-literaw" = {"node": "N14", "per_item_cache": true, "note": "Chi tiết schema mask thuộc SPEC-M01; patch qua mask_* commands (không qua dev_set_params)"}))]
    pub masks: Vec<Value>,
    pub retouch: RetouchEnvelope,
    pub heal: HealEnvelope,
}

impl DevelopParams {
    /// Defaults per source kind (REQ-P02-22, Q-P02-09). RGB differs only in the
    /// `x-literaw.default_rgb` leaves: `exposure.hl_reconstruct`, `denoise.chroma`, `sharpen.amount`.
    #[must_use]
    pub fn defaults_for(kind: SourceKind) -> Self {
        let mut p = Self::default();
        if kind == SourceKind::Rgb {
            p.exposure.hl_reconstruct = HlReconstruct::Off; // REQ-P02-22: RGB không có giai đoạn H
            p.denoise.chroma = 0;
            p.sharpen.amount = 0;
        }
        p
    }
}

/// Strips Rust-specific integer/float `format` annotations (`int16`, `uint16`, `float`)
/// and replaces bloated struct-level defaults with `{}` so the generated schema stays clean
/// and sparse-friendly.
fn post_process_schema(v: &mut Value) {
    if let Some(obj) = v.as_object_mut() {
        if let Some(fmt) = obj.get("format").and_then(Value::as_str)
            && matches!(fmt, "int16" | "uint16" | "float")
        {
            obj.remove("format");
        }
        if obj.get("type") == Some(&json!("object"))
            && obj.get("default").is_some_and(Value::is_object)
        {
            obj.insert("default".into(), json!({}));
        }
        for val in obj.values_mut() {
            post_process_schema(val);
        }
    } else if let Some(arr) = v.as_array_mut() {
        for item in arr {
            post_process_schema(item);
        }
    }
}

/// Generates the JSON Schema Draft 2020-12 for [`DevelopParams`] with `x-literaw` metadata.
#[must_use]
pub fn params_schema() -> Value {
    let generator = SchemaSettings::draft2020_12().into_generator();
    let schema = generator.into_root_schema_for::<DevelopParams>();
    let mut val = serde_json::to_value(&schema).unwrap_or_else(|_| json!({}));
    if let Some(obj) = val.as_object_mut() {
        obj.insert(
            "$id".into(),
            json!(format!(
                "https://literaw.app/schema/params/{PARAMS_SCHEMA_VERSION}.json"
            )),
        );
        obj.insert(
            "title".into(),
            json!(format!("DevelopParams v{PARAMS_SCHEMA_VERSION} (SPEC-P02)")),
        );
    }
    post_process_schema(&mut val);
    val
}

/// Pretty-printed, deterministic JSON representation of [`params_schema`] with trailing newline.
#[must_use]
pub fn params_schema_json() -> String {
    let mut out = serde_json::to_string_pretty(&params_schema()).unwrap_or_default();
    out.push('\n');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolve_ref<'a>(root: &'a Value, node: &'a Value) -> &'a Value {
        if let Some(r) = node.get("$ref").and_then(Value::as_str)
            && let Some(ptr) = r.strip_prefix('#')
            && let Some(target) = root.pointer(ptr)
        {
            return target;
        }
        node
    }

    fn is_valid_node_id(id: &str) -> bool {
        let b = id.as_bytes();
        if b.len() < 3 || b.len() > 4 {
            return false;
        }
        match b[0] {
            b'N' => {
                b[1].is_ascii_digit()
                    && b[2].is_ascii_digit()
                    && (b.len() == 3 || matches!(b[3], b'D' | b'N' | b'R'))
            }
            b'A' => b.len() == 3 && b[1].is_ascii_digit() && b[2].is_ascii_digit(),
            _ => false,
        }
    }

    fn check_leaves(root: &Value, node: &Value, path: &str, count: &mut usize) {
        // Envelopes whose inner items are defined in sibling specs (M01, R0x, M06).
        if matches!(path, "/masks" | "/retouch" | "/heal") {
            let x = node
                .get("x-literaw")
                .unwrap_or_else(|| panic!("missing x-literaw on envelope {path}"));
            let n = x["node"].as_str().expect("envelope node");
            assert!(is_valid_node_id(n), "invalid node id {n} at {path}");
            return;
        }

        let target = resolve_ref(root, node);
        if let Some(props) = target.get("properties").and_then(Value::as_object) {
            for (k, v) in props {
                check_leaves(root, v, &format!("{path}/{k}"), count);
            }
            return;
        }

        // Leaf parameter: check default, bounds/enum/type, and x-literaw metadata.
        *count += 1;
        let has_default = node.get("default").is_some() || target.get("default").is_some();
        assert!(has_default, "leaf {path} missing default");

        let is_curve_ref = node
            .get("$ref")
            .and_then(Value::as_str)
            .is_some_and(|r| r.ends_with("/curve_points"));
        let is_enum = target.get("enum").is_some();
        let is_bool = target.get("type") == Some(&json!("boolean"));
        let is_string_pat = target.get("pattern").is_some()
            && (target.get("type") == Some(&json!("string"))
                || target
                    .get("type")
                    .and_then(Value::as_array)
                    .is_some_and(|a| a.contains(&json!("string"))));
        let has_range = target.get("minimum").is_some() && target.get("maximum").is_some();
        let is_array = target.get("type") == Some(&json!("array"));
        assert!(
            is_enum || is_bool || is_string_pat || has_range || is_array,
            "leaf {path} must have minimum+maximum, enum, boolean, pattern string, or array"
        );

        let x = node
            .get("x-literaw")
            .or_else(|| target.get("x-literaw"))
            .unwrap_or_else(|| panic!("leaf {path} missing x-literaw"));
        let node_id = x["node"]
            .as_str()
            .unwrap_or_else(|| panic!("leaf {path} missing x-literaw.node"));
        assert!(
            is_valid_node_id(node_id),
            "invalid node id {node_id} at {path}"
        );
        if !is_curve_ref {
            assert!(
                x.get("neutral").is_some(),
                "leaf {path} missing x-literaw.neutral"
            );
        }
        assert!(
            x.get("i18n").is_some(),
            "leaf {path} missing x-literaw.i18n (may be null)"
        );
        let tier = x["tier"]
            .as_str()
            .unwrap_or_else(|| panic!("leaf {path} missing x-literaw.tier"));
        assert!(
            matches!(tier, "oneclick" | "basic" | "advanced"),
            "invalid tier {tier} at {path}"
        );
        let amount = x["amount"]
            .as_str()
            .unwrap_or_else(|| panic!("leaf {path} missing x-literaw.amount"));
        assert!(
            matches!(
                amount,
                "lerp" | "lerp_mired" | "lerp_points" | "lerp_polar" | "scale" | "discrete"
            ),
            "invalid amount {amount} at {path}"
        );
    }

    // TC-UNIT-PARAM-001: generated params.schema.json is valid Draft 2020-12, has full x-literaw
    // metadata on every leaf, validates DevelopParams instances, and matches the committed contract.
    #[test]
    fn params_schema_is_valid_2020_12_and_matches_contract() {
        let schema = params_schema();
        assert_eq!(
            schema["$schema"],
            json!("https://json-schema.org/draft/2020-12/schema")
        );
        assert_eq!(
            schema["$id"],
            json!(format!(
                "https://literaw.app/schema/params/{PARAMS_SCHEMA_VERSION}.json"
            ))
        );
        assert_eq!(
            schema["x-literaw-schema-version"],
            json!(PARAMS_SCHEMA_VERSION)
        );
        assert_eq!(schema["additionalProperties"], json!(false));

        // Meta-schema validation (Draft 2020-12)
        jsonschema::draft202012::meta::validate(&schema).expect("valid Draft 2020-12 schema");

        // Compile validator & test valid/invalid payloads
        let validator = jsonschema::draft202012::new(&schema).expect("compile schema");
        let raw_full = serde_json::to_value(DevelopParams::defaults_for(SourceKind::Raw))
            .expect("serialize raw");
        let rgb_full = serde_json::to_value(DevelopParams::defaults_for(SourceKind::Rgb))
            .expect("serialize rgb");
        assert!(validator.is_valid(&json!({})), "empty sparse must be valid");
        assert!(
            validator.is_valid(&raw_full),
            "full RAW defaults must be valid"
        );
        assert!(
            validator.is_valid(&rgb_full),
            "full RGB defaults must be valid"
        );
        assert!(
            !validator.is_valid(&json!({"unknown_section": {}})),
            "unknown field must fail"
        );
        assert!(
            !validator.is_valid(&json!({"tone": {"shadows": 250}})),
            "out of range must fail"
        );

        // Verify every leaf has required schema & x-literaw fields
        let mut leaf_count = 0;
        check_leaves(&schema, &schema, "", &mut leaf_count);
        assert!(leaf_count >= 90, "expected >=90 leaves, got {leaf_count}");

        // Spot-check key requirements (REQ-P02-22, REQ-P02-42, CHG-003/-005/-006/-007)
        let hl = &schema["properties"]["exposure"]["properties"]["hl_reconstruct"];
        assert_eq!(hl["default"], json!("opposed"));
        assert_eq!(hl["x-literaw"]["node"], json!("N04"));
        assert_eq!(hl["x-literaw"]["default_rgb"], json!("off"));
        assert_eq!(
            schema["properties"]["wb"]["properties"]["temp_k"]["x-literaw"]["amount"],
            json!("lerp_mired")
        );
        assert_eq!(
            schema["properties"]["denoise"]["properties"]["chroma"]["x-literaw"]["default_rgb"],
            json!(0)
        );
        assert_eq!(
            schema["properties"]["sharpen"]["properties"]["amount"]["x-literaw"]["default_rgb"],
            json!(0)
        );
        assert_eq!(
            schema["properties"]["lens"]["properties"]["distortion"]["x-literaw"]["node"],
            json!("N17")
        );
        assert_eq!(
            schema["properties"]["lens"]["properties"]["ca"]["x-literaw"]["node"],
            json!("N17")
        );

        // Snapshot diff against committed contract
        let generated = params_schema_json();
        let committed = include_str!(
            "../../../../specs/features/SPEC-P02-processing-graph-params/contracts/params.schema.json"
        );
        assert_eq!(
            generated, committed,
            "contracts/params.schema.json is out of date; run gen-contracts"
        );
    }

    // TC-UNIT-PARAM-007: AmountRule supports all 6 variants, deserializes legacy `"none"` as
    // `Discrete` and serializes back as `"discrete"`, and generated schema uses only valid rules
    // (never `"none"`), including `lerp_mired` for `/wb/temp_k` and `lerp_polar` for grading wheel h/s.
    #[test]
    fn amount_rule_variants_and_legacy_none_alias() {
        #[derive(Deserialize)]
        struct LegacyXLiteraw {
            amount: AmountRule,
        }

        let cases = [
            (AmountRule::Lerp, "lerp"),
            (AmountRule::LerpMired, "lerp_mired"),
            (AmountRule::LerpPoints, "lerp_points"),
            (AmountRule::LerpPolar, "lerp_polar"),
            (AmountRule::Scale, "scale"),
            (AmountRule::Discrete, "discrete"),
        ];
        for (rule, wire) in cases {
            assert_eq!(serde_json::to_value(rule).expect("serialize"), json!(wire));
            let parsed: AmountRule = serde_json::from_value(json!(wire)).expect("deserialize");
            assert_eq!(parsed, rule);
        }

        // Legacy schema `"none"` reads as Discrete and writes out as `"discrete"` (REQ-P02-42, AC-P02-24).
        let from_legacy: AmountRule =
            serde_json::from_value(json!("none")).expect("legacy none alias");
        assert_eq!(from_legacy, AmountRule::Discrete);
        assert_eq!(
            serde_json::to_value(from_legacy).expect("reserialize"),
            json!("discrete")
        );

        let legacy_meta: LegacyXLiteraw =
            serde_json::from_value(json!({"amount": "none"})).expect("legacy x-literaw");
        assert_eq!(legacy_meta.amount, AmountRule::Discrete);

        assert!(
            serde_json::from_value::<AmountRule>(json!("invalid")).is_err(),
            "unknown amount rule must fail deserialization"
        );

        // Generated schema never emits `"none"` and every leaf's `x-literaw.amount` parses as AmountRule.
        let schema = params_schema();
        let schema_str = params_schema_json();
        assert!(
            !schema_str.contains(r#""amount": "none""#),
            "generated schema must emit discrete, never none"
        );

        let wheel = &schema["$defs"]["grading_wheel"]["properties"];
        assert_eq!(
            serde_json::from_value::<AmountRule>(wheel["h"]["x-literaw"]["amount"].clone())
                .expect("wheel.h amount"),
            AmountRule::LerpPolar
        );
        assert_eq!(
            serde_json::from_value::<AmountRule>(wheel["s"]["x-literaw"]["amount"].clone())
                .expect("wheel.s amount"),
            AmountRule::LerpPolar
        );
        assert_eq!(
            serde_json::from_value::<AmountRule>(wheel["l"]["x-literaw"]["amount"].clone())
                .expect("wheel.l amount"),
            AmountRule::Lerp
        );
        assert_eq!(
            serde_json::from_value::<AmountRule>(
                schema["properties"]["wb"]["properties"]["temp_k"]["x-literaw"]["amount"].clone()
            )
            .expect("wb.temp_k amount"),
            AmountRule::LerpMired
        );
    }

    // TC-UNIT-PARAM-008: `look.skin_protect_scope` defaults to `lut` (including when omitted),
    // rejects values outside `{lut, color_stack}` with `ParamError` (E_INVALID_ARG) and schema failure,
    // and changes the N13 (`look`) cache key hash when toggled (REQ-P02-43, AC-P02-24).
    #[test]
    fn look_skin_protect_scope_default_validate_and_n13_cache_key() {
        for kind in [SourceKind::Raw, SourceKind::Rgb] {
            let def = DevelopParams::defaults_for(kind);
            assert_eq!(def.look.skin_protect_scope, SkinProtectScope::Lut);
            assert_eq!(def.validate(), Ok(()));

            // Missing field defaults to `lut`
            let from_empty = DevelopParams::from_sparse_json(&json!({}), kind).expect("empty");
            assert_eq!(from_empty.look.skin_protect_scope, SkinProtectScope::Lut);

            let from_partial =
                DevelopParams::from_sparse_json(&json!({"look": {"skin_protect": 60}}), kind)
                    .expect("partial look");
            assert_eq!(from_partial.look.skin_protect_scope, SkinProtectScope::Lut);

            // Explicit `color_stack` round-trips through sparse JSON
            let from_stack = DevelopParams::from_sparse_json(
                &json!({"look": {"skin_protect_scope": "color_stack"}}),
                kind,
            )
            .expect("color_stack");
            assert_eq!(
                from_stack.look.skin_protect_scope,
                SkinProtectScope::ColorStack
            );
            assert_eq!(
                from_stack.to_sparse_json(kind),
                json!({"look": {"skin_protect_scope": "color_stack"}})
            );
        }

        // Invalid values outside `{lut, color_stack}` are rejected -> E_INVALID_ARG
        for bad in [
            json!("all"),
            json!("none"),
            json!(""),
            json!(1),
            json!(null),
        ] {
            let err = DevelopParams::from_sparse_json(
                &json!({"look": {"skin_protect_scope": bad}}),
                SourceKind::Raw,
            )
            .expect_err("invalid skin_protect_scope must fail");
            assert!(
                matches!(err, ParamError::Type { ref path, .. } if path == "/look/skin_protect_scope"),
                "expected ParamError::Type at /look/skin_protect_scope, got {err:?}"
            );
        }

        // Schema metadata & validation for look.skin_protect_scope
        let schema = params_schema();
        let scope_schema = &schema["properties"]["look"]["properties"]["skin_protect_scope"];
        assert_eq!(scope_schema["default"], json!("lut"));
        assert_eq!(scope_schema["enum"], json!(["lut", "color_stack"]));
        assert_eq!(scope_schema["x-literaw"]["node"], json!("N13"));
        assert_eq!(scope_schema["x-literaw"]["neutral"], json!("lut"));
        assert_eq!(scope_schema["x-literaw"]["amount"], json!("discrete"));

        let validator = jsonschema::draft202012::new(&schema).expect("compile schema");
        assert!(validator.is_valid(&json!({"look": {"skin_protect_scope": "lut"}})));
        assert!(validator.is_valid(&json!({"look": {"skin_protect_scope": "color_stack"}})));
        assert!(!validator.is_valid(&json!({"look": {"skin_protect_scope": "invalid"}})));

        // Cache key N13 (`sections = ["look"]`) must change when `skin_protect_scope` changes
        let mut p_lut = DevelopParams::default();
        let mut p_stack = DevelopParams::default();
        p_lut.look.skin_protect = 60;
        p_stack.look.skin_protect = 60;
        p_lut.look.skin_protect_scope = SkinProtectScope::Lut;
        p_stack.look.skin_protect_scope = SkinProtectScope::ColorStack;
        assert_ne!(
            params_hash(&p_lut, &["look"]),
            params_hash(&p_stack, &["look"]),
            "N13 look hash must include skin_protect_scope"
        );
        assert_ne!(
            params_hash(&p_lut, &["look.skin_protect_scope"]),
            params_hash(&p_stack, &["look.skin_protect_scope"])
        );
    }

    // TC-UNIT-PARAM-001 (T-P02-19: REQ-P02-03, REQ-P02-31 — PARAMS_SCHEMA_VERSION=2, section `ai`, envelope `heal`)
    #[test]
    fn ai_section_heal_envelope_and_schema_v2_contract() {
        assert_eq!(PARAMS_SCHEMA_VERSION, 2);

        let schema = params_schema();
        assert_eq!(
            schema["$id"],
            json!("https://literaw.app/schema/params/2.json")
        );
        assert_eq!(schema["x-literaw-schema-version"], json!(2));

        // Schema metadata for `ai.face` (A02), `ai.parsing` (A03), and `heal` (N04R).
        let ai_face = &schema["properties"]["ai"]["properties"]["face"]["properties"];
        assert_eq!(ai_face["group_mode"]["default"], json!(false));
        assert_eq!(ai_face["group_mode"]["x-literaw"]["node"], json!("A02"));
        assert_eq!(ai_face["max_landmark_faces"]["default"], json!(16));
        assert_eq!(ai_face["max_landmark_faces"]["minimum"], json!(1));
        assert_eq!(ai_face["max_landmark_faces"]["maximum"], json!(32));
        assert_eq!(
            ai_face["max_landmark_faces"]["x-literaw"]["node"],
            json!("A02")
        );

        let ai_parsing = &schema["properties"]["ai"]["properties"]["parsing"]["properties"];
        assert_eq!(ai_parsing["max_parse_faces"]["default"], json!(8));
        assert_eq!(ai_parsing["max_parse_faces"]["minimum"], json!(1));
        assert_eq!(ai_parsing["max_parse_faces"]["maximum"], json!(16));
        assert_eq!(
            ai_parsing["max_parse_faces"]["x-literaw"]["node"],
            json!("A03")
        );
        assert_eq!(ai_parsing["capability"]["default"], json!("auto"));
        assert_eq!(
            ai_parsing["capability"]["enum"],
            json!(["auto", "full", "lite"])
        );
        assert_eq!(ai_parsing["capability"]["x-literaw"]["node"], json!("A03"));

        let heal = &schema["properties"]["heal"];
        assert_eq!(heal["x-literaw"]["node"], json!("N04R"));
        assert_eq!(heal["x-literaw"]["per_item_cache"], json!(true));
        assert_eq!(heal["properties"]["ops"]["maxItems"], json!(1000));

        let validator = jsonschema::draft202012::new(&schema).expect("compile schema");
        assert!(validator.is_valid(&json!({
            "ai": {
                "face": { "group_mode": true, "max_landmark_faces": 32 },
                "parsing": { "max_parse_faces": 16, "capability": "lite" }
            },
            "heal": { "ops": [{ "kind": "spot" }] }
        })));
        for invalid in [
            json!({"ai": {"face": {"max_landmark_faces": 0}}}),
            json!({"ai": {"face": {"max_landmark_faces": 33}}}),
            json!({"ai": {"parsing": {"max_parse_faces": 0}}}),
            json!({"ai": {"parsing": {"max_parse_faces": 17}}}),
            json!({"ai": {"parsing": {"capability": "ultra"}}}),
        ] {
            assert!(
                !validator.is_valid(&invalid),
                "invalid ai payload must fail schema validation: {invalid}"
            );
        }
    }

    // TC-UNIT-PARAM-001 (T-P02-19: REQ-P02-31 — sparse round-trip, validation & params_hash isolation for `ai`/`heal`)
    #[test]
    fn ai_section_and_heal_sparse_roundtrip_and_hash_isolation() {
        for kind in [SourceKind::Raw, SourceKind::Rgb] {
            let def = DevelopParams::defaults_for(kind);
            assert!(!def.ai.face.group_mode);
            assert_eq!(def.ai.face.max_landmark_faces, 16);
            assert_eq!(def.ai.parsing.max_parse_faces, 8);
            assert_eq!(def.ai.parsing.capability, Capability::Auto);
            assert!(def.heal.ops.is_empty());

            let sparse = json!({
                "ai": {
                    "face": { "group_mode": true, "max_landmark_faces": 24 },
                    "parsing": { "max_parse_faces": 4, "capability": "full" }
                },
                "heal": { "ops": [{ "id": "h1" }] }
            });
            let loaded = DevelopParams::from_sparse_json(&sparse, kind).expect("valid sparse");
            assert_eq!(loaded.to_sparse_json(kind), sparse);
        }

        // Invalid capability rejected with ParamError::Type at /ai/parsing/capability.
        let err = DevelopParams::from_sparse_json(
            &json!({"ai": {"parsing": {"capability": "ultra"}}}),
            SourceKind::Raw,
        )
        .expect_err("invalid capability must fail");
        assert!(
            matches!(err, ParamError::Type { ref path, .. } if path == "/ai/parsing/capability"),
            "expected ParamError::Type at /ai/parsing/capability, got {err:?}"
        );

        // params_hash isolates `ai.face` (A02) and `ai.parsing` (A03) from develop sliders.
        let base = DevelopParams::default();
        let mut face_changed = base.clone();
        face_changed.ai.face.group_mode = true;
        let mut parsing_changed = base.clone();
        parsing_changed.ai.parsing.capability = Capability::Lite;
        let mut slider_changed = base.clone();
        slider_changed.exposure.ev = 1.5;

        assert_ne!(
            params_hash(&base, &["ai.face"]),
            params_hash(&face_changed, &["ai.face"])
        );
        assert_eq!(
            params_hash(&base, &["ai.face"]),
            params_hash(&parsing_changed, &["ai.face"])
        );
        assert_eq!(
            params_hash(&base, &["ai.face"]),
            params_hash(&slider_changed, &["ai.face"])
        );
        assert_ne!(
            params_hash(&base, &["ai.parsing"]),
            params_hash(&parsing_changed, &["ai.parsing"])
        );
        assert_eq!(
            params_hash(&base, &["ai.parsing"]),
            params_hash(&face_changed, &["ai.parsing"])
        );
        assert_eq!(
            params_hash(&base, &["ai.parsing"]),
            params_hash(&slider_changed, &["ai.parsing"])
        );
    }

    // TC-UNIT-PIPE-020 (T-P02-19: REQ-P02-25 — PathToNodeMap A* + dirty A01)
    #[test]
    fn path_to_node_map_maps_ai_paths_and_dirties_a01_only_for_orientation_and_lens_profile() {
        use crate::graph::{NodeId, PathToNodeMap, PipelineGraph, Purpose, default_registry};

        let schema = params_schema();
        let map = PathToNodeMap::from_schema(&schema);

        // REQ-P02-25: /ai/face/* -> A02, /ai/parsing/* -> A03, /heal/* -> N04R.
        for (ptr, node) in [
            ("/ai/face", "A02"),
            ("/ai/face/group_mode", "A02"),
            ("/ai/face/max_landmark_faces", "A02"),
            ("/ai/parsing", "A03"),
            ("/ai/parsing/max_parse_faces", "A03"),
            ("/ai/parsing/capability", "A03"),
            ("/heal", "N04R"),
            ("/heal/ops", "N04R"),
            ("/heal/ops/0", "N04R"),
            ("/geometry/orientation", "N17"),
            ("/lens/profile", "N02"),
        ] {
            assert_eq!(
                map.node_of(ptr),
                Some(NodeId(node)),
                "PathToNodeMap must map {ptr} -> {node}"
            );
        }

        // /geometry/orientation and /lens/profile keep primary nodes (N17/N02) AND dirty A01.
        let reg = default_registry();
        let raw_graph =
            PipelineGraph::build(reg, SourceKind::Raw, Purpose::Preview).expect("RAW graph");
        assert_eq!(
            raw_graph.first_dirty(&["/geometry/orientation".to_string()], &map),
            Some(NodeId("N17"))
        );
        assert_eq!(
            raw_graph.first_dirty(&["/lens/profile".to_string()], &map),
            Some(NodeId("N02"))
        );

        let dirty_ids = |p: &str| -> Vec<&str> {
            raw_graph
                .aux_dirty(reg, &[p.to_string()])
                .into_iter()
                .map(|id| id.0)
                .collect()
        };
        let from_a01 = ["A01", "A02", "A03", "A05", "A04", "N14", "N15"];
        assert_eq!(dirty_ids("/geometry/orientation"), from_a01);
        assert_eq!(dirty_ids("/lens/profile"), from_a01);
        assert_eq!(dirty_ids("/ai/face/group_mode"), from_a01[1..]);
        assert_eq!(dirty_ids("/ai/face/max_landmark_faces"), from_a01[1..]);
        assert_eq!(
            dirty_ids("/ai/parsing/max_parse_faces"),
            ["A03", "A04", "N14", "N15"]
        );
        assert_eq!(
            dirty_ids("/ai/parsing/capability"),
            ["A03", "A04", "N14", "N15"]
        );

        // Creative develop sliders and heal ops must not dirty A01..A05.
        for path in [
            "/exposure/ev",
            "/wb/temp_k",
            "/tone/shadows",
            "/hsl/red/h",
            "/look/lut_id",
            "/curve/rgb",
            "/geometry/crop/x",
            "/heal/ops/0",
        ] {
            assert!(
                dirty_ids(path).is_empty(),
                "{path} must not dirty any A* node"
            );
        }
    }
}
